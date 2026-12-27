use mata_core::ops::{nft_levels, nft_structural};
use mata_core::{DONT_CARE, EPSILON, JumpMode, Nft, State, Symbol};

use super::{NftSpec, REQUIRE_EQUAL_LEVELS, RustOut};
use crate::cpp::{
	CppNfa, CppNft, RawNfa, RawNft, nft_bool1, nft_bool2, nft_in_place1, nft1, take_words,
};
use crate::ops::CppOut;

unsafe extern "C" {
	fn mcb_nft_trim(aut: *mut RawNft) -> i32;
	fn mcb_nft_trim_reachable(aut: *mut RawNft) -> i32;
	fn mcb_nft_trim_with_renaming(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_trim_reachable_with_renaming(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_unwind_jumps(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_unwind_jumps_concrete(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_unwind_jumps_append(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_unwind_jumps_no_jump(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_wind_jumps(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_wind_jumps_append(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_unwind_jumps_in_place(aut: *mut RawNft) -> i32;
	fn mcb_nft_unwind_jumps_in_place_concrete(aut: *mut RawNft) -> i32;
	fn mcb_nft_unwind_jumps_in_place_append(aut: *mut RawNft) -> i32;
	fn mcb_nft_unwind_jumps_in_place_no_jump(aut: *mut RawNft) -> i32;
	fn mcb_nft_wind_jumps_in_place(aut: *mut RawNft) -> i32;
	fn mcb_nft_wind_jumps_in_place_append(aut: *mut RawNft) -> i32;
	fn mcb_nft_unify_initial(aut: *mut RawNft) -> i32;
	fn mcb_nft_unify_final(aut: *mut RawNft) -> i32;
	fn mcb_nft_unify_initial_force(aut: *mut RawNft) -> i32;
	fn mcb_nft_unify_final_force(aut: *mut RawNft) -> i32;
	fn mcb_nft_is_deterministic(aut: *const RawNft) -> i32;
	fn mcb_nft_contains_jumps(aut: *const RawNft) -> i32;
	fn mcb_nft_count_level_zero(aut: *const RawNft) -> u64;
	fn mcb_nft_post(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_is_epsilon(aut: *const RawNft) -> i32;
	fn mcb_nft_revert(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_union_nondet(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_unite_nondet_with(lhs: *mut RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_union_nondet_move(lhs: *mut RawNft, rhs: *mut RawNft) -> *mut RawNft;
	fn mcb_nft_unite_nondet_with_move(lhs: *mut RawNft, rhs: *mut RawNft) -> i32;
	fn mcb_nft_concatenate_eps_move(
		lhs: *mut RawNft,
		rhs: *mut RawNft,
		use_epsilon: bool,
	) -> *mut RawNft;
	fn mcb_nft_concatenate_in_place_move(lhs: *mut RawNft, rhs: *mut RawNft) -> i32;
	fn mcb_nft_remove_epsilon(aut: *mut RawNft) -> i32;
	fn mcb_nft_remove_epsilon_concrete(aut: *mut RawNft) -> i32;
	fn mcb_nft_remove_epsilon_copy(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_has_epsilon_cycle(aut: *const RawNft) -> i32;
	fn mcb_nft_concatenate(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_concatenate_with_renamings(
		lhs: *const RawNft,
		rhs: *const RawNft,
		map: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNft;
	fn mcb_nft_concatenate_eps(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_concatenate_eps_concrete(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_concatenate_eps_concrete_remove(
		lhs: *const RawNft,
		rhs: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_concatenate_nth_power(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_concatenate_in_place(lhs: *mut RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_insert_level(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_insert_levels(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_insert_levels_repeat(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_invert_levels(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_invert_levels_append(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_make_complete(aut: *mut RawNft) -> i32;
	fn mcb_nft_make_complete_sinks(aut: *mut RawNft) -> i32;
	fn mcb_nft_is_complete(aut: *const RawNft) -> i32;
	fn mcb_nft_get_one_letter_aut(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_get_one_letter_aut_keep_1(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_is_lang_empty(aut: *const RawNft) -> i32;
	fn mcb_nft_get_accepting_run(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_mk_epsilon_closure(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_clear(aut: *mut RawNft) -> i32;
	fn mcb_nft_is_identical(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_get_symbols_to_work_with(aut: *const RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_to_nfa_copy(aut: *const RawNft) -> *mut RawNfa;
	fn mcb_nft_to_nfa_move(aut: *mut RawNft) -> *mut RawNfa;
	fn mcb_nft_to_nfa_update_copy(aut: *const RawNft) -> *mut RawNfa;
	fn mcb_nft_to_nfa_update_copy_append(aut: *const RawNft) -> *mut RawNfa;
	fn mcb_nft_to_nfa_update_move(aut: *mut RawNft) -> *mut RawNfa;
	fn mcb_nft_to_nfa_update_move_append(aut: *mut RawNft) -> *mut RawNfa;
}

/// A glue operation from two transducers to a transducer.
type NftOf2 = unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawNft;
/// A glue operation that changes its first transducer by the second; returns 0, or -1 when libmata threw.
type NftInPlaceOf2 = unsafe extern "C" fn(*mut RawNft, *const RawNft) -> i32;

/// Calls `op` on the first two transducers of `auts`.
fn nft_of2(op: NftOf2, auts: &[CppNft]) -> CppNft {
	// SAFETY: both are alive.
	CppNft::from_raw(unsafe { op(auts[0].as_ptr(), auts[1].as_ptr()) })
}

/// Calls `op` on the first two transducers of `auts`, changing the first.
fn nft_in_place_of2(op: NftInPlaceOf2, auts: &mut [CppNft]) {
	let (lhs, rhs) = auts.split_at_mut(1);
	// SAFETY: both are alive, distinct, and the first is borrowed mutably.
	let status = unsafe { op(lhs[0].as_mut_ptr(), rhs[0].as_ptr()) };
	assert!(status == 0, "libmata threw");
}

/// The symbols of the transitions of `aut`, sorted and unique.
fn used_symbols(aut: &Nft) -> Vec<Symbol> {
	let mut symbols: Vec<Symbol> = aut
		.aut
		.delta
		.posts()
		.iter()
		.flat_map(|post| post.iter().map(|symbol_post| symbol_post.symbol))
		.collect();
	symbols.sort_unstable();
	symbols.dedup();
	symbols
}

/// The last state of each level of `aut`; empty when a level has none.
fn last_state_of_each_level(aut: &Nft) -> Vec<State> {
	let mut sinks = vec![State::MAX; aut.levels.num_levels];
	for state in 0..aut.num_states() as State {
		sinks[aut.levels.get(state) as usize] = state;
	}
	if sinks.contains(&State::MAX) {
		sinks.clear();
	}
	sinks
}

/// Every level of `aut` followed by a new one.
fn interleaved_mask(aut: &Nft) -> Vec<bool> {
	(0..aut.levels.num_levels)
		.flat_map(|_| [false, true])
		.collect()
}

/// The abstract symbol of libmata's `Nft::get_one_letter_aut` by default.
const ONE_LETTER: Symbol = b'x' as Symbol;
const CONCRETE_EPSILON: Symbol = b'A' as Symbol;
const CONCRETE_REPLACEMENTS: &[Symbol] = &[b'A' as Symbol, b'B' as Symbol];

macro_rules! in_place_spec {
	($name:literal, $prepare:expr, $cpp:path, |$aut:ident| $rust:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: true,
			prepare: $prepare,
			cpp: |auts| {
				nft_in_place1($cpp, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				let $aut = &mut auts[0];
				$rust;
				RustOut::InPlace
			},
		}
	};
}

pub(super) fn specs() -> Vec<NftSpec> {
	[
		trim_specs(),
		jump_specs(),
		jump_in_place_specs(),
		unify_specs(),
		trim_map_specs(),
		structural_specs(),
		language_specs(),
		convenience_specs(),
		conversion_specs(),
		one_letter_specs(),
		binary_specs(),
		move_specs(),
		concatenate_eps_specs(),
		level_specs(),
	]
	.concat()
}

fn trim_specs() -> Vec<NftSpec> {
	vec![
		in_place_spec!("nft_trim", &[], mcb_nft_trim, |aut| aut.trim()),
		in_place_spec!(
			"nft_trim_reachable",
			&["skip_unreachable"],
			mcb_nft_trim_reachable,
			|aut| aut.trim_reachable()
		),
	]
}

fn trim_map_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_trim_with_renaming",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| cpp_trim_map(mcb_nft_trim_with_renaming, &mut auts[0]),
			rust: |auts| RustOut::NftWithMap(None, auts[0].trim_with_renaming()),
		},
		NftSpec {
			name: "nft_trim_reachable_with_renaming",
			arity: 1,
			mutates: true,
			prepare: &["skip_unreachable"],
			cpp: |auts| cpp_trim_map(mcb_nft_trim_reachable_with_renaming, &mut auts[0]),
			rust: |auts| RustOut::NftWithMap(None, auts[0].trim_reachable_with_renaming()),
		},
	]
}

fn cpp_trim_map(
	op: unsafe extern "C" fn(*mut RawNft, *mut usize) -> *mut u32,
	aut: &mut CppNft,
) -> CppOut {
	let mut len = 0;
	// SAFETY: the NFT is live and uniquely borrowed, and the glue sets `len`.
	let words = unsafe { op(aut.as_mut_ptr(), &raw mut len) };
	CppOut::NftWithMap(None, take_words(words, len))
}

fn jump_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_unwind_jumps",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_unwind_jumps, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_unwind_jumps_concrete",
			arity: 1,
			mutates: false,
			prepare: &["dont_care_first_symbol"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_unwind_jumps_concrete, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.unwind_jumps(CONCRETE_REPLACEMENTS, JumpMode::RepeatSymbol)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_unwind_jumps_append",
			arity: 1,
			mutates: false,
			prepare: &["dont_care_first_symbol", "wind_jumps"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_unwind_jumps_append, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.unwind_jumps(CONCRETE_REPLACEMENTS, JumpMode::AppendDontCares)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_unwind_jumps_no_jump",
			arity: 1,
			mutates: false,
			prepare: &["dont_care_first_symbol", "wind_jumps"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_unwind_jumps_no_jump, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.unwind_jumps(CONCRETE_REPLACEMENTS, JumpMode::NoJump)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_wind_jumps",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_wind_jumps, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.wind_jumps(JumpMode::RepeatSymbol)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_wind_jumps_append",
			arity: 1,
			mutates: false,
			prepare: &["dont_care_first_symbol"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_wind_jumps_append, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					auts[0]
						.wind_jumps(JumpMode::AppendDontCares)
						.expect("valid levels"),
				)
			},
		},
	]
}

fn jump_in_place_specs() -> Vec<NftSpec> {
	vec![
		in_place_spec!(
			"nft_unwind_jumps_in_place",
			&[],
			mcb_nft_unwind_jumps_in_place,
			|aut| aut
				.unwind_jumps_in_place(&[DONT_CARE], JumpMode::RepeatSymbol)
				.expect("valid levels")
		),
		in_place_spec!(
			"nft_unwind_jumps_in_place_concrete",
			&["dont_care_first_symbol"],
			mcb_nft_unwind_jumps_in_place_concrete,
			|aut| aut
				.unwind_jumps_in_place(CONCRETE_REPLACEMENTS, JumpMode::RepeatSymbol)
				.expect("valid levels")
		),
		in_place_spec!(
			"nft_unwind_jumps_in_place_append",
			&["dont_care_first_symbol", "wind_jumps"],
			mcb_nft_unwind_jumps_in_place_append,
			|aut| aut
				.unwind_jumps_in_place(CONCRETE_REPLACEMENTS, JumpMode::AppendDontCares)
				.expect("valid levels")
		),
		in_place_spec!(
			"nft_unwind_jumps_in_place_no_jump",
			&["dont_care_first_symbol", "wind_jumps"],
			mcb_nft_unwind_jumps_in_place_no_jump,
			|aut| aut
				.unwind_jumps_in_place(CONCRETE_REPLACEMENTS, JumpMode::NoJump)
				.expect("valid levels")
		),
		in_place_spec!(
			"nft_wind_jumps_in_place",
			&[],
			mcb_nft_wind_jumps_in_place,
			|aut| aut
				.wind_jumps_in_place(JumpMode::RepeatSymbol)
				.expect("valid levels")
		),
		in_place_spec!(
			"nft_wind_jumps_in_place_append",
			&["dont_care_first_symbol"],
			mcb_nft_wind_jumps_in_place_append,
			|aut| aut
				.wind_jumps_in_place(JumpMode::AppendDontCares)
				.expect("valid levels")
		),
	]
}

fn unify_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_unify_initial",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_unify_initial, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_initial(false);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_unify_final",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_unify_final, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_final(false);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_unify_initial_force",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_unify_initial_force, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_initial(true);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_unify_final_force",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_unify_final_force, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].unify_final(true);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_is_deterministic",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool1(mcb_nft_is_deterministic, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_deterministic()),
		},
		NftSpec {
			name: "nft_contains_jumps",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool1(mcb_nft_contains_jumps, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].contains_jump_transitions()),
		},
	]
}

fn structural_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_revert",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_revert, &auts[0])),
			rust: |auts| RustOut::Nft(nft_structural::revert(&auts[0])),
		},
		NftSpec {
			name: "nft_remove_epsilon",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_remove_epsilon, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].remove_epsilon(EPSILON);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_remove_epsilon_concrete",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_remove_epsilon_concrete, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].remove_epsilon(CONCRETE_EPSILON);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_remove_epsilon_copy",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_remove_epsilon_copy, &auts[0])),
			rust: |auts| {
				let mut aut = auts[0].clone();
				aut.remove_epsilon(EPSILON);
				RustOut::Nft(aut)
			},
		},
		NftSpec {
			name: "nft_has_epsilon_cycle",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool1(mcb_nft_has_epsilon_cycle, &auts[0])),
			rust: |auts| RustOut::Bool(nft_structural::has_epsilon_cycle(&auts[0])),
		},
		NftSpec {
			name: "nft_make_complete",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_make_complete, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				let symbols = used_symbols(&auts[0]);
				auts[0].make_complete(&symbols, None);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_make_complete_sinks",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_make_complete_sinks, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				let symbols = used_symbols(&auts[0]);
				let sinks = last_state_of_each_level(&auts[0]);
				auts[0].make_complete(&symbols, Some(&sinks));
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_is_complete",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool1(mcb_nft_is_complete, &auts[0])),
			rust: |auts| {
				let symbols = used_symbols(&auts[0]);
				RustOut::Bool(auts[0].is_complete(&symbols))
			},
		},
	]
}

fn language_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_is_lang_empty",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool1(mcb_nft_is_lang_empty, &auts[0])),
			rust: |auts| RustOut::Bool(auts[0].is_lang_empty()),
		},
		NftSpec {
			name: "nft_get_accepting_run",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the NFT is live and the glue returns an owned word array.
				let words = unsafe { mcb_nft_get_accepting_run(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let run = auts[0].get_accepting_run();
				let mut words = vec![u32::from(run.is_none())];
				if let Some(run) = run {
					words.extend(run.path);
				}
				RustOut::Words(words)
			},
		},
	]
}

fn convenience_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_post_symbol",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: both pointers are live; the returned buffer is owned.
				let words = unsafe { mcb_nft_post(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let aut = &auts[0];
				let symbol = aut
					.aut
					.delta
					.posts()
					.iter()
					.flat_map(|post| post.iter())
					.next()
					.map_or(0, |post| post.symbol);
				RustOut::Words(aut.get_successors(0, symbol).iter().copied().collect())
			},
		},
		NftSpec {
			name: "nft_is_epsilon",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the glue only checks constants and does not access the automaton.
				CppOut::Bool(unsafe { mcb_nft_is_epsilon(auts[0].as_ptr()) != 0 })
			},
			rust: |_| RustOut::Bool(Nft::is_epsilon(EPSILON) && !Nft::is_epsilon(0)),
		},
		NftSpec {
			name: "nft_clear",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1(mcb_nft_clear, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				auts[0].clear();
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_is_identical",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Bool(nft_bool2(mcb_nft_is_identical, &auts[0], &auts[1])),
			rust: |auts| RustOut::Bool(auts[0].is_identical(&auts[1])),
		},
		NftSpec {
			name: "nft_get_symbols_to_work_with",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the NFT is live and the glue returns an owned word array.
				let words =
					unsafe { mcb_nft_get_symbols_to_work_with(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| RustOut::Words(auts[0].get_symbols_to_work_with()),
		},
		NftSpec {
			name: "nft_mk_epsilon_closure",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the NFT is live and the glue returns an owned word array.
				let words = unsafe { mcb_nft_mk_epsilon_closure(auts[0].as_ptr(), &raw mut len) };
				CppOut::Words(take_words(words, len))
			},
			rust: |auts| {
				let aut = &auts[0].aut;
				let initial: Vec<_> = aut.initial.iter().collect();
				RustOut::Words(aut.epsilon_closure(&initial, &[CONCRETE_EPSILON, EPSILON]))
			},
		},
	]
}

fn cpp_nfa_copy(op: unsafe extern "C" fn(*const RawNft) -> *mut RawNfa, aut: &CppNft) -> CppOut {
	// SAFETY: `aut` is live; the result is owned by `CppNfa`.
	CppOut::Nfa(CppNfa::from_raw(unsafe { op(aut.as_ptr()) }))
}

fn cpp_nfa_move(op: unsafe extern "C" fn(*mut RawNft) -> *mut RawNfa, aut: &mut CppNft) -> CppOut {
	// SAFETY: `aut` is live and uniquely borrowed; the result is owned by `CppNfa`.
	CppOut::Nfa(CppNfa::from_raw(unsafe { op(aut.as_mut_ptr()) }))
}

fn rust_nfa_update_move(aut: &mut Nft, replacements: &[Symbol], mode: JumpMode) -> RustOut {
	let levels = aut.levels.num_levels;
	let aut = std::mem::replace(aut, Nft::new(levels));
	RustOut::Nfa(
		aut.to_nfa_update_move(replacements, mode)
			.expect("valid levels"),
	)
}

fn conversion_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_to_nfa_copy",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_nfa_copy(mcb_nft_to_nfa_copy, &auts[0]),
			rust: |auts| RustOut::Nfa(auts[0].to_nfa_copy()),
		},
		NftSpec {
			name: "nft_to_nfa_move",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| cpp_nfa_move(mcb_nft_to_nfa_move, &mut auts[0]),
			rust: |auts| RustOut::Nfa(auts[0].to_nfa_move()),
		},
		NftSpec {
			name: "nft_to_nfa_update_copy",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_nfa_copy(mcb_nft_to_nfa_update_copy, &auts[0]),
			rust: |auts| {
				RustOut::Nfa(
					auts[0]
						.to_nfa_update_copy(&[DONT_CARE], JumpMode::RepeatSymbol)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_to_nfa_update_copy_append",
			arity: 1,
			mutates: false,
			prepare: &["dont_care_first_symbol", "wind_jumps"],
			cpp: |auts| cpp_nfa_copy(mcb_nft_to_nfa_update_copy_append, &auts[0]),
			rust: |auts| {
				RustOut::Nfa(
					auts[0]
						.to_nfa_update_copy(CONCRETE_REPLACEMENTS, JumpMode::AppendDontCares)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_to_nfa_update_move",
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| cpp_nfa_move(mcb_nft_to_nfa_update_move, &mut auts[0]),
			rust: |auts| rust_nfa_update_move(&mut auts[0], &[DONT_CARE], JumpMode::RepeatSymbol),
		},
		NftSpec {
			name: "nft_to_nfa_update_move_append",
			arity: 1,
			mutates: true,
			prepare: &["dont_care_first_symbol", "wind_jumps"],
			cpp: |auts| cpp_nfa_move(mcb_nft_to_nfa_update_move_append, &mut auts[0]),
			rust: |auts| {
				rust_nfa_update_move(
					&mut auts[0],
					CONCRETE_REPLACEMENTS,
					JumpMode::AppendDontCares,
				)
			},
		},
	]
}

fn one_letter_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_get_one_letter_aut",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_get_one_letter_aut, &auts[0])),
			rust: |auts| RustOut::Nft(auts[0].get_one_letter_aut(&[], ONE_LETTER)),
		},
		NftSpec {
			name: "nft_get_one_letter_aut_keep_1",
			arity: 1,
			mutates: false,
			prepare: &["skip_single_level"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_get_one_letter_aut_keep_1, &auts[0])),
			rust: |auts| RustOut::Nft(auts[0].get_one_letter_aut(&[1], Symbol::from(b'z'))),
		},
	]
}

fn take_nft(aut: &mut Nft) -> Nft {
	let levels = aut.levels.num_levels;
	std::mem::replace(aut, Nft::new(levels))
}

fn move_specs() -> Vec<NftSpec> {
	macro_rules! in_place_move {
		($name:literal, $cpp:ident, $rust:ident) => {
			NftSpec {
				name: $name,
				arity: 2,
				mutates: true,
				prepare: &[REQUIRE_EQUAL_LEVELS],
				cpp: |auts| {
					let (lhs, rhs) = auts.split_at_mut(1);
					// SAFETY: the operation mutates two distinct, live inputs.
					assert_eq!(unsafe { $cpp(lhs[0].as_mut_ptr(), rhs[0].as_mut_ptr()) }, 0);
					CppOut::InPlace
				},
				rust: |auts| {
					let (lhs, rhs) = auts.split_at_mut(1);
					lhs[0].$rust(take_nft(&mut rhs[0]));
					RustOut::InPlace
				},
			}
		};
	}
	macro_rules! concatenate_move {
		($name:literal, $use_epsilon:literal) => {
			NftSpec {
				name: $name,
				arity: 2,
				mutates: true,
				prepare: &[REQUIRE_EQUAL_LEVELS],
				cpp: |auts| {
					let (lhs, rhs) = auts.split_at_mut(1);
					// SAFETY: the inputs are distinct, live objects; the returned NFT is owned.
					CppOut::Nft(CppNft::from_raw(unsafe {
						mcb_nft_concatenate_eps_move(
							lhs[0].as_mut_ptr(),
							rhs[0].as_mut_ptr(),
							$use_epsilon,
						)
					}))
				},
				rust: |auts| {
					let (lhs, rhs) = auts.split_at_mut(1);
					RustOut::Nft(nft_structural::concatenate_eps_move(
						take_nft(&mut lhs[0]),
						take_nft(&mut rhs[0]),
						EPSILON,
						$use_epsilon,
					))
				},
			}
		};
	}
	vec![
		NftSpec {
			name: "nft_union_nondet_move",
			arity: 2,
			mutates: true,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| {
				let (lhs, rhs) = auts.split_at_mut(1);
				// SAFETY: the inputs are distinct, live objects; the returned NFT is owned.
				CppOut::Nft(CppNft::from_raw(unsafe {
					mcb_nft_union_nondet_move(lhs[0].as_mut_ptr(), rhs[0].as_mut_ptr())
				}))
			},
			rust: |auts| {
				let (lhs, rhs) = auts.split_at_mut(1);
				RustOut::Nft(nft_structural::union_nondet_move(
					take_nft(&mut lhs[0]),
					take_nft(&mut rhs[0]),
				))
			},
		},
		in_place_move!(
			"nft_unite_nondet_with_move",
			mcb_nft_unite_nondet_with_move,
			unite_nondet_with_move
		),
		in_place_move!(
			"nft_concatenate_in_place_move",
			mcb_nft_concatenate_in_place_move,
			concatenate_move
		),
		concatenate_move!("nft_concatenate_move", false),
		concatenate_move!("nft_concatenate_eps_move", true),
	]
}

fn binary_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_union_nondet",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft_of2(mcb_nft_union_nondet, auts)),
			rust: |auts| RustOut::Nft(nft_structural::union_nondet(&auts[0], &auts[1])),
		},
		NftSpec {
			name: "nft_unite_nondet_with",
			arity: 2,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place_of2(mcb_nft_unite_nondet_with, auts);
				CppOut::InPlace
			},
			rust: |auts| {
				let (lhs, rhs) = auts.split_at_mut(1);
				lhs[0].unite_nondet_with(&rhs[0]);
				RustOut::InPlace
			},
		},
		NftSpec {
			name: "nft_concatenate",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft_of2(mcb_nft_concatenate, auts)),
			rust: |auts| RustOut::Nft(nft_structural::concatenate(&auts[0], &auts[1])),
		},
		NftSpec {
			name: "nft_concatenate_with_renamings",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| {
				let mut len = 0;
				let mut words = std::ptr::null_mut();
				// SAFETY: both NFTs are live and the glue writes the map pointer and length.
				let aut = unsafe {
					mcb_nft_concatenate_with_renamings(
						auts[0].as_ptr(),
						auts[1].as_ptr(),
						&raw mut words,
						&raw mut len,
					)
				};
				CppOut::NftWithMap(Some(CppNft::from_raw(aut)), take_words(words, len))
			},
			rust: |auts| {
				let (aut, mut left, right) =
					nft_structural::concatenate_with_renamings(&auts[0], &auts[1], false);
				left.extend(right);
				RustOut::NftWithMap(Some(aut), left)
			},
		},
	]
}

fn concatenate_eps_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_concatenate_eps",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft_of2(mcb_nft_concatenate_eps, auts)),
			rust: |auts| {
				RustOut::Nft(nft_structural::concatenate_eps(
					&auts[0], &auts[1], EPSILON, true,
				))
			},
		},
		NftSpec {
			name: "nft_concatenate_eps_concrete",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft_of2(mcb_nft_concatenate_eps_concrete, auts)),
			rust: |auts| {
				RustOut::Nft(nft_structural::concatenate_eps(
					&auts[0],
					&auts[1],
					CONCRETE_EPSILON,
					true,
				))
			},
		},
		NftSpec {
			name: "nft_concatenate_eps_concrete_remove",
			arity: 2,
			mutates: false,
			prepare: &[REQUIRE_EQUAL_LEVELS],
			cpp: |auts| CppOut::Nft(nft_of2(mcb_nft_concatenate_eps_concrete_remove, auts)),
			rust: |auts| {
				RustOut::Nft(nft_structural::concatenate_eps(
					&auts[0],
					&auts[1],
					CONCRETE_EPSILON,
					false,
				))
			},
		},
		NftSpec {
			name: "nft_concatenate_nth_power",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_concatenate_nth_power, &auts[0])),
			rust: |auts| RustOut::Nft(nft_structural::concatenate_nth_power(&auts[0], 5)),
		},
		NftSpec {
			name: "nft_concatenate_in_place",
			arity: 2,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place_of2(mcb_nft_concatenate_in_place, auts);
				CppOut::InPlace
			},
			rust: |auts| {
				let (lhs, rhs) = auts.split_at_mut(1);
				lhs[0].concatenate(&rhs[0]);
				RustOut::InPlace
			},
		},
	]
}

fn level_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_num_states_with_level",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				// SAFETY: the glue only reads the live transducer.
				CppOut::Num(unsafe { mcb_nft_count_level_zero(auts[0].as_ptr()) })
			},
			rust: |auts| RustOut::Num(auts[0].num_states_with_level(0) as u64),
		},
		NftSpec {
			name: "nft_insert_level",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_insert_level, &auts[0])),
			rust: |auts| {
				RustOut::Nft(nft_levels::insert_level(
					&auts[0],
					1,
					JumpMode::RepeatSymbol,
				))
			},
		},
		NftSpec {
			name: "nft_insert_levels",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_insert_levels, &auts[0])),
			rust: |auts| {
				let mask = interleaved_mask(&auts[0]);
				RustOut::Nft(nft_levels::insert_levels(
					&auts[0],
					&mask,
					JumpMode::AppendDontCares,
				))
			},
		},
		NftSpec {
			name: "nft_insert_levels_repeat",
			arity: 1,
			mutates: false,
			prepare: &["wind_jumps"],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_insert_levels_repeat, &auts[0])),
			rust: |auts| {
				let mask = interleaved_mask(&auts[0]);
				RustOut::Nft(nft_levels::insert_levels(
					&auts[0],
					&mask,
					JumpMode::RepeatSymbol,
				))
			},
		},
		NftSpec {
			name: "nft_invert_levels",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_invert_levels, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					nft_levels::invert_levels(&auts[0], JumpMode::RepeatSymbol)
						.expect("valid levels"),
				)
			},
		},
		NftSpec {
			name: "nft_invert_levels_append",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_invert_levels_append, &auts[0])),
			rust: |auts| {
				RustOut::Nft(
					nft_levels::invert_levels(&auts[0], JumpMode::AppendDontCares)
						.expect("valid levels"),
				)
			},
		},
	]
}
