#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::nft::CompositionNormalization;
using mata::nft::JumpMode;

namespace {

Nft* compose_direct(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_general_direct(
				   *lhs, *rhs, {1}, {0}, false, JumpMode::NoJump, CompositionNormalization::Trim
		)
			.value();
	});
}

Nft* compose(
	const Nft* lhs, const Nft* rhs, const mata::nft::Level lhs_sync_level, const mata::nft::Level rhs_sync_level
) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_general(
			*lhs, *rhs, {lhs_sync_level}, {rhs_sync_level}, false, JumpMode::NoJump, CompositionNormalization::Trim
		);
	});
}

Nft* compose_multi(const Nft* lhs, const Nft* rhs, const unsigned char mode, const bool project) {
	return boxed_nft([&] {
		const auto jump_mode{mode == 0 ? JumpMode::RepeatSymbol : JumpMode::AppendDontCares};
		return mata::nft::algorithms::compose_general(
			*lhs, *rhs, {0, 1}, {0, 1}, project, jump_mode, CompositionNormalization::Trim
		);
	});
}

} // namespace

extern "C" {

Nft* mcb_nft_compose_general_direct_1_0(const Nft* lhs, const Nft* rhs) { return compose_direct(lhs, rhs); }

Nft* mcb_nft_compose_general_1_0(const Nft* lhs, const Nft* rhs) { return compose(lhs, rhs, 1, 0); }

Nft* mcb_nft_compose_general_0_0(const Nft* lhs, const Nft* rhs) { return compose(lhs, rhs, 0, 0); }

Nft* mcb_nft_compose_general_multi(const Nft* lhs, const Nft* rhs, const unsigned char mode, const bool project) {
	return compose_multi(lhs, rhs, mode, project);
}

Nft* mcb_nft_compose_general_full(const Nft* lhs, const Nft* rhs, const bool reference, const bool project) {
	return boxed_nft([&] {
		const auto compose_with{
			reference ? mata::nft::algorithms::compose_general_reference : mata::nft::algorithms::compose_general
		};
		return compose_with(*lhs, *rhs, {1}, {0}, project, JumpMode::RepeatSymbol, CompositionNormalization::Full);
	});
}

} // extern "C"
