use mata_core::ops::{nft_inclusion, nft_product};
use mata_core::{JumpMode, Nft, State};

use super::nft_inclusion::NftAnswer;
use super::{NftSpec, REQUIRE_EQUAL_LEVELS, RustOut};
use crate::cpp::{RawNft, nft_bool1, nft_bool2, nft2};
use crate::ops::CppOut;

unsafe extern "C" {
	fn mcb_nft_intersection(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_intersection_adc(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_intersection_no_jump(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_composition_product(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_composition_product_no_jump(lhs: *const RawNft, rhs: *const RawNft) -> *mut RawNft;
	fn mcb_nft_product_aux(
		lhs: *const RawNft,
		rhs: *const RawNft,
		map: *mut *mut u32,
		len: *mut usize,
	) -> *mut RawNft;
	fn mcb_nft_is_included(smaller: *const RawNft, bigger: *const RawNft) -> i32;
	fn mcb_nft_is_included_adc(smaller: *const RawNft, bigger: *const RawNft) -> i32;
	fn mcb_nft_is_included_no_jump(smaller: *const RawNft, bigger: *const RawNft) -> i32;
	fn mcb_nft_is_included_self(aut: *const RawNft) -> i32;
	fn mcb_nft_are_equivalent(lhs: *const RawNft, rhs: *const RawNft) -> i32;
	fn mcb_nft_are_equivalent_no_jump(lhs: *const RawNft, rhs: *const RawNft) -> i32;
}

/// Jumps from the transitions libmata's `wind_jumps` can merge.
const WOUND: &[&str] = &["wind_jumps"];
/// Inputs with jumps only.
const WOUND_ONLY: &[&str] = &["wind_jumps", "skip_no_jumps"];
/// [`mata_core::DONT_CARE`] instead of the least symbol.
const DONT_CARE: &[&str] = &["dont_care_first_symbol"];
/// [`mata_core::DONT_CARE`] instead of the least symbol, then jumps.
const DONT_CARE_WOUND: &[&str] = &["dont_care_first_symbol", "wind_jumps"];

const PRODUCT: &[&str] = &[REQUIRE_EQUAL_LEVELS];
const WOUND_PRODUCT: &[&str] = &["wind_jumps", REQUIRE_EQUAL_LEVELS];
const DONT_CARE_PRODUCT: &[&str] = &["dont_care_first_symbol", REQUIRE_EQUAL_LEVELS];
const DONT_CARE_WOUND_PRODUCT: &[&str] =
	&["dont_care_first_symbol", "wind_jumps", REQUIRE_EQUAL_LEVELS];

fn intersection(auts: &[Nft], jump_mode: JumpMode) -> RustOut {
	RustOut::Nft(
		nft_product::intersection(&auts[0], &auts[1], None, jump_mode, State::MAX, State::MAX)
			.expect("the same number of levels"),
	)
}

/// The product as composition builds it, with every state of both operands a non-auxiliary one.
fn composition_product(auts: &[Nft], jump_mode: JumpMode) -> RustOut {
	let (lhs, rhs) = (&auts[0], &auts[1]);
	let both_final = |lhs_state, rhs_state| {
		lhs.aut.final_.contains(lhs_state) && rhs.aut.final_.contains(rhs_state)
	};
	RustOut::Nft(nft_product::composition_product(
		lhs,
		rhs,
		both_final,
		jump_mode,
		State::try_from(lhs.num_states()).expect("states fit"),
		State::try_from(rhs.num_states()).expect("states fit"),
	))
}

fn is_included(smaller: &Nft, bigger: &Nft, jump_mode: JumpMode) -> RustOut {
	let answer = nft_inclusion::is_included(smaller, bigger, jump_mode).expect("valid levels");
	RustOut::NftAnswer(NftAnswer::new(answer, None, jump_mode))
}

fn is_included_self(aut: &Nft) -> RustOut {
	let answer =
		nft_inclusion::is_included(aut, aut, JumpMode::RepeatSymbol).expect("valid levels");
	RustOut::NftAnswer(NftAnswer::new_unary_inclusion(
		answer,
		JumpMode::RepeatSymbol,
	))
}

fn are_equivalent(auts: &[Nft], jump_mode: JumpMode) -> RustOut {
	RustOut::Bool(
		nft_inclusion::are_equivalent(&auts[0], &auts[1], jump_mode).expect("valid levels"),
	)
}

fn product_aux(auts: &[Nft]) -> RustOut {
	let (lhs, rhs) = (&auts[0], &auts[1]);
	let lhs_final_only = |lhs_state, rhs_state| {
		lhs.aut.final_.contains(lhs_state) && !rhs.aut.final_.contains(rhs_state)
	};
	let mut map = nft_product::ProductMap::new();
	let product = nft_product::product(
		lhs,
		rhs,
		lhs_final_only,
		Some(&mut map),
		JumpMode::NoJump,
		2,
		2,
	);
	let mut entries: Vec<_> = map.into_iter().collect();
	entries.sort_unstable_by_key(|&(pair, _)| pair);
	let words = entries
		.into_iter()
		.flat_map(|((lhs, rhs), product)| [lhs, rhs, product])
		.collect();
	RustOut::NftWithMap(Some(product), words)
}

fn spec(
	name: &'static str,
	arity: usize,
	prepare: &'static [&'static str],
	cpp: fn(&mut [crate::cpp::CppNft]) -> CppOut,
	rust: fn(&mut [Nft]) -> RustOut,
) -> NftSpec {
	NftSpec {
		name,
		arity,
		mutates: false,
		prepare,
		cpp,
		rust,
	}
}

#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
pub(super) fn specs() -> Vec<NftSpec> {
	vec![
		spec(
			"nft_intersection",
			2,
			PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_intersection_jumps",
			2,
			WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_intersection_jumps_adc",
			2,
			WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection_adc, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::AppendDontCares),
		),
		spec(
			"nft_intersection_no_jump",
			2,
			WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection_no_jump, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::NoJump),
		),
		spec(
			"nft_composition_product",
			2,
			PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_composition_product, &auts[0], &auts[1])),
			|auts| composition_product(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_composition_product_jumps",
			2,
			WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_composition_product, &auts[0], &auts[1])),
			|auts| composition_product(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_composition_product_no_jump",
			2,
			WOUND_PRODUCT,
			|auts| {
				CppOut::Nft(nft2(
					mcb_nft_composition_product_no_jump,
					&auts[0],
					&auts[1],
				))
			},
			|auts| composition_product(auts, JumpMode::NoJump),
		),
		spec(
			"nft_product_aux",
			2,
			DONT_CARE_PRODUCT,
			|auts| {
				let mut len = 0;
				let mut words = std::ptr::null_mut();
				// SAFETY: both inputs are alive and the glue writes the map pointer and length.
				let product = unsafe {
					mcb_nft_product_aux(
						auts[0].as_ptr(),
						auts[1].as_ptr(),
						&raw mut words,
						&raw mut len,
					)
				};
				CppOut::NftWithMap(
					Some(crate::cpp::CppNft::from_raw(product)),
					crate::cpp::take_words(words, len),
				)
			},
			|auts| product_aux(auts),
		),
		spec(
			"nft_is_included",
			2,
			&[],
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included, &auts[0], &auts[1]),
					None,
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::RepeatSymbol),
		),
		spec(
			"nft_is_included_jumps",
			2,
			WOUND,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included, &auts[0], &auts[1]),
					None,
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::RepeatSymbol),
		),
		spec(
			"nft_is_included_jumps_adc",
			2,
			WOUND,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included_adc, &auts[0], &auts[1]),
					None,
					JumpMode::AppendDontCares,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::AppendDontCares),
		),
		spec(
			"nft_is_included_no_jump",
			2,
			WOUND,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included_no_jump, &auts[0], &auts[1]),
					None,
					JumpMode::NoJump,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::NoJump),
		),
		spec(
			"nft_is_included_self",
			1,
			&[],
			|auts| {
				CppOut::NftAnswer(NftAnswer::new_unary_inclusion(
					nft_bool1(mcb_nft_is_included_self, &auts[0]),
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included_self(&auts[0]),
		),
		spec(
			"nft_is_included_self_jumps",
			1,
			WOUND_ONLY,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new_unary_inclusion(
					nft_bool1(mcb_nft_is_included_self, &auts[0]),
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included_self(&auts[0]),
		),
		spec(
			"nft_are_equivalent",
			2,
			&[],
			|auts| CppOut::Bool(nft_bool2(mcb_nft_are_equivalent, &auts[0], &auts[1])),
			|auts| are_equivalent(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_are_equivalent_jumps",
			2,
			WOUND,
			|auts| CppOut::Bool(nft_bool2(mcb_nft_are_equivalent, &auts[0], &auts[1])),
			|auts| are_equivalent(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_are_equivalent_no_jump",
			2,
			WOUND,
			|auts| {
				CppOut::Bool(nft_bool2(
					mcb_nft_are_equivalent_no_jump,
					&auts[0],
					&auts[1],
				))
			},
			|auts| are_equivalent(auts, JumpMode::NoJump),
		),
		spec(
			"nft_intersection_dc",
			2,
			DONT_CARE_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_intersection_dc_jumps",
			2,
			DONT_CARE_WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_intersection_dc_jumps_adc",
			2,
			DONT_CARE_WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_intersection_adc, &auts[0], &auts[1])),
			|auts| intersection(auts, JumpMode::AppendDontCares),
		),
		spec(
			"nft_composition_product_dc",
			2,
			DONT_CARE_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_composition_product, &auts[0], &auts[1])),
			|auts| composition_product(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_composition_product_dc_jumps",
			2,
			DONT_CARE_WOUND_PRODUCT,
			|auts| CppOut::Nft(nft2(mcb_nft_composition_product, &auts[0], &auts[1])),
			|auts| composition_product(auts, JumpMode::RepeatSymbol),
		),
		spec(
			"nft_is_included_dc",
			2,
			DONT_CARE,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included, &auts[0], &auts[1]),
					None,
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::RepeatSymbol),
		),
		spec(
			"nft_is_included_dc_jumps_adc",
			2,
			DONT_CARE_WOUND,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new(
					nft_bool2(mcb_nft_is_included_adc, &auts[0], &auts[1]),
					None,
					JumpMode::AppendDontCares,
				))
			},
			|auts| is_included(&auts[0], &auts[1], JumpMode::AppendDontCares),
		),
		spec(
			"nft_is_included_self_dc",
			1,
			DONT_CARE_WOUND,
			|auts| {
				CppOut::NftAnswer(NftAnswer::new_unary_inclusion(
					nft_bool1(mcb_nft_is_included_self, &auts[0]),
					JumpMode::RepeatSymbol,
				))
			},
			|auts| is_included_self(&auts[0]),
		),
		spec(
			"nft_are_equivalent_dc",
			2,
			DONT_CARE,
			|auts| CppOut::Bool(nft_bool2(mcb_nft_are_equivalent, &auts[0], &auts[1])),
			|auts| are_equivalent(auts, JumpMode::RepeatSymbol),
		),
	]
}
