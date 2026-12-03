/** @file
 * @brief Concrete algorithms on interval NFAs, mirroring @c mata::nfa::algorithms.
 *
 * @c product() and @c is_included_antichains() run on the intervals, as does @c are_equivalent_epsilon_as_symbol()
 *  with antichains. Every other function maps its operands to @c mata::nfa::Nfa over the elementary intervals of one
 *  @c AlphabetPartition, runs the function of the same name in @c mata::nfa::algorithms and maps the result back.
 *  State-level results (relations, renamings, subset maps, classes) pass through unchanged. Words of counterexamples
 *  are mapped to the lowest symbol of each elementary interval.
 */

#ifndef MATA_NFAINTV_ALGORITHMS_HH
#define MATA_NFAINTV_ALGORITHMS_HH

#include "mata/nfa/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/simlib/util/binary_relation.hh"
#include "mata/simlib/util/partition_relation.hh"

#include <functional>
#include <optional>
#include <span>
#include <string>
#include <unordered_map>
#include <vector>

namespace mata::nfaintv::algorithms {

using nfa::algorithms::DeterminizationReduction;
using nfa::algorithms::ExternalSolverNotFound;
using nfa::algorithms::FourRussiansOptions;
using nfa::algorithms::macrostate_signature;

/// Callback of the determinizations: the automaton built so far, a new state of it and its macrostate.
using MacrostateDiscover = std::function<bool(const NfaIntv&, State, const StateSet&)>;

/**
 * @brief Determinize @p aut by the "Four Russians" subset construction, as @c
 * nfa::algorithms::determinize_four_russians().
 * @param[in] restrict_to_symbols When not @c nullptr, determinize over these intervals only.
 * @note @p macrostate_discover receives the automaton built so far converted to an @c NfaIntv on every call, which
 *  costs a pass over it each time.
 */
NfaIntv determinize_four_russians(
	const NfaIntv& aut,
	const FourRussiansOptions& options = {},
	std::unordered_map<StateSet, State>* subset_map = nullptr,
	std::optional<MacrostateDiscover> macrostate_discover = std::nullopt,
	const std::vector<Interval>* restrict_to_symbols = nullptr
);

/**
 * @brief Determinize @p aut by the classical subset construction, as @c nfa::algorithms::determinize_classical().
 * @param[in] restrict_to_symbols When not @c nullptr, determinize over these intervals only.
 * @note @p macrostate_discover receives the automaton built so far converted to an @c NfaIntv on every call.
 */
NfaIntv determinize_classical(
	const NfaIntv& aut,
	std::unordered_map<StateSet, State>* subset_map = nullptr,
	std::optional<MacrostateDiscover> macrostate_discover = std::nullopt,
	const std::vector<Interval>* restrict_to_symbols = nullptr,
	DeterminizationReduction reduction = DeterminizationReduction::None
);

/// Brzozowski minimization (revert, determinize, revert, determinize).
NfaIntv minimize_brzozowski(const NfaIntv& aut);

/**
 * @brief Hopcroft minimization of a trimmed deterministic automaton, as @c nfa::algorithms::minimize_hopcroft().
 * @throws std::invalid_argument If @p dfa_trimmed is not deterministic or has several initial states.
 */
NfaIntv minimize_hopcroft(const NfaIntv& dfa_trimmed);

/// Hopcroft minimization of an arbitrary automaton: determinizes and trims @p aut first when needed.
NfaIntv minimize_hopcroft_nondet(const NfaIntv& aut);

/// Minimization that picks the algorithm from the shape of @p aut.
NfaIntv minimize_auto(const NfaIntv& aut);

/**
 * @brief Classes of states with the same finality, level and, over every interval, successors in the same classes,
 *  as @c nfa::algorithms::identical_successor_classes().
 * @param[in] aut Automaton whose states to classify.
 * @param[in] num_of_states Number of states of @p aut.
 * @param[in] levels Level of each state; states past its end are on level 0.
 * @return The class of each state, numbered in the order of the smallest states of the classes.
 */
std::vector<State>
	identical_successor_classes(const NfaIntv& aut, size_t num_of_states, std::span<const Level> levels = {});

/**
 * @brief Complement by determinization and completion over @p symbols; transitions outside of them are dropped.
 * @param[in] symbols Alphabet of the complement; empty means the intervals used by @p aut.
 */
NfaIntv complement_classical(const NfaIntv& aut, std::span<const Interval> symbols);

/**
 * @brief Complement by Brzozowski minimization and completion over @p symbols.
 * @param[in] symbols Alphabet of the complement; empty means the intervals used by @p aut.
 */
NfaIntv complement_brzozowski(const NfaIntv& aut, std::span<const Interval> symbols);

/**
 * @brief Inclusion by complementing @p bigger and intersecting it with @p smaller. @c EPSILON is an ordinary symbol.
 * @param[in] alphabet Alphabet of both automata; empty means the intervals they use.
 * @param[out] cex A counterexample word when the inclusion does not hold.
 */
bool is_included_naive(
	const NfaIntv& smaller, const NfaIntv& bigger, std::span<const Interval> alphabet = {}, Run* cex = nullptr
);

/// Inclusion by antichains, as @c nfa::algorithms::is_included_antichains(). @p alphabet is not needed.
bool is_included_antichains(
	const NfaIntv& smaller, const NfaIntv& bigger, std::span<const Interval> alphabet = {}, Run* cex = nullptr
);

/// Inclusion by bisimulation up to congruence (HKC), as @c nfa::algorithms::is_included_hkc().
bool is_included_hkc(
	const NfaIntv& smaller, const NfaIntv& bigger, std::span<const Interval> alphabet = {}, Run* cex = nullptr
);

/**
 * @brief Equivalence with @c EPSILON read as an ordinary symbol.
 * @param[in] alphabet Alphabet of both automata; empty means the intervals they use.
 * @param[in] params Algorithm of the inclusions: @c "naive", @c "antichains" or @c "hkc".
 * @param[out] cex A word of the symmetric difference when the languages differ.
 */
bool are_equivalent_epsilon_as_symbol(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	std::span<const Interval> alphabet = {},
	const ParameterMap& params = {{"algorithm", "antichains"}},
	Run* cex = nullptr
);

/**
 * @brief Universality over @p alphabet by searching the lazily determinized complement for a word.
 * @param[in] alphabet Alphabet of the automaton; empty means the intervals used by @p aut.
 * @param[out] cex A word @p aut rejects, when it is not universal.
 */
bool is_universal_naive(const NfaIntv& aut, std::span<const Interval> alphabet, Run* cex);

/// Universality over @p alphabet by the subset construction with antichains; empty @p alphabet = intervals used.
bool is_universal_antichains(const NfaIntv& aut, std::span<const Interval> alphabet, Run* cex);

/// The relation on the states of @p aut selected by @p params, as @c nfa::algorithms::compute_relation().
Simlib::Util::BinaryRelation compute_relation(
	const NfaIntv& aut, const ParameterMap& params = {{"relation", "simulation"}, {"direction", "forward"}}
);

/// The relation of @c compute_relation() as a partition of the states and a relation on its blocks.
Simlib::Util::PartitionRelation compute_partition_relation(
	const NfaIntv& aut, const ParameterMap& params = {{"relation", "simulation"}, {"direction", "forward"}}
);

/**
 * @brief Product of @p lhs and @p rhs with the final states given by @p final_condition.
 * @param[in] first_epsilon The smallest epsilon: symbols from it on move one side only.
 * @param[out] product_map Pairs of states of @p lhs and @p rhs mapped to the product states, if not @c nullptr.
 */
NfaIntv product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* product_map = nullptr
);

/**
 * @brief Concatenate @p lhs and @p rhs through transitions over @p epsilon from the final states of @p lhs to the
 *  initial states of @p rhs, as @c nfa::algorithms::concatenate_eps().
 * @param[in] use_epsilon Whether to keep the connecting transitions; otherwise transitions over @p epsilon are
 *  removed by @c remove_epsilon().
 */
NfaIntv concatenate_eps(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// @c concatenate_eps() consuming @p lhs, which is left valid but empty.
NfaIntv concatenate_eps(
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// @c concatenate_eps() consuming both operands, which are left valid but empty.
NfaIntv concatenate_eps(
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// Reduce @p aut by its forward simulation; @p state_renaming maps the original states to the reduced ones.
NfaIntv reduce_simulation(const NfaIntv& aut, StateRenaming& state_renaming);

/**
 * @brief Quotient of @p nfa, or of its part @p states, by its forward simulation @p sim_relation, as
 *  @c nfa::algorithms::quotient_by_simulation().
 * @param[in] quot_proj Projection of each state to the smallest state of its class.
 * @param[in] states States to keep: all states if @c nullptr.
 * @param[out] state_renaming Map of the kept states to the reduced states, if not @c nullptr.
 */
NfaIntv quotient_by_simulation(
	const NfaIntv& nfa,
	const Simlib::Util::BinaryRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* states = nullptr,
	StateRenaming* state_renaming = nullptr
);

/// The same quotient, with @p sim_relation and @p quot_proj computed by @c compute_partition_relation().
NfaIntv quotient_by_simulation(
	const NfaIntv& nfa,
	const Simlib::Util::PartitionRelation& sim_relation,
	const std::vector<size_t>& quot_proj,
	const BoolVector* states = nullptr,
	StateRenaming* state_renaming = nullptr
);

/**
 * @brief Reduce @p nfa by the residual construction.
 * @param[in] type @c "after" or @c "with".
 * @param[in] direction @c "forward" or @c "backward".
 */
NfaIntv reduce_residual(
	const NfaIntv& nfa, StateRenaming& state_renaming, const std::string& type, const std::string& direction
);

/// Residual reduction removing the covering states during the last determinization.
NfaIntv reduce_residual_with(const NfaIntv& nfa);

/// Residual reduction removing the covering states after the last determinization.
NfaIntv reduce_residual_after(const NfaIntv& nfa);

/**
 * @brief Reduce @p nfa to an automaton with the minimum number of states with an external SAT solver, as
 *  @c nfa::algorithms::reduce_sat().
 * @param[in] type @c "nfa" or @c "dfa".
 * @param[in] epsilon @c "letter" (default) or @c "empty".
 * @throws ExternalSolverNotFound If no SAT solver can be found or run.
 */
NfaIntv reduce_sat(
	const NfaIntv& nfa,
	const std::string& type = "nfa",
	const std::string& solver = "",
	const std::string& epsilon = "letter"
);

/**
 * @brief Reduce @p nfa to an NFA with the minimum number of states with an external QBF solver, as
 *  @c nfa::algorithms::reduce_qbf().
 * @throws ExternalSolverNotFound If no QBF solver can be found or run.
 */
NfaIntv reduce_qbf(const NfaIntv& nfa, const std::string& solver = "", const std::string& epsilon = "letter");

} // namespace mata::nfaintv::algorithms

#endif // MATA_NFAINTV_ALGORITHMS_HH
