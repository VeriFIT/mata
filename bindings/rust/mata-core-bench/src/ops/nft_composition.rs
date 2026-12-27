use mata_core::ops::nft_composition::{CompositionNormalization, compose_general_reference};
use mata_core::{JumpMode, Nft};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft, nft2};

unsafe extern "C" {
	fn mcb_nft_compose_general_reference(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_general_reference_length_formula_1_0(
		lhs: *const RawNft,
		rhs: *const RawNft,
	) -> *mut RawNft;
	fn mcb_nft_compose_general_reference_length_formula_0_0(
		lhs: *const RawNft,
		rhs: *const RawNft,
	) -> *mut RawNft;
}

type CppCompose = unsafe extern "C" fn(*const RawNft, *const RawNft) -> *mut RawNft;

fn cpp_all(op: CppCompose, auts: &[CppNft]) -> CppOut {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		result = nft2(op, &result, rhs);
	}
	CppOut::Nft(result)
}

fn rust_all(
	auts: &[Nft],
	lhs_sync_level: u32,
	rhs_sync_level: u32,
	project_out: bool,
	jump_mode: JumpMode,
) -> RustOut {
	let (first, rest) = auts.split_first().expect("a nonempty NFT group");
	let mut result = first.clone();
	for rhs in rest {
		result = compose_general_reference(
			&result,
			rhs,
			&[lhs_sync_level],
			&[rhs_sync_level],
			project_out,
			jump_mode,
			CompositionNormalization::Auto,
		)
		.expect("valid benchmark composition");
	}
	RustOut::Nft(result)
}

fn cpp_projected(auts: &mut [CppNft]) -> CppOut {
	cpp_all(mcb_nft_compose_general_reference, auts)
}

fn cpp_length_1_0(auts: &mut [CppNft]) -> CppOut {
	cpp_all(mcb_nft_compose_general_reference_length_formula_1_0, auts)
}

fn cpp_length_0_0(auts: &mut [CppNft]) -> CppOut {
	cpp_all(mcb_nft_compose_general_reference_length_formula_0_0, auts)
}

fn rust_projected(auts: &mut [Nft]) -> RustOut {
	rust_all(auts, 1, 0, true, JumpMode::RepeatSymbol)
}

fn rust_length_1_0(auts: &mut [Nft]) -> RustOut {
	rust_all(auts, 1, 0, false, JumpMode::NoJump)
}

fn rust_length_0_0(auts: &mut [Nft]) -> RustOut {
	rust_all(auts, 0, 0, false, JumpMode::NoJump)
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

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		spec(
			"nft_compose_general_reference",
			cpp_projected,
			rust_projected,
		),
		spec(
			"nft_compose_general_reference_length_formula_1_0",
			cpp_length_1_0,
			rust_length_1_0,
		),
		spec(
			"nft_compose_general_reference_length_formula_0_0",
			cpp_length_0_0,
			rust_length_0_0,
		),
	]
}
