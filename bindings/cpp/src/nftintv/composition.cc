/** @file
 * @brief Composition of two interval NFTs.
 */

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"

#include "../ffi/bridge/compose.hh"
#include "../ffi/check.hh"
#include "../nft/nft-internal.hh"

#include <optional>
#include <string_view>

namespace mata::nftintv {

using mata::ffi::CompositionWay;
using mata::nft::internal::compose_in_way;
using mata::utils::OrdVector;

NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionMode composition_mode,
	const CompositionNormalization normalization
) {
	const std::string_view caller{"compose"};
	ffi::check(
		ffi::nft_check_composition(lhs, rhs, {lhs_sync_levels, rhs_sync_levels, !project_out_sync_levels}, caller)
	);
	return *compose_in_way(
		nft::internal::way_of(composition_mode, jump_mode, lhs_sync_levels.size()), caller, lhs, rhs, lhs_sync_levels,
		rhs_sync_levels, project_out_sync_levels, jump_mode, normalization
	);
}

NftIntv algorithms::compose_fast(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::OnLevel, "compose_fast", lhs, rhs, {lhs_sync_level}, {rhs_sync_level}, project_out_sync_levels,
		jump_mode, normalization
	);
}

NftIntv algorithms::compose_fast_no_jump(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::OnLevel, "compose_fast_no_jump", lhs, rhs, {lhs_sync_level}, {rhs_sync_level},
		project_out_sync_levels, JumpMode::NoJump, normalization
	);
}

NftIntv algorithms::compose_general(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return *compose_in_way(
		CompositionWay::General, "compose_general", lhs, rhs, lhs_sync_levels, rhs_sync_levels, project_out_sync_levels,
		jump_mode, normalization
	);
}

std::optional<NftIntv> algorithms::compose_general_direct(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const OrdVector<Level>& lhs_sync_levels,
	const OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	return compose_in_way(
		CompositionWay::Direct, "compose_general_direct", lhs, rhs, lhs_sync_levels, rhs_sync_levels,
		project_out_sync_levels, jump_mode, normalization
	);
}

std::optional<NftIntv> algorithms::compose_identity_jumps(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level,
	const Level rhs_sync_level,
	const bool project_out_sync_levels,
	const CompositionNormalization normalization
) {
	return compose_in_way(
		CompositionWay::Identities, "compose_identity_jumps", lhs, rhs, {lhs_sync_level}, {rhs_sync_level},
		project_out_sync_levels, JumpMode::RepeatSymbol, normalization
	);
}

} // namespace mata::nftintv
