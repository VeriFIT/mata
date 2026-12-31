/** @file
 * @brief Wrappers around various support functions.
 *
 * Simplified NFA API, used in binding to call NFA algorithms.
 *
 * In particular, this mostly includes operations and checks, that do not return Automaton,
 * but instead take resulting automaton as pointer (e.g. `void f(Nfa* result, const Nfa& lhs, const Nfa& rhs)`).
 */

#ifndef MATA_NFA_PLUMBING_HH_
#define MATA_NFA_PLUMBING_HH_

#include "builder.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/types.hh"
#include "mata/utils/generator-support.hh"
#include "nfa.hh"

#include "mata/utils/lazy-generator.hh"

using namespace mata::nfa::builder;

/**
 * @brief Wrappers around various support functions.
 */
namespace mata::nfa::plumbing {

/// @throws std::overflow_error If @p bool_vec has more entries than there can be states.
inline void get_elements(StateSet* element_set, const BoolVector& bool_vec) {
	check_num_of_states(bool_vec.size());
	element_set->clear();
	element_set->reserve(bool_vec.count());
	for (size_t i{0}; i < bool_vec.size(); ++i) {
		if (bool_vec[i] != 0) { element_set->push_back(static_cast<State>(i)); }
	}
}

inline void complement(
	Nfa* result,
	const Nfa& aut,
	const Alphabet& alphabet,
	const ParameterMap& params = {{"algorithm", "classical"}, {"minimize", "false"}}
) {
	*result = complement(aut, alphabet, params);
}

inline void minimize(Nfa* res, const Nfa& aut, const ParameterMap& params = {{"algorithm", "auto"}}) {
	*res = minimize(aut, params);
}

inline void determinize(
	Nfa* result,
	const Nfa& aut,
	SubsetMap* subset_map = nullptr,
	const ParameterMap& params = {{"algorithm", "four_russians"}}
) {
	*result = determinize(aut, subset_map, std::nullopt, nullptr, params);
}

inline void determinize_four_russians(
	Nfa* result, const Nfa& aut, const algorithms::FourRussiansOptions& options = {}, SubsetMap* subset_map = nullptr
) {
	*result = algorithms::determinize_four_russians(aut, options, subset_map);
}

inline void reduce(
	Nfa* result,
	const Nfa& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}}
) {
	*result = reduce(aut, state_renaming, params);
}

inline void reduce(
	Nfa* result,
	const Nfa& aut,
	StateRenaming* state_renaming,
	const ReductionAlgorithm algorithm,
	const ReductionDirection direction = ReductionDirection::Forward
) {
	*result = reduce(aut, state_renaming, algorithm, direction);
}

inline void revert(Nfa* result, const Nfa& aut) { *result = revert(aut); }

inline void remove_epsilon(Nfa* result, const Nfa& aut, const Symbol epsilon = EPSILON) {
	*result = remove_epsilon(aut, epsilon);
}

/** Loads an automaton from Parsed object */
template <class ParsedObject>
void construct(
	Nfa* result, const ParsedObject& parsed, Alphabet* alphabet = nullptr, NameStateMap* state_map = nullptr
) {
	OnTheFlyAlphabet tmp_alphabet{};
	if (!alphabet) { alphabet = &tmp_alphabet; }
	*result = builder::construct(parsed, alphabet, state_map);
}

inline void union_nondet(Nfa* union_automaton, const Nfa& lhs, const Nfa& rhs) {
	// In place when the result is `lhs`; a fully aliased call keeps the copying path, which doubles the automaton.
	if (union_automaton == &lhs && &lhs != &rhs) {
		union_automaton->unite_nondet_with(rhs);
	} else {
		*union_automaton = union_nondet(lhs, rhs);
	}
}

inline void union_nondet(Nfa* union_automaton, Nfa&& lhs, const Nfa& rhs) {
	// `lhs` aliased with `rhs`: the free function snapshots `rhs` before consuming `lhs`.
	if (union_automaton == &lhs && &lhs != &rhs) {
		union_automaton->unite_nondet_with(rhs);
	} else {
		*union_automaton = union_nondet(std::move(lhs), rhs);
	}
}

inline void union_nondet(Nfa* union_automaton, Nfa&& lhs, Nfa&& rhs) {
	if (union_automaton == &lhs) {
		union_automaton->unite_nondet_with(std::move(rhs));
	} else {
		*union_automaton = union_nondet(std::move(lhs), std::move(rhs));
	}
}

/**
 * @brief Compute intersection of two NFAs.
 *
 * Both automata can contain ε-transitions. The product preserves the ε-transitions, i.e.,
 * for each each product state `(s, t)` with`s -ε-> p`, `(s, t) -ε-> (p, t)` is created, and vice versa.
 *
 * Automata must share alphabets.
 *
 * @param[out] res The resulting intersection NFA.
 * @param[in] lhs Input NFA.
 * @param[in] rhs Input NFA.
 * @param[in] first_epsilon smallest epsilon.
 * @param[out] prod_map Mapping of pairs of the original states (lhs_state, rhs_state) to new product states (not used
 * internally, allocated only when !=nullptr, expensive).
 * @return NFA as a product of NFAs @p lhs and @p rhs with ε-transitions preserved.
 */
inline void intersection(
	Nfa* res,
	const Nfa& lhs,
	const Nfa& rhs,
	const Symbol first_epsilon = EPSILON,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* prod_map = nullptr
) {
	*res = intersection(lhs, rhs, first_epsilon, prod_map);
}

/**
 * @brief Concatenate two NFAs.
 * @param[out] lhs_result_state_renaming Map mapping lhs states to result states.
 * @param[out] rhs_result_state_renaming Map mapping rhs states to result states.
 */
inline void concatenate(
	Nfa* res,
	const Nfa& lhs,
	const Nfa& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	// The result is `lhs`: consume it instead of copying; an aliased `rhs` is snapshotted by the consuming overload.
	if (res == &lhs) {
		*res = concatenate(std::move(*res), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	} else {
		*res = concatenate(lhs, rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	}
}

inline void concatenate(
	Nfa* res,
	Nfa&& lhs,
	const Nfa& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	if (res == &lhs) {
		*res = concatenate(std::move(*res), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	} else {
		*res = concatenate(std::move(lhs), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	}
}

inline void concatenate(
	Nfa* res,
	Nfa&& lhs,
	Nfa&& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res =
		concatenate(std::move(lhs), std::move(rhs), use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/**
 * @brief Reduce NFA using residual construction.
 *
 * The residual construction of the residual automaton and the removal of the
 *  covering states is done during the last determinization.
 *
 * Similar performance to `reduce_residual_after()`.
 * The output is almost the same except the transitions: transitions may
 *  slightly differ, but the number of states is the same for both algorithm
 *  types.
 */
inline void reduce_residual_with(Nfa* res, const Nfa& nfa) { *res = algorithms::reduce_residual_with(nfa); }

/**
 * @brief Reduce NFA using residual construction.
 *
 * The residual construction of the residual automaton and the removal of the
 *  covering states is done after the final determinization.
 *
 * Similar performance to `reduce_residual_with()`.
 * The output is almost the same except the transitions: transitions may
 *  slightly differ, but the number of states is the same for both algorithm
 *  types.
 */
inline void reduce_residual_after(Nfa* res, const Nfa& nfa) { *res = algorithms::reduce_residual_after(nfa); }

/**
 * @brief Same as @c Nfa::get_words_lazy(), but as a free function returning a heap-allocated wrapper instead of a
 *  @c std::generator.
 *
 * Exists for callers that cannot drive a C++23 coroutine directly — namely the Python bindings, generated by
 * Cython, which has no notion of C++23 coroutines/sentinels. Prefer @c Nfa::get_words_lazy() everywhere else.
 *
 * Throws @c std::runtime_error when @c MATA_HAS_GENERATOR_SUPPORT is unset (i.e. the standard library does not
 * implement @c std::generator — some, like Apple's system libc++, do not, even under `-std=c++23`).
 *
 * @param aut Automaton whose language is enumerated. The generator owns a copy, so that a script may change the
 * automaton between the words.
 * @param max_length Maximum length of words to be returned. Default: "no limit"; will keep yielding forever if the
 * language is infinite.
 * @return A heap-allocated generator; the caller takes ownership and must delete it.
 */
inline utils::LazyWordGenerator* get_words_lazy_ptr(
	[[maybe_unused]] const Nfa& aut, [[maybe_unused]] const std::optional<size_t> max_length = std::nullopt
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return new utils::LazyWordGenerator(Nfa{aut}.get_words_lazy(max_length));
#else
	throw std::runtime_error("mata was built without std::generator support, get_words_lazy() is unavailable");
#endif
}

} // namespace mata::nfa::plumbing.

#endif // MATA_NFA_PLUMBING_HH_
