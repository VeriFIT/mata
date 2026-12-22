use mata_core::ops::{inclusion, lang_difference};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, bool1, bool2, nfa2, take_words};

unsafe extern "C" {
	fn mcb_lang_difference(included: *const RawNfa, excluded: *const RawNfa) -> *mut RawNfa;
	fn mcb_lang_difference_callback(
		included: *const RawNfa,
		excluded: *const RawNfa,
	) -> *mut RawNfa;
	fn mcb_get_word_from_lang_difference(
		included: *const RawNfa,
		excluded: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_is_included_naive(smaller: *const RawNfa, bigger: *const RawNfa) -> i32;
	fn mcb_is_universal_naive(aut: *const RawNfa) -> i32;
	fn mcb_get_word_from_complement(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_is_included_naive_witness(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "lang_difference",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_lang_difference, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(lang_difference::lang_difference(&auts[0], &auts[1])),
		},
		OpSpec {
			name: "lang_difference_callback",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_lang_difference_callback, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Nfa(lang_difference::lang_difference_with_callback(
					&auts[0],
					&auts[1],
					|_, state, _, _| state < 1023,
				))
			},
		},
		OpSpec {
			name: "is_included_naive",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool2(mcb_is_included_naive, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(lang_difference::is_included_naive(&auts[0], &auts[1])),
		},
		OpSpec {
			// The alphabet, the symbols on the transitions, is computed inside the timed region on both sides.
			name: "is_universal_naive",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_universal_naive, &auts[0])),
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				RustOut::Bool(lang_difference::is_universal_naive(&auts[0], &alphabet))
			},
		},
		OpSpec {
			name: "get_word_from_complement",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive; the glue writes the array length.
				let words = unsafe { mcb_get_word_from_complement(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				let word = lang_difference::get_word_from_complement(&auts[0], &alphabet);
				let mut out = vec![u32::from(word.is_some())];
				out.extend(word.unwrap_or_default());
				RustOut::Words(out)
			},
		},
		difference_word_spec(),
		OpSpec {
			name: "is_included_naive_witness",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: both inputs are alive; the glue writes the array length.
				let words = unsafe {
					mcb_is_included_naive_witness(auts[0].as_ptr(), auts[1].as_ptr(), &raw mut len)
				};
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let witness = lang_difference::is_included_naive_with_witness(&auts[0], &auts[1]);
				let mut out = vec![u32::from(witness.is_some())];
				if let Some(run) = witness {
					let valid = auts[0].is_in_lang(&run.word, false)
						&& !auts[1].is_in_lang(&run.word, false);
					out.push(u32::from(valid));
				}
				RustOut::Words(out)
			},
		},
	]
}

fn difference_word_spec() -> OpSpec {
	OpSpec {
		name: "get_word_from_lang_difference",
		arity: 2,
		mutates: false,
		prepare: &[],
		cpp: |auts| {
			let mut len = 0;
			// SAFETY: both inputs are alive; the glue writes the array length.
			let words = unsafe {
				mcb_get_word_from_lang_difference(auts[0].as_ptr(), auts[1].as_ptr(), &raw mut len)
			};
			CppOut::Words(take_words(words, len))
		},
		rust: |auts| {
			let word = lang_difference::get_word_from_lang_difference(&auts[0], &auts[1]);
			let mut out = vec![u32::from(word.is_some())];
			out.extend(word.unwrap_or_default());
			RustOut::Words(out)
		},
	}
}
