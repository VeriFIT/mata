/** @file
 * @brief Tests for universality, inclusion and equivalence of NFAs.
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

#include "../../src/nfa/bisimulation-internal.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfa/plumbing.hh"
#include "mata/simlib/util/splitting_relation.hh"
#include "mata/utils/sparse-set.hh"

using namespace mata;
using namespace mata::nfa::algorithms;
using namespace mata::nfa;
using namespace mata::applications::strings;
using namespace mata::nfa::plumbing;
using namespace mata::utils;
using namespace mata::parser;

TEST_CASE("mata::nfa::is_universal()") { // {{{
	Nfa aut(6);
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
	};

	SECTION("empty automaton, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_univ = aut.is_universal(alph, params);

			REQUIRE(!is_univ);
		}
	}

	SECTION("empty automaton accepting epsilon, empty alphabet") {
		OnTheFlyAlphabet alph{};
		aut.initial = {1};
		aut.final = {1};

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

		for (const auto& algo : ALGORITHMS) {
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

	SECTION("epsilon transitions do not decide universality") {
		// 0 -eps-> 1, 1 -a-> 1 with final {1}: the language is a*, which is universal over {a}.
		Nfa star{2, {0}, {1}};
		star.delta.add(0, EPSILON, 1);
		star.delta.add(1, 'a', 1);
		const EnumAlphabet sigma{'a'};
		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			CHECK(star.is_universal(sigma, params));
			// An alphabet read off the automaton itself intentionally excludes EPSILON.
			CHECK(star.is_universal(create_alphabet(star), params));
			Run cex;
			CHECK(star.is_universal(create_alphabet(star), &cex, params));
		}
	}
} // }}}

TEST_CASE("mata::nfa::is_universal() clears reused counterexamples") {
	const EnumAlphabet alphabet{'a', 'b'};
	Nfa universal{1, {0}, {0}};
	universal.delta.add(0, 'a', 0);
	universal.delta.add(0, 'b', 0);
	const Nfa non_universal{1, {0}, {}};

	ParameterMap params;
	for (const std::string algorithm : {"naive", "antichains"}) {
		CAPTURE(algorithm);
		params["algorithm"] = algorithm;
		Run cex{.word = {'a', 'b'}, .path = {0, 1}};

		CHECK(universal.is_universal(alphabet, &cex, params));
		CHECK(cex.word.empty());
		CHECK(cex.path.empty());

		cex.word = {'a', 'b'};
		cex.path = {0, 1};
		REQUIRE(!non_universal.is_universal(alphabet, &cex, params));
		CHECK(!non_universal.is_in_lang(cex.word));
		CHECK(cex.path.empty());
	}
}

TEST_CASE("mata::nfa::is_universal() and is_complete() with synchronized iterator (issue #788)") { // {{{
	Nfa aut;
	OnTheFlyAlphabet alph;
	Run cex;
	ParameterMap params;
	params["algorithm"] = "antichains";

	SECTION("is_universal: alphabet symbol at boundary, missing") {
		aut = Nfa(2);
		aut.initial = {0};
		aut.final = {0, 1};
		alph.translate_symb("a");
		alph.translate_symb("b");
		const Symbol b = alph["b"];
		aut.delta.add(0, b, 1); // Only 'b', missing 'a'
		REQUIRE(!aut.is_universal(alph, &cex, params));
		REQUIRE(!aut.is_in_lang(cex.word));
	}

	SECTION("is_universal: all required symbols present") {
		aut = Nfa(1);
		aut.initial = {0};
		aut.final = {0};
		const Symbol a = alph.translate_symb("a");
		const Symbol b = alph.translate_symb("b");
		aut.delta.add(0, a, 0);
		aut.delta.add(0, b, 0);
		REQUIRE(aut.is_universal(alph, params));
	}

	SECTION("is_universal: antichain vs naive on random") {
		ParameterMap params_naive;
		params_naive["algorithm"] = "naive";

		const Nfa test_aut = builder::create_random_nfa_tabakov_vardi(4, 2, 0.5, 0.5, 99);
		OnTheFlyAlphabet test_alph;
		test_aut.delta.add_symbols_to(test_alph);

		Run antichain_cex;
		const bool antichain_res = test_aut.is_universal(test_alph, &antichain_cex, params);
		Run naive_cex;
		const bool naive_res = test_aut.is_universal(test_alph, &naive_cex, params_naive);

		REQUIRE(antichain_res == naive_res);
		if (!antichain_res && antichain_cex.word.size() > 0) { REQUIRE(!test_aut.is_in_lang(antichain_cex.word)); }
	}

	SECTION("is_complete: all required symbols present") {
		aut = Nfa(1);
		aut.initial = {0};
		alph.translate_symb("a");
		alph.translate_symb("b");
		const Symbol a = alph["a"];
		const Symbol b = alph["b"];
		aut.delta.add(0, a, 0);
		aut.delta.add(0, b, 0);
		REQUIRE(aut.is_complete(&alph));
	}

	SECTION("is_complete: missing required symbol") {
		aut = Nfa(1);
		aut.initial = {0};
		alph.translate_symb("a");
		alph.translate_symb("b");
		const Symbol a = alph["a"];
		aut.delta.add(0, a, 0); // Missing 'b'
		REQUIRE(!aut.is_complete(&alph));
	}

	SECTION("is_complete: foreign symbol throws") {
		aut = Nfa(1);
		aut.initial = {0};
		alph.translate_symb("a");
		const Symbol foreign = 99'999;
		aut.delta.add(0, foreign, 0);
		CHECK_THROWS_WITH(
			aut.is_complete(&alph), Catch::Matchers::ContainsSubstring("symbol that is not in the provided alphabet")
		);
	}
} // }}}

TEST_CASE("mata::nfa::is_included()") { // {{{
	Nfa smaller(10);
	Nfa bigger(16);
	Run cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
		"hkc",
	};

	SECTION("{} <= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			bool is_incl = is_included(smaller, bigger, &alph, params);
			CHECK(is_incl);

			is_incl = is_included(bigger, smaller, &alph, params);
			CHECK(is_incl);
		}
	}

	SECTION("{} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &cex, &alph, params);
				CHECK(is_incl);

				is_incl = is_included(bigger, smaller, &cex, &alph, params);
				CHECK(!is_incl);
				CHECK(cex.word.empty());
				REQUIRE(cex.path.size() == 1);
				CHECK(cex.path[0] == 1);
			}
		}
	}

	SECTION("{epsilon} <= {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};
		bigger.initial = {11};
		bigger.final = {11};

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &cex, &alph, params);
				CHECK(is_incl);

				is_incl = is_included(bigger, smaller, &cex, &alph, params);
				CHECK(is_incl);
			}
		}
	}

	SECTION("{epsilon} !<= {}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		smaller.initial = {1};
		smaller.final = {1};

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &cex, &alph, params);

				REQUIRE(!is_incl);
				REQUIRE(cex.word.empty());
				REQUIRE(cex.path.size() == 1);
				CHECK(cex.path[0] == 1);

				is_incl = is_included(bigger, smaller, &cex, &alph, params);
				REQUIRE(cex.word.empty());
				REQUIRE(is_incl);
			}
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
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &alph, params);
				REQUIRE(is_incl);

				is_incl = is_included(bigger, smaller, &alph, params);
				REQUIRE(!is_incl);
			}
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
			SECTION(algo) {
				params["algorithm"] = algo;

				bool is_incl = is_included(smaller, bigger, &cex, &alph, params);

				REQUIRE(!is_incl);
				const bool cex_word_is_ab_or_ba_1 =
					cex.word == Word{alph["a"], alph["b"]} || cex.word == Word{alph["b"], alph["a"]};
				REQUIRE(cex_word_is_ab_or_ba_1);
				REQUIRE(cex.path == std::vector<State>{1, 1, 1});

				is_incl = is_included(bigger, smaller, &cex, &alph, params);
				REQUIRE(is_incl);
				// A reused Run must not keep the previous counterexample around.
				CHECK(cex.word.empty());
				CHECK(cex.path.empty());
			}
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
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &cex, &alph, params);
				REQUIRE(!is_incl);

				REQUIRE(cex.word.size() == 4);
				for (size_t i = 0; i < 4; ++i) {
					const bool cex_word_char_is_a_or_b = cex.word[i] == alph["a"] || cex.word[i] == alph["b"];
					REQUIRE(cex_word_char_is_a_or_b);
				}
				REQUIRE(cex.word[2] != cex.word[3]);
				REQUIRE(cex.path == std::vector<State>{1, 1, 1, 1, 1});

				is_incl = is_included(bigger, smaller, &cex, &alph, params);
				REQUIRE(is_incl);
				// A reused Run must not keep the previous counterexample around.
				CHECK(cex.word.empty());
				CHECK(cex.path.empty());
			}
		}
	}

	SECTION("large example") {
		plumbing::construct(
			&smaller, mata::IntermediateAut::parse_from_mf(parse_mf(
						  R"(@NFA-explicit
%Alphabet-auto
%Initial q0
%Final q10
q0 65 q1
q0 66 q1
q0 67 q1
q0 196608 q1
q1 65 q2
q1 66 q2
q1 67 q2
q1 196608 q2
q2 65 q2
q2 65 q3
q2 66 q2
q2 66 q4
q2 67 q2
q2 196608 q2
q4 66 q5
q5 66 q6
q6 65 q6
q6 65 q7
q6 66 q6
q6 67 q6
q6 196608 q6
q7 67 q8
q8 67 q9
q9 67 q10
q10 65 q10
q10 66 q10
q10 67 q10
q10 196608 q10
q3 67 q11
q11 67 q12
q12 67 q13
q13 65 q13
q13 66 q13
q13 66 q14
q13 67 q13
q13 196608 q13
q14 66 q15
q15 66 q16
q16 65 q10
q16 66 q10
q16 67 q10
q16 196608 q10
)"
					  ))[0]
		);
		plumbing::construct(
			&bigger, mata::IntermediateAut::parse_from_mf(parse_mf(
						 R"(@NFA-explicit
%Alphabet-auto
%Initial q0 q7
%Final q6
q0 65 q1
q0 66 q1
q0 67 q1
q0 196608 q1
q1 65 q2
q1 66 q2
q1 67 q2
q1 196608 q2
q2 65 q2
q2 66 q2
q2 66 q3
q2 67 q2
q2 196608 q2
q3 66 q4
q4 66 q5
q5 66 q6
q6 65 q6
q6 66 q6
q6 67 q6
q6 196608 q6
q7 65 q8
q7 66 q8
q7 67 q8
q7 196608 q8
q8 65 q8
q8 66 q9
q8 67 q8
q8 196608 q8
q9 65 q9
q9 65 q10
q9 66 q9
q9 67 q9
q9 196608 q9
q10 67 q5
)"
					 ))[0]
		);

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				bool is_incl = is_included(smaller, bigger, &cex, nullptr, params);
				REQUIRE(!is_incl);
				REQUIRE(smaller.is_in_lang(cex.word));
				REQUIRE(!bigger.is_in_lang(cex.word));
				REQUIRE(cex.path.size() == cex.word.size() + 1);
				for (size_t i = 0; i < cex.word.size(); ++i) {
					const auto& s = smaller.delta[cex.path[i]].find(cex.word[i]);
					REQUIRE(s != smaller.delta[cex.path[i]].end());
					CHECK(s->targets.contains(cex.path[i + 1]));
				}
			}
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			is_included(smaller, bigger, &alph, params), Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(is_included(smaller, bigger, &alph));
	}

	SECTION("epsilon transitions do not decide inclusion") {
		// smaller: 0 -eps-> 1 -a-> 2, L = {a}; bigger: 0 -a-> 1, L = {a}.
		Nfa eps_smaller{3, {0}, {2}};
		eps_smaller.delta.add(0, EPSILON, 1);
		eps_smaller.delta.add(1, 'a', 2);
		Nfa eps_bigger{2, {0}, {1}};
		eps_bigger.delta.add(0, 'a', 1);
		const EnumAlphabet alphabet_with_epsilon{'a', EPSILON};

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				CHECK(is_included(eps_smaller, eps_bigger, nullptr, nullptr, params));
				CHECK(is_included(eps_bigger, eps_smaller, nullptr, nullptr, params));
				CHECK(is_included(eps_smaller, eps_smaller, nullptr, nullptr, params));
				CHECK(is_included(eps_smaller, eps_bigger, nullptr, &alphabet_with_epsilon, params));
				CHECK(is_included(eps_bigger, eps_smaller, nullptr, &alphabet_with_epsilon, params));
				CHECK(is_included(eps_smaller, eps_smaller, nullptr, &alphabet_with_epsilon, params));
				CHECK(is_included(eps_bigger, eps_bigger, nullptr, &alphabet_with_epsilon, params));
			}
		}
		CHECK(alphabet_with_epsilon.get_alphabet_symbols() == OrdVector<Symbol>{'a', EPSILON});
	}

	SECTION("a prefilled Run is overwritten, not appended to") {
		Nfa ab{3, {0}, {2}};
		ab.delta.add(0, 'a', 1);
		ab.delta.add(1, 'b', 2);
		Nfa a{2, {0}, {1}};
		a.delta.add(0, 'a', 1);

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				Run reused{Run{Word{'z', 'z', 'z'}, std::vector<State>{7, 7}}};
				CHECK(!is_included(ab, a, &reused, nullptr, params));
				CHECK(ab.is_in_lang(reused.word));
				CHECK(!is_included(ab, a, &reused, nullptr, params));
				CHECK(ab.is_in_lang(reused.word));
			}
		}
	}
} // }}}

TEST_CASE("mata::nfa::is_included() antichains agree with naive on random automata") {
	// The antichain algorithm prunes a configuration only when a dominating one has already been stored. The
	//  dominance direction is easy to reverse by accident, and a reversed one still answers correctly on the
	//  hand-written cases above, because their antichains hold at most a few entries. Here both algorithms decide
	//  the same randomly generated instances, half of which hold by construction.
	constexpr size_t symbols{3};
	std::mt19937 gen{42};

	for (size_t iteration{0}; iteration < 60; ++iteration) {
		std::uniform_int_distribution<size_t> size_dist{1, 8};
		const size_t num_of_states{size_dist(gen)};
		std::uniform_int_distribution<size_t> state_dist{0, num_of_states - 1};

		Nfa bigger(num_of_states);
		Nfa smaller(num_of_states);
		bigger.initial.insert(0);
		smaller.initial.insert(0);
		// Every second instance keeps the transitions of the smaller automaton a subset of the bigger one's and
		//  its final states a subset as well, which makes the inclusion hold.
		const bool included_by_construction{iteration % 2 == 0};
		for (State source{0}; source < num_of_states; ++source) {
			for (Symbol symbol{0}; symbol < symbols; ++symbol) {
				for (size_t edge{0}; edge < 2; ++edge) {
					const State target{static_cast<State>(state_dist(gen))};
					bigger.delta.add(source, symbol, target);
					if (!included_by_construction || gen() % 2 == 0) { smaller.delta.add(source, symbol, target); }
				}
			}
			if (gen() % 3 == 0) {
				bigger.final.insert(source);
				smaller.final.insert(source);
			} else if (!included_by_construction && gen() % 3 == 0) {
				smaller.final.insert(source);
			}
		}

		const OnTheFlyAlphabet alphabet{std::vector<std::string>{"a", "b", "c"}};
		const bool naive{algorithms::is_included_naive(smaller, bigger, &alphabet, nullptr)};
		const bool antichains{algorithms::is_included_antichains(smaller, bigger, &alphabet, nullptr)};
		INFO("iteration " << iteration);
		CHECK(naive == antichains);
		if (included_by_construction) { CHECK(antichains); }

		// The opposite direction is decided on the same pair, which exercises instances that do not hold.
		const bool naive_reverse{algorithms::is_included_naive(bigger, smaller, &alphabet, nullptr)};
		const bool antichains_reverse{algorithms::is_included_antichains(bigger, smaller, &alphabet, nullptr)};
		CHECK(naive_reverse == antichains_reverse);
	}
}

TEST_CASE("mata::nfa naive inclusion uses lazy difference only for eligible Boolean queries") {
	Nfa any_letter{1, {0}, {0}};
	for (const Symbol symbol : {static_cast<Symbol>('a'), static_cast<Symbol>('b')}) {
		any_letter.delta.add(0, symbol, 0);
	}
	Nfa only_a{1, {0}, {0}};
	only_a.delta.add(0, static_cast<Symbol>('a'), 0);
	const EnumAlphabet whole_alphabet{static_cast<Symbol>('a'), static_cast<Symbol>('b')};

	CHECK(algorithms::is_included_naive(only_a, any_letter, nullptr, nullptr));

	// This positive-inclusion family is exponential for a search that determinizes the nondeterministic left input.
	Nfa nondeterministic{4, {0}, {3}};
	nondeterministic.delta.add(0, static_cast<Symbol>('a'), 0);
	nondeterministic.delta.add(0, static_cast<Symbol>('b'), 0);
	nondeterministic.delta.add(0, static_cast<Symbol>('a'), 1);
	for (State state{1}; state < 3; ++state) {
		nondeterministic.delta.add(state, static_cast<Symbol>('a'), state + 1);
		nondeterministic.delta.add(state, static_cast<Symbol>('b'), state + 1);
	}
	CHECK(!nondeterministic.is_deterministic());
	CHECK(algorithms::is_included_naive(nondeterministic, any_letter, nullptr, nullptr));
	Nfa only_b{2, {0}, {1}};
	only_b.delta.add(0, 'b', 1);
	CHECK(!algorithms::is_included_naive(only_a, only_b, nullptr, nullptr));
	CHECK(algorithms::is_included_naive(only_a, only_a, nullptr, nullptr));

	// A universal bigger automaton is answered without searching the pairs. Two all-final unary cycles of coprime
	//  lengths have no common period, so a search keeps every pair of their states.
	const auto all_final_cycle{[](const size_t length) {
		Nfa cycle{length, {0}, {}};
		for (State state{0}; state < length; ++state) {
			cycle.final.insert(state);
			cycle.delta.add(state, 'a', static_cast<State>((state + 1) % length));
		}
		return cycle;
	}};
	CHECK(algorithms::is_included_naive(all_final_cycle(7), all_final_cycle(11), nullptr, nullptr));
	Nfa universal_nondeterministic{2, {0}, {0, 1}};
	universal_nondeterministic.delta.add(0, 'a', 0);
	universal_nondeterministic.delta.add(0, 'a', 1);
	universal_nondeterministic.delta.add(1, 'a', 0);
	CHECK(algorithms::is_included_naive(all_final_cycle(7), universal_nondeterministic, nullptr, nullptr));
	// All states final is not enough: without an initial state the language is empty, and a letter missing at a
	//  reachable state leaves the words through it out.
	Nfa no_initial{all_final_cycle(3)};
	no_initial.initial.clear();
	CHECK(!algorithms::is_included_naive(all_final_cycle(7), no_initial, nullptr, nullptr));
	CHECK(!algorithms::is_included_naive(any_letter, all_final_cycle(3), nullptr, nullptr));
	// The left language is empty even though this automaton has an initial state and transitions.
	Nfa non_accepting{all_final_cycle(7)};
	non_accepting.final.clear();
	CHECK(algorithms::is_included_naive(non_accepting, only_b, nullptr, nullptr));

	// The supplied alphabet must be respected: words outside it cannot form a counterexample.
	const EnumAlphabet just_a{static_cast<Symbol>('a')};
	CHECK(algorithms::is_included_naive(any_letter, only_a, &just_a, nullptr));
	CHECK(!algorithms::is_included_naive(any_letter, only_a, &whole_alphabet, nullptr));

	// The lazy difference has an epsilon-free precondition; these cases retain the existing construction.
	Nfa eps_left{2, {0}, {1}};
	eps_left.delta.add(0, EPSILON, 1);
	eps_left.delta.add(1, 'a', 1);
	Nfa one_a{2, {0}, {1}};
	one_a.delta.add(0, 'a', 1);
	CHECK(!algorithms::is_included_naive(eps_left, one_a, nullptr, nullptr));
	CHECK(is_included(one_a, eps_left, nullptr, nullptr, {{"algorithm", "naive"}}));

	CHECK(algorithms::is_included_naive(Nfa{}, any_letter, nullptr, nullptr));
	Run cex{};
	REQUIRE(!algorithms::is_included_naive(any_letter, only_a, nullptr, &cex));
	CHECK(cex.word == Word{'b'});
	CHECK(!cex.path.empty());
}

TEST_CASE("mata::nfa naive inclusion and equivalence without an alphabet agree with antichains (#754)") {
	// Without an alphabet, the naive algorithms complement over the letters of both operands. Each operand has a
	//  letter of its own here, and epsilon transitions, which are no letter.
	const ParameterMap naive{{"algorithm", "naive"}};
	const ParameterMap antichains{{"algorithm", "antichains"}};
	std::mt19937 gen{754};
	for (size_t iteration{0}; iteration < 200; ++iteration) {
		const size_t num_of_states{1 + (gen() % 5)};
		const auto random_nfa{[&](const Symbol own_letter) {
			Nfa nfa(num_of_states);
			nfa.initial.insert(0);
			const std::array<Symbol, 4> letters{0, 1, own_letter, EPSILON};
			for (State source{0}; source < num_of_states; ++source) {
				for (const Symbol letter : letters) {
					if (gen() % 2 == 0) { nfa.delta.add(source, letter, static_cast<State>(gen() % num_of_states)); }
				}
				if (gen() % 3 == 0) { nfa.final.insert(source); }
			}
			return nfa;
		}};
		const Nfa lhs{random_nfa(7)};
		// Every other instance uses the same letters in both operands.
		const Nfa rhs{iteration % 2 == 0 ? random_nfa(7) : random_nfa(9)};
		INFO("iteration " << iteration);
		CHECK(is_included(lhs, rhs, nullptr, nullptr, naive) == is_included(lhs, rhs, nullptr, nullptr, antichains));
		CHECK(is_included(rhs, lhs, nullptr, nullptr, naive) == is_included(rhs, lhs, nullptr, nullptr, antichains));
		CHECK(are_equivalent(lhs, rhs, nullptr, naive) == are_equivalent(lhs, rhs, nullptr, antichains));
	}
}

TEST_CASE("mata::nfa direct naive inclusion and equivalence read EPSILON as a symbol") {
	Nfa epsilon_word{2, {0}, {1}};
	epsilon_word.delta.add(0, EPSILON, 1);
	Nfa a_word{2, {0}, {1}};
	a_word.delta.add(0, 'a', 1);
	const Nfa empty_word_only{1, {0}, {0}};
	const EnumAlphabet alphabet{'a', EPSILON};
	const ParameterMap naive{{"algorithm", "naive"}};

	CHECK(algorithms::is_included_naive(epsilon_word, epsilon_word));
	CHECK(algorithms::is_included_naive(epsilon_word, epsilon_word, &alphabet));
	CHECK(algorithms::are_equivalent_epsilon_as_symbol(epsilon_word, epsilon_word, nullptr, naive));
	CHECK(algorithms::are_equivalent_epsilon_as_symbol(epsilon_word, epsilon_word, &alphabet, naive));

	const auto check_not_included = [&](const Nfa& smaller, const Nfa& bigger, const Symbol expected) {
		Run cex{};
		REQUIRE(!algorithms::is_included_naive(smaller, bigger, &alphabet, &cex));
		CHECK(cex.word == Word{expected});
		CHECK(smaller.is_in_lang(cex));
		CHECK(!bigger.is_in_lang(cex.word));
	};
	// Each direction has a distinct literal-letter witness and an accepting path in the smaller operand.
	check_not_included(epsilon_word, a_word, EPSILON);
	check_not_included(a_word, epsilon_word, 'a');

	Run equivalence_cex{.word = {'z'}, .path = {7}};
	REQUIRE(!algorithms::are_equivalent_epsilon_as_symbol(epsilon_word, a_word, &alphabet, naive, &equivalence_cex));
	CHECK(equivalence_cex.word == Word{EPSILON});
	CHECK(epsilon_word.is_in_lang(equivalence_cex));
	CHECK(!a_word.is_in_lang(equivalence_cex.word));

	// The default alphabet must retain EPSILON: the empty word and the one-letter word differ in both directions.
	for (const bool reverse : {false, true}) {
		const Nfa& smaller{reverse ? empty_word_only : epsilon_word};
		const Nfa& bigger{reverse ? epsilon_word : empty_word_only};
		Run cex{};
		REQUIRE(!algorithms::is_included_naive(smaller, bigger, nullptr, &cex));
		CHECK(cex.word == (reverse ? Word{} : Word{EPSILON}));
		CHECK(smaller.is_in_lang(cex));
		CHECK(!bigger.is_in_lang(cex.word));
	}
	Run default_alphabet_cex{};
	REQUIRE(!algorithms::are_equivalent_epsilon_as_symbol(
		epsilon_word, empty_word_only, nullptr, naive, &default_alphabet_cex
	));
	CHECK(default_alphabet_cex.word == Word{EPSILON});
	CHECK(epsilon_word.is_in_lang(default_alphabet_cex));
	CHECK(!empty_word_only.is_in_lang(default_alphabet_cex.word));
}

TEST_CASE("mata::nfa inclusion and equivalence accept an IntAlphabet for algorithms that do not enumerate it") {
	// IntAlphabet throws on get_alphabet_symbols(); only the naive algorithm reads the symbols of an alphabet.
	Nfa a_word{2, {0}, {1}};
	a_word.delta.add(0, 'a', 1);
	Nfa epsilon_then_a{3, {0}, {2}};
	epsilon_then_a.delta.add(0, EPSILON, 1);
	epsilon_then_a.delta.add(1, 'a', 2);
	Nfa b_word{2, {0}, {1}};
	b_word.delta.add(0, 'b', 1);
	const IntAlphabet int_alphabet{};
	for (const char* const algorithm : {"antichains", "hkc"}) {
		SECTION(algorithm) {
			const ParameterMap params{{"algorithm", algorithm}};
			CHECK(is_included(a_word, a_word, nullptr, &int_alphabet, params));
			CHECK(is_included(epsilon_then_a, a_word, nullptr, &int_alphabet, params));
			CHECK(!is_included(a_word, b_word, nullptr, &int_alphabet, params));
			CHECK(are_equivalent(a_word, a_word, &int_alphabet, params));
			CHECK(are_equivalent(epsilon_then_a, a_word, &int_alphabet, params));
			CHECK(!are_equivalent(a_word, b_word, &int_alphabet, params));
		}
	}
}

TEST_CASE("mata::nfa::are_equivalent") {
	Nfa smaller(10);
	Nfa bigger(16);
	Word cex;
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {
		"naive",
		"antichains",
		"hkc",
	};

	SECTION("{} == {}, empty alphabet") {
		OnTheFlyAlphabet alph{};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(are_equivalent(smaller, bigger, &alph, params));
			CHECK(are_equivalent(smaller, bigger, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, params));
			CHECK(are_equivalent(bigger, smaller, params));
			CHECK(are_equivalent(bigger, smaller));
		}
	}

	SECTION("{} == {epsilon}, empty alphabet") {
		OnTheFlyAlphabet alph{};
		bigger.initial = {1};
		bigger.final = {1};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;

			CHECK(!are_equivalent(smaller, bigger, &alph, params));
			CHECK(!are_equivalent(smaller, bigger, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, params));
			CHECK(!are_equivalent(bigger, smaller, params));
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

			CHECK(are_equivalent(smaller, bigger, &alph, params));
			CHECK(are_equivalent(smaller, bigger, params));
			CHECK(are_equivalent(smaller, bigger));

			CHECK(are_equivalent(bigger, smaller, &alph, params));
			CHECK(are_equivalent(bigger, smaller, params));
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

			CHECK(!are_equivalent(smaller, bigger, &alph, params));
			CHECK(!are_equivalent(smaller, bigger, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, params));
			CHECK(!are_equivalent(bigger, smaller, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("a* != (a|b)*, was throwing exception") {
		Nfa aut = nfa::builder::create_from_regex("a*");
		Nfa aut2 = nfa::builder::create_from_regex("(a|b)*");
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

			CHECK(!are_equivalent(smaller, bigger, &alph, params));
			CHECK(!are_equivalent(smaller, bigger, params));
			CHECK(!are_equivalent(smaller, bigger));

			CHECK(!are_equivalent(bigger, smaller, &alph, params));
			CHECK(!are_equivalent(bigger, smaller, params));
			CHECK(!are_equivalent(bigger, smaller));
		}
	}

	SECTION("wrong parameters 1") {
		OnTheFlyAlphabet alph{};

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, params),
			Catch::Matchers::ContainsSubstring("requires setting the \"algorithm\" key")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("wrong parameters 2") {
		OnTheFlyAlphabet alph{};
		params["algorithm"] = "foo";

		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, &alph, params),
			Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_THROWS_WITH(
			are_equivalent(smaller, bigger, params), Catch::Matchers::ContainsSubstring("received an unknown value")
		);
		CHECK_NOTHROW(are_equivalent(smaller, bigger));
	}

	SECTION("epsilon transitions do not decide equivalence") {
		// 0 -eps-> 1 -a-> 2 and 0 -a-> 1 both accept {a}.
		Nfa with_eps{3, {0}, {2}};
		with_eps.delta.add(0, EPSILON, 1);
		with_eps.delta.add(1, 'a', 2);
		Nfa without_eps{2, {0}, {1}};
		without_eps.delta.add(0, 'a', 1);
		const EnumAlphabet alphabet_with_epsilon{'a', EPSILON};

		for (const auto& algo : ALGORITHMS) {
			SECTION(algo) {
				params["algorithm"] = algo;
				CHECK(are_equivalent(with_eps, without_eps, params));
				CHECK(are_equivalent(without_eps, with_eps, params));
				CHECK(are_equivalent(with_eps, with_eps, params));
				CHECK(are_equivalent(with_eps, without_eps, &alphabet_with_epsilon, params));
				CHECK(are_equivalent(without_eps, with_eps, &alphabet_with_epsilon, params));
				CHECK(are_equivalent(with_eps, with_eps, &alphabet_with_epsilon, params));
				CHECK(are_equivalent(without_eps, without_eps, &alphabet_with_epsilon, params));
			}
		}
		CHECK(alphabet_with_epsilon.get_alphabet_symbols() == OrdVector<Symbol>{'a', EPSILON});
	}
}

TEST_CASE("mata::nfa::are_equivalent() counterexample") {
	OnTheFlyAlphabet alph{std::vector<std::string>{"a", "b"}};
	ParameterMap params;

	const std::unordered_set<std::string> ALGORITHMS = {"naive", "antichains", "hkc"};

	SECTION("equivalent automata clear a prefilled cex") {
		Nfa aut1(1), aut2(2);
		aut1.initial = {0};
		aut1.final = {0};
		aut1.delta.add(0, alph["a"], 0);
		aut2.initial = {0};
		aut2.final = {0, 1};
		aut2.delta.add(0, alph["a"], 1);
		aut2.delta.add(1, alph["a"], 1);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex{Run{Word{alph["b"], alph["b"]}, std::vector<State>{7, 7, 7}}};
			CHECK(are_equivalent(aut1, aut2, &alph, params, &cex));
			CHECK(cex.word.empty());
			CHECK(cex.path.empty());
		}
	}

	SECTION("lhs accepts a word rhs does not: cex witnesses the difference") {
		// lhs: a*, rhs: {epsilon} -- not equivalent, lhs accepts "a" which rhs does not.
		Nfa lhs(1), rhs(1);
		lhs.initial = {0};
		lhs.final = {0};
		lhs.delta.add(0, alph["a"], 0);
		rhs.initial = {0};
		rhs.final = {0};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex;
			CHECK(!are_equivalent(lhs, rhs, &alph, params, &cex));
			// The witness must be in exactly one of the two languages.
			CHECK(lhs.is_in_lang(cex) != rhs.is_in_lang(cex));
		}
	}

	SECTION("rhs accepts a word lhs does not: cex witnesses the difference") {
		// lhs: {epsilon}, rhs: a* -- the reverse of the above.
		Nfa lhs(1), rhs(1);
		lhs.initial = {0};
		lhs.final = {0};
		rhs.initial = {0};
		rhs.final = {0};
		rhs.delta.add(0, alph["a"], 0);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex;
			CHECK(!are_equivalent(lhs, rhs, &alph, params, &cex));
			CHECK(lhs.is_in_lang(cex) != rhs.is_in_lang(cex));
		}
	}

	SECTION("a difference found in the second inclusion direction still has a witness") {
		// lhs: {a} is included in rhs: {a, b}, so the second direction has to search and report "b".
		Nfa lhs{2, {0}, {1}};
		Nfa rhs{2, {0}, {1}};
		lhs.delta.add(0, alph["a"], 1);
		rhs.delta.add(0, alph["a"], 1);
		rhs.delta.add(0, alph["b"], 1);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex;
			CHECK(!are_equivalent(lhs, rhs, &alph, params, &cex));
			CHECK(rhs.is_in_lang(cex));
			CHECK(!lhs.is_in_lang(cex));
		}
	}

	SECTION("a Run reused across two failing checks is overwritten") {
		Nfa ab{3, {0}, {2}};
		ab.delta.add(0, alph["a"], 1);
		ab.delta.add(1, alph["b"], 2);
		Nfa a{2, {0}, {1}};
		a.delta.add(0, alph["a"], 1);

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex{.word = {'z'}, .path = {7}};
			REQUIRE(!are_equivalent(ab, a, &alph, params, &cex));
			CHECK(cex.word == Word{alph["a"], alph["b"]});
			REQUIRE(!are_equivalent(ab, a, &alph, params, &cex));
			CHECK(cex.word == Word{alph["a"], alph["b"]});
			CHECK(ab.is_in_lang(cex));
			CHECK(!a.is_in_lang(cex.word));
		}
	}

	SECTION("alphabet-less overload also fills cex") {
		Nfa lhs(1), rhs(1);
		lhs.initial = {0};
		lhs.final = {0};
		lhs.delta.add(0, alph["a"], 0);
		rhs.initial = {0};
		rhs.final = {0};

		for (const auto& algo : ALGORITHMS) {
			params["algorithm"] = algo;
			Run cex;
			CHECK(!are_equivalent(lhs, rhs, params, &cex));
			CHECK(lhs.is_in_lang(cex) != rhs.is_in_lang(cex));
		}
	}
}
