/** @file
 * @brief Wrappers around interval-NFT operations, as @c mata::nft::plumbing offers them for @c mata::nft::Nft.
 */

#ifndef MATA_NFTINTV_PLUMBING_HH
#define MATA_NFTINTV_PLUMBING_HH

#include "mata/nftintv/algorithms.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/nftintv/operations.hh"
#include "mata/utils/generator-support.hh"
#include "mata/utils/lazy-generator.hh"

#include <optional>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <utility>

namespace mata::nftintv::plumbing {

/// The states set in @p bool_vec. @throws std::overflow_error If @p bool_vec has more entries than there can be states.
inline void get_elements(StateSet* element_set, const BoolVector& bool_vec) {
	nfa::check_num_of_states(bool_vec.size());
	element_set->clear();
	element_set->reserve(bool_vec.count());
	for (size_t i{0}; i < bool_vec.size(); ++i) {
		if (bool_vec[i] != 0) { element_set->push_back(static_cast<State>(i)); }
	}
}

/// @c complement() into @p result; an empty @p alphabet means the intervals used by @p aut.
inline void complement(
	NftIntv* result,
	const NftIntv& aut,
	const std::span<const Interval> alphabet,
	const ParameterMap& params = {{"algorithm", "classical"}, {"minimize", "false"}}
) {
	*result = complement(aut, alphabet, params);
}

/// @c determinize() into @p result.
inline void
	determinize(NftIntv* result, const NftIntv& aut, std::unordered_map<StateSet, State>* subset_map = nullptr) {
	*result = determinize(aut, subset_map);
}

/// @c reduce() into @p result.
inline void reduce(
	NftIntv* result,
	const NftIntv& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}}
) {
	*result = reduce(aut, state_renaming, params);
}

/// @c revert() into @p result.
inline void revert(NftIntv* result, const NftIntv& aut) { *result = revert(aut); }

/// @c remove_epsilon() into @p result.
inline void remove_epsilon(NftIntv* result, const NftIntv& aut, const Symbol epsilon = EPSILON) {
	*result = remove_epsilon(aut, epsilon);
}

/// @c builder::construct() of @p parsed into @p result.
template <class ParsedObject>
void construct(NftIntv* result, const ParsedObject& parsed, builder::NameStateMap* state_map = nullptr) {
	*result = builder::construct(parsed, state_map);
}

/// @c union_nondet() into @p union_automaton.
inline void union_nondet(NftIntv* union_automaton, const NftIntv& lhs, const NftIntv& rhs) {
	if (union_automaton == &lhs && &lhs != &rhs) {
		union_automaton->unite_nondet_with(rhs);
	} else {
		*union_automaton = union_nondet(lhs, rhs);
	}
}

/// @c union_nondet() into @p union_automaton, consuming @p lhs.
inline void union_nondet(NftIntv* union_automaton, NftIntv&& lhs, const NftIntv& rhs) {
	if (union_automaton == &lhs && &lhs != &rhs) {
		union_automaton->unite_nondet_with(rhs);
	} else {
		*union_automaton = union_nondet(std::move(lhs), rhs);
	}
}

/// @c union_nondet() into @p union_automaton, consuming both operands.
inline void union_nondet(NftIntv* union_automaton, NftIntv&& lhs, NftIntv&& rhs) {
	if (union_automaton == &lhs) {
		union_automaton->unite_nondet_with(std::move(rhs));
	} else {
		*union_automaton = union_nondet(std::move(lhs), std::move(rhs));
	}
}

/// @c intersection() into @p res.
inline void intersection(
	NftIntv* res,
	const NftIntv& lhs,
	const NftIntv& rhs,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* prod_map = nullptr,
	const JumpMode jump_mode = JumpMode::RepeatSymbol,
	const State lhs_first_aux_state = Limits::max_state,
	const State rhs_first_aux_state = Limits::max_state
) {
	*res = intersection(lhs, rhs, prod_map, jump_mode, lhs_first_aux_state, rhs_first_aux_state);
}

/// @c concatenate() into @p res.
inline void concatenate(
	NftIntv* res,
	const NftIntv& lhs,
	const NftIntv& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	if (res == &lhs) {
		*res = concatenate(std::move(*res), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	} else {
		*res = concatenate(lhs, rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
	}
}

/// @c concatenate() into @p res, consuming @p lhs.
inline void concatenate(
	NftIntv* res,
	NftIntv&& lhs,
	const NftIntv& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res = concatenate(std::move(lhs), rhs, use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/// @c concatenate() into @p res, consuming both operands.
inline void concatenate(
	NftIntv* res,
	NftIntv&& lhs,
	NftIntv&& rhs,
	const bool use_epsilon = false,
	StateRenaming* lhs_result_state_renaming = nullptr,
	StateRenaming* rhs_result_state_renaming = nullptr
) {
	*res =
		concatenate(std::move(lhs), std::move(rhs), use_epsilon, lhs_result_state_renaming, rhs_result_state_renaming);
}

/**
 * @brief Heap-allocated form of @c NftIntv::get_words_lazy() for bindings that cannot drive a C++23 coroutine.
 * @return A generator owned by the caller.
 * @throws std::runtime_error When @c MATA_HAS_GENERATOR_SUPPORT is unset.
 */
inline utils::LazyGenerator<std::vector<Interval>>* get_words_lazy_ptr(
	[[maybe_unused]] const NftIntv& aut,
	[[maybe_unused]] const std::optional<size_t> max_length = std::nullopt,
	[[maybe_unused]] const JumpMode jump_mode = JumpMode::RepeatSymbol
) {
#if MATA_HAS_GENERATOR_SUPPORT
	return new utils::LazyGenerator<std::vector<Interval>>(aut.get_words_lazy(max_length, jump_mode));
#else
	throw std::runtime_error("mata was built without std::generator support, get_words_lazy() is unavailable");
#endif
}

} // namespace mata::nftintv::plumbing

#endif // MATA_NFTINTV_PLUMBING_HH
