/** @file
 * @brief Tree automata, tree transducers and trees as Rust code reads and stores them.
 */

#ifndef MATA_FFI_TREES_HH
#define MATA_FFI_TREES_HH

#include "bridge.hh"
#include "mata/subset-map.hh"
#include "mata/ta/simulation.hh"
#include "mata/ta/ta.hh"

#include <cstddef>
#include <iterator>
#include <utility>
#include <vector>

namespace mata::ffi {

// The bridge defines them after it has included this file.
struct TreeNode;
struct TreeParts;
struct TreeRule;

using TreeNodeList = Items<TreeNode>;
using TreePartsList = Items<TreeParts>;
using TreeRuleList = Items<TreeRule>;

/// Takes a tree automaton or a transducer from Rust code.
class TreeStore {
  public:
	TreeStore(const TreeStore&) = delete;
	TreeStore(TreeStore&&) = delete;
	TreeStore& operator=(const TreeStore&) = delete;
	TreeStore& operator=(TreeStore&&) = delete;

	/// Returns @c false after an exception.
	virtual bool store(const TreeParts& automaton) noexcept = 0;

  protected:
	TreeStore() = default;
	~TreeStore() = default;
};

/// The sets of states that the states of a deterministic automaton stand for, which come in their order.
class TreeSubsets {
  public:
	/// @param map Gets the sets. It is null if nobody wants to know them.
	explicit TreeSubsets(SubsetMap* const map) : map_{map} {}
	TreeSubsets(const TreeSubsets&) = delete;
	TreeSubsets(TreeSubsets&&) = delete;
	TreeSubsets& operator=(const TreeSubsets&) = delete;
	TreeSubsets& operator=(TreeSubsets&&) = delete;
	~TreeSubsets() = default;

	/// Replaces the sets in the map. They stand sorted one after another in @p states up to their @p ends.
	void assign(const StateList states, const SizeList ends) {
		if (map_ == nullptr) { return; }
		map_->clear();
		const State* start{states.begin()};
		for (State state{0}; const size_t end : ends) {
			const State* const next_start{states.begin() + end};
			map_->emplace(StateSet{utils::sorted_unique, {start, next_start}}, state++);
			start = next_start;
		}
	}

  private:
	SubsetMap* map_;
};

/// A tree that Rust code finds.
class FoundTree {
  public:
	/// @param tree Gets the tree. It is null if nobody wants to know it.
	explicit FoundTree(ta::Tree* const tree) : tree_{tree} {}
	FoundTree(const FoundTree&) = delete;
	FoundTree(FoundTree&&) = delete;
	FoundTree& operator=(const FoundTree&) = delete;
	FoundTree& operator=(FoundTree&&) = delete;
	~FoundTree() = default;

	bool is_wanted() const noexcept { return tree_ != nullptr; }

	/// Adds the next node in postorder.
	void push(const Symbol symbol, const size_t rank) {
		const auto first_child{subtrees_.end() - static_cast<std::ptrdiff_t>(rank)};
		std::vector<ta::Tree> children{std::make_move_iterator(first_child), std::make_move_iterator(subtrees_.end())};
		subtrees_.erase(first_child, subtrees_.end());
		subtrees_.emplace_back(symbol, std::move(children));
	}

	/// Stores the tree if there is one.
	void store() {
		if (!subtrees_.empty()) { *tree_ = std::move(subtrees_.back()); }
	}

  private:
	ta::Tree* tree_;
	/// The subtrees that have no parent yet.
	std::vector<ta::Tree> subtrees_{};
};

using SimulationRelation = Simlib::Util::BinaryRelation;

/// Stores that the state @p column simulates the state @p row.
inline void relate(SimulationRelation& relation, const size_t row, const size_t column) {
	relation.set(row, column, true);
}

} // namespace mata::ffi

#endif // MATA_FFI_TREES_HH
