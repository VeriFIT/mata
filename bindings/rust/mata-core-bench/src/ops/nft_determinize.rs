use mata_core::ops::inclusion::used_symbols;
use mata_core::ops::nft_determinize::{MinimizeAlgorithm, MinimizeError};
use mata_core::ops::{nft_complement, nft_determinize, nft_reduce};

use mata_core::JumpMode;

use super::nft_inclusion::NftAnswer;
use super::{NftSpec, RustOut};
use crate::cpp::{CppNft, RawNft, nft_bool1, nft1, take_words};
use crate::ops::CppOut;

unsafe extern "C" {
	fn mcb_nft_determinize(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_determinize_with_subset_map(
		aut: *const RawNft,
		map: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNft;
	fn mcb_nft_minimize(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_minimize_with(
		aut: *const RawNft,
		algorithm: i32,
		append_dont_cares: bool,
		nondeterministic: *mut bool,
	) -> *mut RawNft;
	fn mcb_nft_minimize_brzozowski(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_reduce(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_complement(aut: *const RawNft) -> *mut RawNft;
	fn mcb_nft_is_universal(aut: *const RawNft) -> i32;
	fn mcb_nft_is_universal_witness(aut: *const RawNft, len: *mut usize) -> *mut u32;
}

pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_determinize",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_determinize, &auts[0])),
			rust: |auts| RustOut::Nft(nft_determinize::determinize(&auts[0])),
		},
		NftSpec {
			name: "nft_determinize_with_subset_map",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_subset_map(&auts[0]),
			rust: |auts| rust_subset_map(&auts[0]),
		},
		NftSpec {
			name: "nft_minimize",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_minimize, &auts[0])),
			rust: |auts| RustOut::Nft(nft_determinize::minimize(&auts[0]).expect("valid levels")),
		},
		NftSpec {
			name: "nft_minimize_brzozowski",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_minimize_brzozowski, &auts[0])),
			rust: |auts| RustOut::Nft(nft_determinize::minimize_brzozowski(&auts[0])),
		},
		NftSpec {
			name: "nft_reduce",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_reduce, &auts[0])),
			rust: |auts| RustOut::Nft(nft_reduce::reduce(&auts[0])),
		},
		NftSpec {
			name: "nft_complement",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| CppOut::Nft(nft1(mcb_nft_complement, &auts[0])),
			rust: |auts| {
				let aut = &auts[0];
				RustOut::Nft(
					nft_complement::complement(aut, &used_symbols(&aut.aut.delta))
						.expect("valid levels"),
				)
			},
		},
	]
	.into_iter()
	.chain(universal_specs())
	.chain(minimize_specs())
	.collect()
}

fn universal_specs() -> Vec<NftSpec> {
	vec![
		NftSpec {
			name: "nft_is_universal",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let answer = nft_bool1(mcb_nft_is_universal, &auts[0]);
				CppOut::NftAnswer(NftAnswer::new(answer, None, JumpMode::RepeatSymbol))
			},
			rust: |auts| {
				let aut = &auts[0];
				let answer = nft_complement::is_universal(aut, &used_symbols(&aut.aut.delta))
					.expect("valid levels");
				RustOut::NftAnswer(NftAnswer::new(answer, None, JumpMode::RepeatSymbol))
			},
		},
		NftSpec {
			name: "nft_is_universal_witness",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| {
				let mut len = 0;
				// SAFETY: the input is alive and the glue writes the array length.
				let raw = unsafe { mcb_nft_is_universal_witness(auts[0].as_ptr(), &raw mut len) };
				let words = take_words(raw, len);
				let universal = words[0] != 0;
				let word = (!universal).then(|| words[2..].to_vec());
				CppOut::NftAnswer(NftAnswer::with_witness(
					universal,
					word,
					JumpMode::RepeatSymbol,
				))
			},
			rust: |auts| {
				let aut = &auts[0];
				let (universal, witness) =
					nft_complement::is_universal_with_witness(aut, &used_symbols(&aut.aut.delta))
						.expect("valid levels");
				RustOut::NftAnswer(NftAnswer::with_witness(
					universal,
					witness,
					JumpMode::RepeatSymbol,
				))
			},
		},
	]
}

fn cpp_subset_map(aut: &CppNft) -> CppOut {
	let mut len = 0;
	let mut words = std::ptr::null_mut();
	// SAFETY: the NFT is live and the glue writes the map pointer and length.
	let result =
		unsafe { mcb_nft_determinize_with_subset_map(aut.as_ptr(), &raw mut words, &raw mut len) };
	CppOut::NftWithMap(Some(CppNft::from_raw(result)), take_words(words, len))
}

fn rust_subset_map(aut: &mata_core::Nft) -> RustOut {
	let (aut, subsets) = nft_determinize::determinize_with_subset_map(aut);
	let mut words = Vec::with_capacity(subsets.iter().map(|subset| subset.len() + 1).sum());
	for subset in subsets {
		words.push(subset.len() as u32);
		words.extend(subset);
	}
	RustOut::NftWithMap(Some(aut), words)
}

fn cpp_minimize(aut: &CppNft, algorithm: i32, adc: bool) -> CppOut {
	let mut nondeterministic = false;
	// SAFETY: the NFT is live, the algorithm index is fixed by the spec, and the glue may write the flag.
	let raw =
		unsafe { mcb_nft_minimize_with(aut.as_ptr(), algorithm, adc, &raw mut nondeterministic) };
	let result = CppNft::from_raw(raw);
	if nondeterministic {
		CppOut::Bool(false)
	} else {
		CppOut::Nft(result)
	}
}

fn rust_minimize(
	aut: &mata_core::Nft,
	jump_mode: mata_core::JumpMode,
	algorithm: MinimizeAlgorithm,
) -> RustOut {
	match nft_determinize::minimize_with(aut, jump_mode, algorithm) {
		Ok(result) => RustOut::Nft(result),
		Err(MinimizeError::Nondeterministic(_)) => RustOut::Bool(false),
		Err(err) => panic!("{err}"),
	}
}

fn minimize_specs() -> [NftSpec; 4] {
	use mata_core::JumpMode::{AppendDontCares, RepeatSymbol};
	[
		NftSpec {
			name: "nft_minimize_auto_adc",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_minimize(&auts[0], 0, true),
			rust: |auts| rust_minimize(&auts[0], AppendDontCares, MinimizeAlgorithm::Auto),
		},
		NftSpec {
			name: "nft_minimize_flat_brzozowski",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_minimize(&auts[0], 1, false),
			rust: |auts| rust_minimize(&auts[0], RepeatSymbol, MinimizeAlgorithm::Brzozowski),
		},
		NftSpec {
			name: "nft_minimize_hopcroft",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_minimize(&auts[0], 2, false),
			rust: |auts| rust_minimize(&auts[0], RepeatSymbol, MinimizeAlgorithm::Hopcroft),
		},
		NftSpec {
			name: "nft_minimize_hopcroft_nondet",
			arity: 1,
			mutates: false,
			prepare: &[],
			cpp: |auts| cpp_minimize(&auts[0], 3, false),
			rust: |auts| rust_minimize(&auts[0], RepeatSymbol, MinimizeAlgorithm::HopcroftNondet),
		},
	]
}
