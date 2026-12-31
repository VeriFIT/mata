/** @file
 * @brief Intersection of NFTs.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

#include "../ffi/bridge/product.hh"

#include <functional>

using namespace mata::nft;
using mata::ffi::ProductMap;

namespace {
Nft product_with_options(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	const mata::ffi::ProductOptions& options,
	ProductMap* const product_map
) {
	Nft product{};
	const mata::ffi::PairCondition is_final{final_condition, false};
	mata::ffi::ProductPairs pairs{product_map};
	is_final.check(mata::ffi::nft_product(lhs, rhs, is_final, options, product, pairs));
	return product;
}
} // Anonymous namespace.

Nft mata::nft::intersection(
	const Nft& lhs,
	const Nft& rhs,
	ProductMap* prod_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	Nft product{};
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
	return product;
}

Nft mata::nft::algorithms::product(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	ProductMap* product_map,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	return product_with_options(
		lhs, rhs, final_condition,
		{.mode = jump_mode,
		 .dont_care_matches_epsilon = false,
		 .first_auxiliary = lhs_first_aux_state,
		 .second_auxiliary = rhs_first_aux_state},
		product_map
	);
}

Nft mata::nft::algorithms::composition_product(
	const Nft& lhs,
	const Nft& rhs,
	const std::function<bool(State, State)>& final_condition,
	const JumpMode jump_mode,
	const State lhs_first_aux_state,
	const State rhs_first_aux_state
) {
	return product_with_options(
		lhs, rhs, final_condition,
		{.mode = jump_mode,
		 .dont_care_matches_epsilon = true,
		 .first_auxiliary = lhs_first_aux_state,
		 .second_auxiliary = rhs_first_aux_state},
		nullptr
	);
}
