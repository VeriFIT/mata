/** @file
 * @brief Concatenation of NFTs.
 */

#include <utility>

#include "../combine.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

namespace mata::nft {

Nft concatenate(
	const Nft& lhs,
	const Nft& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

Nft concatenate(
	Nft&& lhs,
	const Nft& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

Nft concatenate(
	Nft&& lhs,
	Nft&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), std::move(rhs), EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

Nft algorithms::concatenate_eps(
	const Nft& lhs,
	const Nft& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		lhs, rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nft algorithms::concatenate_eps(
	Nft&& lhs,
	const Nft& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nft algorithms::concatenate_eps(
	Nft&& lhs,
	Nft&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nft& Nft::concatenate(const Nft& aut) & {
	check_num_of_states(num_of_states() + aut.num_of_states());
	// `aut` may be `*this`: its copy gets a post for every state too.
	delta.allocate(num_of_states());
	// Room for both operands before the second one is copied, which keeps the peak memory low.
	delta.reserve(num_of_states() + aut.num_of_states());
	return concatenate(mata::internal::parts_of(aut));
}

Nft& Nft::concatenate(Nft&& aut) & {
	// Self-concatenation: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &aut) { return concatenate(mata::internal::parts_of(aut)); }
	mata::internal::concatenate(*this, aut);
	return *this;
}

Nft concatenate_nth_power(Nft nft_to_concatenate, const unsigned power) {
	return mata::internal::concatenate_nth_power(nft_to_concatenate, power);
}

} // namespace mata::nft
