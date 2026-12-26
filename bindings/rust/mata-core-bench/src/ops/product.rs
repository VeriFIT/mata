use mata_core::EPSILON;
use mata_core::ops::product::{self, ProductFinalStateCondition};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, bool2, nfa2, take_words};

unsafe extern "C" {
	fn mcb_intersection(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawNfa;
	fn mcb_product_with_map(lhs: *const RawNfa, rhs: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_is_intersection_empty(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_product_or(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawNfa;
}

pub(super) fn specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "intersection",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_intersection, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(product::intersection(&auts[0], &auts[1])),
		},
		OpSpec {
			name: "product_with_map",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: both operands and the output length live until the call returns.
				let words = unsafe {
					mcb_product_with_map(auts[0].as_ptr(), auts[1].as_ptr(), &raw mut len)
				};
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let (lhs, rhs) = (&auts[0], &auts[1]);
				let (_, map) = product::product_by_with_state_map(
					lhs,
					rhs,
					|l, r| lhs.final_.contains(l) && rhs.final_.contains(r),
					Some(EPSILON),
				);
				RustOut::Words(
					map.operand_pairs()
						.iter()
						.flat_map(|&(l, r)| [l, r])
						.collect(),
				)
			},
		},
		OpSpec {
			name: "is_intersection_empty",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool2(mcb_is_intersection_empty, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(product::is_intersection_empty(&auts[0], &auts[1], EPSILON)),
		},
		OpSpec {
			name: "product_or",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_product_or, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Nfa(product::product(
					&auts[0],
					&auts[1],
					ProductFinalStateCondition::Or,
					EPSILON,
				))
			},
		},
	]
}
