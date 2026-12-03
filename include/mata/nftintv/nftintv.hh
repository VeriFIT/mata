/** @file
 * @brief Nondeterministic finite transducers whose per-level transitions are labelled by symbol intervals.
 */

#ifndef MATA_NFTINTV_NFTINTV_HH
#define MATA_NFTINTV_NFTINTV_HH

#include "mata/core/automaton.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/delta.hh"
#include "mata/nftintv/types.hh"

#include <cstddef>
#include <utility>

namespace mata::nftintv {

/// An NFT with interval labels and @c JumpMode::RepeatSymbol jumps.
class NftIntv : public AutomatonBase<nfaintv::Delta> {
  public:
	using Base = AutomatonBase<Delta>;
	using Run = nftintv::Run;

	/** Vector of levels giving each state a level in `0 .. levels.num_of_levels - 1`. */
	Levels levels{};

	explicit NftIntv(
		Delta delta = {},
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		Levels levels = {}
	);
	explicit NftIntv(
		size_t num_of_states,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {},
		Levels levels = {}
	);

	static NftIntv with_levels(
		Levels levels,
		size_t num_of_states = 0,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return NftIntv{num_of_states, std::move(initial_states), std::move(final_states), std::move(levels)};
	}
	static NftIntv with_levels(
		Levels levels,
		Delta delta,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return NftIntv{std::move(delta), std::move(initial_states), std::move(final_states), std::move(levels)};
	}
	static NftIntv with_levels(
		size_t num_of_levels,
		size_t num_of_states = 0,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return with_levels(Levels{num_of_levels}, num_of_states, std::move(initial_states), std::move(final_states));
	}
	static NftIntv with_levels(
		size_t num_of_levels,
		Delta delta,
		utils::SparseSet<State> initial_states = {},
		utils::SparseSet<State> final_states = {}
	) {
		return with_levels(Levels{num_of_levels}, std::move(delta), std::move(initial_states), std::move(final_states));
	}

	/// Builds an interval NFT from @p aut by attaching @p levels to its states.
	static NftIntv from_nfa(const nfa::Nfa& aut, Levels levels);
	/// Builds an interval NFT with every state at @p default_level.
	static NftIntv from_nfa(const nfa::Nfa& aut, size_t num_of_levels = 1, Level default_level = DEFAULT_LEVEL);

	/// Adds a fresh state at the default level and returns it.
	State add_state();
	/// Adds @p state if absent, preserving the level of an existing state, and returns it.
	State add_state(State state);
	/// Adds a fresh state at @p level and returns it.
	State add_state_with_level(Level level);
	/// Adds @p state at @p level and returns it.
	State add_state_with_level(State state, Level level);
	size_t num_of_states_with_level(Level level) const { return levels.count(level); }

	/**
	 * @brief Adds `source -[lo,hi]-> target`, allocating the states when necessary.
	 *
	 * As in @c nft::Nft, the target level must be zero or above the source level. In particular, an edge between two
	 * level-zero states is a @c JumpMode::RepeatSymbol jump, not an independent product of per-level intervals.
	 */
	void add_transition(State source, Interval interval, State target);
	void add_transition(State source, Symbol symbol, State target) {
		add_transition(source, Interval{symbol}, target);
	}

	/// Converts @p nft, merging touching symbols with equal source and targets into maximal intervals.
	static NftIntv from_nft(const nft::Nft& nft);
	/**
	 * @brief Converts to an ordinary NFT with exactly the same states, levels and initial and final states.
	 *
	 * Every interval is widened one symbol at a time, and every resulting edge remains a jump. Consequently a jump
	 * `[a,b]` repeats each selected symbol on all its levels; it does not create independent per-level choices.
	 * This conversion is intended for operations that introduce intermediate states between levels and for tests on
	 * small symbol sets. Widening a large interval can take enormous time and space.
	 */
	nft::Nft to_nft() const;

	/// Clears the relation, initial and final states and the state levels.
	void clear();
	/// Exact equality, including state numbering and all level information.
	bool is_identical(const NftIntv& other) const;

	/// Removes unreachable and non-terminating states, renumbering the rest and their levels densely.
	NftIntv& trim(StateRenaming* state_renaming = nullptr) &;
	/// @copydoc trim(StateRenaming*) &
	NftIntv trim(StateRenaming* state_renaming = nullptr) && {
		trim(state_renaming);
		return std::move(*this);
	}
};

} // namespace mata::nftintv

namespace mata {
extern template class AutomatonBase<nfaintv::Delta>;
} // namespace mata

#endif // MATA_NFTINTV_NFTINTV_HH
