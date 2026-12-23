// Public composition with the arguments of automata-lib-bench's cc-programs/nft-compose.cc variants.
#include "mata/nft/algorithms.hh"
#include "nft-glue.hh"

using mata::nft::CompositionMode;
using mata::nft::CompositionNormalization;
using mata::nft::JumpMode;
using mata::nft::Level;

namespace {

Nft* compose(
	const Nft* lhs,
	const Nft* rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out,
	const JumpMode jump_mode,
	const CompositionMode mode,
	const CompositionNormalization normalization
) {
	return boxed_nft([&] {
		return mata::nft::compose(
			*lhs, *rhs, lhs_sync_level, rhs_sync_level, project_out, jump_mode, mode, normalization
		);
	});
}

Nft* compose_pair(const Nft* lhs, const Nft* rhs, const JumpMode jump_mode, const CompositionMode mode) {
	return compose(lhs, rhs, 1, 0, true, jump_mode, mode, CompositionNormalization::Auto);
}

Nft* compose_length(const Nft* lhs, const Nft* rhs, const Level lhs_sync_level) {
	return compose(
		lhs, rhs, lhs_sync_level, 0, false, JumpMode::NoJump, CompositionMode::Auto, CompositionNormalization::Trim
	);
}

Nft* compose_fast_normalized(const Nft* lhs, const Nft* rhs, const CompositionNormalization normalization) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_fast(*lhs, *rhs, 1, 0, true, JumpMode::RepeatSymbol, normalization);
	});
}

} // namespace

extern "C" {

Nft* mcb_nft_compose(const Nft* lhs, const Nft* rhs) {
	return compose_pair(lhs, rhs, JumpMode::RepeatSymbol, CompositionMode::Auto);
}

Nft* mcb_nft_compose_public_fast(const Nft* lhs, const Nft* rhs) {
	return compose_pair(lhs, rhs, JumpMode::NoJump, CompositionMode::Auto);
}

Nft* mcb_nft_compose_fast_generated(const Nft* lhs, const Nft* rhs) {
	return compose_fast_normalized(lhs, rhs, CompositionNormalization::GeneratedOnly);
}

Nft* mcb_nft_compose_fast_full(const Nft* lhs, const Nft* rhs) {
	return compose_fast_normalized(lhs, rhs, CompositionNormalization::Full);
}

Nft* mcb_nft_compose_fast_full_keep_sync(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_fast(
			*lhs, *rhs, 1, 0, false, JumpMode::RepeatSymbol, CompositionNormalization::Full
		);
	});
}

Nft* mcb_nft_compose_fast_append(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] {
		return mata::nft::algorithms::compose_fast(
			*lhs, *rhs, 1, 0, true, JumpMode::AppendDontCares, CompositionNormalization::Auto
		);
	});
}

Nft* mcb_nft_compose_general(const Nft* lhs, const Nft* rhs) {
	return compose_pair(lhs, rhs, JumpMode::RepeatSymbol, CompositionMode::General);
}

Nft* mcb_nft_compose_length_formula_1_0(const Nft* lhs, const Nft* rhs) { return compose_length(lhs, rhs, 1); }

Nft* mcb_nft_compose_length_formula_0_0(const Nft* lhs, const Nft* rhs) { return compose_length(lhs, rhs, 0); }

Nft* mcb_nft_compose_multi(const Nft* lhs, const Nft* rhs) {
	return boxed_nft([&] {
		return mata::nft::compose(
			*lhs, *rhs, mata::utils::OrdVector<Level>{0, 1}, mata::utils::OrdVector<Level>{0, 1}, true,
			JumpMode::RepeatSymbol, CompositionMode::General, CompositionNormalization::Auto
		);
	});
}

int mcb_nft_are_equivalent_no_jump(const Nft* lhs, const Nft* rhs) {
	return guarded([&] { return mata::nft::are_equivalent(*lhs, *rhs, JumpMode::NoJump) ? 1 : 0; }, -1);
}

int mcb_nft_are_equivalent_adc(const Nft* lhs, const Nft* rhs) {
	return guarded([&] { return mata::nft::are_equivalent(*lhs, *rhs, JumpMode::AppendDontCares) ? 1 : 0; }, -1);
}

} // extern "C"
