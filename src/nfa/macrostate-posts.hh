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
		return unite();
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

	/// The union of @c targets_, as the synchronized iterator unites them.
	StateSet unite() {
		if (targets_.empty()) { return {}; }
		if (targets_.size() == 1) {
			StateSet result{StateSet::with_reserved(targets_[0]->size())};
			std::ranges::copy(*targets_[0], std::back_inserter(result));
			return result;
		}
		if (targets_.size() == 2) {
			StateSet result{StateSet::with_reserved(targets_[0]->size() + targets_[1]->size())};
			std::ranges::set_union(*targets_[0], *targets_[1], std::back_inserter(result));
			return result;
		}
		size_t num_of_targets{0};
		State min_target{Limits::max_state};
		State max_target{0};
		for (const SmallStateSet* const targets : targets_) {
			if (targets->empty()) { continue; }
			num_of_targets += targets->size();
			min_target = std::min(min_target, targets->front());
			max_target = std::max(max_target, targets->back());
		}
		if (num_of_targets == 0) { return {}; }
		const utils::detail::BitmapWindow window{min_target, max_target};
		if (window.num_of_words <= num_of_targets) {
			union_words_.assign(window.num_of_words, 0);
			const utils::detail::BitSpan bits{union_words_};
			for (const SmallStateSet* const targets : targets_) {
				for (const State target : *targets) { bits.set(target - window.first_bit()); }
			}
			size_t num_of_unique{0};
			for (const uint64_t word : union_words_) { num_of_unique += static_cast<size_t>(std::popcount(word)); }
			StateSet result{StateSet::with_reserved(num_of_unique)};
			bits.for_each([&](const size_t bit) { result.push_back(static_cast<State>(window.first_bit() + bit)); });
			return result;
		}
		union_buffer_.clear();
		for (const SmallStateSet* const targets : targets_) {
			union_buffer_.insert(union_buffer_.end(), targets->begin(), targets->end());
		}
		std::ranges::sort(union_buffer_);
		union_buffer_.erase(std::ranges::unique(union_buffer_).begin(), union_buffer_.end());
		StateSet result{StateSet::with_reserved(union_buffer_.size())};
		for (const State target : union_buffer_) { result.push_back(target); }
		return result;
	}
};

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_MACROSTATE_POSTS_HH_
