/** @file
 * @brief What `post()` and the queries about words do for transducers over symbols or intervals; not installed.
 */

#ifndef MATA_SRC_NFT_POST_HH_
#define MATA_SRC_NFT_POST_HH_

#include "mata/nft/types.hh"
#include "mata/utils/assert.hh"

#include "../ffi/bridge/run.hh"
#include "../ffi/check.hh"

#include <algorithm>
#include <array>
#include <functional>
#include <map>
#include <span>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace mata::nft::internal {

/// One word for each of the @p num_of_levels tapes. The result refers to @p level_words.
inline std::vector<ffi::TapeWord> to_tape_words(const std::vector<Word>& level_words, const size_t num_of_levels) {
	if (level_words.size() != num_of_levels) {
		throw std::invalid_argument("Invalid number of tracks. Expected " + std::to_string(num_of_levels) + ".");
	}
	std::vector<ffi::TapeWord> words{};
	for (Level level{0}; const Word& word : level_words) { words.push_back({.level = level++, .word = word}); }
	return words;
}

/// The words of the tapes for @p word, which has a symbol of each in turns. The result refers to @p storage.
template <typename Transducer>
std::vector<ffi::TapeWord> split_to_tapes(const Transducer& nft, const Word& word, Word& storage) {
	const size_t num_of_levels{nft.levels.num_of_levels};
	std::vector<ffi::TapeWord> words{};
	if (word.empty() && num_of_levels > 2 * (nft.num_of_states() + 1)) {
		// A transition reads the same from all levels that it passes over, so the first of them stands for the others.
		std::vector<Level> levels{0, 1};
		for (const Level level : nft.levels) {
			if (level < num_of_levels) { levels.push_back(level); }
			if (level < num_of_levels - 1) { levels.push_back(level + 1); }
		}
		for (const Level level : utils::OrdVector<Level>{std::move(levels)}) {
			words.push_back({.level = level, .word = {}});
		}
		return words;
	}

	ffi::check(ffi::nft_split_word(nft, word, storage));
	for (size_t level{0}; level < num_of_levels; ++level) {
		const size_t length{word.size() / num_of_levels};
		words.push_back(
			{.level = static_cast<Level>(level), .word = std::span{storage}.subspan(level * length, length)}
		);
	}
	return words;
}

/// The `post()` over @p symbol whatever the levels are.
template <typename Transducer>
StateSet post_symbol(
	const Transducer& nft, const StateSet& states, const Symbol symbol, const EpsilonClosureOpt epsilon_closure_opt
) {
	if (symbol == EPSILON && epsilon_closure_opt != EpsilonClosureOpt::None) { return nft.mk_epsilon_closure(states); }

	const bool is_closed{closes_before(epsilon_closure_opt)};
	const StateSet closed{is_closed ? nft.mk_epsilon_closure(states) : StateSet{}};
	std::vector<State> targets{};
	ffi::check(ffi::nft_successors(nft, is_closed ? closed : states, symbol, targets));
	StateSet result{utils::sorted_unique, std::move(targets)};
	return closes_after(epsilon_closure_opt) ? nft.mk_epsilon_closure(result) : result;
}

/// The `post()` over @p symbol on the tape of @p symbol_level and over anything on the others.
template <typename Transducer>
StateSet post_on_level(
	const Transducer& nft,
	const StateSet& states,
	const Symbol symbol,
	const Level symbol_level,
	const EpsilonClosureOpt epsilon_closure_opt,
	const JumpMode jump_mode
) {
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return nft.levels[state] == 0; }));

	// With a closure, reading EPSILON is the same as reading nothing.
	const bool is_closure{symbol == EPSILON && epsilon_closure_opt != EpsilonClosureOpt::None};
	const std::array words{
		ffi::TapeWord{.level = symbol_level, .word = std::span{&symbol, is_closure ? size_t{0} : size_t{1}}}
	};
	// A jump over the level reads any symbol there, also without jumps.
	const JumpMode mode{jump_mode == JumpMode::RepeatSymbol ? jump_mode : JumpMode::AppendDontCares};
	const ffi::PostOptions options{
		.mode = mode,
		.closes_before = closes_before(epsilon_closure_opt),
		.closes_after = is_closure || closes_after(epsilon_closure_opt)
	};
	std::vector<State> ends{};
	ffi::check(ffi::nft_post(nft, states, words, options, ends));
	return StateSet{utils::sorted_unique, std::move(ends)};
}

/// The `post()` over @p words and over anything on the other levels. The search ends where @p is_enough is true.
/// @param visited_zero_level_states Gets the states after any prefixes of the words too, unless it is null.
template <typename Transducer>
StateSet post_tape_words(
	const Transducer& nft,
	const StateSet& states,
	const std::vector<ffi::TapeWord>& words,
	const ffi::PostOptions options,
	StateSet* const visited_zero_level_states,
	const std::function<bool(State, ffi::SizeList)>& is_enough = {}
) {
	std::vector<State> ends{};
	if (visited_zero_level_states == nullptr && !is_enough) {
		ffi::check(ffi::nft_post(nft, states, words, options, ends));
		return StateSet{utils::sorted_unique, std::move(ends)};
	}

	const ffi::PostGoal goal{is_enough, true};
	std::vector<State> passed{};
	goal.check(ffi::nft_post_until(nft, states, words, options, goal, ends, passed));
	if (visited_zero_level_states != nullptr) {
		visited_zero_level_states->insert(StateSet{utils::sorted_unique, std::move(passed)});
	}
	return StateSet{utils::sorted_unique, std::move(ends)};
}

/// The `post()` over the words of the levels in @p use_level and over anything on the others.
template <typename Transducer>
StateSet post_words(
	const Transducer& nft,
	const StateSet& states,
	const std::vector<Word>& level_words,
	const BoolVector& use_level,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode,
	const std::function<bool(State, const std::vector<size_t>&)>& is_early_exit_config
) {
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return nft.levels[state] == 0; }));

	std::vector<ffi::TapeWord> words{};
	// Nothing reads the word of a level that is not used.
	bool is_end_reachable{true};
	for (Level level{0}; level < level_words.size(); ++level) {
		const Word& word{level_words[level]};
		if (use_level[level]) {
			words.push_back({.level = level, .word = word});
		} else if (!word.empty()) {
			is_end_reachable = false;
		}
	}

	if (!is_end_reachable && visited_zero_level_states == nullptr && !is_early_exit_config) { return {}; }

	const bool has_goal{is_early_exit_config && nft.delta.num_of_transitions() != 0};
	if (is_early_exit_config && !has_goal) {
		// Without transitions, the state that ends the search is the result.
		const std::vector<size_t> start(level_words.size(), 0);
		const auto chosen{std::ranges::find_if(states, [&](const State state) {
			return is_early_exit_config(state, start);
		})};
		if (chosen != states.end()) { return StateSet{*chosen}; }
	}

	std::vector<size_t> positions(level_words.size(), 0);
	std::function<bool(State, ffi::SizeList)> is_enough{};
	if (has_goal) {
		is_enough = [&](const State state, const ffi::SizeList word_positions) {
			for (size_t i{0}; i < word_positions.size(); ++i) { positions[words[i].level] = word_positions[i]; }
			return is_early_exit_config(state, positions);
		};
	}
	const ffi::PostOptions options{
		.mode = jump_mode, .closes_before = true, .closes_after = epsilon_closure_after || !is_end_reachable
	};
	StateSet ends{post_tape_words(nft, states, words, options, visited_zero_level_states, is_enough)};
	return is_end_reachable ? std::move(ends) : StateSet{};
}

/// The `post()` over the words of @p word_levels, in that order, and over anything on the other levels.
template <typename Transducer>
StateSet post_words_of(
	const Transducer& nft,
	const StateSet& states,
	const std::vector<Word>& level_words,
	const std::vector<Level>& word_levels,
	StateSet* const visited_zero_level_states,
	const bool epsilon_closure_after,
	const JumpMode jump_mode
) {
	MATA_ASSERT(level_words.size() == word_levels.size());
	MATA_ASSERT(std::ranges::all_of(states, [&](const State state) { return nft.levels[state] == 0; }));

	// The last word of a level counts.
	std::map<Level, ffi::SymbolList> word_of_level{};
	for (size_t i{0}; i < level_words.size(); ++i) { word_of_level.insert_or_assign(word_levels[i], level_words[i]); }
	std::vector<ffi::TapeWord> words{};
	for (const auto& [level, word] : word_of_level) { words.push_back({.level = level, .word = word}); }

	const ffi::PostOptions options{.mode = jump_mode, .closes_before = true, .closes_after = epsilon_closure_after};
	return post_tape_words(nft, states, words, options, visited_zero_level_states);
}

/// The states after the words of all levels from the initial states.
template <typename Transducer>
StateSet read_words(const Transducer& nft, const std::vector<ffi::TapeWord>& words, const JumpMode jump_mode) {
	const ffi::PostOptions options{.mode = jump_mode, .closes_before = true, .closes_after = true};
	std::vector<State> ends{};
	ffi::check(ffi::nft_post(nft, nft.initial, words, options, ends));
	return StateSet{utils::sorted_unique, std::move(ends)};
}

/// Whether the words of all levels, or some prefixes of them, are accepted.
template <typename Transducer>
bool accepts_words(
	const Transducer& nft, const std::vector<ffi::TapeWord>& words, const bool match_prefix, const JumpMode jump_mode
) {
	bool is_accepted{false};
	ffi::check(ffi::nft_accepts(nft, words, jump_mode, match_prefix, is_accepted));
	return is_accepted;
}

/// The words of the levels in @p word, which has a symbol of each in turns.
template <typename Transducer> std::vector<Word> split_by_levels(const Transducer& nft, const Word& word) {
	Word words{};
	ffi::check(ffi::nft_split_word(nft, word, words));
	std::vector<Word> level_words(nft.levels.num_of_levels);
	const Symbol* start{words.data()};
	for (Word& level_word : level_words) {
		const Symbol* const end{start + words.size() / level_words.size()};
		level_word.assign(start, end);
		start = end;
	}
	return level_words;
}

} // namespace mata::nft::internal

#endif // MATA_SRC_NFT_POST_HH_
