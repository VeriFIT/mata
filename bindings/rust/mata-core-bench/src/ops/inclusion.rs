use mata_core::ops::inclusion::InclusionAlgorithm::Hkc;
use mata_core::ops::{inclusion, product};
use mata_core::{EPSILON, Nfa, Run};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, bool1, bool2, take_words};

unsafe extern "C" {
	fn mcb_is_included(smaller: *const RawNfa, bigger: *const RawNfa) -> i32;
	fn mcb_are_equivalent(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_is_universal(aut: *const RawNfa) -> i32;
	fn mcb_is_universal_naive_dispatch(aut: *const RawNfa) -> i32;
	fn mcb_is_included_witness(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_are_equivalent_witness(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_universality_counterexample(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_universality_counterexample_naive(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_intersection_witness(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_get_accepting_run(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_is_included_hkc_witness(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_is_included_hkc_dispatch_witness(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_are_equivalent_hkc_witness(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_are_equivalent_epsilon_as_symbol_hkc_witness(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_is_included_hkc_witness_valid(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_are_equivalent_hkc_witness_valid(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_is_included_epsilon_as_symbol_antichains(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
	) -> i32;
	fn mcb_is_included_epsilon_as_symbol_antichains_witness(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
	fn mcb_is_included_epsilon_as_symbol_antichains_witness_valid(
		smaller: *const RawNfa,
		bigger: *const RawNfa,
		len: *mut usize,
	) -> *mut u32;
}

fn witness_words(run: Option<Run>) -> Vec<u32> {
	let Some(run) = run else { return vec![0] };
	let mut out = vec![1, run.word.len() as u32];
	out.extend(run.word);
	out.push(run.path.len() as u32);
	out.extend(run.path);
	out
}

fn cpp_witness(
	op: unsafe extern "C" fn(*const RawNfa, *const RawNfa, *mut usize) -> *mut u32,
	lhs: &super::CppNfa,
	rhs: &super::CppNfa,
) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: both inputs are alive; the glue writes the array length.
	let words = unsafe { op(lhs.as_ptr(), rhs.as_ptr(), &raw mut len) };
	take_words(words, len)
}

fn cpp_unary_witness(
	op: unsafe extern "C" fn(*const RawNfa, *mut usize) -> *mut u32,
	aut: &super::CppNfa,
) -> Vec<u32> {
	let mut len = 0;
	// SAFETY: the input is alive; the glue writes the array length.
	let words = unsafe { op(aut.as_ptr(), &raw mut len) };
	take_words(words, len)
}

/// `[decided]` or `[decided, 1]` as `cpp/ops/inclusion.cc`'s `validity`: whether a witness came back, and then
/// that one operand accepts its word and the other rejects it, reading epsilon as silent. An invalid witness is
/// an error, so that it shows as one even when both sides agree on it.
fn validity(run: Option<Run>, accepting: &Nfa, rejecting: &Nfa) -> Vec<u32> {
	let Some(run) = run else { return vec![0] };
	assert!(
		accepting.is_in_lang(&run.word, true) && !rejecting.is_in_lang(&run.word, true),
		"invalid HKC witness"
	);
	vec![1, 1]
}

/// A witness-returning operation of two inputs whose exact run both sides produce.
fn witness_spec(
	name: &'static str,
	cpp: fn(&mut [super::CppNfa]) -> CppOut,
	rust: fn(&mut [Nfa]) -> RustOut,
) -> OpSpec {
	OpSpec {
		name,
		arity: 2,
		mutates: false,
		prepare: &[],
		cpp,
		rust,
	}
}

/// HKC counterexamples: the exact runs, which libmata's search order fixes, and (outside timings) their
/// semantics, checked on each side with its own membership test.
fn hkc_witness_specs() -> Vec<OpSpec> {
	vec![
		witness_spec(
			"is_included_hkc_witness",
			|auts| CppOut::Words(cpp_witness(mcb_is_included_hkc_witness, &auts[0], &auts[1])),
			|auts| {
				RustOut::Words(witness_words(inclusion::is_included_hkc_with_witness(
					&auts[0], &auts[1],
				)))
			},
		),
		witness_spec(
			"is_included_hkc_dispatch_witness",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_is_included_hkc_dispatch_witness,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Words(witness_words(inclusion::is_included_witness_with(
					&auts[0], &auts[1], Hkc,
				)))
			},
		),
		witness_spec(
			"are_equivalent_hkc_witness",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_are_equivalent_hkc_witness,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Words(witness_words(inclusion::are_equivalent_witness_with(
					&auts[0], &auts[1], Hkc,
				)))
			},
		),
		witness_spec(
			"are_equivalent_epsilon_as_symbol_hkc_witness",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_are_equivalent_epsilon_as_symbol_hkc_witness,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Words(witness_words(
					inclusion::are_equivalent_epsilon_as_symbol_witness_with(
						&auts[0], &auts[1], Hkc,
					),
				))
			},
		),
		witness_spec(
			"is_included_hkc_witness_valid",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_is_included_hkc_witness_valid,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				let run = inclusion::is_included_witness_with(&auts[0], &auts[1], Hkc);
				RustOut::Words(validity(run, &auts[0], &auts[1]))
			},
		),
		witness_spec(
			"are_equivalent_hkc_witness_valid",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_are_equivalent_hkc_witness_valid,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				let run = inclusion::are_equivalent_witness_with(&auts[0], &auts[1], Hkc);
				// Exactly one operand accepts the word.
				let lhs_only = run
					.as_ref()
					.is_some_and(|run| auts[0].is_in_lang(&run.word, true));
				RustOut::Words(if lhs_only {
					validity(run, &auts[0], &auts[1])
				} else {
					validity(run, &auts[1], &auts[0])
				})
			},
		),
	]
}

/// The raw antichain inclusion of EPSILON-as-a-letter automata: no epsilon removal, as nft does for
/// unwound transducers. Witnesses are compared exactly, and the `_valid` variant also replays the word,
/// reading epsilon as a letter on both sides.
fn epsilon_as_symbol_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "is_included_epsilon_as_symbol",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				CppOut::Bool(bool2(
					mcb_is_included_epsilon_as_symbol_antichains,
					&auts[0],
					&auts[1],
				))
			},
			rust: |auts| {
				RustOut::Bool(inclusion::is_included_epsilon_as_symbol(&auts[0], &auts[1]))
			},
		},
		witness_spec(
			"is_included_epsilon_as_symbol_witness",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_is_included_epsilon_as_symbol_antichains_witness,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				RustOut::Words(witness_words(
					inclusion::is_included_epsilon_as_symbol_with_witness(&auts[0], &auts[1]),
				))
			},
		),
		witness_spec(
			"is_included_epsilon_as_symbol_witness_valid",
			|auts| {
				CppOut::Words(cpp_witness(
					mcb_is_included_epsilon_as_symbol_antichains_witness_valid,
					&auts[0],
					&auts[1],
				))
			},
			|auts| {
				let run = inclusion::is_included_epsilon_as_symbol_with_witness(&auts[0], &auts[1]);
				let Some(run) = run else {
					return RustOut::Words(vec![0]);
				};
				assert!(
					auts[0].is_in_lang(&run.word, false) && !auts[1].is_in_lang(&run.word, false),
					"invalid antichain witness"
				);
				RustOut::Words(vec![1, 1])
			},
		),
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = hkc_witness_specs();
	specs.extend(epsilon_as_symbol_specs());
	specs.extend(base_specs());
	specs.extend(universality_specs());
	specs
}

fn base_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "is_included",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool2(mcb_is_included, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(inclusion::is_included(&auts[0], &auts[1])),
		},
		OpSpec {
			name: "are_equivalent",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool2(mcb_are_equivalent, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(inclusion::are_equivalent(&auts[0], &auts[1])),
		},
		OpSpec {
			name: "is_included_witness",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_witness(mcb_is_included_witness, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Words(witness_words(inclusion::is_included_with_witness(
					&auts[0], &auts[1],
				)))
			},
		},
		OpSpec {
			name: "are_equivalent_witness",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_witness(mcb_are_equivalent_witness, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Words(witness_words(inclusion::are_equivalent_with_witness(
					&auts[0], &auts[1],
				)))
			},
		},
		OpSpec {
			name: "intersection_witness",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_witness(mcb_intersection_witness, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Words(witness_words(
					product::intersection_witness(&auts[0], &auts[1], EPSILON).map(|word| Run {
						word,
						path: Vec::new(),
					}),
				))
			},
		},
		OpSpec {
			name: "get_accepting_run",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_unary_witness(mcb_get_accepting_run, &auts[0])),
			rust: |auts| RustOut::Words(witness_words(auts[0].get_accepting_run())),
		},
	]
}

fn universality_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			// The alphabet, the symbols on the transitions, is computed inside the timed region on both sides.
			name: "is_universal",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_universal, &auts[0])),
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				RustOut::Bool(inclusion::is_universal(&auts[0], &alphabet))
			},
		},
		OpSpec {
			name: "universality_counterexample",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(cpp_unary_witness(mcb_universality_counterexample, &auts[0])),
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				RustOut::Words(witness_words(
					inclusion::universality_counterexample(&auts[0], &alphabet).map(|word| Run {
						word,
						path: Vec::new(),
					}),
				))
			},
		},
		OpSpec {
			name: "is_universal_naive_dispatch",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_universal_naive_dispatch, &auts[0])),
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				RustOut::Bool(inclusion::is_universal_with(
					&auts[0],
					&alphabet,
					inclusion::UniversalityAlgorithm::Naive,
				))
			},
		},
		OpSpec {
			name: "universality_counterexample_naive",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				CppOut::Words(cpp_unary_witness(
					mcb_universality_counterexample_naive,
					&auts[0],
				))
			},
			rust: |auts| {
				let alphabet = inclusion::used_symbols(&auts[0].delta);
				RustOut::Words(witness_words(
					inclusion::universality_counterexample_with(
						&auts[0],
						&alphabet,
						inclusion::UniversalityAlgorithm::Naive,
					)
					.map(|word| Run {
						word,
						path: Vec::new(),
					}),
				))
			},
		},
	]
}
