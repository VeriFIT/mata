/** @file
 * @brief Subset construction over the jumps of an NFT, without unwinding them; not installed.
 */

#ifndef MATA_SRC_NFT_JUMP_SUBSETS_HH_
#define MATA_SRC_NFT_JUMP_SUBSETS_HH_

#include <cstdint>
#include <utility>
#include <vector>

#include "mata/nft/nft.hh"

namespace mata::nft::internal {

/**
 * @brief The subsets of states of a transducer as the subset construction over its unwinding
 *  @c Nft::unwind_jumps(symbols, JumpMode::RepeatSymbol) sees them, without building the unwound copy.
 *
 * A place is an original state or a cursor {target d, label}: the position inside every jump over the label into d.
 *  All places of a subset lie on one level, which the caller keeps next to the subset, so a cursor stands for the fresh
 *  state the unwinding creates on that level of each such jump: a jump over k levels costs one cursor, not k - 1
 *  states, and jumps sharing the target and the label share it. Reading one level, an original state takes its
 *  transitions (one over a single level to its target, a jump to its cursor), and a cursor goes on to its target once
 *  it reaches the level of the target, and stays itself before. The label DONT_CARE is the wildcard reading every
 *  symbol of @p symbols, as the unwinding spells it out (unless @p symbols is {DONT_CARE}, where it is a letter); any
 *  other label is a letter read only by itself, also outside @p symbols.
 *
 * The jump lengths tell where a subset can change: up to the nearest target level of its cursors (its next event), a
 *  subset of cursors only can read nothing but the labels of its cursors, and each word keeps exactly the cursors
 *  reading every letter of it, so follow() and follow_wildcards() move it to its next event in one step.
 */
class JumpSubsets {
  public:
	/// The successors of a subset by letter, in the order of letters; empty for a symbol no place reads.
	using Successors = std::vector<std::pair<Symbol, StateSet>>;

	/**
	 * @brief Whether the subsets read @p nft exactly as the subset construction over its unwinding does, and the
	 *  unwinding has something to spell out.
	 *
	 * They read it so when every level is in range (the unwinding throws otherwise), every initial state is on level 0,
	 *  and every transition goes to a later level or to the end of the round (level 0). Without a jump or a DONT_CARE
	 *  to spell out, the unwound copy is the transducer itself, which determinize() handles faster, so they are not
	 *  used then. @p symbols are letters (internal::letters_of()): a DONT_CARE among them is the only one.
	 */
	static bool applies(const Nft& nft, const utils::OrdVector<Symbol>& symbols);

	/// @pre @c applies(nft, symbols).
	JumpSubsets(const Nft& nft, const utils::OrdVector<Symbol>& symbols);

	/// Does @p places hold a final state?
	bool has_final(const StateSet& places) const;

	/**
	 * @brief The first level after @p level where the subset @p places on @p level can do anything but follow its
	 *  cursors: the next level when it holds an original state, otherwise the nearest level of the targets of its
	 *  cursors; the number of levels stands for the end of the round, also for the empty subset.
	 */
	Level next_event_level(const StateSet& places, Level level) const;

	/**
	 * @brief The subsets one level after @p places on @p level: over every symbol of the symbols, and, unless
	 *  @p only_symbols, over every other letter some place reads.
	 */
	void successors(const StateSet& places, Level level, bool only_symbols, Successors& successors);

	/**
	 * @brief Whether the subset of cursors @p places reads nothing but @p letter, nor does any symbol: on every level
	 *  up to its next event, the subset has its only successor over @p letter.
	 */
	bool reads_only(const StateSet& places, Symbol letter) const;

	/// The places the cursors @p places reach on their next event @p event_level by reading @p letter on every level.
	StateSet follow(const StateSet& places, Level event_level, Symbol letter) const;

	/**
	 * @brief The places the cursors @p places reach on their next event @p event_level by reading a word that does not
	 *  repeat one letter, which only the wildcard cursors read.
	 */
	StateSet follow_wildcards(const StateSet& places, Level event_level) const;

  private:
	/// A move of an original state: it reads @c label and goes to the place @c target.
	using Move = std::pair<Symbol, State>;
	/// A cursor: the target of its jumps and their label.
	using Cursor = std::pair<State, Symbol>;

	bool is_cursor(const State place) const { return place >= num_of_original_states_; }
	bool is_wildcard(const Symbol label) const { return wildcard_ && label == DONT_CARE; }
	bool reads(const Symbol label, const Symbol letter) const {
		return is_wildcard(label) ? symbols_.contains(letter) : label == letter;
	}
	/// The level an original @p state is reached on, the number of levels for the end of the round.
	Level reached_level(const State state) const { return levels_[state] == 0 ? num_of_levels_ : levels_[state]; }
	template <typename Predicate> StateSet follow_if(const StateSet& places, Level event_level, Predicate keep) const;
	/// Sorts the many letter moves by label and target, without duplicates, through a bitmap row per label when dense.
	void group_many_letter_moves();
	/// Sorts the many wildcard targets without duplicates, through a bitmap when they are dense.
	void deduplicate_many_wildcard_targets();

	const Nft& nft_;
	const utils::OrdVector<Symbol>& symbols_;
	Level num_of_levels_;
	/// DONT_CARE reads every symbol, unless it is the only one.
	bool wildcard_;
	size_t num_of_original_states_;
	/// The level of each original state; the level vector may be shorter than the states, see @c validate_nft_levels.
	std::vector<Level> levels_{};
	/// The moves of original state q are moves_[move_offsets_[q], move_offsets_[q + 1]).
	std::vector<size_t> move_offsets_{};
	std::vector<Move> moves_{};
	/// The cursor numbered num_of_original_states_ + i is cursors_[i].
	std::vector<Cursor> cursors_{};
	/// Scratch buffers of successors().
	std::vector<Move> letter_moves_{};
	std::vector<State> wildcard_targets_{};
	std::vector<State> targets_{};
	/// The labels of the moves but the wildcard, sorted, once many letter moves are grouped; the bitmap row of each
	///  label in use plus one, zero between the calls; the labels in use.
	std::vector<Symbol> letters_{};
	std::vector<uint32_t> letter_rows_{};
	std::vector<uint32_t> used_letters_{};
	/// Bitmaps over a window of places, zero between the calls.
	std::vector<uint64_t> bits_{};
};

} // namespace mata::nft::internal

#endif // MATA_SRC_NFT_JUMP_SUBSETS_HH_
