/** @file
 * @brief Products of interval NFAs: two transitions synchronise on the overlap of their intervals.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "../ffi/bridge/product.hh"

#include <functional>
#include <optional>
#include <utility>

using namespace mata::nfaintv;
using mata::Symbol;
using mata::ffi::ProductMap;

NfaIntv algorithms::product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	const Symbol first_epsilon,
	ProductMap* const product_map
) {
	NfaIntv product{};
	const ffi::PairCondition is_final{final_condition, false};
	ffi::ProductPairs pairs{product_map};
	is_final.check(ffi::product(lhs, rhs, is_final, first_epsilon, product, pairs));
	return product;
}

NfaIntv mata::nfaintv::intersection(
	const NfaIntv& lhs, const NfaIntv& rhs, const Symbol first_epsilon, ProductMap* const prod_map
) {
	NfaIntv product{};
	ffi::ProductPairs pairs{prod_map};
	ffi::check(ffi::intersection(lhs, rhs, first_epsilon, product, pairs));
	return product;
}

bool mata::nfaintv::is_intersection_empty(
	const NfaIntv& lhs, const NfaIntv& rhs, Run* const witness, const Symbol first_epsilon
) {
	if (witness == nullptr) {
		bool is_empty{false};
		ffi::check(ffi::is_disjoint(lhs, rhs, first_epsilon, is_empty));
		return is_empty;
	}

	std::optional<Word> word{};
	ffi::check(ffi::find_common_word(lhs, rhs, first_epsilon, word));
	if (!word.has_value()) { return true; }
	*witness = {.word = *std::move(word)};
	return false;
}
