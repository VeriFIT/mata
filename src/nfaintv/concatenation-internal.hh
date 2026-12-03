/** @file
 * @brief The connection of the operands of a concatenation of interval NFAs, shared by @c NfaIntv::concatenate() and
 *  @c algorithms::concatenate_eps(); not installed.
 */

#ifndef MATA_SRC_NFAINTV_CONCATENATION_INTERNAL_HH_
#define MATA_SRC_NFAINTV_CONCATENATION_INTERNAL_HH_

#include "mata/nfaintv/delta.hh"
#include "mata/nfaintv/types.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::nfaintv::internal {

/**
 * @brief Connects the operands of a concatenation whose rhs delta is already appended at @p offset, as
 *  @c mata::nfa::internal::connect_concatenation().
 *
 * Every lhs final state takes over the transitions of every shifted rhs initial state: the posts of the rhs initial
 *  states are united into one connector post, which each lhs final state unites with its own post.
 *
 * @param[in] lhs_final The lhs final states; may be the final states of the automaton owning @p delta.
 * @param[in] num_of_states The number of states of the concatenation, which the returned set covers.
 * @return The final states of the concatenation: the shifted rhs final states, and the lhs final states when an rhs
 *  initial state is final.
 */
inline utils::SparseSet<State> connect_concatenation(
	Delta& delta,
	const utils::SparseSet<State>& lhs_final,
	const utils::SparseSet<State>& rhs_initial,
	const utils::SparseSet<State>& rhs_final,
	const State offset,
	const size_t num_of_states
) {
	utils::SparseSet<State> result_final{};
	result_final.reserve(num_of_states);
	for (const State rhs_final_state : rhs_final) { result_final.insert(offset + rhs_final_state); }

	IntervalPostBuilder builder;
	IntervalPost connector;
	bool rhs_initial_is_final{false};
	if (rhs_initial.size() == 1) {
		const State rhs_initial_state{*rhs_initial.begin()};
		rhs_initial_is_final = rhs_final.contains(rhs_initial_state);
		connector = delta[offset + rhs_initial_state];
	} else {
		for (const State rhs_initial_state : rhs_initial) {
			rhs_initial_is_final = rhs_initial_is_final || rhs_final.contains(rhs_initial_state);
			builder.add(delta[offset + rhs_initial_state]);
		}
		connector = builder.build();
	}

	for (const State lhs_final_state : lhs_final) {
		if (rhs_initial_is_final) { result_final.insert(lhs_final_state); }
		if (connector.empty()) { continue; }
		if (delta[lhs_final_state].empty()) {
			delta.mutable_post(lhs_final_state) = connector;
			continue;
		}
		builder.add(delta[lhs_final_state]);
		builder.add(connector);
		delta.mutable_post(lhs_final_state) = builder.build();
	}
	return result_final;
}

} // namespace mata::nfaintv::internal

#endif // MATA_SRC_NFAINTV_CONCATENATION_INTERNAL_HH_
