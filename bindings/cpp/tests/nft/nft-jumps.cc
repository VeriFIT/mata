/** @file
 * @brief Tests for unwinding and winding of jump transitions of NFTs.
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

TEST_CASE("mata::nft::Nft::unwind_jump") {
#define REPLACE_DONT_CARE(delta, src, trg)                                                                             \
	delta.add(src, 0, trg);                                                                                            \
	(delta).add(src, 1, trg);
#define SPLIT_TRANSITION(delta, src, symbol, inter, trg)                                                               \
	(((symbol) == DONT_CARE) ? ((delta).add(src, 0, inter), (delta).add(src, 1, inter))                                \
							 : ((delta).add(src, symbol, inter)));                                                     \
	REPLACE_DONT_CARE(delta, inter, trg);
	SECTION("level_cnt == 1") {
		// Final states 3 and 4 are reachable only over DONT_CARE, so a missing expansion changes the language.
		Nft aut{Nft::with_levels({1, {0, 0, 0, 0, 0}}, 5, {0}, {3, 4})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, 0, 1);
		aut.delta.add(1, DONT_CARE, 3);
		aut.delta.add(2, DONT_CARE, 2);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 1);
		aut.delta.add(3, DONT_CARE, 3);
		aut.delta.add(4, 1, 2);
		aut.delta.add(4, DONT_CARE, 4);

		Nft expected{Nft::with_levels({1, {0, 0, 0, 0, 0}}, 5, {0}, {3, 4})};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		expected.delta.add(1, 0, 1);
		REPLACE_DONT_CARE(expected.delta, 1, 3);
		REPLACE_DONT_CARE(expected.delta, 2, 2);
		REPLACE_DONT_CARE(expected.delta, 2, 4);
		expected.delta.add(3, 0, 1);
		REPLACE_DONT_CARE(expected.delta, 3, 3);
		expected.delta.add(4, 1, 2);
		REPLACE_DONT_CARE(expected.delta, 4, 4);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
	}

	SECTION("level_cnt == 2") {
		Nft aut{Nft::with_levels({2, {0, 1, 1, 0, 0, 0, 0}}, 7, {0}, {5, 6})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, DONT_CARE, 3);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 3);
		aut.delta.add(3, 0, 5);
		aut.delta.add(4, DONT_CARE, 4);
		aut.delta.add(4, DONT_CARE, 6);
		aut.delta.add(5, DONT_CARE, 5);
		aut.delta.add(5, 0, 3);
		aut.delta.add(6, DONT_CARE, 6);
		aut.delta.add(6, 1, 4);

		Nft expected{Nft::with_levels({2, {0, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1}}, 15, {0}, {5, 6})};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		REPLACE_DONT_CARE(expected.delta, 1, 3);
		REPLACE_DONT_CARE(expected.delta, 2, 4);
		SPLIT_TRANSITION(expected.delta, 3, 0, 7, 3);
		SPLIT_TRANSITION(expected.delta, 3, 0, 8, 5);
		SPLIT_TRANSITION(expected.delta, 4, DONT_CARE, 10, 4);
		SPLIT_TRANSITION(expected.delta, 4, DONT_CARE, 12, 6);
		SPLIT_TRANSITION(expected.delta, 5, DONT_CARE, 13, 5);
		SPLIT_TRANSITION(expected.delta, 5, 0, 9, 3);
		SPLIT_TRANSITION(expected.delta, 6, DONT_CARE, 14, 6);
		SPLIT_TRANSITION(expected.delta, 6, 1, 11, 4);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
	}

	SECTION("level_cnt == 4") {
		Nft aut{Nft::with_levels({4, {0, 1, 1, 3, 3, 0, 0, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0}}, 17, {0}, {15, 16})};
		aut.delta.add(0, 0, 1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, 0, 3);
		aut.delta.add(2, DONT_CARE, 4);
		aut.delta.add(3, 0, 5);
		aut.delta.add(4, DONT_CARE, 6);
		aut.delta.add(5, 0, 5);
		aut.delta.add(5, 0, 7);
		aut.delta.add(6, DONT_CARE, 6);
		aut.delta.add(6, DONT_CARE, 8);
		aut.delta.add(7, 0, 9);
		aut.delta.add(8, DONT_CARE, 10);
		aut.delta.add(9, 0, 11);
		aut.delta.add(10, DONT_CARE, 12);
		aut.delta.add(11, 0, 13);
		aut.delta.add(12, DONT_CARE, 14);
		aut.delta.add(13, 0, 15);
		aut.delta.add(14, DONT_CARE, 16);

		Nft expected{Nft::with_levels(
			{4, {0, 1, 1, 3, 3, 0, 0, 2, 2, 0, 0, 1, 1, 2, 2, 0, 0, 2, 2, 2, 1, 1, 3, 3, 1, 2, 1, 3, 3, 3, 3}}, 31, {0},
			{15, 16}
		)};
		expected.delta.add(0, 0, 1);
		expected.delta.add(0, 1, 2);
		SPLIT_TRANSITION(expected.delta, 1, 0, 17, 3);
		SPLIT_TRANSITION(expected.delta, 2, DONT_CARE, 18, 4);
		expected.delta.add(3, 0, 5);
		REPLACE_DONT_CARE(expected.delta, 4, 6);
		expected.delta.add(5, 0, 20);
		REPLACE_DONT_CARE(expected.delta, 20, 19);
		REPLACE_DONT_CARE(expected.delta, 19, 29);
		REPLACE_DONT_CARE(expected.delta, 29, 5);
		SPLIT_TRANSITION(expected.delta, 5, 0, 21, 7);
		REPLACE_DONT_CARE(expected.delta, 6, 24);
		REPLACE_DONT_CARE(expected.delta, 24, 25);
		REPLACE_DONT_CARE(expected.delta, 25, 30);
		REPLACE_DONT_CARE(expected.delta, 30, 6);
		SPLIT_TRANSITION(expected.delta, 6, DONT_CARE, 26, 8);
		SPLIT_TRANSITION(expected.delta, 7, 0, 22, 9);
		SPLIT_TRANSITION(expected.delta, 8, DONT_CARE, 27, 10);
		expected.delta.add(9, 0, 11);
		REPLACE_DONT_CARE(expected.delta, 10, 12);
		expected.delta.add(11, 0, 13);
		REPLACE_DONT_CARE(expected.delta, 12, 14);
		SPLIT_TRANSITION(expected.delta, 13, 0, 23, 15);
		SPLIT_TRANSITION(expected.delta, 14, DONT_CARE, 28, 16);

		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({0, 1}, JumpMode::AppendDontCares).to_nfa_move(), expected.to_nfa_copy()
			)
		);
		CHECK(
			nfa::are_equivalent(
				aut.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)
					.unwind_jumps({0, 1}, JumpMode::AppendDontCares)
					.to_nfa_move(),
				expected.to_nfa_copy()
			)
		);
		CHECK(nft::are_equivalent(aut, expected, JumpMode::AppendDontCares));
	}
}

TEST_CASE("mata::nft::Nft::unwind_jumps() validates level metadata") {
	SECTION("a short level vector is rejected instead of silently returning the transducer") {
		Nft nft{Nft::with_levels({2, {0, 1}}, 2, {0}, {1})};
		nft.delta.add(0, 'a', 1);
		// Add a state outside the level vector.
		nft.delta.add(0, 'b', 3);
		nft.final = {1, 3};
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
		REQUIRE_THROWS_AS(nft.unwind_jumps_inplace({DONT_CARE}), std::invalid_argument);
	}

	SECTION("a level at or above the number of levels is rejected") {
		Nft nft{Nft::with_levels(3, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.levels[2] = static_cast<Level>(nft.levels.num_of_levels);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
	}

	SECTION("a transition back from the last level is rejected instead of unwound to a level that does not exist") {
		// 2 -> 1 walks over levels 2 and 0 without stopping at a level-0 state; unwinding gave its inner state level 3.
		Nft nft{Nft::with_levels({3, {0, 1, 2}}, 3, {0}, {0})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 1);
		nft.delta.add(2, 'a', 0);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
		REQUIRE_THROWS_AS(nft.unwind_jumps_inplace({'a'}), std::invalid_argument);
	}

	SECTION("a transition that stays on its nonzero level is rejected") {
		Nft nft{Nft::with_levels({2, {0, 1, 1}}, 3, {0}, {0})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 0);
		REQUIRE_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
	}

	SECTION("an empty transducer has trivially consistent levels") {
		Nft nft{Nft::with_levels(2)};
		CHECK(nft.unwind_jumps().is_lang_empty());
	}
}

TEST_CASE("mata::nft::Nft::unwind_jumps() on a transducer without jumps or DONT_CARE") {
	// Every transition advances exactly one level and no DONT_CARE is expanded: unwinding is an identity.
	Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	nft.delta.add(2, 'c', 3);
	const Nft unwound{nft.unwind_jumps(OrdVector<Symbol>{49, 50})};
	CHECK(unwound.is_lang_empty() == nft.is_lang_empty());
	CHECK(unwound.num_of_states() == nft.num_of_states());
	CHECK(unwound.delta.num_of_transitions() == nft.delta.num_of_transitions());
}

TEST_CASE("mata::nft::Nft::wind_jumps()") {
	SECTION("a chain repeating one symbol becomes one jump under RepeatSymbol") {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(2, 'a', 3);
		Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(wound, nft, JumpMode::RepeatSymbol));
		wound.trim();
		CHECK(wound.num_of_states() == 2);
		CHECK(wound.delta.num_of_transitions() == 1);
		CHECK(wound.contains_jump_transitions());
		// The jump does not read (a, DONT_CARE, DONT_CARE), so AppendDontCares has nothing to collapse.
		CHECK(nft.wind_jumps(JumpMode::AppendDontCares).delta.num_of_transitions() == 3);
	}

	SECTION("a symbol followed by DONT_CARE becomes one jump under AppendDontCares") {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, DONT_CARE, 2);
		nft.delta.add(2, DONT_CARE, 3);
		Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(are_equivalent(wound, nft, JumpMode::AppendDontCares));
		wound.trim();
		CHECK(wound.delta.num_of_transitions() == 1);
		CHECK(wound.delta.contains(0, 'a', 1));
		// Under RepeatSymbol, only the DONT_CARE tail collapses.
		Nft repeated{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(repeated, nft, JumpMode::RepeatSymbol));
		repeated.trim();
		CHECK(repeated.delta.num_of_transitions() == 2);
	}

	SECTION("an EPSILON jump reads EPSILON on every level under AppendDontCares") {
		// It is the compact way to change state without reading anything, on every tape and over every level.
		Nft jump{Nft::with_levels({3, {0, 0}}, 2, {0}, {1})};
		jump.delta.add(0, EPSILON, 1);
		const Nft unwound{jump.unwind_jumps({DONT_CARE}, JumpMode::AppendDontCares)};
		CHECK(are_equivalent(unwound, jump, JumpMode::AppendDontCares));
		CHECK(unwound.contains_jump_transitions() == false);
		for (const auto& post : unwound.delta) {
			for (const auto& symbol_post : post) { CHECK(symbol_post.symbol == EPSILON); }
		}
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&jump, &unwound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{}, Word{}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{'a'}, Word{'b'}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{}, Word{'b'}}, false, JumpMode::AppendDontCares));
			CHECK(automaton->is_in_lang_prefix_by_levels({Word{}, Word{'a'}, Word{}}, JumpMode::AppendDontCares));
		}
		CHECK(jump.is_in_lang_by_levels({Word{}, Word{}, Word{}}, false, JumpMode::RepeatSymbol));
	}

	SECTION("EPSILON followed by DONT_CARE never winds into one EPSILON jump under AppendDontCares") {
		// The chain reads a symbol on level 1, but an EPSILON jump reads EPSILON everywhere.
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, DONT_CARE, 2);
		const Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(wound.delta.contains(0, EPSILON, 1));
		CHECK(!wound.delta.contains(0, EPSILON, 2));
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&nft, &wound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{'a'}}, false, JumpMode::AppendDontCares));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{}}, false, JumpMode::AppendDontCares));
		}
	}

	SECTION("an EPSILON chain becomes one EPSILON jump under AppendDontCares") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		const Nft wound{nft.wind_jumps(JumpMode::AppendDontCares)};
		CHECK(are_equivalent(wound, nft, JumpMode::AppendDontCares));
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
			CHECK(are_equivalent(wound, nft, jump_mode));
			CHECK(wound.is_in_lang_by_levels({Word{}, Word{}}, false, jump_mode));
			CHECK(nft.is_in_lang_by_levels({Word{}, Word{}}, false, jump_mode));
		}
	}

	SECTION("a single-symbol post reads EPSILON on the crossed levels of an EPSILON jump") {
		Nft jump{Nft::with_levels({3, {0, 0}}, 2, {0}, {1})};
		jump.delta.add(0, EPSILON, 1);
		CHECK(jump.post(StateSet{0}, 'a', 1, EpsilonClosureOpt::None, JumpMode::AppendDontCares) == StateSet{});
		CHECK(jump.post(StateSet{0}, EPSILON, 1, EpsilonClosureOpt::None, JumpMode::AppendDontCares) == StateSet{1});
		CHECK(jump.post(StateSet{0}, EPSILON, 1, EpsilonClosureOpt::None, JumpMode::RepeatSymbol) == StateSet{1});
	}

	SECTION("an EPSILON chain becomes one EPSILON jump under RepeatSymbol") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(wound.delta.contains(0, EPSILON, 2));
		for (const Nft* const automaton : std::initializer_list<const Nft*>{&nft, &wound}) {
			CHECK(automaton->is_in_lang_by_levels({Word{}, Word{}}, false, JumpMode::RepeatSymbol));
			CHECK(!automaton->is_in_lang_by_levels({Word{}, Word{'a'}}, false, JumpMode::RepeatSymbol));
		}
	}

	SECTION("a state reached by different symbols is skipped only by the matching one") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'b', 1);
		nft.delta.add(1, 'a', 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(wound, nft, JumpMode::RepeatSymbol));
		CHECK(wound.delta.contains(0, 'a', 2));
		CHECK(wound.delta.contains(0, 'b', 1));
		CHECK(!wound.delta.contains(0, 'a', 1));
	}

	SECTION("a state reading several symbols is kept") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		nft.delta.add(1, 'b', 2);
		const Nft wound{nft.wind_jumps(JumpMode::RepeatSymbol)};
		CHECK(wound.delta.num_of_transitions() == 3);
		CHECK(!wound.contains_jump_transitions());
	}

	SECTION("NoJump leaves the transducer unchanged") {
		Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, 'a', 2);
		CHECK(nft.wind_jumps(JumpMode::NoJump).delta.num_of_transitions() == 2);
	}
}

TEST_CASE("mata::nft::Nft::unwind_jumps() reads a DONT_CARE among other replacements as no letter") {
	// A DONT_CARE over one level, then a DONT_CARE jump over levels 1 and 2.
	Nft nft{Nft::with_levels({3, {0, 1, 0}}, 3, {0}, {2})};
	nft.delta.add(0, DONT_CARE, 1);
	nft.delta.add(1, DONT_CARE, 2);
	for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		const Nft with_dont_care{nft.unwind_jumps({'a', DONT_CARE}, jump_mode)};
		CHECK(with_dont_care.delta.get_used_symbols() == OrdVector<Symbol>{'a'});
		CHECK(nfa::are_equivalent(with_dont_care.to_nfa_copy(), nft.unwind_jumps({'a'}, jump_mode).to_nfa_copy()));
	}
}

TEST_CASE("mata::nft::Nft::to_nfa_update_copy() flattens exactly as unwind_jumps()") {
	const OrdVector<Symbol> symbols{'a', 'b'};
	const auto require_flattened_as_unwound = [&](const Nft& nft, const OrdVector<Symbol>& replacements) {
		for (const JumpMode jump_mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
			const mata::nfa::Nfa flattened{nft.to_nfa_update_copy(replacements, jump_mode)};
			const mata::nfa::Nfa unwound{nft.unwind_jumps(replacements, jump_mode).to_nfa_copy()};
			CHECK(flattened.is_identical(unwound));
		}
	};
	// The three-level relation {(a, b, a)} plus DONT_CARE on the second level.
	Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	nft.delta.add(2, 'a', 3);

	SECTION("nothing to unwind: a copy of the transducer") {
		require_flattened_as_unwound(nft, symbols);
		CHECK(nft.to_nfa_update_copy(symbols).is_identical(nft.to_nfa_copy()));
	}

	SECTION("DONT_CARE kept as its own replacement") {
		nft.delta.add(1, DONT_CARE, 2);
		require_flattened_as_unwound(nft, {DONT_CARE});
		CHECK(nft.to_nfa_update_copy({DONT_CARE}).is_identical(nft.to_nfa_copy()));
	}

	SECTION("DONT_CARE spelled out") {
		nft.delta.add(1, DONT_CARE, 2);
		require_flattened_as_unwound(nft, symbols);
		// 1 -b-> 2 and 1 -DONT_CARE-> 2 become 1 -a-> 2 and 1 -b-> 2.
		CHECK(nft.to_nfa_update_copy(symbols).delta.num_of_transitions() == 4);
	}

	SECTION("a jump") {
		nft.delta.add(0, 'b', 3);
		require_flattened_as_unwound(nft, symbols);
		CHECK(nft.to_nfa_update_copy(symbols).num_of_states() == 6);
	}
}
