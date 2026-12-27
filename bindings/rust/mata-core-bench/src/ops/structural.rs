use mata_core::ops::structural;
use mata_core::{EPSILON, Nfa, SparseSet, State, Symbol};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{RawNfa, bool1, in_place1, nfa1, nfa2, take_words};

unsafe extern "C" {
	fn mcb_trim(aut: *mut RawNfa) -> i32;
	fn mcb_trim_with_renaming(aut: *mut RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_trim_between(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_revert(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_union_nondet(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawNfa;
	fn mcb_concatenate(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawNfa;
	fn mcb_concatenate_eps(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		epsilon: u32,
		use_epsilon: u8,
	) -> *mut RawNfa;
	fn mcb_concatenate_with_renamings(
		lhs: *const RawNfa,
		rhs: *const RawNfa,
		epsilon: u32,
		use_epsilon: u8,
		maps: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNfa;
	fn mcb_concatenate_in_place(lhs: *mut RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_remove_epsilon_copy(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_remove_epsilon(aut: *mut RawNfa) -> i32;
	fn mcb_is_lang_empty(aut: *const RawNfa) -> i32;
	fn mcb_is_acyclic(aut: *const RawNfa) -> i32;
	fn mcb_complement_deterministic(aut: *mut RawNfa) -> i32;
}

/// A connecting symbol that no corpus automaton uses, for the non-default-epsilon concatenation.
const OTHER_EPSILON: Symbol = 1 << 30;

/// Calls a `mcb` glue that takes two automata plus the epsilon symbol and its keep/drop flag.
fn nfa2_eps(
	op: unsafe extern "C" fn(*const RawNfa, *const RawNfa, u32, u8) -> *mut RawNfa,
	lhs: &super::CppNfa,
	rhs: &super::CppNfa,
	epsilon: Symbol,
	use_epsilon: bool,
) -> super::CppNfa {
	// SAFETY: both inputs are alive; the result is owned and freed by `CppNfa`.
	super::CppNfa::from_raw(unsafe {
		op(lhs.as_ptr(), rhs.as_ptr(), epsilon, u8::from(use_epsilon))
	})
}

fn cpp_concatenate_with_renamings(
	lhs: &super::CppNfa,
	rhs: &super::CppNfa,
	epsilon: Symbol,
	use_epsilon: bool,
) -> CppOut {
	let mut maps = std::ptr::null_mut();
	let mut len = 0;
	// SAFETY: both inputs are alive; the glue returns owned automaton and map allocations.
	let aut = super::CppNfa::from_raw(unsafe {
		mcb_concatenate_with_renamings(
			lhs.as_ptr(),
			rhs.as_ptr(),
			epsilon,
			u8::from(use_epsilon),
			&raw mut maps,
			&raw mut len,
		)
	});
	CppOut::NfaWithMap(aut, take_words(maps, len))
}

fn rust_concatenate_with_renamings(
	lhs: &Nfa,
	rhs: &Nfa,
	epsilon: Symbol,
	use_epsilon: bool,
) -> RustOut {
	let (aut, lhs_map, rhs_map) =
		structural::concatenate_eps_with_renamings(lhs, rhs, epsilon, use_epsilon);
	let mut maps = Vec::with_capacity(1 + lhs_map.len() + rhs_map.len());
	maps.push(lhs_map.len() as u32);
	maps.extend(lhs_map);
	maps.extend(rhs_map);
	RustOut::NfaWithMap(aut, maps)
}

/// The symbols of the transitions, sorted and unique, computed as the glue computes them.
fn used_symbols(aut: &Nfa) -> Vec<Symbol> {
	let mut symbols: Vec<Symbol> = aut
		.delta
		.posts()
		.iter()
		.flat_map(|post| post.iter().map(|symbol_post| symbol_post.symbol))
		.collect();
	symbols.sort_unstable();
	symbols.dedup();
	symbols
}

fn trim_between_first_and_last(aut: &Nfa) -> Nfa {
	let mut initial = SparseSet::new();
	let mut final_ = SparseSet::new();
	if let Some(last) = aut.num_states().checked_sub(1) {
		initial.insert(0);
		final_.insert(last as State);
	}
	aut.trim_between(Some(&initial), Some(&final_)).0
}

fn trim_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "trim",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_trim, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].trim();
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "trim_with_renaming",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the benchmark owns the mutable input and the glue writes the array length.
				let words = unsafe { mcb_trim_with_renaming(auts[0].as_mut_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(auts[0].trim_with_renaming()),
		},
		OpSpec {
			name: "trim_between",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_trim_between, &auts[0])),
			rust: |auts| RustOut::Nfa(trim_between_first_and_last(&auts[0])),
		},
		OpSpec {
			name: "revert",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_revert, &auts[0])),
			rust: |auts| RustOut::Nfa(structural::revert(&auts[0])),
		},
		OpSpec {
			name: "union_nondet",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_union_nondet, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(structural::union_nondet(&auts[0], &auts[1])),
		},
	]
}

/// The concatenations with an explicit connecting epsilon symbol.
fn concatenate_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "concatenate",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_concatenate, &auts[0], &auts[1])),
			rust: |auts| RustOut::Nfa(structural::concatenate(&auts[0], &auts[1])),
		},
		OpSpec {
			// Like `concatenate`, but the connecting transitions over EPSILON stay in the result.
			name: "concatenate_eps",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				CppOut::Nfa(nfa2_eps(
					mcb_concatenate_eps,
					&auts[0],
					&auts[1],
					EPSILON,
					true,
				))
			},
			rust: |auts| {
				RustOut::Nfa(structural::concatenate_eps(
					&auts[0], &auts[1], EPSILON, true,
				))
			},
		},
		OpSpec {
			// A non-default connecting symbol, far above any alphabet the corpus uses.
			name: "concatenate_eps_other_symbol",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				CppOut::Nfa(nfa2_eps(
					mcb_concatenate_eps,
					&auts[0],
					&auts[1],
					OTHER_EPSILON,
					true,
				))
			},
			rust: |auts| {
				RustOut::Nfa(structural::concatenate_eps(
					&auts[0],
					&auts[1],
					OTHER_EPSILON,
					true,
				))
			},
		},
		OpSpec {
			name: "concatenate_in_place",
			arity: 2,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the left input is live and uniquely borrowed; the right input stays alive.
				let status =
					unsafe { mcb_concatenate_in_place(auts[0].as_mut_ptr(), auts[1].as_ptr()) };
				assert_eq!(status, 0);
				CppOut::InPlace
			},
			rust: |auts| {
				let (lhs, rhs) = auts.split_first_mut().expect("two operands");
				lhs.concatenate(&rhs[0]);
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "concatenate_with_renamings",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_concatenate_with_renamings(&auts[0], &auts[1], EPSILON, false),
			rust: |auts| rust_concatenate_with_renamings(&auts[0], &auts[1], EPSILON, false),
		},
		OpSpec {
			name: "concatenate_eps_other_symbol_remove_with_renamings",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_concatenate_with_renamings(&auts[0], &auts[1], OTHER_EPSILON, false),
			rust: |auts| rust_concatenate_with_renamings(&auts[0], &auts[1], OTHER_EPSILON, false),
		},
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = trim_specs();
	specs.extend(concatenate_specs());
	specs.extend([
		OpSpec {
			name: "remove_epsilon",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_remove_epsilon, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].remove_epsilon(EPSILON);
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "remove_epsilon_copy",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_remove_epsilon_copy, &auts[0])),
			rust: |auts| RustOut::Nfa(structural::remove_epsilon(&auts[0], EPSILON)),
		},
		OpSpec {
			name: "is_lang_empty",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_lang_empty, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_lang_empty()),
		},
		OpSpec {
			name: "is_acyclic",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_acyclic, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_acyclic()),
		},
		OpSpec {
			name: "complement_deterministic",
			arity: 1,
			mutates: true,
			prepare: &["determinize", "trim"],
			cpp: |auts| {
				in_place1(mcb_complement_deterministic, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				let symbols = used_symbols(&auts[0]);
				auts[0].complement_deterministic(&symbols, None);
				RustOut::InPlace
			},
		},
	]);
	specs
}
