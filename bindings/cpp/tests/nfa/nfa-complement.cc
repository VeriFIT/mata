/** @file
 * @brief Tests for completion, complement and difference of NFAs.
 */

#include <array>
#include <random>
#include <sstream>
#include <unordered_set>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/generators/catch_generators.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "utils.hh"

#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfa/plumbing.hh"
#include "mata/utils/sparse-set.hh"

using namespace mata;
using namespace mata::nfa::algorithms;
using namespace mata::nfa;
using namespace mata::applications::strings;
using namespace mata::nfa::plumbing;
using namespace mata::utils;
using namespace mata::parser;

TEST_CASE("mata::nfa::Nfa::get_word_from_complement()") {
	Nfa aut{};
	std::optional<mata::Word> result;
	auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c'});

	SECTION("empty automaton") {
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("empty automaton 2") {
		aut.initial = {0};
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("empty automaton 3") {
		aut.initial = {0};
		aut.final = {1};
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("simple automaton 1") {
		aut.initial = {0};
		aut.final = {0};
		result = aut.get_word_from_complement(alphabet.get());
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a'});
	}

	SECTION("an explicit EPSILON letter stays in the witness") {
		aut.initial = {0};
		aut.final = {0};
		const EnumAlphabet epsilon_alphabet{EPSILON};
		result = aut.get_word_from_complement(&epsilon_alphabet);
		REQUIRE(result.has_value());
		CHECK(*result == Word{EPSILON});
	}

	SECTION("simple automaton 2") {
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, 'a', 1);
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("simple automaton 2 with epsilon") {
		aut.alphabet = alphabet;
		aut.initial = {0};
		aut.final = {0, 1};
		aut.delta.add(0, 'a', 1);
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{'b'});
	}

	SECTION("nfa accepting \\eps+a+b+c") {
		aut.alphabet = alphabet;
		aut.initial = {0};
		aut.final = {0, 1};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(0, 'c', 1);
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a', 'a'});
	}

	SECTION("nfa accepting \\eps+a+b+c+aa") {
		aut.initial = {0};
		aut.final = {0, 1};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(0, 'c', 1);
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a', 'a'});
	}

	SECTION("simple automaton 3") {
		aut.initial = {1};
		aut.final = {1, 2, 3, 4, 5};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'a', 6);
		aut.delta.add(6, 'a', 6);
		aut.delta.add(3, 'a', 4);
		aut.delta.add(4, 'a', 5);
		result = aut.get_word_from_complement();
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a', 'a', 'a', 'a', 'a'});
	}

	SECTION("universal language") {
		aut.initial = {1};
		aut.final = {1};
		aut.delta.add(1, 'a', 1);
		result = aut.get_word_from_complement();
		CHECK(!result.has_value());
	}

	SECTION("smaller alphabet symbol") {
		aut.initial = {1};
		aut.final = {1};
		aut.delta.add(1, 'b', 1);
		result = aut.get_word_from_complement(alphabet.get());
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a'});
	}

	SECTION("smaller transition symbol") {
		// The transition over the symbol 0 is outside of the alphabet {'a', 'b', 'c'} and is ignored.
		aut.initial = {1};
		aut.final = {1};
		aut.delta.add(1, 'a', 1);
		aut.delta.add(1, 0, 2);
		result = aut.get_word_from_complement(alphabet.get());
		REQUIRE(result.has_value());
		CHECK(*result == Word{'b'});
	}

	SECTION("smaller transition symbol 2") {
		// The only transition over the symbol 0 is outside of the alphabet {'a', 'b', 'c'} and is ignored.
		aut.initial = {1};
		aut.final = {1};
		aut.delta.add(1, 0, 2);
		result = aut.get_word_from_complement(alphabet.get());
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a'});
	}

	SECTION("transitions over symbols outside of the alphabet are ignored - issue #757") {
		// L = {0,5}* over alphabet {0}: universal over {0}; the out-of-alphabet symbol 5 must be ignored.
		aut = Nfa{1};
		aut.initial = {0};
		aut.final = {0};
		aut.delta.add(0, 0, 0);
		aut.delta.add(0, 5, 0);
		mata::EnumAlphabet alphabet_with_zero{0};
		result = aut.get_word_from_complement(&alphabet_with_zero);
		CHECK(!result.has_value());
	}

	SECTION("returned word never contains a symbol outside of the alphabet - issue #757") {
		// L = 1* with a dead branch over 0, over alphabet {1}: universal over {1}; symbol 0 must not appear
		//  in the complement at all and must not fool the determinization into reading past the alphabet symbols.
		aut = Nfa{2};
		aut.initial = {0};
		aut.final = {0};
		aut.delta.add(0, 1, 0);
		aut.delta.add(0, 0, 1);
		mata::EnumAlphabet alphabet_with_one{1};
		result = aut.get_word_from_complement(&alphabet_with_one);
		CHECK(!result.has_value());
	}

	SECTION("a returned word is never accepted and only uses alphabet symbols - issue #757") {
		aut = Nfa{3};
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, 1, 2);
		aut.delta.add(0, 6, 1); // symbol 6 is outside of the alphabet below and has to be ignored
		mata::EnumAlphabet alphabet_half{0, 1};
		result = aut.get_word_from_complement(&alphabet_half);
		REQUIRE(result.has_value());
		CHECK(!aut.is_in_lang(*result));
		for (const Symbol symbol : *result) { CHECK(symbol <= 1); }
	}
}

TEST_CASE("mata::nfa::lang_difference()") {
	Nfa nfa_included{};
	Nfa nfa_excluded{};
	Nfa result{};
	Nfa expected{};

	SECTION("empty automata") {
		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(result.is_lang_empty());
	}

	SECTION("empty included") {
		nfa_excluded.initial = {0};
		nfa_excluded.final = {0};
		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(result.is_lang_empty());
	}

	SECTION("empty excluded") {
		nfa_included.initial = {0};
		nfa_included.final = {0};
		result = lang_difference(nfa_included, nfa_excluded);
		expected = nfa_included;
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'a' }, excluded { '' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0, 1};

		nfa_excluded.initial = {0};
		nfa_excluded.final = {0};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.final = {1};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'a' }, excluded { 'a' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.final = {1};

		expected.initial = {0};
		expected.final = {0};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'a' }, excluded { '', 'a' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0, 1};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.final = {0, 1};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'a', 'ab' }, excluded { '', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 1, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 2};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.final = {1};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'a+', 'a+b' }, excluded { '', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 1, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 2};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.delta.add(1, 'a', 1);
		expected.delta.add(1, 'a', 2);
		expected.delta.add(2, 'b', 3);
		expected.final = {1, 3};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { '', 'ab' }, excluded { '', 'a+', 'a+b' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 1, 2};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}

	SECTION("included { 'a', 'ab', '(abc)+a', '(abc)+ab' }, excluded { 'a', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(0, 'a', 2);
		nfa_included.delta.add(0, 'a', 3);
		nfa_included.delta.add(3, 'b', 4);
		nfa_included.delta.add(2, 'b', 5);
		nfa_included.delta.add(1, 'b', 6);
		nfa_included.delta.add(6, 'c', 0);
		nfa_included.final = {2, 6};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 1, 2};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.delta.add(1, 'b', 2);
		expected.delta.add(2, 'c', 3);
		expected.delta.add(3, 'a', 4);
		expected.delta.add(4, 'b', 5);
		expected.delta.add(5, 'c', 3);
		expected.final = {4, 5};

		result = lang_difference(nfa_included, nfa_excluded);
		CHECK(are_equivalent(result, expected));
	}
}

TEST_CASE("mata::nfa::Nfa::get_word_from_lang_difference()") {
	Nfa nfa_included{};
	Nfa nfa_excluded{};
	std::optional<Word> result{};
	Nfa expected{};

	SECTION("empty automata") {
		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		CHECK(!result.has_value());
	}

	SECTION("empty included") {
		nfa_excluded.initial = {0};
		nfa_excluded.final = {0};
		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		CHECK(!result.has_value());
	}

	SECTION("empty excluded") {
		nfa_included.initial = {0};
		nfa_included.final = {0};
		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("included { '', 'a' }, excluded { '' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0, 1};

		nfa_excluded.initial = {0};
		nfa_excluded.final = {0};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a'});
	}

	SECTION("included { '', 'a' }, excluded { 'a' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.final = {1};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(*result == Word{});
	}

	SECTION("included { '', 'a' }, excluded { '', 'a' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.final = {0, 1};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.final = {0, 1};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		CHECK(!result.has_value());
	}

	SECTION("included { '', 'a', 'ab' }, excluded { '', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 1, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 2};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(*result == Word{'a'});
	}

	SECTION("included { '', 'a+', 'a+b' }, excluded { '', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 1, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 2};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.delta.add(1, 'a', 1);
		expected.delta.add(1, 'a', 2);
		expected.delta.add(2, 'b', 3);
		expected.final = {1, 3};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(expected.is_in_lang(*result));
	}

	SECTION("included { '', 'ab' }, excluded { '', 'a+', 'a+b' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(1, 'b', 2);
		nfa_included.final = {0, 2};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 1, 2};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		CHECK(!result.has_value());
	}

	SECTION("included { 'a', 'ab', '(abc)+a', '(abc)+ab' }, excluded { 'a', 'ab' }") {
		nfa_included.initial = {0};
		nfa_included.delta.add(0, 'a', 1);
		nfa_included.delta.add(0, 'a', 2);
		nfa_included.delta.add(0, 'a', 3);
		nfa_included.delta.add(3, 'b', 4);
		nfa_included.delta.add(2, 'b', 5);
		nfa_included.delta.add(1, 'b', 6);
		nfa_included.delta.add(6, 'c', 0);
		nfa_included.final = {2, 6};

		nfa_excluded.initial = {0};
		nfa_excluded.delta.add(0, 'a', 1);
		nfa_excluded.delta.add(1, 'b', 2);
		nfa_excluded.final = {0, 1, 2};

		expected.initial = {0};
		expected.delta.add(0, 'a', 1);
		expected.delta.add(1, 'b', 2);
		expected.delta.add(2, 'c', 3);
		expected.delta.add(3, 'a', 4);
		expected.delta.add(4, 'b', 5);
		expected.delta.add(5, 'c', 3);
		expected.final = {4, 5};

		result = get_word_from_lang_difference(nfa_included, nfa_excluded);
		REQUIRE(result.has_value());
		CHECK(expected.is_in_lang(*result));
	}
}

TEST_CASE("mata::nfa::make_complete()") { // {{{
	Nfa aut{};

	SECTION("empty automaton, empty alphabet") {
		OnTheFlyAlphabet alph{};

		aut.make_complete(&alph, 0);

		REQUIRE(aut.initial.empty());
		REQUIRE(aut.final.empty());
		REQUIRE(aut.delta.empty());
	}

	SECTION("empty automaton") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};

		aut.make_complete(&alph, 0);

		CHECK(aut.initial.empty());
		CHECK(aut.final.empty());
		CHECK(!aut.delta.contains(0, alph["a"], 0));
		CHECK(!aut.delta.contains(0, alph["b"], 0));
	}

	SECTION("non-empty automaton, empty alphabet") {
		OnTheFlyAlphabet alphabet{};

		aut.initial = {1};

		aut.make_complete(&alphabet, 0);

		CHECK(aut.initial.size() == 1);
		CHECK(*aut.initial.begin() == 1);
		CHECK(aut.final.empty());
		CHECK(aut.delta.empty());
	}

	SECTION("one-state automaton") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		const State SINK = 10;

		aut.initial = {1};

		aut.make_complete(&alph, SINK);

		CHECK(aut.initial.size() == 1);
		CHECK(*aut.initial.begin() == 1);
		CHECK(aut.final.empty());
		CHECK(aut.delta.contains(1, alph["a"], SINK));
		CHECK(aut.delta.contains(1, alph["b"], SINK));
		CHECK(aut.delta.contains(SINK, alph["a"], SINK));
		CHECK(aut.delta.contains(SINK, alph["b"], SINK));
	}

	SECTION("bigger automaton") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b", "c"}};
		const State SINK = 9;

		aut.initial = {1, 2};
		aut.final = {8};
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["a"], 4);
		aut.delta.add(2, alph["c"], 1);
		aut.delta.add(2, alph["c"], 3);
		aut.delta.add(3, alph["b"], 5);
		aut.delta.add(4, alph["c"], 8);

		aut.make_complete(&alph, SINK);

		CHECK(aut.delta.contains(1, alph["a"], 2));
		CHECK(aut.delta.contains(1, alph["b"], SINK));
		CHECK(aut.delta.contains(1, alph["c"], SINK));
		CHECK(aut.delta.contains(2, alph["a"], 4));
		CHECK(aut.delta.contains(2, alph["c"], 1));
		CHECK(aut.delta.contains(2, alph["c"], 3));
		CHECK(aut.delta.contains(2, alph["b"], SINK));
		CHECK(aut.delta.contains(3, alph["b"], 5));
		CHECK(aut.delta.contains(3, alph["a"], SINK));
		CHECK(aut.delta.contains(3, alph["c"], SINK));
		CHECK(aut.delta.contains(4, alph["c"], 8));
		CHECK(aut.delta.contains(4, alph["a"], SINK));
		CHECK(aut.delta.contains(4, alph["b"], SINK));
		CHECK(aut.delta.contains(5, alph["a"], SINK));
		CHECK(aut.delta.contains(5, alph["b"], SINK));
		CHECK(aut.delta.contains(5, alph["c"], SINK));
		CHECK(aut.delta.contains(8, alph["a"], SINK));
		CHECK(aut.delta.contains(8, alph["b"], SINK));
		CHECK(aut.delta.contains(8, alph["c"], SINK));
		CHECK(aut.delta.contains(SINK, alph["a"], SINK));
		CHECK(aut.delta.contains(SINK, alph["b"], SINK));
		CHECK(aut.delta.contains(SINK, alph["c"], SINK));
	}

	SECTION("bigger automaton parameters from automaton with alphabet") {
		constexpr State SINK = 9;
		aut.initial = {1, 2};
		aut.final = {8};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'b', 5);
		aut.delta.add(4, 'c', 8);
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{'a', 'b', 'c'});
		aut.alphabet = alphabet;

		aut.make_complete();
		CHECK(aut.delta.contains(1, 'a', 2));
		CHECK(aut.delta.contains(1, 'b', SINK));
		CHECK(aut.delta.contains(1, 'c', SINK));
		CHECK(aut.delta.contains(2, 'a', 4));
		CHECK(aut.delta.contains(2, 'c', 1));
		CHECK(aut.delta.contains(2, 'c', 3));
		CHECK(aut.delta.contains(2, 'b', SINK));
		CHECK(aut.delta.contains(3, 'b', 5));
		CHECK(aut.delta.contains(3, 'a', SINK));
		CHECK(aut.delta.contains(3, 'c', SINK));
		CHECK(aut.delta.contains(4, 'c', 8));
		CHECK(aut.delta.contains(4, 'a', SINK));
		CHECK(aut.delta.contains(4, 'b', SINK));
		CHECK(aut.delta.contains(5, 'a', SINK));
		CHECK(aut.delta.contains(5, 'b', SINK));
		CHECK(aut.delta.contains(5, 'c', SINK));
		CHECK(aut.delta.contains(8, 'a', SINK));
		CHECK(aut.delta.contains(8, 'b', SINK));
		CHECK(aut.delta.contains(8, 'c', SINK));
		CHECK(aut.delta.contains(SINK, 'a', SINK));
		CHECK(aut.delta.contains(SINK, 'b', SINK));
		CHECK(aut.delta.contains(SINK, 'c', SINK));
	}

	SECTION("bigger automaton parameters from automaton") {
		constexpr State SINK = 9;
		aut.initial = {1, 2};
		aut.final = {8};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'b', 5);
		aut.delta.add(4, 'c', 8);

		aut.make_complete();
		CHECK(aut.delta.contains(1, 'a', 2));
		CHECK(aut.delta.contains(1, 'b', SINK));
		CHECK(aut.delta.contains(1, 'c', SINK));
		CHECK(aut.delta.contains(2, 'a', 4));
		CHECK(aut.delta.contains(2, 'c', 1));
		CHECK(aut.delta.contains(2, 'c', 3));
		CHECK(aut.delta.contains(2, 'b', SINK));
		CHECK(aut.delta.contains(3, 'b', 5));
		CHECK(aut.delta.contains(3, 'a', SINK));
		CHECK(aut.delta.contains(3, 'c', SINK));
		CHECK(aut.delta.contains(4, 'c', 8));
		CHECK(aut.delta.contains(4, 'a', SINK));
		CHECK(aut.delta.contains(4, 'b', SINK));
		CHECK(aut.delta.contains(5, 'a', SINK));
		CHECK(aut.delta.contains(5, 'b', SINK));
		CHECK(aut.delta.contains(5, 'c', SINK));
		CHECK(aut.delta.contains(8, 'a', SINK));
		CHECK(aut.delta.contains(8, 'b', SINK));
		CHECK(aut.delta.contains(8, 'c', SINK));
		CHECK(aut.delta.contains(SINK, 'a', SINK));
		CHECK(aut.delta.contains(SINK, 'b', SINK));
		CHECK(aut.delta.contains(SINK, 'c', SINK));
	}

	SECTION("posts with symbols outside the alphabet") {
		constexpr Symbol OUT_OF_ALPHABET{'z'}; // Above every symbol of the alphabet, below EPSILON.
		constexpr State SINK{4};
		const OrdVector<Symbol> symbols{'a', 'b'};

		aut.initial = {0};
		aut.final = {3};
		aut.delta.add(0, EPSILON, 1); // Only a foreign symbol: nothing of the alphabet is covered.
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, OUT_OF_ALPHABET, 3); // As many symbols as the alphabet has, yet 'b' is missing.
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(2, EPSILON, 0); // Complete over the alphabet, with a foreign symbol on top.
		aut.delta.add(3, 'a', 3);
		aut.delta.add(3, 'b', 3);

		CHECK(aut.make_complete(symbols, SINK));

		// The foreign symbols survive, complete nothing, and the posts stay sorted.
		auto post_symbols = [&aut](const State state) {
			std::vector<Symbol> symbols_of_post{};
			for (const SymbolPost& symbol_post : aut.delta[state]) { symbols_of_post.push_back(symbol_post.symbol); }
			return symbols_of_post;
		};
		CHECK(post_symbols(0) == std::vector<Symbol>{'a', 'b', EPSILON});
		CHECK(post_symbols(1) == std::vector<Symbol>{'a', 'b', OUT_OF_ALPHABET});
		CHECK(post_symbols(2) == std::vector<Symbol>{'a', 'b', EPSILON});
		CHECK(post_symbols(3) == std::vector<Symbol>{'a', 'b'});
		CHECK(post_symbols(SINK) == std::vector<Symbol>{'a', 'b'});

		CHECK(aut.delta.contains(0, EPSILON, 1));
		CHECK(aut.delta.contains(1, OUT_OF_ALPHABET, 3));
		CHECK(aut.delta.contains(2, EPSILON, 0));
		CHECK(aut.delta.contains(0, 'a', SINK));
		CHECK(aut.delta.contains(0, 'b', SINK));
		CHECK(aut.delta.contains(1, 'a', 2));
		CHECK(aut.delta.contains(1, 'b', SINK));
		CHECK(aut.delta.contains(2, 'a', 2));
		CHECK(aut.delta.contains(2, 'b', 3));
		CHECK(aut.delta.contains(SINK, 'a', SINK));
		CHECK(aut.delta.contains(SINK, 'b', SINK));
	}

	SECTION("complete automaton is not modified") {
		const OrdVector<Symbol> symbols{'a', 'b'};

		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 0);
		aut.delta.add(1, 'a', 1);
		aut.delta.add(1, 'b', 0);
		aut.delta.add(1, EPSILON, 1);

		const size_t num_of_states{aut.num_of_states()};
		const size_t num_of_transitions{aut.delta.num_of_transitions()};
		const Nfa original{aut};

		CHECK(!aut.make_complete(symbols));

		CHECK(aut.num_of_states() == num_of_states);
		CHECK(aut.delta.num_of_transitions() == num_of_transitions);
		CHECK(aut.is_identical(original));
	}
} // }}}

TEST_CASE("mata::nfa::Nfa::make_complete() with a sink that is no state") {
	Nfa aut{2, {0}, {1}};
	aut.delta.add(0, 'a', 1);
	const OrdVector<Symbol> symbols{'a', 'b'};
	CHECK_THROWS_AS(aut.make_complete(symbols, Limits::max_state), std::overflow_error);
	CHECK_THROWS_AS(aut.complement_deterministic(symbols, Limits::max_state), std::overflow_error);
}

TEST_CASE("mata::nfa::complement()") { // {{{
	Nfa aut(3);
	Nfa cmpl;

	SECTION("empty automaton, empty alphabet") {
		auto alph = std::make_shared<OnTheFlyAlphabet>();

		cmpl = complement(aut, *alph, {{"algorithm", "classical"}});
		Nfa empty_string_nfa{nfa::builder::create_sigma_star_nfa(alph)};
		CHECK(are_equivalent(cmpl, empty_string_nfa));
	}

	SECTION("empty automaton") {
		auto alph = std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"a", "b"});

		cmpl = complement(aut, *alph, {{"algorithm", "classical"}});

		REQUIRE(cmpl.is_in_lang(Run{}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["b"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"], (*alph)["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"], (*alph)["b"], (*alph)["b"], (*alph)["a"]}, {}}));

		Nfa sigma_star_nfa{nfa::builder::create_sigma_star_nfa(alph)};
		CHECK(are_equivalent(cmpl, sigma_star_nfa));
	}

	SECTION("empty automaton accepting epsilon, empty alphabet") {
		OnTheFlyAlphabet alph{};
		aut.initial = {1};
		aut.final = {1};

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});

		CHECK(cmpl.is_lang_empty());
	}

	SECTION("empty automaton accepting epsilon") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1};
		aut.final = {1};

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});

		REQUIRE(!cmpl.is_in_lang(Run{}));
		REQUIRE(cmpl.is_in_lang(Run{{alph["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{alph["b"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{alph["a"], alph["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{alph["a"], alph["b"], alph["b"], alph["a"]}, {}}));
		REQUIRE(cmpl.initial.size() == 1);
		REQUIRE(cmpl.final.size() == 1);
		REQUIRE(cmpl.delta.num_of_transitions() == 4);
	}

	SECTION("non-empty automaton accepting a*b*") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {1, 2};
		aut.final = {1, 2};

		aut.delta.add(1, alph["a"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});

		REQUIRE(!cmpl.is_in_lang(Word{}));
		REQUIRE(!cmpl.is_in_lang(Word{alph["a"]}));
		REQUIRE(!cmpl.is_in_lang(Word{alph["b"]}));
		REQUIRE(!cmpl.is_in_lang(Word{alph["a"], alph["a"]}));
		REQUIRE(cmpl.is_in_lang(Word{alph["a"], alph["b"], alph["b"], alph["a"]}));
		REQUIRE(!cmpl.is_in_lang(Word{alph["a"], alph["a"], alph["b"], alph["b"]}));
		REQUIRE(cmpl.is_in_lang(Word{alph["b"], alph["a"], alph["a"], alph["a"]}));

		REQUIRE(cmpl.initial.size() == 1);
		REQUIRE(cmpl.final.size() == 1);
		REQUIRE(cmpl.delta.num_of_transitions() == 6);
	}

	SECTION("empty automaton, empty alphabet, minimization") {
		auto alph = std::make_shared<OnTheFlyAlphabet>();

		cmpl = complement(aut, *alph, {{"algorithm", "classical"}});
		Nfa empty_string_nfa{nfa::builder::create_sigma_star_nfa(alph)};
		CHECK(are_equivalent(empty_string_nfa, cmpl));
	}

	SECTION("empty automaton, minimization") {
		auto alph = std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"a", "b"});

		cmpl = complement(aut, *alph, {{"algorithm", "classical"}});

		REQUIRE(cmpl.is_in_lang(Run{}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["b"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"], (*alph)["a"]}, {}}));
		REQUIRE(cmpl.is_in_lang(Run{{(*alph)["a"], (*alph)["b"], (*alph)["b"], (*alph)["a"]}, {}}));

		Nfa sigma_star_nfa{nfa::builder::create_sigma_star_nfa(alph)};
		CHECK(are_equivalent(sigma_star_nfa, cmpl));
	}

	SECTION("minimization vs no minimization") {
		OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
		aut.initial = {0, 1};
		aut.final = {1, 2};

		aut.delta.add(1, alph["b"], 1);
		aut.delta.add(1, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(0, alph["a"], 1);
		aut.delta.add(0, alph["a"], 2);

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		Nfa cmpl_min = complement(aut, alph, {{"algorithm", "brzozowski"}});
		CHECK(are_equivalent(cmpl, cmpl_min, &alph));
		CHECK(cmpl_min.num_of_states() == 4);
		CHECK(cmpl.num_of_states() == 5);
	}

} // }}}

namespace {

/**
 * Complement computed independently of complement(): always determinize, keep only the transitions over @p symbols,
 *  complete by hand into a fresh sink state, and swap the final and non-final states.
 * Shares no code with the fast paths under test, so it catches a language error in them.
 */
Nfa reference_complement(const Nfa& aut, const OrdVector<Symbol>& symbols) {
	const Nfa det{determinize(aut)};
	const auto sink{static_cast<State>(det.num_of_states())};
	Nfa result{sink + 1};
	result.initial = det.initial;
	for (const Transition& transition : det.delta.transitions()) {
		if (symbols.contains(transition.symbol)) {
			result.delta.add(transition.source, transition.symbol, transition.target);
		}
	}
	for (State state{0}; state <= sink; ++state) {
		for (const Symbol symbol : symbols) {
			if (result.delta[state].find(symbol) == result.delta[state].end()) {
				result.delta.add(state, symbol, sink);
			}
		}
	}
	for (State state{0}; state <= sink; ++state) {
		if (!det.final.contains(state)) { result.final.insert(state); }
	}
	return result;
}

} // namespace

TEST_CASE("mata::nfa::complement() - DFA fast path and foreign symbols") { // {{{
	const std::shared_ptr<OnTheFlyAlphabet> alph_ptr{
		std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"a", "b"})
	};
	OnTheFlyAlphabet& alph{*alph_ptr};
	const Symbol a{alph["a"]};
	const Symbol b{alph["b"]};
	const OrdVector<Symbol> symbols{a, b};
	Nfa aut;
	Nfa cmpl;

	SECTION("complete DFA") {
		// Words ending with 'a'.
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, a, 1);
		aut.delta.add(0, b, 0);
		aut.delta.add(1, a, 1);
		aut.delta.add(1, b, 0);
		REQUIRE(aut.is_deterministic());
		REQUIRE(aut.is_complete(symbols));

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{b}));
		CHECK(cmpl.is_in_lang(Word{a, b}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{b, a}));
	}

	SECTION("partial DFA") {
		// The single word "ab".
		aut = Nfa(3);
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, a, 1);
		aut.delta.add(1, b, 2);
		REQUIRE(aut.is_deterministic());
		REQUIRE(!aut.is_complete(symbols));

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK_FALSE(cmpl.is_in_lang(Word{a, b}));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{a}));
		CHECK(cmpl.is_in_lang(Word{b}));
		CHECK(cmpl.is_in_lang(Word{a, a}));
		CHECK(cmpl.is_in_lang(Word{a, b, a}));
	}

	SECTION("sparse alphabet") {
		// Alphabet with gaps, the language '0 5*'.
		const OrdVector<Symbol> sparse_symbols{0, 5, 100};
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 5, 1);
		REQUIRE(aut.is_deterministic());

		cmpl = complement(aut, sparse_symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(sparse_symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, sparse_symbols)));
		CHECK_FALSE(cmpl.is_in_lang(Word{0}));
		CHECK_FALSE(cmpl.is_in_lang(Word{0, 5, 5}));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{100}));
		CHECK(cmpl.is_in_lang(Word{0, 100}));
	}

	SECTION("foreign symbols are dropped, not complemented") {
		// The single word "za", where 'z' lies outside of the complemented alphabet {a, b}.
		constexpr Symbol z{25};
		aut = Nfa(3);
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, z, 1);
		aut.delta.add(1, a, 2);
		REQUIRE(aut.is_deterministic());
		const Word za_word{z, a};
		REQUIRE(aut.is_in_lang(za_word));

		cmpl = complement(aut, symbols, {{"algorithm", "classical"}});
		// Dropping 'z' empties the language, so the complement is the universal language over {a, b}.
		CHECK(cmpl.delta.get_used_symbols() == symbols);
		CHECK_FALSE(cmpl.is_in_lang(za_word));
		CHECK_FALSE(cmpl.is_in_lang(Word{z}));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{a}));
		CHECK(cmpl.is_in_lang(Word{a, b, b}));
		CHECK(are_equivalent(cmpl, builder::create_sigma_star_nfa(alph_ptr), &alph));
	}

	SECTION("foreign symbols keep the rest of the language") {
		// The words "a" and "z", only "a" survives the restriction to {a, b}.
		constexpr Symbol z{25};
		aut = Nfa(3);
		aut.initial = {0};
		aut.final = {1, 2};
		aut.delta.add(0, a, 1);
		aut.delta.add(0, z, 2);
		REQUIRE(aut.is_deterministic());

		cmpl = complement(aut, symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.delta.get_used_symbols() == symbols);
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{z}));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{b}));
		CHECK(cmpl.is_in_lang(Word{a, a}));
	}

	SECTION("empty alphabet drops every transition") {
		// Complementing over no symbols leaves only the empty word to decide.
		const OrdVector<Symbol> no_symbols{};
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, a, 1);
		REQUIRE(aut.is_deterministic());

		cmpl = complement(aut, no_symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.delta.num_of_transitions() == 0);
		CHECK(cmpl.is_in_lang(Word{})); // The empty word is not accepted by 'aut'.
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a, a}));

		aut.final = {0}; // 'aut' now accepts the empty word, so its complement over no symbols is empty.
		cmpl = complement(aut, no_symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.is_lang_empty());
	}

	SECTION("nondeterministic automaton") {
		// The words "a" and "b".
		aut = Nfa(3);
		aut.initial = {0, 1};
		aut.final = {2};
		aut.delta.add(0, a, 2);
		aut.delta.add(1, a, 2);
		aut.delta.add(1, b, 2);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{a, a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{b}));
	}

	SECTION("nondeterministic automaton with a dead region") {
		// The word "ab" over two nondeterministic a-branches, with a dead sink behind "b" that the determinize, trim
		//  and complement pipeline collapses into the fresh accepting sink.
		aut = Nfa(5);
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, a, 1);
		aut.delta.add(0, a, 4);
		aut.delta.add(0, b, 3);
		aut.delta.add(1, b, 2);
		aut.delta.add(4, b, 2);
		aut.delta.add(3, a, 3);
		aut.delta.add(3, b, 3);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK(cmpl.num_of_states() == 4);
		CHECK(cmpl.delta.num_of_transitions() == 8);
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{a}));
		CHECK(cmpl.is_in_lang(Word{b}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a, b}));
		CHECK(cmpl.is_in_lang(Word{a, b, b}));
	}

	SECTION("nondeterministic automaton with epsilon transitions") {
		// EPSILON is a foreign symbol: the macrostates never contain a state reached only over epsilon, like a
		//  determinization restricted to {a, b} would behave.
		aut = Nfa(3);
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, EPSILON, 2);
		aut.delta.add(0, a, 1);
		aut.delta.add(0, a, 2);
		aut.delta.add(1, b, 2);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK(cmpl.is_in_lang(Word{})); // Without reading a symbol, the final state 2 is reached only over epsilon.
		CHECK(cmpl.is_in_lang(Word{b}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a, b}));
	}

	SECTION("nondeterministic automaton whose language is universal") {
		// Every macrostate contains an original final state, so the complement is empty.
		aut = Nfa(2);
		aut.initial = {0, 1};
		aut.final = {0, 1};
		aut.delta.add(0, a, 0);
		aut.delta.add(0, b, 0);
		aut.delta.add(1, a, 0);
		aut.delta.add(1, a, 1);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_lang_empty());
	}

	SECTION("nondeterministic automaton with no initial state") {
		aut = Nfa(2);
		aut.initial = {};
		aut.final = {1};
		aut.delta.add(0, a, 1);

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(are_equivalent(cmpl, builder::create_sigma_star_nfa(alph_ptr), &alph));
	}

	SECTION("nondeterministic automaton with a sparse alphabet") {
		// Alphabet with gaps; the complement must be complete over {0, 5, 100}.
		const OrdVector<Symbol> sparse_symbols{0, 5, 100};
		aut = Nfa(3);
		aut.initial = {0, 1};
		aut.final = {2};
		aut.delta.add(0, 0, 2);
		aut.delta.add(1, 5, 2);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, sparse_symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_complete(sparse_symbols));
		CHECK(are_equivalent(cmpl, reference_complement(aut, sparse_symbols)));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{100}));
		CHECK_FALSE(cmpl.is_in_lang(Word{0}));
		CHECK_FALSE(cmpl.is_in_lang(Word{5}));
		CHECK(cmpl.is_in_lang(Word{0, 0}));
	}

	SECTION("nondeterministic automaton with foreign symbols") {
		// Determinization has to ignore 'z' instead of building the macrostates behind it.
		constexpr Symbol z{25};
		aut = Nfa(4);
		aut.initial = {0, 1};
		aut.final = {3};
		aut.delta.add(0, a, 2);
		aut.delta.add(0, z, 2);
		aut.delta.add(1, a, 3);
		aut.delta.add(1, z, 3);
		aut.delta.add(2, b, 3);
		REQUIRE(!aut.is_deterministic());

		cmpl = complement(aut, symbols, {{"algorithm", "classical"}});
		CHECK(cmpl.delta.get_used_symbols() == symbols);
		CHECK(are_equivalent(cmpl, reference_complement(aut, symbols), &alph));
		CHECK_FALSE(cmpl.is_in_lang(Word{a}));
		CHECK_FALSE(cmpl.is_in_lang(Word{a, b}));
		CHECK_FALSE(cmpl.is_in_lang(Word{z}));
		CHECK(cmpl.is_in_lang(Word{}));
		CHECK(cmpl.is_in_lang(Word{b}));
	}

	SECTION("empty language") {
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {};
		aut.delta.add(0, a, 1);
		aut.delta.add(1, b, 0);
		REQUIRE(aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(are_equivalent(cmpl, builder::create_sigma_star_nfa(alph_ptr), &alph));

		// Brzozowski reuses the single state of the minimized automaton as the sink instead of adding a second one.
		const Nfa cmpl_brzozowski{complement(aut, alph, {{"algorithm", "brzozowski"}})};
		CHECK(cmpl_brzozowski.num_of_states() == 1);
		CHECK(are_equivalent(cmpl_brzozowski, builder::create_sigma_star_nfa(alph_ptr), &alph));
	}

	SECTION("universal language") {
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {0, 1};
		aut.delta.add(0, a, 1);
		aut.delta.add(0, b, 0);
		aut.delta.add(1, a, 0);
		aut.delta.add(1, b, 1);
		REQUIRE(aut.is_deterministic());

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(cmpl.is_lang_empty());
	}

	SECTION("no initial state") {
		aut = Nfa(2);
		aut.initial = {};
		aut.final = {1};
		aut.delta.add(0, a, 1);

		cmpl = complement(aut, alph, {{"algorithm", "classical"}});
		CHECK(cmpl.is_deterministic());
		CHECK(are_equivalent(cmpl, builder::create_sigma_star_nfa(alph_ptr), &alph));
	}

	SECTION("a deterministic input still obeys the requested algorithm") {
		// All nonempty words. The states 1 and 2 are equivalent, so only minimization collapses them.
		aut = Nfa(3);
		aut.initial = {0};
		aut.final = {1, 2};
		aut.delta.add(0, a, 1);
		aut.delta.add(0, b, 2);
		aut.delta.add(1, a, 1);
		aut.delta.add(1, b, 1);
		aut.delta.add(2, a, 2);
		aut.delta.add(2, b, 2);
		REQUIRE(aut.is_deterministic());

		const Nfa cmpl_classical{complement(aut, alph, {{"algorithm", "classical"}})};
		const Nfa cmpl_brzozowski{complement(aut, alph, {{"algorithm", "brzozowski"}})};
		CHECK(are_equivalent(cmpl_classical, cmpl_brzozowski, &alph));
		CHECK(cmpl_brzozowski.num_of_states() < cmpl_classical.num_of_states());
		CHECK(cmpl_brzozowski.is_in_lang(Word{}));
		CHECK_FALSE(cmpl_brzozowski.is_in_lang(Word{a}));

		CHECK_THROWS_WITH(
			complement(aut, alph, ParameterMap{}),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_THROWS_WITH(
			complement(aut, alph, {{"algorithm", "unknown"}}),
			Catch::Matchers::ContainsSubstring("unknown value of the \"algorithm\" key")
		);
	}

	SECTION("rvalue overload") {
		// Words ending with 'a'.
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, a, 1);
		aut.delta.add(1, a, 1);
		aut.delta.add(1, b, 0);
		REQUIRE(aut.is_deterministic());

		CHECK(are_equivalent(
			complement(Nfa{aut}, symbols, {{"algorithm", "classical"}}),
			complement(aut, symbols, {{"algorithm", "classical"}}), &alph
		));
		CHECK(are_equivalent(
			complement(Nfa{aut}, symbols, {{"algorithm", "brzozowski"}}),
			complement(aut, symbols, {{"algorithm", "brzozowski"}}), &alph
		));
		// The in-place fast path must not swallow the parameter validation either.
		CHECK_THROWS_WITH(
			complement(Nfa{aut}, symbols, ParameterMap{}),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_THROWS_WITH(
			complement(Nfa{aut}, symbols, {{"algorithm", "unknown"}}),
			Catch::Matchers::ContainsSubstring("unknown value of the \"algorithm\" key")
		);
	}

} // }}}

namespace {

Nfa make_random_dfa_for_lang_difference(std::mt19937& rng, size_t num_of_states, size_t num_of_symbols) {
	Nfa dfa{};
	dfa.add_state(static_cast<State>(num_of_states - 1));
	dfa.initial = {0};
	std::uniform_int_distribution<State> target_dist(0, static_cast<State>(num_of_states) - 1);
	std::uniform_real_distribution<> presence_dist(0.0, 1.0);
	for (State state = 0; state < num_of_states; ++state) {
		for (Symbol symbol = 0; symbol < num_of_symbols; ++symbol) {
			if (presence_dist(rng) < 0.5) { dfa.delta.add(state, symbol, target_dist(rng)); }
		}
	}
	dfa.final = {target_dist(rng)};
	return dfa;
}

} // namespace

TEST_CASE("mata::nfa::lang_difference() on random DFAs agrees with the generic subset construction") {
	std::mt19937 rng(1'234);
	for (size_t round = 0; round < 50; ++round) {
		const size_t included_states{6 + (round % 6) * 3};
		const size_t excluded_states{6 + ((round + 2) % 6) * 3};
		const size_t num_of_symbols{2 + (round % 3)};

		Nfa included{make_random_dfa_for_lang_difference(rng, included_states, num_of_symbols)};
		Nfa excluded{make_random_dfa_for_lang_difference(rng, excluded_states, num_of_symbols)};
		CAPTURE(round, included_states, excluded_states, num_of_symbols);

		const Nfa kernel_result{lang_difference(included, excluded)};

		// Force the generic path by duplicating each initial state with a copy of its delta.
		Nfa included_generic{included};
		Nfa excluded_generic{excluded};
		const State included_extra{included_generic.add_state()};
		const State excluded_extra{excluded_generic.add_state()};
		included_generic.initial.insert(included_extra);
		excluded_generic.initial.insert(excluded_extra);
		const StatePost& included_post{included.delta[*included.initial.begin()]};
		for (const auto& symbol_post : included_post) {
			for (const State target : symbol_post.targets) {
				included_generic.delta.add(included_extra, symbol_post.symbol, target);
			}
		}
		const StatePost& excluded_post{excluded.delta[*excluded.initial.begin()]};
		for (const auto& symbol_post : excluded_post) {
			for (const State target : symbol_post.targets) {
				excluded_generic.delta.add(excluded_extra, symbol_post.symbol, target);
			}
		}
		const Nfa generic_result{lang_difference(included_generic, excluded_generic)};

		CHECK(are_equivalent(kernel_result, generic_result));
		CHECK(are_equivalent(generic_result, kernel_result));
	}

	SECTION("get_word_from_lang_difference() early-stops on DFAs") {
		for (size_t round = 0; round < 20; ++round) {
			Nfa included{make_random_dfa_for_lang_difference(rng, 10 + (round % 5), 2)};
			Nfa excluded{make_random_dfa_for_lang_difference(rng, 10 + ((round + 1) % 5), 2)};
			const std::optional<mata::Word> witness{get_word_from_lang_difference(included, excluded)};
			if (witness.has_value()) {
				CHECK(included.is_in_lang(mata::Run{witness.value()}));
				CHECK(!excluded.is_in_lang(mata::Run{witness.value()}));
			} else {
				CHECK(lang_difference(included, excluded).is_lang_empty());
			}
		}
	}
}

TEST_CASE("mata::nfa::lang_difference() with a zero-target symbol post and no transitions") {
	Nfa included{};
	included.initial.insert(0);
	included.final.insert(1);
	included.delta.add(0, 'a', 1);
	Nfa excluded{};
	excluded.initial.insert(0);
	// Stored, but no transition: the excluded side has no successor over 'a'.
	excluded.delta.mutable_state_post(0).push_back(SymbolPost{'a'});
	CHECK(!excluded.is_deterministic());
	const Nfa result{lang_difference(included, excluded)};
	CHECK(result.is_in_lang(mata::Run{{'a'}}));
}
