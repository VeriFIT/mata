use std::collections::HashMap;
use std::ffi::{CString, c_char};

use mata_core::flat::encode_nft;
use mata_core::ops::mata_parser::Alphabet;
use mata_core::ops::nft_parser::parse_explicit_from_mata;
use mata_core::ops::nft_parser_stages::{construct, parse_sections};
use mata_core::{Nft, State};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, CppText, RawNft, RawText};

const PRINTED: &str = "@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n\
	%Levels q0:0 q1:1 q2:0\n%LevelsNum 2\nq0 <dntcr> q1\nq1 <eps> q2\n";
const SPARSE: &str = "@NFT\n%Initial q10 q2\n%Final q7\n%LevelsNum 3\n\
	%Levels q10:0 q2:0 q7:0 q4:1 q9:2\nq10 11 q4\nq4 12 q9\nq9 13 q7\nq2 11 q4\n";

unsafe extern "C" {
	fn mcb_nft_parse_explicit(fixture: i32) -> *mut RawNft;
}

const STAGED: &str = "@NFT\n%Initial q0\n%Final q2\n%Levels q0:0 q1:1 q2:0\nq0 a q1\nq1 b q2\n@NFT-explicit\n%Initial x\n%Final z\n%LevelsNum 3\n%Levels x:0 y:2 z:0\nx c y\ny d z\n";

unsafe extern "C" {
	fn mcb_nft_parse_with_state_maps(
		text: *const c_char,
		prebound_names: *const *const c_char,
		prebound_states: *const u32,
		prebound_count: usize,
		len: *mut usize,
		error: *mut *mut RawText,
	) -> *mut u32;
	fn mcb_words_free(words: *mut u32);
}

fn cpp_staged(text: &str, prebound: &[(String, State)]) -> Result<Vec<u32>, String> {
	let text = CString::new(text).expect("no NUL in the input");
	let names: Vec<CString> = prebound
		.iter()
		.map(|(name, _)| CString::new(name.as_str()).expect("no NUL in a name"))
		.collect();
	let name_ptrs: Vec<*const c_char> = names.iter().map(|name| name.as_ptr()).collect();
	let states: Vec<u32> = prebound.iter().map(|&(_, state)| state).collect();
	let mut len = 0;
	let mut error = std::ptr::null_mut();
	// SAFETY: all pointers stay alive for the call; the glue returns an owned array.
	let words = unsafe {
		mcb_nft_parse_with_state_maps(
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
			let text = CppText::from_raw(error).expect("the glue returned an error");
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

fn rust_words(nfts: &[Nft], maps: &[HashMap<String, State>]) -> Vec<u32> {
	let mut out = Vec::new();
	for (aut, map) in nfts.iter().zip(maps) {
		let mut flat = encode_nft(aut);
		crate::sort_initial_final(&mut flat);
		out.push(flat.len() as u32);
		out.extend(flat);
		let mut entries: Vec<_> = map.iter().collect();
		entries.sort_unstable_by_key(|(name, _)| *name);
		out.push(entries.len() as u32);
		for (name, state) in entries {
			out.push(name.len() as u32);
			out.extend(name.bytes().map(u32::from));
			out.push(*state);
		}
	}
	out
}

fn rust_staged(text: &str, prebound: &[(String, State)]) -> Result<Vec<u32>, String> {
	let mut alphabet = Alphabet::default();
	let parsed = parse_sections(text, Some(&alphabet)).map_err(|error| error.to_string())?;
	let count = text
		.lines()
		.filter(|line| line.trim_start().starts_with('@'))
		.count();
	let map: HashMap<String, State> = prebound.iter().cloned().collect();
	let mut maps = vec![map; count];
	construct(&parsed, Some(&mut alphabet), Some(&mut maps))
		.map(|constructed| rust_words(&constructed.nfts, &constructed.state_maps))
		.map_err(|error| error.to_string())
}

macro_rules! parser_spec {
	($name:literal, $fixture:literal, $input:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				// SAFETY: the glue returns an owned NFT or null on a parse failure.
				let aut = unsafe { mcb_nft_parse_explicit($fixture) };
				CppOut::Nft(CppNft::from_raw(aut))
			},
			rust: |_| RustOut::Nft(parse_explicit_from_mata($input).expect("explicit NFT fixture")),
		}
	};
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		parser_spec!("nft_parse_explicit", 0, PRINTED),
		parser_spec!("nft_parse_explicit_sparse", 1, SPARSE),
		NftSpec {
			name: "nft_parse_staged",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |_| {
				CppOut::Words(
					cpp_staged(STAGED, &[("unused".to_owned(), 2)]).expect("C++ staged parse"),
				)
			},
			rust: |_| {
				RustOut::Words(
					rust_staged(STAGED, &[("unused".to_owned(), 2)]).expect("Rust staged parse"),
				)
			},
		},
	]
}

#[cfg(test)]
mod staged {
	use std::collections::HashMap;

	use mata_core::State;
	use mata_core::ops::mata_parser::Alphabet;
	use mata_core::ops::nft_parser_stages::{construct, parse_sections};
	use serde_json::{Value, json};

	fn cpp(text: &str, prebound: &[(String, State)]) -> Result<Vec<u32>, String> {
		super::cpp_staged(text, prebound)
	}

	fn check(text: &str, prebound: &[(String, State)]) -> Value {
		let expected = cpp(text, prebound);
		let rust = (|| {
			let mut alphabet = Alphabet::default();
			let parsed = parse_sections(text, Some(&alphabet))?;
			let count = text
				.lines()
				.filter(|line| line.trim_start().starts_with('@'))
				.count();
			let map: HashMap<String, State> = prebound.iter().cloned().collect();
			let mut maps = vec![map; count];
			construct(&parsed, Some(&mut alphabet), Some(&mut maps))
				.map(|constructed| super::rust_words(&constructed.nfts, &constructed.state_maps))
		})();
		match (rust, expected) {
			(Ok(rust), Ok(expected)) => {
				json!({"ok": rust == expected, "rust": rust, "expected": expected})
			}
			(Err(rust), Err(expected)) => {
				json!({"ok": true, "rust_error": rust.to_string(), "cpp_error": expected})
			}
			(rust, expected) => {
				json!({"ok": false, "rust": format!("{rust:?}"), "expected": format!("{expected:?}")})
			}
		}
	}

	#[test]
	fn raw_staged_reader_matches_libmata() {
		for (text, prebound) in [
			(
				"@NFT-explicit\n%Initial \"q 0\"\n%Final end\n%Levels \"q 0:0\" mid:1 end:0\n%LevelsNum 2\n\"q 0\" a mid\nmid <eps> end\n",
				vec![],
			),
			(
				"@NFT\n%Initial start\n%Final end\n%Levels start:0 mid:1 end:0\nstart a mid\nmid b end\n",
				vec![("end".to_owned(), 7), ("mid".to_owned(), 3)],
			),
			(
				"@NFT\n%Initial start\n%Final end\n%Levels start:0 left:1 right:1 end:0\nstart a left\nright b end\n",
				vec![("left".to_owned(), 4), ("right".to_owned(), 4)],
			),
			(
				"@NFT\n%Initial q0\n%Final q2\n%Levels q0:0 q1:1 q2:0\nq0 a q1\nq1 b q2\n@NFT-explicit\n%Initial x\n%Final z\n%LevelsNum 3\n%Levels x:0 y:2 z:0\nx c y\ny d z\n",
				vec![("unused".to_owned(), 2)],
			),
			("@NFT\n%Levels q0:0:1\nq0 1 q0\n", vec![]),
			("@NFA-explicit\n%Initial q0\n", vec![]),
			("@NFT\nq0 a & b q1\n", vec![]),
		] {
			let result = check(text, &prebound);
			assert_eq!(result["ok"], true, "{text}: {result}");
		}
	}
}
