/** @file
 * @brief Products of interval NFTs.
 */

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/operations.hh"

#include "../ffi/bridge/product.hh"

#include <functional>

namespace mata::nftintv {

using ffi::ProductMap;

namespace {
/// The final states for all final pairs inside of jumps stand for no single pair.
void erase_joint_final_states(ProductMap* const product_map) {
	if (product_map != nullptr) { product_map->erase({Limits::max_state, Limits::max_state}); }
}
} // namespace

NftIntv intersection(
	const NftIntv& lhs,
	const NftIntv& rhs,
	ProductMap* const prod_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	NftIntv product{};
	ffi::ProductPairs pairs{prod_map};
	ffi::check(
		ffi::nft_intersection(
			lhs, rhs,
			{.mode = jump_mode,
			 .dont_care_matches_epsilon = false,
			 .first_auxiliary = lhs_first_aux_state,
			 .second_auxiliary = rhs_first_aux_state},
			product, pairs
		)
	);
	erase_joint_final_states(prod_map);
	return product;
}

NftIntv algorithms::product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* const product_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	NftIntv product{};
	const ffi::PairCondition is_final{final_condition, false};
	ffi::ProductPairs pairs{product_map};
	is_final.check(
		ffi::nft_product(
			lhs, rhs, is_final,
			{.mode = jump_mode,
			 .dont_care_matches_epsilon = false,
			 .first_auxiliary = lhs_first_aux_state,
			 .second_auxiliary = rhs_first_aux_state},
			product, pairs
		)
	);
	erase_joint_final_states(product_map);
	return product;
}

} // namespace mata::nftintv
