/** @file
 * @brief Tests for membership, enumeration and insertion of words in NFAs.
 */

#include <array>
#include <memory>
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

TEST_CASE("mata::nfa::Nfa::is_in_lang() unique-run fast path") {
	Nfa aut(3);
	aut.initial = {0};
	aut.final = {2};

	SECTION("deterministic automaton accepts and rejects correctly") {
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		CHECK(aut.is_in_lang(Run{{'a', 'b'}}));
		CHECK(!aut.is_in_lang(Run{{'a'}}));
		CHECK(!aut.is_in_lang(Run{{'a', 'c'}}));
		CHECK(!aut.is_in_lang(Run{{'b', 'b'}}));
		CHECK(!aut.is_in_lang(Run{{}}));
	}

	SECTION("nondeterministic post falls back to the generic algorithm") {
		aut = Nfa(4);
		aut.initial = {0};
		aut.final = {3};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(2, 'b', 3);
		CHECK(aut.is_in_lang(Run{{'a', 'b'}}));
		CHECK(!aut.is_in_lang(Run{{'a'}}));
		CHECK(!aut.is_in_lang(Run{{'b'}}));
		// Empty language.
		aut.final = utils::SparseSet<State>{};
		CHECK(!aut.is_in_lang(Run{{'a', 'b'}}));
	}

	SECTION("nondeterministic post after a unique prefix continues from the state reached") {
		aut = Nfa(5);
		aut.initial = {0};
		aut.final = {4};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 4);
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(3, 'b', 4);
		CHECK(aut.is_in_lang(Run{{'a', 'a', 'b'}}));
		CHECK(!aut.is_in_lang(Run{{'a', 'b'}}));
		CHECK(!aut.is_in_lang(Run{{'a', 'a'}}));
		CHECK(!aut.is_in_lang(Run{{'a', 'a', 'b', 'b'}}));
	}

	SECTION("several initial states use the generic algorithm") {
		aut = Nfa(4);
		aut.initial = {0, 1};
		aut.final = {3};
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'a', 3);
		CHECK(aut.is_in_lang(Run{{'a'}}));
	}

	SECTION("prefix matching keeps the generic algorithm") {
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(2, 'c', 2);
		CHECK(aut.is_in_lang(Run{{'a', 'b', 'c'}}, false, true));
		CHECK(!aut.is_in_lang(Run{{'b'}}, false, true));
	}

	SECTION("epsilon mode keeps the generic algorithm") {
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, 'a', 2);
		CHECK(aut.is_in_lang(Run{{'a'}}, true));
		CHECK(!aut.is_in_lang(Run{{'a'}}));
	}
}

TEST_CASE("mata::nfa::Nfa::is_in_lang()") {
	SECTION("without epsilon transitions") {
		SECTION("empty language") {
			Nfa nfa{};
			CHECK(!nfa.is_in_lang(Word{}));
		}

		SECTION("epsilon language") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {0};
			CHECK(nfa.is_in_lang(Word{}));
		}

		SECTION("ab in ab|ac") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(0, 'a', 3);
			nfa.delta.add(3, 'c', 4);
			nfa.final = {2, 4};

			CHECK(nfa.is_in_lang(Word{'a', 'b'}));
		}

		SECTION("ab not in abcd") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(2, 'c', 3);
			nfa.delta.add(3, 'd', 4);
			nfa.final = {4};

			CHECK(!nfa.is_in_lang(Word{'a', 'b'}));
		}
	}

	SECTION("with epsilon transitions") {
		SECTION("empty language") {
			Nfa nfa{};
			CHECK(!nfa.is_in_lang(Word{}, true));
		}

		SECTION("epsilon language") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {0};
			CHECK(nfa.is_in_lang(Word{}, true));
		}

		SECTION("epsilon language 2") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {6};
			nfa.delta.add(0, EPSILON, 0);
			nfa.delta.add(1, EPSILON, 1);
			nfa.delta.add(2, EPSILON, 2);
			nfa.delta.add(3, EPSILON, 3);
			nfa.delta.add(4, EPSILON, 4);
			nfa.delta.add(5, EPSILON, 5);
			nfa.delta.add(6, EPSILON, 6);
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(3, EPSILON, 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(5, EPSILON, 6);
			nfa.delta.add(4, EPSILON, 2);
			nfa.delta.add(5, EPSILON, 3);
			nfa.delta.add(6, EPSILON, 0);

			CHECK(nfa.is_in_lang(Word{}, true));
		}

		SECTION("ab in ab|ac with EPSILON at the beginning") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, 'a', 2);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(0, EPSILON, 4);
			nfa.delta.add(4, 'a', 5);
			nfa.delta.add(5, 'c', 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang(Word{'a', 'b'}, true));
		}

		SECTION("ab in ab|ac with EPSILON in the middle") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(0, 'a', 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(5, 'c', 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang(Word{'a', 'b'}, true));
		}

		SECTION("ab in ab|cd with EPSILON at the end") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(0, 'c', 4);
			nfa.delta.add(4, 'd', 5);
			nfa.delta.add(5, EPSILON, 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang(Word{'a', 'b'}, true));
		}

		SECTION("ab in ab|cd with EPSILON interleaving") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, 'a', 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(3, 'b', 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(0, EPSILON, 6);
			nfa.delta.add(6, 'c', 7);
			nfa.delta.add(7, EPSILON, 8);
			nfa.delta.add(8, 'd', 9);
			nfa.delta.add(9, EPSILON, 10);
			nfa.final = {5, 10};

			CHECK(nfa.is_in_lang(Word{'a', 'b'}, true));
		}

		SECTION("complex ab, abc, abxxy") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(1, 'x', 3);
			nfa.delta.add(2, EPSILON, 4);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(3, 'y', 5);
			nfa.delta.add(3, EPSILON, 1);
			nfa.delta.add(4, EPSILON, 1);
			nfa.delta.add(4, EPSILON, 4);
			nfa.delta.add(4, 'b', 6);
			nfa.delta.add(5, 'c', 7);
			nfa.delta.add(6, EPSILON, 5);
			nfa.final = {5, 7};
			CHECK(nfa.is_in_lang(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang(Word{'a', 'b', 'c'}, true));
			CHECK(nfa.is_in_lang(Word{'a', 'b', 'x', 'x', 'y'}, true));
			CHECK(!nfa.is_in_lang(Word{}, true));
			CHECK(!nfa.is_in_lang(Word{'a'}, true));
		}
	}
}

TEST_CASE("mata::nfa::Nfa::is_in_lang_prefix()") {
	SECTION("without epsilon transitions") {
		SECTION("empty language") {
			Nfa nfa{};
			CHECK(!nfa.is_in_lang_prefix(Word{}));
			CHECK(!nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}));
		}

		SECTION("epsilon language") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {0};
			CHECK(nfa.is_in_lang_prefix(Word{}));
			CHECK(nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}));
		}

		SECTION("ab in ab|ac") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(0, 'a', 3);
			nfa.delta.add(3, 'c', 4);
			nfa.final = {2, 4};

			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}));
		}

		SECTION("ab not in abcd") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(2, 'c', 3);
			nfa.delta.add(3, 'd', 4);
			nfa.final = {4};

			CHECK(!nfa.is_in_lang_prefix(Word{'a', 'b'}));
			CHECK(!nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'c', 'd', 'e'}));
		}
	}

	SECTION("with epsilon transitions") {
		SECTION("empty language") {
			Nfa nfa{};
			CHECK(!nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}, true));
		}

		SECTION("epsilon language") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {0};
			CHECK(nfa.is_in_lang_prefix(Word{}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}, true));
		}

		SECTION("epsilon language 2") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.final = {6};
			nfa.delta.add(0, EPSILON, 0);
			nfa.delta.add(1, EPSILON, 1);
			nfa.delta.add(2, EPSILON, 2);
			nfa.delta.add(3, EPSILON, 3);
			nfa.delta.add(4, EPSILON, 4);
			nfa.delta.add(5, EPSILON, 5);
			nfa.delta.add(6, EPSILON, 6);
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(3, EPSILON, 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(5, EPSILON, 6);
			nfa.delta.add(4, EPSILON, 2);
			nfa.delta.add(5, EPSILON, 3);
			nfa.delta.add(6, EPSILON, 0);

			CHECK(nfa.is_in_lang_prefix(Word{}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}, true));
		}

		SECTION("ab in ab|ac with EPSILON at the beginning") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, 'a', 2);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(0, EPSILON, 4);
			nfa.delta.add(4, 'a', 5);
			nfa.delta.add(5, 'c', 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}, true));
		}

		SECTION("ab in ab|ac with EPSILON in the middle") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(0, 'a', 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(5, 'c', 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}, true));
		}

		SECTION("ab in ab|cd with EPSILON at the end") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, 'b', 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(0, 'c', 4);
			nfa.delta.add(4, 'd', 5);
			nfa.delta.add(5, EPSILON, 6);
			nfa.final = {3, 6};

			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}, true));
		}

		SECTION("ab in ab|cd with EPSILON interleaving") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, EPSILON, 1);
			nfa.delta.add(1, 'a', 2);
			nfa.delta.add(2, EPSILON, 3);
			nfa.delta.add(3, 'b', 4);
			nfa.delta.add(4, EPSILON, 5);
			nfa.delta.add(0, EPSILON, 6);
			nfa.delta.add(6, 'c', 7);
			nfa.delta.add(7, EPSILON, 8);
			nfa.delta.add(8, 'd', 9);
			nfa.delta.add(9, EPSILON, 10);
			nfa.final = {5, 10};

			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}, true));
		}

		SECTION("complex ab, abc, abxxy") {
			Nfa nfa{};
			nfa.initial = {0};
			nfa.delta.add(0, 'a', 1);
			nfa.delta.add(1, EPSILON, 2);
			nfa.delta.add(1, 'x', 3);
			nfa.delta.add(2, EPSILON, 4);
			nfa.delta.add(2, 'b', 3);
			nfa.delta.add(3, 'y', 5);
			nfa.delta.add(3, EPSILON, 1);
			nfa.delta.add(4, EPSILON, 1);
			nfa.delta.add(4, EPSILON, 4);
			nfa.delta.add(4, 'b', 6);
			nfa.delta.add(5, 'c', 7);
			nfa.delta.add(6, EPSILON, 5);
			nfa.final = {5, 7};
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'x', 'x', 'y'}, true));
			CHECK(!nfa.is_in_lang_prefix(Word{}, true));
			CHECK(!nfa.is_in_lang_prefix(Word{'a'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'd', 'e'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'c', 'c', 'd', 'e'}, true));
			CHECK(nfa.is_in_lang_prefix(Word{'a', 'b', 'x', 'x', 'y', 'c', 'd', 'e'}, true));
			CHECK(!nfa.is_in_lang_prefix(Word{'c', 'd', 'e'}, true));
			CHECK(!nfa.is_in_lang_prefix(Word{'a', 'c', 'd', 'e'}, true));
		}
	}
}

TEST_CASE("mata::nfa::is_in_lang_prefix()") { // {{{
	Nfa aut('q' + 1);

	SECTION("empty automaton") {
		Run w;
		w.word = {'a', 'b', 'd'};
		REQUIRE(!aut.is_in_lang_prefix(w));

		w.word = {};
		REQUIRE(!aut.is_in_lang_prefix(w));
	}

	SECTION("automaton accepting only epsilon") {
		aut.initial.insert('q');
		aut.final.insert('q');

		Run w;
		w.word = {};
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = {'a', 'b'};
		REQUIRE(aut.is_in_lang_prefix(w));
	}

	SECTION("small automaton") {
		FILL_WITH_AUT_B(aut);

		Run w;
		w.word = {'b', 'a'};
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = {};
		REQUIRE(!aut.is_in_lang_prefix(w));

		w.word = {'c', 'b', 'a'};
		REQUIRE(!aut.is_in_lang_prefix(w));

		w.word = {'c', 'b', 'a', 'a'};
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = {'a', 'a'};
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = {'c', 'b', 'b', 'a', 'c', 'b'};
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = Word(100'000, 'a');
		REQUIRE(aut.is_in_lang_prefix(w));

		w.word = Word(100'000, 'b');
		REQUIRE(!aut.is_in_lang_prefix(w));
	}
} // }}}

#if MATA_HAS_GENERATOR_SUPPORT
TEST_CASE("mata::nfa::Nfa::get_words") {
	// get_words_lazy() must agree with get_words() exactly for every (aut, max_length), just yielded one word at a
	//  time instead of computed up front.
	const auto CHECK_WORDS = [](const Nfa& aut, const size_t max_length, const std::set<mata::Word>& expected) {
		CHECK(aut.get_words(max_length) == expected);
		std::set<mata::Word> lazy_result;
		for (mata::Word&& word : aut.get_words_lazy(max_length)) { lazy_result.insert(std::move(word)); }
		CHECK(lazy_result == expected);
	};

	SECTION("empty") {
		Nfa aut;
		CHECK_WORDS(aut, 0, std::set<mata::Word>());
		CHECK_WORDS(aut, 1, std::set<mata::Word>());
		CHECK_WORDS(aut, 5, std::set<mata::Word>());
	}

	SECTION("empty word") {
		Nfa aut(1, {0}, {0});
		CHECK_WORDS(aut, 0, std::set<mata::Word>{{}});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{{}});
		CHECK_WORDS(aut, 5, std::set<mata::Word>{{}});
	}

	SECTION("noodle - one final") {
		Nfa aut(3, {0}, {2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK_WORDS(aut, 0, std::set<mata::Word>{});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{});
		CHECK_WORDS(aut, 2, std::set<mata::Word>{{0, 1}});
		CHECK_WORDS(aut, 3, std::set<mata::Word>{{0, 1}});
		CHECK_WORDS(aut, 5, std::set<mata::Word>{{0, 1}});
	}

	SECTION("noodle - two finals") {
		Nfa aut(3, {0}, {1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK_WORDS(aut, 0, std::set<mata::Word>{});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{{0}});
		CHECK_WORDS(aut, 2, std::set<mata::Word>{{0}, {0, 1}});
		CHECK_WORDS(aut, 3, std::set<mata::Word>{{0}, {0, 1}});
		CHECK_WORDS(aut, 5, std::set<mata::Word>{{0}, {0, 1}});
	}

	SECTION("noodle - three finals") {
		Nfa aut(3, {0}, {0, 1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK_WORDS(aut, 0, std::set<mata::Word>{{}});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{{}, {0}});
		CHECK_WORDS(aut, 2, std::set<mata::Word>{{}, {0}, {0, 1}});
		CHECK_WORDS(aut, 3, std::set<mata::Word>{{}, {0}, {0, 1}});
		CHECK_WORDS(aut, 5, std::set<mata::Word>{{}, {0}, {0, 1}});
	}

	SECTION("more complex") {
		Nfa aut(6, {0, 1}, {1, 3, 4, 5});
		aut.delta.add(0, 0, 3);
		aut.delta.add(3, 1, 4);
		aut.delta.add(0, 2, 2);
		aut.delta.add(3, 3, 2);
		aut.delta.add(1, 4, 2);
		aut.delta.add(2, 5, 5);
		CHECK_WORDS(aut, 0, std::set<mata::Word>{{}});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{{}, {0}});
		CHECK_WORDS(aut, 2, std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}});
		CHECK_WORDS(aut, 3, std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
		CHECK_WORDS(aut, 4, std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
		CHECK_WORDS(aut, 5, std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
	}

	SECTION("cycle") {
		Nfa aut(6, {0, 1}, {0, 1});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 0);
		CHECK_WORDS(aut, 0, std::set<mata::Word>{{}});
		CHECK_WORDS(aut, 1, std::set<mata::Word>{{}, {0}, {1}});
		CHECK_WORDS(aut, 2, std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}});
		CHECK_WORDS(aut, 3, std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}, {0, 1, 0}, {1, 0, 1}});
		CHECK_WORDS(
			aut, 4, std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}, {0, 1, 0}, {1, 0, 1}, {0, 1, 0, 1}, {1, 0, 1, 0}}
		);
		CHECK_WORDS(
			aut, 5,
			std::set<mata::Word>{
				{},
				{0},
				{1},
				{0, 1},
				{1, 0},
				{0, 1, 0},
				{1, 0, 1},
				{0, 1, 0, 1},
				{1, 0, 1, 0},
				{0, 1, 0, 1, 0},
				{1, 0, 1, 0, 1}
			}
		);
	}

	// The cycle above makes the language infinite; get_words() with an unbounded max_length would never return,
	//  but get_words_lazy() can still be iterated and stopped early.
	SECTION("cycle - early exit on unbounded max_length") {
		Nfa aut(6, {0, 1}, {0, 1});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 0);

		// Words come in shortlex order, so the cycles do not hide the other words of the same length.
		std::vector<mata::Word> first_words;
		for (mata::Word&& word : aut.get_words_lazy()) {
			first_words.push_back(std::move(word));
			if (first_words.size() == 3) { break; }
		}
		CHECK(first_words == std::vector<mata::Word>{{}, {0}, {1}});
	}
}

TEST_CASE("mata::nfa::Nfa::get_words_lazy() - infinite branches do not starve other words") {
	constexpr mata::Symbol a{0}, b{1}, c{2};

	SECTION("a branch that cannot be accepted") {
		// The loop on state 1 is never accepted; the only word, b, must come out, and the generator must end.
		Nfa aut(3, {0, 1}, {2});
		aut.delta.add(0, b, 2);
		aut.delta.add(1, a, 1);

		std::vector<mata::Word> words;
		for (mata::Word&& word : aut.get_words_lazy()) { words.push_back(std::move(word)); }
		CHECK(words == std::vector<mata::Word>{{b}});
	}

	SECTION("an infinite branch that can be accepted") {
		// Every branch reaches a final state, but a, aa, aaa, ... are never accepted themselves; b must still come
		//  out before the infinite language a*c is explored.
		Nfa aut(3, {0, 1}, {2});
		aut.delta.add(0, b, 2);
		aut.delta.add(1, a, 1);
		aut.delta.add(1, c, 2);

		std::vector<mata::Word> first_words;
		for (mata::Word&& word : aut.get_words_lazy()) {
			first_words.push_back(std::move(word));
			if (first_words.size() == 4) { break; }
		}
		CHECK(first_words == std::vector<mata::Word>{{b}, {c}, {a, c}, {a, a, c}});
	}
}

TEST_CASE("mata::nfa::Nfa::get_words_lazy() after the automaton is gone") {
	const auto get_automaton{[] {
		Nfa aut{2, {0}, {1}};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 1);
		return aut;
	}};
	std::vector<Word> words{};

	SECTION("Temporary automaton") {
		for (const Word& word : get_automaton().get_words_lazy(3)) { words.push_back(word); }
	}

	SECTION("Automaton changed between the words of a script") {
		Nfa aut{get_automaton()};
		const std::unique_ptr<mata::utils::LazyWordGenerator> generator{
			mata::nfa::plumbing::get_words_lazy_ptr(aut, 3)
		};
		while (!generator->done()) {
			words.push_back(generator->next());
			aut.clear();
		}
	}

	CHECK(words == std::vector<Word>{{'a'}, {'a', 'b'}, {'a', 'b', 'b'}});
}

#else
TEST_CASE("mata::nfa::Nfa::get_words") {
	SECTION("empty") {
		Nfa aut;
		CHECK(aut.get_words(0) == std::set<mata::Word>());
		CHECK(aut.get_words(1) == std::set<mata::Word>());
		CHECK(aut.get_words(5) == std::set<mata::Word>());
	}

	SECTION("empty word") {
		Nfa aut(1, {0}, {0});
		CHECK(aut.get_words(0) == std::set<mata::Word>{{}});
		CHECK(aut.get_words(1) == std::set<mata::Word>{{}});
		CHECK(aut.get_words(5) == std::set<mata::Word>{{}});
	}

	SECTION("noodle - one final") {
		Nfa aut(3, {0}, {2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_words(0) == std::set<mata::Word>{});
		CHECK(aut.get_words(1) == std::set<mata::Word>{});
		CHECK(aut.get_words(2) == std::set<mata::Word>{{0, 1}});
		CHECK(aut.get_words(3) == std::set<mata::Word>{{0, 1}});
		CHECK(aut.get_words(5) == std::set<mata::Word>{{0, 1}});
	}

	SECTION("noodle - two finals") {
		Nfa aut(3, {0}, {1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_words(0) == std::set<mata::Word>{});
		CHECK(aut.get_words(1) == std::set<mata::Word>{{0}});
		CHECK(aut.get_words(2) == std::set<mata::Word>{{0}, {0, 1}});
		CHECK(aut.get_words(3) == std::set<mata::Word>{{0}, {0, 1}});
		CHECK(aut.get_words(5) == std::set<mata::Word>{{0}, {0, 1}});
	}

	SECTION("noodle - three finals") {
		Nfa aut(3, {0}, {0, 1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_words(0) == std::set<mata::Word>{{}});
		CHECK(aut.get_words(1) == std::set<mata::Word>{{}, {0}});
		CHECK(aut.get_words(2) == std::set<mata::Word>{{}, {0}, {0, 1}});
		CHECK(aut.get_words(3) == std::set<mata::Word>{{}, {0}, {0, 1}});
		CHECK(aut.get_words(5) == std::set<mata::Word>{{}, {0}, {0, 1}});
	}

	SECTION("more complex") {
		Nfa aut(6, {0, 1}, {1, 3, 4, 5});
		aut.delta.add(0, 0, 3);
		aut.delta.add(3, 1, 4);
		aut.delta.add(0, 2, 2);
		aut.delta.add(3, 3, 2);
		aut.delta.add(1, 4, 2);
		aut.delta.add(2, 5, 5);
		CHECK(aut.get_words(0) == std::set<mata::Word>{{}});
		CHECK(aut.get_words(1) == std::set<mata::Word>{{}, {0}});
		CHECK(aut.get_words(2) == std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}});
		CHECK(aut.get_words(3) == std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
		CHECK(aut.get_words(4) == std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
		CHECK(aut.get_words(5) == std::set<mata::Word>{{}, {0}, {0, 1}, {2, 5}, {4, 5}, {0, 3, 5}});
	}

	SECTION("cycle") {
		Nfa aut(6, {0, 1}, {0, 1});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 0);
		CHECK(aut.get_words(0) == std::set<mata::Word>{{}});
		CHECK(aut.get_words(1) == std::set<mata::Word>{{}, {0}, {1}});
		CHECK(aut.get_words(2) == std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}});
		CHECK(aut.get_words(3) == std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}, {0, 1, 0}, {1, 0, 1}});
		CHECK(
			aut.get_words(4) ==
			std::set<mata::Word>{{}, {0}, {1}, {0, 1}, {1, 0}, {0, 1, 0}, {1, 0, 1}, {0, 1, 0, 1}, {1, 0, 1, 0}}
		);
		CHECK(
			aut.get_words(5) == std::set<mata::Word>{
									{},
									{0},
									{1},
									{0, 1},
									{1, 0},
									{0, 1, 0},
									{1, 0, 1},
									{0, 1, 0, 1},
									{1, 0, 1, 0},
									{0, 1, 0, 1, 0},
									{1, 0, 1, 0, 1}
								}
		);
	}
}
#endif // MATA_HAS_GENERATOR_SUPPORT

TEST_CASE("mata::nfa::Nfa::get_words() - diamond chain") {
	// A chain of k "diamonds": each diamond spells 'a' and then 'b' through one of two middle states, so the whole
	//  automaton accepts the single word (ab)^k while having 2^k accepting paths. Enumerating paths (which is what
	//  get_words() used to do) is exponential in k here; the search over words visits one macrostate per prefix.
	constexpr size_t k{40};
	Nfa aut{3 * k + 1, {0}, {3 * k}};
	for (State i{0}; i < k; ++i) {
		aut.delta.add(3 * i, 'a', 3 * i + 1);
		aut.delta.add(3 * i, 'a', 3 * i + 2);
		aut.delta.add(3 * i + 1, 'b', 3 * (i + 1));
		aut.delta.add(3 * i + 2, 'b', 3 * (i + 1));
	}

	mata::Word word_expected;
	for (size_t i{0}; i < k; ++i) {
		word_expected.push_back('a');
		word_expected.push_back('b');
	}
	const std::set<mata::Word> words_expected{word_expected};

	CHECK(aut.get_words(2 * k) == words_expected);
	CHECK(aut.get_words(aut.num_of_states()) == words_expected);
#if MATA_HAS_GENERATOR_SUPPORT
	std::set<mata::Word> words_lazy;
	for (mata::Word&& word : aut.get_words_lazy(2 * k)) { words_lazy.insert(std::move(word)); }
	CHECK(words_lazy == words_expected);
#endif // MATA_HAS_GENERATOR_SUPPORT
}

TEST_CASE("mata::nfa::Nfa::get_word()") {
	SECTION("empty") {
		Nfa aut;
		CHECK(aut.get_word(0) == std::nullopt);
	}

	SECTION("empty word") {
		Nfa aut(1, {0}, {0});
		CHECK(aut.get_word() == Word{});
	}

	SECTION("noodle - one final") {
		Nfa aut(3, {0}, {2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_word() == Word{0, 1});
	}

	SECTION("noodle - two finals") {
		Nfa aut(3, {0}, {1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_word() == Word{0});
	}

	SECTION("noodle - three finals") {
		Nfa aut(3, {0}, {0, 1, 2});
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 2);
		CHECK(aut.get_word() == Word{});
	}

	SECTION("more complex initial final") {
		Nfa aut(6, {0, 1}, {1, 3, 4, 5});
		aut.delta.add(0, 0, 3);
		aut.delta.add(3, 1, 4);
		aut.delta.add(0, 2, 2);
		aut.delta.add(3, 3, 2);
		aut.delta.add(1, 4, 2);
		aut.delta.add(2, 5, 5);
		CHECK(aut.get_word() == Word{});
	}

	SECTION("more complex") {
		Nfa aut(6, {0, 1}, {5});
		aut.delta.add(0, 0, 3);
		aut.delta.add(3, 1, 4);
		aut.delta.add(0, 2, 2);
		aut.delta.add(3, 3, 2);
		aut.delta.add(1, 4, 2);
		aut.delta.add(2, 5, 5);
		CHECK(aut.get_word() == Word{0, 3, 5});
	}

	SECTION("cycle") {
		Nfa aut(6, {0, 2}, {4});
		aut.delta.add(2, 2, 3);
		aut.delta.add(3, 3, 2);
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 1, 4);
		CHECK(aut.get_word() == Word{0, 1});
	}

	SECTION("epsilons") {
		Nfa aut(6, {0, 2}, {4});
		aut.delta.add(2, 2, 3);
		aut.delta.add(3, 3, 2);
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, 1, 4);
		CHECK(aut.get_word() == Word{1});
	}

	SECTION("Complex automaton with self loops, epsilons, and nonterminating states") {
		Nfa aut{};
		aut.initial = {0};
		aut.final = {4};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(0, 'b', 2);
		aut.delta.add(2, EPSILON, 3);
		aut.delta.add(2, EPSILON, 1);
		aut.delta.add(2, 'a', 0);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(3, 'c', 4);
		aut.delta.add(4, 'a', 4);
		CHECK(aut.get_word() == Word{'b', 'c'});
	}

	SECTION("Complex automaton with self loops, epsilons, and nonterminating states, one separate final") {
		Nfa aut{};
		aut.initial = {0, 6};
		aut.final = {7};
		aut.delta.add(6, 'd', 7);
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(0, 'b', 2);
		aut.delta.add(2, EPSILON, 3);
		aut.delta.add(2, EPSILON, 1);
		aut.delta.add(2, 'a', 0);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(3, 'c', 4);
		aut.delta.add(4, 'a', 4);
		CHECK(aut.get_word() == Word{'d'});
	}

	SECTION("Break after finding the first final without iterating over other initial states") {
		Nfa aut{};
		aut.initial = {0, 1};
		aut.final = {4, 5};
		aut.delta.add(0, 'a', 2);
		aut.delta.add(2, 'c', 4);
		aut.delta.add(1, 'd', 3);
		aut.delta.add(3, 'd', 5);
		CHECK(aut.get_word() == Word{'a', 'c'});
	}

	SECTION("Complex automaton with self loops, epsilons, and nonterminating states, no reachable final") {
		Nfa aut{};
		aut.initial = {0};
		aut.final = {6};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(0, 'b', 2);
		aut.delta.add(2, EPSILON, 3);
		aut.delta.add(2, EPSILON, 1);
		aut.delta.add(2, 'a', 0);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(3, 'c', 4);
		aut.delta.add(4, 'a', 4);
		CHECK(!aut.get_word().has_value());
	}

	SECTION("Complex automaton with self loops, epsilons, and nonterminating states, first initial nonterminating") {
		Nfa aut{};
		aut.initial = {1, 2};
		aut.final = {4};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(0, 'b', 2);
		aut.delta.add(2, EPSILON, 3);
		aut.delta.add(2, EPSILON, 1);
		aut.delta.add(2, 'a', 0);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(3, 'c', 4);
		aut.delta.add(4, 'a', 4);
		CHECK(aut.get_word() == Word{'c'});
	}

	SECTION("Complex automaton with self loops, epsilons, and nonterminating states, long nonterminating sequence") {
		Nfa aut{};
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 2);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, EPSILON, 3);
		aut.delta.add(1, 'a', 0);
		aut.delta.add(1, 'a', 1);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(3, 'c', 4);
		aut.delta.add(4, 'a', 4);
		CHECK(aut.get_word() == Word{'b'});
	}
}

TEST_CASE("mata::nfa::Nfa::get_shortest_word()") {
	SECTION("empty language") { CHECK(Nfa{}.get_shortest_word() == std::nullopt); }

	SECTION("initial state is final") {
		const Nfa aut{1, {0}, {0}};
		CHECK(aut.get_shortest_word() == Word{});
	}

	SECTION("a longer epsilon path spells fewer letters") {
		Nfa aut{6, {0}, {4}};
		aut.delta.add(0, 'a', 5);
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, EPSILON, 2);
		aut.delta.add(2, EPSILON, 3);
		aut.delta.add(3, 'a', 4);
		aut.delta.add(5, 'b', 4);
		const auto word{aut.get_shortest_word()};
		REQUIRE(word.has_value());
		CHECK(*word == Word{'a'});
		CHECK(aut.is_in_lang(*word, true));
	}

	SECTION("an epsilon final beats a one-letter final") {
		Nfa aut{3, {0}, {1, 2}};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, EPSILON, 2);
		CHECK(aut.get_shortest_word() == Word{});
	}

	SECTION("an epsilon-only path backtracks to the initial state") {
		Nfa aut{3, {0}, {2}};
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, EPSILON, 2);
		CHECK(aut.get_shortest_word() == Word{});
	}

	SECTION("a custom first epsilon has zero cost") {
		Nfa aut{3, {0}, {1, 2}};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 2);
		CHECK(aut.get_shortest_word('b') == Word{});
	}

	SECTION("without an epsilon boundary all symbols cost one") {
		Nfa aut{3, {0}, {2}};
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, 'a', 2);
		CHECK(aut.get_shortest_word() == Word{'a'});
		CHECK(aut.get_shortest_word(std::nullopt) == Word{EPSILON, 'a'});
	}
}

TEST_CASE("mata::nfa::Nfa::insert_word()") {
	Delta delta;
	delta.add(0, 0, 1);
	delta.add(0, 4, 0);
	delta.add(1, 1, 2);
	delta.add(1, 5, 1);
	delta.add(2, 2, 3);
	delta.add(2, 6, 2);
	delta.add(3, 3, 4);
	delta.add(3, 7, 3);

	Nfa nfa, expected;

	SECTION("Insert 'a'") {
		SECTION("src < tgt") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("src < tgt && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt is not specified") {
			nfa = Nfa(delta, {0});
			State new_tgt = nfa.insert_word(1, {'a'});
			nfa.final.insert(new_tgt);

			expected = Nfa(3, {0}, {2});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);

			CHECK(are_equivalent(nfa, expected));
		}
	}

	SECTION("Insert 'ab'") {
		SECTION("src < tgt") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("src < tgt && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a', 'b'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a', 'b'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a', 'b'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 5);
			expected.delta.add(5, 'b', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a', 'b'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a', 'b'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 5);
			expected.delta.add(5, 'b', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt is not specified") {
			nfa = Nfa(delta, {0});
			State new_tgt = nfa.insert_word(1, {'a', 'b'});
			nfa.final.insert(new_tgt);

			expected = Nfa(4, {0}, {3});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);

			CHECK(are_equivalent(nfa, expected));
		}
	}

	SECTION("Insert 'abcd'") {
		SECTION("src < tgt") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("src < tgt && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(1, {'a', 'b', 'c', 'd'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(1, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a', 'b', 'c', 'd'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt < src && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a', 'b', 'c', 'd'}, 1);
			CHECK(new_tgt == 1);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 1);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(3, {'a', 'b', 'c', 'd'}, 3);
			CHECK(new_tgt == 3);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(3, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 3);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("self-loop && final.contains(tgt)") {
			nfa = Nfa(delta, {0}, {4});
			State new_tgt = nfa.insert_word(4, {'a', 'b', 'c', 'd'}, 4);
			CHECK(new_tgt == 4);

			expected = Nfa(delta, {0}, {4});
			expected.delta.add(4, 'a', 5);
			expected.delta.add(5, 'b', 6);
			expected.delta.add(6, 'c', 7);
			expected.delta.add(7, 'd', 4);

			CHECK(are_equivalent(nfa, expected));
		}

		SECTION("tgt is not specified") {
			nfa = Nfa(delta, {0});
			State new_tgt = nfa.insert_word(1, {'a', 'b', 'c', 'd'});
			nfa.final.insert(new_tgt);

			expected = Nfa(6, {0}, {5});
			expected.delta.add(0, 0, 1);
			expected.delta.add(0, 4, 0);
			expected.delta.add(1, 5, 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);
			expected.delta.add(4, 'd', 5);

			CHECK(are_equivalent(nfa, expected));
		}
	}
}

TEST_CASE("mata::nfa::Nfa::decode_utf8 with epsilon and malformed sequences") {
	SECTION("Epsilon beside a sequence") {
		Nfa aut{6, {0}, {5}};
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(0, EPSILON, 2);
		aut.delta.add(1, 'a', 5);
		aut.delta.add(2, 0xc3, 3);
		aut.delta.add(3, 0xa9, 5);
		const Nfa decoded{aut.decode_utf8()};
		CHECK(decoded.is_in_lang(Word{'a'}, true));
		CHECK(decoded.is_in_lang(Word{0xe9}, true));
	}

	SECTION("Epsilon before a symbol") {
		Nfa aut{3, {0}, {2}};
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, 'a', 2);
		CHECK(aut.decode_utf8().is_identical(aut));
	}

	SECTION("Continuation byte at the start") {
		Nfa aut{5, {0}, {4}};
		aut.delta.add(0, 0x81, 1);
		aut.delta.add(1, 0x90, 2);
		aut.delta.add(2, 0x80, 3);
		aut.delta.add(3, 0x80, 4);
		CHECK_THROWS_AS(aut.decode_utf8(), std::invalid_argument);
	}

	SECTION("No continuation byte") {
		Nfa aut{3, {0}, {2}};
		aut.delta.add(0, 0xc3, 1);
		aut.delta.add(1, 0x29, 2);
		CHECK_THROWS_AS(aut.decode_utf8(), std::invalid_argument);
	}

	SECTION("Symbol above bytes") {
		Nfa aut{2, {0}, {1}};
		aut.delta.add(0, 0x1'00, 1);
		CHECK_THROWS_AS(aut.decode_utf8(), std::invalid_argument);
	}
}

TEST_CASE("mata::nfa::Nfa::get_shortest_accepting_run_from_state() without a way to a final state") {
	Nfa aut{3, {0}, {1}};
	aut.delta.add(0, 'a', 1);
	aut.delta.add(2, 'a', 2);
	const std::vector<State> distances{aut.distances_to_final()};
	CHECK(aut.get_shortest_accepting_run_from_state(0, distances).word == Word{'a'});
	CHECK_THROWS_AS(aut.get_shortest_accepting_run_from_state(2, distances), std::invalid_argument);
}

TEST_CASE("mata::nfa::Nfa::decode_utf8") {
	SECTION("Empty") {
		Nfa aut;
		CHECK(are_equivalent(aut, aut.decode_utf8()));
	}

	SECTION("Empty language") {
		Nfa aut(1, {0}, {0});
		CHECK(are_equivalent(aut, aut.decode_utf8()));
	}

	SECTION("between 0x00 and 0x7F") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0x01, 1);
		aut.delta.add(1, 0x10, 2);
		aut.delta.add(2, 0x20, 3);
		aut.delta.add(3, 0x30, 4);
		aut.delta.add(4, 0x40, 5);
		aut.delta.add(5, 0x50, 6);
		aut.delta.add(6, 0x60, 7);
		aut.delta.add(7, 0x70, 8);
		aut.delta.add(8, 0x7f, 9);
		aut.final.insert(9);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x01, 1);
		result.delta.add(1, 0x10, 2);
		result.delta.add(2, 0x20, 3);
		result.delta.add(3, 0x30, 4);
		result.delta.add(4, 0x40, 5);
		result.delta.add(5, 0x50, 6);
		result.delta.add(6, 0x60, 7);
		result.delta.add(7, 0x70, 8);
		result.delta.add(8, 0x7f, 9);
		result.final.insert(9);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("between 0x80 and 0x7ff") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xc2, 1);
		aut.delta.add(1, 0x80, 2);
		aut.delta.add(2, 0xc2, 3);
		aut.delta.add(3, 0x90, 4);
		aut.delta.add(4, 0xc2, 5);
		aut.delta.add(5, 0xa0, 6);
		aut.delta.add(6, 0xc2, 7);
		aut.delta.add(7, 0xb0, 8);
		aut.delta.add(8, 0xc3, 9);
		aut.delta.add(9, 0x80, 10);
		aut.delta.add(10, 0xc3, 11);
		aut.delta.add(11, 0x90, 12);
		aut.delta.add(12, 0xd8, 13);
		aut.delta.add(13, 0x80, 14);
		aut.delta.add(14, 0xdc, 15);
		aut.delta.add(15, 0x80, 16);
		aut.delta.add(16, 0xdf, 17);
		aut.delta.add(17, 0xbf, 18);
		aut.final.insert(18);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x80, 1);
		result.delta.add(1, 0x90, 2);
		result.delta.add(2, 0xa0, 3);
		result.delta.add(3, 0xb0, 4);
		result.delta.add(4, 0xc0, 5);
		result.delta.add(5, 0xd0, 6);
		result.delta.add(6, 0x6'00, 7);
		result.delta.add(7, 0x7'00, 8);
		result.delta.add(8, 0x7'ff, 9);
		result.final.insert(9);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("between 0x800 and 0x7FFF") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xe0, 1);
		aut.delta.add(1, 0xa0, 2);
		aut.delta.add(2, 0x80, 3);
		aut.delta.add(3, 0xe0, 4);
		aut.delta.add(4, 0xa4, 5);
		aut.delta.add(5, 0x80, 6);
		aut.delta.add(6, 0xe0, 7);
		aut.delta.add(7, 0xa8, 8);
		aut.delta.add(8, 0x80, 9);
		aut.delta.add(9, 0xe0, 10);
		aut.delta.add(10, 0xac, 11);
		aut.delta.add(11, 0x80, 12);
		aut.delta.add(12, 0xe0, 13);
		aut.delta.add(13, 0xb0, 14);
		aut.delta.add(14, 0x80, 15);
		aut.delta.add(15, 0xe0, 16);
		aut.delta.add(16, 0xb4, 17);
		aut.delta.add(17, 0x80, 18);
		aut.delta.add(18, 0xe6, 19);
		aut.delta.add(19, 0x80, 20);
		aut.delta.add(20, 0x80, 21);
		aut.delta.add(21, 0xe7, 22);
		aut.delta.add(22, 0x80, 23);
		aut.delta.add(23, 0x80, 24);
		aut.delta.add(24, 0xe7, 25);
		aut.delta.add(25, 0xbf, 26);
		aut.delta.add(26, 0xbf, 27);
		aut.final.insert(27);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x8'00, 1);
		result.delta.add(1, 0x9'00, 2);
		result.delta.add(2, 0xa'00, 3);
		result.delta.add(3, 0xb'00, 4);
		result.delta.add(4, 0xc'00, 5);
		result.delta.add(5, 0xd'00, 6);
		result.delta.add(6, 0x60'00, 7);
		result.delta.add(7, 0x70'00, 8);
		result.delta.add(8, 0x7f'ff, 9);
		result.final.insert(9);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("between 0x10000 and 0x10FFFF") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xf0, 1);
		aut.delta.add(1, 0x90, 2);
		aut.delta.add(2, 0x80, 3);
		aut.delta.add(3, 0x80, 4);
		aut.delta.add(4, 0xf0, 5);
		aut.delta.add(5, 0xa0, 6);
		aut.delta.add(6, 0x80, 7);
		aut.delta.add(7, 0x80, 8);
		aut.delta.add(8, 0xf0, 9);
		aut.delta.add(9, 0xb0, 10);
		aut.delta.add(10, 0x80, 11);
		aut.delta.add(11, 0x80, 12);
		aut.delta.add(12, 0xf1, 13);
		aut.delta.add(13, 0x80, 14);
		aut.delta.add(14, 0x80, 15);
		aut.delta.add(15, 0x80, 16);
		aut.delta.add(16, 0xf1, 17);
		aut.delta.add(17, 0x90, 18);
		aut.delta.add(18, 0x80, 19);
		aut.delta.add(19, 0x80, 20);
		aut.delta.add(20, 0xf1, 21);
		aut.delta.add(21, 0xa0, 22);
		aut.delta.add(22, 0x80, 23);
		aut.delta.add(23, 0x80, 24);
		aut.delta.add(24, 0xf1, 25);
		aut.delta.add(25, 0xb0, 26);
		aut.delta.add(26, 0x80, 27);
		aut.delta.add(27, 0x80, 28);
		aut.delta.add(28, 0xf2, 29);
		aut.delta.add(29, 0x80, 30);
		aut.delta.add(30, 0x80, 31);
		aut.delta.add(31, 0x80, 32);
		aut.delta.add(32, 0xf4, 33);
		aut.delta.add(33, 0x8f, 34);
		aut.delta.add(34, 0xbf, 35);
		aut.delta.add(35, 0xbf, 36);
		aut.final.insert(36);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x1'00'00, 1);
		result.delta.add(1, 0x2'00'00, 2);
		result.delta.add(2, 0x3'00'00, 3);
		result.delta.add(3, 0x4'00'00, 4);
		result.delta.add(4, 0x5'00'00, 5);
		result.delta.add(5, 0x6'00'00, 6);
		result.delta.add(6, 0x7'00'00, 7);
		result.delta.add(7, 0x8'00'00, 8);
		result.delta.add(8, 0x10'ff'ff, 9);
		result.final.insert(9);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("mix") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0x01, 1);
		aut.delta.add(1, 0xc2, 2);
		aut.delta.add(2, 0x90, 3);
		aut.delta.add(3, 0xe0, 4);
		aut.delta.add(4, 0xa2, 5);
		aut.delta.add(5, 0xac, 6);
		aut.delta.add(6, 0xf0, 7);
		aut.delta.add(7, 0x90, 8);
		aut.delta.add(8, 0x83, 9);
		aut.delta.add(9, 0x8c, 10);
		aut.final.insert(10);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x01, 1);
		result.delta.add(1, 0x90, 2);
		result.delta.add(2, 0x8'ac, 3);
		result.delta.add(3, 0x1'00'cc, 4);
		result.final.insert(4);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("two byte paths decoding to the same two-byte code point") {
		// 0xc8 0x80 == U+0200 along two distinct byte paths leaving state 0 with different targets.
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xc8, 1);
		aut.delta.add(0, 0xc8, 2);
		aut.delta.add(1, 0x80, 3);
		aut.delta.add(2, 0x80, 4);
		aut.delta.add(3, 'a', 5);
		aut.delta.add(4, 'b', 5);
		aut.final.insert(5);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x2'00, 1);
		result.delta.add(1, 'a', 2);
		result.delta.add(1, 'b', 2);
		result.final.insert(2);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("two byte paths decoding to the same three-byte code point") {
		// 0xe0 0xa4 0x80 == U+0900, nondeterministic already on the first byte.
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xe0, 1);
		aut.delta.add(0, 0xe0, 2);
		aut.delta.add(1, 0xa4, 3);
		aut.delta.add(2, 0xa4, 4);
		aut.delta.add(3, 0x80, 5);
		aut.delta.add(4, 0x80, 6);
		aut.delta.add(5, 'a', 7);
		aut.delta.add(6, 'b', 7);
		aut.final.insert(7);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x9'00, 1);
		result.delta.add(1, 'a', 2);
		result.delta.add(1, 'b', 2);
		result.final.insert(2);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("two byte paths decoding to the same three-byte code point, nondeterministic on the second byte") {
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xe0, 1);
		aut.delta.add(1, 0xa4, 2);
		aut.delta.add(1, 0xa4, 3);
		aut.delta.add(2, 0x80, 4);
		aut.delta.add(3, 0x80, 5);
		aut.delta.add(4, 'a', 6);
		aut.delta.add(5, 'b', 6);
		aut.final.insert(6);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x9'00, 1);
		result.delta.add(1, 'a', 2);
		result.delta.add(1, 'b', 2);
		result.final.insert(2);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}

	SECTION("two byte paths decoding to the same four-byte code point") {
		// 0xf0 0x90 0x80 0x80 == U+10000, nondeterministic on the third byte.
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 0xf0, 1);
		aut.delta.add(1, 0x90, 2);
		aut.delta.add(2, 0x80, 3);
		aut.delta.add(2, 0x80, 4);
		aut.delta.add(3, 0x80, 5);
		aut.delta.add(4, 0x80, 6);
		aut.delta.add(5, 'a', 7);
		aut.delta.add(6, 'b', 7);
		aut.final.insert(7);

		Nfa result;
		result.initial.insert(0);
		result.delta.add(0, 0x1'00'00, 1);
		result.delta.add(1, 'a', 2);
		result.delta.add(1, 'b', 2);
		result.final.insert(2);
		CHECK(are_equivalent(result, aut.decode_utf8()));
	}
}
