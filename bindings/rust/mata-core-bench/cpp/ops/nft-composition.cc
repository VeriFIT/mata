#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::nft::CompositionNormalization;
using mata::nft::JumpMode;

namespace {

Nft* compose(
	const Nft* lhs,
	const Nft* rhs,
	const mata::nft::Level lhs_sync_level,
	const mata::nft::Level rhs_sync_level,
	const bool project_out,
	const JumpMode jump_mode
) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_general_reference(
			*lhs, *rhs, {lhs_sync_level}, {rhs_sync_level}, project_out, jump_mode, CompositionNormalization::Auto
		);
	});
}

} // namespace

extern "C" {

Nft* mcb_nft_compose_general_reference(const Nft* lhs, const Nft* rhs) {
	return compose(lhs, rhs, 1, 0, true, JumpMode::RepeatSymbol);
}

Nft* mcb_nft_compose_general_reference_length_formula_1_0(const Nft* lhs, const Nft* rhs) {
	return compose(lhs, rhs, 1, 0, false, JumpMode::NoJump);
}

Nft* mcb_nft_compose_general_reference_length_formula_0_0(const Nft* lhs, const Nft* rhs) {
	return compose(lhs, rhs, 0, 0, false, JumpMode::NoJump);
}

} // extern "C"
