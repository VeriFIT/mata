/* tests-nft-intersection.cc -- Tests for intersection of NFTs
 */

#include <functional>
#include <unordered_set>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"

using namespace mata::nft;
using namespace mata::utils;

// Some common automata {{{

// Automaton A
#define FILL_WITH_AUT_A(x)                                                                                             \
	x.initial = {1, 3};                                                                                                \
	x.final = {5};                                                                                                     \
	x.delta.add(1, 'a', 3);                                                                                            \
	x.delta.add(1, 'a', 10);                                                                                           \
	x.delta.add(1, 'b', 7);                                                                                            \
	x.delta.add(3, 'a', 7);                                                                                            \
	x.delta.add(3, 'b', 9);                                                                                            \
	x.delta.add(9, 'a', 9);                                                                                            \
	x.delta.add(7, 'b', 1);                                                                                            \
	x.delta.add(7, 'a', 3);                                                                                            \
	x.delta.add(7, 'c', 3);                                                                                            \
	x.delta.add(10, 'a', 7);                                                                                           \
	x.delta.add(10, 'b', 7);                                                                                           \
	x.delta.add(10, 'c', 7);                                                                                           \
	x.delta.add(7, 'a', 5);                                                                                            \
	x.delta.add(5, 'a', 5);                                                                                            \
	x.delta.add(5, 'c', 9);

// Automaton B
#define FILL_WITH_AUT_B(x)                                                                                             \
	x.initial = {4};                                                                                                   \
	x.final = {2, 12};                                                                                                 \
	x.delta.add(4, 'c', 8);                                                                                            \
	x.delta.add(4, 'a', 8);                                                                                            \
	x.delta.add(8, 'b', 4);                                                                                            \
	x.delta.add(4, 'a', 6);                                                                                            \
	x.delta.add(4, 'b', 6);                                                                                            \
	x.delta.add(6, 'a', 2);                                                                                            \
	x.delta.add(2, 'b', 2);                                                                                            \
	x.delta.add(2, 'a', 0);                                                                                            \
	x.delta.add(0, 'a', 2);                                                                                            \
	x.delta.add(2, 'c', 12);                                                                                           \
	x.delta.add(12, 'a', 14);                                                                                          \
	x.delta.add(14, 'b', 12);

// }}}

TEST_CASE("mata::nft::intersection() with jump_mode == JumpMode::AppendDontCares") { // {{{
	Nft a, b, res;
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	SECTION("Intersection of empty automata") {
		res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

		REQUIRE(res.initial.empty());
		REQUIRE(res.final.empty());
		REQUIRE(res.delta.empty());
		REQUIRE(prod_map.empty());
	}

	SECTION("Intersection of empty automata 2") {
		res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

		REQUIRE(res.initial.empty());
		REQUIRE(res.final.empty());
		REQUIRE(res.delta.empty());
	}

	a.add_state(5);
	b.add_state(6);

	SECTION("Intersection of automata with no transitions") {
		a.initial = {1, 3};
		a.final = {3, 5};

		b.initial = {4, 6};
		b.final = {4, 2};

		REQUIRE(!a.initial.empty());
		REQUIRE(!b.initial.empty());
		REQUIRE(!a.final.empty());
		REQUIRE(!b.final.empty());

		res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

		REQUIRE(!res.initial.empty());
		REQUIRE(!res.final.empty());

		State init_fin_st = prod_map[{3, 4}];

		REQUIRE(res.initial[init_fin_st]);
		REQUIRE(res.final[init_fin_st]);
	}

	a.add_state(10);
	b.add_state(14);

	SECTION("Intersection of automata with some transitions") {
		FILL_WITH_AUT_A(a);
		FILL_WITH_AUT_B(b);

		res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

		REQUIRE(res.initial[prod_map[{1, 4}]]);
		REQUIRE(res.initial[prod_map[{3, 4}]]);
		REQUIRE(res.final[prod_map[{5, 2}]]);

		// for (const auto& c : prod_map) std::cout << c.first.first << "," << c.first.second << " -> " << c.second <<
		// "\n"; std::cout << prod_map[{7, 2}] << " " <<  prod_map[{1, 2}] << '\n';
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{3, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{10, 8}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{10, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'b', prod_map[{7, 6}]));
		REQUIRE(res.delta.contains(prod_map[{3, 6}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 2}], 'a', prod_map[{3, 0}]));
		REQUIRE(res.delta.contains(prod_map[{7, 2}], 'a', prod_map[{5, 0}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 2}], 'b', prod_map[{1, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 0}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{1, 2}], 'a', prod_map[{10, 0}]));
		REQUIRE(res.delta.contains(prod_map[{1, 2}], 'a', prod_map[{3, 0}]));
		// REQUIRE(res.delta.contains(prod_map[{1, 2}], 'b', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 0}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{5, 0}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{5, 2}], 'a', prod_map[{5, 0}]));
		REQUIRE(res.delta.contains(prod_map[{10, 6}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 6}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 6}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 8}], 'b', prod_map[{7, 4}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{3, 6}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{3, 8}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 4}], 'b', prod_map[{1, 6}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{5, 6}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 4}], 'b', prod_map[{1, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 6}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{1, 6}], 'a', prod_map[{10, 2}]));
		// REQUIRE(res.delta.contains(prod_map[{10, 2}], 'b', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 2}], 'a', prod_map[{7, 0}]));
		REQUIRE(res.delta.contains(prod_map[{7, 0}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 0}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 2}], 'a', prod_map[{7, 0}]));
		REQUIRE(res.delta.contains(prod_map[{5, 6}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 4}], 'a', prod_map[{7, 6}]));
		REQUIRE(res.delta.contains(prod_map[{3, 4}], 'a', prod_map[{7, 8}]));
		REQUIRE(res.delta.contains(prod_map[{7, 8}], 'b', prod_map[{1, 4}]));
	}

	SECTION("Intersection of automata with some transitions but without a final state") {
		FILL_WITH_AUT_A(a);
		FILL_WITH_AUT_B(b);
		b.final = {12};

		res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

		REQUIRE(res.initial[prod_map[{1, 4}]]);
		REQUIRE(res.initial[prod_map[{3, 4}]]);
		REQUIRE(res.is_lang_empty());
	}

	Nft expected;
	SECTION("Intersection of transducers with epsilon transitions.") {
		SECTION("The intersection results in an empty language.") {
			a = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			a.delta.add(0, EPSILON, 1);
			a.delta.add(1, 'b', 2);

			b = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			b.delta.add(0, 'b', 1);
			b.delta.add(1, EPSILON, 2);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(!res.initial.empty());
			CHECK(res.final.empty());
			CHECK(res.is_lang_empty());
		}

		SECTION("Epsilon is treated as an alphabet symbol.") {
			a = Nft::with_levels({2, {0, 1, 1, 0, 0}}, 5, {0}, {3, 4});
			a.delta.add(0, EPSILON, 1);
			a.delta.add(0, 'b', 2);
			a.delta.add(1, 'a', 3);
			a.delta.add(2, 'a', 4);
			a.delta.add(4, EPSILON, 4);

			b = Nft::with_levels({2, {0, 1, 1, 0}}, 4, {0}, {3});
			b.delta.add(0, EPSILON, 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(1, 'a', 3);
			b.delta.add(1, 'b', 3);
			b.delta.add(2, 'a', 3);

			expected = Nft::with_levels({2, {0, 1, 1, 0, 0}}, 5, {0}, {3, 4});
			expected.delta.add(0, EPSILON, 1);
			expected.delta.add(0, 'b', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'a', 4);
			// a's epsilon jump on state 4 has no matching round in b.

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}
	}

	SECTION("Intersection of linear transducers with multiple levels.") {
		SECTION("Intersection 1") {
			a = Nft::with_levels({4, {0, 1, 3, 0}}, 4, {0}, {3});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'b', 2);
			a.delta.add(2, 'c', 3);

			b = Nft::with_levels({4, {0, 2, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'b', 2);

			expected = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("Intersection 2") {
			a = Nft::with_levels({2, {0, 0}}, 2, {0}, {1});
			a.delta.add(0, 'a', 1);

			b = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'b', 2);

			expected = b;

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("Intersection 3") {
			a = Nft::with_levels({5, {0, 2, 3, 0}}, 4, {0}, {3});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'b', 2);
			a.delta.add(2, 'a', 3);

			b = Nft::with_levels({5, {0, 1, 3, 4, 0}}, 5, {0}, {4});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'c', 2);
			b.delta.add(2, 'b', 3);
			b.delta.add(3, 'a', 4);

			std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;
			Nft res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

			REQUIRE(!res.initial.empty());
			REQUIRE(res.final.empty());
			REQUIRE(res.delta.contains(prod_map[{0, 0}], 'a', prod_map[{1, 1}]));
			REQUIRE(res.delta.contains(prod_map[{1, 1}], 'c', prod_map[{1, 2}]));
			REQUIRE(res.delta.contains(prod_map[{1, 2}], 'b', prod_map[{2, 2}]));
			CHECK(res.is_lang_empty());
		}
	}

	SECTION("Intersection of complex transducers with multiple levels and an epsilon transition") {
		a = Nft::with_levels({3, {0, 1, 1, 2, 2, 0, 0, 0}}, 8, {0}, {5, 6, 7});
		a.delta.add(0, 'a', 1);
		a.delta.add(0, 'b', 2);
		a.delta.add(0, 'a', 4);
		a.delta.add(1, 'c', 3);
		a.delta.add(2, 'a', 4);
		a.delta.add(2, 'c', 7);
		a.delta.add(3, 'a', 5);
		a.delta.add(4, 'b', 6);
		a.delta.add(5, 'a', 3);
		a.delta.add(6, EPSILON, 4);
		a.delta.add(7, 'c', 2);

		b = Nft::with_levels({3, {0, 1, 2, 0, 0}}, 5, {0}, {3, 4});
		b.delta.add(0, 'a', 1);
		b.delta.add(0, 'b', 1);
		b.delta.add(0, 'a', 3);
		b.delta.add(1, 'a', 2);
		b.delta.add(1, 'c', 4);
		b.delta.add(2, 'b', 4);
		b.delta.add(3, 'c', 3);
		b.delta.add(4, EPSILON, 4);

		expected = Nft::with_levels({3, {0, 1, 1, 1, 2, 1, 2, 0, 0, 2, 0, 2, 0, 2, 0}}, 15, {0}, {7, 8, 10, 12, 14});
		expected.delta.add(0, 'a', 1);
		expected.delta.add(0, 'a', 2);
		expected.delta.add(0, 'a', 3);
		expected.delta.add(0, 'a', 4);
		expected.delta.add(0, 'b', 5);
		expected.delta.add(1, 'c', 13);
		expected.delta.add(2, 'c', 11);
		expected.delta.add(3, 'a', 6);
		expected.delta.add(3, 'c', 9);
		expected.delta.add(4, 'b', 10);
		expected.delta.add(5, 'a', 6);
		expected.delta.add(5, 'c', 7);
		expected.delta.add(6, 'b', 8);
		// b's EPSILON jump 4 -> 4 cannot run alone or match a's EPSILON jump 6 -> 4 followed by 'b'.
		expected.delta.add(9, 'b', 8);
		expected.delta.add(11, 'a', 12);
		expected.delta.add(13, 'a', 14);

		res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

		CHECK(are_equivalent(res, expected));
	}

	SECTION("Intersection of transducers with the DONT_CARE symbol") {
		SECTION("DONT_CARE is in the lhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, DONT_CARE, 1);
			a.delta.add(1, 'c', 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, 'a', 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(0, 'a', 3);
			b.delta.add(1, 'c', 4);
			b.delta.add(2, 'd', 5);
			b.delta.add(3, 'e', 6);

			expected = Nft::with_levels({3, {0, 1, 1, 1, 2, 2, 2, 0, 0, 0}}, 10, {0}, {7, 8, 9});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(0, 'b', 2);
			expected.delta.add(0, 'a', 3);
			expected.delta.add(1, 'c', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'e', 6);
			expected.delta.add(4, 'c', 7);
			expected.delta.add(5, 'c', 8);
			expected.delta.add(6, 'c', 9);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in the rhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'c', 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, DONT_CARE, 1);
			b.delta.add(0, DONT_CARE, 2);
			b.delta.add(0, DONT_CARE, 3);
			b.delta.add(1, 'c', 4);
			b.delta.add(2, 'd', 5);
			b.delta.add(3, 'e', 6);

			expected = Nft::with_levels({3, {0, 1, 2, 2, 2, 0, 0, 0}}, 8, {0}, {5, 6, 7});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'c', 2);
			expected.delta.add(1, 'd', 3);
			expected.delta.add(1, 'e', 4);
			expected.delta.add(2, 'c', 5);
			expected.delta.add(3, 'c', 6);
			expected.delta.add(4, 'c', 7);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in both lhs and rhs. In lhs, DONT_CARE is at a higher level than it is in rhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, DONT_CARE, 1);
			a.delta.add(1, DONT_CARE, 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, DONT_CARE, 1);
			b.delta.add(0, DONT_CARE, 2);
			b.delta.add(0, DONT_CARE, 3);
			b.delta.add(1, 'c', 4);
			b.delta.add(2, 'd', 5);
			b.delta.add(3, 'e', 6);

			expected = Nft::with_levels({3, {0, 1, 1, 1, 2, 2, 2, 0, 0, 0}}, 10, {0}, {7, 8, 9});
			expected.delta.add(0, DONT_CARE, 1);
			expected.delta.add(0, DONT_CARE, 2);
			expected.delta.add(0, DONT_CARE, 3);
			expected.delta.add(1, 'c', 4);
			expected.delta.add(2, 'd', 5);
			expected.delta.add(3, 'e', 6);
			expected.delta.add(4, DONT_CARE, 7);
			expected.delta.add(5, DONT_CARE, 8);
			expected.delta.add(6, DONT_CARE, 9);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in the rhs at a higher level than it is in the lhs.") {
			a = Nft::with_levels({3, {0, 1, 0}}, 3, {0}, {2});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, DONT_CARE, 2);

			b = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, DONT_CARE, 2);

			expected = Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, DONT_CARE, 2);
			expected.delta.add(2, DONT_CARE, 3);

			res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

			CHECK(are_equivalent(res, expected));
		}
	}
} // }}}

TEST_CASE("mata::nft::intersection() with jump_mode == JumpMode::RepeatSymbol") {
	Nft a, b, res;
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	SECTION("Intersection of empty automata") {
		res = intersection(a, b, &prod_map, JumpMode::AppendDontCares);

		REQUIRE(res.initial.empty());
		REQUIRE(res.final.empty());
		REQUIRE(res.delta.empty());
		REQUIRE(prod_map.empty());
	}

	SECTION("Intersection of empty automata 2") {
		res = intersection(a, b, nullptr, JumpMode::AppendDontCares);

		REQUIRE(res.initial.empty());
		REQUIRE(res.final.empty());
		REQUIRE(res.delta.empty());
	}

	a.add_state(5);
	b.add_state(6);

	SECTION("Intersection of automata with no transitions") {
		a.initial = {1, 3};
		a.final = {3, 5};

		b.initial = {4, 6};
		b.final = {4, 2};

		REQUIRE(!a.initial.empty());
		REQUIRE(!b.initial.empty());
		REQUIRE(!a.final.empty());
		REQUIRE(!b.final.empty());

		res = intersection(a, b, &prod_map);

		REQUIRE(!res.initial.empty());
		REQUIRE(!res.final.empty());

		State init_fin_st = prod_map[{3, 4}];

		REQUIRE(res.initial[init_fin_st]);
		REQUIRE(res.final[init_fin_st]);
	}

	a.add_state(10);
	b.add_state(14);

	SECTION("Intersection of automata with some transitions") {
		FILL_WITH_AUT_A(a);
		FILL_WITH_AUT_B(b);

		res = intersection(a, b, &prod_map);

		REQUIRE(res.initial[prod_map[{1, 4}]]);
		REQUIRE(res.initial[prod_map[{3, 4}]]);
		REQUIRE(res.final[prod_map[{5, 2}]]);

		// for (const auto& c : prod_map) std::cout << c.first.first << "," << c.first.second << " -> " << c.second <<
		// "\n"; std::cout << prod_map[{7, 2}] << " " <<  prod_map[{1, 2}] << '\n';
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{3, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{10, 8}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'a', prod_map[{10, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 4}], 'b', prod_map[{7, 6}]));
		REQUIRE(res.delta.contains(prod_map[{3, 6}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 2}], 'a', prod_map[{3, 0}]));
		REQUIRE(res.delta.contains(prod_map[{7, 2}], 'a', prod_map[{5, 0}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 2}], 'b', prod_map[{1, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 0}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{1, 2}], 'a', prod_map[{10, 0}]));
		REQUIRE(res.delta.contains(prod_map[{1, 2}], 'a', prod_map[{3, 0}]));
		// REQUIRE(res.delta.contains(prod_map[{1, 2}], 'b', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 0}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{5, 0}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{5, 2}], 'a', prod_map[{5, 0}]));
		REQUIRE(res.delta.contains(prod_map[{10, 6}], 'a', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 6}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 6}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 8}], 'b', prod_map[{7, 4}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{3, 6}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{3, 8}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 4}], 'b', prod_map[{1, 6}]));
		REQUIRE(res.delta.contains(prod_map[{7, 4}], 'a', prod_map[{5, 6}]));
		// REQUIRE(res.delta.contains(prod_map[{7, 4}], 'b', prod_map[{1, 6}]));
		REQUIRE(res.delta.contains(prod_map[{1, 6}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{1, 6}], 'a', prod_map[{10, 2}]));
		// REQUIRE(res.delta.contains(prod_map[{10, 2}], 'b', prod_map[{7, 2}]));
		REQUIRE(res.delta.contains(prod_map[{10, 2}], 'a', prod_map[{7, 0}]));
		REQUIRE(res.delta.contains(prod_map[{7, 0}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{7, 0}], 'a', prod_map[{3, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 2}], 'a', prod_map[{7, 0}]));
		REQUIRE(res.delta.contains(prod_map[{5, 6}], 'a', prod_map[{5, 2}]));
		REQUIRE(res.delta.contains(prod_map[{3, 4}], 'a', prod_map[{7, 6}]));
		REQUIRE(res.delta.contains(prod_map[{3, 4}], 'a', prod_map[{7, 8}]));
		REQUIRE(res.delta.contains(prod_map[{7, 8}], 'b', prod_map[{1, 4}]));
	}

	SECTION("Intersection of automata with some transitions but without a final state") {
		FILL_WITH_AUT_A(a);
		FILL_WITH_AUT_B(b);
		b.final = {12};

		res = intersection(a, b, &prod_map);

		REQUIRE(res.initial[prod_map[{1, 4}]]);
		REQUIRE(res.initial[prod_map[{3, 4}]]);
		REQUIRE(res.is_lang_empty());
	}

	Nft expected;
	SECTION("Intersection of transducers with epsilon transitions.") {
		SECTION("The intersection results in an empty language.") {
			a = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			a.delta.add(0, EPSILON, 1);
			a.delta.add(1, 'b', 2);

			b = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			b.delta.add(0, 'b', 1);
			b.delta.add(1, EPSILON, 2);

			res = intersection(a, b);

			CHECK(!res.initial.empty());
			CHECK(res.final.empty());
			CHECK(res.is_lang_empty());
		}

		SECTION("Epsilon is treated as an alphabet symbol.") {
			a = Nft::with_levels({2, {0, 1, 1, 0, 0}}, 5, {0}, {3, 4});
			a.delta.add(0, EPSILON, 1);
			a.delta.add(0, 'b', 2);
			a.delta.add(1, 'a', 3);
			a.delta.add(2, 'a', 4);
			a.delta.add(4, EPSILON, 4);

			b = Nft::with_levels({2, {0, 1, 1, 0}}, 4, {0}, {3});
			b.delta.add(0, EPSILON, 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(1, 'a', 3);
			b.delta.add(1, 'b', 3);
			b.delta.add(2, 'a', 3);

			expected = Nft::with_levels({2, {0, 1, 1, 0, 0}}, 5, {0}, {3, 4});
			expected.delta.add(0, EPSILON, 1);
			expected.delta.add(0, 'b', 2);
			expected.delta.add(1, 'a', 3);
			expected.delta.add(2, 'a', 4);
			// a's whole-round EPSILON jump on state 4 has no matching round in b.

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}
	}

	SECTION("Intersection of linear transducers with multiple levels.") {
		SECTION("Intersection 1") {
			a = Nft::with_levels({4, {0, 1, 3, 0}}, 4, {0}, {3});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'b', 2);
			a.delta.add(2, 'c', 3);

			b = Nft::with_levels({4, {0, 2, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'b', 2);

			expected = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'b', 2);
			expected.delta.add(2, 'b', 3);
			expected.delta.add(3, 'c', 4);

			res = intersection(a, b);

			CHECK(res.is_lang_empty());
			CHECK(!are_equivalent(res, expected));
		}

		SECTION("Intersection 2") {
			a = Nft::with_levels({4, {0, 1, 3, 0}}, 4, {0}, {3});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'a', 2);
			a.delta.add(2, 'a', 3);

			b = Nft::with_levels({4, {0, 2, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'a', 2);

			expected = Nft::with_levels({4, {0, 1, 2, 3, 0}}, 5, {0}, {4});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'a', 3);
			expected.delta.add(3, 'a', 4);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("Intersection 3") {
			a = Nft::with_levels({2, {0, 0}}, 2, {0}, {1});
			a.delta.add(0, 'a', 1);

			b = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'b', 2);

			expected = b;

			res = intersection(a, b);

			CHECK(!are_equivalent(res, expected));
		}

		SECTION("Intersection 4") {
			a = Nft::with_levels({2, {0, 0}}, 2, {0}, {1});
			a.delta.add(0, 'a', 1);

			b = Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'a', 2);

			expected = b;

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("Intersection 5") {
			a = Nft::with_levels({5, {0, 2, 3, 0}}, 4, {0}, {3});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'a', 2);
			a.delta.add(2, 'b', 3);

			b = Nft::with_levels({5, {0, 1, 3, 4, 0}}, 5, {0}, {4});
			b.delta.add(0, 'a', 1);
			b.delta.add(1, 'a', 2);
			b.delta.add(2, 'b', 3);
			b.delta.add(3, 'b', 4);

			expected = Nft::with_levels({5, {0, 1, 2, 3, 4, 0}}, 6, {0}, {5});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'a', 3);
			expected.delta.add(3, 'b', 4);
			expected.delta.add(4, 'b', 5);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}
	}

	SECTION("Intersection of complex transducers with multiple levels and an epsilon transition") {
		a = Nft::with_levels({3, {0, 1, 1, 2, 2, 0, 0, 0}}, 8, {0}, {5, 6, 7});
		a.delta.add(0, 'a', 1);
		a.delta.add(0, 'b', 2);
		a.delta.add(0, 'a', 4);
		a.delta.add(1, 'c', 3);
		a.delta.add(2, 'a', 4);
		a.delta.add(2, 'c', 7);
		a.delta.add(3, 'a', 5);
		a.delta.add(4, 'b', 6);
		a.delta.add(5, 'a', 3);
		a.delta.add(6, EPSILON, 4);
		a.delta.add(7, 'c', 2);

		b = Nft::with_levels({3, {0, 1, 2, 0, 0}}, 5, {0}, {3, 4});
		b.delta.add(0, 'a', 1);
		b.delta.add(0, 'b', 1);
		b.delta.add(0, 'a', 3);
		b.delta.add(1, 'a', 2);
		b.delta.add(1, 'c', 4);
		b.delta.add(2, 'b', 4);
		b.delta.add(3, EPSILON, 3);
		b.delta.add(4, 'c', 4);

		expected = Nft::with_levels({3, {0, 1, 2, 0, 1, 0}}, 6, {0}, {3, 5});
		expected.delta.add(0, 'a', 1);
		expected.delta.add(0, 'b', 1);
		expected.delta.add(0, 'b', 4);
		expected.delta.add(1, 'a', 2);
		expected.delta.add(2, 'b', 3);
		expected.delta.add(4, 'c', 5);
		expected.delta.add(5, 'c', 4);

		res = intersection(a, b);

		CHECK(are_equivalent(res, expected));
	}

	SECTION("Intersection of transducers with the DONT_CARE symbol") {
		SECTION("DONT_CARE is in the lhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, DONT_CARE, 1);
			a.delta.add(1, 'c', 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, 'a', 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(0, 'a', 3);
			b.delta.add(1, 'c', 4);
			b.delta.add(2, 'd', 5);
			b.delta.add(3, 'e', 6);

			expected = Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'c', 2);
			expected.delta.add(2, 'c', 3);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in the rhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, 'c', 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, 'a', 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(0, 'a', 3);
			b.delta.add(1, DONT_CARE, 4);
			b.delta.add(2, DONT_CARE, 5);
			b.delta.add(3, DONT_CARE, 6);

			expected = Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, 'c', 3);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in both lhs and rhs. In lhs, DONT_CARE is at a smaller level than it is in rhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, DONT_CARE, 1);
			a.delta.add(1, 'c', 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, 'a', 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(0, 'a', 3);
			b.delta.add(1, DONT_CARE, 4);
			b.delta.add(2, DONT_CARE, 5);
			b.delta.add(3, DONT_CARE, 6);

			expected = Nft::with_levels({3, {0, 1, 2, 0}}, 3, {0}, {3});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(0, 'b', 1);
			expected.delta.add(1, DONT_CARE, 2);
			expected.delta.add(2, 'c', 3);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		SECTION("DONT_CARE is in the rhs at a smaller level than it is in the lhs.") {
			a = Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2});
			a.delta.add(0, 'a', 1);
			a.delta.add(1, DONT_CARE, 2);

			b = Nft::with_levels({3, {0, 1, 1, 1, 0, 0, 0}}, 7, {0}, {4, 5, 6});
			b.delta.add(0, 'a', 1);
			b.delta.add(0, 'b', 2);
			b.delta.add(0, 'a', 3);
			b.delta.add(1, DONT_CARE, 4);
			b.delta.add(2, DONT_CARE, 5);
			b.delta.add(3, DONT_CARE, 6);

			expected = Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3});
			expected.delta.add(0, 'a', 1);
			expected.delta.add(1, 'a', 2);
			expected.delta.add(2, DONT_CARE, 3);

			res = intersection(a, b);

			CHECK(are_equivalent(res, expected));
		}

		// A waiting side must resume the SAME jump it parked: the product state for a pending jump is keyed
		//  by the pending symbol, so a different jump from the same source state cannot hijack the run.
		SECTION("The waiting side resumes its own pending jump") {
			Nft lhs{Nft::with_levels(Levels{2, {0}}, 1, {0}, {0})};
			lhs.delta.add(0, 'a', 0);
			lhs.delta.add(0, 'b', 0);

			Nft rhs{Nft::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
			rhs.delta.add(0, 'a', 1);
			rhs.delta.add(1, 'b', 0);

			res = intersection(lhs, rhs);
			CHECK(!res.is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));
			CHECK(res.is_in_lang_by_levels({mata::Word{}, mata::Word{}}));
		}

		SECTION("A pending jump is not resolved by a different symbol from the same source state") {
			Nft lhs{Nft::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
			lhs.delta.add(0, 'b', 1);
			lhs.delta.add(1, 'a', 0);
			lhs.delta.add(1, 'b', 0);

			Nft rhs{Nft::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
			rhs.delta.add(0, 'a', 0);
			rhs.delta.add(0, 'b', 0);
			rhs.delta.add(1, 'a', 0);

			res = intersection(lhs, rhs);
			CHECK(!res.is_in_lang_by_levels({mata::Word{'b'}, mata::Word{'a'}}));
			CHECK(!res.is_in_lang_by_levels({mata::Word{'b', 'b'}, mata::Word{'a', 'a'}}));
		}

		// A waiting side mid-way through a DONT_CARE jump must resume that jump, not another jump from its source
		//  state: the LHS reaches its final state only through the jump (b, b), so (a, b) is not in the intersection.
		SECTION("The waiting side resumes its own DONT_CARE jump") {
			Nft lhs{Nft::with_levels(Levels{2, {0, 0}}, 2, {0}, {0})};
			lhs.delta.add(0, DONT_CARE, 1);
			lhs.delta.add(0, 'b', 0);

			SECTION("matched by a specific symbol") {
				Nft rhs{Nft::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
				rhs.delta.add(0, 'a', 1);
				rhs.delta.add(1, 'b', 0);

				CHECK(!intersection(lhs, rhs).is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));
				// Through its own DONT_CARE jump, the LHS accepts (a, b).
				lhs.final.insert(1);
				CHECK(intersection(lhs, rhs).is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));
			}

			SECTION("matched by DONT_CARE") {
				Nft rhs{Nft::with_levels(Levels{2, {0, 1}}, 2, {0}, {0})};
				rhs.delta.add(0, DONT_CARE, 1);
				rhs.delta.add(1, 'b', 0);

				res = intersection(lhs, rhs);
				CHECK(!res.is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));
				CHECK(res.is_in_lang_by_levels({mata::Word{'b'}, mata::Word{'b'}}));
			}
		}

		// EPSILON is a symbol of a jump too: a side waiting inside its EPSILON jump must read EPSILON on the next
		//  level, not another jump of its source state. The LHS has only the rounds (EPSILON, EPSILON) and (a, a).
		SECTION("The waiting side resumes its own EPSILON jump") {
			Nft lhs{Nft::with_levels(Levels{2, {0, 0}}, 2, {0}, {1})};
			lhs.delta.add(0, EPSILON, 1);
			lhs.delta.add(0, 'a', 1);

			Nft rhs{Nft::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
			rhs.delta.add(0, EPSILON, 1);
			rhs.delta.add(1, 'a', 2);
			rhs.delta.add(1, EPSILON, 2);

			res = intersection(lhs, rhs);
			CHECK(!res.is_in_lang_by_levels({mata::Word{}, mata::Word{'a'}}));
			// Through its own EPSILON jump, the LHS meets the round (EPSILON, EPSILON) of the RHS.
			CHECK(res.is_in_lang_by_levels({mata::Word{}, mata::Word{}}));
		}
	}
}

TEST_CASE("mata::nft::intersection() for profiling", "[.profiling],[intersection]") {
	Nft a{4};
	a.initial.insert(0);
	a.final.insert({0, 2, 3});
	a.delta.add(0, 'a', 0);
	a.delta.add(0, 'b', 0);
	a.delta.add(0, 'c', 1);
	a.delta.add(1, 'a', 3);
	a.delta.add(1, 'b', 2);

	Nft b{9};
	b.initial.insert(0);
	b.final.insert({2, 4, 8, 7});
	b.delta.add(0, 'b', 1);
	b.delta.add(0, 'a', 2);
	b.delta.add(0, 'c', 3);
	b.delta.add(2, 'a', 8);
	b.delta.add(2, 'b', 8);
	b.delta.add(3, 'a', 6);
	b.delta.add(3, 'a', 4);
	b.delta.add(3, 'a', 7);

	for (size_t i{0}; i < 10'000; ++i) { Nft result{intersection(a, b, nullptr, JumpMode::AppendDontCares)}; }
}

TEST_CASE("mata::nft::Move semantics", "[.profiling][std::move]") {
	Nft b{10};
	b.initial.insert(0);
	b.final.insert({2, 4, 8, 7});
	b.delta.add(0, 'b', 1);
	b.delta.add(0, 'a', 2);
	b.delta.add(0, 'c', 3);
	b.delta.add(2, 'a', 8);
	b.delta.add(2, 'b', 8);
	b.delta.add(3, 'a', 6);
	b.delta.add(3, 'a', 4);
	b.delta.add(3, 'a', 7);

	for (size_t i{0}; i < 1'000'000; ++i) {
		Nft a{std::move(b)};
		a.initial.insert(1);
		b = std::move(a);
	}
}

TEST_CASE("mata::nft::intersection() keeps no room for the target pairs a symbol post skips") {
	// In JumpMode::RepeatSymbol the class product skips every pair whose target on either side sits at an
	//  already-passed level: the lhs 'a' targets on level 2 (<= rhs source level 2) and symmetrically on the
	//  other side. Only the two level-0 targets per side can pair, so the surviving post must hold exactly their
	//  2x2 pairs, with no room left for the 5x3 pairs visited.
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	Nft lhs{Nft::with_levels({3, {0, 2, 0, 0, 2, 2, 2}}, 7, {0}, {2})};
	lhs.delta.add(0, 'x', 1);
	lhs.delta.add(1, 'a', 2);
	lhs.delta.add(1, 'a', 3);
	lhs.delta.add(1, 'a', 4);
	lhs.delta.add(1, 'a', 5);
	lhs.delta.add(1, 'a', 6);

	Nft rhs{Nft::with_levels({3, {0, 2, 0, 0, 2}}, 5, {0}, {2})};
	rhs.delta.add(0, 'x', 1);
	rhs.delta.add(1, 'a', 2);
	rhs.delta.add(1, 'a', 3);
	rhs.delta.add(1, 'a', 4);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::RepeatSymbol)};

	const State middle{prod_map[{1, 1}]};
	const StatePost& middle_post{result.delta.state_post(middle)};
	const auto symbol_post{middle_post.find('a')};
	REQUIRE(symbol_post != middle_post.end());
	CHECK(symbol_post->targets.size() == 4);
	CHECK(symbol_post->targets.capacity() == 4);
	CHECK(result.delta.num_of_transitions() == 5);
}

TEST_CASE("mata::nft::intersection() keeps no room for the DONT_CARE target pairs a symbol post skips") {
	// The same skip in process_dont_care(): of the 5x3 targets only the two level-0 targets per side pass the
	//  level filter, so the surviving 'b' post must hold exactly their 2x2 pairs.
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	Nft lhs{Nft::with_levels({3, {0, 2, 0, 0, 2, 2, 2}}, 7, {0}, {2})};
	lhs.delta.add(0, 'x', 1);
	lhs.delta.add(1, DONT_CARE, 2);
	lhs.delta.add(1, DONT_CARE, 3);
	lhs.delta.add(1, DONT_CARE, 4);
	lhs.delta.add(1, DONT_CARE, 5);
	lhs.delta.add(1, DONT_CARE, 6);

	Nft rhs{Nft::with_levels({3, {0, 2, 0, 0, 2}}, 5, {0}, {2})};
	rhs.delta.add(0, 'x', 1);
	rhs.delta.add(1, 'b', 2);
	rhs.delta.add(1, 'b', 3);
	rhs.delta.add(1, 'b', 4);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::RepeatSymbol)};

	const State middle{prod_map[{1, 1}]};
	const StatePost& middle_post{result.delta.state_post(middle)};
	const auto symbol_post{middle_post.find('b')};
	REQUIRE(symbol_post != middle_post.end());
	CHECK(symbol_post->targets.size() == 4);
	CHECK(symbol_post->targets.capacity() == 4);
	CHECK(result.delta.num_of_transitions() == 5);
}

TEST_CASE("mata::nft::intersection() keeps no room for the target pairs a symbol post merges") {
	// Under JumpMode::RepeatSymbol, every target of 'a' in lhs is deeper than the single one in rhs, so lhs waits in
	//  state 0 for each of them: all 32 pairs pass the level filter and merge into one product state. The product
	//  post must hold that one target only.
	constexpr State num_of_lhs_targets{32};
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	Levels lhs_levels(3, num_of_lhs_targets + 1, 2);
	lhs_levels[0] = 0;
	Nft lhs{Nft::with_levels(std::move(lhs_levels), num_of_lhs_targets + 1, {0}, {1})};
	for (State target{1}; target <= num_of_lhs_targets; ++target) { lhs.delta.add(0, 'a', target); }

	Nft rhs{Nft::with_levels({3, {0, 1}}, 2, {0}, {1})};
	rhs.delta.add(0, 'a', 1);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::RepeatSymbol)};

	const StatePost& source_post{result.delta.state_post(prod_map[{0, 0}])};
	const auto symbol_post{source_post.find('a')};
	REQUIRE(symbol_post != source_post.end());
	CHECK(symbol_post->targets.size() == 1);
	// The single target fits the inline storage: nothing was reserved for the 32 merged pairs.
	CHECK(symbol_post->targets.capacity() == SmallStateSet::inline_capacity);
}

TEST_CASE("mata::nft::intersection() keeps no room for the DONT_CARE target pairs a symbol post merges") {
	// In JumpMode::RepeatSymbol, process_dont_care() appends to the symbol post the class product already
	//  created: the two lhs targets of 'a' on level 1 pair with the DONT_CARE target of rhs on level 1, so the
	//  post grows from four targets to six, the last two being fresh ids appended in order. That merge must size
	//  the post for the union instead of doubling its capacity.
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	// lhs: state 0 'a'->{1, 2} on level 1.
	Nft lhs{Nft::with_levels({3, {0, 1, 1}}, 3, {0}, {1})};
	lhs.delta.add(0, 'a', 1);
	lhs.delta.add(0, 'a', 2);

	// rhs: state 0 'a'->{1, 2, 3} on levels 1, 2, 2, plus 0 -DONT_CARE-> 4 on level 1.
	Nft rhs{Nft::with_levels({3, {0, 1, 2, 2, 1}}, 5, {0}, {1})};
	rhs.delta.add(0, 'a', 1);
	rhs.delta.add(0, 'a', 2);
	rhs.delta.add(0, 'a', 3);
	rhs.delta.add(0, DONT_CARE, 4);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::RepeatSymbol)};

	const StatePost& source_post{result.delta.state_post(prod_map[{0, 0}])};
	const auto symbol_post{source_post.find('a')};
	REQUIRE(symbol_post != source_post.end());
	CHECK(symbol_post->targets.size() == 6);
	CHECK(symbol_post->targets.capacity() == 6);
}

TEST_CASE("mata::nft::intersection() with an empty operand keeps the level count - issue #763") {
	const Nft empty3 = Nft::with_levels(3);
	const Nft sigma_star3 = mata::nft::builder::create_sigma_star_nft(size_t{3});

	const Nft result = intersection(empty3, sigma_star3);
	CHECK(result.is_lang_empty());
	CHECK(result.levels.num_of_levels == 3);
}

TEST_CASE("mata::nft::intersection() between NFTs with different level counts throws - issue #763") {
	const Nft two = Nft::with_levels(2);
	const Nft three = Nft::with_levels(3);
	CHECK_THROWS_AS(intersection(two, three), std::invalid_argument);
}

TEST_CASE("mata::nft::intersection() deduplicates repeated targets within one symbol post") {
	// Under JumpMode::RepeatSymbol a side waits in its source state whenever the other side's target is deeper, so
	//  two different combinations of targets of one symbol can give the same product state. Unlike in the NFA
	//  product, the targets collected for a symbol post therefore need deduplication, not only sorting.
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	// Both targets of 'a' in lhs sit on level 2, the single target of 'a' in rhs on level 1. lhs is the deeper side
	//  in both combinations, hence it waits in state 0 twice and both yield the pair (0, 1).
	Nft lhs{Nft::with_levels({3, {0, 2, 2}}, 3, {0}, {1, 2})};
	lhs.delta.add(0, 'a', 1);
	lhs.delta.add(0, 'a', 2);

	Nft rhs{Nft::with_levels({3, {0, 1}}, 2, {0}, {1})};
	rhs.delta.add(0, 'a', 1);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::RepeatSymbol)};

	const State source{prod_map[{0, 0}]};
	const StatePost& source_post{result.delta.state_post(source)};
	const auto symbol_post{source_post.find('a')};
	REQUIRE(symbol_post != source_post.end());
	CHECK(symbol_post->targets.size() == 1);
	CHECK(symbol_post->targets.front() == prod_map[{0, 1}]);
	CHECK(result.delta.num_of_transitions() == 1);
}

TEST_CASE("mata::nft::intersection() keeps DONT_CARE pairs from classic and wildcard passes") {
	Nft lhs{Nft::with_levels(1, 2, {0}, {1})};
	lhs.delta.add(0, DONT_CARE, 1);
	lhs.delta.add(0, 'x', 1);
	const Nft rhs{lhs};

	const Nft result{intersection(lhs, rhs)};
	const StatePost& source_post{result.delta.state_post(0)};
	REQUIRE(source_post.find(DONT_CARE) != source_post.end());
	REQUIRE(source_post.find('x') != source_post.end());
	CHECK(source_post.find(DONT_CARE)->targets.size() == 1);
	CHECK(source_post.find('x')->targets.size() == 1);
	CHECK(result.delta.num_of_transitions() == 2);
	CHECK(are_equivalent(result, lhs));
}

TEST_CASE("mata::nft::intersection() keeps exactly the symbols both state posts have") {
	// The product walks both state posts with a two-pointer merge. The operands below share one symbol per level and
	//  surround it with symbols only one of them has, so a merge that mismatches the posts shows up immediately.
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> prod_map;

	Nft lhs{Nft::with_levels({2, {0, 1, 1, 0}}, 4, {0}, {3})};
	lhs.delta.add(0, 'a', 1); // Only in lhs.
	lhs.delta.add(0, 'c', 1);
	lhs.delta.add(0, 'c', 2);
	lhs.delta.add(0, 'e', 1); // Only in lhs.
	lhs.delta.add(1, 'x', 3); // Only in lhs.
	lhs.delta.add(1, 'z', 3);
	lhs.delta.add(2, 'z', 3);

	Nft rhs{Nft::with_levels({2, {0, 1, 1, 0}}, 4, {0}, {3})};
	rhs.delta.add(0, 'b', 1); // Only in rhs.
	rhs.delta.add(0, 'c', 1);
	rhs.delta.add(0, 'c', 2);
	rhs.delta.add(0, 'd', 1); // Only in rhs.
	rhs.delta.add(1, 'y', 3); // Only in rhs.
	rhs.delta.add(1, 'z', 3);
	rhs.delta.add(2, 'z', 3);

	const Nft result{intersection(lhs, rhs, &prod_map, JumpMode::AppendDontCares)};

	// 'c' leads to all four pairs of the two targets on each side, and each of them reaches (3, 3) over 'z'.
	CHECK(result.num_of_states() == 6);
	CHECK(result.delta.num_of_transitions() == 8);
	const State source{prod_map[{0, 0}]};
	CHECK(result.delta.state_post(source).num_of_moves() == 4);
	for (const State lhs_target : {State{1}, State{2}}) {
		for (const State rhs_target : {State{1}, State{2}}) {
			const State middle{prod_map[{lhs_target, rhs_target}]};
			CHECK(result.delta.contains(source, 'c', middle));
			CHECK(result.delta.state_post(middle).num_of_moves() == 1);
			CHECK(result.delta.contains(middle, 'z', prod_map[{3, 3}]));
		}
	}
	CHECK(result.final.contains(prod_map[{3, 3}]));
}

TEST_CASE("mata::nft::intersection() does not match DONT_CARE with EPSILON (#987)") {
	Nft any_symbol{Nft::with_levels(1, 2, {0}, {1})};
	any_symbol.delta.add(0, DONT_CARE, 1);
	Nft nothing{Nft::with_levels(1, 2, {0}, {1})};
	nothing.delta.add(0, EPSILON, 1);

	for (const Nft& result : {intersection(any_symbol, nothing), intersection(nothing, any_symbol)}) {
		CHECK(result.is_lang_empty());
		CHECK(!result.is_in_lang(mata::Word{}));
	}

	Nft letter{Nft::with_levels(1, 2, {0}, {1})};
	letter.delta.add(0, 'a', 1);
	CHECK(intersection(any_symbol, letter).is_in_lang(mata::Word{'a'}));
	CHECK(intersection(letter, any_symbol).is_in_lang(mata::Word{'a'}));
}

TEST_CASE("mata::nft::intersection() reads EPSILON on every level of an EPSILON jump under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	// A single EPSILON jump over the whole round reads (EPSILON, EPSILON, EPSILON).
	Nft eps_round{Nft::with_levels({3, {0, 0}}, 2, {0}, {1})};
	eps_round.delta.add(0, EPSILON, 1);
	// An EPSILON jump from level 0 to level 2 followed by 'b' reads (EPSILON, EPSILON, 'b').
	Nft eps_then_b{Nft::with_levels({3, {0, 2, 0}}, 3, {0}, {2})};
	eps_then_b.delta.add(0, EPSILON, 1);
	eps_then_b.delta.add(1, 'b', 2);

	const auto by_levels = [](const mata::Symbol first, const mata::Symbol second, const mata::Symbol third) {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, first, 1);
		nft.delta.add(1, second, 2);
		nft.delta.add(2, third, 3);
		return nft;
	};
	const Nft eps_a_b{by_levels(EPSILON, 'a', 'b')};
	const Nft eps_eps_eps{by_levels(EPSILON, EPSILON, EPSILON)};
	const Nft eps_eps_b{by_levels(EPSILON, EPSILON, 'b')};

	const auto check = [&](const Nft& jumping, const Nft& stepping, const std::vector<mata::Word>& tapes,
						   const bool expected) {
		const Nft reference{intersection(jumping.unwind_jumps({DONT_CARE}, jump_mode), stepping, nullptr, jump_mode)};
		for (const Nft& result :
			 {intersection(jumping, stepping, nullptr, jump_mode),
			  intersection(stepping, jumping, nullptr, jump_mode)}) {
			CHECK(result.is_in_lang_by_levels(tapes, false, jump_mode) == expected);
			CHECK(result.is_lang_empty() == !expected);
			CHECK(are_equivalent(result, reference, jump_mode));
		}
	};
	// The side waiting behind the EPSILON jump reads EPSILON, so the other side cannot read letters there.
	check(eps_round, eps_a_b, {{}, {'a'}, {'b'}}, false);
	check(eps_round, eps_eps_eps, {{}, {}, {}}, true);
	check(eps_then_b, eps_a_b, {{}, {'a'}, {'b'}}, false);
	check(eps_then_b, eps_eps_b, {{}, {}, {'b'}}, true);
}

TEST_CASE("mata::nft::intersection() synchronizes whole-round EPSILON jumps under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft jumping{Nft::with_levels(2, 2, {0}, {1})};
	jumping.delta.add(0, EPSILON, 1);
	const Nft empty_run{Nft::with_levels(2, 1, {0}, {0})};
	const Nft unwound{jumping.unwind_jumps({DONT_CARE}, jump_mode)};
	const Nft empty_reference{intersection(unwound, empty_run, nullptr, jump_mode)};
	REQUIRE(empty_reference.is_lang_empty());
	CHECK(are_equivalent(intersection(jumping, empty_run, nullptr, jump_mode), empty_reference, jump_mode));
	CHECK(are_equivalent(intersection(empty_run, jumping, nullptr, jump_mode), empty_reference, jump_mode));

	const Nft both_jumps{intersection(jumping, jumping, nullptr, jump_mode)};
	CHECK(both_jumps.is_in_lang_by_levels({{EPSILON}, {EPSILON}}, false, jump_mode));
	CHECK(are_equivalent(both_jumps, intersection(unwound, unwound, nullptr, jump_mode), jump_mode));

	// On one level, EPSILON does not jump over a round and the one-sided move is still allowed.
	Nft one_level{Nft::with_levels(1, 2, {0}, {1})};
	one_level.delta.add(0, EPSILON, 1);
	CHECK_FALSE(intersection(one_level, Nft::with_levels(1, 1, {0}, {0}), nullptr, jump_mode).is_lang_empty());
}

TEST_CASE("mata::nft::intersection() synchronizes whole-round EPSILON jumps under RepeatSymbol") {
	Nft jumping{Nft::with_levels(2, 2, {0}, {1})};
	jumping.delta.add(0, EPSILON, 1);
	jumping.delta.add(0, 'a', 1);
	Nft mixed{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	mixed.delta.add(0, EPSILON, 1);
	mixed.delta.add(1, 'a', 2);
	const Nft mixed_reference{intersection(jumping.unwind_jumps({DONT_CARE}), mixed)};
	REQUIRE(mixed_reference.is_lang_empty());
	for (const Nft& result : {intersection(jumping, mixed), intersection(mixed, jumping)}) {
		CHECK(result.is_lang_empty());
		CHECK(are_equivalent(result, mixed_reference));
	}

	const Nft empty_run{Nft::with_levels(2, 1, {0}, {0})};
	CHECK(intersection(jumping, empty_run).is_lang_empty());
	CHECK(intersection(empty_run, jumping).is_lang_empty());

	Nft eps_chain{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	eps_chain.delta.add(0, EPSILON, 1);
	eps_chain.delta.add(1, EPSILON, 2);
	const Nft eps_reference{intersection(jumping.unwind_jumps({DONT_CARE}), eps_chain)};
	REQUIRE(!eps_reference.is_lang_empty());
	for (const Nft& result : {intersection(jumping, eps_chain), intersection(eps_chain, jumping)}) {
		CHECK(result.is_in_lang_by_levels({{}, {}}));
		CHECK(are_equivalent(result, eps_reference));
	}
	CHECK(intersection(jumping, jumping).is_in_lang_by_levels({{}, {}}));
}

TEST_CASE("mata::nft::intersection() does not match EPSILON with jump padding under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft jumping{Nft::with_levels({2, {0, 0}}, 2, {0}, {1})};
	jumping.delta.add(0, 'a', 1);
	Nft stepping{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	stepping.delta.add(0, 'a', 1);
	stepping.delta.add(1, EPSILON, 2);

	const Nft reference{intersection(jumping.unwind_jumps({DONT_CARE}, jump_mode), stepping, nullptr, jump_mode)};
	CHECK(are_equivalent(intersection(jumping, stepping, nullptr, jump_mode), reference, jump_mode));
	CHECK(are_equivalent(intersection(stepping, jumping, nullptr, jump_mode), reference, jump_mode));
}

TEST_CASE("mata::nft::algorithms::product() takes a named final-state predicate - issue #769") {
	Nft lhs{Nft::with_levels(1, 2, {0}, {1})};
	lhs.delta.add(0, 'a', 1);
	Nft rhs{Nft::with_levels(1, 2, {0}, {0, 1})};
	rhs.delta.add(0, 'a', 1);

	const std::function<bool(State, State)> both_final{[&](const State lhs_state, const State rhs_state) {
		return lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state);
	}};
	const Nft result{algorithms::product(lhs, rhs, both_final)};
	CHECK(result.final.size() == 1);
	CHECK(result.delta.num_of_transitions() == 1);
}

TEST_CASE("mata::nft::algorithms::composition_product() preserves EPSILON jump padding under AppendDontCares") {
	const JumpMode jump_mode{JumpMode::AppendDontCares};
	Nft jumping{Nft::with_levels(2, 2, {0}, {1})};
	jumping.delta.add(0, EPSILON, 1);
	Nft stepping{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	stepping.delta.add(0, EPSILON, 1);
	stepping.delta.add(1, 'a', 2);

	const auto product = [&](const Nft& lhs, const Nft& rhs) {
		return algorithms::composition_product(
			lhs, rhs, [&](State ls, State rs) { return lhs.final.contains(ls) && rhs.final.contains(rs); }, jump_mode,
			Limits::max_state, Limits::max_state
		);
	};
	const Nft unwound{jumping.unwind_jumps({DONT_CARE}, jump_mode)};
	CHECK(are_equivalent(product(jumping, stepping), product(unwound, stepping), jump_mode));

	// Unlike intersection, the composition product matches EPSILON against DONT_CARE and emits EPSILON.
	stepping.delta.add(1, DONT_CARE, 2);
	CHECK(are_equivalent(product(stepping, jumping), product(stepping, unwound), jump_mode));
}

TEST_CASE("mata::nft::intersection() pairs one-sided same-level EPSILON moves") {
	// A one-sided EPSILON transition to a target of the same level reads nothing on any tape, so
	//  the other side may stay in its source state for that round. The two-pointer symbol merge
	//  used to pair a symbol only when both sides had it, so such an EPSILON SymbolPost vanished
	//  and the product lost the words accepted by taking the EPSILON move.
	// The empty word on one level: rhs moves 0-EPSILON->1 while lhs stays in its initial final state.
	Nft lhs{Nft::with_levels({1, {0}}, 1, {0}, {0})};
	Nft rhs{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
	rhs.delta.add(0, EPSILON, 1);

	const Nft result{intersection(lhs, rhs)};
	CHECK(result.is_in_lang_by_levels({mata::Word{}}));

	// The same at level 1, where the round is observable: after lhs reads 'a' on both tapes
	//  (a level-0-to-level-0 transition), lhs takes a same-level EPSILON to a state reading 'b'
	//  while rhs reads 'b' directly. Without the fix the EPSILON round is dropped and the 'b'
	//  round has nothing to pair with, so ('a', 'b') is lost.
	Nft eps_side{Nft::with_levels({2, {0, 1, 1, 0}}, 4, {0}, {3})};
	eps_side.delta.add(0, 'a', 1);
	eps_side.delta.add(1, EPSILON, 2);
	eps_side.delta.add(2, 'b', 3);
	Nft plain_side{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	plain_side.delta.add(0, 'a', 1);
	plain_side.delta.add(1, 'b', 2);

	const Nft level_result{intersection(eps_side, plain_side)};
	CHECK(level_result.is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));

	// A one-sided EPSILON crossing levels stays dropped: pairing it would read one tape against
	//  a side that does not move.
	Nft cross_level{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	cross_level.delta.add(0, EPSILON, 1);
	cross_level.delta.add(1, 'b', 2);
	const Nft cross_result{intersection(cross_level, plain_side)};
	CHECK(!cross_result.is_in_lang_by_levels({mata::Word{'a'}, mata::Word{'b'}}));
}

TEST_CASE("mata::nft::intersection() allocates a partial bitmap word at activation") {
	Nft lhs{Nft::with_levels({2, {0}}, 1, {0}, {0})};
	lhs.delta.add(0, 0, 0);
	Nft rhs{Nft::with_levels(2)};
	const State initial{rhs.add_state_with_level(0)};
	rhs.initial = {initial};
	rhs.final = {initial};
	for (State target{0}; target < 128; ++target) {
		const State level_one{rhs.add_state_with_level(1)};
		rhs.delta.add(initial, 0, level_one);
	}

	const Nft result{intersection(lhs, rhs, nullptr, JumpMode::RepeatSymbol)};
	CHECK(result.num_of_states() >= 129);
	CHECK(result.is_in_lang_by_levels({mata::Word{}, mata::Word{}}));
}
