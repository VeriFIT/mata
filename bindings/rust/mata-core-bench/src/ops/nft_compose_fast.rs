use mata_core::ops::nft_compose::compose_fast_no_jump;
use mata_core::ops::nft_compose_fast::compose_fast;
use mata_core::ops::nft_composition::CompositionNormalization;
use mata_core::{JumpMode, Nft};

use super::{CppOut, NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft};

unsafe extern "C" {
	fn mcb_nft_compose_fast(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_compose_fast_no_jump(
		lhs: *const RawNft,
		rhs: *const RawNft,
		project: bool,
		result: *mut *mut RawNft,
	) -> i32;
}

fn cpp_compose_all(auts: &[CppNft]) -> CppOut {
	let mut result = auts[0].clone();
	for rhs in &auts[1..] {
		// SAFETY: both transducers are alive; the glue returns an owned result.
		result = CppNft::from_raw(unsafe { mcb_nft_compose_fast(result.as_ptr(), rhs.as_ptr()) });
	}
	CppOut::Nft(result)
}

fn rust_compose_all(auts: &[Nft]) -> RustOut {
	let mut result = auts[0].clone();
	for rhs in &auts[1..] {
		result = compose_fast(&result, rhs, 1, 0, true, JumpMode::RepeatSymbol)
			.expect("prepared inputs satisfy compose_fast preconditions");
	}
	RustOut::Nft(result)
}

// Keep rejected operands in the corpus so the checked entry point's validation is compared too.
fn cpp_checked_no_jump(auts: &[CppNft], project: bool) -> CppOut {
	let mut result = std::ptr::null_mut();
	// SAFETY: both transducers are alive and `result` stores the owned output on success.
	let status = unsafe {
		mcb_nft_compose_fast_no_jump(auts[0].as_ptr(), auts[1].as_ptr(), project, &raw mut result)
	};
	match status {
		0 => CppOut::NftRelation(CppNft::from_raw(result), JumpMode::NoJump),
		1 => CppOut::Bool(false),
		_ => panic!("libmata threw unexpectedly"),
	}
}

fn rust_checked_no_jump(auts: &[Nft], project: bool) -> RustOut {
	let normalization = if project {
		CompositionNormalization::Auto
	} else {
		CompositionNormalization::Trim
	};
	match compose_fast_no_jump(&auts[0], &auts[1], 1, 0, project, normalization) {
		Ok(result) => RustOut::NftRelation(result, JumpMode::NoJump),
		Err(_) => RustOut::Bool(false),
	}
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_compose_fast",
			arity: 0,
			mutates: false,
			prepare: &["skip_single_level"],
			cpp: |auts| cpp_compose_all(auts),
			rust: |auts| rust_compose_all(auts),
		},
		NftSpec {
			name: "nft_compose_fast_no_jump",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_checked_no_jump(auts, true),
			rust: |auts| rust_checked_no_jump(auts, true),
		},
		NftSpec {
			name: "nft_compose_fast_no_jump_keep_sync_trim",
			arity: 2,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_checked_no_jump(auts, false),
			rust: |auts| rust_checked_no_jump(auts, false),
		},
	]
}
