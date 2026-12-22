use mata_core::Nfa;
use mata_core::ops::abstraction::{
	Direction, Granularity, Languages, collapse_by_length, collapse_by_predicates,
};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_collapse_by_length(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_collapse_by_length_traces_backward(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_collapse_by_predicates(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_collapse_by_predicates_languages_backward(aut: *const RawNfa) -> *mut RawNfa;
}

/// The bound of the finite-length abstraction.
const LENGTH: usize = 3;

// The bad-language predicate from tests/nfa/nfa.cc: (a|b)*b(a|b), with corpus symbols 0 and 1.
fn penultimate_one() -> Nfa {
	let mut predicate = Nfa::with_states(3);
	predicate.initial.insert(0);
	predicate.final_.insert(2);
	for symbol in [0, 1] {
		predicate.add_transition(0, symbol, 0);
		predicate.add_transition(1, symbol, 2);
	}
	predicate.add_transition(0, 1, 1);
	predicate
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "collapse_by_length",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_collapse_by_length, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(collapse_by_length(
					&auts[0],
					LENGTH,
					Languages::Words,
					Direction::Forward,
				))
			},
		},
		OpSpec {
			name: "collapse_by_length_traces_backward",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_collapse_by_length_traces_backward, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(collapse_by_length(
					&auts[0],
					LENGTH,
					Languages::Traces,
					Direction::Backward,
				))
			},
		},
		OpSpec {
			name: "collapse_by_predicates",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_collapse_by_predicates, &auts[0])),
			rust: |auts| {
				RustOut::Nfa(collapse_by_predicates(
					&auts[0],
					&[&penultimate_one()],
					Granularity::States,
					Direction::Forward,
				))
			},
		},
		OpSpec {
			name: "collapse_by_predicates_languages_backward",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				CppOut::Nfa(nfa1(
					mcb_collapse_by_predicates_languages_backward,
					&auts[0],
				))
			},
			rust: |auts| {
				RustOut::Nfa(collapse_by_predicates(
					&auts[0],
					&[&penultimate_one()],
					Granularity::Languages,
					Direction::Backward,
				))
			},
		},
	]
}
