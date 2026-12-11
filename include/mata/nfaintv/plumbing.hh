/** @file
 * @brief Wrappers around the operations of interval NFAs, as @c mata::nfa::plumbing offers them for @c mata::nfa::Nfa.
 *
 * The wrappers take the resulting automaton as a pointer (e.g. `void f(NfaIntv* result, const NfaIntv& lhs,
 *  const NfaIntv& rhs)`), the shape the bindings call.
 */

#ifndef MATA_NFAINTV_PLUMBING_HH
#define MATA_NFAINTV_PLUMBING_HH

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/generator-support.hh"
#include "mata/utils/lazy-generator.hh"

#include <optional>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <utility>

/**
 * @brief Wrappers around the operations of interval NFAs.
 */
namespace mata::nfaintv::plumbing {

/// The states set in @p bool_vec. @throws std::overflow_error If @p bool_vec has more entries than there can be states.
inline void get_elements(StateSet* element_set, const BoolVector& bool_vec) {
	check_num_of_states(bool_vec.size());
	element_set->clear();
	element_set->reserve(bool_vec.count());
	for (size_t i{0}; i < bool_vec.size(); ++i) {
		if (bool_vec[i] != 0) { element_set->push_back(static_cast<State>(i)); }
	}
}

/// @c complement() into @p result.
inline void complement(
	NfaIntv* result,
	const NfaIntv& aut,
	const std::span<const Interval> alphabet,
	const ParameterMap& params = {{"algorithm", "classical"}, {"minimize", "false"}}
) {
	*result = complement(aut, alphabet, params);
}

/// @c minimize() into @p res.
inline void minimize(NfaIntv* res, const NfaIntv& aut, const ParameterMap& params = {{"algorithm", "auto"}}) {
	*res = minimize(aut, params);
}

/// @c determinize() into @p result.
inline void determinize(
	NfaIntv* result,
	const NfaIntv& aut,
	std::unordered_map<StateSet, State>* subset_map = nullptr,
	const ParameterMap& params = {{"algorithm", "four_russians"}}
) {
	*result = determinize(aut, subset_map, std::nullopt, {}, params);
}

/// @c algorithms::determinize_four_russians() into @p result.
inline void determinize_four_russians(
	NfaIntv* result,
	const NfaIntv& aut,
	const algorithms::FourRussiansOptions& options = {},
	std::unordered_map<StateSet, State>* subset_map = nullptr
) {
	*result = algorithms::determinize_four_russians(aut, options, subset_map);
}

/// @c reduce() into @p result.
inline void reduce(
	NfaIntv* result,
	const NfaIntv& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}}
) {
	*result = reduce(aut, state_renaming, params);
}

/// @c revert() into @p result.
inline void revert(NfaIntv* result, const NfaIntv& aut) { *result = revert(aut); }

/// @c remove_epsilon() into @p result.
inline void remove_epsilon(NfaIntv* result, const NfaIntv& aut, const Symbol epsilon = EPSILON) {
	*result = remove_epsilon(aut, epsilon);
}

/// @c builder::construct() of @p parsed into @p result.
template <class ParsedObject>
void construct(NfaIntv* result, const ParsedObject& parsed, builder::NameStateMap* state_map = nullptr) {
	*result = builder::construct(parsed, state_map);
}

/// @c union_nondet() into @p union_automaton.
inline void union_nondet(NfaIntv* union_automaton, const NfaIntv& lhs, const NfaIntv& rhs) {
	*union_automaton = union_nondet(lhs, rhs);
}

/// @c union_nondet() into @p union_automaton, consuming @p lhs.
inline void union_nondet(NfaIntv* union_automaton, NfaIntv&& lhs, const NfaIntv& rhs) {
	*union_automaton = union_nondet(std::move(lhs), rhs);
}

/// @c union_nondet() into @p union_automaton, consuming both operands.
inline void union_nondet(NfaIntv* union_automaton, NfaIntv&& lhs, NfaIntv&& rhs) {
	*union_automaton = union_nondet(std::move(lhs), std::move(rhs));
}

/**
 * @brief @c intersection() into @p res.
 * @param[in] first_epsilon The smallest epsilon.
 * @param[out] prod_map Mapping of pairs of the original states (lhs_state, rhs_state) to new product states, filled
 *  only when not @c nullptr.
 */
inline void intersection(
	NfaIntv* res,
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* prod_map = nullptr
) {
	*res = intersection(lhs, rhs, first_epsilon, prod_map);
}

/**
 * @brief @c concatenate() into @p res.
 * @param[out] lhs_result_state_renaming Map mapping lhs states to result states.
 * @param[out] rhs_result_state_renaming Map mapping rhs states to result states.
 */
inline void concatenate(
	NfaIntv* res,
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res = concatenate(lhs, rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/// @c concatenate() into @p res, consuming @p lhs.
inline void concatenate(
	NfaIntv* res,
	NfaIntv&& lhs,
	const NfaIntv& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res = concatenate(std::move(lhs), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/// @c concatenate() into @p res, consuming both operands.
inline void concatenate(
	NfaIntv* res,
	NfaIntv&& lhs,
	NfaIntv&& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res =
		concatenate(std::move(lhs), std::move(rhs), use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/// @c algorithms::reduce_residual_with() into @p res.
inline void reduce_residual_with(NfaIntv* res, const NfaIntv& nfa) { *res = algorithms::reduce_residual_with(nfa); }

/// @c algorithms::reduce_residual_after() into @p res.
inline void reduce_residual_after(NfaIntv* res, const NfaIntv& nfa) { *res = algorithms::reduce_residual_after(nfa); }

/**
 * @brief Same as @c NfaIntv::get_words_lazy(), but as a free function returning a heap-allocated wrapper instead of
 *  a @c std::generator, for callers that cannot drive a C++23 coroutine, such as the Cython bindings.
 *
 * @param aut Automaton whose language is enumerated.
 * @param max_length Maximum length of words to be returned; no limit by default.
 * @return A heap-allocated generator; the caller takes ownership and must delete it.
 * @throws std::runtime_error When @c MATA_HAS_GENERATOR_SUPPORT is unset.
 */
inline utils::LazyGenerator<std::vector<Interval>>* get_words_lazy_ptr(
	[[maybe_unused]] const NfaIntv& aut, [[maybe_unused]] const std::optional<size_t> max_length = std::nullopt
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return new utils::LazyGenerator<std::vector<Interval>>(aut.get_words_lazy(max_length));
#else
	throw std::runtime_error("mata was built without std::generator support, get_words_lazy() is unavailable");
#endif
}

} // namespace mata::nfaintv::plumbing

#endif // MATA_NFAINTV_PLUMBING_HH
