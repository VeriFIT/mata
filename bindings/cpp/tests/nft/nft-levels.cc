/** @file
 * @brief Tests for levels of NFTs, their inversion and insertion.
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

TEST_CASE("mata::nft::Levels") {
	Levels levels{};

	SECTION("empty") { CHECK(levels.count(3) == 0); }

	SECTION("construction") {
		levels = Levels{1};
		CHECK(levels.num_of_levels == 1);
		CHECK(levels.empty());
	}

	SECTION("construction 2") {
		levels = Levels{1, 2};
		CHECK(levels.num_of_levels == 1);
		CHECK(levels.size() == 2);
		CHECK(std::ranges::all_of(levels, [](const Level level) { return level == DEFAULT_LEVEL; }));
	}

	SECTION("construction 3") {
		levels = Levels{3, {2}};
		CHECK(levels.num_of_levels == 3);
		CHECK(levels.size() == 1);
		CHECK(levels == std::vector<Level>{2});
		CHECK(levels != Levels{2});
	}

	SECTION("construction 4") {
		levels = {3, 2};
		CHECK(levels.num_of_levels == 4);
		CHECK(levels.size() == 2);
		CHECK(levels == std::vector<Level>{3, 2});
		CHECK(levels != Levels{3, {2}});
	}

	SECTION("existing") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		CHECK(levels.count(0) == 3);
		CHECK(levels.count(1) == 2);
		CHECK(levels.count(2) == 1);
		CHECK(levels.count(4) == 1);
	}

	SECTION("non-existing") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		CHECK(levels.count(3) == 0);
		CHECK(levels.count(5) == 0);
	}

	SECTION("mata::nft::Levels::get_levels_of()") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		StateSet states = {0, 2, 4, 5};
		std::vector<Level> expected_levels = {1, 1, 4, 2};
		CHECK(levels.get_levels_of(states) == expected_levels);
	}

	SECTION("mata::nft::Levels::get_minimal_next_level_of()") {
		levels = {1, 0, 1, 0, 4, 2, 0};
		StateSet states = {0, 1, 4, 5};
		CHECK(levels.get_minimal_next_level_of(states) == 1);
		states.erase(0);
		CHECK(levels.get_minimal_next_level_of(states) == 2);
		states.erase(5);
		CHECK(levels.get_minimal_next_level_of(states) == 4);
		states.erase(4);
		CHECK(levels.get_minimal_next_level_of(states) == 0);
	}

	SECTION("operator=(std::vector<Level>) and set(std::vector<Level>) behaviour") {
		levels = {1, 0, 1};
		levels.num_of_levels = 12;
		levels.set(std::vector<Level>{5, 6, 7});
		CHECK(levels.num_of_levels == 12);
		levels = std::vector<Level>{2, 2, 1};
		CHECK(levels.num_of_levels == 3);
		CHECK(levels == std::vector<Level>{2, 2, 1});
	}
}

TEST_CASE("mata::nft::Nft::invert_levels()") {
	SECTION("Simple 2 level tests") {
		SECTION("Linear") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels = {2, {0, 1, 0}};
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 1);
			aut.delta.add(1, 'c', 2);
			aut.delta.add(1, 'd', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'd', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(1, 'b', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Diamond") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(1, 'c', 3);
			aut.delta.add(2, 'd', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(4);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'd', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'b', 3);

			CHECK(aut_new.num_of_states() <= 4);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Branching") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'c', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(6);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.final.insert(5);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 1, 0, 0, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'c', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'a', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}
	}

	SECTION("jump_mode == RepeatSymbol") {
		SECTION("empty automaton") {
			Nft aut;
			Nft aut_new = invert_levels(aut);
			CHECK(aut_new.num_of_states() == 0);
			CHECK(are_equivalent(aut, aut_new));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("no transition only states") {
			Nft aut(3);
			aut.initial.insert(1);
			aut.final.insert(2);
			aut.levels = {2, {1, 0, 0}};
			Nft aut_new = invert_levels(aut);
			CHECK(aut_new.is_lang_empty());
			CHECK(aut_new.delta.num_of_transitions() == 0);
			CHECK(are_equivalent(aut, aut_new));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear - 2 levels") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 2);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear 2 - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(3, 'd', 4);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear + long jump - 3 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(4);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 2, 0});
			expected.delta.add(0, 'd', 3);
			expected.delta.add(0, 'c', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 3);

			CHECK(aut_new.num_of_states() <= 4);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Linear + long jump 2 - 4 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 1, 3, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 2);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 1, 3, 1, 0});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 4);
			expected.delta.add(0, 'c', 3);
			expected.delta.add(3, 'd', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Complex - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'd', 4);
			aut.delta.add(2, 'c', 1);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(3, 'g', 4);
			aut.delta.add(4, 'f', 3);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(9);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.final.insert(6);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 1, 1, 0, 1, 1});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'd', 8);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(2, 'g', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'c', 2);
			expected.delta.add(4, 'e', 6);
			expected.delta.add(5, 'c', 6);
			expected.delta.add(6, 'g', 7);
			expected.delta.add(7, 'f', 6);
			expected.delta.add(8, 'a', 6);

			CHECK(aut_new.num_of_states() <= 9);
			CHECK(aut_new.delta.num_of_transitions() <= 12);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}

		SECTION("Complex 2 - 3 levels") {
			Nft aut(6);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.final.insert(4);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0, 0, 2});
			aut.delta.add(0, 'a', 3);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(1, 'd', 2);
			aut.delta.add(1, 'f', 3);
			aut.delta.add(1, 'h', 4);
			aut.delta.add(1, 'i', 5);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(2, 'g', 4);
			aut.delta.add(5, 'j', 4);
			Nft aut_new = invert_levels(aut);

			Nft expected = Nft(13);
			expected.initial.insert(0);
			expected.final.insert(10);
			expected.final.insert(11);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 1, 2, 2, 2, 1, 2, 1, 2, 0, 0, 1});
			expected.delta.add(0, 'a', 10);
			expected.delta.add(0, 'e', 1);
			expected.delta.add(0, 'e', 2);
			expected.delta.add(0, 'f', 4);
			expected.delta.add(0, 'h', 5);
			expected.delta.add(0, 'g', 6);
			expected.delta.add(0, 'j', 8);
			expected.delta.add(0, 'g', 12);
			expected.delta.add(1, 'b', 10);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 10);
			expected.delta.add(4, 'c', 10);
			expected.delta.add(5, 'c', 11);
			expected.delta.add(6, 'd', 7);
			expected.delta.add(7, 'c', 11);
			expected.delta.add(8, 'i', 9);
			expected.delta.add(9, 'c', 11);
			expected.delta.add(12, 'b', 11);

			CHECK(aut_new.num_of_states() <= 13);
			CHECK(aut_new.delta.num_of_transitions() <= 18);
			CHECK(are_equivalent(aut_new, expected));
			CHECK(are_equivalent(invert_levels(aut_new), aut));
		}
	}

	SECTION("jump mode == AppendDontCares") {
		SECTION("empty automaton") {
			Nft aut;
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);
			CHECK(aut_new.num_of_states() == 0);
			CHECK(are_equivalent(aut, aut_new, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("no transition only states") {
			Nft aut(3);
			aut.initial.insert(1);
			aut.final.insert(2);
			aut.levels = {2, {1, 0, 0}};
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);
			CHECK(aut_new.is_lang_empty());
			CHECK(aut_new.delta.num_of_transitions() == 0);
			CHECK(are_equivalent(aut, aut_new, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear - 2 levels") {
			Nft aut(3);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.levels = {2, {0, 1, 0}};
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels = {2, {0, 1, 0}};
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 2);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear 2 - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(3, 'd', 4);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 0});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 4);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 4);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump - 4 levels, multiple symbols") {
			Nft aut(2);
			aut.initial.insert(0);
			aut.final.insert(1);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(0, 'b', 1);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(0, 'd', 1);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(3);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 3, 0});
			expected.delta.add(0, DONT_CARE, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(1, 'c', 2);
			expected.delta.add(1, 'd', 2);

			CHECK(aut_new.num_of_states() <= 3);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump - 3 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 3);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(5);
			expected.initial.insert(0);
			expected.final.insert(3);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 2, 0, 2});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, DONT_CARE, 4);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'a', 3);
			expected.delta.add(4, 'd', 3);

			CHECK(aut_new.num_of_states() <= 5);
			CHECK(aut_new.delta.num_of_transitions() <= 5);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Linear + long jump 2 - 4 levels") {
			Nft aut(4);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.levels.num_of_levels = 4;
			aut.levels.set({0, 1, 3, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(2, 'c', 3);
			aut.delta.add(0, 'd', 2);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(7);
			expected.initial.insert(0);
			expected.final.insert(4);
			expected.levels.num_of_levels = 4;
			expected.levels.set({0, 1, 2, 3, 0, 1, 3});
			expected.delta.add(0, 'c', 1);
			expected.delta.add(0, 'c', 5);
			expected.delta.add(1, DONT_CARE, 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'a', 4);
			expected.delta.add(5, DONT_CARE, 6);
			expected.delta.add(6, 'd', 4);

			CHECK(aut_new.num_of_states() <= 7);
			CHECK(aut_new.delta.num_of_transitions() <= 7);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Complex - 2 levels") {
			Nft aut(5);
			aut.initial.insert(0);
			aut.final.insert(2);
			aut.final.insert(4);
			aut.levels.num_of_levels = 2;
			aut.levels.set({0, 1, 0, 1, 0});
			aut.delta.add(0, 'a', 1);
			aut.delta.add(1, 'b', 2);
			aut.delta.add(1, 'd', 4);
			aut.delta.add(2, 'c', 1);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(3, 'g', 4);
			aut.delta.add(4, 'f', 3);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(9);
			expected.initial.insert(0);
			expected.final.insert(2);
			expected.final.insert(6);
			expected.levels.num_of_levels = 2;
			expected.levels.set({0, 1, 0, 1, 1, 1, 0, 1, 1});
			expected.delta.add(0, 'b', 1);
			expected.delta.add(0, 'd', 8);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(2, 'g', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'c', 2);
			expected.delta.add(4, 'e', 6);
			expected.delta.add(5, 'c', 6);
			expected.delta.add(6, 'g', 7);
			expected.delta.add(7, 'f', 6);
			expected.delta.add(8, 'a', 6);

			CHECK(aut_new.num_of_states() <= 9);
			CHECK(aut_new.delta.num_of_transitions() <= 12);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}

		SECTION("Complex 2 - 3 levels") {
			Nft aut(6);
			aut.initial.insert(0);
			aut.final.insert(3);
			aut.final.insert(4);
			aut.levels.num_of_levels = 3;
			aut.levels.set({0, 1, 2, 0, 0, 2});
			aut.delta.add(0, 'a', 3);
			aut.delta.add(0, 'b', 2);
			aut.delta.add(0, 'c', 1);
			aut.delta.add(1, 'd', 2);
			aut.delta.add(1, 'f', 3);
			aut.delta.add(1, 'h', 4);
			aut.delta.add(1, 'i', 5);
			aut.delta.add(2, 'e', 3);
			aut.delta.add(2, 'g', 4);
			aut.delta.add(5, 'j', 4);
			Nft aut_new = invert_levels(aut, JumpMode::AppendDontCares);

			Nft expected = Nft(18);
			expected.initial.insert(0);
			expected.final.insert(10);
			expected.final.insert(11);
			expected.levels.num_of_levels = 3;
			expected.levels.set({0, 1, 1, 2, 2, 2, 1, 2, 1, 2, 0, 0, 1, 2, 2, 1, 1, 2});
			expected.delta.add(0, 'e', 1);
			expected.delta.add(0, 'e', 2);
			expected.delta.add(0, 'g', 6);
			expected.delta.add(0, 'j', 8);
			expected.delta.add(0, 'g', 12);
			expected.delta.add(0, DONT_CARE, 13);
			expected.delta.add(0, DONT_CARE, 15);
			expected.delta.add(0, DONT_CARE, 16);
			expected.delta.add(1, DONT_CARE, 14);
			expected.delta.add(2, 'd', 3);
			expected.delta.add(3, 'c', 10);
			expected.delta.add(4, 'c', 10);
			expected.delta.add(5, 'c', 11);
			expected.delta.add(6, 'd', 7);
			expected.delta.add(7, 'c', 11);
			expected.delta.add(8, 'i', 9);
			expected.delta.add(9, 'c', 11);
			expected.delta.add(12, DONT_CARE, 17);
			expected.delta.add(13, 'a', 10);
			expected.delta.add(14, 'b', 10);
			expected.delta.add(15, 'f', 4);
			expected.delta.add(16, 'h', 5);
			expected.delta.add(17, 'b', 11);

			CHECK(aut_new.num_of_states() <= 18);
			CHECK(aut_new.delta.num_of_transitions() <= 23);
			CHECK(are_equivalent(aut_new, expected, JumpMode::AppendDontCares));
			CHECK(are_equivalent(invert_levels(aut_new, JumpMode::AppendDontCares), aut, JumpMode::AppendDontCares));
		}
	}

	SECTION("branching tails do not share an inverted inner state") {
		// h -a-> p, p -b-> q1, p -b-> q2, q1 -c-> t1, q2 -d-> t2. Only (a, b, c) reaches t1, so the inverted
		//  transducer must read (c, b, a) into t1 and must not read (d, b, a) into it. One inverted state per
		//  inner state would merge the two copies of p and accept the spurious tuple.
		Nft aut(6);
		aut.levels = {3, {0, 1, 2, 2, 0, 0}};
		aut.initial.insert(0);
		aut.final.insert(4);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(1, 'b', 3);
		aut.delta.add(2, 'c', 4);
		aut.delta.add(3, 'd', 5);
		Nft aut_new = invert_levels(aut);

		CHECK(aut_new.is_in_lang({Word{'c', 'b', 'a'}}));
		CHECK(!aut_new.is_in_lang({Word{'d', 'b', 'a'}}));
		CHECK(are_equivalent(invert_levels(aut_new), aut));
	}

	SECTION("layered diamond is inverted at the size of the input") {
		// One head, two states on each of the k-1 inner levels fully connected to the next level, one tail:
		//  2^(k-1) head -> tail paths, but a single (head, tail) context, so the result must stay input-sized.
		constexpr size_t num_of_levels{8};
		Nft aut{};
		aut.levels.num_of_levels = num_of_levels;
		const State head{aut.add_state_with_level(0)};
		aut.initial.insert(head);
		std::vector<std::vector<State>> layers(num_of_levels);
		for (size_t level{1}; level < num_of_levels; ++level) {
			layers[level].push_back(aut.add_state_with_level(static_cast<Level>(level)));
			layers[level].push_back(aut.add_state_with_level(static_cast<Level>(level)));
		}
		const State tail{aut.add_state_with_level(0)};
		aut.final.insert(tail);
		for (const State target : layers[1]) { aut.delta.add(head, 'a', target); }
		for (size_t level{1}; level + 1 < num_of_levels; ++level) {
			for (const State source : layers[level]) {
				for (const State target : layers[level + 1]) {
					aut.delta.add(source, static_cast<Symbol>('a' + level), target);
				}
			}
		}
		for (const State source : layers[num_of_levels - 1]) {
			aut.delta.add(source, static_cast<Symbol>('a' + num_of_levels - 1), tail);
		}
		Nft aut_new = invert_levels(aut);

		CHECK(aut_new.num_of_states() == aut.num_of_states());
		CHECK(aut_new.delta.num_of_transitions() == aut.delta.num_of_transitions());
		CHECK(are_equivalent(invert_levels(aut_new), aut));
	}

	SECTION("a cycle through inner states is rejected") {
		// h -a-> s, s -b-> s, s -c-> t: the self-loop makes the number of head -> tail paths infinite.
		Nft aut(3);
		aut.levels = {2, {0, 1, 0}};
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(1, 'c', 2);

		CHECK_THROWS_AS(invert_levels(aut), std::invalid_argument);
		CHECK_THROWS_AS(invert_levels(aut, JumpMode::AppendDontCares), std::invalid_argument);
	}
}

TEST_CASE("mata::nft::invert_levels() inverts the order of the alphabets") {
	const std::vector<std::shared_ptr<Alphabet>> alphabets{
		std::make_shared<IntAlphabet>(), std::make_shared<IntAlphabet>(), std::make_shared<IntAlphabet>()
	};
	Delta delta;
	delta.add(0, 'a', 1);
	delta.add(1, 'b', 2);
	delta.add(2, 'c', 0);
	Nft nft{Nft::with_levels(
		{3, {0, 1, 2}}, delta, {0}, {0}, std::make_shared<AlphabetLevels>(AlphabetLevels::multi_level_mode(alphabets))
	)};

	const Nft inverted{invert_levels(nft)};
	REQUIRE(inverted.alphabets != nullptr);
	REQUIRE(inverted.alphabets->size() == 3);
	CHECK(inverted.alphabets->for_level(0) == alphabets[2]);
	CHECK(inverted.alphabets->for_level(1) == alphabets[1]);
	CHECK(inverted.alphabets->for_level(2) == alphabets[0]);
	CHECK(nft.alphabets->for_level(0) == alphabets[0]);

	nft.alphabets = std::make_shared<AlphabetLevels>(alphabets[0]);
	CHECK(invert_levels(nft).alphabets == nft.alphabets);

	nft.alphabets = nullptr;
	CHECK(invert_levels(nft).alphabets == nullptr);
}

TEST_CASE("mata::nft::insert_level() and mata::nft::insert_levels() keep per-level alphabets in sync") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto a2 = std::make_shared<IntAlphabet>();
	auto alphabets =
		std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2}});

	Delta delta;
	delta.add(0, 0, 1);
	delta.add(1, 1, 2);
	delta.add(2, 2, 3);
	Nft nft(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}, alphabets));

	SECTION("insert_level inserts a null slot at the new level, shifting the rest") {
		Nft output_nft = insert_level(nft, 1, nullptr, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 4);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->at(1) == nullptr);
		CHECK(output_nft.alphabets->for_level(2) == a1);
		CHECK(output_nft.alphabets->for_level(3) == a2);
		// The original alphabets object must stay untouched (no aliasing corruption via the shared_ptr).
		REQUIRE(nft.alphabets->size() == 3);
		// The AlphabetLevels *container* is legitimately a new object, but each level's underlying Alphabet
		//  instance is still the exact same shared one.
		CHECK(output_nft.alphabets != nft.alphabets);
		CHECK(a0.use_count() == 3); // local a0 + nft.alphabets' slot + output_nft.alphabets' slot.
	}

	SECTION("insert_levels inserts null slots at every new position") {
		Nft output_nft = insert_levels(nft, {0, 0, 1, 1, 0, 1}, {}, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 6);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->at(2) == nullptr);
		CHECK(output_nft.alphabets->at(3) == nullptr);
		CHECK(output_nft.alphabets->for_level(4) == a2);
		CHECK(output_nft.alphabets->at(5) == nullptr);
	}

	SECTION("Global mode alphabets pass through unchanged") {
		auto shared_alphabet = std::make_shared<IntAlphabet>();
		auto global_alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{shared_alphabet});
		Nft global_nft(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}, global_alphabets));

		Nft output_nft = insert_level(global_nft, 1, nullptr, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		CHECK(output_nft.alphabets->mode() == AlphabetLevels::Mode::Global);
		CHECK(output_nft.alphabets->for_level(0) == shared_alphabet);
		// Global mode is level-count-agnostic, so nothing needed to change: the AlphabetLevels *container* itself
		//  is shared with global_nft, not just its underlying alphabet.
		CHECK(output_nft.alphabets == global_nft.alphabets);
	}

	SECTION("insert_level fills the new level's slot with the given alphabet instead of null") {
		auto a3 = std::make_shared<IntAlphabet>();
		Nft output_nft = insert_level(nft, 1, a3, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 4);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a3);
		CHECK(output_nft.alphabets->for_level(2) == a1);
		CHECK(output_nft.alphabets->for_level(3) == a2);
	}

	SECTION("insert_levels fills every new slot with the given alphabets instead of null") {
		auto a3 = std::make_shared<IntAlphabet>();
		auto a4 = std::make_shared<IntAlphabet>();
		auto a5 = std::make_shared<IntAlphabet>();
		Nft output_nft = insert_levels(nft, {0, 0, 1, 1, 0, 1}, {a3, a4, a5}, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 6);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->for_level(2) == a3);
		CHECK(output_nft.alphabets->for_level(3) == a4);
		CHECK(output_nft.alphabets->for_level(4) == a2);
		CHECK(output_nft.alphabets->for_level(5) == a5);
	}

	SECTION("insert_levels rejects a mismatched number of new_level_alphabets") {
		auto a3 = std::make_shared<IntAlphabet>();
		CHECK_THROWS_AS(insert_levels(nft, {0, 0, 1, 1, 0, 1}, {a3}, JumpMode::AppendDontCares), std::invalid_argument);
	}

	SECTION("insert_level beyond num_of_levels only assigns the alphabet to the requested level") {
		auto a3 = std::make_shared<IntAlphabet>();
		// nft has 3 levels (0, 1, 2); inserting level 4 pads with a new level 3 (no alphabet) before it.
		Nft output_nft = insert_level(nft, 4, a3, JumpMode::AppendDontCares);
		REQUIRE(output_nft.alphabets != nullptr);
		REQUIRE(output_nft.alphabets->size() == 5);
		CHECK(output_nft.alphabets->for_level(0) == a0);
		CHECK(output_nft.alphabets->for_level(1) == a1);
		CHECK(output_nft.alphabets->for_level(2) == a2);
		CHECK(output_nft.alphabets->at(3) == nullptr);
		CHECK(output_nft.alphabets->for_level(4) == a3);
	}
}

TEST_CASE("mata::nft::insert_level() regression test for #684") {
	// Reproduces the scenario from https://github.com/VeriFIT/mata/issues/684: inserting a level used to leave its
	//  alphabet slot null, which made any operation resolving a per-level alphabet (e.g. reverse_translate_symbol,
	//  used internally by print_to_dot) throw.
	OnTheFlyAlphabet alph1(std::vector<std::string>{"aa", "b"});
	OnTheFlyAlphabet alph2(std::vector<std::string>{"c", "xy"});
	auto alph1_ptr = std::shared_ptr<Alphabet>(&alph1, [](Alphabet*) {});
	auto alph2_ptr = std::shared_ptr<Alphabet>(&alph2, [](Alphabet*) {});
	auto alphabets = std::make_shared<AlphabetLevels>(
		std::vector<std::shared_ptr<Alphabet>>{alph1_ptr, alph2_ptr}, AlphabetLevels::Mode::MultiLevel
	);
	Nft aut = Nft::with_levels(2, 1, {0}, {0}, alphabets);
	aut.insert_word_by_levels(0, {alph1.translate_word({"aa", "aa", "b"}), alph2.translate_word({"c", "xy", "xy"})});

	Nft inserted = insert_level(aut, 1, alph2_ptr, JumpMode::RepeatSymbol);
	REQUIRE(inserted.alphabets != nullptr);
	CHECK_NOTHROW(inserted.alphabets->for_level(1));
	CHECK(inserted.alphabets->for_level(1) == alph2_ptr);
	// The newly-inserted level's transitions carry DONT_CARE (there is no original data to reuse for it), which
	//  used to make print_to_dot() throw, since DONT_CARE was not special-cased like EPSILON is.
	CHECK_NOTHROW(inserted.print_to_dot());
}

TEST_CASE("mata::nft::insert_level() keeps DONT_CARE padding inside an EPSILON jump under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft jumping{Nft::with_levels(2, 2, {0}, {1})};
	jumping.delta.add(0, EPSILON, 1);
	Nft reference{Nft::with_levels(3, 2, {0}, {1})};
	reference.insert_word(0, {EPSILON, DONT_CARE, EPSILON}, 1);

	const Nft inserted{insert_level(jumping, 1, nullptr, jump_mode)};
	CHECK(are_equivalent(inserted, reference, jump_mode));
	CHECK(inserted.is_in_lang_by_levels({{}, {'a'}, {}}, false, jump_mode));
	CHECK_FALSE(inserted.is_in_lang_by_levels({{'a'}, {'a'}, {}}, false, jump_mode));
}

TEST_CASE("mata::nft::insert_level() and mata::nft::insert_levels()") {
	Delta delta;
	Nft input_nft, output_nft, expected_nft;

	SECTION("Linear - jump_mode == JumpMode::AppendDontCares") {
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 4") {
			output_nft = insert_level(input_nft, 4, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({5, {0, 1, 2, 3, 4, 0}}, 6, {0}, {5});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 100011") {
			output_nft = insert_levels(input_nft, {1, 0, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({6, {0, 1, 2, 3, 4, 5, 0}}, 7, {0}, {6});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("Linear - default_symbol = DONT_CARE, jump_mode == JumpMode::RepeatSymbol") {
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);

			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add level 4") {
			output_nft = insert_level(input_nft, 4);
			expected_nft = Nft::with_levels({5, {0, 1, 2, 3, 4, 0}}, 6, {0}, {5});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);

			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}

		SECTION("add levels according to the mask 100011") {
			output_nft = insert_levels(input_nft, {1, 0, 0, 0, 1, 1});
			expected_nft = Nft::with_levels({6, {0, 1, 2, 3, 4, 5, 0}}, 7, {0}, {6});
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::RepeatSymbol));
		}
	}

	SECTION("loop - default_symbol = DONT_CARE, jump_mode == JumpMode::AppendDontCares") {
		delta.clear();
		delta.add(0, 4, 0);
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(3, 5, 3);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 1, 1}}, 7, {0}, {4});
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(5, 4, 0);
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, DONT_CARE, 6);
			expected_nft.delta.add(6, 5, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 1, 1, 2, 3, 2, 3}}, 11, {0}, {4});
			expected_nft.delta.add(0, 4, 5);
			expected_nft.delta.add(5, DONT_CARE, 7);
			expected_nft.delta.add(7, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, DONT_CARE, 2);
			expected_nft.delta.add(2, 1, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, 5, 6);
			expected_nft.delta.add(6, DONT_CARE, 9);
			expected_nft.delta.add(9, DONT_CARE, 10);
			expected_nft.delta.add(10, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 2, 3, 2, 3}}, 9, {0}, {4});
			expected_nft.delta.add(0, 4, 7);
			expected_nft.delta.add(7, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 2, 4);
			expected_nft.delta.add(4, 5, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			expected_nft.delta.add(6, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 3, 0, 3, 3}}, 7, {0}, {4});
			expected_nft.delta.add(0, 4, 5);
			expected_nft.delta.add(5, DONT_CARE, 0);
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 4);
			expected_nft.delta.add(4, 5, 6);
			expected_nft.delta.add(6, DONT_CARE, 4);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 1010011") {
			output_nft = insert_levels(input_nft, {1, 0, 1, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft =
				Nft::with_levels({7, {0, 1, 2, 3, 4, 5, 6, 0, 1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6}}, 20, {0}, {7});
			expected_nft.delta.add(0, DONT_CARE, 8);
			expected_nft.delta.add(8, 4, 9);
			expected_nft.delta.add(9, DONT_CARE, 10);
			expected_nft.delta.add(10, DONT_CARE, 11);
			expected_nft.delta.add(11, DONT_CARE, 12);
			expected_nft.delta.add(12, DONT_CARE, 13);
			expected_nft.delta.add(13, DONT_CARE, 0);
			expected_nft.delta.add(0, DONT_CARE, 1);
			expected_nft.delta.add(1, 0, 2);
			expected_nft.delta.add(2, DONT_CARE, 3);
			expected_nft.delta.add(3, 1, 4);
			expected_nft.delta.add(4, 2, 5);
			expected_nft.delta.add(5, DONT_CARE, 6);
			expected_nft.delta.add(6, DONT_CARE, 7);
			expected_nft.delta.add(7, DONT_CARE, 14);
			expected_nft.delta.add(14, 5, 15);
			expected_nft.delta.add(15, DONT_CARE, 16);
			expected_nft.delta.add(16, DONT_CARE, 17);
			expected_nft.delta.add(17, DONT_CARE, 18);
			expected_nft.delta.add(18, DONT_CARE, 19);
			expected_nft.delta.add(19, DONT_CARE, 7);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("complex - default_symbol = DONT_CARE, jump_mode == JumpMode::AppendDontCares") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(0, 4, 2);
		delta.add(1, 1, 2);
		delta.add(1, 5, 3);
		delta.add(2, 2, 3);
		delta.add(3, 3, 0);

		input_nft = Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3});

		SECTION("add level 0") {
			output_nft = insert_level(input_nft, 0, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 2, 3, 0, 1, 1, 1}}, 7, {0}, {3});
			expected_nft.delta.add(0, DONT_CARE, 4);
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(4, 0, 1);
			expected_nft.delta.add(5, 4, 2);
			expected_nft.delta.add(1, 5, 3);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, DONT_CARE, 6);
			expected_nft.delta.add(6, 3, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 1") {
			output_nft = insert_level(input_nft, 1, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 3, 0, 2, 2, 2, 2}}, 8, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 6);
			expected_nft.delta.add(1, DONT_CARE, 4);
			expected_nft.delta.add(1, DONT_CARE, 5);
			expected_nft.delta.add(4, 1, 2);
			expected_nft.delta.add(5, 5, 3);
			expected_nft.delta.add(6, DONT_CARE, 2);
			expected_nft.delta.add(2, 2, 3);
			expected_nft.delta.add(3, 3, 7);
			expected_nft.delta.add(7, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 2") {
			output_nft = insert_level(input_nft, 2, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 0, 2, 3, 2}}, 7, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 2);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(1, 5, 4);
			expected_nft.delta.add(2, DONT_CARE, 5);
			expected_nft.delta.add(5, 2, 3);
			expected_nft.delta.add(4, DONT_CARE, 3);
			expected_nft.delta.add(3, 3, 6);
			expected_nft.delta.add(6, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add level 3") {
			output_nft = insert_level(input_nft, 3, nullptr, JumpMode::AppendDontCares);
			expected_nft = Nft::with_levels({4, {0, 1, 2, 0, 3, 3, 3}}, 7, {0}, {3});
			expected_nft.delta.add(0, 0, 1);
			expected_nft.delta.add(0, 4, 2);
			expected_nft.delta.add(1, 1, 2);
			expected_nft.delta.add(1, 5, 4);
			expected_nft.delta.add(2, 2, 5);
			expected_nft.delta.add(5, DONT_CARE, 3);
			expected_nft.delta.add(4, DONT_CARE, 3);
			expected_nft.delta.add(3, 3, 6);
			expected_nft.delta.add(6, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}

		SECTION("add levels according to the mask 1010011") {
			output_nft = insert_levels(input_nft, {1, 0, 1, 0, 0, 1, 1}, {}, JumpMode::AppendDontCares);
			expected_nft =
				Nft::with_levels({7, {0, 2, 4, 0, 1, 1, 3, 3, 3, 5, 5, 6, 6, 1, 5, 6, 3, 2, 4, 2, 4}}, 21, {0}, {3});
			expected_nft.delta.add(0, DONT_CARE, 5);
			expected_nft.delta.add(5, 0, 1);
			expected_nft.delta.add(0, DONT_CARE, 4);
			expected_nft.delta.add(4, 4, 17);
			expected_nft.delta.add(17, DONT_CARE, 8);
			expected_nft.delta.add(8, DONT_CARE, 2);
			expected_nft.delta.add(1, DONT_CARE, 6);
			expected_nft.delta.add(1, DONT_CARE, 7);
			expected_nft.delta.add(6, 5, 18);
			expected_nft.delta.add(18, DONT_CARE, 9);
			expected_nft.delta.add(9, DONT_CARE, 11);
			expected_nft.delta.add(11, DONT_CARE, 3);
			expected_nft.delta.add(7, 1, 2);
			expected_nft.delta.add(2, 2, 10);
			expected_nft.delta.add(10, DONT_CARE, 12);
			expected_nft.delta.add(12, DONT_CARE, 3);
			expected_nft.delta.add(3, DONT_CARE, 13);
			expected_nft.delta.add(13, 3, 19);
			expected_nft.delta.add(19, DONT_CARE, 16);
			expected_nft.delta.add(16, DONT_CARE, 20);
			expected_nft.delta.add(20, DONT_CARE, 14);
			expected_nft.delta.add(14, DONT_CARE, 15);
			expected_nft.delta.add(15, DONT_CARE, 0);
			CHECK(are_equivalent(output_nft, expected_nft, JumpMode::AppendDontCares));
		}
	}

	SECTION("Testing inner state reuse with JumpMode::RepeatSymbol.") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(1, 1, 3);
		delta.add(1, 2, 3);
		delta.add(1, 3, 2);
		delta.add(2, 4, 3);

		input_nft = Nft::with_levels({4, {0, 1, 3, 0}}, delta, {0}, {3});

		output_nft = insert_levels(input_nft, {0, 1, 1, 0, 0, 1, 0}, {}, JumpMode::RepeatSymbol);
		CHECK(output_nft.num_of_states() == 13);
	}

	SECTION("Testing inner state reuse with JumpMode::AppendDontCares.") {
		delta.clear();
		delta.add(0, 0, 1);
		delta.add(1, 1, 3);
		delta.add(1, 2, 3);
		delta.add(1, 3, 2);
		delta.add(2, 4, 3);

		input_nft = Nft::with_levels({4, {0, 1, 3, 0}}, delta, {0}, {3});

		output_nft = insert_levels(input_nft, {0, 1, 1, 0, 0, 1, 0}, {}, JumpMode::AppendDontCares);
		CHECK(output_nft.num_of_states() == 9);
	}
}

TEST_CASE("mata::nft::insert_levels() with a mask that does not fit") {
	const Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	CHECK_THROWS_AS(insert_levels(nft, {1, 0}), std::invalid_argument);
	CHECK_THROWS_AS(insert_levels(nft, {0, 0, 0}), std::invalid_argument);
}
