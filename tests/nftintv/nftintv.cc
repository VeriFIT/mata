/** @file
 * @brief Tests of the interval NFT core against @c mata::nft::Nft.
 */

#include "mata/nfa/nfa.hh"
#include "mata/nftintv/nftintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <vector>

using namespace mata::nftintv;
using mata::nft::Nft;

TEST_CASE("mata::nftintv::NftIntv singleton conversion") {
	Nft original{Nft::with_levels(2, 2)};
	original.initial.insert(0);
	original.final.insert(1);
	original.add_transition_with_target(0, 'a', 1, JumpMode::RepeatSymbol);

	NftIntv aut{NftIntv::from_nft(original)};
	REQUIRE(aut.num_of_states() == 2);
	REQUIRE(aut.delta.num_of_transitions() == 1);
	REQUIRE(aut.delta[0].size() == 1);
	CHECK(aut.delta[0].entries()[0].interval() == Interval{'a'});
	CHECK(aut.levels == original.levels);
	CHECK(aut.to_nft().is_identical(original));
}

TEST_CASE("mata::nftintv::NftIntv interval jumps repeat one symbol") {
	NftIntv aut{NftIntv::with_levels(3, 2)};
	aut.initial.insert(0);
	aut.final.insert(1);
	aut.add_transition(0, {'a', 'c'}, 1);

	const Nft expanded{aut.to_nft()};
	CHECK(expanded.num_of_states() == 2);
	CHECK(expanded.delta.num_of_transitions() == 3);
	Nft expected{Nft::with_levels(3, 2)};
	expected.initial.insert(0);
	expected.final.insert(1);
	for (Symbol symbol{'a'}; symbol <= 'c'; ++symbol) {
		expected.add_transition_with_target(0, symbol, 1, JumpMode::RepeatSymbol);
	}
	CHECK(expanded.is_identical(expected));
	for (Symbol symbol{'a'}; symbol <= 'c'; ++symbol) {
		CHECK(expanded.is_in_lang_by_levels({Word{symbol}, Word{symbol}, Word{symbol}}));
	}
	CHECK_FALSE(expanded.is_in_lang_by_levels({Word{'a'}, Word{'b'}, Word{'c'}}));
	CHECK_FALSE(expanded.is_in_lang_by_levels({Word{'b'}, Word{'a'}, Word{'b'}}));
	CHECK_FALSE(expanded.is_in_lang_by_levels({Word{'c'}, Word{'c'}, Word{'a'}}));
}

TEST_CASE("mata::nftintv::NftIntv preserves special symbols on jumps") {
	SECTION("DONT_CARE remains the wildcard") {
		NftIntv aut{NftIntv::with_levels(2, 2)};
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.add_transition(0, Interval{DONT_CARE}, 1);
		REQUIRE(aut.delta[0].size() == 1);
		CHECK(aut.delta[0].entries()[0].interval() == Interval{DONT_CARE});

		const Nft expanded{aut.to_nft()};
		CHECK(expanded.delta.contains(0, DONT_CARE, 1));
		CHECK(expanded.delta.num_of_transitions() == 1);
		CHECK(expanded.is_in_lang_by_levels({Word{'x'}, Word{'y'}}));
	}

	SECTION("EPSILON remains padding") {
		NftIntv aut{NftIntv::with_levels(2, 2)};
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.add_transition(0, Interval{EPSILON}, 1);
		REQUIRE(aut.delta[0].size() == 1);
		CHECK(aut.delta[0].entries()[0].interval() == Interval{EPSILON});

		const Nft expanded{aut.to_nft()};
		CHECK(expanded.delta.contains(0, EPSILON, 1));
		CHECK(expanded.delta.num_of_transitions() == 1);
		CHECK(expanded.is_in_lang_by_levels({Word{}, Word{}}));
	}
}

TEST_CASE("mata::nftintv::NftIntv merges symbols but not DONT_CARE or EPSILON") {
	Nft original{Nft::with_levels(2, 2)};
	original.initial.insert(0);
	original.final.insert(1);
	for (Symbol symbol{'a'}; symbol <= 'f'; ++symbol) {
		original.add_transition_with_target(0, symbol, 1, JumpMode::RepeatSymbol);
	}
	original.add_transition_with_target(0, DONT_CARE - 1, 1, JumpMode::RepeatSymbol);
	original.add_transition_with_target(0, DONT_CARE, 1, JumpMode::RepeatSymbol);
	original.add_transition_with_target(0, EPSILON, 1, JumpMode::RepeatSymbol);

	const NftIntv aut{NftIntv::from_nft(original)};
	REQUIRE(aut.num_of_states() == 2);
	REQUIRE(aut.delta.num_of_transitions() == 4);
	REQUIRE(aut.delta[0].size() == 4);
	CHECK(aut.delta[0].entries()[0].interval() == Interval{'a', 'f'});
	CHECK(aut.delta[0].entries()[1].interval() == Interval{DONT_CARE - 1});
	CHECK(aut.delta[0].entries()[2].interval() == Interval{DONT_CARE});
	CHECK(aut.delta[0].entries()[3].interval() == Interval{EPSILON});
	CHECK(aut.to_nft().is_identical(original));
}

TEST_CASE("mata::nftintv::NftIntv from_nfa") {
	mata::nfa::Nfa nfa{2};
	nfa.initial.insert(0);
	nfa.final.insert(1);
	nfa.delta.add(0, 'a', 1);
	nfa.delta.add(0, 'b', 1);
	const NftIntv aut{NftIntv::from_nfa(nfa, Levels{2, std::vector<Level>{0, 0}})};
	REQUIRE(aut.delta[0].size() == 1);
	CHECK(aut.delta[0].entries()[0].interval() == Interval{'a', 'b'});
	CHECK(aut.levels.num_of_levels == 2);
	CHECK(aut.to_nft().is_identical(Nft{nfa, Levels{2, std::vector<Level>{0, 0}}}));
}

TEST_CASE("mata::nftintv::NftIntv structural members and trim") {
	NftIntv aut{NftIntv::with_levels(Levels{2, std::vector<Level>{0, 1, 0, 0}}, 4)};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, 'a', 1);
	aut.add_transition(1, {'b', 'c'}, 2);
	aut.add_transition(3, 'x', 3);
	CHECK(aut.num_of_states() == 4);
	CHECK(aut.delta.num_of_transitions() == 3);
	CHECK(aut.num_of_states_with_level(0) == 3);

	NftIntv with_different_levels{aut};
	with_different_levels.levels.set(1, 0);
	CHECK_FALSE(aut.is_identical(with_different_levels));

	aut.trim();
	CHECK(aut.num_of_states() == 3);
	CHECK(aut.delta.num_of_transitions() == 2);
	CHECK(aut.levels == std::vector<Level>{0, 1, 0});
	CHECK(aut.delta[1].size() == 1);
	CHECK(aut.delta[1].entries()[0].interval() == Interval{'b', 'c'});

	const State fresh{aut.add_state_with_level(1)};
	CHECK(fresh == 3);
	CHECK(aut.levels[fresh] == 1);
	aut.clear();
	CHECK(aut.num_of_states() == 0);
	CHECK(aut.levels.empty());
	CHECK(aut.levels.num_of_levels == 2);
	CHECK(aut.delta.num_of_transitions() == 0);
}
