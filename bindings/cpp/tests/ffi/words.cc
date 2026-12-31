#include "../../src/ffi/words.hh"

#include <stdexcept>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/applications/strings.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/nft.hh"

using mata::StateSet;
using mata::SymbolPost;
using mata::Word;
using mata::ffi::WordWalk;
using mata::nfa::Nfa;
using mata::nft::JumpMode;
using mata::nft::Nft;

TEST_CASE("mata::ffi::WordWalk") {
	Nfa nfa{3, {0}, {1, 2}};
	nfa.delta.add(0, 'a', 1);
	nfa.delta.add(0, 'b', 2);
	nfa.delta.add(1, 'c', 2);
	const std::vector<mata::State> distances{nfa.distances_to_final()};

	CHECK(WordWalk::over_all(nfa, 1, true).collect() == std::set<Word>{{'a'}, {'b'}});
	CHECK(WordWalk::over_shortest(nfa).collect() == std::set<Word>{{'a'}, {'b'}});
	CHECK(WordWalk::over_shortest_from(nfa, StateSet{1}, distances).collect() == std::set<Word>{{}});
	CHECK(WordWalk::over_longest(nfa).value().collect() == std::set<Word>{{'a', 'c'}});
	CHECK(WordWalk::over_all(Nft{nfa}, 1, JumpMode::RepeatSymbol, true).collect() == std::set<Word>{{'a'}, {'b'}});

	nfa.delta.add(2, 'd', 0);
	CHECK(!WordWalk::over_longest(nfa).has_value());
}

TEST_CASE("mata::ffi::WordWalk over an automaton with a target that has no state post") {
	Nfa nfa{1, {0}, {0}};
	nfa.delta.mutable_state_post(0).insert(SymbolPost{'a', 5});

	CHECK_THROWS_AS(WordWalk::over_all(nfa, 3, true).collect(), std::logic_error);
	CHECK_THROWS_AS(WordWalk::over_all(nfa, 3, false).collect(), std::logic_error);
	CHECK_THROWS_AS(WordWalk::over_shortest(nfa).collect(), std::logic_error);
	CHECK_THROWS_AS(WordWalk::over_longest(nfa), std::logic_error);
	CHECK_THROWS_AS(WordWalk::over_all(Nft{nfa}, 3, JumpMode::RepeatSymbol, true).collect(), std::logic_error);
}
