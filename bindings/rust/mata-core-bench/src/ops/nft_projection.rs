use mata_core::Nft;
use mata_core::nft::{JumpMode, Level};
use mata_core::ops::nft_projection::{project_out, project_to};

use super::{NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft};
use crate::ops::CppOut;

unsafe extern "C" {
	fn mcb_nft_project_out(aut: *const RawNft, level: u32) -> *mut RawNft;
	fn mcb_nft_project_to(aut: *const RawNft, level: u32) -> *mut RawNft;
	fn mcb_nft_project_out_01(aut: *const RawNft, mode: u32) -> *mut RawNft;
	fn mcb_nft_project_to_02(aut: *const RawNft, mode: u32) -> *mut RawNft;
}

fn cpp_project(
	op: unsafe extern "C" fn(*const RawNft, u32) -> *mut RawNft,
	aut: &CppNft,
	level: Level,
) -> CppOut {
	// SAFETY: `aut` is alive.
	CppOut::Nft(CppNft::from_raw(unsafe { op(aut.as_ptr(), level) }))
}

fn rust_project_out(aut: &Nft, level: Level) -> RustOut {
	RustOut::Nft(project_out(aut, &[level], JumpMode::RepeatSymbol).expect("a level left"))
}

fn rust_project_to(aut: &Nft, level: Level) -> RustOut {
	RustOut::Nft(project_to(aut, &[level], JumpMode::RepeatSymbol).expect("a level left"))
}

fn mode_code(mode: JumpMode) -> u32 {
	match mode {
		JumpMode::RepeatSymbol => 0,
		JumpMode::AppendDontCares => 1,
		JumpMode::NoJump => 2,
	}
}

macro_rules! multi_projection_spec {
	($name:literal, $cpp_op:ident, $rust_op:ident, $levels:expr, $mode:path) => {
		NftSpec {
			name: $name,
			arity: 1,
			mutates: false,
			prepare: &["skip_below_three_levels"],
			cpp: |auts| {
				// SAFETY: the input is alive and the mode is a valid enumerator.
				CppOut::Nft(CppNft::from_raw(unsafe {
					$cpp_op(auts[0].as_ptr(), mode_code($mode))
				}))
			},
			rust: |auts| RustOut::Nft($rust_op(&auts[0], $levels, $mode).expect("a level left")),
		}
	};
}

fn multi_level_specs() -> [NftSpec; 6] {
	[
		multi_projection_spec!(
			"nft_project_out_01",
			mcb_nft_project_out_01,
			project_out,
			&[0, 1],
			JumpMode::RepeatSymbol
		),
		multi_projection_spec!(
			"nft_project_out_01_append",
			mcb_nft_project_out_01,
			project_out,
			&[0, 1],
			JumpMode::AppendDontCares
		),
		multi_projection_spec!(
			"nft_project_out_01_no_jump",
			mcb_nft_project_out_01,
			project_out,
			&[0, 1],
			JumpMode::NoJump
		),
		multi_projection_spec!(
			"nft_project_to_02",
			mcb_nft_project_to_02,
			project_to,
			&[0, 2],
			JumpMode::RepeatSymbol
		),
		multi_projection_spec!(
			"nft_project_to_02_append",
			mcb_nft_project_to_02,
			project_to,
			&[0, 2],
			JumpMode::AppendDontCares
		),
		multi_projection_spec!(
			"nft_project_to_02_no_jump",
			mcb_nft_project_to_02,
			project_to,
			&[0, 2],
			JumpMode::NoJump
		),
	]
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_project_out_0",
			arity: 1,
			mutates: false,
			prepare: &["skip_single_level"],
			cpp: |auts| cpp_project(mcb_nft_project_out, &auts[0], 0),
			rust: |auts| rust_project_out(&auts[0], 0),
		},
		NftSpec {
			name: "nft_project_out_1",
			arity: 1,
			mutates: false,
			prepare: &["skip_single_level"],
			cpp: |auts| cpp_project(mcb_nft_project_out, &auts[0], 1),
			rust: |auts| rust_project_out(&auts[0], 1),
		},
		NftSpec {
			name: "nft_project_to_0",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_project(mcb_nft_project_to, &auts[0], 0),
			rust: |auts| rust_project_to(&auts[0], 0),
		},
		NftSpec {
			name: "nft_project_to_1",
			arity: 1,
			mutates: false,
			prepare: &["skip_single_level"],
			cpp: |auts| cpp_project(mcb_nft_project_to, &auts[0], 1),
			rust: |auts| rust_project_to(&auts[0], 1),
		},
	]
	.into_iter()
	.chain(multi_level_specs())
	.collect()
}
