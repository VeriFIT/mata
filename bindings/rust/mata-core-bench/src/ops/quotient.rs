use mata_core::EPSILON;
use mata_core::ops::quotient;

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, nfa2};

unsafe extern "C" {
	fn mcb_left_quotient(nfa: *const RawNfa, prefixes: *const RawNfa) -> *mut RawNfa;
	fn mcb_right_quotient(nfa: *const RawNfa, suffixes: *const RawNfa) -> *mut RawNfa;
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			// The quotient of the first automaton by the second, with libmata's default first epsilon.
			name: "left_quotient",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_left_quotient, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(quotient::left_quotient(&auts[0], &auts[1], EPSILON)),
		},
		OpSpec {
			name: "right_quotient",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_right_quotient, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(quotient::right_quotient(&auts[0], &auts[1], EPSILON)),
		},
	]
}
