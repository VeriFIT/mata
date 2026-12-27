use mata_core::ops::nft_compose_general::{
	CompositionNormalization, compose_general, compose_general_direct,
};
use mata_core::ops::nft_composition::compose_general_reference;
use mata_core::{JumpMode, Nft};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft, nft_bool2, nft2};

unsafe extern "C" {
	fn mcb_nft_compose_general_direct_1_0(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_general_1_0(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_general_0_0(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_general_multi(
		lhs: *const RawNft,
		rhs: *const RawNft,
		mode: u8,
		project: bool,
	) -> *mut RawNft;
	fn mcb_nft_compose_general_full(
		lhs: *const RawNft,
		rhs: *const RawNft,
		reference: bool,
		project: bool,
	) -> *mut RawNft;
	fn mcb_nft_are_equivalent(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_are_equivalent_no_jump(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_are_equivalent_adc(lhs: *const RawNft, rhs: *const RawNft) -> i32;
}

type CppCompose = unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawNft;

/// Relation equality through libmata; the flat Rust result carries the structural metadata for the report.
pub(crate) fn relations_equal(cpp: &CppNft, rust_words: &[u32], jump_mode: JumpMode) -> bool {
	let rust = CppNft::from_flat(rust_words).expect("valid Rust NFT");
	match jump_mode {
		JumpMode::RepeatSymbol => nft_bool2(mcb_nft_are_equivalent, cpp, &rust),
		JumpMode::NoJump => nft_bool2(mcb_nft_are_equivalent_no_jump, cpp, &rust),
		JumpMode::AppendDontCares => nft_bool2(mcb_nft_are_equivalent_adc, cpp, &rust),
	}
}

fn cpp_all(op: CppCompose, auts: &[CppNft]) -> CppNft {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		result = nft2(op, &result, rhs);
	}
	result
}

fn rust_all(auts: &[Nft], lhs_sync_level: u32, direct: bool) -> Nft {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		result = if direct {
			compose_general_direct(
				&result,
				rhs,
				&[lhs_sync_level],
				&[0],
				false,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.expect("valid benchmark composition")
			.expect("the direct engine applies to the selected length-formula inputs")
		} else {
			compose_general(
				&result,
				rhs,
				&[lhs_sync_level],
				&[0],
				false,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.expect("valid benchmark composition")
		};
	}
	result
}

fn cpp_multi(auts: &[CppNft], mode: JumpMode, project: bool) -> CppNft {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		// SAFETY: both transducers are alive and the mode uses the glue's declared encoding.
		result = CppNft::from_raw(unsafe {
			mcb_nft_compose_general_multi(
				result.as_ptr(),
				rhs.as_ptr(),
				u8::from(mode == JumpMode::AppendDontCares),
				project,
			)
		});
	}
	result
}

fn rust_multi(auts: &[Nft], mode: JumpMode, project: bool) -> Nft {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		result = compose_general(
			&result,
			rhs,
			&[0, 1],
			&[0, 1],
			project,
			mode,
			CompositionNormalization::Trim,
		)
		.expect("valid multi-level composition");
	}
	result
}

fn spec(
	name: &'static str,
	cpp: fn(&mut [CppNft]) -> CppOut,
	rust: fn(&mut [Nft]) -> RustOut,
) -> NftSpec {
	NftSpec {
		name,
		arity: 0,
		mutates: false,
		prepare: &[],
		cpp,
		rust,
	}
}

fn multi_spec(
	name: &'static str,
	cpp: fn(&mut [CppNft]) -> CppOut,
	rust: fn(&mut [Nft]) -> RustOut,
) -> NftSpec {
	NftSpec {
		name,
		arity: 2,
		mutates: false,
		prepare: &["skip_below_three_levels", "wind_jumps"],
		cpp,
		rust,
	}
}

/// Full composition of two transducers on tapes 1 and 0 by the general composer or its reference pipeline.
fn full_spec<const REFERENCE: bool, const PROJECT: bool>(name: &'static str) -> NftSpec {
	NftSpec {
		name,
		arity: 2,
		mutates: false,
		prepare: &["skip_single_level"],
		cpp: |auts| {
			// SAFETY: both transducers are alive and the glue returns an owned result.
			let raw = unsafe {
				mcb_nft_compose_general_full(auts[0].as_ptr(), auts[1].as_ptr(), REFERENCE, PROJECT)
			};
			CppOut::NftRelation(CppNft::from_raw(raw), JumpMode::RepeatSymbol)
		},
		rust: |auts| {
			let compose_with = if REFERENCE {
				compose_general_reference
			} else {
				compose_general
			};
			let result = compose_with(
				&auts[0],
				&auts[1],
				&[1],
				&[0],
				PROJECT,
				JumpMode::RepeatSymbol,
				CompositionNormalization::Full,
			);
			RustOut::NftRelation(
				result.expect("valid benchmark composition"),
				JumpMode::RepeatSymbol,
			)
		},
	}
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		spec(
			"nft_compose_general_direct",
			|auts| CppOut::Nft(cpp_all(mcb_nft_compose_general_direct_1_0, auts)),
			|auts| RustOut::Nft(rust_all(auts, 1, true)),
		),
		spec(
			"nft_compose_general",
			|auts| {
				CppOut::NftRelation(cpp_all(mcb_nft_compose_general_0_0, auts), JumpMode::NoJump)
			},
			|auts| RustOut::NftRelation(rust_all(auts, 0, false), JumpMode::NoJump),
		),
		spec(
			"nft_compose_general_1_0",
			|auts| {
				CppOut::NftRelation(cpp_all(mcb_nft_compose_general_1_0, auts), JumpMode::NoJump)
			},
			|auts| RustOut::NftRelation(rust_all(auts, 1, false), JumpMode::NoJump),
		),
		full_spec::<false, false>("nft_compose_general_full"),
		full_spec::<false, true>("nft_compose_general_full_project"),
		full_spec::<true, false>("nft_compose_general_reference_full"),
		full_spec::<true, true>("nft_compose_general_reference_full_project"),
	]
	.into_iter()
	.chain([
		multi_spec(
			"nft_compose_general_multi_repeat",
			|auts| {
				CppOut::NftRelation(
					cpp_multi(auts, JumpMode::RepeatSymbol, false),
					JumpMode::RepeatSymbol,
				)
			},
			|auts| {
				RustOut::NftRelation(
					rust_multi(auts, JumpMode::RepeatSymbol, false),
					JumpMode::RepeatSymbol,
				)
			},
		),
		multi_spec(
			"nft_compose_general_multi_repeat_project",
			|auts| {
				CppOut::NftRelation(
					cpp_multi(auts, JumpMode::RepeatSymbol, true),
					JumpMode::RepeatSymbol,
				)
			},
			|auts| {
				RustOut::NftRelation(
					rust_multi(auts, JumpMode::RepeatSymbol, true),
					JumpMode::RepeatSymbol,
				)
			},
		),
		multi_spec(
			"nft_compose_general_multi_append",
			|auts| {
				CppOut::NftRelation(
					cpp_multi(auts, JumpMode::AppendDontCares, false),
					JumpMode::AppendDontCares,
				)
			},
			|auts| {
				RustOut::NftRelation(
					rust_multi(auts, JumpMode::AppendDontCares, false),
					JumpMode::AppendDontCares,
				)
			},
		),
		multi_spec(
			"nft_compose_general_multi_append_project",
			|auts| {
				CppOut::NftRelation(
					cpp_multi(auts, JumpMode::AppendDontCares, true),
					JumpMode::AppendDontCares,
				)
			},
			|auts| {
				RustOut::NftRelation(
					rust_multi(auts, JumpMode::AppendDontCares, true),
					JumpMode::AppendDontCares,
				)
			},
		),
	])
	.collect()
}
