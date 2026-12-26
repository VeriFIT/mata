//! Public NFT composition/application operations and their relation-level result comparison.

use mata_core::ops::nft_compose::{CompositionMode, compose, compose_fast};
use mata_core::ops::nft_composition::CompositionNormalization;
use mata_core::ops::{nft_levels, nft_projection};
use mata_core::{EPSILON, JumpMode, Nfa, Nft};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft, nft2};

unsafe extern "C" {
	fn mcb_nft_compose(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_public_fast(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_fast_generated(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_fast_full(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_fast_full_keep_sync(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_fast_append(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_general(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_length_formula_1_0(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_length_formula_0_0(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_multi(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_keep(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_append(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_keep_append(language: *const RawNft, transducer: *const RawNft)
	-> *mut RawNft;
	fn mcb_nft_apply_fast(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_compose(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_word(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_word_keep(language: *const RawNft, transducer: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_word_append(language: *const RawNft, transducer: *const RawNft)
	-> *mut RawNft;
	fn mcb_nft_apply_word_keep_append(
		language: *const RawNft,
		transducer: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_apply_backward(transducer: *const RawNft, language: *const RawNft) -> *mut RawNft;
	fn mcb_nft_apply_backward_fast(
		transducer: *const RawNft,
		language: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_apply_backward_compose(
		transducer: *const RawNft,
		language: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_apply_backward_word(
		transducer: *const RawNft,
		language: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_apply_backward_invert(
		transducer: *const RawNft,
		language: *const RawNft,
	) -> *mut RawNft;
}

type CppCompose = unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawNft;

fn cpp_compose(op: CppCompose, auts: &[CppNft], jump_mode: JumpMode) -> CppOut {
	CppOut::NftRelation(nft2(op, &auts[0], &auts[1]), jump_mode)
}

#[allow(clippy::too_many_arguments)]
fn rust_compose(
	auts: &[Nft],
	lhs_sync_level: u32,
	rhs_sync_level: u32,
	project_out: bool,
	jump_mode: JumpMode,
	mode: CompositionMode,
	normalization: CompositionNormalization,
) -> RustOut {
	RustOut::NftRelation(
		compose(
			&auts[0],
			&auts[1],
			&[lhs_sync_level],
			&[rhs_sync_level],
			project_out,
			jump_mode,
			mode,
			normalization,
		)
		.expect("valid benchmark composition"),
		jump_mode,
	)
}

fn rust_fast_normalized(
	auts: &[Nft],
	mode: JumpMode,
	normalization: CompositionNormalization,
) -> RustOut {
	RustOut::NftRelation(
		compose_fast(&auts[0], &auts[1], 1, 0, true, mode, normalization)
			.expect("valid benchmark composition"),
		mode,
	)
}

fn language_of(identity: &Nft) -> Nfa {
	nft_projection::project_to(identity, &[0], JumpMode::RepeatSymbol)
		.expect("one level remains")
		.aut
}

fn apply_operands(auts: &[Nft], forward: bool) -> (&Nft, &Nft, u32) {
	if forward {
		(&auts[0], &auts[1], 0)
	} else {
		(&auts[1], &auts[0], 1)
	}
}

fn rust_apply(auts: &[Nft], forward: bool, project: bool, jump_mode: JumpMode) -> RustOut {
	let (language, transducer, level) = apply_operands(auts, forward);
	RustOut::NftRelation(
		transducer
			.apply(&language_of(language), level, project, jump_mode)
			.expect("valid benchmark application"),
		jump_mode,
	)
}

fn rust_apply_compose(auts: &[Nft], forward: bool) -> RustOut {
	let (language, transducer, _) = apply_operands(auts, forward);
	let (lhs, rhs, projected) = if forward {
		(language, transducer, 0)
	} else {
		(transducer, language, 1)
	};
	let composed = compose(
		lhs,
		rhs,
		&[1],
		&[0],
		true,
		JumpMode::RepeatSymbol,
		CompositionMode::Auto,
		CompositionNormalization::Auto,
	)
	.expect("valid benchmark composition");
	RustOut::NftRelation(
		nft_projection::project_out(&composed, &[projected], JumpMode::RepeatSymbol)
			.expect("one level remains"),
		JumpMode::RepeatSymbol,
	)
}

fn rust_apply_word(auts: &[Nft], forward: bool, project: bool, jump_mode: JumpMode) -> RustOut {
	let (language, transducer, level) = apply_operands(auts, forward);
	let mut nfa = language_of(language);
	nfa.remove_epsilon(EPSILON);
	let Some(word) = nfa.get_word(Some(EPSILON)) else {
		return RustOut::NftRelation(Nft::default(), jump_mode);
	};
	let mut trimmed = nfa.clone();
	trimmed.trim();
	assert_eq!(
		trimmed.delta.num_transitions(),
		word.len(),
		"--via=word: the language is not one word"
	);
	RustOut::NftRelation(
		transducer
			.apply_word(&word, level, project, jump_mode)
			.expect("valid benchmark literal application"),
		jump_mode,
	)
}

fn rust_apply_invert(auts: &[Nft]) -> RustOut {
	let inverted =
		nft_levels::invert_levels(&auts[0], JumpMode::RepeatSymbol).expect("valid levels");
	RustOut::NftRelation(
		inverted
			.apply(&language_of(&auts[1]), 0, true, JumpMode::RepeatSymbol)
			.expect("valid benchmark inverted application"),
		JumpMode::RepeatSymbol,
	)
}

fn spec(
	name: &'static str,
	cpp: fn(&mut [CppNft]) -> CppOut,
	rust: fn(&mut [Nft]) -> RustOut,
) -> NftSpec {
	NftSpec {
		name,
		arity: 2,
		mutates: false,
		prepare: if name.starts_with("nft_apply_word") {
			&["single_word"]
		} else if name.starts_with("nft_apply") {
			&["skip_single_level"]
		} else {
			&[]
		},
		cpp,
		rust,
	}
}

macro_rules! compose_spec {
	($name:literal, $cpp:path, $lhs:literal, $rhs:literal, $project:literal, $jump:path, $mode:path, $normalization:path) => {
		spec(
			$name,
			|auts| cpp_compose($cpp, auts, $jump),
			|auts| rust_compose(auts, $lhs, $rhs, $project, $jump, $mode, $normalization),
		)
	};
}

/// Compared exactly: a missing trim does not change the relation.
fn keep_sync_full_spec() -> NftSpec {
	spec(
		"nft_compose_fast_full_keep_sync",
		|auts| {
			CppOut::Nft(nft2(
				mcb_nft_compose_fast_full_keep_sync,
				&auts[0],
				&auts[1],
			))
		},
		|auts| {
			RustOut::Nft(
				compose_fast(
					&auts[0],
					&auts[1],
					1,
					0,
					false,
					JumpMode::RepeatSymbol,
					CompositionNormalization::Full,
				)
				.expect("valid benchmark composition"),
			)
		},
	)
}

fn composition_specs() -> [NftSpec; 10] {
	[
		compose_spec!(
			"nft_compose_public",
			mcb_nft_compose,
			1,
			0,
			true,
			JumpMode::RepeatSymbol,
			CompositionMode::Auto,
			CompositionNormalization::Auto
		),
		compose_spec!(
			"nft_compose_public_fast",
			mcb_nft_compose_public_fast,
			1,
			0,
			true,
			JumpMode::NoJump,
			CompositionMode::Auto,
			CompositionNormalization::Auto
		),
		spec(
			"nft_compose_fast_generated",
			|auts| cpp_compose(mcb_nft_compose_fast_generated, auts, JumpMode::RepeatSymbol),
			|auts| {
				rust_fast_normalized(
					auts,
					JumpMode::RepeatSymbol,
					CompositionNormalization::GeneratedOnly,
				)
			},
		),
		spec(
			"nft_compose_fast_full",
			|auts| cpp_compose(mcb_nft_compose_fast_full, auts, JumpMode::RepeatSymbol),
			|auts| {
				rust_fast_normalized(auts, JumpMode::RepeatSymbol, CompositionNormalization::Full)
			},
		),
		keep_sync_full_spec(),
		append_compose_spec(),
		compose_spec!(
			"nft_compose_public_general",
			mcb_nft_compose_general,
			1,
			0,
			true,
			JumpMode::RepeatSymbol,
			CompositionMode::General,
			CompositionNormalization::Auto
		),
		compose_spec!(
			"nft_compose_length_formula_1_0",
			mcb_nft_compose_length_formula_1_0,
			1,
			0,
			false,
			JumpMode::NoJump,
			CompositionMode::Auto,
			CompositionNormalization::Trim
		),
		compose_spec!(
			"nft_compose_length_formula_0_0",
			mcb_nft_compose_length_formula_0_0,
			0,
			0,
			false,
			JumpMode::NoJump,
			CompositionMode::Auto,
			CompositionNormalization::Trim
		),
		NftSpec {
			name: "nft_compose_multi",
			arity: 2,
			mutates: false,
			prepare: &["skip_below_three_levels"],
			cpp: |auts| cpp_compose(mcb_nft_compose_multi, auts, JumpMode::RepeatSymbol),
			rust: |auts| {
				RustOut::NftRelation(
					compose(
						&auts[0],
						&auts[1],
						&[0, 1],
						&[0, 1],
						true,
						JumpMode::RepeatSymbol,
						CompositionMode::General,
						CompositionNormalization::Auto,
					)
					.expect("valid multi-level composition"),
					JumpMode::RepeatSymbol,
				)
			},
		},
	]
}

fn append_compose_spec() -> NftSpec {
	NftSpec {
		name: "nft_compose_fast_append",
		arity: 2,
		mutates: false,
		prepare: &["skip_single_level", "wind_jumps"],
		cpp: |auts| cpp_compose(mcb_nft_compose_fast_append, auts, JumpMode::AppendDontCares),
		rust: |auts| {
			rust_fast_normalized(
				auts,
				JumpMode::AppendDontCares,
				CompositionNormalization::Auto,
			)
		},
	}
}

fn application_specs() -> [NftSpec; 15] {
	[
		spec(
			"nft_apply",
			|auts| cpp_compose(mcb_nft_apply, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply(auts, true, true, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_keep",
			|auts| cpp_compose(mcb_nft_apply_keep, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply(auts, true, false, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_append",
			|auts| cpp_compose(mcb_nft_apply_append, auts, JumpMode::AppendDontCares),
			|auts| rust_apply(auts, true, true, JumpMode::AppendDontCares),
		),
		spec(
			"nft_apply_keep_append",
			|auts| cpp_compose(mcb_nft_apply_keep_append, auts, JumpMode::AppendDontCares),
			|auts| rust_apply(auts, true, false, JumpMode::AppendDontCares),
		),
		spec(
			"nft_apply_fast",
			|auts| cpp_compose(mcb_nft_apply_fast, auts, JumpMode::NoJump),
			|auts| rust_apply(auts, true, true, JumpMode::NoJump),
		),
		spec(
			"nft_apply_compose",
			|auts| cpp_compose(mcb_nft_apply_compose, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_compose(auts, true),
		),
		spec(
			"nft_apply_word",
			|auts| cpp_compose(mcb_nft_apply_word, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_word(auts, true, true, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_word_keep",
			|auts| cpp_compose(mcb_nft_apply_word_keep, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_word(auts, true, false, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_word_append",
			|auts| cpp_compose(mcb_nft_apply_word_append, auts, JumpMode::AppendDontCares),
			|auts| rust_apply_word(auts, true, true, JumpMode::AppendDontCares),
		),
		spec(
			"nft_apply_word_keep_append",
			|auts| {
				cpp_compose(
					mcb_nft_apply_word_keep_append,
					auts,
					JumpMode::AppendDontCares,
				)
			},
			|auts| rust_apply_word(auts, true, false, JumpMode::AppendDontCares),
		),
		spec(
			"nft_apply_backward",
			|auts| cpp_compose(mcb_nft_apply_backward, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply(auts, false, true, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_backward_fast",
			|auts| cpp_compose(mcb_nft_apply_backward_fast, auts, JumpMode::NoJump),
			|auts| rust_apply(auts, false, true, JumpMode::NoJump),
		),
		spec(
			"nft_apply_backward_compose",
			|auts| cpp_compose(mcb_nft_apply_backward_compose, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_compose(auts, false),
		),
		spec(
			"nft_apply_backward_word",
			|auts| cpp_compose(mcb_nft_apply_backward_word, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_word(auts, false, true, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_apply_backward_invert",
			|auts| cpp_compose(mcb_nft_apply_backward_invert, auts, JumpMode::RepeatSymbol),
			|auts| rust_apply_invert(auts),
		),
	]
}

pub(super) fn specs() -> Vec<NftSpec> {
	composition_specs()
		.into_iter()
		.chain(application_specs())
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::check_nft_fixtures;

	fn nft(levels: &[u32], final_: &[u32], transitions: &[(u32, u32, u32)]) -> Nft {
		let mut aut = Nft::with_states(levels.len(), 2);
		for (state, &level) in levels.iter().enumerate() {
			aut.levels.set(state as u32, level);
		}
		aut.aut.initial.insert(0);
		for &state in final_ {
			aut.aut.final_.insert(state);
		}
		for &(source, symbol, target) in transitions {
			aut.aut.add_transition(source, symbol, target);
		}
		aut
	}

	fn check_full(lhs: Nft, rhs: Nft) {
		let auts = [lhs, rhs];
		for spec in specs() {
			if spec.name.starts_with("nft_compose_fast_full") {
				check_nft_fixtures(spec, &auts);
			}
		}
	}

	/// At most eight states on both sides: the generated states are normalized before the reduction.
	#[test]
	fn full_composition_of_small_operands_closes_epsilon_rounds() {
		check_full(
			nft(
				&[0, 1, 0, 1, 0],
				&[0, 4],
				&[
					(0, EPSILON, 2),
					(0, 97, 1),
					(1, 98, 0),
					(2, 97, 3),
					(3, 98, 4),
					(4, EPSILON, 4),
				],
			),
			nft(
				&[0, 1, 0],
				&[0, 2],
				&[(0, EPSILON, 0), (0, 98, 1), (1, EPSILON, 2), (2, 98, 1)],
			),
		);
	}

	/// Nine states with jumps and a dead branch, which only trimming removes.
	#[test]
	fn full_composition_of_jumps_trims_dead_branches() {
		check_full(
			nft(
				&[0; 9],
				&[1],
				&[
					(0, 5, 1),
					(0, 6, 2),
					(2, 6, 3),
					(3, 6, 4),
					(4, 6, 5),
					(5, 6, 6),
					(6, 6, 7),
					(7, 6, 8),
				],
			),
			nft(&[0], &[0], &[(0, 5, 0), (0, 6, 0)]),
		);
	}
}
