use mata_core::ops::{inclusion, misc};
use mata_core::{Nfa, State, Symbol};

use super::{CppOut, OpSpec, RustOut};
use crate::cpp::{CppNfa, RawNfa, bool1, bool2, in_place1, nfa1, nfa2, take_words, words1};

unsafe extern "C" {
	fn mcb_as_dfa(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_as_dfa_owned(aut: *mut RawNfa) -> *mut RawNfa;
	fn mcb_is_flat(aut: *const RawNfa) -> i32;
	fn mcb_clear_nfa(aut: *mut RawNfa) -> i32;
	fn mcb_add_state_at(aut: *mut RawNfa) -> i32;
	fn mcb_insert_word(aut: *mut RawNfa) -> i32;
	fn mcb_insert_word_to_new(aut: *mut RawNfa) -> i32;
	fn mcb_is_identical(lhs: *const RawNfa, rhs: *const RawNfa) -> i32;
	fn mcb_is_identical_self(aut: *const RawNfa) -> i32;
	fn mcb_has_epsilon_label(aut: *const RawNfa) -> i32;
	fn mcb_get_symbols_to_work_with(aut: *const RawNfa, len: *mut usize) -> *mut u32;
	fn mcb_unify_initial(aut: *mut RawNfa) -> i32;
	fn mcb_unify_initial_forced(aut: *mut RawNfa) -> i32;
	fn mcb_unify_final(aut: *mut RawNfa) -> i32;
	fn mcb_unify_final_forced(aut: *mut RawNfa) -> i32;
	fn mcb_is_complete(aut: *const RawNfa) -> i32;
	fn mcb_get_one_letter_aut(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_is_minimal(aut: *const RawNfa) -> i32;
	fn mcb_concatenate_cube(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_complement_brzozowski(aut: *const RawNfa) -> *mut RawNfa;
	fn mcb_union_det_complete(lhs: *const RawNfa, rhs: *const RawNfa) -> *mut RawNfa;
	fn mcb_add_state(aut: *mut RawNfa) -> i32;
	fn mcb_make_complete(aut: *mut RawNfa) -> i32;
	fn mcb_swap_final_nonfinal(aut: *mut RawNfa) -> i32;
	fn mcb_is_deterministic(aut: *const RawNfa) -> i32;
	fn mcb_nfa_post(aut: *const RawNfa, len: *mut usize) -> *mut u32;
}

/// libmata's default symbol of `Nfa::get_one_letter_aut`.
const ONE_LETTER: mata_core::Symbol = b'x' as mata_core::Symbol;

fn unify_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "unify_initial",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_unify_initial, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_initial(false);
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "unify_initial_forced",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_unify_initial_forced, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_initial(true);
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "unify_final",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_unify_final, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_final(false);
				RustOut::InPlace
			},
		},
		OpSpec {
			name: "unify_final_forced",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1(mcb_unify_final_forced, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_final(true);
				RustOut::InPlace
			},
		},
	]
}

fn gap_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "as_dfa",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_as_dfa, &auts[0])),
			rust: |auts| RustOut::Nfa(misc::as_dfa(&auts[0])),
		},
		OpSpec {
			name: "as_dfa_owned",
			arity: 1,
			mutates: false,
			prepare: &["trim"],
			cpp: |auts| {
				// SAFETY: the automaton is alive and this run owns its fresh copy.
				CppOut::Nfa(CppNfa::from_raw(unsafe {
					mcb_as_dfa_owned(auts[0].as_mut_ptr())
				}))
			},
			rust: |auts| RustOut::Nfa(misc::as_dfa_owned(std::mem::take(&mut auts[0]))),
		},
		OpSpec {
			name: "is_flat",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_flat, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_flat()),
		},
		OpSpec {
			name: "get_symbols_to_work_with",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Words(words1(mcb_get_symbols_to_work_with, &auts[0])),
			rust: |auts| RustOut::Words(auts[0].get_symbols_to_work_with()),
		},
	]
}

const PROBE_WORD: [Symbol; 512] = [97; 512];

macro_rules! mutation_spec {
	($name:literal, $cpp:ident, $nfa:ident, $body:expr) => {
		OpSpec {
			name: $name,
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				in_place1($cpp, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				let $nfa = &mut auts[0];
				$body;
				RustOut::InPlace
			},
		}
	};
}

fn state_specs() -> [OpSpec; 7] {
	[
		mutation_spec!("clear_nfa", mcb_clear_nfa, aut, aut.clear()),
		mutation_spec!(
			"add_state_at",
			mcb_add_state_at,
			aut,
			aut.add_state_at(aut.num_states() as State + 63)
		),
		mutation_spec!("insert_word", mcb_insert_word, aut, {
			aut.add_state_at(0);
			aut.insert_word(0, &PROBE_WORD, 0);
		}),
		mutation_spec!("insert_word_to_new", mcb_insert_word_to_new, aut, {
			aut.add_state_at(0);
			aut.insert_word_to_new(0, &PROBE_WORD);
		}),
		OpSpec {
			name: "is_identical",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool2(mcb_is_identical, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(auts[0].is_identical(&auts[1])),
		},
		OpSpec {
			name: "is_identical_self",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_identical_self, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_identical(&auts[0])),
		},
		OpSpec {
			name: "has_epsilon_label",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_has_epsilon_label, &auts[0])),
			rust: |auts| {
				RustOut::Bool(auts[0].delta.posts().iter().any(|post| {
					post.last()
						.is_some_and(|symbol_post| Nfa::is_epsilon(symbol_post.symbol))
				}))
			},
		},
	]
}

/// Direct public API operations with no dedicated wrapper: growing the automaton, completing it,
/// flipping finals, and determinism.
fn direct_api_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "post_symbol",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: both pointers are live; the returned buffer is owned.
				let words = unsafe { mcb_nfa_post(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let aut = &auts[0];
				let symbol = aut
					.delta
					.posts()
					.iter()
					.flat_map(|post| post.iter())
					.next()
					.map_or(0, |post| post.symbol);
				RustOut::Words(aut.get_successors(0, symbol).iter().copied().collect())
			},
		},
		mutation_spec!("add_state", mcb_add_state, aut, {
			aut.add_state();
		}),
		mutation_spec!("make_complete", mcb_make_complete, aut, {
			let symbols = inclusion::used_symbols(&aut.delta);
			aut.make_complete(&symbols, None);
		}),
		mutation_spec!("swap_final_nonfinal", mcb_swap_final_nonfinal, aut, {
			aut.swap_final_nonfinal();
		}),
		OpSpec {
			name: "is_deterministic",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_deterministic, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_deterministic()),
		},
	]
}

pub(super) fn specs() -> Vec<OpSpec> {
	let mut specs = unify_specs();
	specs.extend(direct_api_specs());
	specs.extend(gap_specs());
	specs.extend(state_specs());
	specs.extend([
		OpSpec {
			name: "get_one_letter_aut",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_get_one_letter_aut, &auts[0])),
			rust: |auts| RustOut::Nfa(auts[0].get_one_letter_aut(ONE_LETTER)),
		},
		OpSpec {
			// The alphabet, the symbols on the transitions, is computed inside the timed region on both sides.
			name: "is_complete",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_complete, &auts[0])),
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Bool(
					aut.is_complete(&inclusion::used_symbols(&aut.delta))
						.expect("the alphabet holds every transition symbol"),
				)
			},
		},
		OpSpec {
			name: "is_minimal",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(bool1(mcb_is_minimal, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_minimal()),
		},
		OpSpec {
			// `concatenate_nth_power` with the power 3: one multiplication of each kind.
			name: "concatenate_cube",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_concatenate_cube, &auts[0])),
			rust: |auts| RustOut::Nfa(misc::concatenate_nth_power(&auts[0], 3)),
		},
		OpSpec {
			name: "complement_brzozowski",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nfa(nfa1(mcb_complement_brzozowski, &auts[0])),
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Nfa(misc::complement_brzozowski(
					aut,
					&inclusion::used_symbols(&aut.delta),
				))
			},
		},
		OpSpec {
			// The operands are made complete DFAs, each over its own symbols, outside the timed region.
			name: "union_det_complete",
			arity: 2,
			mutates: false,
			prepare: &["determinize", "make_complete"],
			cpp: |auts| CppOut::Nfa(nfa2(mcb_union_det_complete, &auts[0], &auts[1])),
			rust: |auts| {
				RustOut::Nfa(
					misc::union_det_complete(&auts[0], &auts[1])
						.expect("the operands are complete DFAs"),
				)
			},
		},
	]);
	specs
}
