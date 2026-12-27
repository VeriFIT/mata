use mata_core::nfaintv::{Interval, NfaIntv};
use mata_core::ops::nftintv::builder;
use mata_core::ops::strings::{
	BEGIN_MARKER, END_MARKER, ReplaceMode, WordsOfLengthsError, create_identity,
	create_identity_intv, create_identity_with_single_symbol_replace,
	create_identity_with_single_symbol_replace_intv, get_accepted_symbols,
	get_accepted_symbols_intv, get_longest_words, get_shortest_words, get_word_lengths,
	get_word_lengths_intv, get_words_of_lengths, is_lang_eps, is_lang_eps_intv,
	replace_reluctant_literal, replace_reluctant_literal_intv, replace_reluctant_regex,
	replace_reluctant_regex_intv, replace_reluctant_regex_pattern, replace_reluctant_single_symbol,
	replace_reluctant_single_symbol_intv,
};
use mata_core::{Nfa, Nft, Symbol, Word};

use super::{CppOut, NftSpec, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppText, RawNfa, RawNft, RawText, take_words};

unsafe extern "C" {
	fn mcb_strings_nfa(aut: *const RawNfa, kind: u32, len: *mut usize) -> *mut u32;
	fn mcb_strings_nfa_intv(aut: *const RawNfa, kind: u32, len: *mut usize) -> *mut u32;
	fn mcb_strings_nft(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_strings_replace(aut: *const RawNfa, kind: u32, mode: u32) -> *mut RawText;
	fn mcb_strings_replace_intv(aut: *const RawNfa, kind: u32, mode: u32) -> *mut RawText;
}

const SHORTEST: u32 = 0;
const LONGEST: u32 = 1;
const LENGTHS: u32 = 2;
const ACCEPTED_SYMBOLS: u32 = 3;
const IS_LANG_EPS: u32 = 4;

const IDENTITY: u32 = 0;
const IDENTITY_REPLACE: u32 = 1;
const SINGLE_SYMBOL: u32 = 2;
const LITERAL: u32 = 3;
const REGEX: u32 = 4;
const REGEX_PATTERN: u32 = 5;

const SYMBOLS: &[Symbol] = &[0, 1, 2, 3, 97, 98, 99, 120, 121];
const INTERVALS: &[Interval] = &[
	Interval::new(0, 3),
	Interval::new(97, 99),
	Interval::new(120, 121),
];
const REPLACEMENT: &[Symbol] = &[120, 121, 0];
const LITERAL_WORD: &[Symbol] = &[97, 98];
const PATTERN: &[u8] = b"a+b";

fn cpp_nfa(aut: &CppNfa, kind: u32, interval: bool) -> CppOut {
	let mut len = 0;
	// SAFETY: `aut` is alive and the glue returns an owned array of `len` words.
	let words = unsafe {
		if interval {
			mcb_strings_nfa_intv(aut.as_ptr(), kind, &raw mut len)
		} else {
			mcb_strings_nfa(aut.as_ptr(), kind, &raw mut len)
		}
	};
	CppOut::Words(take_words(words, len))
}

fn rust_nfa(aut: &Nfa, kind: u32) -> RustOut {
	let words = match kind {
		SHORTEST => encode_words(&get_shortest_words(aut)),
		LONGEST => match get_longest_words(aut) {
			None => vec![0],
			Some(words) => {
				let mut out = vec![1, words.len() as u32];
				for word in &words {
					append_word(&mut out, word);
				}
				out
			}
		},
		LENGTHS => encode_lengths(get_word_lengths(aut)),
		ACCEPTED_SYMBOLS => get_accepted_symbols(aut).into_iter().collect(),
		IS_LANG_EPS => vec![u32::from(is_lang_eps(aut))],
		_ => unreachable!("registered query kind"),
	};
	RustOut::Words(words)
}

fn rust_nfa_intv(aut: &Nfa, kind: u32) -> RustOut {
	let aut = NfaIntv::from_nfa(aut);
	let words = match kind {
		LENGTHS => encode_lengths(get_word_lengths_intv(&aut)),
		ACCEPTED_SYMBOLS => get_accepted_symbols_intv(&aut).into_iter().collect(),
		IS_LANG_EPS => vec![u32::from(is_lang_eps_intv(&aut))],
		_ => unreachable!("registered interval query kind"),
	};
	RustOut::Words(words)
}

fn append_word(out: &mut Vec<u32>, word: &[Symbol]) {
	out.push(word.len() as u32);
	out.extend_from_slice(word);
}

fn encode_words(words: &std::collections::BTreeSet<Word>) -> Vec<u32> {
	let mut out = vec![words.len() as u32];
	for word in words {
		append_word(&mut out, word);
	}
	out
}

fn encode_lengths(lengths: impl IntoIterator<Item = (i32, i32)>) -> Vec<u32> {
	let mut out = Vec::new();
	for (u, v) in lengths {
		out.push(u.cast_unsigned());
		out.push(v.cast_unsigned());
	}
	out
}

fn rust_nft(auts: &mut [Nft]) -> RustOut {
	let lengths = vec![1; auts[0].levels.num_levels];
	// The C++ glue skips jump-transition inputs with the sentinel below; mirror it so both sides skip.
	let words = match get_words_of_lengths(&auts[0], &lengths) {
		Err(WordsOfLengthsError::JumpTransitions) => panic!("SKIPPED_INPUT"),
		Err(error) => panic!("valid tape lengths: {error}"),
		Ok(words) => words,
	};
	let out = match words {
		None => vec![0],
		Some(words) => {
			let mut out = vec![1, words.len() as u32];
			for word in words {
				append_word(&mut out, &word);
			}
			out
		}
	};
	RustOut::Words(out)
}

fn cpp_text(raw: *mut RawText) -> CppOut {
	CppOut::Text(Ok(
		CppText::from_raw(raw).expect("libmata string replacement")
	))
}

fn cpp_replace(aut: &CppNfa, kind: u32, mode: u32, interval: bool) -> CppOut {
	// SAFETY: `aut` is alive and the returned text is owned by the glue.
	cpp_text(unsafe {
		if interval {
			mcb_strings_replace_intv(aut.as_ptr(), kind, mode)
		} else {
			mcb_strings_replace(aut.as_ptr(), kind, mode)
		}
	})
}

fn replace_mode(mode: u32) -> ReplaceMode {
	if mode == 0 {
		ReplaceMode::Single
	} else {
		ReplaceMode::All
	}
}

fn rust_replace(aut: &Nfa, kind: u32, mode: u32) -> RustOut {
	let mode = replace_mode(mode);
	let result = match kind {
		IDENTITY => create_identity(SYMBOLS, 3),
		IDENTITY_REPLACE => create_identity_with_single_symbol_replace(
			SYMBOLS,
			Symbol::from(b'a'),
			REPLACEMENT,
			mode,
		),
		SINGLE_SYMBOL => {
			replace_reluctant_single_symbol(Symbol::from(b'a'), REPLACEMENT, SYMBOLS, mode)
		}
		LITERAL => replace_reluctant_literal(LITERAL_WORD, REPLACEMENT, SYMBOLS, mode, END_MARKER),
		REGEX => replace_reluctant_regex(aut.clone(), REPLACEMENT, SYMBOLS, mode, BEGIN_MARKER),
		REGEX_PATTERN => {
			replace_reluctant_regex_pattern(PATTERN, REPLACEMENT, SYMBOLS, mode, BEGIN_MARKER)
		}
		_ => unreachable!("registered replacement kind"),
	};
	RustOut::Text(Ok(result
		.expect("valid string replacement")
		.print_to_mata()))
}

fn rust_replace_intv(aut: &Nfa, kind: u32, mode: u32) -> RustOut {
	let aut = NfaIntv::from_nfa(aut);
	let mode = replace_mode(mode);
	let result = match kind {
		IDENTITY => create_identity_intv(INTERVALS, 3),
		IDENTITY_REPLACE => create_identity_with_single_symbol_replace_intv(
			INTERVALS,
			Symbol::from(b'a'),
			REPLACEMENT,
			mode,
		),
		SINGLE_SYMBOL => {
			replace_reluctant_single_symbol_intv(Symbol::from(b'a'), REPLACEMENT, INTERVALS, mode)
		}
		LITERAL => replace_reluctant_literal_intv(LITERAL_WORD, REPLACEMENT, INTERVALS, mode),
		REGEX => replace_reluctant_regex_intv(aut, REPLACEMENT, INTERVALS, mode),
		_ => unreachable!("registered interval replacement kind"),
	};
	RustOut::Text(Ok(builder::print_to_mata(
		&result.expect("valid interval string replacement"),
	)))
}

macro_rules! query_spec {
	($name:literal, $kind:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_nfa(&auts[0], $kind, false),
			rust: |auts| rust_nfa(&auts[0], $kind),
		}
	};
	($name:literal, $kind:expr, interval) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_nfa(&auts[0], $kind, true),
			rust: |auts| rust_nfa_intv(&auts[0], $kind),
		}
	};
}

macro_rules! replace_spec {
	($name:literal, $kind:expr, $mode:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_replace(&auts[0], $kind, $mode, false),
			rust: |auts| rust_replace(&auts[0], $kind, $mode),
		}
	};
	($name:literal, $kind:expr, $mode:expr, explicit_dfa) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &["determinize"],
			cpp: |auts| cpp_replace(&auts[0], $kind, $mode, false),
			rust: |auts| rust_replace(&auts[0], $kind, $mode),
		}
	};
	($name:literal, $kind:expr, $mode:expr, interval) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_replace(&auts[0], $kind, $mode, true),
			rust: |auts| rust_replace_intv(&auts[0], $kind, $mode),
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		query_spec!("strings_get_shortest_words", SHORTEST),
		query_spec!("strings_get_longest_words", LONGEST),
		query_spec!("strings_get_word_lengths", LENGTHS),
		query_spec!("strings_get_accepted_symbols", ACCEPTED_SYMBOLS),
		query_spec!("strings_is_lang_eps", IS_LANG_EPS),
		query_spec!("strings_intv_get_word_lengths", LENGTHS, interval),
		query_spec!(
			"strings_intv_get_accepted_symbols",
			ACCEPTED_SYMBOLS,
			interval
		),
		query_spec!("strings_intv_is_lang_eps", IS_LANG_EPS, interval),
		replace_spec!("strings_create_identity_single", IDENTITY, 0),
		replace_spec!("strings_create_identity_all", IDENTITY, 1),
		replace_spec!("strings_identity_replace_single", IDENTITY_REPLACE, 0),
		replace_spec!("strings_identity_replace_all", IDENTITY_REPLACE, 1),
		replace_spec!("strings_replace_symbol_single", SINGLE_SYMBOL, 0),
		replace_spec!("strings_replace_symbol_all", SINGLE_SYMBOL, 1),
		replace_spec!("strings_replace_literal_single", LITERAL, 0),
		replace_spec!("strings_replace_literal_all", LITERAL, 1),
		replace_spec!("strings_replace_regex_single", REGEX, 0, explicit_dfa),
		replace_spec!("strings_replace_regex_all", REGEX, 1, explicit_dfa),
		replace_spec!("strings_replace_pattern_single", REGEX_PATTERN, 0),
		replace_spec!("strings_replace_pattern_all", REGEX_PATTERN, 1),
		replace_spec!("strings_intv_create_identity_single", IDENTITY, 0, interval),
		replace_spec!("strings_intv_create_identity_all", IDENTITY, 1, interval),
		replace_spec!(
			"strings_intv_identity_replace_single",
			IDENTITY_REPLACE,
			0,
			interval
		),
		replace_spec!(
			"strings_intv_identity_replace_all",
			IDENTITY_REPLACE,
			1,
			interval
		),
		replace_spec!(
			"strings_intv_replace_symbol_single",
			SINGLE_SYMBOL,
			0,
			interval
		),
		replace_spec!(
			"strings_intv_replace_symbol_all",
			SINGLE_SYMBOL,
			1,
			interval
		),
		replace_spec!("strings_intv_replace_literal_single", LITERAL, 0, interval),
		replace_spec!("strings_intv_replace_literal_all", LITERAL, 1, interval),
		replace_spec!("strings_intv_replace_regex_single", REGEX, 0, interval),
		replace_spec!("strings_intv_replace_regex_all", REGEX, 1, interval),
	]
}

pub(super) fn nft_specs() -> Vec<NftSpec> {
	vec![NftSpec {
		name: "strings_get_words_of_lengths",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| {
			let mut len = 0;
			// SAFETY: the input is alive and the glue returns an owned word array.
			let words = unsafe { mcb_strings_nft(auts[0].as_ptr(), &raw mut len) };
			CppOut::Words(take_words(words, len))
		},
		rust: rust_nft,
	}]
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cpp::CppNfa;
	use crate::ops::check_nft_fixture;

	fn check_nfa(spec: OpSpec, aut: &Nfa) {
		let mut cpp = vec![CppNfa::from_flat(&mata_core::flat::encode(aut)).expect("fixture")];
		let mut rust = vec![aut.clone()];
		let cpp_canon = crate::canon_cpp((spec.cpp)(&mut cpp), &cpp, &rust);
		let rust_canon = crate::canon_rust((spec.rust)(&mut rust), &rust);
		assert_eq!(cpp_canon, rust_canon, "{}", spec.name);
	}

	fn regex_fixture() -> Nfa {
		let mut aut = Nfa::with_states(4);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.add_transition(0, Symbol::from(b'a'), 1);
		aut.add_transition(0, Symbol::from(b'b'), 2);
		aut.add_transition(1, Symbol::from(b'b'), 3);
		aut.add_transition(2, Symbol::from(b'a'), 3);
		aut
	}

	#[test]
	fn string_queries_and_replacements_match_cpp() {
		let aut = regex_fixture();
		for spec in specs() {
			check_nfa(spec, &aut);
		}
	}

	#[test]
	fn out_of_alphabet_regex_replacements_match_cpp() {
		let mut aut = Nfa::with_states(4);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.add_transition(0, Symbol::from(b'a'), 0);
		aut.add_transition(0, Symbol::from(b'b'), 0);
		aut.add_transition(0, Symbol::from(b'z'), 0);
		aut.add_transition(0, Symbol::from(b'b'), 1);
		aut.add_transition(1, Symbol::from(b'a'), 3);
		aut.add_transition(3, Symbol::from(b'b'), 3);
		aut.add_transition(3, Symbol::from(b'z'), 3);
		for spec in specs().into_iter().filter(|spec| {
			matches!(
				spec.name,
				"strings_intv_replace_regex_single" | "strings_intv_replace_regex_all"
			)
		}) {
			check_nfa(spec, &aut);
		}
	}

	#[test]
	fn empty_and_epsilon_languages_match_cpp() {
		let empty = Nfa::with_states(1);
		let mut epsilon = Nfa::with_states(1);
		epsilon.initial.insert(0);
		epsilon.final_.insert(0);
		for aut in [empty, epsilon] {
			for spec in specs() {
				check_nfa(spec, &aut);
			}
		}
	}

	#[test]
	fn infinite_longest_words_and_epsilon_queries_match_cpp() {
		let mut aut = Nfa::with_states(2);
		aut.initial.insert(0);
		aut.final_ = [0, 1].into_iter().collect();
		aut.add_transition(0, Symbol::from(b'a'), 1);
		aut.add_transition(1, Symbol::from(b'b'), 1);
		for spec in specs().into_iter().filter(|spec| {
			matches!(
				spec.name,
				"strings_get_longest_words"
					| "strings_get_word_lengths"
					| "strings_intv_get_word_lengths"
					| "strings_get_accepted_symbols"
					| "strings_intv_get_accepted_symbols"
					| "strings_is_lang_eps"
					| "strings_intv_is_lang_eps"
			)
		}) {
			check_nfa(spec, &aut);
		}
	}

	#[test]
	fn tape_words_match_cpp() {
		let mut aut = Nft::with_states(3, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.levels.set(1, 1);
		aut.aut.add_transition(0, Symbol::from(b'a'), 1);
		aut.aut.add_transition(1, Symbol::from(b'x'), 2);
		let spec = nft_specs().into_iter().next().expect("tape spec");
		check_nft_fixture(spec, &aut);
		let mut no_tuple = Nft::with_states(1, 2);
		no_tuple.aut.initial.insert(0);
		no_tuple.aut.final_.insert(0);
		check_nft_fixture(
			nft_specs().into_iter().next().expect("tape spec"),
			&no_tuple,
		);
	}
}
