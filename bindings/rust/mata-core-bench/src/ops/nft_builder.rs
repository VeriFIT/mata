use mata_core::ops::nft_builder;
use mata_core::{DONT_CARE, EPSILON, JumpMode, Nft, State};

use super::{CppOut, NftSpec, OpSpec, RustOut};
use crate::cpp::{CppNfa, CppNft, RawNfa, RawNft, nft_in_place1, nft1, take_words};

unsafe extern "C" {
	fn mcb_nft_from_nfa_with_levels_zero(aut: *const RawNfa) -> *mut RawNft;
	fn mcb_nft_from_nfa_with_levels_zero_jump(aut: *const RawNfa) -> *mut RawNft;
	fn mcb_nft_from_nfa_with_levels_advancing(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_add_state(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_state_at(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_state_with_level(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_state_at_with_level(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_set_level(aut: *mut RawNft) -> i32;
	fn mcb_nft_insert_word(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_insert_word_to_new(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_insert_word_by_levels(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_with_length(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_with_length_append(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_with_same_level_targets(aut: *mut RawNft) -> i32;
	fn mcb_nft_add_transition_with_same_level_targets_append(aut: *mut RawNft) -> i32;
	fn mcb_nft_insert_identity(aut: *mut RawNft) -> i32;
	fn mcb_nft_insert_identity_append(aut: *mut RawNft) -> i32;
	fn mcb_nft_insert_word_by_levels_to_new(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_by_levels(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_by_levels_to_new(aut: *mut RawNft, len: *mut usize) -> *mut u32;
	fn mcb_nft_add_transition_with_target(aut: *mut RawNft) -> i32;
	fn mcb_nft_insert_identity_symbols(aut: *mut RawNft) -> i32;
	fn mcb_nft_create_empty_string(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_create_single_word(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_create_sigma_star(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_create_sigma_star_symbols(aut: *const RawNft) -> *mut RawNft;
}

/// A state-returning NFT mutation, with the returned state encoded as one word.
type NftStateMutation = unsafe extern "C" fn(*mut RawNft, *mut usize) -> *mut u32;

fn cpp_state_mutation(op: NftStateMutation, aut: &mut CppNft) -> CppOut {
	let mut len = 0;
	// SAFETY: `aut` is live and uniquely borrowed; the glue writes the returned word.
	let words = unsafe { op(aut.as_mut_ptr(), &raw mut len) };
	CppOut::NftWithMap(None, take_words(words, len))
}

macro_rules! state_mutation_spec {
	($name:literal, $cpp_op:ident, $rust_op:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| cpp_state_mutation($cpp_op, &mut auts[0]),
			rust: |auts| {
				let state: State = ($rust_op)(&mut auts[0]);
				RustOut::NftWithMap(None, vec![state])
			},
		}
	};
}

macro_rules! void_mutation_spec {
	($name:literal, $cpp_op:ident, $rust_op:expr) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: true,
			prepare: &[],
			cpp: |auts| {
				nft_in_place1($cpp_op, &mut auts[0]);
				CppOut::InPlace
			},
			rust: |auts| {
				($rust_op)(&mut auts[0]);
				RustOut::InPlace
			},
		}
	};
}

fn fresh_sparse_state(aut: &Nft) -> State {
	aut.num_states() as State + 2
}

fn last_level(aut: &Nft) -> u32 {
	aut.levels.num_levels as u32 - 1
}

fn word_parts(aut: &Nft) -> Vec<Vec<u32>> {
	(0..aut.levels.num_levels as u32)
		.map(|level| {
			(0..=level % 3)
				.map(|index| 20 + 4 * level + index)
				.collect()
		})
		.collect()
}

fn cpp_from_nfa(op: unsafe extern "C" fn(*const RawNfa) -> *mut RawNft, aut: &CppNfa) -> CppOut {
	// SAFETY: `aut` is alive.
	CppOut::Nft(CppNft::from_raw(unsafe { op(aut.as_ptr()) }))
}

/// Specs on automata.
pub(super) fn nfa_specs() -> Vec<OpSpec> {
	vec![
		OpSpec {
			name: "nft_from_nfa_with_levels_zero",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_from_nfa(mcb_nft_from_nfa_with_levels_zero, &auts[0]),
			rust: |auts| {
				RustOut::Nft(nft_builder::from_nfa_with_levels_zero(
					&auts[0], 3, true, None,
				))
			},
		},
		OpSpec {
			name: "nft_from_nfa_with_levels_zero_jump",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_from_nfa(mcb_nft_from_nfa_with_levels_zero_jump, &auts[0]),
			rust: |auts| {
				RustOut::Nft(nft_builder::from_nfa_with_levels_zero(
					&auts[0],
					3,
					false,
					Some(DONT_CARE),
				))
			},
		},
	]
}

fn state_mutation_specs() -> Vec<NftSpec> {
	vec![
		state_mutation_spec!("nft_add_state", mcb_nft_add_state, |aut: &mut Nft| {
			aut.add_state()
		}),
		state_mutation_spec!("nft_add_state_at", mcb_nft_add_state_at, |aut: &mut Nft| {
			aut.add_state_at(fresh_sparse_state(aut))
		}),
		state_mutation_spec!(
			"nft_add_state_with_level",
			mcb_nft_add_state_with_level,
			|aut: &mut Nft| aut.add_state_with_level(last_level(aut))
		),
		state_mutation_spec!(
			"nft_add_state_at_with_level",
			mcb_nft_add_state_at_with_level,
			|aut: &mut Nft| {
				let state = fresh_sparse_state(aut);
				aut.add_state_at_with_level(state, last_level(aut))
			}
		),
		void_mutation_spec!("nft_set_level", mcb_nft_set_level, |aut: &mut Nft| {
			let state = aut.num_states() as State + 1;
			aut.levels.set(state, last_level(aut));
		}),
		state_mutation_spec!("nft_insert_word", mcb_nft_insert_word, |aut: &mut Nft| {
			aut.insert_word(0, &[11, 12, 13, 14], 0)
				.expect("equal levels")
		}),
		state_mutation_spec!(
			"nft_insert_word_to_new",
			mcb_nft_insert_word_to_new,
			|aut: &mut Nft| {
				let source = aut.num_states() as State + 1;
				aut.insert_word_to_new(source, &[15, 16, 17])
					.expect("new target has the source level")
			}
		),
		state_mutation_spec!(
			"nft_insert_word_by_levels",
			mcb_nft_insert_word_by_levels,
			|aut: &mut Nft| {
				aut.add_state_at(0);
				aut.insert_word_by_levels(0, &word_parts(aut), 0)
			}
		),
		state_mutation_spec!(
			"nft_insert_word_by_levels_to_new",
			mcb_nft_insert_word_by_levels_to_new,
			|aut: &mut Nft| {
				aut.add_state_at(0);
				aut.insert_word_by_levels_to_new(0, &word_parts(aut))
			}
		),
		state_mutation_spec!(
			"nft_add_transition_by_levels",
			mcb_nft_add_transition_by_levels,
			|aut: &mut Nft| {
				aut.add_state_at(0);
				aut.add_transition_by_levels(0, &[11, 12, 13, 14], 0)
					.expect("equal levels")
			}
		),
		state_mutation_spec!(
			"nft_add_transition_by_levels_to_new",
			mcb_nft_add_transition_by_levels_to_new,
			|aut: &mut Nft| {
				aut.add_state_at(0);
				aut.add_transition_by_levels_to_new(0, &[15, 16, 17])
					.expect("equal levels")
			}
		),
	]
}

fn transition_mutation_specs() -> Vec<NftSpec> {
	vec![
		state_mutation_spec!(
			"nft_add_transition_with_length",
			mcb_nft_add_transition_with_length,
			|aut: &mut Nft| {
				let source = aut.add_state();
				let length = aut.levels.num_levels;
				aut.add_transition_with_length(source, 30, length, JumpMode::RepeatSymbol)
			}
		),
		state_mutation_spec!(
			"nft_add_transition_with_length_append",
			mcb_nft_add_transition_with_length_append,
			|aut: &mut Nft| {
				let source = aut.add_state();
				let length = aut.levels.num_levels;
				aut.add_transition_with_length(source, 30, length, JumpMode::AppendDontCares)
			}
		),
		void_mutation_spec!(
			"nft_add_transition_with_same_level_targets",
			mcb_nft_add_transition_with_same_level_targets,
			|aut: &mut Nft| {
				let source = aut.add_state();
				let targets = [aut.add_state(), aut.add_state()];
				aut.add_transition_with_same_level_targets(
					source,
					31,
					&targets,
					JumpMode::RepeatSymbol,
				);
			}
		),
		void_mutation_spec!(
			"nft_add_transition_with_same_level_targets_append",
			mcb_nft_add_transition_with_same_level_targets_append,
			|aut: &mut Nft| {
				let source = aut.add_state();
				let targets = [aut.add_state(), aut.add_state()];
				aut.add_transition_with_same_level_targets(
					source,
					31,
					&targets,
					JumpMode::AppendDontCares,
				);
			}
		),
		void_mutation_spec!(
			"nft_insert_identity",
			mcb_nft_insert_identity,
			|aut: &mut Nft| {
				let state = aut.add_state();
				aut.insert_identity(state, 32, JumpMode::RepeatSymbol);
			}
		),
		void_mutation_spec!(
			"nft_insert_identity_append",
			mcb_nft_insert_identity_append,
			|aut: &mut Nft| {
				let state = aut.add_state();
				aut.insert_identity(state, 32, JumpMode::AppendDontCares);
			}
		),
		void_mutation_spec!(
			"nft_add_transition_with_target",
			mcb_nft_add_transition_with_target,
			|aut: &mut Nft| {
				let source = aut.add_state();
				let target = aut.add_state();
				aut.add_transition_with_target(source, 33, target, JumpMode::RepeatSymbol);
			}
		),
		void_mutation_spec!(
			"nft_insert_identity_symbols",
			mcb_nft_insert_identity_symbols,
			|aut: &mut Nft| {
				let state = aut.add_state();
				aut.insert_identity_symbols(state, &[32, 33], JumpMode::RepeatSymbol);
			}
		),
	]
}

fn predefined_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_create_empty_string",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_create_empty_string, &auts[0])),
			rust: |_| RustOut::Nft(nft_builder::create_empty_string_nft(3)),
		},
		NftSpec {
			name: "nft_create_single_word",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_create_single_word, &auts[0])),
			rust: |_| RustOut::Nft(nft_builder::create_single_word_nft(&[7, EPSILON, 42, 11])),
		},
		NftSpec {
			name: "nft_create_sigma_star",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_create_sigma_star, &auts[0])),
			rust: |_| RustOut::Nft(nft_builder::create_sigma_star_nft(3)),
		},
		NftSpec {
			name: "nft_create_sigma_star_symbols",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_create_sigma_star_symbols, &auts[0])),
			rust: |_| {
				RustOut::Nft(nft_builder::create_sigma_star_nft_with_symbols(
					&[1, 2, 7],
					2,
				))
			},
		},
	]
}

fn mutation_specs() -> Vec<NftSpec> {
	[state_mutation_specs(), transition_mutation_specs()].concat()
}

/// Specs on transducers.
pub(super) fn nft_specs() -> Vec<NftSpec> {
	let mut specs = vec![NftSpec {
		// The transitions of a transducer laid on its number of levels by distance; [0] when inconsistent.
		name: "nft_from_nfa_with_levels_advancing",
		arity: 1,
		mutates: false,
		prepare: &[],
		cpp: |auts| {
			// SAFETY: the input is alive.
			let raw = unsafe { mcb_nft_from_nfa_with_levels_advancing(auts[0].as_ptr()) };
			if raw.is_null() {
				CppOut::Words(vec![0])
			} else {
				CppOut::Nft(CppNft::from_raw(raw))
			}
		},
		rust: |auts| {
			let aut = &auts[0];
			match nft_builder::from_nfa_with_levels_advancing(
				aut.aut.clone(),
				aut.levels.num_levels,
			) {
				Ok(nft) => RustOut::Nft(nft),
				Err(_) => RustOut::Words(vec![0]),
			}
		},
	}];
	specs.extend(predefined_specs());
	specs.extend(mutation_specs());
	specs
}
