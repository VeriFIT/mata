/** @file
 * @brief Concrete algorithms on interval NFAs, run on @c mata::nfa::Nfa over an alphabet partition.
 */

#include "mata/nfaintv/algorithms.hh"

#include "mata/alphabet.hh"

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

/// The numbers of @p symbols, or the numbers used by @p mapped if @p symbols is empty.
OrdVector<Symbol>
	numbers_or_used(const AlphabetPartition& partition, const std::span<const Interval> symbols, const Nfa& mapped) {
	if (symbols.empty()) { return mapped.delta.get_used_symbols(); }
	return partition.to_symbols(symbols);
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

using UniversalityAlgorithm = decltype(nfa_algorithms::is_universal_naive)*;

/// Runs the universality @p algorithm on the numbered @p aut.
bool is_universal_with(
	const UniversalityAlgorithm algorithm, const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex
) {
	const AlphabetPartition partition{{aut}, alphabet};
	const Nfa mapped{partition.to_nfa(aut)};
	const EnumAlphabet numbered_alphabet{numbers_or_used(partition, alphabet, mapped)};
	const bool universal{algorithm(mapped, numbered_alphabet, cex)};
	map_cex(partition, cex);
	return universal;
}

/// Runs @p operation on the numbered @p aut and maps the resulting automaton back.
template <typename Operation> NfaIntv map_unary(const NfaIntv& aut, Operation&& operation) {
	const AlphabetPartition partition{{aut}};
	return partition.from_nfa(std::forward<Operation>(operation)(partition.to_nfa(aut)));
}

/// The partition of the concatenation of @p lhs and @p rhs through @p epsilon.
AlphabetPartition concatenation_partition(const NfaIntv& lhs, const NfaIntv& rhs, const Symbol epsilon) {
	const Interval epsilon_interval{epsilon};
	return AlphabetPartition{{lhs, rhs}, std::span{&epsilon_interval, 1}};
}

} // namespace

NfaIntv algorithms::determinize_four_russians(
	const NfaIntv& aut,
	const FourRussiansOptions& options,
	std::unordered_map<StateSet, State>* const subset_map,
	std::optional<MacrostateDiscover> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols
) {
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

NfaIntv algorithms::minimize_brzozowski(const NfaIntv& aut) {
	return map_unary(aut, [](const Nfa& mapped) { return nfa_algorithms::minimize_brzozowski(mapped); });
}

NfaIntv algorithms::minimize_hopcroft(const NfaIntv& dfa_trimmed) {
	return map_unary(dfa_trimmed, [](const Nfa& mapped) { return nfa_algorithms::minimize_hopcroft(mapped); });
}

NfaIntv algorithms::minimize_hopcroft_nondet(const NfaIntv& aut) {
	return map_unary(aut, [](const Nfa& mapped) { return nfa_algorithms::minimize_hopcroft_nondet(mapped); });
}

NfaIntv algorithms::minimize_auto(const NfaIntv& aut) {
	return map_unary(aut, [](const Nfa& mapped) { return nfa_algorithms::minimize_auto(mapped); });
}

std::vector<State> algorithms::identical_successor_classes(
	const NfaIntv& aut, const size_t num_of_states, const std::span<const Level> levels
) {
	// Interval posts are maximal, so two of them are equal iff their numbered posts are.
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::identical_successor_classes(partition.to_nfa(aut), num_of_states, levels);
}

NfaIntv algorithms::complement_classical(const NfaIntv& aut, const std::span<const Interval> symbols) {
	const AlphabetPartition partition{{aut}, symbols};
	const Nfa mapped{partition.to_nfa(aut)};
	return partition.from_nfa(
		nfa_algorithms::complement_classical(mapped, numbers_or_used(partition, symbols, mapped))
	);
}

NfaIntv algorithms::complement_brzozowski(const NfaIntv& aut, const std::span<const Interval> symbols) {
	const AlphabetPartition partition{{aut}, symbols};
	const Nfa mapped{partition.to_nfa(aut)};
	return partition.from_nfa(
		nfa_algorithms::complement_brzozowski(mapped, numbers_or_used(partition, symbols, mapped))
	);
}

bool algorithms::is_included_naive(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	return is_included_with(nfa_algorithms::is_included_naive, smaller, bigger, alphabet, cex);
}

bool algorithms::is_included_antichains(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	return is_included_with(nfa_algorithms::is_included_antichains, smaller, bigger, alphabet, cex);
}

bool algorithms::is_included_hkc(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	return is_included_with(nfa_algorithms::is_included_hkc, smaller, bigger, alphabet, cex);
}

bool algorithms::are_equivalent_epsilon_as_symbol(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::span<const Interval> alphabet,
	const ParameterMap& params,
	Run* const cex
) {
	const AlphabetPartition partition{{lhs, rhs}, alphabet};
	std::optional<EnumAlphabet> numbered_alphabet{};
	if (!alphabet.empty()) { numbered_alphabet.emplace(partition.to_symbols(alphabet)); }
	const bool equivalent{nfa_algorithms::are_equivalent_epsilon_as_symbol(
		partition.to_nfa(lhs), partition.to_nfa(rhs), numbered_alphabet.has_value() ? &*numbered_alphabet : nullptr,
		params, cex
	)};
	map_cex(partition, cex);
	return equivalent;
}

bool algorithms::is_universal_naive(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return is_universal_with(nfa_algorithms::is_universal_naive, aut, alphabet, cex);
}

bool algorithms::is_universal_antichains(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return is_universal_with(nfa_algorithms::is_universal_antichains, aut, alphabet, cex);
}

Simlib::Util::BinaryRelation algorithms::compute_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_relation(partition.to_nfa(aut), params);
}

Simlib::Util::PartitionRelation algorithms::compute_partition_relation(const NfaIntv& aut, const ParameterMap& params) {
	const AlphabetPartition partition{{aut}};
	return nfa_algorithms::compute_partition_relation(partition.to_nfa(aut), params);
}

NfaIntv algorithms::product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const product_map
) {
	// Cutting at first_epsilon gives every symbol from it on a number at least its number.
	const Interval epsilons{first_epsilon, EPSILON - 1};
	const std::span<const Interval> extra{&epsilons, first_epsilon < EPSILON ? size_t{1} : size_t{0}};
	const AlphabetPartition partition{{lhs, rhs}, extra};
	return partition.from_nfa(
		nfa_algorithms::product(
			partition.to_nfa(lhs), partition.to_nfa(rhs), final_condition, partition.number(first_epsilon), product_map
		)
	);
}

NfaIntv algorithms::concatenate_eps(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	const AlphabetPartition partition{concatenation_partition(lhs, rhs, epsilon)};
	return partition.from_nfa(
		nfa_algorithms::concatenate_eps(
			partition.to_nfa(lhs), partition.to_nfa(rhs), partition.number(epsilon), use_epsilon, lhs_state_renaming,
			rhs_state_renaming
		)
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
	// Both operands are mapped before lhs is emptied, so aliased operands need no snapshot.
	const AlphabetPartition partition{concatenation_partition(lhs, rhs, epsilon)};
	Nfa mapped_lhs{partition.to_nfa(lhs)};
	const Nfa mapped_rhs{partition.to_nfa(rhs)};
	lhs.clear();
	return partition.from_nfa(
		nfa_algorithms::concatenate_eps(
			std::move(mapped_lhs), mapped_rhs, partition.number(epsilon), use_epsilon, lhs_state_renaming,
			rhs_state_renaming
		)
	);
}

NfaIntv algorithms::concatenate_eps(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const Symbol& epsilon,
	const bool use_epsilon,
	StateRenaming* const lhs_state_renaming,
	StateRenaming* const rhs_state_renaming
) {
	const AlphabetPartition partition{concatenation_partition(lhs, rhs, epsilon)};
	Nfa mapped_lhs{partition.to_nfa(lhs)};
	Nfa mapped_rhs{partition.to_nfa(rhs)};
	lhs.clear();
	rhs.clear();
	return partition.from_nfa(
		nfa_algorithms::concatenate_eps(
			std::move(mapped_lhs), std::move(mapped_rhs), partition.number(epsilon), use_epsilon, lhs_state_renaming,
			rhs_state_renaming
		)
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
