/** @file
 * @brief Tests for universality, inclusion and equivalence of NFTs.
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

TEST_CASE("mata::nft::is_universal()") {
	// One level: the sections are NFA examples, which a transducer of more levels would read as jumps.
	Nft aut{Nft::with_levels(1, 6)};
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> algorithms = {
		// "naive", // FIXME(nft): Uncomment when naive algorithm is implemented for NFTs.
		"antichains",
	};

	SECTION("empty automaton, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("empty automaton accepting epsilon, empty alphabet") {
		OnTheFlyAlphabet alph{};
		aut.initial = {1};
		aut.final = {1};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
			REQUIRE(cex.word.empty());
		}
	}

	SECTION("empty automaton accepting epsilon") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a"}};
		aut.initial = {1};
		aut.final = {1};

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(!is_univ);
			const bool cex_word_is_a_or_b = cex.word == Word{alph["a"]} || cex.word == Word{alph["b"]};
			REQUIRE(cex_word_is_a_or_b);
		}
	}

	SECTION("automaton for a*b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("automaton for a* + b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(2, alph["b"], 2);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("automaton for (a + b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1};
		aut.final = {1};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(1, alph["b"], 1);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("automaton for eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1};
		aut.final = {1, 2, 3, 4, 5};

		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(1, alph["b"], 2);
		aut.delta.add(2, alph["a"], 3);
		aut.delta.add(2, alph["b"], 3);

		aut.delta.add(3, alph["a"], 4);
		aut.delta.add(4, alph["a"], 4);

		aut.delta.add(3, alph["b"], 5);
		aut.delta.add(5, alph["b"], 5);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(!is_univ);

			REQUIRE(cex.word.size() == 4);
			for (size_t i = 0; i < 4; ++i) {
				const bool cex_word_char_is_a_or_b = cex.word[i] == alph["a"] || cex.word[i] == alph["b"];
				REQUIRE(cex_word_char_is_a_or_b);
			}
			REQUIRE(cex.word[2] != cex.word[3]);
		}
	}

	SECTION("automaton for epsilon + a(a + b)* + b(a + b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 3};
		aut.final = {1, 2, 4};

		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(3, alph["b"], 4);
		aut.delta.add(4, alph["a"], 4);
		aut.delta.add(4, alph["b"], 4);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("example from Abdulla et al. TACAS'10") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2, 3};

		aut.delta.add(1, alph["b"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(1, alph["b"], 4);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(2, alph["a"], 3);
		aut.delta.add(3, alph["b"], 3);
		aut.delta.add(3, alph["a"], 1);
		aut.delta.add(4, alph["b"], 2);
		aut.delta.add(4, alph["b"], 3);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("subsumption-pruning in processed") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a"}};
		aut.initial = {1, 2};
		aut.final = {1};

		aut.delta.add(1, alph["a"], 1);

		for (const auto& algo : algorithms) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, &cex, params);

			REQUIRE(is_univ);
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			aut.is_universal(alph, params), Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			aut.is_universal(alph, params), Catch::Matchers::ContainsSubstring("received an unknown value")
		);
	}
} // }}}

TEST_CASE("mata::nft::is_universal() over long jumps") {
	constexpr size_t num_of_levels{256};
	const EnumAlphabet alphabet{'a', 'b'};
	const ParameterMap params{{"algorithm", "antichains"}};
	Run cex{};

	SECTION("a DONT_CARE jump over the whole round") {
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, DONT_CARE, 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("jumps over the whole round repeating one symbol") {
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 0);
		CHECK_FALSE(aut.is_universal(alphabet, &cex, params));
		CHECK(cex.word.size() == num_of_levels);
		CHECK_FALSE(aut.is_in_lang(cex.word));
	}

	SECTION("jumps of different lengths") {
		// 0 -DONT_CARE-> 1 -x-> 0 for x = a, b, and 0 -a-> 0, from level 0 to level 100 and the end of the round.
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0, 100}}, 2, {0}, {0})};
		aut.delta.add(0, DONT_CARE, 1);
		aut.delta.add(0, 'a', 0);
		aut.delta.add(1, 'a', 0);
		aut.delta.add(1, 'b', 0);
		CHECK_FALSE(aut.is_universal(alphabet, &cex, params));
		CHECK(cex.word.size() % num_of_levels == 0);
		CHECK_FALSE(aut.is_in_lang(cex.word));

		aut.delta.add(1, DONT_CARE, 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("the alphabet of DONT_CARE alone reads any symbol") {
		// A jump over the whole round repeating 'a', which the DONT_CARE letter matches on every level.
		Nft aut{Nft::with_levels(Levels{num_of_levels, {0}}, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		CHECK(aut.is_universal(EnumAlphabet{DONT_CARE}, params));
	}
}

TEST_CASE("mata::nft::is_universal() bounds level indexes and queued history") {
	const EnumAlphabet alphabet{'a'};
	const ParameterMap params{{"algorithm", "antichains"}};

	SECTION("only reached levels allocate antichains") {
		Nft aut{Nft::with_levels(100'000, 1, {0}, {0})};
		aut.delta.add(0, 'a', 0);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("completed suffixes leave the pending index") {
		constexpr State last{63};
		Nft aut{Nft::with_levels(1, last + 1)};
		for (State state{0}; state <= last; ++state) {
			aut.initial.insert(state);
			aut.final.insert(state);
			if (state < last) { aut.delta.add(state, 'a', state + 1); }
		}
		aut.delta.add(last, 'a', last);
		aut.delta.add(last, DONT_CARE, last);
		CHECK(aut.is_universal(alphabet, params));
	}

	SECTION("non-jump completed suffixes leave the worklist") {
		constexpr State last{63};
		Nft aut{Nft::with_levels(1, last + 1)};
		for (State state{0}; state <= last; ++state) {
			aut.initial.insert(state);
			aut.final.insert(state);
			if (state < last) { aut.delta.add(state, 'a', state + 1); }
		}
		aut.delta.add(last, 'a', last);
		CHECK(aut.is_universal(alphabet, params));
	}
}

TEST_CASE("mata::nft::is_included()") { // {{{
	Nft smaller(10);
	Nft bigger(16);
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
	};

	SECTION("{} <= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);
		}
	}

	SECTION("{} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(!is_incl);
		}
	}

	SECTION("{epsilon} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};
		bigger.initial = {11};
		bigger.final = {11};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			CHECK(is_incl);
		}
	}

	SECTION("{epsilon} !<= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);

			REQUIRE(!is_incl);
			REQUIRE(cex.word.empty());

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(cex.word.empty());
			REQUIRE(is_incl);
		}
	}

	SECTION("a* + b* <= (a+b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1, 2};
		smaller.final = {1, 2};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(2, alph["b"], 2);

		bigger.initial = {11};
		bigger.final = {11};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(11, alph["b"], 11);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);

			is_incl = is_included(bigger, smaller, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(!is_incl);
		}
	}

	SECTION("(a+b)* !<= a* + b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11, 12};
		bigger.final = {11, 12};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(12, alph["b"], 12);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);

			REQUIRE(!is_incl);
			REQUIRE(smaller.is_in_lang(cex.word));
			REQUIRE(!bigger.is_in_lang(cex.word));

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);
		}
	}

	SECTION("(a+b)* !<= eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11};
		bigger.final = {11, 12, 13, 14, 15};

		bigger.delta.add(11, alph["a"], 12);
		bigger.delta.add(11, alph["b"], 12);
		bigger.delta.add(12, alph["a"], 13);
		bigger.delta.add(12, alph["b"], 13);

		bigger.delta.add(13, alph["a"], 14);
		bigger.delta.add(14, alph["a"], 14);

		bigger.delta.add(13, alph["b"], 15);
		bigger.delta.add(15, alph["b"], 15);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(!is_incl);

			// See the previous section: the counterexample is an NFT word of algorithm-dependent length.
			REQUIRE(smaller.is_in_lang(cex.word));
			REQUIRE(!bigger.is_in_lang(cex.word));
			for (const Symbol symbol : cex.word) {
				const bool cex_word_char_is_a_or_b = symbol == alph["a"] || symbol == alph["b"];
				REQUIRE(cex_word_char_is_a_or_b);
			}

			is_incl = is_included(bigger, smaller, &cex, &alph, JumpMode::RepeatSymbol, params);
			REQUIRE(is_incl);
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}
} // }}}

TEST_CASE("mata::nft::is_included() and are_equivalent() with a jump over 2^32 - 1 levels") {
	// The lazy exploration of jumps must not allocate per level of a jump the search does not read: no final state is
	//  reachable here, so it reads none.
	Nft nft{Nft::with_levels(std::numeric_limits<Level>::max())};
	nft.add_state_with_level(0);
	nft.add_state_with_level(0);
	nft.initial.insert(0);
	nft.delta.add(0, DONT_CARE, 1);
	nft.delta.add(1, 0, 0);
	CHECK(is_included(nft, nft));
	CHECK(are_equivalent(nft, nft));
}

TEST_CASE("mata::nft::are_equivalent") {
	Nft smaller(10);
	Nft bigger(16);
	Word cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
	};

	SECTION("{} == {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller));
		}
	}

	SECTION("{} == {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("{epsilon} == {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};
		bigger.initial = {11};
		bigger.final = {11};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(bigger, smaller));
		}
	}

	SECTION("a* + b* == (a+b)*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1, 2};
		smaller.final = {1, 2};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(2, alph["b"], 2);

		bigger.initial = {11};
		bigger.final = {11};
		bigger.delta.add(11, alph["a"], 11);
		bigger.delta.add(11, alph["b"], 11);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			// TODO:what about we test the plumbing versions primarily?
			//  Debugging with the dispatcher is annoying.

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("a* != (a|b)*, was throwing exception") {
		Nft aut{nfa::builder::create_from_regex("a*")};
		Nft aut2{nfa::builder::create_from_regex("(a|b)*")};
		CHECK(!are_equivalent(aut, aut2));
	}

	SECTION("(a+b)* !<= eps + (a+b) + (a+b)(a+b)(a* + b*)") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		smaller.initial = {1};
		smaller.final = {1};
		smaller.delta.add(1, alph["a"], 1);
		smaller.delta.add(1, alph["b"], 1);

		bigger.initial = {11};
		bigger.final = {11, 12, 13, 14, 15};

		bigger.delta.add(11, alph["a"], 12);
		bigger.delta.add(11, alph["b"], 12);
		bigger.delta.add(12, alph["a"], 13);
		bigger.delta.add(12, alph["b"], 13);

		bigger.delta.add(13, alph["a"], 14);
		bigger.delta.add(14, alph["a"], 14);

		bigger.delta.add(13, alph["b"], 15);
		bigger.delta.add(15, alph["b"], 15);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(!are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller, JumpMode::RepeatSymbol, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, JumpMode::RepeatSymbol, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("naive equivalence keeps EPSILON as a per-level letter") {
		Nft nft{Nft::with_levels(2, 2, {0}, {1})};
		nft.insert_word(0, {'a', EPSILON}, 1);
		params["algorithm"] = "naive";
		CHECK(are_equivalent(nft, nft, JumpMode::RepeatSymbol, params));
		// `a` on the input tape with nothing on the output differs from the reverse; eliminating EPSILON from the
		//  unwound automata would read both as the single word `a`.
		Nft reversed{Nft::with_levels(2, 2, {0}, {1})};
		reversed.insert_word(0, {EPSILON, 'a'}, 1);
		CHECK(!are_equivalent(nft, reversed, JumpMode::RepeatSymbol, params));
	}
}

TEST_CASE("mata::nft comparison keeps wildcard-only languages non-empty") {
	// With no concrete letter, create_alphabet() is empty because DONT_CARE is no letter. The comparison still has to
	//  read the wildcard as matching the one-symbol words over any concrete letter, not drop its transitions.
	const Nft empty{Nft::with_levels(1, 2, {0}, {1})};
	const Nft wildcard = [] {
		Nft nft{Nft::with_levels(1, 2, {0}, {1})};
		nft.delta.add(0, DONT_CARE, 1);
		return nft;
	}();

	const Alphabet* const no_alphabet{nullptr};
	for (const char* const algorithm : {"naive", "antichains"}) {
		const ParameterMap params{{"algorithm", algorithm}};
		CHECK(!are_equivalent(wildcard, empty, no_alphabet, JumpMode::RepeatSymbol, params));
		CHECK(!is_included(wildcard, empty, no_alphabet, JumpMode::RepeatSymbol, params));
		CHECK(is_included(empty, wildcard, no_alphabet, JumpMode::RepeatSymbol, params));
	}
	CHECK(!are_equivalent(wildcard, empty));
	CHECK(!is_included(wildcard, empty));
	CHECK(is_included(empty, wildcard));
}

TEST_CASE("mata::nft naive inclusion keeps EPSILON among its complement symbols") {
	// The round 5 then EPSILON on two levels: EPSILON never appears in create_alphabet(), so the complement must get
	//  it explicitly, or the naive inclusion can miss the round entirely.
	const Nft ear{[&] {
		Nft nft{Nft::with_levels(2, 3, {0}, {2})};
		nft.levels.set({0, 1, 0});
		nft.delta.add(0, 5, 1);
		nft.delta.add(1, EPSILON, 2);
		return nft;
	}()};
	const Nft empty{Nft::with_levels(2, 3, {0}, {2})};
	for (const char* const algorithm : {"naive", "antichains"}) {
		const ParameterMap params{{"algorithm", algorithm}};
		CHECK(!is_included(ear, empty, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(is_included(empty, ear, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(!are_equivalent(ear, empty, nullptr, JumpMode::RepeatSymbol, params));
	}
	CHECK(!is_included(ear, empty));
	CHECK(!are_equivalent(ear, empty));
}

TEST_CASE("mata::nft naive inclusion reconstructs the counterexample in the smaller NFT") {
	const Nft smaller{[&] {
		Nft nft{Nft::with_levels(2, 4, {1}, {3})};
		nft.levels.set({0, 0, 1, 0});
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, 'a', 3);
		return nft;
	}()};
	const Nft empty{Nft::with_levels(2, 4, {0}, {3})};
	Run cex;
	REQUIRE_FALSE(algorithms::is_included_naive(smaller, empty, nullptr, &cex));
	CHECK(cex.path == std::vector<State>{1, 2, 3});
	CHECK(cex.word == Word{EPSILON, 'a'});
	CHECK(smaller.is_in_lang(cex));
	CHECK(!empty.is_in_lang(cex));
	const auto [word, found]{smaller.get_word_for_path(cex)};
	REQUIRE(found);
	CHECK(word.word == cex.word);
}

TEST_CASE("mata::nft naive inclusion preserves a separating witness label") {
	for (const State initial : {State{0}, State{2}}) {
		INFO("smaller initial state " << initial);
		Nft smaller{Nft::with_levels(1, 4, {initial}, {initial + 1})};
		smaller.delta.add(initial, 'a', initial + 1);
		smaller.delta.add(initial, 'b', initial + 1);
		Nft bigger{Nft::with_levels(1, 2, {0}, {1})};
		bigger.delta.add(0, 'a', 1);

		Run cex;
		REQUIRE_FALSE(algorithms::is_included_naive(smaller, bigger, nullptr, &cex));
		CHECK(cex.path == std::vector<State>{initial, initial + 1});
		CHECK(cex.word == Word{'b'});
		CHECK(smaller.is_in_lang(cex));
		CHECK(!bigger.is_in_lang(cex));
	}
}

TEST_CASE("mata::nft naive inclusion validates a counterexample without enumerating EPSILON jump outcomes") {
	// Replaying EPSILON^30 in the bigger by membership would explore all 2^30 consume-or-skip outcomes of its EPSILON
	//  jump into a dead sink.
	constexpr size_t num_of_levels{30};
	Nft smaller{Nft::with_levels(num_of_levels, num_of_levels + 1, {0}, {num_of_levels})};
	std::vector<State> path{0};
	for (State state{0}; state < num_of_levels; ++state) {
		smaller.levels[state] = static_cast<Level>(state);
		smaller.delta.add(state, EPSILON, state + 1);
		path.push_back(state + 1);
	}
	Nft bigger{Nft::with_levels(num_of_levels, 3, {0}, {2})};
	bigger.delta.add(0, EPSILON, 1);
	bigger.delta.add(0, 'a', 2);

	Run cex;
	REQUIRE_FALSE(algorithms::is_included_naive(smaller, bigger, nullptr, &cex));
	CHECK(cex.path == path);
	CHECK(cex.word == Word(num_of_levels, EPSILON));
}

TEST_CASE("mata::nft naive inclusion keeps DONT_CARE distinct from a synthesized EPSILON") {
	// The bigger transducer carries a DONT_CARE letter and one unreachable EPSILON loop; with EPSILON added to the
	//  complement alphabet, make_complete() would synthesize an EPSILON move on every state that misses it. The
	//  intersection's wildcard loop must not then overlap DONT_CARE against that synthetic EPSILON (the contract is
	//  DONT_CARE = every non-EPSILON symbol). Naive inclusion falls back to antichains here, since its lazy
	//  unwinding matches DONT_CARE against concrete symbols only. Without that fallthrough the self-inclusion is
	//  false. `compose_general_reference()` keeps the opposite semantics on purpose: its self-loop padding
	//  requires DONT_CARE to also match EPSILON, so naive cannot globally forbid the overlap.
	Nft t = Nft::with_levels(1, 3, {0}, {1});
	t.delta.add(0, DONT_CARE, 1);
	t.delta.add(2, EPSILON, 2);
	CHECK(algorithms::is_included_naive(t, t));
	CHECK(algorithms::is_included_antichains(t, t));
	// An explicit EPSILON round still must not match a DONT_CARE wildcard.
	const Nft eps{Nft::with_levels(1, 3, {0}, {1})};
	const Nft wc{Nft::with_levels(1, 3, {0}, {1})};
	const Nft eps_with{[&] {
		Nft nft{eps};
		nft.delta.add(0, EPSILON, 1);
		return nft;
	}()};
	const Nft wc_with{[&] {
		Nft nft{wc};
		nft.delta.add(0, DONT_CARE, 1);
		return nft;
	}()};
	CHECK(!is_included(eps_with, wc_with));
	CHECK(is_included(wc_with, wc_with));
	CHECK(!is_included(eps_with, wc_with, nullptr, JumpMode::RepeatSymbol, {{"algorithm", "naive"}}));
}

TEST_CASE("mata::nft naive inclusion complements AppendDontCares jumps with their padding intact") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft bigger{Nft::with_levels({2, {0, 0}}, 2, {0}, {1})};
	bigger.delta.add(0, 'a', 1);
	Nft smaller{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	smaller.delta.add(0, 'a', 1);
	smaller.delta.add(1, 'b', 2);

	const auto included = [&](const Nft& rhs) {
		return algorithms::is_included_naive(smaller, rhs, nullptr, nullptr, jump_mode);
	};
	REQUIRE(included(bigger.unwind_jumps({DONT_CARE}, jump_mode)));
	CHECK(included(bigger));
}

TEST_CASE("mata::nft naive inclusion reads EPSILON as a letter on one level") {
	Nft epsilon{Nft::with_levels(1, 2, {0}, {1})};
	epsilon.delta.add(0, EPSILON, 1);
	const Nft nothing{Nft::with_levels(1, 1, {0}, {0})};
	for (const char* const algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		const ParameterMap params{{"algorithm", algorithm}};
		CHECK(is_included(epsilon, epsilon, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(are_equivalent(epsilon, epsilon, JumpMode::RepeatSymbol, params));
		CHECK_FALSE(are_equivalent(epsilon, nothing, JumpMode::RepeatSymbol, params));

		Run cex{};
		CHECK_FALSE(is_included(epsilon, nothing, &cex, nullptr, JumpMode::RepeatSymbol, params));
		CHECK(cex.word == Word{EPSILON});
		CHECK(cex.path == std::vector<State>{0, 1});
	}
}

TEST_CASE("mata::nft naive inclusion gives a run of the smaller transducer with jumps") {
	// The jump starts in state 2 and ends in state 0, and the bigger transducer reads the same in two steps.
	Nft smaller{Nft::with_levels(2, 3, {2}, {0})};
	smaller.delta.add(2, 'a', 0);
	smaller.delta.add(2, 'b', 0);
	Nft bigger{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
	bigger.delta.add(0, 'a', 1);
	bigger.delta.add(1, 'a', 2);
	for (const char* const algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		Run cex{};
		CHECK_FALSE(is_included(smaller, bigger, &cex, nullptr, JumpMode::RepeatSymbol, {{"algorithm", algorithm}}));
		CHECK(cex.word == Word{'b', 'b'});
		CHECK(cex.path == std::vector<State>{2, Limits::max_state, 0});
	}
}

TEST_CASE("mata::nft inclusion gives a word without DONT_CARE") {
	Nft any{Nft::with_levels(2, 2, {0}, {1})};
	any.delta.add(0, DONT_CARE, 1);
	const Nft empty{Nft::with_levels(2, 1, {0}, {})};
	for (const char* const algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		Run cex{};
		CHECK_FALSE(is_included(any, empty, &cex, nullptr, JumpMode::RepeatSymbol, {{"algorithm", algorithm}}));
		CHECK(cex.word.size() == 2);
		CHECK(std::ranges::all_of(cex.word, [](const Symbol symbol) { return symbol < DONT_CARE; }));
	}
}

TEST_CASE("mata::nft naive inclusion and equivalence see letters outside of the given alphabet") {
	const EnumAlphabet alphabet{'a'};
	const Nft empty{Nft::with_levels(1, 2, {0}, {1})};
	const auto reading = [&](const Symbol symbol) {
		Nft nft{empty};
		nft.delta.add(0, symbol, 1);
		return nft;
	};
	for (const char* const algorithm : {"naive", "antichains"}) {
		const ParameterMap params{{"algorithm", algorithm}};
		for (const Symbol symbol : {Symbol{'b'}, EPSILON}) {
			CAPTURE(algorithm, symbol);
			CHECK_FALSE(is_included(reading(symbol), empty, &alphabet, JumpMode::RepeatSymbol, params));
			CHECK_FALSE(are_equivalent(reading(symbol), empty, &alphabet, JumpMode::RepeatSymbol, params));
			CHECK(are_equivalent(reading(symbol), reading(symbol), &alphabet, JumpMode::RepeatSymbol, params));
		}
		// DONT_CARE stands for the letters of the alphabet.
		CHECK(are_equivalent(reading(DONT_CARE), reading('a'), &alphabet, JumpMode::RepeatSymbol, params));
	}
}

TEST_CASE("mata::nft inclusion and equivalence validate level metadata") {
	// The two-level relation {(a, a)}.
	Nft valid{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	valid.delta.add(0, 'a', 1);
	valid.delta.add(1, 'a', 2);
	const auto require_rejected = [&](const Nft& malformed) {
		for (const std::string algorithm : {"naive", "antichains"}) {
			const ParameterMap params{{"algorithm", algorithm}};
			CHECK_THROWS_AS(
				is_included(malformed, valid, nullptr, JumpMode::RepeatSymbol, params), std::invalid_argument
			);
			CHECK_THROWS_AS(
				is_included(valid, malformed, nullptr, JumpMode::RepeatSymbol, params), std::invalid_argument
			);
			CHECK_THROWS_AS(are_equivalent(malformed, valid, JumpMode::RepeatSymbol, params), std::invalid_argument);
			CHECK_THROWS_AS(are_equivalent(valid, malformed, JumpMode::RepeatSymbol, params), std::invalid_argument);
		}
	};

	SECTION("the operands are well-formed") {
		CHECK(is_included(valid, valid));
		CHECK(are_equivalent(valid, valid));
	}

	SECTION("a missing level vector is rejected") {
		Nft missing{Nft::with_levels(2)};
		missing.delta.add(0, 'a', 1);
		missing.delta.add(1, 'a', 2);
		missing.initial = {0};
		missing.final = {2};
		REQUIRE(missing.levels.empty());
		require_rejected(missing);
	}

	SECTION("a short level vector is rejected") {
		Nft short_levels{Nft::with_levels({2, {0, 1}}, 2, {0}, {2})};
		short_levels.delta.add(0, 'a', 1);
		short_levels.delta.add(1, 'a', 2);
		require_rejected(short_levels);
	}

	SECTION("a level at or above the number of levels is rejected") {
		Nft out_of_range{valid};
		out_of_range.levels[1] = static_cast<Level>(out_of_range.levels.num_of_levels);
		require_rejected(out_of_range);
	}

	SECTION("an initial state above level 0 is rejected") {
		Nft initial_at_one{valid};
		initial_at_one.initial.insert(1);
		require_rejected(initial_at_one);
	}

	SECTION("a final state above level 0 is rejected") {
		Nft final_at_one{valid};
		final_at_one.final.insert(1);
		require_rejected(final_at_one);
	}

	SECTION("malformed levels are rejected before the level counts are compared") {
		Nft out_of_range{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		out_of_range.delta.add(0, 'a', 1);
		out_of_range.delta.add(1, 'a', 2);
		out_of_range.delta.add(2, 'a', 3);
		out_of_range.levels[2] = 3;
		require_rejected(out_of_range);
	}

	SECTION("a transition that reaches neither a higher level nor level 0 is rejected") {
		Nft same_level{valid};
		same_level.delta.add(1, 'b', 1);
		require_rejected(same_level);
	}
}

TEST_CASE("mata::nft complement() and is_universal() accept only layered transducers") {
	const OrdVector<Symbol> symbols{'a', 'b'};
	const EnumAlphabet alphabet{symbols};
	SECTION("a transition back from the last level is rejected") {
		// Its complement used to hold a state on level 3 of 3, on which is_in_lang() crashed.
		Nft wrapping{Nft::with_levels({3, {0, 1, 2}}, 3, {0}, {0})};
		wrapping.delta.add(0, 'a', 1);
		wrapping.delta.add(1, 'a', 2);
		wrapping.delta.add(2, 'a', 1);
		wrapping.delta.add(2, 'b', 0);
		CHECK_THROWS_AS(complement(wrapping, symbols), std::invalid_argument);
		CHECK_THROWS_AS(wrapping.is_universal(alphabet), std::invalid_argument);
	}

	SECTION("a final state above level 0 is rejected also when jumps are read directly") {
		Nft final_at_one{Nft::with_levels({3, {0, 1, 0}}, 3, {0}, {2})};
		final_at_one.delta.add(0, 'a', 1);
		final_at_one.delta.add(1, 'a', 2);
		final_at_one.final.insert(1);
		CHECK_THROWS_AS(complement(final_at_one, symbols), std::invalid_argument);
		CHECK_THROWS_AS(final_at_one.is_universal(alphabet), std::invalid_argument);
	}

	SECTION("the complement of a transducer without initial states is layered and universal") {
		Nft empty{Nft::with_levels(3)};
		const Nft complemented{complement(empty, symbols)};
		CHECK(complemented.is_universal(alphabet));
		CHECK(complemented.is_in_lang({'a', 'b', 'a'}));
	}
}
