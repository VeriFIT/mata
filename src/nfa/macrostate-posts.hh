/** @file
 * @brief The successors of a macrostate over one symbol at a time, found through rows of bits per symbol.
 */

#ifndef MATA_SRC_NFA_MACROSTATE_POSTS_HH_
#define MATA_SRC_NFA_MACROSTATE_POSTS_HH_

#include <algorithm>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <vector>

#include "mata/nfa/nfa.hh"
#include "mata/utils/detail/bitmap.hh"

#include "../unite-target-sets.hh"

namespace mata::nfa::internal {

/**
 * @brief The successors of the macrostates of @p aut over single symbols.
 *
 * A synchronized iterator over the posts of a macrostate advances every state of the macrostate past every symbol
 *  below the one asked for, so asking for the symbols of one post of another automaton costs the macrostate times the
 *  symbols of its posts. Here a row of bits per symbol holds the states with a post over the symbol; the states of a
 *  macrostate with a post over a symbol are then the and of the row with the macrostate over the words it spans, and
 *  only their posts are read.
 */
class MacrostateSymbolPosts {
  public:
	explicit MacrostateSymbolPosts(const Nfa& aut) : aut_{aut} {
		const size_t num_of_states{aut.num_of_states()};
		num_of_words_ = utils::detail::bitmap_words(num_of_states);
		for (State state{0}; state < aut.delta.num_of_states(); ++state) {
			for (const SymbolPost& symbol_post : aut.delta[state]) { symbols_.push_back(symbol_post.symbol); }
		}
		std::ranges::sort(symbols_);
		symbols_.erase(std::ranges::unique(symbols_).begin(), symbols_.end());
		if (symbols_.size() * num_of_words_ > MAX_WORDS) {
			symbols_.clear();
			return;
		}
		rows_.assign(symbols_.size() * num_of_words_, 0);
		for (State state{0}; state < aut.delta.num_of_states(); ++state) {
			for (const SymbolPost& symbol_post : aut.delta[state]) {
				utils::detail::BitSpan{row_of(symbol_post.symbol), num_of_words_}.set(state);
			}
		}
		macrostate_.assign(num_of_words_, 0);
	}

	/// Whether @p macrostate is better served here than by a synchronized iterator.
	bool serves(const StateSet& macrostate) const { return !rows_.empty() && macrostate.size() >= MIN_MACROSTATE; }

	/// Make @p macrostate, which @c serves(), the one @c post() reads.
	void load(const StateSet& macrostate) {
		std::fill(
			macrostate_.begin() + static_cast<std::ptrdiff_t>(first_word_),
			macrostate_.begin() + static_cast<std::ptrdiff_t>(end_word_), 0
		);
		first_word_ = macrostate.front() / 64;
		end_word_ = (macrostate.back() / 64) + 1;
		const utils::detail::BitSpan bits{macrostate_};
		for (const State state : macrostate) { bits.set(state); }
	}

	/// The successors of the loaded macrostate over @p symbol.
	StateSet post(const Symbol symbol) {
		const auto symbol_it{std::ranges::lower_bound(symbols_, symbol)};
		if (symbol_it == symbols_.end() || *symbol_it != symbol) { return {}; }
		const uint64_t* const row{row_of(symbol_it)};
		targets_.clear();
		for (size_t word{first_word_}; word < end_word_; ++word) {
			for (uint64_t states{row[word] & macrostate_[word]}; states != 0; states &= states - 1) {
				const auto state{static_cast<State>((word * 64) + static_cast<size_t>(std::countr_zero(states)))};
				targets_.push_back(&aut_.delta[state].find(symbol)->targets);
			}
		}
		return mata::internal::unite_target_sets(
			targets_, [](const SmallStateSet* const targets) -> const SmallStateSet& { return *targets; }, union_words_,
			union_buffer_
		);
	}

	/// Smaller macrostates keep the synchronized iterator.
	static constexpr size_t MIN_MACROSTATE{32};

  private:
	/// At most 8 MiB of rows.
	static constexpr size_t MAX_WORDS{size_t{1} << 20};

	const Nfa& aut_;
	size_t num_of_words_{0};
	std::vector<Symbol> symbols_{};
	std::vector<uint64_t> rows_{};
	std::vector<uint64_t> macrostate_{};
	size_t first_word_{0};
	size_t end_word_{0};
	std::vector<const SmallStateSet*> targets_{};
	std::vector<uint64_t> union_words_{};
	std::vector<State> union_buffer_{};

	uint64_t* row_of(const Symbol symbol) { return row_of(std::ranges::lower_bound(symbols_, symbol)); }
	uint64_t* row_of(const std::vector<Symbol>::const_iterator symbol_it) {
		return rows_.data() + (static_cast<size_t>(symbol_it - symbols_.begin()) * num_of_words_);
	}
};

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_MACROSTATE_POSTS_HH_
