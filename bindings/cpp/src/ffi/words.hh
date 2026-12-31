/** @file
 * @brief Walks over the words of an automaton or a transducer, which Rust code does.
 */

#ifndef MATA_FFI_WORDS_HH
#define MATA_FFI_WORDS_HH

#include "bridge/words.hh"
#include "check.hh"

#include <limits>
#include <optional>
#include <set>
#include <span>
#include <utility>
#include <vector>

namespace mata::ffi {

/// A walk over accepted words. The automaton or transducer has to outlive it and must not change.
class WordWalk {
  public:
	/// All words with at most @p max_length symbols.
	/// @param is_sorted Whether the words come in the order of a dictionary instead of the shorter ones first.
	static WordWalk over_all(const Automaton& automaton, const size_t max_length, const bool is_sorted) {
		WordWalk walk{};
		check(walk.words_->start_all(automaton, max_length, is_sorted));
		return walk;
	}

	/// All words of runs with at most @p max_length transitions, in the same orders.
	static WordWalk over_all(
		const Nft& nft, const std::optional<size_t> max_length, const nft::JumpMode jump_mode, const bool is_sorted
	) {
		WordWalk walk{};
		const size_t max_transitions{max_length.value_or(std::numeric_limits<size_t>::max())};
		check(walk.words_->start_nft(nft, max_transitions, jump_mode, is_sorted));
		return walk;
	}

	/// The shortest words.
	static WordWalk over_shortest(const Automaton& automaton) {
		WordWalk walk{};
		check(walk.words_->start_shortest(automaton));
		return walk;
	}

	/// The shortest words that lead from one of @p states to a final state.
	/// @param distances The length of a shortest word for each state. It has to outlive the walk.
	static WordWalk
		over_shortest_from(const Automaton& automaton, const StateSet& states, const std::vector<State>& distances) {
		WordWalk walk{};
		check(walk.words_->start_shortest_from(automaton, states, distances));
		return walk;
	}

	/// The longest words, or std::nullopt if there are words of any length.
	static std::optional<WordWalk> over_longest(const Automaton& automaton) {
		WordWalk walk{};
		bool is_bounded{false};
		check(walk.words_->start_longest(automaton, is_bounded));
		return is_bounded ? std::optional{std::move(walk)} : std::nullopt;
	}

	/// The next word, which is valid until the next call.
	std::optional<std::span<const Symbol>> next() {
		bool is_found{false};
		check(words_->next(word_, is_found));
		return is_found ? std::optional{std::span<const Symbol>{word_}} : std::nullopt;
	}

	/// All words that are left, which have to come in the order of a dictionary.
	std::set<Word> collect() {
		std::set<Word> words{};
		while (const auto word{next()}) { words.emplace_hint(words.end(), word->begin(), word->end()); }
		return words;
	}

  private:
	WordWalk() = default;

	rust::Box<AcceptedWords> words_{no_words()};
	Word word_{};
};

} // namespace mata::ffi

#endif // MATA_FFI_WORDS_HH
