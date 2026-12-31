/** @file
 * @brief Tests for membership, enumeration, insertion and application of words in NFTs.
 */

#include <algorithm>
#include <limits>
#include <optional>
#include <ranges>
#include <sstream>
#include <unordered_set>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "mata/alphabet.hh"
#include "mata/nft/types.hh"
#include "utils.hh"

#include "mata/nft/delta.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/sparse-set.hh"

#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/plumbing.hh"

using namespace mata;
using namespace mata::nft::algorithms;
using namespace mata::nft;
using namespace mata::applications::strings;
using namespace mata::nft::plumbing;
using namespace mata::utils;
using namespace mata::parser;
using IntAlphabet = mata::IntAlphabet;
using OnTheFlyAlphabet = mata::OnTheFlyAlphabet;

TEST_CASE("mata::nft::Nft::is_in_lang[_prefix][_by_levels]()") {
	Nft nft{Nft::with_levels(3)};
	auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c', 'd', 'e'});

	SECTION("empty automaton") {
		CHECK(nft.is_lang_empty());
		CHECK(not nft.is_in_lang(Word{}));
		CHECK(not nft.is_in_lang(Word{'a', 'b', 'c'}));
		CHECK(not nft.is_in_lang_prefix(Word{'a', 'a', 'c'}));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'a'}, {'a'}}));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'a'}, {'a'}, {'a'}}));
		CHECK_THROWS_AS(nft.is_in_lang(Word{'a'}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_prefix(Word{'a'}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_by_levels({{'a'}}), std::invalid_argument);
		CHECK_THROWS_AS(nft.is_in_lang_prefix_by_levels({{'a'}}), std::invalid_argument);
	}

	SECTION("simple automaton") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, DONT_CARE, 2);
		nft.delta.add(1, DONT_CARE, 3);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(3, 'd', 0);
		nft.delta.add(1, 'e', 3);
		nft.delta.add(3, EPSILON, 0);
		CHECK(not nft.is_lang_empty());
		CHECK(nft.is_in_lang({'a', 'b', 'c'}));
		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'a'}, {'e', 'b'}, {'e', 'c'}}));

		CHECK(nft.is_in_lang({'a', 'b', 'c', 'a', 'e', 'e'}, true));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', 'a', 'b', 'c'}, true));

		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', EPSILON, EPSILON, EPSILON, 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{DONT_CARE, DONT_CARE, 'c', DONT_CARE, 'b', DONT_CARE}));
		CHECK(nft.is_in_lang(Word{'a', 'e', 'e', DONT_CARE, DONT_CARE, 'c', 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{DONT_CARE, EPSILON, EPSILON, DONT_CARE, DONT_CARE, 'c', 'a', DONT_CARE, DONT_CARE}));
		CHECK(nft.is_in_lang(Word{'a', EPSILON, 'c', 'a', EPSILON, EPSILON, 'a', 'b', 'c'}));
		CHECK(nft.is_in_lang(Word{'a', DONT_CARE, 'c', 'a', DONT_CARE, DONT_CARE, 'a', 'b', 'c'}));

		CHECK_THROWS_AS(nft.is_in_lang_prefix(Word{'a', 'b'}), std::invalid_argument);
	}

	SECTION("epsilon cycle") {
		// The epsilon cycle 0 -> 1 -> 2 -> 0 reads nothing, so the dedicated JumpMode::RepeatSymbol worklist, which
		//  makes progress only by reading, cannot terminate on this automaton: every query has to declare the cycle
		//  (the last argument) to be answered by the general post()-based algorithm instead.
		constexpr bool HAS_EPSILON_CYCLES{true};
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, EPSILON, 0);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);

		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(nft.is_in_lang(Word{'a', 'b', 'c'}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(nft.is_in_lang_prefix_by_levels({{'a'}, {'b'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		// The rejecting answers are the ones that have to exhaust the whole search space with the cycle in it.
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {'d'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{}, {}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'a'}, {'b'}, {'d'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		// Going around the cycle up to state 2 reads nothing, so 'c' alone is read on the last level.
		CHECK(nft.is_in_lang_prefix_by_levels({{'a'}, {'d'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));

		// The automaton has no jump transitions, so every jump mode must give the same answers.
		for (const std::vector<Word>& level_words : std::vector<std::vector<Word>>{
				 {{'a'}, {'b'}, {'c'}}, {{'a'}, {'b'}, {'d'}}, {{'a'}, {'d'}, {'c'}}, {{'a'}, {'b'}, {}}, {{}, {}, {}}
			 }) {
			for (const bool match_prefix : {false, true}) {
				CHECK(
					nft.is_in_lang_by_levels(level_words, match_prefix, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES) ==
					nft.is_in_lang_by_levels(level_words, match_prefix, JumpMode::AppendDontCares, HAS_EPSILON_CYCLES)
				);
			}
		}
	}

	SECTION("epsilon self-loop") {
		constexpr bool HAS_EPSILON_CYCLES{true};
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.delta.add(0, EPSILON, 0); // The shortest cycle there is, and it reads nothing.
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);

		CHECK(nft.is_in_lang_by_levels({{'a'}, {'b'}, {'c'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{'a'}, {'b'}, {'d'}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_by_levels({{}, {}, {}}, false, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
		CHECK(not nft.is_in_lang_prefix_by_levels({{'d'}, {'b'}, {'c'}}, JumpMode::RepeatSymbol, HAS_EPSILON_CYCLES));
	}

	SECTION("ambiguous symbol-cycle membership") {
		nft = Nft::with_levels(2);
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 1);
		nft.initial.insert(0);
		nft.final.insert(0);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'a', 0);
		nft.delta.add(2, 'a', 0);

		// Each round of a's can take either branch, so an unbounded search expands 2^64 configurations
		// before it rejects the word. The expansion bound must fall back before then.
		std::vector<Word> rejecting_word(2, Word(64, 'a'));
		rejecting_word[0].push_back('b');
		rejecting_word[1].push_back('b');
		for (const bool match_prefix : {false, true}) {
			// The initial state is final, so the empty prefix is accepted.
			const bool expected{match_prefix};
			CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, JumpMode::AppendDontCares, true) == expected);
			for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump}) {
				CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, mode, false) == expected);
				CHECK(nft.is_in_lang_by_levels(rejecting_word, match_prefix, mode, true) == expected);
			}
		}
		// A DONT_CARE input matches ordinary symbol transitions too, including these two all-'a' branches.
		for (Word& word : rejecting_word) { word.back() = DONT_CARE; }
		CHECK(nft.is_in_lang_by_levels(rejecting_word));
		for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump}) {
			CHECK(nft.is_in_lang_by_levels(rejecting_word, false, mode, false));
		}
	}
}

TEST_CASE("mata::nft::Nft::read_word[_by_levels]()") {
	Nft nft{Nft::with_levels(3)};

	SECTION("empty automaton") {
		CHECK(nft.read_word(Word{}).empty());
		CHECK(nft.read_word(Word{'a', 'b', 'c'}).empty());
		CHECK(nft.read_word_by_levels({{'a'}, {'a'}, {'a'}}).empty());
		CHECK_THROWS_AS(nft.read_word_by_levels({{'a'}}), std::invalid_argument);
	}

	SECTION("simple automaton") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.add_state_with_level(4, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.final.insert(4);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(1, 'e', 4);
		nft.delta.add(3, 'a', 1); // Single-level-step loop back for a second round (no jump, no epsilon).

		CHECK(nft.read_word(Word{'a', 'b', 'c'}) == StateSet{3});
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'c'}}) == StateSet{3});
		CHECK(nft.read_word(Word{'a', 'b', 'd'}).empty());
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'d'}}).empty());
		// The jump transition 1 -e-> 4 spans levels 1 and 2 (target is level 0), repeating 'e' on both
		// (JumpMode::RepeatSymbol), so the word on level 2 must also supply a matching 'e'. This forces the fast
		// (single-step) path to abort mid-search and fall back to the general post()-based algorithm.
		CHECK(nft.read_word_by_levels({{'a'}, {'e'}, {'e'}}) == StateSet{4});
		CHECK(nft.read_word_by_levels({{'a'}, {'e'}, {}}).empty());

		// Looping back through the single-level-step chain 3 -a-> 1 and reading a second round.
		CHECK(nft.read_word(Word{'a', 'b', 'c', 'a', 'b', 'c'}) == StateSet{3});
		CHECK(nft.read_word_by_levels({{'a', 'a'}, {'b', 'b'}, {'c', 'c'}}) == StateSet{3});

		CHECK_THROWS_AS(nft.read_word(Word{'a', 'b'}), std::invalid_argument); // Not a multiple of num_of_levels.
		CHECK_THROWS_AS(nft.read_word_by_levels({{'a'}, {'b'}}), std::invalid_argument);
	}

	SECTION("epsilon transition out of the final reached state") {
		// The general post()-based algorithm epsilon-closes past a fully-consumed zero-level state by default
		// (epsilon_closure_after). This exercises that the fast (single-step) path correctly detects it cannot do
		// this itself and falls back, instead of returning a result that is silently missing state 4.
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 1);
		nft.add_state_with_level(2, 2);
		nft.add_state_with_level(3, 0);
		nft.add_state_with_level(4, 0);
		nft.initial.insert(0);
		nft.final.insert(3);
		nft.final.insert(4);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'b', 2);
		nft.delta.add(2, 'c', 3);
		nft.delta.add(3, EPSILON, 4);

		CHECK(nft.read_word(Word{'a', 'b', 'c'}) == StateSet{3, 4});
		CHECK(nft.read_word_by_levels({{'a'}, {'b'}, {'c'}}) == StateSet{3, 4});
	}

	SECTION("epsilon transition out of an initial state, empty word") {
		nft.add_state_with_level(0, 0);
		nft.add_state_with_level(1, 0);
		nft.initial.insert(0);
		nft.final.insert(1);
		nft.delta.add(0, EPSILON, 1);

		CHECK(nft.read_word(Word{}) == StateSet{0, 1});
		CHECK(nft.read_word_by_levels({{}, {}, {}}) == StateSet{0, 1});
	}

	SECTION("large frontiers around the deduplication cutoff match post()") {
		for (const State num_targets : {State{31}, State{32}, State{33}}) {
			Nft large{Nft::with_levels(1, num_targets + 2, {0, 1})};
			for (const State source : {State{0}, State{1}}) {
				for (State target{2}; target < num_targets + 2; ++target) { large.delta.add(source, 'a', target); }
			}
			INFO("targets per source " << num_targets);
			CHECK(
				large.read_word_by_levels({{'a'}}) ==
				large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
			);
		}
	}

	SECTION("strictly increasing large frontiers match post()") {
		constexpr State num_targets{40};
		Nft large{Nft::with_levels(1, num_targets + 1, {0})};
		for (State target{1}; target <= num_targets; ++target) { large.delta.add(0, 'a', target); }
		CHECK(
			large.read_word_by_levels({{'a'}}) == large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
		);
	}

	SECTION("large DONT_CARE frontiers match post()") {
		constexpr State num_targets{40};
		Nft large{Nft::with_levels(1, num_targets + 2, {0, 1})};
		for (const State source : {State{0}, State{1}}) {
			for (State target{2}; target < num_targets + 2; ++target) {
				large.delta.add(source, 'a', target);
				large.delta.add(source, 'b', target);
			}
		}
		large.delta.add(0, DONT_CARE, 2);
		CHECK(
			large.read_word_by_levels({{DONT_CARE}}) ==
			large.post(StateSet{large.initial.begin(), large.initial.end()}, DONT_CARE)
		);
	}

	SECTION("sparse large frontiers match post()") {
		constexpr State num_targets{32};
		constexpr State target_stride{256};
		Nft large{Nft::with_levels(1, 2 + num_targets * target_stride, {0, 1})};
		for (const State source : {State{0}, State{1}}) {
			for (State i{0}; i < num_targets; ++i) { large.delta.add(source, 'a', 2 + i * target_stride); }
		}
		CHECK(
			large.read_word_by_levels({{'a'}}) == large.post(StateSet{large.initial.begin(), large.initial.end()}, 'a')
		);
	}
}

TEST_CASE("ISSUE #613 - mata::nft::nft::is_in_lang()") {
	SECTION("DONT_CARE jump") {
		Nft nft{builder::create_sigma_star_nft(2)};
		CHECK(nft.is_in_lang({'a', 'b'}));
		CHECK(nft.is_in_lang({'a', 'a'}));
		CHECK(nft.is_in_lang({'b', 'a'}));

		Nft nft3{builder::create_sigma_star_nft(3)};
		CHECK(nft3.is_in_lang({'a', 'b', 'c'}));
	}

	SECTION("DONT_CARE in the word") {
		Nft nft{Nft::with_levels({2, {0}}, 1, {0}, {0})};
		nft.delta.add(0, 'x', 0);

		CHECK(nft.is_in_lang({'x', 'x'}));
		CHECK(nft.is_in_lang({DONT_CARE, 'x'}));
		CHECK(nft.is_in_lang({'x', DONT_CARE}));
		CHECK(!nft.is_in_lang({DONT_CARE, 'b'}));
		CHECK(!nft.is_in_lang({'b', DONT_CARE}));
	}
}

#if MATA_HAS_GENERATOR_SUPPORT
TEST_CASE("mata::nft::Nft::get_words()") {
	Nft nft{Nft::with_levels(3)};
	std::set<Word> words_expected{};

	const auto words_lazy_to_set = [&](size_t max_length) {
		std::set<Word> result;
		for (Word&& word : nft.get_words_lazy(max_length)) { result.insert(std::move(word)); }
		return result;
	};

	const auto CHECK_SHARED = [&]() {
		if (words_expected.empty()) {
			CHECK(nft.get_words().empty());
			CHECK(nft.get_words(0).empty());
			CHECK(nft.get_words(5).empty());
			CHECK(words_lazy_to_set(std::numeric_limits<size_t>::max()).empty());
			CHECK(words_lazy_to_set(0).empty());
			CHECK(words_lazy_to_set(5).empty());
			return;
		}

		const size_t word_length_max = std::ranges::max_element(words_expected, [](const Word& a, const Word& b) {
										   return a.size() < b.size();
									   })->size();
		const auto words_result{nft.get_words(word_length_max)};
		CHECK(words_result.size() == words_expected.size());
		for (const Word& word : words_expected) { CHECK(words_result.contains(word)); }

		// get_words_lazy() must agree with get_words() exactly, just yielded one word at a time.
		CHECK(words_lazy_to_set(word_length_max) == words_result);
	};

	SECTION("empty") {
		CHECK(nft.get_words().empty());
		CHECK(nft.get_words(0).empty());
		CHECK(nft.get_words(5).empty());
		CHECK(words_lazy_to_set(std::numeric_limits<size_t>::max()).empty());
		CHECK(words_lazy_to_set(0).empty());
		CHECK(words_lazy_to_set(5).empty());
	}

	SECTION("empty word") {
		nft = Nft{1, {0}, {0}};
		words_expected = {{}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - two final") {
		nft = Nft{7, {0}, {3, 6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(2, 3, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(2, 4, 3);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}, {0, 1, 3, 0, 1, 2}, {0, 1, 4, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths with epsilons") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 3, 6);
		nft.delta.add(5, EPSILON, 6);

		words_expected = {
			{0, 1, EPSILON, 0, 1, EPSILON},
			{0, 1, 2, 0, 1, EPSILON},
			{0, 1, EPSILON, 0, 1, 3},
			{0, 1, 2, 0, 1, 3},
		};
		CHECK_SHARED();
	}

	SECTION("Loop") {
		nft = Nft{4, {0}, {3}, {3, {0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 1);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}, {0, 1, 2, 0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("Jumps") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 6);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 4, 6);

		words_expected = {
			{0, EPSILON, EPSILON, 3, 3, 3}, {0, 1, 2, 3, 3, 3}, {0, EPSILON, EPSILON, 0, 1, 4}, {0, 1, 2, 0, 1, 4}
		};
		CHECK_SHARED();
	}
}

TEST_CASE("mata::nft::Nft::get_words_lazy() orders full and split jumps by spelled length") {
	Nft nft{5, {0}, {3}, {4, {0, 2, 0, 0, 0}}};
	nft.delta.add(0, 'b', 3);
	nft.delta.add(0, 'c', 1);
	nft.delta.add(1, EPSILON, 3);
	nft.delta.add(0, 'a', 2);
	nft.delta.add(2, 'd', 3);
	nft.delta.add(0, 'x', 4);
	nft.delta.add(4, 'x', 4);

	for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		const auto fill = [mode](Symbol symbol) { return mode == JumpMode::RepeatSymbol ? symbol : DONT_CARE; };
		const std::vector<Word> expected{
			{'b', fill('b'), fill('b'), fill('b')},
			{'c', fill('c'), EPSILON, EPSILON},
			{'a', fill('a'), fill('a'), fill('a'), 'd', fill('d'), fill('d'), fill('d')}
		};
		std::vector<Word> lazy;
		for (Word&& word : nft.get_words_lazy(2, mode)) { lazy.push_back(std::move(word)); }
		CHECK(lazy == expected);
		CHECK(nft.get_words(2, mode) == std::set<Word>{expected.begin(), expected.end()});
		CHECK(nft.get_words(1, mode) == std::set<Word>{expected.front()});
	}
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - infinite language stays lazy") {
	// A single self-loop accepts an infinite language (all-zero words of every length). get_words() would never
	//  return on this automaton with its default (unbounded) max_length; get_words_lazy() must still let the caller
	//  stop after a handful of words.
	Nft nft{1, {0}, {0}, {1, {0}}};
	nft.delta.add(0, 0, 0);

	std::vector<Word> first_words;
	for (Word&& word : nft.get_words_lazy()) {
		first_words.push_back(std::move(word));
		if (first_words.size() == 5) { break; }
	}

	CHECK(first_words == std::vector<Word>{{}, {0}, {0, 0}, {0, 0, 0}, {0, 0, 0, 0}});
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - stays lazy in memory on a wide language") {
	// A chain of k + 1 states over one level, both 'a' and 'b' from every state to the next, only the last state
	//  final: the language is every word of length k, 2^k of them. The first word must be yielded after a bounded
	//  amount of work and memory: the search may not build a whole depth (or the whole language) first.
	constexpr size_t k{40};
	Nft nft{k + 1, {0}, {k}, Levels{1, std::vector<Level>(k + 1, 0)}};
	for (State s{0}; s < k; ++s) {
		nft.delta.add(s, 'a', s + 1);
		nft.delta.add(s, 'b', s + 1);
	}

	Word word_expected(k, 'a');
	auto generator{nft.get_words_lazy(k)};
	auto it{generator.begin()};
	REQUIRE(it != generator.end());
	CHECK(*it == word_expected);

	// Destructing a partially consumed generator must not walk the rest of the language either.
}

TEST_CASE("mata::nft::Nft::get_words_lazy() on a temporary transducer") {
	const auto words{[] {
		Nft nft{Nft::with_levels(2, 3)};
		nft.levels.set(1, 1);
		nft.initial.insert(0);
		nft.final.insert(2);
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'b', 1);
		nft.delta.add(1, 'c', 2);
		return std::move(nft).get_words_lazy();
	}};

	std::vector<Word> yielded{};
	for (Word&& word : words()) { yielded.push_back(std::move(word)); }
	CHECK(yielded == std::vector<Word>{{'a', 'c'}, {'b', 'c'}});
}

TEST_CASE("mata::nft::Nft::get_words() rejects jumps without a jump mode") {
	Nft nft{Nft::with_levels(2, 2)};
	nft.initial.insert(0);
	nft.final.insert(0);
	CHECK(nft.get_words(1, JumpMode::NoJump) == std::set<Word>{{}});

	nft.delta.add(0, 'a', 0);
	CHECK(nft.get_words(1) == std::set<Word>{{}, {'a', 'a'}});
	CHECK(nft.get_words(0, JumpMode::NoJump) == std::set<Word>{{}});
	CHECK_THROWS_AS(nft.get_words(1, JumpMode::NoJump), std::runtime_error);
}

TEST_CASE("mata::nft::Nft words of the levels and words of symbols in turns") {
	const Nft pairs{Nft::with_levels(2)};
	const Word interleaved{'a', 'c', 'b', 'd'};
	const std::vector<Word> level_words{{'a', 'b'}, {'c', 'd'}};
	CHECK(pairs.mk_word_from_level_word(level_words) == interleaved);
	CHECK(pairs.mk_level_word_from_word(interleaved) == level_words);

	SECTION("shorter words continue with EPSILON") {
		const Nft triples{Nft::with_levels(3)};
		CHECK(
			triples.mk_word_from_level_word({{'a'}, {}, {'b', 'c'}}) == Word{'a', EPSILON, 'b', EPSILON, EPSILON, 'c'}
		);
		CHECK(triples.mk_word_from_level_word({{}, {}, {}}).empty());
	}

	SECTION("the transducer that relates the words accepts the word") {
		Nft nft{Nft::with_levels(2)};
		nft.initial.insert(nft.add_state());
		nft.final.insert(nft.insert_word_by_levels(0, level_words));
		CHECK(nft.is_in_lang_by_levels(level_words));
		CHECK(nft.is_in_lang(nft.mk_word_from_level_word(level_words)));
	}

	SECTION("one word for each level") {
		CHECK_THROWS_AS(pairs.mk_word_from_level_word({{'a'}}), std::invalid_argument);
		CHECK_THROWS_AS(pairs.mk_level_word_from_word({'a', 'b', 'c'}), std::invalid_argument);
	}
}

TEST_CASE("mata::nft::Nft::get_words_lazy() - infinite branches do not starve other words") {
	constexpr Symbol a{0}, b{1}, c{2};

	SECTION("a branch that cannot be accepted") {
		// The loop on state 1 is never accepted; the only word, b, must come out, and the generator must end.
		Nft nft{3, {0, 1}, {2}, Levels{1, std::vector<Level>(3, 0)}};
		nft.delta.add(0, b, 2);
		nft.delta.add(1, a, 1);

		std::vector<Word> words;
		for (Word&& word : nft.get_words_lazy()) { words.push_back(std::move(word)); }
		CHECK(words == std::vector<Word>{{b}});
	}

	SECTION("an infinite branch that can be accepted") {
		// Every branch reaches a final state, but a, aa, aaa, ... are never accepted themselves; b must still come
		//  out before the infinite language a*c is explored.
		Nft nft{3, {0, 1}, {2}, Levels{1, std::vector<Level>(3, 0)}};
		nft.delta.add(0, b, 2);
		nft.delta.add(1, a, 1);
		nft.delta.add(1, c, 2);

		std::vector<Word> first_words;
		for (Word&& word : nft.get_words_lazy()) {
			first_words.push_back(std::move(word));
			if (first_words.size() == 4) { break; }
		}
		CHECK(first_words == std::vector<Word>{{b}, {c}, {a, c}, {a, a, c}});
	}
}

#else
TEST_CASE("mata::nft::Nft::get_words()") {
	Nft nft{Nft::with_levels(3)};
	std::set<Word> words_expected{};

	const auto CHECK_SHARED = [&]() {
		if (words_expected.empty()) {
			CHECK(nft.get_words().empty());
			CHECK(nft.get_words(0).empty());
			CHECK(nft.get_words(5).empty());
			return;
		}

		const size_t word_length_max = std::ranges::max_element(words_expected, [](const Word& a, const Word& b) {
										   return a.size() < b.size();
									   })->size();
		const auto words_result{nft.get_words(word_length_max)};
		CHECK(words_result.size() == words_expected.size());
		for (const Word& word : words_expected) { CHECK(words_result.contains(word)); }
	};

	SECTION("empty") {
		CHECK(nft.get_words().empty());
		CHECK(nft.get_words(0).empty());
		CHECK(nft.get_words(5).empty());
	}

	SECTION("empty word") {
		nft = Nft{1, {0}, {0}};
		words_expected = {{}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - two final") {
		nft = Nft{7, {0}, {3, 6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(2, 3, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(2, 4, 3);
		nft.delta.add(5, 2, 6);

		words_expected = {{0, 1, 2, 0, 1, 2}, {0, 1, 3, 0, 1, 2}, {0, 1, 4, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("noodle - one final with multiple paths with epsilons") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 3, 6);
		nft.delta.add(5, EPSILON, 6);

		words_expected = {
			{0, 1, EPSILON, 0, 1, EPSILON},
			{0, 1, 2, 0, 1, EPSILON},
			{0, 1, EPSILON, 0, 1, 3},
			{0, 1, 2, 0, 1, 3},
		};
		CHECK_SHARED();
	}

	SECTION("Loop") {
		nft = Nft{4, {0}, {3}, {3, {0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 0, 1);

		words_expected = {{0, 1, 2}, {0, 1, 2, 0, 1, 2}, {0, 1, 2, 0, 1, 2, 0, 1, 2}};
		CHECK_SHARED();
	}

	SECTION("Jumps") {
		nft = Nft{7, {0}, {6}, {3, {0, 1, 2, 0, 1, 2, 0}}};
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, EPSILON, 3);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 6);
		nft.delta.add(3, 0, 4);
		nft.delta.add(4, 1, 5);
		nft.delta.add(5, 4, 6);

		words_expected = {
			{0, EPSILON, EPSILON, 3, 3, 3}, {0, 1, 2, 3, 3, 3}, {0, EPSILON, EPSILON, 0, 1, 4}, {0, 1, 2, 0, 1, 4}
		};
		CHECK_SHARED();
	}
}

#endif // MATA_HAS_GENERATOR_SUPPORT

TEST_CASE("mata::nft::Nft::get_words() - diamond chain") {
	// The NFT counterpart of the NFA diamond chain: k diamonds, each spelling 'a' on level 0 and 'b' on level 1
	//  through one of two middle states. The language is the single word (ab)^k, reached by 2^k accepting paths.
	constexpr size_t k{40};
	std::vector<Level> levels(3 * k + 1, 0);
	for (size_t i{0}; i < k; ++i) {
		levels[3 * i + 1] = 1;
		levels[3 * i + 2] = 1;
	}
	Nft nft{3 * k + 1, {0}, {3 * k}, Levels{2, levels}};
	for (State i{0}; i < k; ++i) {
		nft.delta.add(3 * i, 'a', 3 * i + 1);
		nft.delta.add(3 * i, 'a', 3 * i + 2);
		nft.delta.add(3 * i + 1, 'b', 3 * (i + 1));
		nft.delta.add(3 * i + 2, 'b', 3 * (i + 1));
	}

	Word word_expected;
	for (size_t i{0}; i < k; ++i) {
		word_expected.push_back('a');
		word_expected.push_back('b');
	}
	const std::set<Word> words_expected{word_expected};

	CHECK(nft.get_words(2 * k) == words_expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<Word> words_lazy;
	for (Word&& word : nft.get_words_lazy(2 * k)) { words_lazy.insert(std::move(word)); }
	CHECK(words_lazy == words_expected);
#endif // MATA_HAS_GENERATOR_SUPPORT
}

TEST_CASE("mata::nft::Nft::get_words() - diamond chain split by jumps") {
	// k diamonds over three levels, each spelling "aaa" in two transitions: either 'a' to level 1 and a jump over
	//  level 2 back to level 0, or a jump over level 1 to level 2 and 'a' back to level 0. With repeated jump
	//  symbols, the language is the single word a^(3k), split differently by each of the 2^k accepting paths.
	constexpr size_t k{40};
	std::vector<Level> levels(3 * k + 1, 0);
	for (size_t i{0}; i < k; ++i) {
		levels[3 * i + 1] = 1;
		levels[3 * i + 2] = 2;
	}
	Nft nft{3 * k + 1, {0}, {3 * k}, Levels{3, levels}};
	for (State i{0}; i < k; ++i) {
		nft.delta.add(3 * i, 'a', 3 * i + 1);
		nft.delta.add(3 * i + 1, 'a', 3 * (i + 1));
		nft.delta.add(3 * i, 'a', 3 * i + 2);
		nft.delta.add(3 * i + 2, 'a', 3 * (i + 1));
	}
	const std::set<Word> words_expected{Word(3 * k, 'a')};

	CHECK(nft.get_words(2 * k, JumpMode::RepeatSymbol) == words_expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<Word> words_lazy;
	for (Word&& word : nft.get_words_lazy(2 * k, JumpMode::RepeatSymbol)) { words_lazy.insert(std::move(word)); }
	CHECK(words_lazy == words_expected);
#endif // MATA_HAS_GENERATOR_SUPPORT
}

TEST_CASE("mata::nft::Nft::insert_word()") {
	Delta delta;
	delta.add(0, 0, 1);
	delta.add(0, 4, 0);
	delta.add(1, 1, 2);
	delta.add(1, 5, 1);
	delta.add(2, 2, 3);
	delta.add(2, 6, 2);
	delta.add(3, 3, 4);
	delta.add(3, 7, 3);

	Nft nft, expected;

	SECTION("Insert 'a'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0}}, 3, {0}, {2});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("Insert 'ab'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a', 'b'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, 4, {0}, {3});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("Insert 'abcd'") {
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1, 2, 0}}, delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("self-loop, levels.num_of_levels == 3") {
			nft = Nft::with_levels({3, {0, 0, 0, 0, 0}}, delta, {0}, {4});
			State new_tgt = nft.insert_word(3, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nft::with_levels({3, {0, 0, 0, 0, 0, 1, 2, 0}}, delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("tgt is not specified") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0}, {});
			State new_tgt = nft.insert_word(1, {'a', 'b', 'c', 'd'});
			nft.final.insert(new_tgt);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0, 0, 0}}, 6, {0}, {5});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'd', 5);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("add_transition_by_levels()") {
		// States 0, 1, 2 are the level-0 anchors declared upfront; insert_word() between two states with
		//  different levels throws, so the target states cannot be inner states of a previous word.
		nft = Nft::with_levels({3, {0, 0, 0}}, 3);
		nft.add_transition_by_levels(0, {'a', 'b', 'c'}, 1);
		nft.add_transition_by_levels(1, {'d', 'e', 'f'}, 2);

		expected = Nft::with_levels({3, {0, 0, 0, 1, 2, 1, 2}}, {});
		expected.delta.add(0, 'a', 3);
		expected.delta.add(3, 'b', 4);
		expected.delta.add(4, 'c', 1);
		expected.delta.add(1, 'd', 5);
		expected.delta.add(5, 'e', 6);
		expected.delta.add(6, 'f', 2);

		CHECK(are_equivalent(nft, expected));
	}
}

TEST_CASE("mata::nft::Nft::insert_identity()") {
	Nft nft, expected;
	SECTION("Creating an identity on two states (both initial and final) with empty delta.") {
		Delta delta{};
		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a');
			nft.insert_identity(1, 'b');

			expected = Nft::with_levels({1, {0, 0}}, 2, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 0);
			expected.delta.add(1, 'b', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 2") {
			nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a');
			nft.insert_identity(1, 'b');

			expected = Nft::with_levels({2, {0, 0, 1, 1}}, 4, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'a', 0);
			expected.delta.add(1, 'b', 3);
			expected.delta.add(3, 'b', 1);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 4") {
			nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
			nft.insert_identity(0, 'a', JumpMode::AppendDontCares);
			nft.insert_identity(1, 'b', JumpMode::AppendDontCares);

			expected = Nft::with_levels({4, {0, 0, 1, 1, 2, 2, 3, 3}}, 8, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'a', 4);
			expected.delta.add(4, 'a', 6);
			expected.delta.add(6, 'a', 0);
			expected.delta.add(1, 'b', 3);
			expected.delta.add(3, 'b', 5);
			expected.delta.add(5, 'b', 7);
			expected.delta.add(7, 'b', 1);

			CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("Creating an identity on a state with incoming and outcoming transitions.") {
		Delta delta{};
		delta.add(0, 'a', 1);
		delta.add(1, 'b', 2);

		SECTION("levels.num_of_levels == 1") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c', JumpMode::AppendDontCares);

				expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
			}

			SECTION("symbols cnt == 2") {
				nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd'});

				expected = Nft::with_levels({1, {0, 0, 0, 0}}, delta, {0}, {2});
				expected.insert_identity(1, 'c');
				expected.insert_identity(1, 'd');

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}
		}

		SECTION("levels.num_of_levels == 2") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c');

				expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 3);
				expected.delta.add(3, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}

			SECTION("symbols cnt == 2") {
				nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd'}, JumpMode::AppendDontCares);

				expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
				expected.insert_identity(1, 'c', JumpMode::AppendDontCares);
				expected.insert_identity(1, 'd', JumpMode::AppendDontCares);

				CHECK(are_equivalent(nft, expected, JumpMode::AppendDontCares));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("symbols cnt == 1") {
				nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, 'c');

				expected = Nft::with_levels({4, {0, 0, 0, 1, 2, 3}}, delta, {0}, {2});
				expected.delta.add(1, 'c', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'c', 5);
				expected.delta.add(5, 'c', 1);

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}

			SECTION("symbols cnt == 4") {
				nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				nft.insert_identity(1, {'c', 'd', 'e', 'f'});

				expected = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
				expected.insert_identity(1, 'c');
				expected.insert_identity(1, 'd');
				expected.insert_identity(1, 'e');
				expected.insert_identity(1, 'f');

				CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
			}
		}
	}

	SECTION("Creating an identity on a state with only incoming transitions.") {
		Delta delta{};
		delta.add(0, 'a', 1);
		delta.add(1, 'b', 2);

		SECTION("levels.num_of_levels == 1") {
			nft = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 2") {
			nft = Nft::with_levels({2, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({2, {0, 0, 0, 1}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 3);
			expected.delta.add(3, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}

		SECTION("levels.num_of_levels == 4") {
			nft = Nft::with_levels({4, {0, 0, 0}}, delta, {0}, {2});
			nft.insert_identity(2, 'c');

			expected = Nft::with_levels({4, {0, 0, 0, 1, 2, 3}}, delta, {0}, {2});
			expected.delta.add(2, 'c', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'c', 5);
			expected.delta.add(5, 'c', 2);

			CHECK(are_equivalent(nft, expected, JumpMode::RepeatSymbol));
		}
	}
}

TEST_CASE("mata::nft::Nft::insert_identity() honours the jump mode - issue #791") {
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
		for (const size_t num_of_levels : {size_t{1}, size_t{2}, size_t{3}, size_t{4}}) {
			CAPTURE(static_cast<int>(jump_mode), num_of_levels);
			Nft nft{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
			nft.insert_identity(0, {'a', 'b'}, jump_mode);

			// The explicit word loop through fresh inner states, one transition per level.
			Nft word_loop{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
			word_loop.insert_word(0, Word(num_of_levels, 'a'), 0);
			word_loop.insert_word(0, Word(num_of_levels, 'b'), 0);
			CHECK(are_equivalent(nft, word_loop, jump_mode));

			if (jump_mode == JumpMode::RepeatSymbol || num_of_levels == 1) {
				// One full-span self-loop per symbol.
				CHECK(nft.num_of_states() == 1);
				CHECK(nft.delta.num_of_transitions() == 2);
				CHECK(nft.contains_jump_transitions() == (num_of_levels > 1));
			} else {
				CHECK(nft.num_of_states() == 1 + 2 * (num_of_levels - 1));
				CHECK(nft.delta.num_of_transitions() == 2 * num_of_levels);
				CHECK(!nft.contains_jump_transitions());
			}

			for (const Word& word : {Word{}, Word{'a'}, Word{'b', 'a'}, Word{'a', 'a', 'b'}}) {
				CHECK(nft.is_in_lang_by_levels(std::vector<Word>(num_of_levels, word), false, jump_mode));
			}
			// Each level must read the same word: no DONT_CARE padding, no shifted or shortened copy.
			if (num_of_levels > 1) {
				for (const auto& [first, rest] : std::vector<std::pair<Word, Word>>{
						 {{'a'}, {'b'}}, {{'a', 'b'}, {'b', 'a'}}, {{'a'}, {'a', 'a'}}, {{'a'}, {}}, {{'c'}, {'c'}}
					 }) {
					std::vector<Word> level_words(num_of_levels, rest);
					level_words[0] = first;
					CHECK(!nft.is_in_lang_by_levels(level_words, false, jump_mode));
				}
			}
		}
	}

	SECTION("A state on a nonzero level gets the explicit loop in every mode") {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares, JumpMode::NoJump}) {
			CAPTURE(static_cast<int>(jump_mode));
			Nft nft{Nft::with_levels({2, {0, 1}}, 2, {0}, {0})};
			nft.delta.add(0, 'x', 1);
			nft.delta.add(1, 'y', 0);
			nft.insert_identity(1, 'c', jump_mode);
			CHECK(!nft.contains_jump_transitions());
			CHECK(nft.is_in_lang_by_levels({{'x', 'c'}, {'c', 'y'}}, false, jump_mode));
			CHECK(!nft.is_in_lang_by_levels({{'x', 'c'}, {'y'}}, false, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::Nft::insert_word_by_levels()") {
	Nft nft, expected;

	SECTION("Inserting a word between two states (both initial and final) with empty delta.") {
		Delta delta{};

		SECTION("levels.num_of_levels == 1 && word_part.size() == 1") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 1 && word_part.size() == 2") {
			nft = Nft::with_levels({1, {0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'b', 1);

			CHECK(are_equivalent(nft, expected));
		}

		SECTION("levels.num_of_levels == 1 && word_part.size() == 4") {
			nft = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0, 1}, {0, 1});
			State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}}, 1);
			CHECK(new_tgt == 1);

			expected = Nft::with_levels({1, {0, 0, 0, 0, 0}}, delta, {0, 1}, {0, 1});
			expected.delta.add(0, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'd', 1);

			CHECK(are_equivalent(nft, expected));
		}
	}

	SECTION("The source sate and target state are in delta.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);
		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 1);
				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'd', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'f', 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, 'g', 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, 'h', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}, {'c'}, {'d'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'd', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}, {'e', 'f'}, {'g', 'h'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'e', 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, 'f', 8);
				expected.delta.add(8, 'h', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(
					0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}, 1
				);
				CHECK(new_tgt == 1);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, 'c', 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, 'd', 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("The target state is not specified.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);

		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0}}, delta, {0, 1}, {3});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0}}, delta, {0, 1}, {5});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'd', 5);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1, 0}}, delta, {0, 1}, {9});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, 'f', 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, 'g', 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, 'h', 9);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'b'}, {'c'}, {'d'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0}}, delta, {0, 1}, {5});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'b', 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, 'd', 5);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c', 'd'}, {'e', 'f'}, {'g', 'h'}});
				nft.final.insert(new_tgt);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {9});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'e', 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, 'f', 8);
				expected.delta.add(8, 'h', 9);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt = nft.insert_word_by_levels(
					0, {{'a', 'b', 'c', 'd'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}
				);
				nft.final.insert(new_tgt);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {17});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, 'c', 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, 'd', 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 17);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("The lengths of word pats dont have the same length.") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {});
				State new_tgt =
					nft.insert_word_by_levels(0, {{'a', 'b'}, {'e', 'f', 'g', 'h'}, {'i', 'j', 'k', 'l'}, {}});
				nft.final.insert(new_tgt);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0}}, delta, {0, 1}, {17});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, EPSILON, 5);
				expected.delta.add(5, 'b', 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, EPSILON, 9);
				expected.delta.add(9, EPSILON, 10);
				expected.delta.add(10, 'g', 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, EPSILON, 13);
				expected.delta.add(13, EPSILON, 14);
				expected.delta.add(14, 'h', 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, EPSILON, 17);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("The lengths of word parts dont have to match.") {
		Delta delta;
		delta.add(0, 'w', 0);
		delta.add(0, 'y', 1);
		delta.add(1, 'x', 1);
		delta.add(1, 'z', 0);

		SECTION("levels.num_of_levels == 2") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{}, {'b'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, EPSILON, 2);
				expected.delta.add(2, 'b', 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b'}, {'c'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({2, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a', 'b', 'c', 'd'}, {'e'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({2, {0, 0, 1, 0, 1, 0, 1, 0, 1}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'b', 4);
				expected.delta.add(4, EPSILON, 5);
				expected.delta.add(5, 'c', 6);
				expected.delta.add(6, EPSILON, 7);
				expected.delta.add(7, 'd', 8);
				expected.delta.add(8, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}
		}

		SECTION("levels.num_of_levels == 4") {
			SECTION("word_part.size() == 1") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {}, {'c'}, {}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, EPSILON, 3);
				expected.delta.add(3, 'c', 4);
				expected.delta.add(4, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 2") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt = nft.insert_word_by_levels(0, {{'a'}, {'c', 'd'}, {}, {'g'}}, 1);
				CHECK(new_tgt == 1);

				expected = Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, 'a', 2);
				expected.delta.add(2, 'c', 3);
				expected.delta.add(3, EPSILON, 4);
				expected.delta.add(4, 'g', 5);
				expected.delta.add(5, EPSILON, 6);
				expected.delta.add(6, 'd', 7);
				expected.delta.add(7, EPSILON, 8);
				expected.delta.add(8, EPSILON, 1);

				CHECK(are_equivalent(nft, expected));
			}

			SECTION("word_part.size() == 4") {
				nft = Nft::with_levels({4, {0, 0}}, delta, {0, 1}, {0, 1});
				State new_tgt =
					nft.insert_word_by_levels(0, {{}, {'e', 'f'}, {'i', 'j', 'k', 'l'}, {'m', 'n', 'o', 'p'}}, 1);
				CHECK(new_tgt == 1);

				expected =
					Nft::with_levels({4, {0, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3, 0, 1, 2, 3}}, delta, {0, 1}, {0, 1});
				expected.delta.add(0, EPSILON, 2);
				expected.delta.add(2, 'e', 3);
				expected.delta.add(3, 'i', 4);
				expected.delta.add(4, 'm', 5);
				expected.delta.add(5, EPSILON, 6);
				expected.delta.add(6, 'f', 7);
				expected.delta.add(7, 'j', 8);
				expected.delta.add(8, 'n', 9);
				expected.delta.add(9, EPSILON, 10);
				expected.delta.add(10, EPSILON, 11);
				expected.delta.add(11, 'k', 12);
				expected.delta.add(12, 'o', 13);
				expected.delta.add(13, EPSILON, 14);
				expected.delta.add(14, EPSILON, 15);
				expected.delta.add(15, 'l', 16);
				expected.delta.add(16, 'p', 1);

				CHECK(are_equivalent(nft, expected));
			}
		}
	}

	SECTION("begin insertion from levels != 0") {
		SECTION("from level 1") {
			nft = Nft{};
			nft.levels.num_of_levels = 3;
			const State state_lvl1{nft.add_state_with_level(1)};
			const State target{nft.insert_word_by_levels(state_lvl1, {{'a', 'b', 'c'}, {'d', 'e'}, {'f'}})};
			CHECK(nft.levels[target] == 1);
			expected = Nft{};
			expected.levels.num_of_levels = 3;
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'f', 4);
			expected.delta.add(4, 'b', 5);
			expected.delta.add(5, 'e', 6);
			expected.delta.add(6, EPSILON, 7);
			expected.delta.add(7, 'c', 8);
			expected.delta.add(8, EPSILON, 9);
			expected.delta.add(9, EPSILON, 10);
			expected.levels.set({0, 1, 2, 0, 1, 2, 0, 1, 2, 0, 1});
			CHECK(are_equivalent(nft, expected));
		}

		SECTION("from level 2") {
			nft = Nft{};
			nft.levels.num_of_levels = 3;
			const State state_lvl2{nft.add_state_with_level(2)};
			const State target{nft.insert_word_by_levels(state_lvl2, {{'a', 'b', 'c'}, {'d', 'e'}, {'f'}})};
			CHECK(nft.levels[target] == 2);
			expected = Nft{};
			expected.levels.num_of_levels = 3;
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'f', 4);
			expected.delta.add(4, 'b', 5);
			expected.delta.add(5, 'e', 6);
			expected.delta.add(6, EPSILON, 7);
			expected.delta.add(7, 'c', 8);
			expected.delta.add(8, EPSILON, 9);
			expected.delta.add(9, EPSILON, 10);
			expected.levels.set({0, 2, 0, 1, 2, 0, 1, 2, 0, 1, 2});
			CHECK(are_equivalent(nft, expected));
		}
	}
}

TEST_CASE("mata::nft::Nft::apply()") {
	SECTION("replace reluctant regex NFT") {
		Nfa nfa = nfa::builder::create_from_regex("da+b+ce");
		mata::EnumAlphabet alphabet{'a', 'b', 'c', 'd', 'e', 'f'};
		Nft nft{mata::applications::strings::replace::replace_reluctant_regex("a+b+c", {'f'}, &alphabet)};
		Nft nft_applied_nfa{nft.apply(nfa, 0, true, mata::nft::JumpMode::NoJump)};
		Nfa result{nft_applied_nfa.to_nfa_move()};
		result.remove_epsilon();
		result.trim();
		Nfa expected{};
		expected.initial.insert(0);
		expected.delta.add(0, 'd', 1);
		expected.delta.add(1, 'f', 2);
		expected.delta.add(2, 'e', 3);
		expected.final.insert(3);
		CHECK(nfa::are_equivalent(result, expected));
	}

	SECTION("replace reluctant literal NFT") {
		Nfa nfa = nfa::builder::create_from_regex("dabce");
		mata::EnumAlphabet alphabet{'a', 'b', 'c', 'd', 'e', 'f'};
		Nft nft{mata::applications::strings::replace::replace_reluctant_literal({'a', 'b', 'c'}, {'f'}, &alphabet)};
		Nft nft_applied_nfa{nft.apply(nfa, 0, true, JumpMode::NoJump)};
		Nfa result{nft_applied_nfa.to_nfa_move()};
		result.remove_epsilon();
		result.trim();
		Nfa expected{};
		expected.initial.insert(0);
		expected.delta.add(0, 'd', 1);
		expected.delta.add(1, 'f', 2);
		expected.delta.add(2, 'e', 3);
		expected.final.insert(3);
		CHECK(nfa::are_equivalent(result, expected));
	}

	SECTION("long literal image and preimage with silent rounds") {
		Nft nft{Nft::with_levels({2, {0, 0, 1, 1, 1, 0}}, 6, {0}, {1})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'b', 1);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(3, 'b', 5); // Matching but dead nondeterministic branch.
		nft.delta.add(1, EPSILON, 4);
		nft.delta.add(4, EPSILON, 1); // A cycle consuming neither tape.
		// Dead alternatives on the first round make this a large product without growing the expected image.
		for (size_t i{0}; i < 512; ++i) {
			const State dead{nft.add_state_with_level(1)};
			nft.delta.add(0, 'a', dead);
		}
		const mata::Word input(4'096, 'a'), output(4'096, 'b');
		const auto input_nfa{nfa::builder::create_single_word_nfa(input)};
		const auto output_nfa{nfa::builder::create_single_word_nfa(output)};
		for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::NoJump, JumpMode::AppendDontCares}) {
			CHECK(nfa::are_equivalent(nft.apply(input, 0, true, mode).to_nfa_move(), output_nfa));
			CHECK(nfa::are_equivalent(nft.apply(output, 1, true, mode).to_nfa_move(), input_nfa));
		}
		auto rejected{input};
		rejected.back() = 'c';
		CHECK(nft.apply(rejected).is_lang_empty());
	}

	SECTION("apply with 5 tapes") {
		Nfa nfa = nfa::builder::create_from_regex("(a|b)*");
		Nft nft{Nft::with_levels({5, {0, 0}}, 1, {0}, {0})};
		nft.insert_identity(0, 'a', JumpMode::NoJump);
		CHECK(nft.apply(nfa, 0, true, JumpMode::NoJump).levels.num_of_levels == 4);
		CHECK(nft.apply(nfa, 3, false, JumpMode::NoJump).levels.num_of_levels == 5);
	}
}
