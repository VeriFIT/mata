/** @file
 * @brief Concrete algorithms on interval NFAs: concatenation and reductions.
 */

#include "mata/nfaintv/algorithms.hh"

#include "../ffi/bridge/reduce.hh"
#include "../ffi/check.hh"

#include <utility>

using namespace mata::nfaintv;
using mata::nfa::Nfa;

namespace nfa_algorithms = mata::nfa::algorithms;

namespace {

/// Runs @p operation on the numbered @p aut and maps the resulting automaton back.
template <typename Operation> NfaIntv map_unary(const NfaIntv& aut, Operation&& operation) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(std::forward<Operation>(operation)(partition.to_nfa(aut)));
}

} // namespace

std::vector<State> algorithms::identical_successor_classes(
	const NfaIntv& aut, const size_t num_of_states, const std::span<const Level> levels
) {
	std::vector<State> class_of{};
	ffi::check(ffi::identical_successor_classes(aut, num_of_states, levels, class_of));
	return class_of;
}

Simlib::Util::BinaryRelation algorithms::compute_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_relation(partition.to_nfa(aut), params);
}

Simlib::Util::PartitionRelation algorithms::compute_partition_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_partition_relation(partition.to_nfa(aut), params);
}

NfaIntv algorithms::reduce_simulation(const NfaIntv& aut, StateRenaming& state_renaming) {
	return map_unary(aut, [&](const Nfa& mapped) { return nfa_algorithms::reduce_simulation(mapped, state_renaming); });
}

NfaIntv algorithms::quotient_by_simulation(
	const NfaIntv& nfa,
	const Simlib::Util::BinaryRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* const states,
	StateRenaming* const state_renaming
) {
	return map_unary(nfa, [&](const Nfa& mapped) {
		return nfa_algorithms::quotient_by_simulation(mapped, sim_relation, quot_proj, states, state_renaming);
	});
}

NfaIntv algorithms::quotient_by_simulation(
	const NfaIntv& nfa,
	const Simlib::Util::PartitionRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* const states,
	StateRenaming* const state_renaming
) {
	return map_unary(nfa, [&](const Nfa& mapped) {
		return nfa_algorithms::quotient_by_simulation(mapped, sim_relation, quot_proj, states, state_renaming);
	});
}

NfaIntv algorithms::reduce_residual(
	const NfaIntv& nfa, StateRenaming& state_renaming, const std::string& type, const std::string& direction
) {
	return map_unary(nfa, [&](const Nfa& mapped) {
		return nfa_algorithms::reduce_residual(mapped, state_renaming, type, direction);
	});
}

NfaIntv algorithms::reduce_residual_with(const NfaIntv& nfa) {
	return map_unary(nfa, [](const Nfa& mapped) { return nfa_algorithms::reduce_residual_with(mapped); });
}

NfaIntv algorithms::reduce_residual_after(const NfaIntv& nfa) {
	return map_unary(nfa, [](const Nfa& mapped) { return nfa_algorithms::reduce_residual_after(mapped); });
}

NfaIntv algorithms::reduce_sat(
	const NfaIntv& nfa, const std::string& type, const std::string& solver, const std::string& epsilon
) {
	return map_unary(nfa, [&](const Nfa& mapped) { return nfa_algorithms::reduce_sat(mapped, type, solver, epsilon); });
}

NfaIntv algorithms::reduce_qbf(const NfaIntv& nfa, const std::string& solver, const std::string& epsilon) {
	return map_unary(nfa, [&](const Nfa& mapped) { return nfa_algorithms::reduce_qbf(mapped, solver, epsilon); });
}
