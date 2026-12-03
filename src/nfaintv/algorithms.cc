/** @file
 * @brief Concrete algorithms on interval NFAs. Determinization, complement, universality and concatenation run on
 *  the intervals; the others run on @c mata::nfa::Nfa over an alphabet partition.
 */

#include "mata/nfaintv/algorithms.hh"

#include "concatenation-internal.hh"
#include "mata/alphabet.hh"

#include "subset-construction.hh"

#include <type_traits>
#include <utility>

using namespace mata::nfaintv;
using mata::EnumAlphabet;
using mata::nfa::Nfa;
using mata::utils::OrdVector;

namespace nfa_algorithms = mata::nfa::algorithms;

namespace {

using NfaMacrostateDiscover = std::function<bool(const Nfa&, State, const StateSet&)>;

/// The interval callback @p interval_discover as a callback on the numbered automaton built so far.
std::optional<NfaMacrostateDiscover> numbered_discover(
	const AlphabetPartition& partition, std::optional<algorithms::MacrostateDiscover> interval_discover
) {
	if (!interval_discover.has_value()) { return std::nullopt; }
	return NfaMacrostateDiscover{[&partition, discover = std::move(*interval_discover)](
									 const Nfa& partial, const State state, const StateSet& macrostate
								 ) { return discover(partition.from_nfa(partial), state, macrostate); }};
}

/// The partition of @p aut and @p restrict_to_symbols, if any.
AlphabetPartition restricting_partition(const NfaIntv& aut, const std::vector<Interval>* const restrict_to_symbols) {
	if (restrict_to_symbols == nullptr) { return AlphabetPartition{{aut}}; }
	return AlphabetPartition{{aut}, *restrict_to_symbols};
}

/// Replaces the numbers in the word of @p cex by symbols.
void map_cex(const AlphabetPartition& partition, Run* const cex) {
	if (cex != nullptr) { cex->word = partition.to_word(cex->word); }
}

using InclusionAlgorithm = decltype(nfa_algorithms::is_included_naive)*;

/// Runs the inclusion @p algorithm on the numbered @p smaller and @p bigger.
bool is_included_with(
	const InclusionAlgorithm algorithm,
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	const std::span<const Interval> alphabet,
	Run* const cex
) {
	const AlphabetPartition partition{{smaller, bigger}, alphabet};
	std::optional<EnumAlphabet> numbered_alphabet{};
	if (!alphabet.empty()) { numbered_alphabet.emplace(partition.to_symbols(alphabet)); }
	const bool included{algorithm(
		partition.to_nfa(smaller), partition.to_nfa(bigger),
		numbered_alphabet.has_value() ? &*numbered_alphabet : nullptr, cex
	)};
	map_cex(partition, cex);
	return included;
}

/// Runs @p operation on the numbered @p aut and maps the resulting automaton back.
template <typename Operation> NfaIntv map_unary(const NfaIntv& aut, Operation&& operation) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(std::forward<Operation>(operation)(partition.to_nfa(aut)));
}

/// Is the concatenation of @p lhs and @p rhs the empty automaton, as in @c mata::nfa::concatenate()?
bool concatenation_is_empty(const NfaIntv& lhs, const NfaIntv& rhs) {
	return lhs.num_of_states() == 0 || rhs.num_of_states() == 0 || lhs.initial.empty() || lhs.final.empty() ||
		   rhs.initial.empty() || rhs.final.empty();
}

/// Has @p delta a transition over @p symbol?
bool has_transition_over(const Delta& delta, const Symbol symbol) {
	for (State source{0}; source < delta.num_of_states(); ++source) {
		if (delta[source].find(symbol) != nullptr) { return true; }
	}
	return false;
}

/// The renamings of a concatenation: lhs states keep their numbers, rhs states shift by the number of lhs states.
void write_concatenation_renamings(
	const size_t lhs_states_num,
	const size_t rhs_states_num,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	if (lhs_state_renaming != nullptr) {
		lhs_state_renaming->clear();
		lhs_state_renaming->reserve(lhs_states_num);
		for (State state{0}; state < lhs_states_num; ++state) { lhs_state_renaming->emplace(state, state); }
	}
	if (rhs_state_renaming != nullptr) {
		rhs_state_renaming->clear();
		rhs_state_renaming->reserve(rhs_states_num);
		for (State state{0}; state < rhs_states_num; ++state) {
			rhs_state_renaming->emplace(state, static_cast<State>(lhs_states_num) + state);
		}
	}
}

/**
 * @brief The concatenation of @c mata::nfa::algorithms::concatenate_eps(), with its state numbers: consumes @p lhs,
 *  and @p rhs only when it is passed as an rvalue. The operands must not be aliased.
 */
template <typename RhsNfa>
NfaIntv concatenate_eps_consuming(
	NfaIntv&& lhs,
	RhsNfa&& rhs,
	// By value: `epsilon` may name an entry of a requested renaming map, which is cleared and refilled below.
	const Symbol epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	constexpr bool consume_rhs{!std::is_const_v<std::remove_reference_t<RhsNfa>>};
	const size_t lhs_states_num{lhs.num_of_states()};
	const size_t rhs_states_num{rhs.num_of_states()};
	if (Limits::max_num_of_states - lhs_states_num < rhs_states_num) { mata::throw_state_overflow(); }
	write_concatenation_renamings(lhs_states_num, rhs_states_num, lhs_state_renaming, rhs_state_renaming);
	if (concatenation_is_empty(lhs, rhs)) {
		lhs = NfaIntv{};
		if constexpr (consume_rhs) { rhs = NfaIntv{}; }
		return NfaIntv{};
	}

	const size_t result_num_of_states{lhs_states_num + rhs_states_num};
	const auto offset{static_cast<State>(lhs_states_num)};
	const mata::utils::SparseSet<State> lhs_final_states{std::move(lhs.final)};
	NfaIntv result{};
	result.delta = std::move(lhs.delta);
	result.initial = std::move(lhs.initial);
	lhs = NfaIntv{};
	if constexpr (consume_rhs) {
		result.delta.append_shifted(std::move(rhs.delta), offset);
	} else {
		result.delta.append_shifted(rhs.delta, offset);
	}
	result.add_state(static_cast<State>(result_num_of_states - 1));

	// Without transitions over the epsilon, connecting directly gives what removing the connecting epsilons would.
	if (!use_epsilon && !has_transition_over(result.delta, epsilon)) {
		result.final = internal::connect_concatenation(
			result.delta, lhs_final_states, rhs.initial, rhs.final, offset, result_num_of_states
		);
		if constexpr (consume_rhs) { rhs = NfaIntv{}; }
		result.delta.shrink_to_used();
		return result;
	}

	for (const State lhs_final_state : lhs_final_states) {
		for (const State rhs_initial_state : rhs.initial) {
			result.delta.add(lhs_final_state, Interval{epsilon}, offset + rhs_initial_state);
		}
	}
	for (const State rhs_final_state : rhs.final) { result.final.insert(offset + rhs_final_state); }
	if constexpr (consume_rhs) { rhs = NfaIntv{}; }
	if (!use_epsilon) { result.remove_epsilon(epsilon); }
	return result;
}

} // namespace

NfaIntv algorithms::determinize_four_russians(
	const NfaIntv& aut,
	const FourRussiansOptions& options,
	std::unordered_map<StateSet, State>* const subset_map,
	std::optional<MacrostateDiscover> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols
) {
	// The classical construction gives the same DFA up to the numbering of the states.
	if (options.block_size == 0 && options.reduction == DeterminizationReduction::None) {
		return internal::determinize(aut, subset_map, macrostate_discover, restrict_to_symbols);
	}
	const AlphabetPartition partition{restricting_partition(aut, restrict_to_symbols)};
	std::optional<OrdVector<Symbol>> restriction{};
	if (restrict_to_symbols != nullptr) { restriction.emplace(partition.to_symbols(*restrict_to_symbols)); }
	return partition.from_nfa(
		nfa_algorithms::determinize_four_russians(
			partition.to_nfa(aut), options, subset_map, numbered_discover(partition, std::move(macrostate_discover)),
			restriction.has_value() ? &*restriction : nullptr
		)
	);
}

NfaIntv algorithms::determinize_classical(
	const NfaIntv& aut,
	std::unordered_map<StateSet, State>* const subset_map,
	std::optional<MacrostateDiscover> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols,
	const DeterminizationReduction reduction
) {
	if (reduction == DeterminizationReduction::None) {
		return internal::determinize(aut, subset_map, macrostate_discover, restrict_to_symbols);
	}
	const AlphabetPartition partition{restricting_partition(aut, restrict_to_symbols)};
	std::optional<OrdVector<Symbol>> restriction{};
	if (restrict_to_symbols != nullptr) { restriction.emplace(partition.to_symbols(*restrict_to_symbols)); }
	return partition.from_nfa(
		nfa_algorithms::determinize_classical(
			partition.to_nfa(aut), subset_map, numbered_discover(partition, std::move(macrostate_discover)),
			restriction.has_value() ? &*restriction : nullptr, reduction
		)
	);
}

NfaIntv algorithms::minimize_brzozowski(const NfaIntv& aut) { return determinize(revert(determinize(revert(aut)))); }

NfaIntv algorithms::minimize_hopcroft(const NfaIntv& dfa_trimmed) {
	return map_unary(dfa_trimmed, [](const Nfa& mapped) { return nfa_algorithms::minimize_hopcroft(mapped); });
}

NfaIntv algorithms::minimize_hopcroft_nondet(const NfaIntv& aut) {
	// As in mata: a nondeterministic input is trimmed before the subset construction, which then cannot build
	//  macrostates of states without a future.
	NfaIntv deterministic{aut};
	if (!aut.is_deterministic()) {
		deterministic.trim();
		deterministic = determinize(deterministic);
	}
	deterministic.trim();
	if (deterministic.num_of_states() == 0) {
		NfaIntv empty_language{};
		empty_language.initial.insert(empty_language.add_state());
		return empty_language;
	}
	return minimize_hopcroft(deterministic);
}

NfaIntv algorithms::minimize_auto(const NfaIntv& aut) { return minimize_hopcroft_nondet(aut); }

std::vector<State> algorithms::identical_successor_classes(
	const NfaIntv& aut, const size_t num_of_states, const std::span<const Level> levels
) {
	// Interval posts are maximal, so two of them are equal iff their numbered posts are.
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::identical_successor_classes(partition.to_nfa(aut), num_of_states, levels);
}

NfaIntv algorithms::complement_classical(const NfaIntv& aut, const std::span<const Interval> symbols) {
	if (symbols.empty()) { return internal::complement_classical(aut, aut.get_used_intervals()); }
	return internal::complement_classical(aut, internal::normalized({symbols.begin(), symbols.end()}));
}

NfaIntv algorithms::complement_brzozowski(const NfaIntv& aut, const std::span<const Interval> symbols) {
	if (symbols.empty()) { return internal::complement_brzozowski(aut, aut.get_used_intervals()); }
	return internal::complement_brzozowski(aut, internal::normalized({symbols.begin(), symbols.end()}));
}

bool algorithms::is_included_naive(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	return is_included_with(nfa_algorithms::is_included_naive, smaller, bigger, alphabet, cex);
}

bool algorithms::is_included_hkc(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	return is_included_with(nfa_algorithms::is_included_hkc, smaller, bigger, alphabet, cex);
}

Simlib::Util::BinaryRelation algorithms::compute_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_relation(partition.to_nfa(aut), params);
}

Simlib::Util::PartitionRelation algorithms::compute_partition_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_partition_relation(partition.to_nfa(aut), params);
}

NfaIntv algorithms::concatenate_eps(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	// Do not copy lhs only to throw it away.
	if (concatenation_is_empty(lhs, rhs)) {
		if (Limits::max_num_of_states - lhs.num_of_states() < rhs.num_of_states()) { mata::throw_state_overflow(); }
		write_concatenation_renamings(lhs.num_of_states(), rhs.num_of_states(), lhs_state_renaming, rhs_state_renaming);
		return NfaIntv{};
	}
	return concatenate_eps_consuming(
		NfaIntv{lhs.delta, lhs.initial, lhs.final}, rhs, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
}

NfaIntv algorithms::concatenate_eps(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	if (&lhs == &rhs) {
		const NfaIntv rhs_snapshot{rhs};
		return concatenate_eps_consuming(
			std::move(lhs), rhs_snapshot, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		);
	}
	return concatenate_eps_consuming(std::move(lhs), rhs, epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming);
}

NfaIntv algorithms::concatenate_eps(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	if (&lhs == &rhs) {
		return concatenate_eps(
			std::move(lhs), std::as_const(rhs), epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
		);
	}
	return concatenate_eps_consuming(
		std::move(lhs), std::move(rhs), epsilon, use_epsilon, lhs_state_renaming, rhs_state_renaming
	);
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
