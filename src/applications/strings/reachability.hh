/** @file
 * @brief Reusable reachability scratch for lazy noodlification.
 */

#ifndef MATA_APPLICATIONS_STRINGS_REACHABILITY_HH_
#define MATA_APPLICATIONS_STRINGS_REACHABILITY_HH_

#include <cstddef>
#include <cstdint>
#include <span>
#include <vector>

#include "mata/types.hh"
#include "mata/utils/detail/bitmap.hh"

namespace mata::applications::strings::internal {

/**
 * @brief The states reachable from given states of a segment, kept until the next walk.
 *
 * Segments keep the state numbering of the whole automaton, and one walk runs per initial state of a segment, so a
 *  fresh vector of flags per walk costs the whole automaton each time. One bit per state is kept instead, and the next
 *  walk clears only the words of the states the last one reached.
 */
class Reachability {
	std::vector<uint64_t> words_{};
	std::vector<State> reached_{};
	std::vector<State> worklist_{};

  public:
	/// Walk @p segment from @p starts; returns the number of states reached.
	template <class Automaton, class Starts> size_t walk(const Automaton& segment, const Starts& starts) {
		const size_t num_of_words{utils::detail::bitmap_words(segment.num_of_states())};
		if (words_.size() < num_of_words) { words_.resize(num_of_words, 0); }
		const utils::detail::BitSpan bits{words_};
		for (const State state : reached_) { bits.clear_word_of(state); }
		reached_.clear();
		const auto claim = [&](const State state) {
			if (bits.claim(state)) {
				reached_.push_back(state);
				worklist_.push_back(state);
			}
		};
		for (const State start : starts) { claim(start); }
		while (!worklist_.empty()) {
			const State state{worklist_.back()};
			worklist_.pop_back();
			for (const auto& entry : segment.delta[state]) {
				for (const State target : entry.targets) { claim(target); }
			}
		}
		return reached_.size();
	}

	template <class Automaton> size_t walk(const Automaton& segment, const State start) {
		return walk(segment, std::span{&start, 1});
	}

	/// Whether the last walk reached @p state.
	bool contains(const State state) const {
		const utils::detail::BitSpan bits{words_};
		return bits.holds(state) && bits.test(state);
	}
};

} // namespace mata::applications::strings::internal

#endif // MATA_APPLICATIONS_STRINGS_REACHABILITY_HH_
