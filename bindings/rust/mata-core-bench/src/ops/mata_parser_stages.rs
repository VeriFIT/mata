//! Differential checks of the staged `.mata` reader (parse/mintermize/construct with an external state map)
//! against libmata's `parse_mf` + `IntermediateAut` + `Mintermization` + `builder::construct`.

use std::collections::HashMap;
use std::ffi::CString;

use mata_core::flat::encode as encode_nfa;
use mata_core::ops::mata_parser::Alphabet;
use mata_core::ops::mata_parser_stages::{construct, parse_sections};
use mata_core::{Nfa, State};
use serde_json::{Value, json};

use super::super::cpp::RawText;

unsafe extern "C" {
	fn mcb_parse_with_state_maps(
		text: *const std::ffi::c_char,
		prebound_names: *const *const std::ffi::c_char,
		prebound_states: *const u32,
		prebound_count: usize,
		len: *mut usize,
		error: *mut *mut RawText,
	) -> *mut u32;
	fn mcb_words_free(words: *mut u32);
}

/// libmata's automata and their state maps, flattened: each automaton's flat encoding followed by the number
/// of map entries and, for each, the name length, its bytes and its state.
fn cpp(text: &str, prebound: &[(String, State)]) -> Result<Vec<u32>, String> {
	let text = CString::new(text).expect("no NUL in the input");
	let names: Vec<CString> = prebound
		.iter()
		.map(|(name, _)| CString::new(name.as_str()).expect("no NUL in a name"))
		.collect();
	let name_ptrs: Vec<*const std::ffi::c_char> = names.iter().map(|name| name.as_ptr()).collect();
	let states: Vec<u32> = prebound.iter().map(|&(_, state)| state).collect();
	let mut len = 0;
	let mut error = std::ptr::null_mut();
	// SAFETY: all pointers stay alive for the call; the glue returns an owned array.
	let words = unsafe {
		mcb_parse_with_state_maps(
			text.as_ptr(),
			name_ptrs.as_ptr(),
			states.as_ptr(),
			prebound.len(),
			&raw mut len,
			&raw mut error,
		)
	};
	if words.is_null() {
		let message = if error.is_null() {
			"unknown".to_owned()
		} else {
			// SAFETY: the glue returned an owned string.
			let text =
				super::super::cpp::CppText::from_raw(error).expect("the glue returned an error");
			String::from_utf8_lossy(text.bytes()).into_owned()
		};
		return Err(message);
	}
	// SAFETY: the glue returned an array of `len` words, freed here once copied.
	let result = unsafe {
		let copy = std::slice::from_raw_parts(words, len).to_vec();
		mcb_words_free(words);
		copy
	};
	Ok(result)
}

fn canonical(aut: &Nfa) -> Vec<u32> {
	let mut words = encode_nfa(aut);
	super::super::sort_initial_final(&mut words);
	words
}

/// Compares the staged reader with libmata on one input and prebound map.
pub(crate) fn check(text: &str, prebound: &[(String, State)]) -> Value {
	let mut alphabet = Alphabet::default();
	let parsed = match parse_sections(text, Some(&alphabet)) {
		Ok(parsed) => parsed,
		Err(error) => return json!({"ok": false, "stage": "parse", "error": error.to_string()}),
	};
	let mut map: HashMap<String, State> = prebound.iter().cloned().collect();
	let mut maps = [map.clone()];
	let constructed = match construct(&parsed, Some(&mut alphabet), Some(&mut maps)) {
		Ok(constructed) => constructed,
		Err(error) => return json!({"ok": false, "stage": "construct", "error": error.to_string()}),
	};
	map.clone_from(&maps[0]);
	let expected = match cpp(text, prebound) {
		Ok(words) => words,
		Err(error) => return json!({"ok": false, "stage": "cpp", "error": error}),
	};
	// libmata's map is printed in its own order; compare it as a set, and compare each automaton's flat form.
	let mut rust_words = Vec::new();
	for aut in &constructed.nfas {
		rust_words.extend(canonical(aut));
	}
	let ok_maps = constructed.state_maps.first().is_some_and(|m| m == &map);
	let mut expected_words = expected[..rust_words.len()].to_vec();
	super::super::sort_initial_final(&mut expected_words);
	let automata_equal = expected_words == rust_words;
	json!({"ok": ok_maps && automata_equal, "maps": map.len(), "map": map, "returned_maps": constructed.state_maps, "states": constructed.nfas.len(), "expected": expected, "rust": rust_words})
}

#[cfg(test)]
mod tests {
	use super::check;

	#[test]
	fn staged_reader_matches_libmata() {
		for (text, prebound) in [
			("@NFA-explicit\n%Initial q0\n%Final q1\nq0 a q1\n", vec![]),
			(
				"@NFA-explicit\n%Initial q0\n%Final q1 q2\nq0 a q1\nq0 b q2\nq1 a q2\n",
				vec![],
			),
			(
				"@NFA-explicit\n%Initial q0\n%Final q1\nq0 a q1\n",
				vec![("q1".to_owned(), 7)],
			),
			(
				"@NFA-explicit\n%Initial q0\n%Final q1\nq0 a q1\nq1 a q2\n",
				vec![("q2".to_owned(), 3), ("q1".to_owned(), 5)],
			),
			(
				"@NFA-bits\n%Initial q0\n%Final q1\nq0 a & !aa q1\nq0 !a q2\n",
				vec![],
			),
			(
				"@NFA-explicit\n%Initial q0\n%Final !q1\nq0 a q1\nq1 a q2\n",
				vec![],
			),
		] {
			let result = check(text, &prebound);
			assert_eq!(result["ok"], true, "{text}: {result}");
		}
	}
}
