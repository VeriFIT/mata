/** @file
 * @brief What Rust code tells its C++ caller besides an automaton, and what it asks it.
 */

#ifndef MATA_FFI_RESULTS_HH
#define MATA_FFI_RESULTS_HH

#include "bridge.hh"
#include "check.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nft/algorithms.hh"
#include "mata/subset-map.hh"
#include "mata/types.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/utils.hh"

#include <cstddef>
#include <set>
#include <span>
#include <unordered_map>
#include <utility>

namespace mata::ffi {

using DfaObserver = Visitor<bool(const Automaton&, State, StateList)>;
using DifferenceObserver = Visitor<bool(StateList, StateList, State, const Automaton&)>;
using IntervalDfaObserver = Visitor<bool(const IntervalNfa&, State, StateList)>;

/// The sorted @p states as a set.
inline StateSet to_state_set(const StateList states) {
	return StateSet{utils::sorted_unique, {states.begin(), states.end()}};
}

/// The sets of states that the states of a deterministic automaton stand for, which come in their order.
class Macrostates {
  public:
	/// @param map Gets the sets. It is null if nobody wants to know them.
	explicit Macrostates(SubsetMap* const map) : map_{map} {}

	bool is_wanted() const { return map_ != nullptr; }

	/// Makes room for @p count more sets.
	void reserve(const size_t count) { map_->reserve(map_->size() + count); }

	/// Adds the sorted @p states that the next state stands for.
	void push(const StateList states) {
		map_->insert_or_assign(to_state_set(states), next_);
		++next_;
	}

	/// Passes over the next state, which has no set.
	void skip() { ++next_; }

  private:
	SubsetMap* map_;
	State next_{0};
};

using PairCondition = Visitor<bool(State, State)>;
using ProductMap = std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>;

/// The states of a product, which come in their order.
class ProductPairs {
  public:
	/// @param product_map Gets the states of the product in place of its contents. It is null if nobody wants to know.
	explicit ProductPairs(ProductMap* const product_map) : product_map_{product_map} {
		if (product_map != nullptr) { product_map->clear(); }
	}

	/// Adds the state that stands for a pair of states.
	void push(const State first, const State second) {
		if (product_map_ != nullptr) { product_map_->emplace(std::pair{first, second}, next_); }
		++next_;
	}

  private:
	ProductMap* product_map_;
	State next_{0};
};

/// The place for a run on which two languages differ.
class Counterexample {
  public:
	/// @param run Gets the run, or an empty one if there is none. It is null if nobody wants to know it.
	explicit Counterexample(Run* const run) : run_{run} {}

	bool is_wanted() const { return run_ != nullptr; }

	void assign(const SymbolList word, const StateList path) {
		run_->word.assign(word.begin(), word.end());
		run_->path.assign(path.begin(), path.end());
	}

  private:
	Run* run_;
};

using LengthSet = std::set<std::pair<int, int>>;

inline void insert_lengths(LengthSet& lengths, const size_t least, const size_t period) {
	lengths.emplace_hint(lengths.end(), static_cast<int>(least), static_cast<int>(period));
}

using PostGoal = Visitor<bool(State, SizeList)>;

using nft::algorithms::CompositionSchedule;
using LevelOwner = CompositionSchedule::Owner;

inline void push_position(CompositionSchedule& schedule, const LevelOwner owner, const Level left, const Level right) {
	schedule.positions.push_back({.owner = owner, .lhs_level = left, .rhs_level = right});
}

} // namespace mata::ffi

namespace mata::internal {

/// Maps each state to its item in @p new_states, but for those with @c Limits::max_state, which were left out.
inline void rename_to(const std::span<const State> new_states, StateRenaming& state_renaming) {
	state_renaming.clear();
	state_renaming.reserve(new_states.size());
	for (State state{0}; state < new_states.size(); ++state) {
		if (new_states[state] != Limits::max_state) { state_renaming.emplace(state, new_states[state]); }
	}
}

/// Maps each item of @p old_states, the old numbers of the states in their new order, to its new number.
inline void rename_from(const std::span<const State> old_states, StateRenaming& state_renaming) {
	state_renaming.clear();
	state_renaming.reserve(old_states.size());
	for (State state{0}; state < old_states.size(); ++state) { state_renaming.emplace(old_states[state], state); }
}

} // namespace mata::internal

#endif // MATA_FFI_RESULTS_HH
