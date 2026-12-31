/** @file
 * @brief Tests for projection of the levels of NFTs.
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

TEST_CASE("mata::nft::project_out(jump_mode == JumpMode::AppendDontCares)") {
	SECTION("LINEAR") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		Nft atm(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0 = project_out(atm, OrdVector<Level>{0}, JumpMode::AppendDontCares);
			Nft proj0_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_expected.delta.add(0, 1, 1);
			proj0_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj0, proj0_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1 = project_out(atm, 1, JumpMode::AppendDontCares);
			Nft proj1_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_expected.delta.add(0, 0, 1);
			proj1_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj1, proj1_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2 = project_out(atm, 2, JumpMode::AppendDontCares);
			Nft proj2_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_expected.delta.add(0, 0, 1);
			proj2_expected.delta.add(1, 1, 2);
			CHECK(are_equivalent(proj2, proj2_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("LOOP") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 0);
		delta.add(3, 4, 3);

		Nft atm_loop(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_loop = project_out(atm_loop, 0, JumpMode::AppendDontCares);
			Nft proj0_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_loop_expected.delta.add(0, DONT_CARE, 0);
			proj0_loop_expected.delta.add(0, 1, 1);
			proj0_loop_expected.delta.add(1, 2, 2);
			proj0_loop_expected.delta.add(2, DONT_CARE, 2);
			CHECK(are_equivalent(proj0_loop, proj0_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_loop = project_out(atm_loop, 1, JumpMode::AppendDontCares);
			Nft proj1_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_loop_expected.delta.add(0, 3, 0);
			proj1_loop_expected.delta.add(0, 0, 1);
			proj1_loop_expected.delta.add(1, 2, 2);
			proj1_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj1_loop, proj1_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_loop = project_out(atm_loop, 2, JumpMode::AppendDontCares);
			Nft proj2_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_loop_expected.delta.add(0, 3, 0);
			proj2_loop_expected.delta.add(0, 0, 1);
			proj2_loop_expected.delta.add(1, 1, 2);
			proj2_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_loop, proj2_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			Nft atm_empty(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {}));
			CHECK_THROWS_AS(project_out(atm_empty, {0, 1, 2}, JumpMode::AppendDontCares), std::invalid_argument);
			// Nft proj012_empty = project_out(atm_empty, { 0, 1, 2 }, JumpMode::AppendDontCares);
			// CHECK(are_equivalent(proj012_empty, Nft::with_levels(0), JumpMode::AppendDontCares));
		}
	}

	SECTION("COMPLEX") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 3);
		delta.add(3, 4, 2);

		Nft nft_complex(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_complex = project_out(nft_complex, 0, JumpMode::AppendDontCares);
			Nft proj0_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_complex_expected.delta.add(0, 1, 1);
			proj0_complex_expected.delta.add(0, DONT_CARE, 2);
			proj0_complex_expected.delta.add(1, 2, 2);
			proj0_complex_expected.delta.add(2, DONT_CARE, 1);
			CHECK(are_equivalent(proj0_complex, proj0_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_complex = project_out(nft_complex, 1, JumpMode::AppendDontCares);
			Nft proj1_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_complex_expected.delta.add(0, 0, 1);
			proj1_complex_expected.delta.add(0, 3, 2);
			proj1_complex_expected.delta.add(1, 2, 2);
			proj1_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj1_complex, proj1_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_complex = project_out(nft_complex, OrdVector<Level>{2}, JumpMode::AppendDontCares);
			Nft proj2_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_complex_expected.delta.add(0, 0, 1);
			proj2_complex_expected.delta.add(0, 3, 2);
			proj2_complex_expected.delta.add(1, 1, 2);
			proj2_complex_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));

			proj2_complex = project_to(nft_complex, OrdVector<Level>{2});
			proj2_complex_expected = Nft::with_levels({1, {0, 0}}, 2, {0}, {1});
			proj2_complex_expected.delta.add(0, 2, 1);
			proj2_complex_expected.delta.add(0, 3, 1);
			proj2_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
			proj2_complex_expected.delta.add(0, 0, 1);
			CHECK(!are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1") {
			Nft proj01_complex = project_out(nft_complex, {0, 1}, JumpMode::AppendDontCares);
			Nft proj01_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj01_complex_expected.delta.add(0, 2, 1);
			proj01_complex_expected.delta.add(0, DONT_CARE, 1);
			proj01_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj01_complex, proj01_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 2") {
			Nft proj02_complex = project_out(nft_complex, {0, 2}, JumpMode::AppendDontCares);
			Nft proj02_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj02_complex_expected.delta.add(0, 1, 1);
			proj02_complex_expected.delta.add(0, DONT_CARE, 1);
			proj02_complex_expected.delta.add(1, DONT_CARE, 1);
			CHECK(are_equivalent(proj02_complex, proj02_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1, 2") {
			Nft proj12_complex = project_out(nft_complex, {1, 2}, JumpMode::AppendDontCares);
			Nft proj12_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj12_complex_expected.delta.add(0, 0, 1);
			proj12_complex_expected.delta.add(0, 3, 1);
			proj12_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj12_complex, proj12_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			CHECK_THROWS_AS(project_out(nft_complex, {0, 1, 2}, JumpMode::AppendDontCares), std::invalid_argument);
			// Nft proj012_complex = project_out(nft_complex, { 0, 1, 2 }, JumpMode::AppendDontCares);
			// Nft proj012_complex_expected{ Nft::with_levels(0, 1, { 0 }, { 0 }) };
			// CHECK(are_equivalent(proj012_complex, proj012_complex_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("HARD") {
		Nft atm_hard(Nft::with_levels({6, {0, 1, 0, 2, 3, 4, 5, 0}}, {}, {0, 2}, {7}));
		atm_hard.delta.add(0, 1, 1);
		atm_hard.delta.add(2, 2, 1);
		atm_hard.delta.add(2, 3, 2);
		atm_hard.delta.add(1, 0, 3);
		atm_hard.delta.add(1, 10, 4);
		atm_hard.delta.add(3, 4, 4);
		atm_hard.delta.add(4, 5, 5);
		atm_hard.delta.add(5, 6, 6);
		atm_hard.delta.add(6, 7, 0);
		atm_hard.delta.add(6, 8, 7);
		atm_hard.delta.add(7, 9, 2);

		Nft proj_hard = project_out(atm_hard, {0, 3, 4, 5}, JumpMode::AppendDontCares);

		Nft proj_hard_expected{Nft::with_levels({2, {0, 0, 1, 0}}, 4, {0, 1}, {3})};
		proj_hard_expected.delta.add(0, 0, 2);
		proj_hard_expected.delta.add(0, 10, 3);
		proj_hard_expected.delta.add(1, 0, 2);
		proj_hard_expected.delta.add(1, 10, 3);
		proj_hard_expected.delta.add(1, DONT_CARE, 1);
		proj_hard_expected.delta.add(2, 4, 3);
		proj_hard_expected.delta.add(3, 10, 3);
		proj_hard_expected.delta.add(3, 0, 2);
		proj_hard_expected.delta.add(3, DONT_CARE, 1);
		CHECK(are_equivalent(proj_hard, proj_hard_expected, JumpMode::AppendDontCares));
	}
}

TEST_CASE("mata::nft::project_out(jump_mode == JumpMode::RepeatSymbol)") {
	SECTION("LINEAR") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);

		Nft atm(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0 = project_out(atm, 0);
			Nft proj0_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_expected.delta.add(0, 1, 1);
			proj0_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj0, proj0_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1 = project_out(atm, 1);
			Nft proj1_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_expected.delta.add(0, 0, 1);
			proj1_expected.delta.add(1, 2, 2);
			CHECK(are_equivalent(proj1, proj1_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2 = project_out(atm, 2);
			Nft proj2_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_expected.delta.add(0, 0, 1);
			proj2_expected.delta.add(1, 1, 2);
			CHECK(are_equivalent(proj2, proj2_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("LOOP") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 0);
		delta.add(3, 4, 3);

		Nft atm_loop(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_loop = project_out(atm_loop, 0);
			Nft proj0_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_loop_expected.delta.add(0, 3, 0);
			proj0_loop_expected.delta.add(0, 1, 1);
			proj0_loop_expected.delta.add(1, 2, 2);
			proj0_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj0_loop, proj0_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_loop = project_out(atm_loop, 1);
			Nft proj1_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_loop_expected.delta.add(0, 3, 0);
			proj1_loop_expected.delta.add(0, 0, 1);
			proj1_loop_expected.delta.add(1, 2, 2);
			proj1_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj1_loop, proj1_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_loop = project_out(atm_loop, 2);
			Nft proj2_loop_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_loop_expected.delta.add(0, 3, 0);
			proj2_loop_expected.delta.add(0, 0, 1);
			proj2_loop_expected.delta.add(1, 1, 2);
			proj2_loop_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_loop, proj2_loop_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			Nft atm_empty(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {}));
			CHECK_THROWS_AS(project_out(atm_empty, {0, 1, 2}), std::invalid_argument);
			// Nft proj012_empty = project_out(atm_empty, { 0, 1, 2 });
			// CHECK(are_equivalent(proj012_empty, Nft::with_levels(0), JumpMode::AppendDontCares));
		}
	}

	SECTION("COMPLEX") {
		Delta delta;
		delta.add(0, 0, 1);
		delta.add(1, 1, 2);
		delta.add(2, 2, 3);
		delta.add(0, 3, 3);
		delta.add(3, 4, 2);

		Nft atm_complex(Nft::with_levels({3, {0, 1, 2, 0}}, delta, {0}, {3}));

		SECTION("project 0") {
			Nft proj0_complex = project_out(atm_complex, 0);
			Nft proj0_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj0_complex_expected.delta.add(0, 1, 1);
			proj0_complex_expected.delta.add(0, 3, 2);
			proj0_complex_expected.delta.add(1, 2, 2);
			proj0_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj0_complex, proj0_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1") {
			Nft proj1_complex = project_out(atm_complex, 1);
			Nft proj1_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj1_complex_expected.delta.add(0, 0, 1);
			proj1_complex_expected.delta.add(0, 3, 2);
			proj1_complex_expected.delta.add(1, 2, 2);
			proj1_complex_expected.delta.add(2, 4, 1);
			CHECK(are_equivalent(proj1_complex, proj1_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 2") {
			Nft proj2_complex = project_out(atm_complex, 2);
			Nft proj2_complex_expected{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
			proj2_complex_expected.delta.add(0, 0, 1);
			proj2_complex_expected.delta.add(0, 3, 2);
			proj2_complex_expected.delta.add(1, 1, 2);
			proj2_complex_expected.delta.add(2, 4, 2);
			CHECK(are_equivalent(proj2_complex, proj2_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1") {
			Nft proj01_complex = project_out(atm_complex, {0, 1});
			Nft proj01_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj01_complex_expected.delta.add(0, 2, 1);
			proj01_complex_expected.delta.add(0, 3, 1);
			proj01_complex_expected.delta.add(1, 2, 1);
			CHECK(are_equivalent(proj01_complex, proj01_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 2") {
			Nft proj02_complex = project_out(atm_complex, {0, 2});
			Nft proj02_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj02_complex_expected.delta.add(0, 1, 1);
			proj02_complex_expected.delta.add(0, 3, 1);
			proj02_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj02_complex, proj02_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 1, 2") {
			Nft proj12_complex = project_out(atm_complex, {1, 2});
			Nft proj12_complex_expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
			proj12_complex_expected.delta.add(0, 0, 1);
			proj12_complex_expected.delta.add(0, 3, 1);
			proj12_complex_expected.delta.add(1, 4, 1);
			CHECK(are_equivalent(proj12_complex, proj12_complex_expected, JumpMode::AppendDontCares));
		}

		SECTION("project 0, 1, 2") {
			CHECK_THROWS_AS(project_out(atm_complex, {0, 1, 2}), std::invalid_argument);
			// Nft proj012_complex = project_out(atm_complex, { 0, 1, 2 });
			// Nft proj012_complex_expected{ Nft::with_levels({0, {} }, 1, { 0 }, { 0 }) };
			// CHECK(are_equivalent(proj012_complex, proj012_complex_expected, JumpMode::AppendDontCares));
		}
	}

	SECTION("HARD") {
		Nft atm_hard(Nft::with_levels({6, {0, 1, 0, 2, 3, 4, 5, 0}}, {}, {0, 2}, {7}));
		atm_hard.delta.add(0, 1, 1);
		atm_hard.delta.add(2, 2, 1);
		atm_hard.delta.add(2, 3, 2);
		atm_hard.delta.add(1, 0, 3);
		atm_hard.delta.add(1, 10, 4);
		atm_hard.delta.add(3, 4, 4);
		atm_hard.delta.add(4, 5, 5);
		atm_hard.delta.add(5, 6, 6);
		atm_hard.delta.add(6, 7, 0);
		atm_hard.delta.add(6, 8, 7);
		atm_hard.delta.add(7, 9, 2);

		Nft proj_hard = project_out(atm_hard, {0, 3, 4, 5}, JumpMode::RepeatSymbol);

		Nft proj_hard_expected{Nft::with_levels({2, {0, 0, 1, 0}}, 4, {0, 1}, {3})};
		proj_hard_expected.delta.add(0, 0, 2);
		proj_hard_expected.delta.add(0, 10, 3);
		proj_hard_expected.delta.add(1, 0, 2);
		proj_hard_expected.delta.add(1, 10, 3);
		proj_hard_expected.delta.add(1, 3, 1);
		proj_hard_expected.delta.add(2, 4, 3);
		proj_hard_expected.delta.add(3, 10, 3);
		proj_hard_expected.delta.add(3, 0, 2);
		proj_hard_expected.delta.add(3, 9, 1);
		CHECK(are_equivalent(proj_hard, proj_hard_expected, JumpMode::AppendDontCares));
	}
}

TEST_CASE("mata::nft::project_to() onto every level keeps the transducer") {
	Nft nft{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {2})};
	nft.delta.add(0, 'a', 1);
	nft.delta.add(1, 'b', 2);
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		CHECK(project_to(nft, OrdVector<Level>{0, 1}, jump_mode).is_identical(nft));
	}
}

TEST_CASE("mata::nft::project_out() preserves a sole retained post when projecting all nonzero levels") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 2, 0, 0}}, 6, {0}, {5})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, EPSILON, 2);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, 'b', 4);
		nft.delta.add(4, 'c', 5);
		return nft;
	}()};
	Nft expected{Nft::with_levels({1, {0, 0, 0}}, 3, {0}, {2})};
	expected.delta.add(0, 'a', 1);
	expected.delta.add(1, 'c', 2);

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		const Nft actual{project_out(input, OrdVector<Level>{1, 2}, jump_mode)};
		CHECK(are_equivalent(actual, expected, jump_mode));
	}
}

TEST_CASE("mata::nft::project_out() preserves a sole empty retained post when projecting a nonzero level") {
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		Nft empty_retained{Nft::with_levels({2, {0, 1, 0}}, 3, {0}, {0})};
		empty_retained.delta.add(0, EPSILON, 1);
		empty_retained.delta.add(1, EPSILON, 2);
		Nft expected_epsilon{Nft::with_levels({1, {0}}, 1, {0}, {0})};
		CHECK(are_equivalent(project_out(empty_retained, OrdVector<Level>{1}, jump_mode), expected_epsilon, jump_mode));
	}
}

TEST_CASE("mata::nft::project_out() keeps the domain of a symbol-to-symbol map linear") {
	// 0 -s-> s -s-> 0 for every symbol s: each projected state leads back to the state it came from, whose moves it
	//  would otherwise copy, giving the domain n states of n moves each.
	constexpr State num_of_symbols{64};
	Nft input{Nft::with_levels(2, num_of_symbols + 1, {0}, {0})};
	input.levels[0] = 0;
	Nft expected{Nft::with_levels(1, 1, {0}, {0})};
	for (State symbol{1}; symbol <= num_of_symbols; ++symbol) {
		input.levels[symbol] = 1;
		input.delta.add(0, symbol, symbol);
		input.delta.add(symbol, symbol, 0);
		expected.delta.add(0, symbol, 0);
	}
	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		const Nft actual{project_to(input, 0, jump_mode)};
		CHECK(are_equivalent(actual, expected, jump_mode));
		CHECK(actual.num_of_states() == 1);
		CHECK(actual.delta.num_of_transitions() == num_of_symbols);
	}
}

TEST_CASE("mata::nft::project_out() handles a linear path across projected levels") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, 4, {0}, {3})};
		nft.delta.add(0, EPSILON, 1);
		nft.delta.add(1, EPSILON, 2);
		nft.delta.add(2, 'a', 3);
		return nft;
	}()};
	const Nft expected{[] {
		Nft nft{Nft::with_levels({1, {0, 0}}, 2, {0}, {1})};
		nft.delta.add(0, EPSILON, 1);
		return nft;
	}()};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		for (const auto& levels_to_project : {OrdVector<Level>{1, 2}, OrdVector<Level>{0, 2}}) {
			const Nft actual{project_out(input, levels_to_project, jump_mode)};
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() handles cycles among input-useless states") {
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0}}, {}, {0}, {0, 3})};
		nft.delta.add(0, 10, 1);
		nft.delta.add(1, EPSILON, 1);
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, EPSILON, 2);
		return nft;
	}()};
	const Nft expected{Nft::with_levels({1, {0}}, 1, {0}, {0})};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		for (const auto& levels_to_project : {OrdVector<Level>{1, 2}, OrdVector<Level>{0, 2}}) {
			const Nft actual{project_out(input, levels_to_project, jump_mode)};
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() keeps a useful path through projected states next to dead cycles") {
	// The useless cycle is still here, but the useful path must give the result a nonempty word: an expected
	//  automaton without transitions (the case above) would also accept a result with no transitions at all.
	const Nft input{[] {
		Nft nft{Nft::with_levels({3, {0, 1, 2, 0, 0}}, {}, {0}, {0, 4})};
		nft.delta.add(0, 10, 1); // Useful path 0 -a-> 1 -b-> 2 -c-> 4.
		nft.delta.add(1, 11, 2);
		nft.delta.add(2, 12, 4);
		nft.delta.add(1, EPSILON, 1); // Dead cycles.
		nft.delta.add(2, EPSILON, 3);
		nft.delta.add(3, EPSILON, 2);
		return nft;
	}()};

	for (const JumpMode jump_mode : {JumpMode::AppendDontCares, JumpMode::RepeatSymbol}) {
		{ // Projecting the middle levels leaves symbol 10 of the useful path.
			const Nft actual{project_out(input, OrdVector<Level>{1, 2}, jump_mode)};
			CHECK(!actual.is_lang_empty());
			// The useful path's moves plus the epsilon cycles its middle states sit in.
			Nft expected{Nft::with_levels({1, {0, 0, 0}}, 3, {0}, {0, 1, 2})};
			expected.delta.add(0, 10, 1);
			expected.delta.add(1, EPSILON, 2);
			expected.delta.add(2, EPSILON, 2);
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
		{ // Projecting levels 0 and 2 leaves symbol 11, which is on level 1.
			const Nft actual{project_out(input, OrdVector<Level>{0, 2}, jump_mode)};
			CHECK(!actual.is_lang_empty());
			Nft expected{Nft::with_levels({1, {0, 0}}, 2, {0}, {0, 1})};
			expected.delta.add(0, 11, 1);
			// EPSILON on a projected jump stays EPSILON in both modes.
			expected.delta.add(1, EPSILON, 1);
			CHECK(are_equivalent(actual, expected, jump_mode));
		}
	}
}

TEST_CASE("mata::nft::project_out() closure fixpoint does not use-after-free") {
	constexpr State A = 0, B = 1, Z = 2;
	constexpr size_t NUM_LEAVES = 32;

	Delta delta;
	delta.add(A, 'a', B);
	delta.add(A, 'b', Z);
	StateSet leaves;
	for (size_t i = 0; i < NUM_LEAVES; ++i) { leaves.insert(static_cast<State>(3 + i)); }
	delta.add(B, 'c', leaves);

	// All states share level 1, which is the level being projected out below.
	const std::vector<Level> levels_v(3 + NUM_LEAVES, 1);
	Nft nft{Nft::with_levels(Levels(2, levels_v), delta, {}, {})};

	Nft result;
	CHECK_NOTHROW(result = project_out(nft, 1));
	CHECK(result.num_of_states() == 0); // Nothing is final, so nothing survives trimming.
}

TEST_CASE("mata::nft::project_out() does not read useful_states out of bounds") {
	Delta delta;
	delta.add(1, 'x', 1);
	Nft nft{Nft::with_levels(Levels(2, {0, 1}), delta, {0}, {0})};

	Nft result;
	CHECK_NOTHROW(result = project_out(nft, 1));
	CHECK(result.num_of_states() == 1);
	CHECK(result.levels.size() == 1);
}

TEST_CASE("mata::nft::project_to()") {
	Nft nft;
	Nft projection;
	Nft expected;

	SECTION("linear") {
		nft = Nft::with_levels({3, {0, 1, 2, 0}}, {}, {0}, {3});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0}}, 2, {0}, {1});
		expected.delta.add(0, 2, 1);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("linear longer") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 5, 2);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("linear longer symbol long jump") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(0, 'j', 6);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 5, 2);
		expected.delta.add(0, 'j', 2);
		CHECK(nft::are_equivalent(projection, expected));
		expected.delta.add(0, 'b', 2);
		CHECK(!nft::are_equivalent(projection, expected));
	}

	SECTION("cycle longer") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, 6, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, 8, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 9, 10);
		nft.delta.add(10, 10, 0);
		projection = project_to(nft, 2);
		expected = Nft::with_levels({1, {0, 0, 0}}, {}, {0}, {2});
		expected.delta.add(0, 2, 1);
		expected.delta.add(1, 8, 0);
		expected.delta.add(1, 5, 2);
		expected.delta.add(2, 10, 0);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("cycle longer project to { 0, 2 }") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 1, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, 6, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, 8, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 9, 10);
		nft.delta.add(10, 10, 0);
		projection = project_to(nft, {0, 2});
		expected = Nft::with_levels({2, {0, 1, 0, 1, 0, 1, 0}}, {}, {0}, {6});
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 2, 3);
		expected.delta.add(3, 6, 4);
		expected.delta.add(3, 3, 5);
		expected.delta.add(4, 8, 0);
		expected.delta.add(5, 5, 6);
		expected.delta.add(6, 9, 7);
		expected.delta.add(7, 10, 0);
		// The expected automaton is the already-unwound projection: it has no consistent level assignment, so
		//  it cannot be unwound again. Compare the flattened relations explicitly (was implicit via the old
		//  silent fallback).
		CHECK(nfa::are_equivalent(projection.to_nfa_copy(), expected.to_nfa_copy()));
	}

	SECTION("cycle longer project to { 0, 2 } with epsilon and dont care symbols") {
		nft = Nft::with_levels({3, {0, 1, 2, 0, 1, 2, 0, 1, 2, 1, 2}}, {}, {0}, {6});
		nft.delta.add(0, EPSILON, 2);
		nft.delta.add(2, 2, 3);
		nft.delta.add(3, 3, 4);
		nft.delta.add(4, 4, 5);
		nft.delta.add(5, 5, 6);
		nft.delta.add(3, EPSILON, 7);
		nft.delta.add(7, 7, 8);
		nft.delta.add(8, DONT_CARE, 0);
		nft.delta.add(6, 9, 9);
		nft.delta.add(9, 10, 10);
		nft.delta.add(10, 11, 0);
		projection = project_to(nft, {0, 2});
		expected = Nft::with_levels({2, {0, 1, 0, 0, 1, 1, 0, 1}}, {}, {0}, {6});
		expected.delta.add(0, EPSILON, 1);
		expected.delta.add(1, 2, 3);
		expected.delta.add(3, EPSILON, 4);
		expected.delta.add(3, 3, 5);
		expected.delta.add(4, DONT_CARE, 0);
		expected.delta.add(5, 5, 6);
		expected.delta.add(6, 9, 7);
		expected.delta.add(7, 11, 0);
		CHECK(nft::are_equivalent(projection, expected));
	}

	SECTION("self-loop of a state reached over projected levels") {
		nft = Nft::with_levels(2);
		const State p = nft.add_state_with_level(0);
		const State s = nft.add_state_with_level(1);
		const State c = nft.add_state_with_level(0);
		const State d = nft.add_state_with_level(0);
		const State f = nft.add_state_with_level(0);
		nft.initial.insert(p);
		nft.final.insert(f);
		nft.delta.add(p, 'x', s);
		nft.delta.add(s, 'y', c);
		nft.delta.add(s, 'z', d);
		nft.delta.add(c, 'a', c);
		nft.delta.add(c, 'e', f);
		nft.delta.add(d, 'b', f);
		projection = project_to(nft, 0);
		// The loop of c must not let 'b' follow 'a'.
		expected = Nft{nfa::builder::create_from_regex("(xa*e)|(xb)")};
		CHECK(nft::are_equivalent(projection, expected));
		CHECK(!projection.is_in_lang_by_levels({{'x', 'a', 'b'}}));
	}
}

TEST_CASE("mata::nft::project_out() and mata::nft::project_to() with wrong levels") {
	Delta delta;
	delta.add(0, 'a', 1);
	delta.add(1, 'b', 2);
	Nft nft{Nft::with_levels({2, {0, 1, 0}}, delta, {0}, {2})};

	CHECK_THROWS_AS(project_out(nft, OrdVector<Level>{}), std::invalid_argument);
	CHECK_THROWS_AS(project_out(nft, {0, 1}), std::invalid_argument);
	CHECK_THROWS_AS(project_out(nft, 2), std::invalid_argument);
	CHECK_THROWS_AS(project_out(nft, {1, 2}), std::invalid_argument);
	CHECK_THROWS_AS(project_to(nft, OrdVector<Level>{}), std::invalid_argument);
	CHECK_THROWS_AS(project_to(nft, 2), std::invalid_argument);
	CHECK_THROWS_AS(project_to(nft, {0, 1, 2}), std::invalid_argument);

	nft.levels[1] = 2;
	CHECK_THROWS_AS(project_out(nft, 0), std::invalid_argument);
	CHECK_THROWS_AS(project_to(nft, 0), std::invalid_argument);
}

TEST_CASE("mata::nft::project_out() and mata::nft::project_to() keep per-level alphabets in sync") {
	auto a0 = std::make_shared<IntAlphabet>();
	auto a1 = std::make_shared<IntAlphabet>();
	auto a2 = std::make_shared<IntAlphabet>();
	auto a3 = std::make_shared<IntAlphabet>();
	auto alphabets =
		std::make_shared<AlphabetLevels>(AlphabetLevels{std::vector<std::shared_ptr<Alphabet>>{a0, a1, a2, a3}});

	Delta delta;
	delta.add(0, 0, 1);
	delta.add(1, 1, 2);
	delta.add(2, 2, 3);
	delta.add(3, 3, 4);
	Nft nft(Nft::with_levels({4, {0, 1, 2, 3, 0}}, delta, {0}, {4}, alphabets));

	SECTION("projecting out a middle level shifts the remaining alphabets") {
		Nft proj = project_out(nft, OrdVector<Level>{1}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 3);
		CHECK(proj.alphabets->for_level(0) == a0);
		CHECK(proj.alphabets->for_level(1) == a2);
		CHECK(proj.alphabets->for_level(2) == a3);
		// The original alphabets object must stay untouched (no aliasing corruption via the shared_ptr).
		REQUIRE(nft.alphabets->size() == 4);
		CHECK(nft.alphabets->for_level(1) == a1);
		// The AlphabetLevels *container* is legitimately a new object (its contents differ from nft.alphabets'),
		//  but each surviving level's underlying Alphabet instance is still the exact same shared one.
		CHECK(proj.alphabets != nft.alphabets);
		CHECK(a0.use_count() == 3); // local a0 + nft.alphabets' slot + proj.alphabets' slot.
		CHECK(a1.use_count() == 2); // local a1 + nft.alphabets' slot only (dropped from proj).
	}

	SECTION("projecting out non-contiguous levels") {
		Nft proj = project_out(nft, OrdVector<Level>{0, 2}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 2);
		CHECK(proj.alphabets->for_level(0) == a1);
		CHECK(proj.alphabets->for_level(1) == a3);
	}

	SECTION("project_to keeps the alphabets of the retained levels") {
		Nft proj = project_to(nft, OrdVector<Level>{1, 3});
		REQUIRE(proj.alphabets != nullptr);
		REQUIRE(proj.alphabets->size() == 2);
		CHECK(proj.alphabets->for_level(0) == a1);
		CHECK(proj.alphabets->for_level(1) == a3);
	}

	SECTION("Global mode alphabets pass through unchanged") {
		auto shared_alphabet = std::make_shared<IntAlphabet>();
		auto global_alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{shared_alphabet});
		Nft global_nft(Nft::with_levels({4, {0, 1, 2, 3, 0}}, delta, {0}, {4}, global_alphabets));

		Nft proj = project_out(global_nft, OrdVector<Level>{1}, JumpMode::AppendDontCares);
		REQUIRE(proj.alphabets != nullptr);
		CHECK(proj.alphabets->mode() == AlphabetLevels::Mode::Global);
		CHECK(proj.alphabets->for_level(0) == shared_alphabet);
		// Global mode is level-count-agnostic, so nothing needed to change: the AlphabetLevels *container* itself
		//  is shared with global_nft, not just its underlying alphabet.
		CHECK(proj.alphabets == global_nft.alphabets);
	}
}
