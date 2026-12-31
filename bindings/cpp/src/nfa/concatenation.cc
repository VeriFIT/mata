/** @file
 * @brief Concatenation of NFAs.
 */

#include <utility>

#include "../combine.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

namespace mata::nfa {

Nfa concatenate(
	const Nfa& lhs,
	const Nfa& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(lhs, rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

Nfa concatenate(
	Nfa&& lhs,
	const Nfa& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), rhs, EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

Nfa concatenate(
	Nfa&& lhs,
	Nfa&& rhs,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return algorithms::concatenate_eps(
		std::move(lhs), std::move(rhs), EPSILON, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

Nfa algorithms::concatenate_eps(
	const Nfa& lhs,
	const Nfa& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		lhs, rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nfa algorithms::concatenate_eps(
	Nfa&& lhs,
	const Nfa& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), rhs, epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nfa algorithms::concatenate_eps(
	Nfa&& lhs,
	Nfa&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	return mata::internal::concatenate_eps(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, {.lhs = lhs_state_renaming, .rhs = rhs_state_renaming}
	);
}

Nfa& Nfa::concatenate(const Nfa& aut) & {
	check_num_of_states(num_of_states() + aut.num_of_states());
	// `aut` may be `*this`: its copy gets a post for every state too.
	delta.allocate(num_of_states());
	return concatenate(mata::internal::parts_of(aut));
}

Nfa& Nfa::concatenate(Nfa&& aut) & {
	// Self-concatenation: one controlled snapshot of the operand; `this` keeps its own content.
	if (this == &aut) { return concatenate(mata::internal::parts_of(aut)); }
	mata::internal::concatenate(*this, aut);
	return *this;
}

Nfa concatenate_nth_power(Nfa nfa_to_concatenate, const unsigned power) {
	return mata::internal::concatenate_nth_power(nfa_to_concatenate, power);
}

} // namespace mata::nfa
