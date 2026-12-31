/** @file
 * @brief NFA intersection (product) construction.
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

#include "../ffi/bridge/product.hh"

#include <functional>
#include <optional>
#include <utility>

using namespace mata::nfa;
using mata::Symbol;
using mata::ffi::ProductMap;

Nfa mata::nfa::algorithms::product(
	const Nfa& lhs,
	const Nfa& rhs,
	const std::function<bool(State, State)>& final_condition,
	const Symbol first_epsilon,
	ProductMap* product_map
) {
	Nfa product{};
	const ffi::PairCondition is_final{final_condition, false};
	ffi::ProductPairs pairs{product_map};
	is_final.check(ffi::product(lhs, rhs, is_final, first_epsilon, product, pairs));
	return product;
}

Nfa mata::nfa::intersection(const Nfa& lhs, const Nfa& rhs, const Symbol first_epsilon, ProductMap* prod_map) {
	Nfa product{};
	ffi::ProductPairs pairs{prod_map};
	ffi::check(ffi::intersection(lhs, rhs, first_epsilon, product, pairs));
	return product;
}

bool mata::nfa::is_intersection_empty(const Nfa& lhs, const Nfa& rhs, Run* const witness, const Symbol first_epsilon) {
	if (witness == nullptr) {
		bool is_empty{false};
		ffi::check(ffi::is_disjoint(lhs, rhs, first_epsilon, is_empty));
		return is_empty;
	}

	std::optional<Word> word{};
	ffi::check(ffi::find_common_word(lhs, rhs, first_epsilon, word));
	if (!word.has_value()) { return true; }
	witness->word = *std::move(word);
	return false;
}
