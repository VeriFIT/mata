use mata_core::ops::determinize::DeterminizationReduction;
use mata_core::ops::four_russians::{self, FourRussiansOptions};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, RawNfa, nfa1};

unsafe extern "C" {
	fn mcb_determinize(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_determinize_block_size(aut: *const RawNfa, block_size: u32) -> *mut RawNfa;
	fn mcb_determinize_adaptive_block_size(aut: *const RawNfa, block_size: u32) -> *mut RawNfa;
	fn mcb_determinize_callback(aut: *const RawNfa) -> *mut RawNfa;
}

/// `algorithms::determinize_four_russians(aut, {.block_size = ..., .reduction = ...})` on both sides.
macro_rules! block_size_spec {
	($size:literal) => {
		block_size_spec!(
			concat!("determinize_block", stringify!($size)),
			mcb_determinize_block_size,
			$size,
			None,
			&["trim"]
		)
	};
	($name:expr, $glue:ident, $block_size:literal, $reduction:ident, $prepare:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: $prepare,
			cpp: |auts| {
				// SAFETY: the automaton is alive.
				CppOut::Nfa(CppNfa::from_raw(unsafe {
					$glue(auts[0].as_ptr(), $block_size)
				}))
			},
			rust: |auts| {
				RustOut::Nfa(four_russians::determinize_four_russians_with(
					&auts[0],
					&FourRussiansOptions {
						block_size: $block_size,
						reduction: DeterminizationReduction::$reduction,
					},
				))
			},
		}
	};
}

pub(super) fn specs() -> Vec<OpSpec> {
	let spec = |name, prepare| OpSpec {
		name,
		arity: 1,
		mutates: false,
		prepare,
		cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize, &auts[0])),
		rust: |auts| RustOut::Nfa(four_russians::determinize_four_russians(&auts[0])),
	};
	vec![
		spec("determinize", &["trim"]),
		// The inputs that are not already deterministic, which the fast path copies.
		spec("determinize_skipdet", &["trim", "skip_deterministic"]),
		OpSpec {
			name: "determinize_callback",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_determinize_callback, &auts[0])),
			rust: |auts| {
				let mut discoveries = 0;
				RustOut::Nfa(four_russians::determinize_four_russians_with_callback(
					&auts[0],
					|_, _, _| {
						discoveries += 1;
						discoveries < 8
					},
				))
			},
		},
		block_size_spec!(1),
		block_size_spec!(2),
		block_size_spec!(4),
		block_size_spec!(8),
		block_size_spec!(16),
		block_size_spec!(32),
		block_size_spec!(64),
		// The pruned construction of the reductions with a fixed block size.
		block_size_spec!(
			"determinize_adaptive_block8",
			mcb_determinize_adaptive_block_size,
			8,
			Adaptive,
			&[]
		),
	]
}
