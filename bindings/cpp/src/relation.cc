/** @file
 * @brief Instantiations of the shipped relation and automaton templates, and the members of the automaton that call
 *  Rust code.
 */

#include "mata/relation.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/sparse-set.hh"

#include "ffi/bridge/automaton.hh"
#include "ffi/check.hh"

#include <functional>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

using namespace mata::utils;
using namespace mata;

/// @name Members written in Rust
///@{
template <> BoolVector mata::AutomatonBase<Delta>::reachable_states_(const SparseSet<State>& initial_states) const {
	BoolVector reachable{};
	ffi::check(ffi::reachable_states(*this, initial_states, reachable));
	return reachable;
}

template <> StateSet mata::AutomatonBase<Delta>::get_terminating_states() const {
	BoolVector terminating{};
	ffi::check(ffi::terminating_states(*this, terminating));
	std::vector<State> states{};
	return StateSet{sorted_unique, std::move(terminating.get_elements(states))};
}

template <>
BoolVector mata::AutomatonBase<Delta>::get_useful_states(
	const std::optional<std::reference_wrapper<const SparseSet<State>>> initial_states,
	const std::optional<std::reference_wrapper<const SparseSet<State>>> final_states
) const {
	BoolVector useful{};
	ffi::check(ffi::useful_states(*this, initial_states.value_or(initial), final_states.value_or(final), useful));
	return useful;
}

template <> std::vector<State> mata::AutomatonBase<Delta>::distances_from_initial() const {
	std::vector<State> distances{};
	distances.reserve(num_of_states() + 1);
	ffi::check(ffi::distances_from_initial(*this, distances));
	distances.push_back(std::numeric_limits<State>::max());
	return distances;
}

template <> std::vector<State> mata::AutomatonBase<Delta>::distances_to_final() const {
	std::vector<State> distances{};
	distances.reserve(num_of_states() + 1);
	ffi::check(ffi::distances_to_final(*this, distances));
	distances.push_back(std::numeric_limits<State>::max());
	return distances;
}

template <> bool mata::AutomatonBase<Delta>::find_accepting_path_(std::vector<State>& path) const {
	std::vector<State> found{};
	ffi::check(ffi::accepting_path(*this, found));
	if (found.empty()) { return false; }
	path = std::move(found);
	return true;
}

template <> bool mata::AutomatonBase<Delta>::has_no_accepting_path() const {
	bool is_empty{false};
	ffi::check(ffi::is_lang_empty(*this, is_empty));
	return is_empty;
}

template <> bool mata::AutomatonBase<Delta>::is_acyclic() const {
	bool is_acyclic{false};
	ffi::check(ffi::is_acyclic(*this, is_acyclic));
	return is_acyclic;
}

///@}

/// @name Instantiations on (State, Symbol, SmallStateSet) relation and automaton.
/// @{
template class mata::posts::PostReads<mata::StatePost, mata::SymbolPost, mata::ReservedKeys<mata::Symbol>>;
template class mata::posts::PostMoves<mata::StatePost>;
template class mata::posts::DeltaReads<mata::Delta, mata::StatePost, mata::TransitionTraits>;
template class mata::posts::DeltaTransitions<mata::Delta>;
template class mata::AutomatonBase<mata::Delta>;
/// @}
