/** @file
 * @brief Tests for the BDDs of mintermization.
 */

#include <array>
#include <functional>

#include <catch2/catch_test_macros.hpp>

#include "mata/utils/bdd.hh"

using mata::BDD;
using mata::BddManager;

TEST_CASE("mata::BDD") {
	BddManager manager{};
	const BDD a{manager.new_var()};
	const BDD b{manager.new_var()};
	const BDD c{manager.new_var()};

	SECTION("Constants") {
		CHECK(manager.one().is_one());
		CHECK(manager.zero().is_zero());
		CHECK((!manager.one()) == manager.zero());
		CHECK((a * !a).is_zero());
		CHECK((a + !a).is_one());
		CHECK(manager.one().node_count() == 1);
	}

	SECTION("Equal functions are equal handles") {
		CHECK((a * b) + (a * !b) == a);
		CHECK((!(a * b)) == !a + !b);
		CHECK((a + b) * c == (a * c) + (b * c));
		CHECK((!!a) == a);
		CHECK(a != b);
		CHECK(std::hash<BDD>{}((a * b) + (a * !b)) == std::hash<BDD>{}(a));
	}

	SECTION("Implication") {
		CHECK((a * b).leq(a));
		CHECK_FALSE(a.leq(a * b));
		CHECK(a <= a + c);
		CHECK(manager.zero() <= a);
		CHECK(a <= manager.one());
	}

	SECTION("Evaluation and size") {
		const BDD f{(a + !b) * (c + !a)};
		CHECK(f.node_count() == 4);
		for (unsigned assignment{0}; assignment < 8; ++assignment) {
			const bool va{(assignment & 1U) != 0};
			const bool vb{(assignment & 2U) != 0};
			const bool vc{(assignment & 4U) != 0};
			CHECK(f.eval(std::array{va, vb, vc}) == ((va || !vb) && (vc || !va)));
		}
	}

	SECTION("Compound assignment") {
		BDD f{a};
		f *= b;
		f += c;
		CHECK(f == (a * b) + c);
	}
}
