/** @file
 * @brief Tests for Nondeterministic Finite Automata (NFAs).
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

TEST_CASE("mata::nfa::size()") {
	Nfa nfa{};
	CHECK(nfa.num_of_states() == 0);

	nfa.add_state(3);
	CHECK(nfa.num_of_states() == 4);

	nfa.clear();
	nfa.add_state();
	CHECK(nfa.num_of_states() == 1);

	nfa.clear();
	FILL_WITH_AUT_A(nfa);
	CHECK(nfa.num_of_states() == 11);

	nfa.clear();
	FILL_WITH_AUT_B(nfa);
	CHECK(nfa.num_of_states() == 15);

	nfa = Nfa{0, {}, {}};
	CHECK(nfa.num_of_states() == 0);
}

TEST_CASE("StatePost::emplace_back()") {
	StatePost state_post{};
	state_post.emplace_back(1, StateSet{2, 3});
	CHECK(state_post == StatePost{SymbolPost{Symbol{1}, StateSet{2, 3}}});
	CHECK(*state_post.find(1) == SymbolPost{SymbolPost{Symbol{1}, StateSet{2, 3}}});
}

TEST_CASE("mata::nfa::Trans::operator<<") {
	Transition trans(1, 2, 3);
	REQUIRE(trans.to_string() == "(1, 2, 3)");
}

TEST_CASE("mata::nfa::create_alphabet()") {
	Nfa a{1};
	a.delta.add(0, 'a', 0);

	Nfa b{1};
	b.delta.add(0, 'b', 0);
	b.delta.add(0, 'a', 0);
	Nfa c{1};
	b.delta.add(0, 'c', 0);

	auto alphabet{create_alphabet(a, b, c)};

	auto symbols{alphabet.get_alphabet_symbols()};
	CHECK(symbols == mata::utils::OrdVector<Symbol>{'c', 'b', 'a'});

	// create_alphabet(1, 3, 4); // Will not compile: '1', '3', '4' are not of the required type.
	// create_alphabet(a, b, 4); // Will not compile: '4' is not of the required type.
}

TEST_CASE("mata::nfa::create_alphabet() handles a symbol used by many posts") { // {{{
	// Regression guard for the fill_alphabet() path through Delta::get_used_symbols(): the alphabet must be built
	//  from the distinct symbols over all posts, not one entry per symbol post.
	Nfa a{16};
	for (mata::nfa::State s{0}; s < 15; ++s) {
		a.delta.add(s, 'a', (s + 1) % 15);
		a.delta.add(s, 'b', (s + 1) % 15);
	}
	a.delta.add(15, EPSILON, 0);
	const auto alphabet{create_alphabet(a)};
	CHECK(alphabet.get_alphabet_symbols() == mata::utils::OrdVector<Symbol>{'b', 'a'});
} // }}}

TEST_CASE("mata::nfa::Nfa::delta.add()/delta.contains()") { // {{{
	Nfa a(3);

	SECTION("Empty automata have now transitions") { REQUIRE(!a.delta.contains(1, 'a', 1)); }

	SECTION("If I add a transition, it is in the automaton") {
		a.delta.add(1, 'a', 1);

		REQUIRE(a.delta.contains(1, 'a', 1));
	}

	SECTION("If I add a transition, only it is added") {
		a.delta.add(1, 'a', 1);

		REQUIRE(a.delta.contains(1, 'a', 1));
		REQUIRE(!a.delta.contains(1, 'a', 2));
		REQUIRE(!a.delta.contains(1, 'b', 2));
		REQUIRE(!a.delta.contains(2, 'a', 1));
	}

	SECTION("Adding multiple transitions") {
		a.delta.add(2, 'b', {2, 1, 0});
		REQUIRE(a.delta.contains(2, 'b', 0));
		REQUIRE(a.delta.contains(2, 'b', 1));
		REQUIRE(a.delta.contains(2, 'b', 2));
		REQUIRE(!a.delta.contains(0, 'b', 0));

		a.delta.add(0, 'b', StateSet({0}));
		REQUIRE(a.delta.contains(0, 'b', 0));
	}

	SECTION("Iterating over transitions") {
		Transition t1{0, 0, 0};
		Transition t2{0, 1, 0};
		Transition t3{1, 1, 1};
		Transition t4{2, 2, 2};
		a.delta.add(t1);
		a.delta.add(t2);
		a.delta.add(t3);
		a.delta.add(t4);
		a.delta.add(t3);
		size_t transitions_cnt{0};
		std::vector<Transition> expected_transitions{t1, t2, t3, t4};
		std::vector<Transition> iterated_transitions{};
		const Delta::Transitions transitions{a.delta.transitions()};
		const Delta::Transitions::const_iterator transitions_end{transitions.end()};
		for (Delta::Transitions::const_iterator trans_it{transitions.begin()}; trans_it != transitions_end;
			 ++trans_it) {
			iterated_transitions.push_back(*trans_it);
			++transitions_cnt;
		}
		CHECK(transitions_cnt == 4);
		CHECK(expected_transitions == iterated_transitions);

		transitions_cnt = 0;
		iterated_transitions.clear();
		for (const Transition& trans : a.delta.transitions()) {
			iterated_transitions.push_back(trans);
			++transitions_cnt;
		}
		CHECK(transitions_cnt == 4);
		CHECK(expected_transitions == iterated_transitions);
	}

} // }}}

TEST_CASE("mata::nfa::Delta.transform/append") { // {{{
	Nfa a(3);
	a.delta.add(1, 'a', 1);
	a.delta.add(2, 'b', {2, 1, 0});

	SECTION("transform") {
		auto upd_fnc = [&](State st) { return st + 5; };
		std::vector<StatePost> state_posts = a.delta.renumber_targets(upd_fnc);
		a.delta.append(state_posts);

		REQUIRE(a.delta.contains(4, 'a', 6));
		REQUIRE(a.delta.contains(5, 'b', 7));
		REQUIRE(a.delta.contains(5, 'b', 5));
		REQUIRE(a.delta.contains(5, 'b', 6));
	}

} // }}}

TEST_CASE("mata::nfa::is_lang_empty()") { // {{{
	Nfa aut(14);
	Run cex;

	SECTION("An empty automaton has an empty language") { REQUIRE(aut.is_lang_empty()); }

	SECTION("An automaton with a state that is both initial and final does not have an empty language") {
		aut.initial = {1, 2};
		aut.final = {2, 3};

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);
	}

	SECTION("More complicated automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(7, 'a', 8);

		SECTION("with final states") {
			aut.final = {7};
			REQUIRE(!aut.is_lang_empty());
		}

		SECTION("without final states") { REQUIRE(aut.is_lang_empty()); }

		SECTION("another complicated automaton") {
			FILL_WITH_AUT_A(aut);

			REQUIRE(!aut.is_lang_empty());
		}

		SECTION("a complicated automaton with unreachable final states") {
			FILL_WITH_AUT_A(aut);
			aut.final = {13};

			REQUIRE(aut.is_lang_empty());
		}
	}

	SECTION("An automaton with a state that is both initial and final does not have an empty language") {
		aut.initial = {1, 2};
		aut.final = {2, 3};

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.path.size() == 1);
		REQUIRE(cex.path[0] == 2);
	}

	SECTION("Counterexample of an automaton with non-empty language") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.path.size() == 3);
		REQUIRE(cex.path[0] == 2);
		REQUIRE(cex.path[1] == 4);
		REQUIRE(cex.path[2] == 8);
	}

	SECTION("A final state reachable only over epsilon") {
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, EPSILON, 2);
		CHECK_FALSE(aut.is_lang_empty());
		CHECK_FALSE(aut.is_lang_empty(&cex));
		CHECK(cex.path == std::vector<State>{0, 1, 2});
	}

	SECTION("The witness is shortest in the number of transitions") {
		aut.initial = {0};
		aut.final = {4};
		// A short path 0 -> 3 -> 4 and a longer one 0 -> 1 -> 2 -> 4 over the smaller-numbered states.
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(0, 'b', 3);
		aut.delta.add(3, 'b', 4);
		REQUIRE_FALSE(aut.is_lang_empty(&cex));
		CHECK(cex.path == std::vector<State>{0, 3, 4});
		CHECK(cex.word.size() == 2);
	}

	SECTION("The counterexample variant agrees with the plain one") {
		aut.initial = {0};
		aut.final = {5};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 1); // Cycle that never reaches the final state.
		CHECK(aut.is_lang_empty());
		CHECK(aut.is_lang_empty(&cex));
		CHECK(aut.is_lang_empty_scc());
		aut.delta.add(2, 'b', 5);
		CHECK_FALSE(aut.is_lang_empty());
		CHECK_FALSE(aut.is_lang_empty(&cex));
		CHECK_FALSE(aut.is_lang_empty_scc());
	}
} // }}}

TEST_CASE("mata::nfa::is_acyclic") { // {{{
	Nfa aut(14);

	SECTION("An empty automaton is acyclic") { REQUIRE(aut.is_acyclic()); }

	SECTION("An automaton with a state that is both initial and final is acyclic") {
		aut.initial = {1, 2};
		aut.final = {2, 3};
		REQUIRE(aut.is_acyclic());
	}

	SECTION("More complicated automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(7, 'a', 8);

		SECTION("without final states") { REQUIRE(aut.is_lang_empty()); }
	}

	SECTION("Cyclic automaton") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);
		REQUIRE(!aut.is_acyclic());
	}

	SECTION("Automaton with self-loops") {
		Nfa aut(2);
		aut.initial = {0};
		aut.final = {1};
		aut.delta.add(0, 'c', 1);
		aut.delta.add(1, 'a', 1);
		REQUIRE(!aut.is_acyclic());
	}
} // }}}

TEST_CASE("mata::nfa::is_flat") { // {{{
	Nfa aut(14);

	SECTION("An empty automaton is flat") { REQUIRE(aut.is_flat()); }

	SECTION("An automaton with a state that is both initial and final is acyclic") {
		aut.initial = {1, 2};
		aut.final = {2, 3};
		REQUIRE(aut.is_flat());
	}

	SECTION("More complicated automaton") {
		aut.initial = {0};
		aut.final = {4};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(2, 'a', 1);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(4, 'b', 6);
		aut.delta.add(6, 'c', 5);
		aut.delta.add(5, 'a', 4);
		REQUIRE(aut.is_flat());
	}

	SECTION("Nonflat automaton") {
		aut.initial = {0};
		aut.final = {4};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(2, 'a', 1);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(4, 'b', 6);
		aut.delta.add(6, 'c', 5);
		aut.delta.add(5, 'a', 4);
		aut.delta.add(1, 'c', 2);
		REQUIRE(!aut.is_flat());
	}

	SECTION("A self-loop is flat, two self-loops over different symbols are not") {
		aut.initial = {0};
		aut.final = {0};
		aut.delta.add(0, 'a', 0);
		CHECK(aut.is_flat());
		aut.delta.add(0, 'b', 0);
		CHECK_FALSE(aut.is_flat());
	}

	SECTION("Edges leaving the SCC do not make the automaton nonflat") {
		aut.initial = {0};
		aut.final = {3};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 0); // The only cycle, one in-SCC edge per state.
		aut.delta.add(0, 'b', 2);
		aut.delta.add(0, 'c', 3);
		aut.delta.add(1, 'b', 3);
		CHECK(aut.is_flat());
	}

	SECTION("Two parallel in-SCC edges over one symbol are not flat") {
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'a', 0);
		aut.delta.add(2, 'a', 0);
		CHECK_FALSE(aut.is_flat());
	}
} // }}}

TEST_CASE("mata::nfa::get_word_for_path()") { // {{{
	Nfa aut(5);
	Run path;
	Word word;

	SECTION("empty word") {
		path = {};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word.empty());
	}

	SECTION("empty word 2") {
		aut.initial = {1};
		path.path = {1};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word.empty());
	}

	SECTION("nonempty word") {
		aut.initial = {1};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);

		path.path = {1, 2, 3};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word == Word({'c', 'b'}));
	}

	SECTION("longer word") {
		aut.initial = {1};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(3, 'd', 2);

		path.path = {1, 2, 3, 2, 4};

		auto word_bool_pair = aut.get_word_for_path(path);
		std::set<Word> possible({Word({'c', 'b', 'd', 'a'}), Word({'a', 'b', 'd', 'a'})});
		REQUIRE(word_bool_pair.second);
		REQUIRE(haskey(possible, word_bool_pair.first.word));
	}

	SECTION("invalid path") {
		aut.initial = {1};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(3, 'd', 2);

		path.path = {1, 2, 3, 1, 2};

		auto word_bool_pair = aut.get_word_for_path(path);
		REQUIRE(!word_bool_pair.second);
	}
}

TEST_CASE("mata::nfa::is_lang_empty_cex()") {
	Nfa aut(10);
	Run cex;

	SECTION("Counterexample of an automaton with non-empty language") {
		aut.initial = {1, 2};
		aut.final = {8, 9};
		aut.delta.add(1, 'c', 2);
		aut.delta.add(2, 'a', 4);
		aut.delta.add(2, 'c', 1);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'e', 5);
		aut.delta.add(4, 'c', 8);

		bool is_empty = aut.is_lang_empty(&cex);
		REQUIRE(!is_empty);

		// check the counterexample
		REQUIRE(cex.word.size() == 2);
		REQUIRE(cex.word[0] == 'a');
		REQUIRE(cex.word[1] == 'c');
	}
}

// `is_lang_empty()`, `get_word_for_path()` and `is_complete()` used to guard their inner loop with
//  `delta.empty()`, which walked state posts until it found a nonempty one. The guard was redundant:
//  a state post that is empty, or not allocated at all, already yields nothing. Pin the answers on
//  deltas whose low-numbered states carry no transitions.
TEST_CASE("mata::nfa::Nfa queries on a delta with an empty prefix") {
	SECTION("transitions only between the highest states") {
		Nfa aut{10};
		aut.initial = {7};
		aut.final = {9};
		aut.delta.add(7, 'a', 8);
		aut.delta.add(8, 'b', 9);

		Run cex;
		CHECK(!aut.is_lang_empty(&cex));
		CHECK(cex.word == Word{'a', 'b'});

		const auto [word, found]{aut.get_word_for_path(Run{{}, {7, 8, 9}})};
		CHECK(found);
		CHECK(word.word == Word{'a', 'b'});
		CHECK(!aut.get_word_for_path(Run{{}, {7, 9}}).second);

		CHECK(!aut.is_complete(OrdVector<Symbol>{'a', 'b'}));
	}

	SECTION("no state post holds a transition") {
		Nfa aut{5};
		aut.initial = {0};
		aut.final = {0};

		Run cex;
		CHECK(!aut.is_lang_empty(&cex));
		CHECK(cex.word.empty());
		CHECK(aut.get_word_for_path(Run{{}, {0}}).second);
		CHECK(!aut.get_word_for_path(Run{{}, {0, 1}}).second);
		CHECK(!aut.is_complete(OrdVector<Symbol>{'a'}));
	}
}

TEST_CASE("mata::SubsetMap") {
	SubsetMap map;
	for (State q{0}; q < 40; ++q) { REQUIRE(map.emplace({q, q + 1}, q + 1).second); }
	CHECK_FALSE(map.emplace({0, 1}, 99).second);
	CHECK(map.at({0, 1}) == 1);
	const auto [entry, inserted]{map.insert_or_assign({0, 1}, 71)};
	CHECK_FALSE(inserted);
	CHECK(entry->second == 71);
	CHECK(map[{95}] == 0);

	SubsetMap reverse{{{95}, 0}};
	for (State q{40}; q > 0; --q) { reverse.insert({{q - 1, q}, q == 1 ? State{71} : q}); }
	CHECK(map == reverse);
	map.reserve(100);
	CHECK(map == reverse);
	reverse.at({95}) = 1;
	CHECK(map != reverse);
	CHECK_THROWS_AS(map.at({94}), std::out_of_range);

	map.clear();
	CHECK(map.find({0, 1}) == map.end());
	CHECK(map.emplace({}, 15).second);
	CHECK(map.at({}) == 15);
}

TEST_CASE("mata::nfa::determinize()") {
	// Both algorithms; they give the same DFA up to the numbering of its states, and the same numbering here.
	const std::string algorithm = GENERATE("four_russians", "classical");
	CAPTURE(algorithm);
	const ParameterMap params{{"algorithm", algorithm}};
	Nfa aut(3);
	Nfa result;
	SubsetMap subset_map;

	SECTION("empty automaton") {
		result = determinize(aut, params);

		REQUIRE(result.final.empty());
		REQUIRE(result.delta.empty());
		CHECK(result.is_lang_empty());
	}

	SECTION("simple automaton 1") {
		aut.initial = {1};
		aut.final = {1};
		result = determinize(aut, &subset_map, std::nullopt, nullptr, params);

		REQUIRE(result.initial[subset_map.at({1})]);
		REQUIRE(result.final[subset_map.at({1})]);
		REQUIRE(result.delta.empty());
	}

	SECTION("simple automaton 2") {
		aut.initial = {1};
		aut.final = {2};
		aut.delta.add(1, 'a', 2);
		result = determinize(aut, &subset_map, std::nullopt, nullptr, params);

		REQUIRE(result.initial[subset_map[{1}]]);
		REQUIRE(result.final[subset_map[{2}]]);
		REQUIRE(result.delta.contains(subset_map[{1}], 'a', subset_map[{2}]));
	}

	SECTION("This broke Delta when delta[q] could cause re-allocation of post") {
		Nfa x{};
		x.initial.insert(0);
		x.final.insert(4);
		x.delta.add(0, 1, 3);
		x.delta.add(3, 1, 3);
		x.delta.add(3, 2, 3);
		x.delta.add(3, 0, 1);
		x.delta.add(1, 1, 1);
		x.delta.add(1, 2, 1);
		x.delta.add(1, 0, 2);
		x.delta.add(2, 0, 2);
		x.delta.add(2, 1, 2);
		x.delta.add(2, 2, 2);
		x.delta.add(2, 0, 4);
		OnTheFlyAlphabet alphabet{};
		auto complement_result{determinize(x, params)};
	}

	SECTION("subset map and discovery callback see every macrostate exactly once") {
		Nfa nfa(4);
		nfa.initial = {0};
		nfa.final = {3};
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		nfa.delta.add(1, 'b', 3);
		nfa.delta.add(2, 'b', 3);
		nfa.delta.add(3, 'a', 1);
		nfa.delta.add(3, 'a', 2);
		subset_map = {{{1, 2}, 99}, {{9}, 90}};
		std::vector<StateSet> discovered;
		result = determinize(
			nfa, &subset_map,
			[&](const Nfa&, const State state, const StateSet& macrostate) {
				CHECK(subset_map.at(macrostate) == state);
				discovered.push_back(macrostate);
				return true;
			},
			nullptr, params
		);
		CHECK(result.num_of_states() == 3);
		CHECK(subset_map == SubsetMap{{{9}, 90}, {{0}, 0}, {{1, 2}, 1}, {{3}, 2}});
		CHECK(discovered == std::vector<StateSet>{{0}, {1, 2}, {3}});
		CHECK(result.delta.contains(subset_map[{3}], 'a', subset_map[{1, 2}]));

		subset_map.clear();
		discovered.clear();
		// Stopping on the first new macrostate leaves it in the result, without exploring it.
		result = determinize(
			nfa, &subset_map,
			[&](const Nfa&, const State, const StateSet& macrostate) {
				discovered.push_back(macrostate);
				return discovered.size() < 2;
			},
			nullptr, params
		);
		CHECK(discovered == std::vector<StateSet>{{0}, {1, 2}});
		CHECK(result.num_of_states() == 2);
		CHECK(result.delta.num_of_transitions() == 1);
	}

	SECTION("restricted to symbols, nondeterministic input") {
		// 'z' leads to a macrostate of its own, which must not be constructed when 'z' is outside of the symbols.
		const OrdVector<Symbol> symbols{'a', 'b'};
		Nfa nfa(4);
		nfa.initial = {0};
		nfa.final = {1};
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		nfa.delta.add(0, 'z', 3);
		nfa.delta.add(3, 'a', 1);
		REQUIRE(!nfa.is_deterministic());

		result = determinize(nfa, nullptr, std::nullopt, &symbols, params);
		CHECK(result.num_of_states() == 2);
		CHECK(result.delta.get_used_symbols() == OrdVector<Symbol>{'a'});
		CHECK(result.is_in_lang(Word{'a'}));
		CHECK_FALSE(result.is_in_lang(Word{'z', 'a'}));
	}

	SECTION("restricted to symbols, deterministic input") {
		const OrdVector<Symbol> symbols{'a', 'b'};
		Nfa dfa(3);
		dfa.initial = {0};
		dfa.final = {1};
		dfa.delta.add(0, 'a', 1);
		dfa.delta.add(0, 'z', 2);
		dfa.delta.add(2, 'a', 1);
		REQUIRE(dfa.is_deterministic());

		result = determinize(dfa, nullptr, std::nullopt, &symbols, params);
		CHECK(result.num_of_states() == 2);
		CHECK(result.delta.get_used_symbols() == OrdVector<Symbol>{'a'});
		CHECK(result.is_in_lang(Word{'a'}));
		CHECK_FALSE(result.is_in_lang(Word{'z', 'a'}));
	}

	SECTION("deterministic input: scalar renumbering, singleton subset map, discovery order") {
		aut = Nfa(5);
		aut.initial = {1};
		aut.final = {2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'b', 3);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(4, 'a', 4); // unreachable
		REQUIRE(aut.is_deterministic());

		std::vector<StateSet> discovered{};
		result = determinize(
			aut, &subset_map,
			[&discovered](const Nfa&, const State, const StateSet& set) -> bool {
				discovered.push_back(set);
				return true;
			},
			nullptr, params
		);

		// Depth-first renumbering (breadth-first in the Four Russians construction, the same here): initial {1} -> 0,
		//  first-seen a- and b-targets {2} -> 1, {3} -> 1's sibling 2; unreachable state 4 never appears.
		CHECK(result.num_of_states() == 3);
		CHECK(result.initial.contains(0));
		CHECK(result.initial.size() == 1);
		CHECK(result.final.contains(1));
		CHECK(result.final.size() == 1);
		CHECK(result.delta.contains(0, 'a', 1));
		CHECK(result.delta.contains(0, 'b', 2));
		CHECK(result.delta.contains(1, 'a', 1));
		CHECK(result.delta.contains(2, 'b', 1));
		CHECK(subset_map == SubsetMap{{{1}, 0}, {{2}, 1}, {{3}, 2}});
		CHECK(discovered == std::vector<StateSet>{StateSet{1}, StateSet{2}, StateSet{3}});
	}

	SECTION("macrostate_discover may stop a deterministic automaton early") {
		aut = Nfa(3);
		aut.initial = {0};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 2);
		aut.final = {2};
		result = determinize(
			aut, nullptr,
			[](const Nfa&, const State, const StateSet& set) -> bool { return set.size() == 1 && set.front() == 0; },
			nullptr, params
		);
		// The stop fires on discovering {1}: the state and the 0-a->1 edge were already emitted, but {1}
		//  is never expanded and the final {2} is never reached.
		CHECK(result.num_of_states() == 2);
		CHECK(result.delta.contains(0, 'a', 1));
		CHECK(!result.delta.contains(1, 'a', 2));
		CHECK(result.final.empty());
	}
} // }}}

TEST_CASE("mata::nfa::as_dfa()") {
	SECTION("deterministic input is returned unchanged") {
		Nfa dfa(2);
		dfa.initial = {0};
		dfa.final = {1};
		dfa.delta.add(0, 'a', 1);
		const Nfa result{as_dfa(dfa)};
		CHECK(result.is_deterministic());
		CHECK(result.delta.contains(0, 'a', 1));
	}

	SECTION("nondeterministic input is determinized") {
		Nfa nfa(3);
		nfa.initial = {0};
		nfa.final = {2};
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		const Nfa result{as_dfa(nfa)};
		CHECK(result.is_deterministic());
		CHECK(result.is_in_lang(Run{{'a'}}));
		CHECK(!result.is_in_lang(Run{{'b'}}));
	}

	SECTION("rvalue overload moves deterministic input") {
		Nfa nfa(2);
		nfa.initial = {0};
		nfa.final = {1};
		nfa.delta.add(0, 'a', 1);
		const Nfa result{as_dfa(std::move(nfa))};
		CHECK(result.is_deterministic());
		CHECK(result.is_in_lang(Run{{'a'}}));
		CHECK(result.final.contains(1));
	}
}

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

TEST_CASE("mata::nfa::minimize() for profiling", "[.profiling],[minimize]") {
	Nfa aut(4);
	Nfa result;

	aut.initial.insert(0);
	aut.final.insert(3);
	aut.delta.add(0, 46, 0);
	aut.delta.add(0, 47, 0);
	aut.delta.add(0, 58, 0);
	aut.delta.add(0, 58, 1);
	aut.delta.add(0, 64, 0);
	aut.delta.add(0, 64, 0);
	aut.delta.add(0, 82, 0);
	aut.delta.add(0, 92, 0);
	aut.delta.add(0, 98, 0);
	aut.delta.add(0, 100, 0);
	aut.delta.add(0, 103, 0);
	aut.delta.add(0, 109, 0);
	aut.delta.add(0, 110, 0);
	aut.delta.add(0, 111, 0);
	aut.delta.add(0, 114, 0);
	aut.delta.add(1, 47, 2);
	aut.delta.add(2, 47, 3);
	aut.delta.add(3, 46, 3);
	aut.delta.add(3, 47, 3);
	aut.delta.add(3, 58, 3);
	aut.delta.add(3, 64, 3);
	aut.delta.add(3, 82, 3);
	aut.delta.add(3, 92, 3);
	aut.delta.add(3, 98, 3);
	aut.delta.add(3, 100, 3);
	aut.delta.add(3, 103, 3);
	aut.delta.add(3, 109, 3);
	aut.delta.add(3, 110, 3);
	aut.delta.add(3, 111, 3);
	aut.delta.add(3, 114, 3);
	minimize(&result, aut);
}

TEST_CASE("mata::nfa::construct() correct calls") { // {{{
	Nfa aut(10);
	mata::parser::ParsedSection parsec;
	OnTheFlyAlphabet alphabet;

	SECTION("construct an empty automaton") {
		parsec.type = nfa::TYPE_NFA;

		aut = builder::construct(parsec);

		REQUIRE(aut.is_lang_empty());
	}

	SECTION("construct a simple non-empty automaton accepting the empty word") {
		parsec.type = nfa::TYPE_NFA;
		parsec.dict.insert({"Initial", {"q1"}});
		parsec.dict.insert({"Final", {"q1"}});

		aut = builder::construct(parsec);

		REQUIRE(!aut.is_lang_empty());
	}

	SECTION("construct an automaton with more than one initial/final states") {
		parsec.type = nfa::TYPE_NFA;
		parsec.dict.insert({"Initial", {"q1", "q2"}});
		parsec.dict.insert({"Final", {"q1", "q2", "q3"}});

		aut = builder::construct(parsec);

		REQUIRE(aut.initial.size() == 2);
		REQUIRE(aut.final.size() == 3);
	}

	SECTION("construct a simple non-empty automaton accepting only the word 'a'") {
		parsec.type = nfa::TYPE_NFA;
		parsec.dict.insert({"Initial", {"q1"}});
		parsec.dict.insert({"Final", {"q2"}});
		parsec.body = {mata::parser::BodyLine{{"q1", "a", "q2"}}};

		aut = builder::construct(parsec, &alphabet);

		Run cex;
		REQUIRE(!aut.is_lang_empty(&cex));
		auto word_bool_pair = aut.get_word_for_path(cex);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word == encode_word(&alphabet, {"a"}).word);

		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a"})));
	}

	SECTION("construct a more complicated non-empty automaton") {
		parsec.type = nfa::TYPE_NFA;
		parsec.dict.insert({"Initial", {"q1", "q3"}});
		parsec.dict.insert({"Final", {"q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "a", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "a", "q10"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q1", "b", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q3", "a", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q3", "b", "q9"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q9", "a", "q9"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "b", "q1"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "a", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "c", "q3"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "a", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "b", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q10", "c", "q7"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q7", "a", "q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q5", "a", "q5"}});
		parsec.body.push_back(mata::parser::BodyLine{{"q5", "c", "q9"}});

		aut = builder::construct(parsec, &alphabet);

		// some samples
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"b", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "c", "a", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a"})));
		// some wrong samples
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "c"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"a", "c", "c", "a"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "a", "c", "b"})));
	}
} // }}}

TEST_CASE("mata::nfa::construct() invalid calls") { // {{{
	Nfa aut;
	mata::parser::ParsedSection parsec;

	SECTION("construct() call with invalid ParsedSection object") {
		parsec.type = "FA";

		CHECK_THROWS_WITH(builder::construct(parsec), Catch::Matchers::ContainsSubstring("expecting type"));
	}

	SECTION("construct() call with an epsilon transition") {
		parsec.type = nfa::TYPE_NFA;
		parsec.body = {mata::parser::BodyLine{{"q1"}, {"q2"}}};

		CHECK_THROWS_WITH(builder::construct(parsec), Catch::Matchers::ContainsSubstring("Epsilon transition"));
	}

	SECTION("construct() call with a nonsense transition") {
		parsec.type = nfa::TYPE_NFA;
		parsec.body = {mata::parser::BodyLine{{"q1", "a", "q2", "q3"}}};

		CHECK_THROWS_WITH(plumbing::construct(&aut, parsec), Catch::Matchers::ContainsSubstring("Invalid transition"));
	}
	SECTION("construct() call with IntAlphabet that throws on a non-numeric symbol") {
		parsec.type = nfa::TYPE_NFA;
		parsec.dict.clear();
		parsec.body.clear();
		parsec.dict.insert({"Initial", {"q0"}});
		parsec.dict.insert({"Final", {"q1"}});
		parsec.body = {mata::parser::BodyLine{{"q0", "x", "q1"}}}; // 'x' is not numeric
		mata::IntAlphabet int_alphabet;

		// The symbol translation throws; the temporary NameStateMap is a stack object, so it is released while the
		//  exception propagates. Only the sanitizer builds can observe that release, this section pins the throw.
		CHECK_THROWS_WITH(
			builder::construct(parsec, &int_alphabet),
			Catch::Matchers::ContainsSubstring("Cannot translate string 'x' to symbol")
		);
	}

} // }}}

TEST_CASE("mata::nfa::construct() from IntermediateAut correct calls") { // {{{
	Nfa aut;
	mata::IntermediateAut inter_aut;
	OnTheFlyAlphabet alphabet;

	SECTION("construct an empty automaton") {
		inter_aut.automaton_type = mata::IntermediateAut::AutomatonType::Nfa;
		REQUIRE(aut.is_lang_empty());
		aut = builder::construct(inter_aut);
		REQUIRE(aut.is_lang_empty());
	}

	SECTION("construct a simple non-empty automaton accepting the empty word from intermediate automaton") {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q r\n"
						   "%Alphabet-auto\n"
						   "%Initial p | q\n"
						   "%Final p | q\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		aut = builder::construct(inter_aut);

		REQUIRE(!aut.is_lang_empty());
	}

	SECTION("construct an automaton with more than one initial/final states from intermediate automaton") {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial p | q\n"
						   "%Final p | q | r\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 2);
		REQUIRE(aut.final.size() == 3);
	}

	SECTION(
		"construct an automaton with implicit operator completion one initial/final states from intermediate automaton"
	) {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q r\n"
						   "%Alphabet-auto\n"
						   "%Initial p q\n"
						   "%Final p q r\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 2);
		REQUIRE(aut.final.size() == 3);
	}

	SECTION(
		"construct an automaton with implicit operator completion one initial/final states from intermediate automaton"
	) {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q r m n\n"
						   "%Alphabet-auto\n"
						   "%Initial p q r\n"
						   "%Final p q m n\n";
		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut);

		REQUIRE(aut.initial.size() == 3);
		REQUIRE(aut.final.size() == 4);
	}

	SECTION("construct a simple non-empty automaton accepting only the word 'a' from intermediate automaton") {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial q1\n"
						   "%Final q2\n"
						   "q1 a q2\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];
		plumbing::construct(&aut, inter_aut, &alphabet);

		Run cex;
		REQUIRE(!aut.is_lang_empty(&cex));
		auto word_bool_pair = aut.get_word_for_path(cex);
		REQUIRE(word_bool_pair.second);
		REQUIRE(word_bool_pair.first.word == encode_word(&alphabet, {"a"}).word);

		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a"})));
	}

	SECTION("construct a more complicated non-empty automaton from intermediate automaton") {
		std::string file = "@NFA-explicit\n"
						   "%States-enum p q 3\n"
						   "%Alphabet-auto\n"
						   "%Initial q1 | q3\n"
						   "%Final q5\n"
						   "q1 a q3\n"
						   "q1 a q10\n"
						   "q1 b q7\n"
						   "q3 a q7\n"
						   "q3 b q9\n"
						   "q9 a q9\n"
						   "q7 b q1\n"
						   "q7 a q3\n"
						   "q7 c q3\n"
						   "q10 a q7\n"
						   "q10 b q7\n"
						   "q10 c q7\n"
						   "q7 a q5\n"
						   "q5 c q9\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut, &alphabet);

		// some samples
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"b", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "c", "a", "a"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a", "a"})));
		// some wrong samples
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "c"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"a", "c", "c", "a"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"b", "a", "c", "b"})));
	}

	SECTION("construct - final states from negation") {
		std::string file = "@NFA-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final !q0 & !q1 & !q4 & !q5 & !q6\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		plumbing::construct(&aut, inter_aut, &alphabet);
		REQUIRE(aut.final.size() == 4);
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a1", "a2"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a1", "a2", "a3"})));
		REQUIRE(!aut.is_in_lang(encode_word(&alphabet, {"a1", "a2", "a3", "a4"})));
		REQUIRE(aut.is_in_lang(encode_word(&alphabet, {"a1", "a2", "a3", "a5", "a7"})));
	}

	SECTION("construct - final states given as true") {
		std::string file = "@NFA-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final \\true\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		nfa::builder::NameStateMap state_map;
		plumbing::construct(&aut, inter_aut, &alphabet, &state_map);
		CHECK(aut.final.size() == 9);
		CHECK(aut.final[state_map.at("0")]);
		CHECK(aut.final[state_map.at("1")]);
		CHECK(aut.final[state_map.at("2")]);
		CHECK(aut.final[state_map.at("3")]);
		CHECK(aut.final[state_map.at("4")]);
		CHECK(aut.final[state_map.at("5")]);
		CHECK(aut.final[state_map.at("6")]);
		CHECK(aut.final[state_map.at("7")]);
		CHECK(aut.final[state_map.at("8")]);
	}

	SECTION("construct - final states given as false") {
		std::string file = "@NFA-bits\n"
						   "%Alphabet-auto\n"
						   "%Initial q0 q8\n"
						   "%Final \\false\n"
						   "q0 a1 q1\n"
						   "q1 a2 q2\n"
						   "q2 a3 q3\n"
						   "q2 a4 q4\n"
						   "q3 a5 q5\n"
						   "q3 a6 q6\n"
						   "q5 a7 q7\n";

		const auto auts = mata::IntermediateAut::parse_from_mf(parse_mf(file));
		inter_aut = auts[0];

		nfa::builder::NameStateMap state_map;
		plumbing::construct(&aut, inter_aut, &alphabet, &state_map);
		CHECK(aut.final.empty());
	}
} // }}}

TEST_CASE("mata::nfa::construct() with a partly filled state map") { // {{{
	// The mapped names are first mentioned by transitions; a new name must still get an unused identifier.
	//  The parser of IntermediateAut drops the prefix "q" of the state names.
	OnTheFlyAlphabet alphabet;
	nfa::builder::NameStateMap state_map{{"0", 0}, {"1", 1}, {"3", 3}};
	Nfa aut;
	SECTION("from ParsedSection") {
		mata::parser::ParsedSection parsec;
		parsec.type = nfa::TYPE_NFA;
		parsec.body = {
			mata::parser::BodyLine{{"0", "a", "1"}}, mata::parser::BodyLine{{"1", "b", "2"}},
			mata::parser::BodyLine{{"3", "c", "4"}}
		};
		aut = builder::construct(parsec, &alphabet, &state_map);
	}
	SECTION("from IntermediateAut") {
		const std::string file = "@NFA-explicit\n"
								 "%Alphabet-auto\n"
								 "q0 a q1\n"
								 "q1 b q2\n"
								 "q3 c q4\n";
		aut = builder::construct(mata::IntermediateAut::parse_from_mf(parse_mf(file))[0], &alphabet, &state_map);
	}

	CHECK(state_map.at("2") == 2);
	CHECK(state_map.at("4") == 4);
	CHECK(aut.num_of_states() == 5);
	CHECK(aut.delta.num_of_transitions() == 3);
	CHECK(aut.delta.contains(0, alphabet.translate_symb("a"), 1));
	CHECK(aut.delta.contains(1, alphabet.translate_symb("b"), 2));
	CHECK(aut.delta.contains(3, alphabet.translate_symb("c"), 4));
} // }}}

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

TEST_CASE("mata::nfa::revert()") { // {{{
	Nfa aut(9);

	SECTION("empty automaton") {
		Nfa result = revert(aut);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial.empty());
		REQUIRE(result.final.empty());
	}

	SECTION("no-transition automaton") {
		aut.initial.insert(1);
		aut.initial.insert(3);

		aut.final.insert(2);
		aut.final.insert(5);

		Nfa result = revert(aut);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial[2]);
		REQUIRE(result.initial[5]);
		REQUIRE(result.final[1]);
		REQUIRE(result.final[3]);
	}

	SECTION("one-transition automaton") {
		aut.initial.insert(1);
		aut.final.insert(2);
		aut.delta.add(1, 'a', 2);

		Nfa result = revert(aut);

		REQUIRE(result.initial[2]);
		REQUIRE(result.final[1]);
		REQUIRE(result.delta.contains(2, 'a', 1));
		REQUIRE(result.delta.num_of_transitions() == aut.delta.num_of_transitions());
	}

	SECTION("bigger automaton") {
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(7, 'a', 8);
		aut.final = {3};

		Nfa result = revert(aut);
		// REQUIRE(result.final == StateSet({1, 2}));
		REQUIRE(StateSet(result.final) == StateSet({1, 2}));
		REQUIRE(result.delta.contains(2, 'a', 1));
		REQUIRE(result.delta.contains(3, 'a', 1));
		REQUIRE(result.delta.contains(4, 'b', 1));
		REQUIRE(result.delta.contains(2, 'a', 2));
		REQUIRE(result.delta.contains(3, 'a', 2));
		REQUIRE(result.delta.contains(4, 'b', 2));
		REQUIRE(result.delta.contains(4, 'b', 3));
		REQUIRE(result.delta.contains(7, 'c', 3));
		REQUIRE(result.delta.contains(2, 'b', 3));
		REQUIRE(result.delta.contains(8, 'a', 7));
		REQUIRE(StateSet(result.initial) == StateSet({3}));
	}

	SECTION("Automaton A") {
		Nfa nfa{11};
		FILL_WITH_AUT_A(nfa);
		Nfa res = revert(nfa);
		CHECK(res.initial[5]);
		CHECK(res.final[1]);
		CHECK(res.final[3]);
		CHECK(res.delta.num_of_transitions() == 15);
		CHECK(res.delta.contains(5, 'a', 5));
		CHECK(res.delta.contains(5, 'a', 7));
		CHECK(res.delta.contains(9, 'a', 9));
		CHECK(res.delta.contains(9, 'c', 5));
		CHECK(res.delta.contains(9, 'b', 3));
		CHECK(res.delta.contains(7, 'a', 3));
		CHECK(res.delta.contains(7, 'a', 10));
		CHECK(res.delta.contains(7, 'b', 10));
		CHECK(res.delta.contains(7, 'c', 10));
		CHECK(res.delta.contains(7, 'b', 1));
		CHECK(res.delta.contains(3, 'a', 7));
		CHECK(res.delta.contains(3, 'c', 7));
		CHECK(res.delta.contains(3, 'a', 1));
		CHECK(res.delta.contains(1, 'b', 7));
		CHECK(res.delta.contains(10, 'a', 1));
	}

	SECTION("Automaton B") {
		Nfa nfa{15};
		FILL_WITH_AUT_B(nfa);
		Nfa res = revert(nfa);
		CHECK(res.initial[2]);
		CHECK(res.initial[12]);
		CHECK(res.final[4]);
		CHECK(res.delta.num_of_transitions() == 12);
		CHECK(res.delta.contains(8, 'a', 4));
		CHECK(res.delta.contains(8, 'c', 4));
		CHECK(res.delta.contains(4, 'b', 8));
		CHECK(res.delta.contains(6, 'b', 4));
		CHECK(res.delta.contains(6, 'a', 4));
		CHECK(res.delta.contains(2, 'a', 6));
		CHECK(res.delta.contains(2, 'a', 0));
		CHECK(res.delta.contains(2, 'b', 2));
		CHECK(res.delta.contains(0, 'a', 2));
		CHECK(res.delta.contains(12, 'c', 2));
		CHECK(res.delta.contains(12, 'b', 14));
		CHECK(res.delta.contains(14, 'a', 12));
	}
} // }}}

TEST_CASE("mata::nfa::Nfa::is_deterministic()") { // {{{
	Nfa aut('s' + 1);

	SECTION("(almost) empty automaton") {
		// no initial states
		REQUIRE(!aut.is_deterministic());

		// add an initial state
		aut.initial.insert('q');
		REQUIRE(aut.is_deterministic());

		// add the same initial state
		aut.initial.insert('q');
		REQUIRE(aut.is_deterministic());

		// add another initial state
		aut.initial.insert('r');
		REQUIRE(!aut.is_deterministic());

		// add a final state
		aut.final.insert('q');
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("trivial automata") {
		aut.initial.insert('q');
		aut.delta.add('q', 'a', 'r');
		REQUIRE(aut.is_deterministic());

		// unreachable states
		aut.delta.add('s', 'a', 'r');
		REQUIRE(aut.is_deterministic());

		// transitions over a different symbol
		aut.delta.add('q', 'b', 'h');
		REQUIRE(aut.is_deterministic());

		// nondeterminism
		aut.delta.add('q', 'a', 's');
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("larger automaton 1") {
		FILL_WITH_AUT_A(aut);
		REQUIRE(!aut.is_deterministic());
	}

	SECTION("larger automaton 2") {
		FILL_WITH_AUT_B(aut);
		REQUIRE(!aut.is_deterministic());
	}
} // }}}

TEST_CASE("mata::nfa::is_complete()") { // {{{
	Nfa aut('q' + 1);

	SECTION("empty automaton") {
		OnTheFlyAlphabet alph{};

		// is complete for the empty alphabet
		REQUIRE(aut.is_complete(&alph));

		alph.translate_symb("a1");
		alph.translate_symb("a2");

		// the empty automaton is complete even for a non-empty alphabet
		REQUIRE(aut.is_complete(&alph));

		// add a non-reachable state (the automaton should still be complete)
		aut.delta.add('q', alph["a1"], 'q');
		REQUIRE(aut.is_complete(&alph));
	}

	SECTION("small automaton") {
		OnTheFlyAlphabet alph{};

		aut.initial.insert(4);
		aut.delta.add(4, alph["a"], 8);
		aut.delta.add(4, alph["c"], 8);
		aut.delta.add(4, alph["a"], 6);
		aut.delta.add(4, alph["b"], 6);
		aut.delta.add(8, alph["b"], 4);
		aut.delta.add(6, alph["a"], 2);
		aut.delta.add(2, alph["b"], 2);
		aut.delta.add(2, alph["a"], 0);
		aut.delta.add(2, alph["c"], 12);
		aut.delta.add(0, alph["a"], 2);
		aut.delta.add(12, alph["a"], 14);
		aut.delta.add(14, alph["b"], 12);
		aut.final.insert({2, 12});

		REQUIRE(!aut.is_complete(&alph));

		aut.make_complete(&alph, 100);
		REQUIRE(aut.is_complete(&alph));
	}

	SECTION("using a non-alphabet symbol") {
		OnTheFlyAlphabet alph{};

		aut.initial.insert(4);
		aut.delta.add(4, alph["a"], 8);
		aut.delta.add(4, alph["c"], 8);
		aut.delta.add(4, alph["a"], 6);
		aut.delta.add(4, alph["b"], 6);
		aut.delta.add(6, 100, 4);

		CHECK_THROWS_WITH(
			aut.is_complete(&alph), Catch::Matchers::ContainsSubstring("symbol that is not in the provided alphabet")
		);
	}
} // }}}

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

TEST_CASE("mata::nfa::fw-direct-simulation()") { // {{{
	Nfa aut;

	SECTION("empty automaton") {
		Simlib::Util::BinaryRelation result = compute_relation(aut);

		REQUIRE(result.size() == 0);
	}

	aut.add_state(8);
	SECTION("no-transition automaton") {
		aut.initial.insert(1);
		aut.initial.insert(3);

		aut.final.insert(2);
		aut.final.insert(5);

		Simlib::Util::BinaryRelation result = compute_relation(aut);
		REQUIRE(result.get(1, 3));
		REQUIRE(result.get(2, 5));
		REQUIRE(!result.get(5, 1));
		REQUIRE(!result.get(2, 3));
	}

	SECTION("small automaton") {
		aut.initial.insert(1);
		aut.final.insert(2);
		aut.delta.add(1, 'a', 4);
		aut.delta.add(4, 'b', 5);
		aut.delta.add(2, 'b', 5);
		aut.delta.add(1, 'b', 4);

		Simlib::Util::BinaryRelation result = compute_relation(aut);
		REQUIRE(result.get(4, 1));
		REQUIRE(!result.get(2, 5));
	}

	Nfa aut_big(9);

	SECTION("bigger automaton") {
		aut_big.initial = {1, 2};
		aut_big.delta.add(1, 'a', 2);
		aut_big.delta.add(1, 'a', 3);
		aut_big.delta.add(1, 'b', 4);
		aut_big.delta.add(2, 'a', 2);
		aut_big.delta.add(2, 'b', 2);
		aut_big.delta.add(2, 'a', 3);
		aut_big.delta.add(2, 'b', 4);
		aut_big.delta.add(3, 'b', 4);
		aut_big.delta.add(3, 'c', 7);
		aut_big.delta.add(3, 'b', 2);
		aut_big.delta.add(5, 'c', 3);
		aut_big.delta.add(7, 'a', 8);
		aut_big.final = {3};

		Simlib::Util::BinaryRelation result = compute_relation(aut_big);
		REQUIRE(result.get(1, 2));
		REQUIRE(!result.get(2, 1));
		REQUIRE(!result.get(3, 1));
		REQUIRE(!result.get(3, 2));
		REQUIRE(result.get(4, 1));
		REQUIRE(result.get(4, 2));
		REQUIRE(result.get(4, 5));
		REQUIRE(!result.get(5, 2));
		REQUIRE(!result.get(5, 1));
		REQUIRE(result.get(7, 1));
		REQUIRE(result.get(7, 2));
		REQUIRE(result.get(8, 1));
		REQUIRE(result.get(8, 2));
		REQUIRE(result.get(8, 5));
	}
} // }}

TEST_CASE("Simlib::Util::BinaryRelation::get_symmetric_quotient_projection()") {
	Nfa aut(9);
	aut.initial = {1, 2};
	aut.delta.add(1, 'a', 2);
	aut.delta.add(1, 'a', 3);
	aut.delta.add(1, 'b', 4);
	aut.delta.add(2, 'a', 2);
	aut.delta.add(2, 'b', 2);
	aut.delta.add(2, 'a', 3);
	aut.delta.add(2, 'b', 4);
	aut.delta.add(3, 'b', 4);
	aut.delta.add(3, 'c', 7);
	aut.delta.add(3, 'b', 2);
	aut.delta.add(5, 'c', 3);
	aut.delta.add(6, 'c', 3);
	aut.delta.add(7, 'a', 8);
	aut.final = {3};
	const Simlib::Util::BinaryRelation relation{compute_relation(aut)};

	std::vector<size_t> projection;
	relation.get_symmetric_quotient_projection(projection);
	// The states without transitions, 0, 4 and 8, simulate each other, and so do 5 and 6.
	CHECK(projection == std::vector<size_t>{0, 1, 2, 3, 0, 5, 5, 7, 0});

	Simlib::Util::BinaryRelation symmetric{relation};
	symmetric.restrict_to_symmetric();
	std::vector<size_t> restricted_projection;
	symmetric.get_quotient_projection(restricted_projection);
	CHECK(projection == restricted_projection);

	std::vector<size_t> block_projection;
	compute_partition_relation(aut).get_symmetric_quotient_projection(block_projection);
	CHECK(block_projection == projection);
}

TEST_CASE("Simlib::Util::SplittingRelation keeps its pairs across 64-bit words") {
	// The relation stores each row and column as 64-bit words; the simulation tests above stay below 30 blocks,
	//  inside one word. A reference matrix follows splits that cross the words at 64 and 128 and erasures that
	//  empty whole words, and both directions are compared after every step.
	constexpr size_t MAX_SIZE{200};
	Simlib::Util::SplittingRelation relation{MAX_SIZE};
	std::vector<std::vector<bool>> expected(MAX_SIZE, std::vector<bool>(MAX_SIZE, false));
	const std::vector<std::vector<size_t>> index{{0, 1, 2}, {1}, {0, 2}};
	relation.init(index);
	for (size_t row{0}; row < index.size(); ++row) {
		for (const size_t col : index[row]) { expected[row][col] = true; }
	}

	const auto check = [&]() {
		const size_t size{relation.size()};
		for (size_t i{0}; i < size; ++i) {
			std::vector<size_t> row_expected, col_expected, row_actual, col_actual;
			for (size_t j{0}; j < size; ++j) {
				if (expected[i][j]) { row_expected.push_back(j); }
				if (expected[j][i]) { col_expected.push_back(j); }
			}
			for (const size_t col : relation.row(i)) { row_actual.push_back(col); }
			for (const size_t row : relation.column(i)) { col_actual.push_back(row); }
			INFO("block " << i << " of " << size);
			REQUIRE(row_actual == row_expected);
			REQUIRE(col_actual == col_expected);
			REQUIRE(relation.row_size(i) == row_expected.size());
			REQUIRE(relation.column_size(i) == col_expected.size());
		}
	};
	const auto split = [&](const size_t block) {
		const size_t added{relation.split(block)};
		REQUIRE(added == relation.size() - 1);
		for (size_t other{0}; other < added; ++other) {
			expected[other][added] = expected[other][block];
			expected[added][other] = expected[block][other];
		}
		expected[added][added] = true;
		check();
	};
	// Erases the off-diagonal pairs of row (column) @p block that @p erase selects, while iterating it.
	const auto erase_row = [&](const size_t block, const auto& erase) {
		const auto row{relation.row(block)};
		for (auto it{row.begin()}; it != row.end(); ++it) {
			if (*it != block && erase(*it)) {
				expected[block][*it] = false;
				relation.erase(it);
			}
		}
		check();
	};
	const auto erase_column = [&](const size_t block, const auto& erase) {
		const auto column{relation.column(block)};
		for (auto it{column.begin()}; it != column.end(); ++it) {
			if (*it != block && erase(*it)) {
				expected[*it][block] = false;
				relation.erase(it);
			}
		}
		check();
	};

	std::mt19937 rng{7};
	while (relation.size() < 140) {
		split(rng() % relation.size());
		if (relation.size() % 9 == 0) {
			erase_row(rng() % relation.size(), [&](size_t) { return rng() % 3 == 0; });
			erase_column(rng() % relation.size(), [&](size_t) { return rng() % 3 == 0; });
		}
	}
	// Blocks on both sides of each word boundary.
	for (const size_t block : std::vector<size_t>{63, 64, 127, 128}) { split(block); }
	// Row 0 and column 0 lose their whole second word, then splits append past it.
	erase_row(0, [](const size_t col) { return col / 64 == 1; });
	erase_column(0, [](const size_t row) { return row / 64 == 1; });
	for (const size_t block : std::vector<size_t>{0, 64, 100, 0}) { split(block); }
	// Every pair except the diagonal: the lines keep only empty words around it.
	for (size_t block{0}; block < relation.size(); ++block) {
		erase_row(block, [](size_t) { return true; });
	}
	split(130);
}

TEST_CASE("mata::nfa::reduce_size_by_simulation()") {
	Nfa aut;
	StateRenaming state_renaming;

	SECTION("empty automaton") {
		Nfa result = reduce(aut, &state_renaming);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial.empty());
		REQUIRE(result.final.empty());
	}

	SECTION("simple automaton") {
		aut.add_state(2);
		aut.initial.insert(1);

		aut.final.insert(2);
		Nfa result = reduce(aut, &state_renaming);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial[state_renaming[1]]);
		REQUIRE(result.final[state_renaming[2]]);
		REQUIRE(result.num_of_states() == 2);
		REQUIRE(state_renaming[1] == state_renaming[0]);
		REQUIRE(state_renaming[2] != state_renaming[0]);
	}

	SECTION("big automaton") {
		aut.add_state(9);
		aut.initial = {1, 2};
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(1, 'b', 4);
		aut.delta.add(2, 'a', 2);
		aut.delta.add(2, 'b', 2);
		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 7);
		aut.delta.add(3, 'b', 2);
		aut.delta.add(5, 'c', 3);
		aut.delta.add(7, 'a', 8);
		aut.delta.add(9, 'b', 2);
		aut.delta.add(9, 'c', 0);
		aut.delta.add(0, 'a', 4);
		aut.final = {3, 9};

		Nfa result = reduce(aut, &state_renaming);

		REQUIRE(result.num_of_states() == 6);
		REQUIRE(result.initial[state_renaming[1]]);
		REQUIRE(result.initial[state_renaming[2]]);
		REQUIRE(result.delta.contains(state_renaming[9], 'c', state_renaming[0]));
		REQUIRE(result.delta.contains(state_renaming[9], 'c', state_renaming[7]));
		REQUIRE(result.delta.contains(state_renaming[3], 'c', state_renaming[0]));
		REQUIRE(result.delta.contains(state_renaming[0], 'a', state_renaming[8]));
		REQUIRE(result.delta.contains(state_renaming[7], 'a', state_renaming[4]));
		REQUIRE(result.delta.contains(state_renaming[1], 'a', state_renaming[3]));
		REQUIRE(!result.delta.contains(state_renaming[3], 'b', state_renaming[4]));
		REQUIRE(result.delta.contains(state_renaming[2], 'a', state_renaming[2]));
		REQUIRE(result.final[state_renaming[9]]);
		REQUIRE(result.final[state_renaming[3]]);

		result = reduce(aut.trim(), &state_renaming);
		CHECK(result.num_of_states() == 3);
		CHECK(result.initial == SparseSet<State>{0, 1});
		CHECK(result.final == SparseSet<State>{2});
		CHECK(result.delta.num_of_transitions() == 6);
		CHECK(result.delta.contains(state_renaming[0], 'a', state_renaming[2]));
		CHECK(result.delta.contains(state_renaming[0], 'a', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'a', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'b', state_renaming[1]));
		CHECK(result.delta.contains(state_renaming[1], 'a', state_renaming[2]));
		CHECK(result.delta.contains(state_renaming[2], 'b', state_renaming[1]));
	}

	SECTION("no transitions from non-final state") {
		aut.delta.add(0, 'a', 1);
		aut.initial = {0};
		Nfa result = reduce(aut.trim(), &state_renaming);
		CHECK(are_equivalent(result, aut));
	}

	SECTION("states with identical successors give the quotient by the simulation of the whole automaton") {
		// Each automaton is a random part and a copy whose transitions lead into either part. Some copied states
		//  merge before the simulation; others, such as copied cycles, may merge only in the simulation. The
		//  result, its numbering, and the state renaming must still be those of the plain simulation quotient.
		std::mt19937 gen{7};
		constexpr State part_size{6};
		std::uniform_int_distribution<State> state_dist{0, part_size - 1};
		for (size_t iteration{0}; iteration < 50; ++iteration) {
			Nfa nfa(2 * part_size);
			for (State state{0}; state < part_size; ++state) {
				if (gen() % 4 == 0) { nfa.initial.insert(state); }
				if (gen() % 3 == 0) {
					nfa.final.insert(state);
					nfa.final.insert(state + part_size);
				}
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}}) {
					for (size_t num_of_targets{gen() % 3}; num_of_targets > 0; --num_of_targets) {
						const State target{state_dist(gen)};
						nfa.delta.add(state, symbol, target);
						nfa.delta.add(state + part_size, symbol, gen() % 2 == 0 ? target : target + part_size);
					}
				}
			}
			nfa.initial.insert(part_size + state_dist(gen));

			const auto relation{algorithms::compute_relation(nfa)};
			std::vector<size_t> quot_proj;
			relation.get_symmetric_quotient_projection(quot_proj);
			StateRenaming expected_renaming;
			const Nfa expected{
				algorithms::quotient_by_simulation(nfa, relation, quot_proj, nullptr, &expected_renaming)
			};

			INFO("iteration " << iteration);
			const Nfa result{reduce(nfa, &state_renaming)};
			CHECK(result.is_identical(expected));
			CHECK(state_renaming == expected_renaming);
			CHECK(result.num_of_states() <= part_size);
		}
	}

	SECTION("two copies of a chain merge level by level into one chain") {
		constexpr State length{200};
		Nfa nfa(2 * length);
		nfa.initial = {0, length};
		nfa.final = {length - 1, 2 * length - 1};
		for (State state{0}; state + 1 < length; ++state) {
			nfa.delta.add(state, 'a', state + 1);
			nfa.delta.add(length + state, 'a', length + state + 1);
		}

		const Nfa result{reduce(nfa, &state_renaming)};
		CHECK(result.num_of_states() == length);
		for (State state{0}; state < length; ++state) {
			CHECK(state_renaming.at(state) == state);
			CHECK(state_renaming.at(length + state) == state);
		}
		CHECK(are_equivalent(result, nfa));
	}

	SECTION("bisimilar copies of a large mostly deterministic automaton give the quotient by the simulation") {
		// Large enough for the bisimulation before the simulation; copied cycles do not have identical successors.
		std::mt19937 gen{13};
		constexpr State part_size{400};
		std::uniform_int_distribution<State> state_dist{0, part_size - 1};
		for (size_t iteration{0}; iteration < 3; ++iteration) {
			Nfa nfa(2 * part_size);
			nfa.initial = {0, part_size};
			for (State state{0}; state < part_size; ++state) {
				if (gen() % 5 == 0) {
					nfa.final.insert(state);
					nfa.final.insert(state + part_size);
				}
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}, Symbol{'c'}}) {
					// One symbol post in about fifty has two targets.
					for (size_t num_of_targets{gen() % 50 == 0 ? 2U : 1U}; num_of_targets > 0; --num_of_targets) {
						const State target{state_dist(gen)};
						nfa.delta.add(state, symbol, target);
						nfa.delta.add(state + part_size, symbol, target + part_size);
					}
				}
			}

			const auto relation{algorithms::compute_relation(nfa)};
			std::vector<size_t> quot_proj;
			relation.get_symmetric_quotient_projection(quot_proj);
			StateRenaming expected_renaming;
			const Nfa expected{
				algorithms::quotient_by_simulation(nfa, relation, quot_proj, nullptr, &expected_renaming)
			};

			INFO("iteration " << iteration);
			const Nfa result{reduce(nfa, &state_renaming)};
			CHECK(result.is_identical(expected));
			CHECK(state_renaming == expected_renaming);
			CHECK(result.num_of_states() <= part_size);
		}
	}

	SECTION("automata with one target per symbol post give the quotient by the simulation") {
		// Partial, possibly with several initial states, dead and unreachable states: none of it may change the
		//  result, its numbering, or the state renaming.
		std::mt19937 gen{11};
		for (size_t iteration{0}; iteration < 200; ++iteration) {
			const State num_of_states{static_cast<State>(2 + gen() % 14)};
			std::uniform_int_distribution<State> state_dist{0, num_of_states - 1};
			Nfa nfa(num_of_states);
			nfa.initial.insert(state_dist(gen));
			if (gen() % 4 == 0) { nfa.initial.insert(state_dist(gen)); }
			for (State state{0}; state < num_of_states; ++state) {
				if (gen() % 3 == 0) { nfa.final.insert(state); }
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}, Symbol{'c'}}) {
					if (gen() % 3 != 0) { nfa.delta.add(state, symbol, state_dist(gen)); }
				}
			}

			const auto relation{algorithms::compute_relation(nfa)};
			std::vector<size_t> quot_proj;
			relation.get_symmetric_quotient_projection(quot_proj);
			StateRenaming expected_renaming;
			const Nfa expected{
				algorithms::quotient_by_simulation(nfa, relation, quot_proj, nullptr, &expected_renaming)
			};

			INFO("iteration " << iteration);
			const Nfa result{reduce(nfa, &state_renaming)};
			CHECK(result.is_identical(expected));
			CHECK(state_renaming == expected_renaming);
		}
	}

	SECTION("symbol posts without targets do not constrain the simulation") {
		// States 0 and 1 are final without transitions; the empty 'a' post of 0 is no transition, so they simulate
		//  each other. The post of 2 has two targets, so the simulation itself is computed.
		Nfa nfa(3);
		nfa.initial.insert(2);
		nfa.final = {0, 1};
		nfa.delta.mutable_state_post(0).emplace_back('a');
		nfa.delta.add(2, 'b', 0);
		nfa.delta.add(2, 'b', 1);

		const Nfa result{reduce(nfa, &state_renaming)};
		CHECK(result.num_of_states() == 2);
		CHECK(state_renaming.at(0) == state_renaming.at(1));
		CHECK(are_equivalent(result, nfa));
	}

	SECTION("automata over small and large alphabets give the quotient by the simulation") {
		// More than 64 states, so the rows of the simulation take several words. Few transitions over many symbols
		//  give rows of a-predecessors only to the a-targets; few symbols give rows to all states.
		std::mt19937 gen{13};
		for (size_t iteration{0}; iteration < 40; ++iteration) {
			const Symbol num_of_symbols{iteration % 2 == 0 ? 4U : 200U};
			const State num_of_states{static_cast<State>(65 + gen() % 190)};
			std::uniform_int_distribution<State> state_dist{0, num_of_states - 1};
			Nfa nfa(num_of_states);
			nfa.initial.insert(state_dist(gen));
			for (State state{0}; state < num_of_states; ++state) {
				if (gen() % 3 == 0) { nfa.final.insert(state); }
				for (size_t num_of_posts{1 + (gen() % 3)}; num_of_posts > 0; --num_of_posts) {
					// Symbols far apart, up to 59'700.
					const Symbol symbol{static_cast<Symbol>(gen() % num_of_symbols) * 300};
					for (size_t num_of_targets{1 + (gen() % 2)}; num_of_targets > 0; --num_of_targets) {
						nfa.delta.add(state, symbol, state_dist(gen));
					}
				}
			}

			const auto relation{algorithms::compute_relation(nfa)};
			std::vector<size_t> quot_proj;
			relation.get_symmetric_quotient_projection(quot_proj);
			StateRenaming expected_renaming;
			const Nfa expected{
				algorithms::quotient_by_simulation(nfa, relation, quot_proj, nullptr, &expected_renaming)
			};

			INFO("iteration " << iteration);
			const Nfa result{reduce(nfa, &state_renaming)};
			CHECK(result.is_identical(expected));
			CHECK(state_renaming == expected_renaming);
		}
	}

	SECTION("dense class targets preserve the exact quotient and renaming") {
		constexpr State padding{80};
		for (const State fanout : {State{31}, State{32}, State{33}, State{65}, State{128}}) {
			Nfa nfa{padding + fanout + 2};
			for (State q{0}; q < padding; ++q) { nfa.delta.add(q, 1'000 + q, q); }
			for (State q{padding}; q < padding + fanout; ++q) {
				nfa.delta.add(q, 2'000 + (q - padding), padding + fanout);
			}
			nfa.final = {padding + fanout, padding + fanout + 1};
			nfa.initial.insert(padding);
			for (State q{padding}; q < padding + fanout; ++q) { nfa.delta.add(padding, 1, q); }

			StateRenaming renaming;
			const Nfa reduced{algorithms::reduce_simulation(nfa, renaming)};
			INFO("fanout " << fanout);
			CHECK(reduced.num_of_states() == padding + fanout + 1);
			CHECK(reduced.delta.num_of_transitions() == padding + (2 * fanout));
			for (State q{0}; q < padding + fanout; ++q) { CHECK(renaming.at(q) == q); }
			CHECK(renaming.at(padding + fanout + 1) == padding + fanout);
			for (State q{0}; q < padding; ++q) { CHECK(reduced.delta.contains(q, 1'000 + q, q)); }
			for (State q{padding}; q < padding + fanout; ++q) {
				CHECK(reduced.delta.contains(q, 2'000 + (q - padding), padding + fanout));
				CHECK(reduced.delta.contains(padding, 1, q));
			}
			CHECK(are_equivalent(reduced, nfa));
		}
	}

	SECTION("words exceeding the target count preserve the sparse quotient") {
		constexpr State padding{80};
		constexpr State fanout{32};
		Nfa nfa{padding + fanout + 1};
		for (State q{0}; q < padding; ++q) { nfa.delta.add(q, 1'000 + q, q); }
		for (State q{padding}; q < padding + fanout; ++q) { nfa.final.insert(q); }
		nfa.initial.insert(padding + fanout);
		for (State q{padding}; q < padding + fanout; ++q) { nfa.delta.add(padding + fanout, 1, q); }

		StateRenaming renaming;
		const Nfa reduced{algorithms::reduce_simulation(nfa, renaming)};
		CHECK(reduced.num_of_states() == padding + 2);
		CHECK(reduced.delta.num_of_transitions() == padding + 1);
		for (State q{0}; q < padding; ++q) { CHECK(renaming.at(q) == q); }
		for (State q{padding}; q < padding + fanout; ++q) { CHECK(renaming.at(q) == padding); }
		CHECK(renaming.at(padding + fanout) == padding + 1);
		CHECK(are_equivalent(reduced, nfa));
	}
}

TEST_CASE("mata::nfa::internal::reduce_bisimulation()") {
	SECTION("empty automaton") { CHECK(mata::nfa::internal::reduce_bisimulation(Nfa{}).num_of_states() == 0); }
	SECTION("merges bisimilar states, including those revealed by the identical-successor pre-merge") {
		Nfa aut;
		aut.initial = {0, 1};
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(2, 'b', 5);
		aut.delta.add(3, 'b', 5);
		aut.final = {4, 5};
		const Nfa result{nfa::internal::reduce_bisimulation(aut)};
		CHECK(result.num_of_states() == 3);
		CHECK(nfa::are_equivalent(aut, result));
	}
	SECTION("merges bisimilar states with different successor IDs") {
		Nfa aut;
		aut.initial = {0, 1};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(1, 'a', 1);
		aut.final = {0, 1};
		const Nfa result{nfa::internal::reduce_bisimulation(aut)};
		CHECK(result.num_of_states() == 1);
		CHECK(nfa::are_equivalent(aut, result));
	}
	SECTION("keeps the language, without the simulation quotient's transition pruning") {
		// 2 and 3 are not bisimilar, but every word of 2 is a word of 3: reduce() can drop the target 2.
		Nfa aut;
		aut.initial.insert(0);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(0, 'a', 3);
		aut.delta.add(2, 'b', 4);
		aut.delta.add(3, 'b', 4);
		aut.delta.add(3, 'c', 4);
		aut.final.insert(4);
		const Nfa result{nfa::internal::reduce_bisimulation(aut)};
		CHECK(nfa::are_equivalent(aut, result));
		CHECK(result.num_of_states() == reduce(aut).num_of_states());
		CHECK(result.delta.num_of_transitions() >= reduce(aut).delta.num_of_transitions());
	}
}

TEST_CASE("mata::nfa::algorithms::minimize_hopcroft()") {
	SECTION("empty automaton") {
		Nfa aut;
		Nfa result = minimize_hopcroft(aut);
		CHECK(result.is_lang_empty());
	}

	SECTION("one state") {
		Nfa aut(1);
		aut.initial.insert(0);
		aut.final.insert(0);
		Nfa result = minimize_hopcroft(aut);
		CHECK(result.delta.num_of_transitions() == 0);
		CHECK(result.num_of_states() == 1);
		CHECK(result.initial.size() == 1);
		CHECK(result.final.size() == 1);
		CHECK(result.initial == result.final);
	}

	SECTION("one trans") {
		Nfa aut(2);
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.delta.add(0, 'a', 1);
		Nfa result = minimize_hopcroft(aut);
		CHECK(result.delta.num_of_transitions() == 1);
		CHECK(result.num_of_states() == 2);
		CHECK(result.initial.size() == 1);
		CHECK(result.final.size() == 1);
		CHECK(result.initial != result.final);
		CHECK(are_equivalent(aut, result));
	}

	SECTION("line") {
		Nfa aut(3);
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 2);
		aut.delta.add(2, 'a', 3);
		Nfa result = minimize_hopcroft(aut);
		CHECK(result.delta.num_of_transitions() == 3);
		CHECK(result.num_of_states() == 4);
		CHECK(result.initial.size() == 1);
		CHECK(result.final.size() == 1);
		CHECK(result.initial != result.final);
		CHECK(are_equivalent(aut, result));
	}

	SECTION("loop") {
		Nfa aut;
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.delta.add(0, 1, 2);
		aut.delta.add(1, 0, 1);
		aut.delta.add(1, 1, 1);
		aut.delta.add(2, 1, 1);

		Nfa aut_brz = minimize_brzozowski(aut);
		Nfa aut_hop = minimize_hopcroft(aut);
		CHECK(are_equivalent(aut_brz, aut_hop));
		CHECK(aut_brz.num_of_states() == aut_hop.num_of_states());
		CHECK(aut_brz.delta.num_of_transitions() == aut_hop.delta.num_of_transitions());
		CHECK(aut_brz.initial.size() == aut_hop.initial.size());
		CHECK(aut_brz.final.size() == aut_hop.final.size());
	}

	SECTION("difficult") {
		Nfa aut;
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.final.insert(6);
		aut.delta.add(0, 0, 1);
		aut.delta.add(1, 0, 2);
		aut.delta.add(2, 0, 4);
		aut.delta.add(4, 1, 5);
		aut.delta.add(4, 0, 3);
		aut.delta.add(5, 0, 6);
		aut.delta.add(3, 0, 1);

		Nfa aut_brz = minimize_brzozowski(aut);
		Nfa aut_hop = minimize_hopcroft(aut);
		CHECK(are_equivalent(aut_brz, aut_hop));
		CHECK(aut_brz.num_of_states() == aut_hop.num_of_states());
		CHECK(aut_brz.delta.num_of_transitions() == aut_hop.delta.num_of_transitions());
		CHECK(aut_brz.initial.size() == aut_hop.initial.size());
		CHECK(aut_brz.final.size() == aut_hop.final.size());
	}
}

namespace {
/**
 * @brief Is @p dfa a minimal DFA of its language?
 *
 * Fills the table of distinguishable state pairs (Moore): a pair is distinguishable when exactly one of its
 *  states is final, or when some symbol leads to an already distinguishable pair, where a missing transition
 *  counts as a transition to an implicit dead state. A trimmed DFA is minimal when every pair of its states is
 *  distinguishable. This is an oracle independent of the implementation; language equivalence alone would not
 *  show that a result is minimal.
 */
bool is_minimal_dfa(const Nfa& dfa) {
	const size_t num_of_states{dfa.num_of_states()};
	if (num_of_states == 0) { return true; }
	if (!dfa.is_deterministic()) { return false; }
	// An automaton of the empty language is minimal exactly when it has one state: every one of its states is
	//  equivalent to the implicit dead state, so the pairwise test below would reject even the canonical form.
	if (dfa.final.empty()) { return num_of_states == 1; }

	const OrdVector<Symbol> symbols{dfa.delta.get_used_symbols()};
	// 'dead' is an implicit extra state standing for a missing transition.
	const size_t dead{num_of_states};
	const auto successor = [&](const size_t state, const Symbol symbol) -> size_t {
		if (state == dead) { return dead; }
		const StatePost& state_post{dfa.delta[static_cast<State>(state)]};
		const auto symbol_post_it{state_post.find(symbol)};
		if (symbol_post_it == state_post.end() || symbol_post_it->targets.empty()) { return dead; }
		return *symbol_post_it->targets.begin();
	};
	const auto is_final = [&](const size_t state) { return state != dead && dfa.final[static_cast<State>(state)]; };

	const size_t size{num_of_states + 1};
	std::vector distinguishable(size, std::vector<bool>(size, false));
	for (size_t lhs{0}; lhs < size; ++lhs) {
		for (size_t rhs{lhs + 1}; rhs < size; ++rhs) {
			if (is_final(lhs) != is_final(rhs)) { distinguishable[lhs][rhs] = true; }
		}
	}
	for (bool changed{true}; changed;) {
		changed = false;
		for (size_t lhs{0}; lhs < size; ++lhs) {
			for (size_t rhs{lhs + 1}; rhs < size; ++rhs) {
				if (distinguishable[lhs][rhs]) { continue; }
				for (const Symbol symbol : symbols) {
					const size_t lhs_succ{successor(lhs, symbol)};
					const size_t rhs_succ{successor(rhs, symbol)};
					if (lhs_succ == rhs_succ) { continue; }
					if (distinguishable[std::min(lhs_succ, rhs_succ)][std::max(lhs_succ, rhs_succ)]) {
						distinguishable[lhs][rhs] = true;
						changed = true;
						break;
					}
				}
			}
		}
	}

	// Every pair of real states must be distinguishable, and no real state may be equivalent to the dead state:
	//  'rhs' runs up to and including 'dead'.
	for (size_t lhs{0}; lhs < num_of_states; ++lhs) {
		for (size_t rhs{lhs + 1}; rhs < size; ++rhs) {
			if (!distinguishable[lhs][rhs]) { return false; }
		}
	}
	return true;
}
} // namespace

TEST_CASE("mata::nfa::minimize() with the default \"auto\" strategy") {
	SECTION("the minimality oracle rejects non-minimal DFAs") {
		// A non-final state with no outgoing transitions is equivalent to the implicit dead state.
		Nfa leftover_dead_state(2);
		leftover_dead_state.initial.insert(0);
		leftover_dead_state.final.insert(0);
		leftover_dead_state.delta.add(0, 'a', 1);
		CHECK(!is_minimal_dfa(leftover_dead_state));
		CHECK(minimize(leftover_dead_state).num_of_states() == 1);

		// States 1 and 2 are equivalent.
		Nfa equivalent_states(3);
		equivalent_states.initial.insert(0);
		equivalent_states.final.insert(1);
		equivalent_states.final.insert(2);
		equivalent_states.delta.add(0, 'a', 1);
		equivalent_states.delta.add(0, 'b', 2);
		CHECK(!is_minimal_dfa(equivalent_states));
		CHECK(is_minimal_dfa(minimize(equivalent_states)));
	}

	SECTION("the default no longer determinizes twice") {
		// A trimmed, complete DFA: Brzozowski reverts and determinizes it twice, which is exponential in the
		//  worst case, while "auto" sends it straight to Hopcroft.
		Nfa dfa(4);
		dfa.initial.insert(0);
		dfa.final.insert(3);
		for (State state{0}; state < 4; ++state) {
			dfa.delta.add(state, 'a', (state + 1) % 4);
			dfa.delta.add(state, 'b', state);
		}
		const Nfa minimized{minimize(dfa)};
		CHECK(are_equivalent(dfa, minimized));
		CHECK(is_minimal_dfa(minimized));
		CHECK(minimized.num_of_states() == 4);
	}

	SECTION("a nondeterministic input is determinized first") {
		Nfa nfa(3);
		nfa.initial.insert(0);
		nfa.final.insert(2);
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		nfa.delta.add(1, 'a', 2);
		const Nfa minimized{minimize(nfa)};
		CHECK(are_equivalent(nfa, minimized));
		CHECK(minimized.is_deterministic());
		CHECK(is_minimal_dfa(minimized));
	}

	SECTION("an empty language becomes one non-final initial state") {
		Nfa empty_language(5);
		empty_language.initial.insert(0);
		empty_language.delta.add(0, 'a', 1);
		empty_language.delta.add(1, 'a', 2);
		const Nfa minimized{minimize(empty_language)};
		CHECK(minimized.is_lang_empty());
		CHECK(minimized.num_of_states() == 1);
		CHECK(minimized.initial.size() == 1);
		CHECK(minimized.final.empty());
		CHECK(minimized.delta.num_of_transitions() == 0);

		Nfa no_states;
		CHECK(minimize(no_states).is_lang_empty());
	}

	SECTION("the explicit algorithms are still reachable and agree") {
		Nfa nfa(3);
		nfa.initial.insert(0);
		nfa.final.insert(2);
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(1, 'b', 2);
		nfa.delta.add(0, 'a', 2);
		const Nfa automatic{minimize(nfa, {{"algorithm", "auto"}})};
		const Nfa brzozowski{minimize(nfa, {{"algorithm", "brzozowski"}})};
		CHECK(are_equivalent(automatic, brzozowski));
		CHECK(automatic.num_of_states() == brzozowski.num_of_states());
		CHECK_THROWS_WITH(minimize(nfa, {{"algorithm", "moore"}}), Catch::Matchers::ContainsSubstring("unknown value"));
	}

	SECTION("auto agrees with Brzozowski on random automata") {
		std::mt19937 gen{7};
		std::uniform_int_distribution<size_t> state_dist{0, 4};
		for (size_t iteration{0}; iteration < 40; ++iteration) {
			Nfa nfa(5);
			nfa.initial.insert(0);
			for (State state{0}; state < 5; ++state) {
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}}) {
					nfa.delta.add(state, symbol, static_cast<State>(state_dist(gen)));
				}
				if (gen() % 3 == 0) { nfa.final.insert(state); }
			}
			INFO("iteration " << iteration);
			const Nfa automatic{minimize(nfa)};
			CHECK(are_equivalent(nfa, automatic));
			CHECK(is_minimal_dfa(automatic));
			CHECK(automatic.num_of_states() == minimize(nfa, {{"algorithm", "brzozowski"}}).num_of_states());
		}
	}

	SECTION("auto agrees with Brzozowski on random nondeterministic automata") {
		// Several initial states, several targets per symbol, and missing transitions, so that "auto" takes the
		//  determinize branch before trimming and Hopcroft.
		std::mt19937 gen{11};
		std::uniform_int_distribution<State> state_dist{0, 5};
		std::uniform_int_distribution<size_t> num_of_targets_dist{0, 2};
		size_t num_of_nondeterministic{0};
		for (size_t iteration{0}; iteration < 40; ++iteration) {
			Nfa nfa(6);
			for (State state{0}; state < 6; ++state) {
				if (gen() % 3 == 0) { nfa.initial.insert(state); }
				if (gen() % 3 == 0) { nfa.final.insert(state); }
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}}) {
					for (size_t target_idx{num_of_targets_dist(gen)}; target_idx > 0; --target_idx) {
						nfa.delta.add(state, symbol, state_dist(gen));
					}
				}
			}
			if (!nfa.is_deterministic()) { ++num_of_nondeterministic; }
			INFO("iteration " << iteration);
			const Nfa automatic{minimize(nfa)};
			CHECK(are_equivalent(nfa, automatic));
			CHECK(is_minimal_dfa(automatic));
			if (nfa.is_lang_empty()) {
				CHECK(automatic.num_of_states() == 1);
			} else {
				CHECK(automatic.num_of_states() == minimize(nfa, {{"algorithm", "brzozowski"}}).num_of_states());
			}
		}
		CHECK(num_of_nondeterministic > 30);
	}

	SECTION("\"hopcroft_nondet\" normalizes its input - issue #734") {
		// `minimize_hopcroft()` keeps one target per symbol post, so the old dispatcher could return a different
		//  language on a nondeterministic input, and a nonminimal result on an untrimmed DFA. The explicit lean path
		//  now rejects the former; the nondeterministic wrapper normalizes both.
		Nfa nfa{3, {0}, {2}};
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		nfa.delta.add(1, 'b', 2);
		CHECK_THROWS_AS(minimize(nfa, {{"algorithm", "hopcroft"}}), std::invalid_argument);
		const Nfa minimized{algorithms::minimize_hopcroft_nondet(nfa)};
		CHECK(are_equivalent(minimized, minimize(nfa, {{"algorithm", "hopcroft_nondet"}})));
		CHECK(are_equivalent(minimized, nfa));
		CHECK(minimized.is_in_lang(Word{'a'}));
		CHECK(minimized.is_in_lang(Word{'a', 'b'}));
		CHECK(is_minimal_dfa(minimized));

		Nfa untrimmed{3, {0}, {1}};
		untrimmed.delta.add(0, 'a', 1);
		untrimmed.delta.add(0, 'b', 2);
		untrimmed.delta.add(2, 'a', 2); // State 2 is useless.
		const Nfa from_untrimmed{minimize(untrimmed, {{"algorithm", "hopcroft_nondet"}})};
		CHECK(are_equivalent(from_untrimmed, untrimmed));
		CHECK(from_untrimmed.num_of_states() == minimize(untrimmed, {{"algorithm", "brzozowski"}}).num_of_states());

		Nfa two_initials{3, {0, 1}, {2}};
		two_initials.delta.add(0, 'a', 2);
		two_initials.delta.add(1, 'b', 2); // A different word: dropping either initial branch must be caught.
		CHECK(are_equivalent(minimize(two_initials, {{"algorithm", "hopcroft_nondet"}}), two_initials));

		const Nfa empty{minimize(Nfa{}, {{"algorithm", "hopcroft_nondet"}})};
		// The canonical empty-language DFA: one initial state, no final states, no transitions.
		CHECK(empty.is_lang_empty());
		CHECK(empty.num_of_states() == 1);
		CHECK(empty.initial.size() == 1);
		CHECK(empty.initial.contains(0));
		CHECK(empty.final.empty());
		CHECK(empty.delta.empty());
		CHECK(empty.is_minimal());

		// The canonical result also keeps the attached alphabet, so make_complete() still sees the symbols.
		Nfa letterless{1, {0}, {}};
		auto alphabet{std::make_shared<OnTheFlyAlphabet>()};
		alphabet->add_new_symbol("a", 'a');
		letterless.alphabet = alphabet;
		const Nfa minimized_letterless{minimize(letterless, {{"algorithm", "hopcroft_nondet"}})};
		CHECK(minimized_letterless.is_lang_empty());
		REQUIRE(minimized_letterless.alphabet != nullptr);
		CHECK(minimized_letterless.alphabet->get_alphabet_symbols() == OrdVector<Symbol>{'a'});
	}

	SECTION("the Hopcroft core rejects a nondeterministic input - issue #734") {
		Nfa nfa{3, {0}, {2}};
		nfa.delta.add(0, 'a', 1);
		nfa.delta.add(0, 'a', 2);
		CHECK_THROWS_AS(algorithms::minimize_hopcroft(nfa), std::invalid_argument);

		// Without transitions, the core used to return a copy of the input before checking determinism, so an
		//  automaton with several initial states was handed back as "minimal" without an error.
		CHECK_THROWS_AS(algorithms::minimize_hopcroft(Nfa{2, {0, 1}, {0, 1}}), std::invalid_argument);
	}
}

TEST_CASE("mata::nfa::collapse_by_length()") {
	SECTION("the abstraction over-approximates and reaches the minimal DFA once stable") {
		const Nfa aut{builder::create_from_regex("(a|b)*a(a|b)(a|b)")};
		const Nfa minimal{minimize(aut)};
		for (size_t length{0}; length <= 5; ++length) {
			const Nfa abstraction{collapse_by_length(aut, length)};
			CHECK(is_included(aut, abstraction));
			CHECK(abstraction.num_of_states() <= minimal.num_of_states());
		}
		CHECK(are_equivalent(collapse_by_length(aut, 5), aut));
		CHECK(collapse_by_length(aut, 5).num_of_states() == minimal.num_of_states());
	}

	SECTION("states with equal short languages merge, losing the long distinction") {
		// a^4 has five states with pairwise different languages; up to length 1 only "accepts the empty word" and
		//  "accepts a" are told apart, so the first three states merge into a loop.
		const Nfa aut{builder::create_from_regex("aaaa")};
		const Nfa abstraction{collapse_by_length(aut, 1)};
		CHECK(abstraction.num_of_states() == 3);
		CHECK(abstraction.is_in_lang(Run{{'a', 'a', 'a', 'a'}, {}}));
		CHECK(abstraction.is_in_lang(Run{{'a', 'a'}, {}}));
		CHECK(!abstraction.is_in_lang(Run{{'a'}, {}}));
		CHECK(!abstraction.is_in_lang(Run{{}, {}}));
		CHECK(collapse_by_length(aut, 0).num_of_states() == 2);
	}

	SECTION("a missing transition and one to a state without short words are the same") {
		// After 'b' only the long word "aaa" remains, which length 1 cannot see: the 'b' branch must merge with
		//  the dead end, not stay apart because one transition exists and the other does not.
		const Nfa aut{builder::create_from_regex("ab|baaa")};
		const Nfa abstraction{collapse_by_length(aut, 1)};
		CHECK(is_included(aut, abstraction));
		CHECK(abstraction.is_in_lang(Run{{'a', 'b'}, {}}));
	}

	SECTION("traces treat every state as final") {
		const Nfa aut{builder::create_from_regex("ab*c")};
		const Nfa traces{collapse_by_length(aut, 2, {{"languages", "traces"}})};
		CHECK(traces.is_in_lang(Run{{'a'}, {}}));
		CHECK(traces.is_in_lang(Run{{'a', 'b'}, {}}));
		CHECK(!traces.is_in_lang(Run{{'c'}, {}}));
	}

	SECTION("backward compares prefixes") {
		const Nfa aut{builder::create_from_regex("aaaab")};
		const Nfa backward{collapse_by_length(aut, 1, {{"direction", "backward"}})};
		CHECK(is_included(aut, backward));
		CHECK(backward.is_in_lang(Run{{'a', 'a', 'b'}, {}}));
		CHECK(!backward.is_in_lang(Run{{'a'}, {}}));
		CHECK(are_equivalent(collapse_by_length(aut, 6, {{"direction", "backward"}}), aut));
	}

	SECTION("every result keeps the alphabet of the input") {
		const auto alphabet{std::make_shared<OnTheFlyAlphabet>()};
		alphabet->add_new_symbol("a", 'a');
		alphabet->add_new_symbol("b", 'b');
		Nfa aut{builder::create_from_regex("aaab")};
		aut.alphabet = alphabet;
		CHECK(collapse_by_length(aut, 1).alphabet == alphabet);
		CHECK(collapse_by_length(aut, 1, {{"direction", "backward"}}).alphabet == alphabet);
		Nfa empty{2, {0}, {1}};
		empty.alphabet = alphabet;
		CHECK(collapse_by_length(empty, 1).alphabet == alphabet);
	}

	SECTION("the empty language and invalid parameters") {
		const Nfa empty{collapse_by_length(Nfa{2, {0}, {1}}, 3)};
		CHECK(empty.num_of_states() == 1);
		CHECK(empty.final.empty());
		CHECK_THROWS_AS(collapse_by_length(empty, 1, {{"languages", "prefixes"}}), std::invalid_argument);
		CHECK_THROWS_AS(collapse_by_length(empty, 1, {{"direction", "both"}}), std::invalid_argument);
	}
}

TEST_CASE("mata::nfa::collapse_by_predicates()") {
	SECTION("nondeterministic input is over-approximated and stays disjoint from a bad-language predicate") {
		// Every accepted word has 'a' in the penultimate position; the bad language requires 'b' there.
		const Nfa aut{builder::create_from_regex("(a|b)*a(a|b)")};
		const Nfa bad{builder::create_from_regex("(a|b)*b(a|b)")};
		REQUIRE(intersection(aut, bad).is_lang_empty());
		const Nfa languages{collapse_by_predicates(aut, {bad}, {{"granularity", "languages"}})};
		CHECK(is_included(aut, languages));
		const Nfa states{collapse_by_predicates(aut, {bad})};
		CHECK(is_included(aut, states));
		CHECK(intersection(states, bad).is_lang_empty());
	}

	SECTION("predicate-state fingerprints are finer than whole-language fingerprints") {
		const Nfa aut{builder::create_from_regex("ab")};
		const Nfa predicate{builder::create_from_regex("ab")};
		const Nfa states{collapse_by_predicates(aut, {predicate})};
		const Nfa languages{collapse_by_predicates(aut, {predicate}, {{"granularity", "languages"}})};
		CHECK(are_equivalent(states, aut));
		CHECK(is_included(aut, languages));
		CHECK(!languages.is_in_lang(Run{{}, {}}));
		CHECK(languages.is_in_lang(Run{{'a'}, {}}));
		CHECK(languages.is_in_lang(Run{{'a', 'b', 'b'}, {}}));
		CHECK(!states.is_in_lang(Run{{'a'}, {}}));
		CHECK(!states.is_in_lang(Run{{'a', 'b', 'b'}, {}}));
	}

	SECTION("backward mode compares prefixes of both subject and predicates") {
		const Nfa aut{builder::create_from_regex("ba")};
		const Nfa predicate{builder::create_from_regex("ba")};
		const ParameterMap backward_states{{"direction", "backward"}};
		const ParameterMap backward_languages{{"granularity", "languages"}, {"direction", "backward"}};
		const Nfa states{collapse_by_predicates(aut, {predicate}, backward_states)};
		const Nfa languages{collapse_by_predicates(aut, {predicate}, backward_languages)};
		CHECK(are_equivalent(states, aut));
		CHECK(is_included(aut, languages));
		CHECK(languages.is_in_lang(Run{{'a'}, {}}));
		CHECK(languages.is_in_lang(Run{{'b', 'b', 'a'}, {}}));
		CHECK(!languages.is_in_lang(Run{{'b'}, {}}));
		CHECK(!states.is_in_lang(Run{{'a'}, {}}));
	}

	SECTION("a borrowed predicate span computes the same abstraction") {
		const Nfa aut{builder::create_from_regex("ab")};
		const Nfa predicate{builder::create_from_regex("ab")};
		const Nfa* predicates[]{&predicate};
		const Nfa abstraction{collapse_by_predicates(aut, std::span<const Nfa* const>{predicates})};
		CHECK(are_equivalent(abstraction, aut));
		const Nfa* null_predicate[]{nullptr};
		CHECK_THROWS_AS(
			collapse_by_predicates(aut, std::span<const Nfa* const>{null_predicate}), std::invalid_argument
		);
	}

	SECTION("EPSILON is synchronized as an ordinary symbol") {
		Nfa aut{2, {0}, {1}};
		aut.delta.add(0, EPSILON, 1);
		const Nfa abstraction{collapse_by_predicates(aut, {aut})};
		CHECK(algorithms::are_equivalent_epsilon_as_symbol(abstraction, aut));
		CHECK(abstraction.is_in_lang(Run{{EPSILON}, {}}));
		CHECK(!abstraction.is_in_lang(Run{{EPSILON, EPSILON}, {}}));
		CHECK(!abstraction.is_in_lang(Run{{}, {}}));
	}

	SECTION("empty languages and predicate lists are supported") {
		const Nfa empty{collapse_by_predicates(Nfa{2, {0}, {1}}, {Nfa{}})};
		CHECK(empty.num_of_states() == 1);
		CHECK(empty.initial.size() == 1);
		CHECK(empty.initial.contains(0));
		CHECK(empty.final.empty());
		CHECK(empty.delta.empty());

		const Nfa empty_word{1, {0}, {0}};
		CHECK(are_equivalent(collapse_by_predicates(empty_word, {}), empty_word));
		CHECK(are_equivalent(collapse_by_predicates(empty_word, {Nfa{}}), empty_word));
	}

	SECTION("every result keeps the alphabet of the input") {
		const auto alphabet{std::make_shared<OnTheFlyAlphabet>()};
		alphabet->add_new_symbol("a", 'a');
		alphabet->add_new_symbol("b", 'b');
		Nfa aut{builder::create_from_regex("ab")};
		aut.alphabet = alphabet;
		const Nfa predicate{builder::create_from_regex("ab")};
		CHECK(collapse_by_predicates(aut, {predicate}).alphabet == alphabet);
		CHECK(collapse_by_predicates(aut, {predicate}, {{"direction", "backward"}}).alphabet == alphabet);
		Nfa no_language{2, {0}, {1}};
		no_language.alphabet = alphabet;
		CHECK(collapse_by_predicates(no_language, {}).alphabet == alphabet);
	}

	SECTION("invalid parameters are rejected") {
		const Nfa aut{builder::create_from_regex("a")};
		CHECK_THROWS_AS(collapse_by_predicates(aut, {}, {{"granularity", "transitions"}}), std::invalid_argument);
		CHECK_THROWS_AS(collapse_by_predicates(aut, {}, {{"direction", "both"}}), std::invalid_argument);
	}
}

TEST_CASE("mata::nfa::Nfa::is_minimal()") {
	SECTION("fixed automata") {
		Nfa minimal(2);
		minimal.initial.insert(0);
		minimal.final.insert(1);
		minimal.delta.add(0, 'a', 1);
		minimal.delta.add(1, 'a', 0);
		CHECK(minimal.is_minimal());

		Nfa nondeterministic{minimal};
		nondeterministic.delta.add(0, 'a', 0);
		CHECK(!nondeterministic.is_minimal());

		Nfa unreachable{minimal};
		unreachable.add_state(2);
		unreachable.final.insert(2);
		CHECK(!unreachable.is_minimal());

		Nfa with_sink{minimal};
		with_sink.add_state(2);
		with_sink.delta.add(0, 'b', 2);
		with_sink.delta.add(1, 'b', 2);
		with_sink.delta.add(2, 'a', 2);
		with_sink.delta.add(2, 'b', 2);
		CHECK(!with_sink.is_minimal());

		Nfa equivalent_states(3);
		equivalent_states.initial.insert(0);
		equivalent_states.final.insert(1);
		equivalent_states.final.insert(2);
		equivalent_states.delta.add(0, 'a', 1);
		equivalent_states.delta.add(0, 'b', 2);
		CHECK(!equivalent_states.is_minimal());
	}

	SECTION("the empty language and trivial automata") {
		CHECK(!Nfa{}.is_minimal());

		Nfa empty_language(1);
		empty_language.initial.insert(0);
		CHECK(empty_language.is_minimal());
		empty_language.delta.add(0, 'a', 0);
		CHECK(!empty_language.is_minimal());

		Nfa epsilon_only(1);
		epsilon_only.initial.insert(0);
		epsilon_only.final.insert(0);
		CHECK(epsilon_only.is_minimal());
	}

	SECTION("agrees with the table-filling oracle") {
		std::mt19937 gen{13};
		std::uniform_int_distribution<State> state_dist{0, 5};
		std::uniform_int_distribution<size_t> num_of_targets_dist{0, 2};
		size_t num_of_minimal{0};
		size_t num_of_non_minimal{0};
		for (size_t iteration{0}; iteration < 60; ++iteration) {
			Nfa nfa(6);
			for (State state{0}; state < 6; ++state) {
				if (gen() % 4 == 0) { nfa.initial.insert(state); }
				if (gen() % 3 == 0) { nfa.final.insert(state); }
				for (const Symbol symbol : {Symbol{'a'}, Symbol{'b'}}) {
					for (size_t target_idx{num_of_targets_dist(gen)}; target_idx > 0; --target_idx) {
						nfa.delta.add(state, symbol, state_dist(gen));
					}
				}
			}
			INFO("iteration " << iteration);
			// A trimmed determinization is usually not minimal; its minimization always is.
			Nfa trimmed_dfa{determinize(nfa)};
			trimmed_dfa.trim();
			if (trimmed_dfa.num_of_states() > 0) {
				CHECK(trimmed_dfa.is_minimal() == is_minimal_dfa(trimmed_dfa));
				++(trimmed_dfa.is_minimal() ? num_of_minimal : num_of_non_minimal);
			}
			CHECK(minimize(nfa).is_minimal());
		}
		CHECK(num_of_minimal > 5);
		CHECK(num_of_non_minimal > 5);
	}
}

TEST_CASE("mata::nfa::reduce_size_by_residual()") {
	Nfa aut;
	ParameterMap params_after, params_with;
	params_after["algorithm"] = "residual";
	params_with["algorithm"] = "residual";

	SECTION("empty automaton") {
		params_after["type"] = "after";
		params_after["direction"] = "forward";
		params_with["type"] = "with";
		params_with["direction"] = "forward";

		Nfa result_after = reduce(aut, nullptr, params_after);
		Nfa result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.delta.empty());
		REQUIRE(result_after.initial.empty());
		REQUIRE(result_after.final.empty());
		REQUIRE(result_after.is_identical(result_with));
		REQUIRE(are_equivalent(aut, result_after));
	}

	SECTION("simple automaton") {
		params_after["type"] = "after";
		params_after["direction"] = "forward";
		params_with["type"] = "with";
		params_with["direction"] = "forward";
		aut.add_state(2);
		aut.initial.insert(1);

		aut.final.insert(2);
		Nfa result_after = reduce(aut, nullptr, params_after);
		Nfa result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.num_of_states() == 0);
		REQUIRE(result_after.initial.empty());
		REQUIRE(result_after.final.empty());
		REQUIRE(result_after.delta.empty());
		REQUIRE(result_after.is_identical(result_with));
		REQUIRE(are_equivalent(aut, result_after));

		aut.delta.add(1, 'a', 2);
		result_after = reduce(aut, nullptr, params_after);
		result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.num_of_states() == 2);
		REQUIRE(result_after.initial[0]);
		REQUIRE(result_after.final[1]);
		REQUIRE(result_after.delta.contains(0, 'a', 1));
		REQUIRE(result_after.is_identical(result_with));
		REQUIRE(are_equivalent(aut, result_after));
	}

	SECTION("medium automaton") {
		params_after["type"] = "after";
		params_after["direction"] = "forward";
		params_with["type"] = "with";
		params_with["direction"] = "forward";
		aut.add_state(4);

		aut.initial = {1};
		aut.final = {2, 3};
		aut.delta.add(1, 'b', 4);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(4, 'a', 2);
		aut.delta.add(4, 'a', 3);
		aut.delta.add(3, 'a', 2);
		aut.delta.add(3, 'a', 3);
		aut.delta.add(2, 'a', 1);

		Nfa result_after = reduce(aut, nullptr, params_after);
		Nfa result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.num_of_states() == 4);
		REQUIRE(result_after.initial[0]);
		REQUIRE(result_after.delta.contains(0, 'a', 1));
		REQUIRE(result_after.delta.contains(0, 'b', 2));
		REQUIRE(result_after.delta.contains(1, 'a', 3));
		REQUIRE(!result_after.delta.contains(1, 'b', 3));
		REQUIRE(result_after.delta.contains(2, 'a', 3));
		REQUIRE(!result_after.delta.contains(2, 'a', 2));
		REQUIRE(result_after.delta.contains(3, 'a', 3));
		REQUIRE(result_after.delta.contains(3, 'a', 0));
		REQUIRE(!result_after.delta.contains(3, 'b', 2));
		REQUIRE(result_after.final[1]);
		REQUIRE(result_after.final[3]);
		REQUIRE(result_after.is_identical(result_with));
	}

	SECTION("big automaton") {
		params_after["type"] = "after";
		params_after["direction"] = "forward";
		params_with["type"] = "with";
		params_with["direction"] = "forward";
		aut.add_state(7);

		aut.initial = {0};
		aut.final = {0, 1, 2, 4, 5, 6};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(0, 'c', 1);
		aut.delta.add(0, 'd', 2);

		aut.delta.add(1, 'a', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(1, 'c', 1);
		aut.delta.add(1, 'd', 1);

		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 1);
		aut.delta.add(2, 'c', 4);
		aut.delta.add(2, 'd', 1);

		aut.delta.add(3, 'a', 1);
		aut.delta.add(3, 'b', 1);
		aut.delta.add(3, 'c', 1);
		aut.delta.add(3, 'd', 1);

		aut.delta.add(4, 'a', 1);
		aut.delta.add(4, 'b', 1);
		aut.delta.add(4, 'c', 1);
		aut.delta.add(4, 'd', 5);

		aut.delta.add(5, 'a', 3);
		aut.delta.add(5, 'b', 1);
		aut.delta.add(5, 'c', 1);
		aut.delta.add(5, 'd', 6);

		aut.delta.add(6, 'a', 3);
		aut.delta.add(6, 'b', 1);
		aut.delta.add(6, 'c', 1);
		aut.delta.add(6, 'd', 1);

		Nfa result_after = reduce(aut, nullptr, params_after);
		Nfa result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.num_of_states() == 5);
		REQUIRE(result_after.initial[0]);
		REQUIRE(result_after.delta.contains(0, 'd', 1));
		REQUIRE(!result_after.delta.contains(0, 'd', 0));
		REQUIRE(!result_after.delta.contains(0, 'd', 2));
		REQUIRE(result_after.delta.contains(0, 'a', 0));
		REQUIRE(result_after.delta.contains(0, 'a', 1));
		REQUIRE(result_after.delta.contains(0, 'b', 0));
		REQUIRE(result_after.delta.contains(0, 'b', 1));
		REQUIRE(result_after.delta.contains(0, 'c', 0));
		REQUIRE(result_after.delta.contains(0, 'c', 1));

		REQUIRE(result_after.delta.contains(1, 'a', 2));
		REQUIRE(!result_after.delta.contains(1, 'a', 3));
		REQUIRE(result_after.delta.contains(1, 'b', 0));
		REQUIRE(result_after.delta.contains(1, 'b', 1));
		REQUIRE(result_after.delta.contains(1, 'c', 3));
		REQUIRE(!result_after.delta.contains(1, 'c', 2));
		REQUIRE(result_after.delta.contains(1, 'd', 0));
		REQUIRE(result_after.delta.contains(1, 'd', 1));

		REQUIRE(result_after.delta.contains(2, 'a', 0));
		REQUIRE(result_after.delta.contains(2, 'a', 1));
		REQUIRE(result_after.delta.contains(2, 'b', 0));
		REQUIRE(result_after.delta.contains(2, 'b', 1));
		REQUIRE(result_after.delta.contains(2, 'c', 0));
		REQUIRE(result_after.delta.contains(2, 'c', 1));
		REQUIRE(result_after.delta.contains(2, 'd', 0));
		REQUIRE(result_after.delta.contains(2, 'd', 1));

		REQUIRE(result_after.delta.contains(3, 'a', 0));
		REQUIRE(result_after.delta.contains(3, 'a', 1));
		REQUIRE(result_after.delta.contains(3, 'b', 0));
		REQUIRE(result_after.delta.contains(3, 'b', 1));
		REQUIRE(result_after.delta.contains(3, 'c', 0));
		REQUIRE(result_after.delta.contains(3, 'c', 1));
		REQUIRE(result_after.delta.contains(3, 'd', 4));
		REQUIRE(!result_after.delta.contains(3, 'd', 2));
		REQUIRE(!result_after.delta.contains(3, 'd', 3));

		REQUIRE(result_after.delta.contains(4, 'a', 2));
		REQUIRE(result_after.delta.contains(4, 'b', 0));
		REQUIRE(result_after.delta.contains(4, 'b', 1));
		REQUIRE(result_after.delta.contains(4, 'c', 0));
		REQUIRE(result_after.delta.contains(4, 'c', 1));
		REQUIRE(result_after.delta.contains(4, 'd', 1));
		REQUIRE(result_after.delta.contains(4, 'd', 4));
		REQUIRE(!result_after.delta.contains(4, 'd', 0));
		REQUIRE(!result_after.delta.contains(4, 'd', 3));
		REQUIRE(result_after.final[0]);
		REQUIRE(result_after.final[1]);
		REQUIRE(result_after.final[3]);
		REQUIRE(result_after.final[4]);
		REQUIRE(are_equivalent(result_after, result_with));
		REQUIRE(are_equivalent(aut, result_after));
	}

	SECTION("backward residual big automaton") {
		params_after["type"] = "after";
		params_after["direction"] = "backward";
		params_with["type"] = "with";
		params_with["direction"] = "backward";

		aut.add_state(7);

		aut.initial = {0};
		aut.final = {0, 1, 2, 4, 5, 6};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(0, 'c', 1);
		aut.delta.add(0, 'd', 2);

		aut.delta.add(1, 'a', 1);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(1, 'c', 1);
		aut.delta.add(1, 'd', 1);

		aut.delta.add(2, 'a', 3);
		aut.delta.add(2, 'b', 1);
		aut.delta.add(2, 'c', 4);
		aut.delta.add(2, 'd', 1);

		aut.delta.add(3, 'a', 1);
		aut.delta.add(3, 'b', 1);
		aut.delta.add(3, 'c', 1);
		aut.delta.add(3, 'd', 1);

		aut.delta.add(4, 'a', 1);
		aut.delta.add(4, 'b', 1);
		aut.delta.add(4, 'c', 1);
		aut.delta.add(4, 'd', 5);

		aut.delta.add(5, 'a', 3);
		aut.delta.add(5, 'b', 1);
		aut.delta.add(5, 'c', 1);
		aut.delta.add(5, 'd', 6);

		aut.delta.add(6, 'a', 3);
		aut.delta.add(6, 'b', 1);
		aut.delta.add(6, 'c', 1);
		aut.delta.add(6, 'd', 1);

		Nfa result_after = reduce(aut, nullptr, params_after);
		Nfa result_with = reduce(aut, nullptr, params_with);

		REQUIRE(result_after.num_of_states() == 6);
		REQUIRE(result_after.initial[0]);
		REQUIRE(result_after.initial[1]);
		REQUIRE(result_after.initial[3]);
		REQUIRE(result_after.initial[4]);

		REQUIRE(!result_after.delta.contains(0, 'a', 0));
		REQUIRE(!result_after.delta.contains(0, 'c', 2));

		REQUIRE(result_after.delta.contains(1, 'a', 0));
		REQUIRE(!result_after.delta.contains(1, 'd', 2));
		REQUIRE(!result_after.delta.contains(1, 'd', 3));

		REQUIRE(result_after.delta.contains(2, 'd', 1));
		REQUIRE(!result_after.delta.contains(2, 'c', 4));

		REQUIRE(result_after.delta.contains(3, 'c', 2));
		REQUIRE(result_after.delta.contains(3, 'c', 4));

		REQUIRE(result_after.delta.contains(4, 'd', 2));
		REQUIRE(!result_after.delta.contains(4, 'd', 3));

		REQUIRE(result_after.delta.contains(5, 'd', 3));

		REQUIRE(result_after.final[0]);

		REQUIRE(are_equivalent(result_after, result_with));
		REQUIRE(are_equivalent(aut, result_after));
	}

	SECTION("error checking") {
		CHECK_THROWS_WITH(
			reduce(aut, nullptr, params_after),
			Catch::Matchers::ContainsSubstring("requires setting the \"type\" key in the \"params\" argument;")
		);

		params_after["type"] = "bad_type";
		CHECK_THROWS_WITH(
			reduce(aut, nullptr, params_after),
			Catch::Matchers::ContainsSubstring("requires setting the \"direction\" key in the \"params\" argument;")
		);

		params_after["direction"] = "unknown_direction";
		CHECK_THROWS_WITH(
			reduce(aut, nullptr, params_after),
			Catch::Matchers::ContainsSubstring("received an unknown value of the \"direction\" key")
		);

		params_after["direction"] = "forward";
		CHECK_THROWS_WITH(
			reduce(aut, nullptr, params_after),
			Catch::Matchers::ContainsSubstring("received an unknown value of the \"type\" key")
		);

		params_after["type"] = "after";
		CHECK_NOTHROW(reduce(aut, nullptr, params_after));
	}
}

TEST_CASE("mata::nfa::reduce_residual_state_renaming_error_and_ub_fix()") {
	// Issue #767: reduce(aut, &renaming, {"algorithm": "residual", ...}) should throw
	// because residual reduction returns prime residuals, not a mapping of original states.
	// Also verify the invalidated-iterator fix by checking the function doesn't crash.

	Nfa aut{2, {0}, {0}};
	aut.delta.add(0, 1, 1);
	aut.delta.add(1, 0, 0);
	aut.delta.add(1, 0, 1);
	aut.delta.add(1, 1, 1);

	StateRenaming renaming;
	ParameterMap params{{"algorithm", "residual"}, {"type", "after"}, {"direction", "forward"}};

	SECTION("reduce with state_renaming should throw") {
		CHECK_THROWS_WITH(
			reduce(aut, &renaming, params), Catch::Matchers::ContainsSubstring("does not support state_renaming")
		);
	}

	SECTION("reduce without state_renaming works and gives correct result") {
		const Nfa res = reduce(aut, nullptr, params);
		REQUIRE(are_equivalent(aut, res));
		REQUIRE(res.num_of_states() > 0);
	}

	SECTION("all four type/direction combinations work without state_renaming") {
		const auto test_variant = [&](const std::string& type, const std::string& direction) {
			ParameterMap p{{"algorithm", "residual"}, {"type", type}, {"direction", direction}};
			const Nfa res = reduce(aut, nullptr, p);
			REQUIRE(are_equivalent(aut, res));
		};

		test_variant("after", "forward");
		test_variant("after", "backward");
		test_variant("with", "forward");
		test_variant("with", "backward");
	}
}

TEST_CASE("mata::nfa::reduce() with ReductionAlgorithm") {
	Nfa aut{6, {0}, {4, 5}};
	aut.delta.add(0, 'a', 1);
	aut.delta.add(0, 'a', 2);
	aut.delta.add(1, 'b', 3);
	aut.delta.add(2, 'b', 3);
	aut.delta.add(2, 'c', 0);
	aut.delta.add(3, 'a', 4);
	aut.delta.add(3, 'a', 5);
	aut.delta.add(4, 'b', 4);
	aut.delta.add(5, 'b', 5);

	SECTION("simulation") {
		StateRenaming renaming;
		StateRenaming expected_renaming;
		const Nfa reduced{reduce(aut, &renaming, ReductionAlgorithm::Simulation)};
		CHECK(reduced.is_identical(reduce(aut, &expected_renaming, {{"algorithm", "simulation"}})));
		CHECK(renaming == expected_renaming);
		CHECK(reduced.num_of_states() < aut.num_of_states());
		CHECK(are_equivalent(reduced, aut));
	}

	SECTION("backward simulation") {
		// Forward simulation of the reversal merges states 4 and 5, which forward simulation of `aut` keeps apart.
		StateRenaming renaming;
		const Nfa reduced{reduce(aut, &renaming, ReductionAlgorithm::Simulation, ReductionDirection::Backward)};
		const Nfa expected{revert(reduce(revert(aut), nullptr, {{"algorithm", "simulation"}}))};
		CHECK(reduced.is_identical(expected));
		CHECK(are_equivalent(reduced, aut));
		CHECK(renaming.size() == aut.num_of_states());
		for (const auto& [original, reduced_state] : renaming) {
			REQUIRE(original < aut.num_of_states());
			CHECK(reduced_state < reduced.num_of_states());
		}
		CHECK(reduced.is_identical(reduce(aut, nullptr, {{"algorithm", "simulation"}, {"direction", "backward"}})));
		StateRenaming plumbing_renaming;
		Nfa plumbing_reduced;
		plumbing::reduce(
			&plumbing_reduced, aut, &plumbing_renaming, ReductionAlgorithm::Simulation, ReductionDirection::Backward
		);
		CHECK(plumbing_reduced.is_identical(reduced));
		CHECK(plumbing_renaming == renaming);
	}

	SECTION("unknown simulation direction") {
		CHECK_THROWS_WITH(
			reduce(aut, nullptr, {{"algorithm", "simulation"}, {"direction", "sideways"}}),
			Catch::Matchers::ContainsSubstring("received an unknown value of the \"direction\" key")
		);
	}

	SECTION("residual") {
		for (const auto& [algorithm, type] :
			 {std::pair{ReductionAlgorithm::ResidualAfter, "after"},
			  std::pair{ReductionAlgorithm::ResidualWith, "with"}}) {
			for (const auto& [direction, direction_name] :
				 {std::pair{ReductionDirection::Forward, "forward"},
				  std::pair{ReductionDirection::Backward, "backward"}}) {
				const Nfa reduced{reduce(aut, nullptr, algorithm, direction)};
				CHECK(reduced.is_identical(
					reduce(aut, nullptr, {{"algorithm", "residual"}, {"type", type}, {"direction", direction_name}})
				));
				CHECK(are_equivalent(reduced, aut));
				StateRenaming renaming;
				CHECK_THROWS_WITH(
					reduce(aut, &renaming, algorithm, direction),
					Catch::Matchers::ContainsSubstring("does not support state_renaming")
				);
			}
		}
	}
}

TEST_CASE("mata::nfa::union_norename()") {
	Run one{{1}, {}};
	Run zero{{0}, {}};

	Nfa lhs(2);
	lhs.initial.insert(0);
	lhs.delta.add(0, 0, 1);
	lhs.final.insert(1);
	REQUIRE(!lhs.is_in_lang(one));
	REQUIRE(lhs.is_in_lang(zero));

	Nfa rhs(2);
	rhs.initial.insert(0);
	rhs.delta.add(0, 1, 1);
	rhs.final.insert(1);
	REQUIRE(rhs.is_in_lang(one));
	REQUIRE(!rhs.is_in_lang(zero));

	SECTION("failing minimal scenario") {
		Nfa result = union_nondet(lhs, rhs);
		REQUIRE(result.is_in_lang(one));
		REQUIRE(result.is_in_lang(zero));
	}
}

TEST_CASE("mata::nfa::union_inplace") {
	Run one{{1}, {}};
	Run zero{{0}, {}};

	Nfa lhs(2);
	lhs.initial.insert(0);
	lhs.delta.add(0, 0, 1);
	lhs.final.insert(1);
	REQUIRE(!lhs.is_in_lang(one));
	REQUIRE(lhs.is_in_lang(zero));

	Nfa rhs(2);
	rhs.initial.insert(0);
	rhs.delta.add(0, 1, 1);
	rhs.final.insert(1);
	REQUIRE(rhs.is_in_lang(one));
	REQUIRE(!rhs.is_in_lang(zero));

	SECTION("failing minimal scenario") {
		Nfa result = lhs.unite_nondet_with(rhs);
		REQUIRE(result.is_in_lang(one));
		REQUIRE(result.is_in_lang(zero));
	}

	SECTION("same automata") {
		const Nfa lhs_copy{lhs};
		CHECK(are_equivalent(lhs.unite_nondet_with(lhs), lhs_copy));
	}
}

TEST_CASE("mata::nfa::product(OR)") {
	Run one{{1}, {}};
	Run zero{{0}, {}};
	Run two{{2}, {}};
	Run two_three{{2, 3}, {}};

	Nfa lhs(4);
	lhs.initial.insert(0);
	lhs.delta.add(0, 0, 1);
	lhs.delta.add(0, 2, 2);
	lhs.delta.add(2, 3, 3);
	lhs.final.insert(1);
	lhs.final.insert(3);
	REQUIRE(!lhs.is_in_lang(one));
	REQUIRE(lhs.is_in_lang(zero));
	REQUIRE(!lhs.is_in_lang(two));
	REQUIRE(lhs.is_in_lang(two_three));

	Nfa rhs(4);
	rhs.initial.insert(0);
	rhs.delta.add(0, 1, 1);
	rhs.delta.add(0, 2, 2);
	rhs.delta.add(2, 3, 3);
	rhs.final.insert(1);
	rhs.final.insert(2);
	REQUIRE(rhs.is_in_lang(one));
	REQUIRE(!rhs.is_in_lang(zero));
	REQUIRE(rhs.is_in_lang(two));
	REQUIRE(!rhs.is_in_lang(two_three));

	SECTION("Minimal example") {
		Nfa result = mata::nfa::product(lhs, rhs, ProductFinalStateCondition::Or);
		CHECK(!result.is_in_lang(one));
		CHECK(!result.is_in_lang(zero));
		CHECK(result.is_in_lang(two));
		CHECK(result.is_in_lang(two_three));
	}
}

TEST_CASE("mata::nfa::remove_final()") {
	Nfa aut('q' + 1);

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		REQUIRE(aut.final[2]);
		REQUIRE(aut.final[12]);
		aut.final.erase(12);
		REQUIRE(aut.final[2]);
		REQUIRE(!aut.final[12]);
	}
}

TEST_CASE("mata::nfa::delta.remove()") {
	Nfa aut('q' + 1);

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		aut.delta.add(1, 3, 4);
		aut.delta.add(1, 3, 5);

		SECTION("Simple remove") {
			REQUIRE(aut.delta.contains(1, 3, 4));
			REQUIRE(aut.delta.contains(1, 3, 5));
			aut.delta.remove(1, 3, 5);
			REQUIRE(aut.delta.contains(1, 3, 4));
			REQUIRE(!aut.delta.contains(1, 3, 5));
		}

		SECTION("Remove missing transition") { REQUIRE(!aut.delta.remove(1, 1, 5)); }

		SECTION("Remove the last state_to from targets") {
			REQUIRE(aut.delta.contains(6, 'a', 2));
			aut.delta.remove(6, 'a', 2);
			REQUIRE(!aut.delta.contains(6, 'a', 2));
			REQUIRE(aut.delta[6].empty());

			REQUIRE(aut.delta.contains(4, 'a', 8));
			REQUIRE(aut.delta.contains(4, 'c', 8));
			REQUIRE(aut.delta.contains(4, 'a', 6));
			REQUIRE(aut.delta.contains(4, 'b', 6));
			REQUIRE(aut.delta[4].size() == 3);
			aut.delta.remove(4, 'a', 6);
			REQUIRE(!aut.delta.contains(4, 'a', 6));
			REQUIRE(aut.delta.contains(4, 'b', 6));
			REQUIRE(aut.delta[4].size() == 3);

			aut.delta.remove(4, 'a', 8);
			REQUIRE(!aut.delta.contains(4, 'a', 8));
			REQUIRE(aut.delta.contains(4, 'c', 8));
			REQUIRE(aut.delta[4].size() == 2);

			aut.delta.remove(4, 'c', 8);
			REQUIRE(!aut.delta.contains(4, 'a', 8));
			REQUIRE(!aut.delta.contains(4, 'c', 8));
			REQUIRE(aut.delta[4].size() == 1);
		}
	}
}

TEST_CASE("mata::nfa::get_trans_as_sequence(}") {
	Nfa aut('q' + 1);
	std::vector<Transition> expected{};

	aut.delta.add(1, 2, 3);
	expected.emplace_back(1, 2, 3);
	aut.delta.add(1, 3, 4);
	expected.emplace_back(1, 3, 4);
	aut.delta.add(2, 3, 4);
	expected.emplace_back(2, 3, 4);

	const Delta::Transitions transitions{aut.delta.transitions()};
	REQUIRE(std::vector<Transition>{transitions.begin(), transitions.end()} == expected);
}

TEST_CASE("mata::nfa::remove_epsilon()") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	aut.remove_epsilon('c');
	REQUIRE(aut.delta.contains(10, 'a', 7));
	REQUIRE(aut.delta.contains(10, 'b', 7));
	REQUIRE(!aut.delta.contains(10, 'c', 7));
	REQUIRE(aut.delta.contains(7, 'a', 5));
	REQUIRE(aut.delta.contains(7, 'a', 3));
	REQUIRE(!aut.delta.contains(7, 'c', 3));
	REQUIRE(aut.delta.contains(7, 'b', 9));
	REQUIRE(aut.delta.contains(7, 'a', 7));
	REQUIRE(aut.delta.contains(5, 'a', 5));
	REQUIRE(!aut.delta.contains(5, 'c', 9));
	REQUIRE(aut.delta.contains(5, 'a', 9));
}

TEST_CASE("mata::nfa::remove_epsilon() merges the posts of whole epsilon closures") {
	// SparseSet::operator== also compares the insertion order, which the result does not promise.
	const auto sorted{[](const SparseSet<State>& states) { return StateSet{states.begin(), states.end()}; }};
	SECTION("a non-default epsilon between ordinary symbols") {
		// The symbols 1 and 3 surround the epsilon 2, so the posts on both sides of it are ordinary. Only the post of
		//  state 1, which also holds the epsilon, reaches state 3.
		Nfa aut{4};
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.delta.add(0, 1, 0);
		aut.delta.add(0, 2, 1);
		aut.delta.add(1, 1, 2);
		aut.delta.add(1, 2, 2);
		aut.delta.add(1, 3, 3);
		aut.delta.add(2, 3, 0);
		const Nfa result{remove_epsilon(aut, 2)};
		const Delta::Transitions transitions{result.delta.transitions()};
		CHECK(
			std::vector<Transition>{transitions.begin(), transitions.end()} ==
			std::vector<Transition>{
				{0, 1, 0}, {0, 1, 2}, {0, 3, 0}, {0, 3, 3}, {1, 1, 2}, {1, 3, 0}, {1, 3, 3}, {2, 3, 0}
			}
		);
		CHECK(sorted(result.final) == StateSet{3});
		CHECK(sorted(result.initial) == StateSet{0});
	}

	SECTION("finality and posts spread around an epsilon cycle over several steps") {
		Nfa aut{4};
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, EPSILON, 2);
		aut.delta.add(2, EPSILON, 0);
		aut.delta.add(1, 'a', 3);
		const Nfa result{remove_epsilon(aut)};
		const Delta::Transitions transitions{result.delta.transitions()};
		CHECK(
			std::vector<Transition>{transitions.begin(), transitions.end()} ==
			std::vector<Transition>{{0, 'a', 3}, {1, 'a', 3}, {2, 'a', 3}}
		);
		CHECK(sorted(result.final) == StateSet{0, 1, 2});
	}

	SECTION("a long forward epsilon chain") {
		// Every state reaches all later ones over epsilon. A fixpoint over the states in index order needed a sweep
		//  per state here (#240).
		constexpr State num_of_states{1'000};
		Nfa aut{num_of_states};
		aut.initial.insert(0);
		aut.final.insert(num_of_states - 1);
		for (State state{0}; state < num_of_states; ++state) {
			aut.delta.add(state, 'a', state);
			if (state + 1 < num_of_states) { aut.delta.add(state, EPSILON, state + 1); }
		}
		const Nfa result{remove_epsilon(aut)};
		CHECK(result.delta.num_of_transitions() == size_t{num_of_states} * (num_of_states + 1) / 2);
		CHECK(result.delta.contains(0, 'a', num_of_states - 1));
		CHECK(!result.delta.contains(num_of_states - 1, 'a', 0));
		CHECK(result.final.size() == num_of_states);
		CHECK(!result.delta.get_used_symbols().contains(EPSILON));
	}
}

TEST_CASE("mata::nfa::Nfa::remove_epsilon() in place") {
	// The result has the language of @p regex and equals the copying removal.
	const auto check_in_place = [](Nfa aut, const Symbol epsilon, const std::string& regex) {
		const Nfa copied = remove_epsilon(aut, epsilon);
		aut.remove_epsilon(epsilon);

		// Check copy === in-place removal.
		CHECK(aut.delta == copied.delta);
		CHECK(aut.initial == copied.initial);
		CHECK(aut.final == copied.final);
		CHECK(aut.num_of_states() == copied.num_of_states());
		CHECK(!aut.delta.get_used_symbols().contains(epsilon));

		CHECK(are_equivalent(aut, builder::create_from_regex(regex)));
	};

	SECTION("epsilon cycles, a final state reached by epsilon and an epsilon self-loop") {
		Nfa aut(6);
		aut.initial.insert(0);
		aut.final.insert(4);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, EPSILON, 2);
		aut.delta.add(2, EPSILON, 1);
		aut.delta.add(2, 'b', 3);
		aut.delta.add(3, EPSILON, 4);
		aut.delta.add(4, 'c', 5);
		aut.delta.add(5, EPSILON, 5);
		check_in_place(aut, EPSILON, "ab");
	}

	SECTION("states that lose all transitions") {
		Nfa aut(3);
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.delta.add(0, 'a', 0);
		aut.delta.add(2, EPSILON, 1);
		check_in_place(aut, EPSILON, "a*");
	}

	SECTION("a non-default epsilon between ordinary symbols") {
		// The epsilon 'b' lies between the ordinary symbols 'a' and 'c'.
		Nfa aut(4);
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', 1);
		aut.delta.add(1, 'a', 2);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(1, 'c', 3);
		aut.delta.add(2, 'c', 0);
		check_in_place(aut, 'b', "[ac]*c");
	}

	SECTION("an unallocated final epsilon target") {
		Nfa aut{};
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(1, 'a', 0);
		aut.delta.mutable_state_post(0).push_back(SymbolPost{EPSILON, 2});
		REQUIRE(aut.delta.num_of_states() == 2);
		check_in_place(aut, EPSILON, "");
	}

	SECTION("symbol posts without targets") {
		// States 1 and 2 have no epsilon post and keep a symbol post without targets; state 3 is unused.
		Nfa aut(4);
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.delta.add(0, EPSILON, 1);
		aut.delta.add(1, 'a', 1);
		aut.delta.mutable_state_post(1).emplace_back('b');
		aut.delta.mutable_state_post(2).emplace_back('a');
		check_in_place(aut, EPSILON, "a*");
	}

	SECTION("without epsilon transitions") {
		Nfa aut(3);
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		check_in_place(aut, EPSILON, "ab");
	}
}

TEST_CASE("Profile mata::nfa::remove_epsilon()", "[.profiling]") {
	for (size_t n{}; n < 100'000; ++n) {
		Nfa aut{20};
		FILL_WITH_AUT_A(aut);
		aut.remove_epsilon('c');
	}
}

TEST_CASE("mata::nfa::order_adjacent_markers()") {
	constexpr Symbol first{10};
	constexpr Symbol second{11};
	constexpr Symbol letter{'a'};
	const std::vector<Symbol> markers{first, second};

	SECTION("one order of a block of different markers is kept") {
		Nfa aut{4};
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.delta.add(0, first, 1);
		aut.delta.add(1, second, 3);
		aut.delta.add(0, second, 2);
		aut.delta.add(2, first, 3);
		const Nfa result{order_adjacent_markers(aut, markers)};
		CHECK(result.is_in_lang(Word{first, second}));
		CHECK(!result.is_in_lang(Word{second, first}));
		CHECK(result.num_of_states() == 3);
	}

	SECTION("another symbol ends a block, a marker may repeat in one") {
		Nfa aut{3};
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.delta.add(0, first, 0);
		aut.delta.add(0, second, 0);
		aut.delta.add(0, letter, 0);
		const Nfa result{order_adjacent_markers(aut, markers)};
		CHECK(result.is_in_lang(Word{second, letter, first}));
		CHECK(result.is_in_lang(Word{first, first, second, second}));
		CHECK(!result.is_in_lang(Word{first, second, first}));
		CHECK(!result.is_in_lang(Word{letter, second, first, letter}));
	}

	SECTION("a state that cannot refuse a marker is not copied") {
		// State 1 is reached by both markers, but only the second leaves it.
		Nfa aut{3};
		aut.initial.insert(0);
		aut.final.insert(2);
		aut.delta.add(0, first, 1);
		aut.delta.add(0, second, 1);
		aut.delta.add(1, second, 2);
		aut.delta.add(1, letter, 2);
		const Nfa result{order_adjacent_markers(aut, markers)};
		CHECK(result.num_of_states() == 3);
		CHECK(result.delta.num_of_transitions() == 4);
		CHECK(are_equivalent(result, aut));
	}

	SECTION("an equation product keeps the canonical word of every word") {
		// The noodlification product of `x y = u v` with every variable a*: each side moves its delimiter alone.
		const auto side{[&](const Symbol delimiter) {
			Nfa concatenation{2};
			concatenation.initial.insert(0);
			concatenation.final.insert(1);
			concatenation.delta.add(0, letter, 0);
			concatenation.delta.add(0, delimiter, 1);
			concatenation.delta.add(1, letter, 1);
			return concatenation;
		}};
		const Nfa product{intersection(side(EPSILON), side(EPSILON - 1), EPSILON - 1)};
		const Nfa result{order_adjacent_markers(product, {EPSILON, EPSILON - 1})};
		// Sorts every block of adjacent markers into the kept order.
		const auto canonical{[](Word word) {
			for (auto block{word.begin()}; block != word.end();) {
				const auto end{std::find_if(block, word.end(), [](const Symbol symbol) { return symbol == letter; })};
				std::sort(block, end, std::greater<>{});
				block = end == word.end() ? end : end + 1;
			}
			return word;
		}};
		const std::array<Symbol, 3> symbols{letter, EPSILON, EPSILON - 1};
		std::vector<Word> words{Word{}};
		for (size_t length{0}; length < 5; ++length) {
			const std::vector<Word> shorter{words};
			for (const Word& word : shorter) {
				if (word.size() != length) { continue; }
				for (const Symbol symbol : symbols) {
					Word longer{word};
					longer.push_back(symbol);
					words.push_back(longer);
				}
			}
		}
		for (const Word& word : words) {
			INFO("word of length " << word.size());
			CHECK(result.is_in_lang(word) == (product.is_in_lang(word) && word == canonical(word)));
			if (product.is_in_lang(word)) { CHECK(result.is_in_lang(canonical(word))); }
		}
	}
}

TEST_CASE("mata::nfa::get_num_of_trans()") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	REQUIRE(aut.delta.num_of_transitions() == 15);
}

TEST_CASE("mata::nfa::get_one_letter_aut()") {
	Nfa aut(11);
	Symbol abstract_symbol{'x'};
	FILL_WITH_AUT_A(aut);

	Nfa digraph{aut.get_one_letter_aut()};

	REQUIRE(digraph.num_of_states() == aut.num_of_states());
	REQUIRE(digraph.delta.num_of_transitions() == 12);
	REQUIRE(digraph.delta.contains(1, abstract_symbol, 10));
	REQUIRE(digraph.delta.contains(10, abstract_symbol, 7));
	REQUIRE(!digraph.delta.contains(10, 'a', 7));
	REQUIRE(!digraph.delta.contains(10, 'b', 7));
	REQUIRE(!digraph.delta.contains(10, 'c', 7));
}

TEST_CASE("mata::nfa::get_one_letter_aut() unites the targets of all symbols") {
	Nfa aut{6};
	aut.delta.add(0, 'a', 3);
	aut.delta.add(0, 'a', 5);
	aut.delta.add(0, 'b', 1);
	aut.delta.add(0, 'b', 3);
	aut.delta.add(0, 'c', 2);
	aut.delta.add(0, 'c', 5);
	aut.delta.add(0, EPSILON, 4);
	aut.delta.add(2, 'a', 2);
	const Nfa digraph{aut.get_one_letter_aut('x')};
	REQUIRE(digraph.delta[0].size() == 1);
	CHECK(digraph.delta[0].front().symbol == 'x');
	CHECK(digraph.delta[0].front().targets == SmallStateSet{1, 2, 3, 4, 5});
	CHECK(digraph.delta[1].empty());
	CHECK(digraph.delta[2].get_successors('x') == SmallStateSet{2});
	CHECK(digraph.delta.num_of_transitions() == 6);
}

TEST_CASE("mata::nfa::get_reachable_states()") {
	Nfa aut{20};

	SECTION("Automaton A") {
		FILL_WITH_AUT_A(aut);
		aut.delta.remove(3, 'b', 9);
		aut.delta.remove(5, 'c', 9);
		aut.delta.remove(1, 'a', 10);

		StateSet reachable{aut.get_reachable_states()};
		CHECK(!reachable.contains(0));
		CHECK(reachable.contains(1));
		CHECK(!reachable.contains(2));
		CHECK(reachable.contains(3));
		CHECK(!reachable.contains(4));
		CHECK(reachable.contains(5));
		CHECK(!reachable.contains(6));
		CHECK(reachable.contains(7));
		CHECK(!reachable.contains(8));
		CHECK(!reachable.contains(9));
		CHECK(!reachable.contains(10));

		aut.initial.erase(1);
		aut.initial.erase(3);
		reachable = aut.get_reachable_states();
		CHECK(reachable.empty());
	}

	SECTION("Automaton B") {
		FILL_WITH_AUT_B(aut);
		aut.delta.remove(2, 'c', 12);
		aut.delta.remove(4, 'c', 8);
		aut.delta.remove(4, 'a', 8);

		auto reachable{aut.get_reachable_states()};
		CHECK(reachable.find(0) != reachable.end());
		CHECK(reachable.find(1) == reachable.end());
		CHECK(reachable.find(2) != reachable.end());
		CHECK(reachable.find(3) == reachable.end());
		CHECK(reachable.find(4) != reachable.end());
		CHECK(reachable.find(5) == reachable.end());
		CHECK(reachable.find(6) != reachable.end());
		CHECK(reachable.find(7) == reachable.end());
		CHECK(reachable.find(8) == reachable.end());
		CHECK(reachable.find(9) == reachable.end());
		CHECK(reachable.find(10) == reachable.end());
		CHECK(reachable.find(11) == reachable.end());
		CHECK(reachable.find(12) == reachable.end());
		CHECK(reachable.find(13) == reachable.end());
		CHECK(reachable.find(14) == reachable.end());

		aut.final.erase(2);
		reachable = aut.get_reachable_states();
		CHECK(reachable.size() == 4);
		CHECK(reachable.find(0) != reachable.end());
		CHECK(reachable.find(2) != reachable.end());
		CHECK(reachable.find(4) != reachable.end());
		CHECK(reachable.find(6) != reachable.end());
		CHECK(aut.get_useful_states().count() == 0);

		aut.final.insert(4);
		reachable = aut.get_reachable_states();
		CHECK(reachable.find(4) != reachable.end());
	}
}

TEST_CASE("mata::nfa::trim() for profiling", "[.profiling],[trim]") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.remove(1, 'a', 10);

	for (size_t i{0}; i < 10'000; ++i) {
		Nfa new_aut{aut};
		new_aut.trim();
	}
}

// TODO: make this a test for the new version
TEST_CASE("mata::nfa::get_useful_states() for profiling", "[.profiling],[useful_states]") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.remove(1, 'a', 10);

	for (size_t i{0}; i < 10'000; ++i) { aut.get_useful_states(); }
}

TEST_CASE("mata::nfa::Nfa::trim()") {
	Nfa orig_aut{20};
	FILL_WITH_AUT_A(orig_aut);
	orig_aut.delta.remove(1, 'a', 10);

	SECTION("trivial") {
		Nfa aut{1};
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.trim();
	}

	SECTION("Without state map") {
		Nfa aut{orig_aut};
		aut.trim();
		CHECK(aut.initial.size() == orig_aut.initial.size());
		CHECK(aut.final.size() == orig_aut.final.size());
		CHECK(aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut)) { CHECK(aut.is_in_lang(Run{word, {}})); }

		aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		aut.trim();
		CHECK(aut.delta.empty());
		CHECK(aut.num_of_states() == 0);
	}

	SECTION("With state map") {
		Nfa aut{orig_aut};
		StateRenaming state_map{};
		aut.trim(&state_map);
		CHECK(aut.initial.size() == orig_aut.initial.size());
		CHECK(aut.final.size() == orig_aut.final.size());
		CHECK(aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut)) { CHECK(aut.is_in_lang(Run{word, {}})); }
		REQUIRE(state_map.size() == 4);
		CHECK(state_map.at(1) == 0);
		CHECK(state_map.at(3) == 1);
		CHECK(state_map.at(7) == 3);
		CHECK(state_map.at(5) == 2);

		aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		aut.trim(&state_map);
		CHECK(aut.delta.empty());
		CHECK(aut.num_of_states() == 0);
		CHECK(state_map.empty());
	}

	SECTION("With state map, every state useful") {
		Nfa aut{3};
		aut.initial = {0};
		aut.final = {2};
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(2, 'a', 0);
		const Nfa expected{aut};
		// Stale entries from an earlier call must not survive.
		StateRenaming state_map{{0, 7}, {5, 1}, {9, 9}};
		aut.trim(&state_map);
		CHECK(aut.num_of_states() == 3);
		CHECK(aut.initial == expected.initial);
		CHECK(aut.final == expected.final);
		CHECK(aut.delta == expected.delta);
		CHECK(state_map == StateRenaming{{0, 0}, {1, 1}, {2, 2}});
	}

	SECTION("With state map, no states") {
		Nfa aut{};
		StateRenaming state_map{{0, 3}, {4, 1}};
		aut.trim(&state_map);
		CHECK(aut.num_of_states() == 0);
		CHECK(state_map.empty());
	}
}

TEST_CASE("mata::nfa::trim()") {
	Nfa orig_aut{20};
	FILL_WITH_AUT_A(orig_aut);
	orig_aut.delta.remove(1, 'a', 10);

	SECTION("trivial") {
		Nfa aut{1};
		aut.initial.insert(0);
		aut.final.insert(0);
		CHECK(nfa::are_equivalent(trim(aut), aut));
	}

	SECTION("Without state map") {
		Nfa aut{orig_aut};
		Nfa trimmed_aut{trim(orig_aut)};
		CHECK(trimmed_aut.initial.size() == orig_aut.initial.size());
		CHECK(trimmed_aut.final.size() == orig_aut.final.size());
		CHECK(trimmed_aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut)) { CHECK(trimmed_aut.is_in_lang(Run{word, {}})); }

		trimmed_aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		trimmed_aut = trim(trimmed_aut);
		CHECK(trimmed_aut.delta.empty());
		CHECK(trimmed_aut.num_of_states() == 0);
	}

	SECTION("With state map") {
		Nfa aut{orig_aut};
		StateRenaming state_map{};
		aut = trim(aut, &state_map);
		CHECK(aut.initial.size() == orig_aut.initial.size());
		CHECK(aut.final.size() == orig_aut.final.size());
		CHECK(aut.num_of_states() == 4);
		for (const Word& word : get_shortest_words(orig_aut)) { CHECK(aut.is_in_lang(Run{word, {}})); }
		REQUIRE(state_map.size() == 4);
		CHECK(state_map.at(1) == 0);
		CHECK(state_map.at(3) == 1);
		CHECK(state_map.at(7) == 3);
		CHECK(state_map.at(5) == 2);

		aut.final.erase(2); // '2' is the new final state in the earlier trimmed automaton.
		aut = trim(aut, &state_map);
		CHECK(aut.delta.empty());
		CHECK(aut.num_of_states() == 0);
		CHECK(state_map.empty());
	}
}
TEST_CASE("mata::nfa::trim() preserves alphabet") {
	// Create an NFA with a concrete alphabet.
	OnTheFlyAlphabet alph;
	alph.translate_symb("a");
	alph.translate_symb("b");
	const Symbol a = alph["a"];
	const Symbol b = alph["b"];

	// State 2 is reachable but cannot reach a final state, so trimming removes it and its only incoming transition,
	//  the only use of `b`.
	Nfa nfa{3, {0}, {1}};
	nfa.alphabet = std::make_shared<OnTheFlyAlphabet>(alph);
	nfa.delta.add(0, a, 1);
	nfa.delta.add(0, b, 2);

	const Nfa trimmed = trim(nfa);

	CHECK(trimmed.num_of_states() == 2);
	CHECK(trimmed.delta.num_of_transitions() == 1);
	CHECK(trimmed.delta.contains(0, a, 1));
	// The alphabet is carried over, so `b` is still known although no transition uses it anymore.
	CHECK(trimmed.alphabet == nfa.alphabet);
	CHECK(trimmed.get_symbols_to_work_with() == utils::OrdVector<Symbol>{a, b});
	CHECK(!trimmed.is_complete());
	CHECK(trimmed.print_to_mata() == "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\n");
}

TEST_CASE("mata::nfa::Nfa::delta.empty()") {
	Nfa aut{};

	SECTION("Empty automaton") { CHECK(aut.delta.empty()); }

	SECTION("No transitions automaton") {
		aut.add_state();
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with no transitions") {
		aut.add_state();
		aut.initial.insert(0);
		aut.final.insert(0);
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state();
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.delta.add(0, 'a', 0);
		CHECK(!aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state(1);
		aut.initial.insert(0);
		aut.final.insert(1);
		CHECK(aut.delta.empty());
	}

	SECTION("Single state automaton with transitions") {
		aut.add_state(1);
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.delta.add(0, 'a', 1);
		CHECK(!aut.delta.empty());
	}
}

TEST_CASE("mata::nfa::delta.operator[]") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	REQUIRE(aut.delta.num_of_transitions() == 15);
	aut.delta[25];
	REQUIRE(aut.num_of_states() == 20);

	aut.delta.mutable_state_post(25);
	REQUIRE(aut.num_of_states() == 26);
	REQUIRE(aut.delta[25].empty());

	aut.delta.mutable_state_post(50);
	REQUIRE(aut.num_of_states() == 51);
	REQUIRE(aut.delta[50].empty());

	Nfa aut1 = aut;
	aut1.delta.mutable_state_post(60);
	REQUIRE(aut1.num_of_states() == 61);
	REQUIRE(aut1.delta[60].empty());

	const Nfa aut2 = aut;
	aut2.delta[60];
	REQUIRE(aut2.num_of_states() == 51);
	REQUIRE(aut2.delta[60].empty());
}

TEST_CASE("mata::nfa::Nfa::unify_(initial/final)()") {
	Nfa nfa{10};

	SECTION("No initial") {
		nfa.unify_initial();
		CHECK(nfa.num_of_states() == 10);
		CHECK(nfa.initial.empty());
	}

	SECTION("initial==final unify final") {
		nfa.initial.insert(0);
		nfa.final.insert(0);
		nfa.final.insert(1);
		nfa.unify_final();
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.initial[10]);
	}

	SECTION("initial==final unify initial") {
		nfa.initial.insert(0);
		nfa.initial.insert(1);
		nfa.final.insert(0);
		nfa.unify_initial();
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
		CHECK(nfa.final[10]);
	}

	SECTION("Single initial") {
		nfa.initial.insert(0);
		nfa.unify_initial();
		CHECK(nfa.num_of_states() == 10);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[0]);
	}

	SECTION("Multiple initial") {
		nfa.initial.insert(0);
		nfa.initial.insert(1);
		nfa.unify_initial();
		CHECK(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
	}

	SECTION("With transitions") {
		nfa.initial.insert(0);
		nfa.initial.insert(1);
		nfa.delta.add(0, 'a', 3);
		nfa.delta.add(1, 'b', 0);
		nfa.delta.add(1, 'c', 1);
		nfa.unify_initial();
		CHECK(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
		CHECK(nfa.delta.contains(10, 'a', 3));
		CHECK(nfa.delta.contains(10, 'b', 0));
		CHECK(nfa.delta.contains(10, 'c', 1));
		CHECK(nfa.delta.contains(0, 'a', 3));
		CHECK(nfa.delta.contains(1, 'b', 0));
		CHECK(nfa.delta.contains(1, 'c', 1));
	}

	SECTION("No final") {
		nfa.unify_final();
		CHECK(nfa.num_of_states() == 10);
		CHECK(nfa.final.empty());
	}

	SECTION("Single final") {
		nfa.final.insert(0);
		nfa.unify_final();
		CHECK(nfa.num_of_states() == 10);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[0]);
	}

	SECTION("Multiple final") {
		nfa.final.insert(0);
		nfa.final.insert(1);
		nfa.unify_final();
		CHECK(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
	}

	SECTION("With transitions") {
		nfa.final.insert(0);
		nfa.final.insert(1);
		nfa.delta.add(3, 'a', 0);
		nfa.delta.add(4, 'b', 1);
		nfa.delta.add(1, 'c', 1);
		nfa.unify_final();
		CHECK(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.delta.contains(3, 'a', 10));
		CHECK(nfa.delta.contains(4, 'b', 10));
		CHECK(nfa.delta.contains(1, 'c', 10));
		CHECK(nfa.delta.contains(3, 'a', 0));
		CHECK(nfa.delta.contains(4, 'b', 1));
		CHECK(nfa.delta.contains(1, 'c', 1));
	}

	SECTION("Initial states sharing symbols") {
		nfa.initial.insert(0);
		nfa.initial.insert(1);
		nfa.initial.insert(2);
		nfa.delta.add(0, 'b', 5);
		nfa.delta.add(0, 'a', 4);
		nfa.delta.add(1, 'a', 3);
		nfa.delta.add(1, 'a', 4);
		nfa.delta.add(2, 'c', 2);
		nfa.unify_initial();
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
		const StatePost& new_state_post{nfa.delta[10]};
		REQUIRE(new_state_post.size() == 3);
		std::vector<Symbol> new_state_symbols{};
		for (const SymbolPost& symbol_post : new_state_post) { new_state_symbols.push_back(symbol_post.symbol); }
		CHECK(new_state_symbols == std::vector<Symbol>{'a', 'b', 'c'});
		CHECK(new_state_post.get_successors('a') == StateSet{3, 4});
		CHECK(new_state_post.get_successors('b') == StateSet{5});
		CHECK(new_state_post.get_successors('c') == StateSet{2});
	}

	SECTION("Forced new initial state with a single initial state") {
		nfa.initial.insert(1);
		nfa.delta.add(1, 'a', 2);
		nfa.unify_initial(true);
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
		CHECK(nfa.delta[10].get_successors('a') == StateSet{2});
		CHECK(nfa.delta[1].get_successors('a') == StateSet{2});
	}

	SECTION("Forced new initial state without any initial state") {
		nfa.delta.add(1, 'a', 2);
		nfa.unify_initial(true);
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.initial.size() == 1);
		CHECK(nfa.initial[10]);
		CHECK(nfa.delta[10].empty());
	}

	SECTION("Multiple final targets in a single symbol post") {
		nfa.final.insert(0);
		nfa.final.insert(1);
		nfa.delta.add(3, 'a', 0);
		nfa.delta.add(3, 'a', 1);
		nfa.delta.add(3, 'a', 2);
		nfa.delta.add(3, 'b', 2);
		nfa.unify_final();
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.delta[3].get_successors('a') == StateSet{0, 1, 2, 10});
		CHECK(nfa.delta[3].get_successors('b') == StateSet{2});
	}

	SECTION("Final state with a self-loop") {
		nfa.final.insert(1);
		nfa.final.insert(2);
		nfa.delta.add(1, 'a', 1);
		nfa.unify_final();
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.delta[1].get_successors('a') == StateSet{1, 10});
		CHECK(nfa.delta[10].empty());
	}

	SECTION("Forced new final state with a single final state") {
		nfa.final.insert(1);
		nfa.delta.add(0, 'a', 1);
		nfa.unify_final(true);
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.delta[0].get_successors('a') == StateSet{1, 10});
	}

	SECTION("Forced new final state without any final state") {
		nfa.delta.add(0, 'a', 1);
		nfa.unify_final(true);
		REQUIRE(nfa.num_of_states() == 11);
		CHECK(nfa.final.size() == 1);
		CHECK(nfa.final[10]);
		CHECK(nfa.delta[0].get_successors('a') == StateSet{1});
	}

	SECTION("Random automata unified as by the naive one-state-at-a-time construction") {
		// The naive constructions below define the semantics of the unification: every transition leading to an
		//  original final state leads to the new final state as well, and the new initial state takes over the moves
		//  of all the original initial states.
		auto naive_unify_initial = [](Nfa aut) {
			const State new_initial_state{aut.add_state()};
			for (const State orig_initial_state : aut.initial) {
				for (const auto& [symbol, target] : aut.delta.state_post(orig_initial_state).moves()) {
					aut.delta.add(new_initial_state, symbol, target);
				}
				if (aut.final[orig_initial_state]) { aut.final.insert(new_initial_state); }
			}
			aut.initial.clear();
			aut.initial.insert(new_initial_state);
			return aut;
		};
		auto naive_unify_final = [](Nfa aut) {
			const State new_final_state{aut.add_state()};
			for (const State orig_final_state : aut.final) {
				for (const Transition& transition : aut.delta.get_transitions_to(orig_final_state)) {
					aut.delta.add(transition.source, transition.symbol, new_final_state);
				}
				if (aut.initial[orig_final_state]) { aut.initial.insert(new_final_state); }
			}
			aut.final.clear();
			aut.final.insert(new_final_state);
			return aut;
		};

		std::mt19937 random_generator{42};
		constexpr size_t num_of_automata{100};
		constexpr size_t num_of_states{12};
		constexpr Symbol num_of_symbols{4};
		std::uniform_int_distribution<State> state_distribution{0, num_of_states - 1};
		std::uniform_int_distribution<Symbol> symbol_distribution{0, num_of_symbols - 1};
		std::bernoulli_distribution coin_flip{0.4};
		for (size_t automaton_idx{0}; automaton_idx < num_of_automata; ++automaton_idx) {
			Nfa random_nfa{num_of_states};
			for (State source{0}; source < num_of_states; ++source) {
				if (coin_flip(random_generator)) { random_nfa.initial.insert(source); }
				if (coin_flip(random_generator)) { random_nfa.final.insert(source); }
				for (size_t move_idx{0}; move_idx < 5; ++move_idx) {
					random_nfa.delta.add(
						source, symbol_distribution(random_generator), state_distribution(random_generator)
					);
				}
			}

			Nfa unified_initial{random_nfa};
			unified_initial.unify_initial(true);
			CHECK(unified_initial.is_identical(naive_unify_initial(random_nfa)));

			Nfa unified_final{random_nfa};
			unified_final.unify_final(true);
			CHECK(unified_final.is_identical(naive_unify_final(random_nfa)));
		}
	}

	SECTION("Bug: NFA with empty string unifying initial/final repeatedly") {
		Nfa aut = nfa::builder::create_from_regex("a*b*");
		for (size_t i{0}; i < 8; ++i) {
			aut.unify_initial();
			aut.unify_final();
		}
		CHECK(true); // Check that the program does not seg fault.
	}
}

TEST_CASE("mata::nfa::Nfa::get_delta.epsilon_symbol_posts()") {
	Nfa aut{20};
	FILL_WITH_AUT_A(aut);
	aut.delta.add(0, EPSILON, 3);
	aut.delta.add(3, EPSILON, 3);
	aut.delta.add(3, EPSILON, 4);

	auto state_eps_trans{aut.delta.epsilon_symbol_posts(0)};
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3});
	state_eps_trans = aut.delta.epsilon_symbol_posts(3);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3, 4});

	aut.delta.add(8, 42, 3);
	aut.delta.add(8, 42, 4);
	aut.delta.add(8, 42, 6);

	state_eps_trans = aut.delta.epsilon_symbol_posts(8, 42);
	CHECK(state_eps_trans->symbol == 42);
	CHECK(state_eps_trans->targets == StateSet{3, 4, 6});

	CHECK(aut.delta.epsilon_symbol_posts(1) == aut.delta.state_post(1).end());
	CHECK(aut.delta.epsilon_symbol_posts(5) == aut.delta.state_post(5).end());
	CHECK(aut.delta.epsilon_symbol_posts(19) == aut.delta.state_post(19).end());

	StatePost state_post{aut.delta[0]};
	state_eps_trans = aut.delta.epsilon_symbol_posts(state_post);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3});
	state_post = aut.delta[3];
	state_eps_trans = Delta::epsilon_symbol_posts(state_post);
	CHECK(state_eps_trans->symbol == EPSILON);
	CHECK(state_eps_trans->targets == StateSet{3, 4});

	state_post = aut.delta.state_post(1);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
	state_post = aut.delta.state_post(5);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
	state_post = aut.delta.state_post(19);
	CHECK(aut.delta.epsilon_symbol_posts(state_post) == state_post.end());
}

TEST_CASE("mata::nfa::Nfa::delta()") { Delta delta(6); }

TEST_CASE("A segmentation fault in the make_complement") {
	Nfa r(1);
	OnTheFlyAlphabet alph{};
	alph["a"];
	alph["b"];

	r.initial = {0};
	r.delta.add(0, 0, 0);
	REQUIRE(not r.is_complete(&alph));
	r.make_complete(&alph, 1);
	REQUIRE(r.is_complete(&alph));
}

TEST_CASE("mata::nfa:: create simple automata") {
	Nfa nfa{builder::create_empty_string_nfa()};
	CHECK(nfa.is_in_lang(Word{}));
	CHECK(get_word_lengths(nfa) == std::set<std::pair<int, int>>{std::make_pair(0, 0)});

	auto alphabet = std::make_shared<OnTheFlyAlphabet>(OnTheFlyAlphabet{{"a", 0}, {"b", 1}, {"c", 2}});
	nfa = builder::create_sigma_star_nfa(alphabet);
	CHECK(nfa.is_in_lang(Word{}));
	CHECK(nfa.is_in_lang(Word{0}));
	CHECK(nfa.is_in_lang(Word{1}));
	CHECK(nfa.is_in_lang(Word{2}));
	CHECK(nfa.is_in_lang(Word{0, 1}));
	CHECK(nfa.is_in_lang(Word{1, 0}));
	CHECK(nfa.is_in_lang(Word{2, 2, 2}));
	CHECK(nfa.is_in_lang(Word{0, 1, 2, 2, 0, 1, 2, 1, 0, 0, 2, 1}));
	CHECK(!nfa.is_in_lang(Word{3}));
}

TEST_CASE("mata::nfa:: print_to_mata") {
	Nfa aut_big;
	aut_big.initial = {1, 2};
	aut_big.delta.add(1, 'a', 2);
	aut_big.delta.add(1, 'a', 3);
	aut_big.delta.add(1, 'b', 4);
	aut_big.delta.add(2, 'a', 2);
	aut_big.delta.add(2, 'b', 2);
	aut_big.delta.add(2, 'a', 3);
	aut_big.delta.add(2, 'b', 4);
	aut_big.delta.add(3, 'b', 4);
	aut_big.delta.add(3, 'c', 7);
	aut_big.delta.add(3, 'b', 2);
	aut_big.delta.add(5, 'c', 3);
	aut_big.delta.add(7, 'a', 8);
	aut_big.final = {3};

	std::string aut_big_mata = aut_big.print_to_mata();
	// for parsing output of print_to_mata() we need to use IntAlphabet to get the same alphabet
	IntAlphabet int_alph;
	Nfa aut_big_from_mata =
		builder::construct(mata::IntermediateAut::parse_from_mf(parse_mf(aut_big_mata))[0], &int_alph);

	CHECK(are_equivalent(aut_big, aut_big_from_mata));
}

TEST_CASE("mata::nfa:: print_to_mata prints decimals to a stream set to another base") {
	Nfa nfa{20, {10}, {15}};
	nfa.delta.add(10, 12, 15);
	std::ostringstream output;
	output << std::hex;
	nfa.print_to_mata(output);
	CHECK(output.str() == "@NFA-explicit\n%Alphabet-auto\n%Initial q10\n%Final q15\nq10 12 q15\n");
	CHECK(output.str() == nfa.print_to_mata());
}

TEST_CASE("mata::nfa:: print_to_mata with names that need quoting (#1021)") {
	for (const std::string name :
		 {"foo bar", "#", "a|b", "(x)", "x\"y", "@at", "%p", "!", "&", "|", "a@b", "a%b", "q5", "n5", ""}) {
		// A name ending in a backslash cannot be quoted: the reader reads the closing \" as an escaped quote.
		OnTheFlyAlphabet alphabet{};
		std::string escaped_name{};
		for (const char ch : name) {
			if (ch == '"' || ch == '\\') { escaped_name += '\\'; }
			escaped_name += ch;
		}
		const std::string input{"@NFA-explicit\n%Alphabet-auto\n%Initial s\n%Final f\ns \"" + escaped_name + "\" f\n"};
		const Nfa nfa{builder::construct(mata::IntermediateAut::parse_from_mf(parse_mf(input))[0], &alphabet)};
		const std::string printed{nfa.print_to_mata(&alphabet)};

		OnTheFlyAlphabet read_alphabet{};
		const Nfa read_back{
			builder::construct(mata::IntermediateAut::parse_from_mf(parse_mf(printed))[0], &read_alphabet)
		};
		CHECK(are_equivalent(read_back, nfa));
		// The name prints as one token and reads back as the same name.
		CHECK(read_alphabet.get_symbol_map().contains(name));
	}
}

TEST_CASE("mata::nfa::Nfa::trim() bug") {
	Nfa aut(5, {0}, {4});
	aut.delta.add(0, 122, 1);
	aut.delta.add(1, 98, 1);
	aut.delta.add(1, 122, 1);
	aut.delta.add(1, 97, 2);
	aut.delta.add(2, 122, 1);
	aut.delta.add(2, 97, 1);
	aut.delta.add(1, 97, 4);
	aut.delta.add(3, 97, 4);

	Nfa aut_copy{aut};
	CHECK(are_equivalent(aut_copy.trim(), aut));
}

TEST_CASE("mata::nfa::get_useful_states_tarjan") {
	SECTION("Nfa 1") {
		Nfa aut(5, {0}, {4});
		aut.delta.add(0, 122, 1);
		aut.delta.add(1, 98, 1);
		aut.delta.add(1, 122, 1);
		aut.delta.add(1, 97, 2);
		aut.delta.add(2, 122, 1);
		aut.delta.add(2, 97, 1);
		aut.delta.add(1, 97, 4);
		aut.delta.add(3, 97, 4);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 1, 1, 0, 1});
		CHECK(bv == ref);
	}

	SECTION("Empty NFA") {
		Nfa aut;
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({}));
	}

	SECTION("Single-state NFA") {
		Nfa aut(1, {0}, {});
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({0}));
	}

	SECTION("Single-state NFA acc") {
		Nfa aut(1, {0}, {0});
		mata::BoolVector bv = aut.get_useful_states();
		CHECK(bv == mata::BoolVector({1}));
	}

	SECTION("Nfa 2") {
		Nfa aut(5, {0, 1}, {2});
		aut.delta.add(0, 122, 2);
		aut.delta.add(2, 98, 3);
		aut.delta.add(1, 98, 4);
		aut.delta.add(4, 97, 3);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 0, 1, 0, 0});
		CHECK(bv == ref);
	}

	SECTION("Nfa 3") {
		Nfa aut(2, {0, 1}, {0, 1});
		aut.delta.add(0, 122, 0);
		aut.delta.add(1, 98, 1);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({1, 1});
		CHECK(bv == ref);
	}

	SECTION("Nfa no final") {
		Nfa aut(5, {0}, {});
		aut.delta.add(0, 122, 1);
		aut.delta.add(1, 98, 1);
		aut.delta.add(1, 122, 1);
		aut.delta.add(1, 97, 2);
		aut.delta.add(2, 122, 1);
		aut.delta.add(2, 97, 1);
		aut.delta.add(1, 97, 4);
		aut.delta.add(3, 97, 4);

		mata::BoolVector bv = aut.get_useful_states();
		mata::BoolVector ref({0, 0, 0, 0, 0});
		CHECK(bv == ref);
	}

	SECTION("more initials") {
		Nfa aut(4, {0, 1, 2}, {0, 3});
		aut.delta.add(1, 48, 0);
		aut.delta.add(2, 53, 3);
		CHECK(aut.get_useful_states() == mata::BoolVector{1, 1, 1, 1});
	}
}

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

TEST_CASE("mata::nfa::Nfa::add_transition()") {
	SECTION("uses the automaton's own alphabet") {
		Nfa aut(2);
		aut.alphabet = std::make_shared<OnTheFlyAlphabet>(std::vector<std::string>{"a", "b"});
		aut.add_transition(0, "a", 1);
		CHECK(aut.delta.contains(0, aut.alphabet->translate_symb("a"), 1));
	}

	SECTION("an explicit alphabet takes precedence over the automaton's own alphabet") {
		Nfa aut(2);
		OnTheFlyAlphabet own_alph{std::vector<std::string>{"a"}};
		aut.alphabet = std::make_shared<OnTheFlyAlphabet>(own_alph);
		OnTheFlyAlphabet override_alph{std::vector<std::string>{"z", "a"}};
		aut.add_transition(0, "a", 1, &override_alph);
		CHECK(aut.delta.contains(0, override_alph.translate_symb("a"), 1));
		// The automaton's own alphabet must be untouched.
		CHECK(!own_alph.get_alphabet_symbols().contains(override_alph.translate_symb("a")));
	}

	SECTION("an explicit alphabet works even without the automaton having one of its own") {
		Nfa aut(2);
		OnTheFlyAlphabet alph{std::vector<std::string>{"a"}};
		aut.add_transition(0, "a", 1, &alph);
		CHECK(aut.delta.contains(0, alph.translate_symb("a"), 1));
	}

	SECTION("throws when no alphabet is available at all") {
		Nfa aut(2);
		CHECK_THROWS_AS(aut.add_transition(0, "a", 1), std::runtime_error);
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

TEST_CASE("mata::nfa::union_det_complete() validates preconditions instead of asserting") {
	Nfa lhs(1);
	lhs.initial = {0};
	lhs.final = {0};
	lhs.delta.add(0, 'a', 0);

	SECTION("complete deterministic inputs are unioned") {
		Nfa rhs(2);
		rhs.initial = {0};
		rhs.delta.add(0, 'a', 1);
		rhs.delta.add(1, 'a', 1);
		rhs.final = {1};
		const Nfa result{union_det_complete(lhs, rhs)};
		CHECK(result.is_in_lang(Run{mata::Word{'a'}}));
	}

	SECTION("a nondeterministic input throws in every build type") {
		lhs.delta.add(0, 'a', 1);
		lhs.add_state(1);
		REQUIRE_THROWS_AS(union_det_complete(lhs, lhs), std::invalid_argument);
	}

	SECTION("an incomplete input throws in every build type") {
		Nfa incomplete_dfa(2);
		incomplete_dfa.initial = {0};
		incomplete_dfa.delta.add(0, 'a', 1);
		incomplete_dfa.final = {1};
		REQUIRE_THROWS_AS(union_det_complete(incomplete_dfa, lhs), std::invalid_argument);
	}
}

TEST_CASE("mata::nfa::Nfa::post() with epsilon closure options") {
	// 0 -ε-> 1 -a-> 2 -ε-> 3, the example of the EpsilonClosureOpt truth table.
	Nfa aut(4);
	aut.initial.insert(0);
	aut.final.insert(3);
	aut.delta.add(0, EPSILON, 1);
	aut.delta.add(1, 'a', 2);
	aut.delta.add(2, EPSILON, 3);

	SECTION("the four options differ as the truth table says") {
		CHECK(aut.post(StateSet{0}, 'a', EpsilonClosureOpt::None) == StateSet{});
		CHECK(aut.post(StateSet{0}, 'a', EpsilonClosureOpt::Before) == StateSet{2});
		CHECK(aut.post(StateSet{0}, 'a', EpsilonClosureOpt::After) == StateSet{});
		// Used to return {} because BeforeAndAfter is Before|After and was compared for equality.
		CHECK(aut.post(StateSet{0}, 'a', EpsilonClosureOpt::BeforeAndAfter) == StateSet{2, 3});

		CHECK(aut.post(StateSet{1}, 'a', EpsilonClosureOpt::After) == StateSet{2, 3});
		CHECK(aut.post(StateSet{1}, 'a', EpsilonClosureOpt::BeforeAndAfter) == StateSet{2, 3});
	}

	SECTION("a step over epsilon keeps the source states when a closure is requested") {
		CHECK(aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::None) == StateSet{1});
		CHECK(aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::Before) == StateSet{0, 1});
		CHECK(aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::BeforeAndAfter) == StateSet{0, 1});
	}

	SECTION("Delta::get_successors agrees with Nfa::post") {
		// The three-argument overload was declared but never defined, so any call failed to link.
		for (const EpsilonClosureOpt opt :
			 {EpsilonClosureOpt::None, EpsilonClosureOpt::Before, EpsilonClosureOpt::After,
			  EpsilonClosureOpt::BeforeAndAfter}) {
			for (State state{0}; state < aut.num_of_states(); ++state) {
				CHECK(aut.delta.get_successors(state, 'a', opt) == aut.post(StateSet{state}, 'a', opt));
			}
		}
	}

	SECTION("an epsilon cycle terminates and closes over every state of the cycle") {
		Nfa cyclic(3);
		cyclic.delta.add(0, EPSILON, 1);
		cyclic.delta.add(1, EPSILON, 2);
		cyclic.delta.add(2, EPSILON, 0);
		cyclic.delta.add(1, 'a', 2);
		CHECK(cyclic.mk_epsilon_closure(StateSet{0}) == StateSet{0, 1, 2});
		CHECK(cyclic.post(StateSet{0}, 'a', EpsilonClosureOpt::Before) == StateSet{2});
		CHECK(cyclic.post(StateSet{0}, 'a', EpsilonClosureOpt::BeforeAndAfter) == StateSet{0, 1, 2});
	}

	SECTION("closures over several epsilon symbols") {
		Nfa multi(4);
		multi.delta.add(0, EPSILON, 1);
		multi.delta.add(1, EPSILON - 1, 2);
		multi.delta.add(2, 'a', 3);
		CHECK(multi.mk_epsilon_closure(StateSet{0}) == StateSet{0, 1});
		CHECK(multi.mk_epsilon_closure(StateSet{0}, {EPSILON, EPSILON - 1}) == StateSet{0, 1, 2});
	}

	SECTION("an empty epsilon list selects no epsilon, not the default one") {
		// The shared closure treats an empty list as the relation's own smallest epsilon; the wrapper's contract
		//  says an empty selection considers no symbols as epsilons.
		Nfa with_epsilon(2);
		with_epsilon.delta.add(0, EPSILON, 1);
		CHECK(with_epsilon.mk_epsilon_closure(StateSet{0}, {}) == StateSet{0});
		CHECK(with_epsilon.mk_epsilon_closure(StateSet{0}, std::vector<Symbol>{}) == StateSet{0});

		Nfa without_epsilon(2);
		without_epsilon.delta.add(0, 'a', 1);
		CHECK(without_epsilon.mk_epsilon_closure(StateSet{0}, {}) == StateSet{0});
		CHECK(without_epsilon.mk_epsilon_closure(StateSet{}, {}) == StateSet{});
	}

	SECTION("a closure from several states follows every path and the cycles back into its sources") {
		// 0 has no epsilon post; 4 -> 6 -> {1, 5} -> 7 -> {3, 4}, and 3 -> 6 closes a second cycle.
		Nfa paths(8);
		paths.delta.add(4, EPSILON, 6);
		paths.delta.add(6, EPSILON, 1);
		paths.delta.add(6, EPSILON, 5);
		paths.delta.add(1, EPSILON, 7);
		paths.delta.add(5, EPSILON, 7);
		paths.delta.add(7, EPSILON, 3);
		paths.delta.add(7, EPSILON, 4);
		paths.delta.add(3, EPSILON, 6);
		paths.delta.add(2, 'a', 4);
		CHECK(paths.mk_epsilon_closure(StateSet{0, 4}) == StateSet{0, 1, 3, 4, 5, 6, 7});
		CHECK(paths.post(StateSet{2}, 'a', EpsilonClosureOpt::After) == StateSet{1, 3, 4, 5, 6, 7});
		CHECK(paths.post(StateSet{0, 4}, EPSILON, EpsilonClosureOpt::Before) == StateSet{0, 1, 3, 4, 5, 6, 7});
	}

	SECTION("a closure of many states with colliding identifiers") {
		// The visited states are hashed into a table that grows with the closure; the stride makes states collide.
		constexpr State num_of_cycle_states{100};
		constexpr State stride{1'024};
		Nfa cycle(num_of_cycle_states * stride);
		StateSet expected{};
		for (State i{0}; i < num_of_cycle_states; ++i) {
			cycle.delta.add(i * stride, EPSILON, ((i + 1) % num_of_cycle_states) * stride);
			expected.insert(i * stride);
		}
		CHECK(cycle.mk_epsilon_closure(StateSet{stride}) == expected);
		CHECK(cycle.post(StateSet{0}, EPSILON, EpsilonClosureOpt::Before) == expected);
	}

	SECTION("an empty delta returns the source states only for an epsilon step with a closure") {
		const Nfa empty_aut(3);
		CHECK(empty_aut.post(StateSet{0}, 'a', EpsilonClosureOpt::BeforeAndAfter) == StateSet{});
		CHECK(empty_aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::Before) == StateSet{0});
		CHECK(empty_aut.post(StateSet{0}, EPSILON, EpsilonClosureOpt::None) == StateSet{});
	}
}

TEST_CASE("mata::nfa::Nfa::mk_epsilon_closure() reuses a workspace") {
	// 0 -eps-> 1 -a-> 2 -eps-> 3, 3 -eps-> 1 (a cycle back into the closure).
	Nfa aut(4);
	aut.delta.add(0, EPSILON, 1);
	aut.delta.add(1, 'a', 2);
	aut.delta.add(2, EPSILON, 3);
	aut.delta.add(3, EPSILON, 1);

	SECTION("the workspace overload matches the overload without one") {
		PostWorkspace workspace{};
		CHECK(aut.mk_epsilon_closure(StateSet{0}, {EPSILON}, workspace) == aut.mk_epsilon_closure(StateSet{0}));
		CHECK(aut.mk_epsilon_closure(StateSet{2}, {EPSILON}, workspace) == aut.mk_epsilon_closure(StateSet{2}));
		CHECK(aut.mk_epsilon_closure(StateSet{0}, {}, workspace) == aut.mk_epsilon_closure(StateSet{0}, {}));
		CHECK(aut.mk_epsilon_closure(StateSet{}, {EPSILON}, workspace) == aut.mk_epsilon_closure(StateSet{}));
		CHECK(
			aut.mk_epsilon_closure(StateSet{0}, {EPSILON, EPSILON - 1}, workspace) ==
			aut.mk_epsilon_closure(StateSet{0}, {EPSILON, EPSILON - 1})
		);
	}

	SECTION("chained closures over one workspace stay correct when the input aliases the previous result") {
		// The aliased input was the crash of #1159's fix: gathered is cleared while being read.
		PostWorkspace workspace{};
		StateSet current{0};
		StateSet next{aut.mk_epsilon_closure(current, {EPSILON}, workspace)};
		CHECK(next == StateSet{0, 1});
		current = std::move(next);
		current = aut.mk_epsilon_closure(current, {EPSILON}, workspace);
		CHECK(current == StateSet{0, 1});
	}
}

TEST_CASE("mata::Automaton::distances_to_final matches the reverted BFS - #740") { // {{{
	std::mt19937 gen{740};
	for (size_t iteration{0}; iteration < 30; ++iteration) {
		const size_t num_states{std::uniform_int_distribution<size_t>(2, 40)(gen)};
		Nfa nfa{num_states};
		const auto max_state{static_cast<State>(num_states - 1)};
		for (State state{0}; state + 1 < num_states; ++state) {
			const size_t out_degree{std::uniform_int_distribution<size_t>(0, 4)(gen)};
			for (size_t i{0}; i < out_degree; ++i) {
				nfa.delta.add(
					state, std::uniform_int_distribution<mata::Symbol>(0, 3)(gen),
					num_states > 1 ? std::uniform_int_distribution<mata::nfa::State>(0, max_state)(gen) : 0
				);
			}
			if (std::uniform_int_distribution<int>(0, 2)(gen) == 0) { nfa.final.insert(state); }
		}
		// The slow oracle: revert the automaton completely and BFS over it, as distances_to_final() used to be
		//  implemented.
		CHECK(nfa.distances_to_final() == revert(nfa).distances_from_initial());
	}
} // }}}

TEST_CASE("mata::Automaton::distances_to_final and get_terminating_states on edge cases - #740") { // {{{
	SECTION("no final states") {
		Nfa nfa{3};
		nfa.delta.add(0, 0, 1);
		nfa.delta.add(1, 1, 2);
		nfa.initial = {0};
		CHECK(
			nfa.distances_to_final() ==
			std::vector<State>{Limits::max_state, Limits::max_state, Limits::max_state, Limits::max_state}
		);
		CHECK(nfa.get_terminating_states() == StateSet{});
	}

	SECTION("several final states and a self-loop") {
		Nfa nfa{4};
		nfa.delta.add(0, 0, 1);
		nfa.delta.add(0, 1, 2);
		nfa.delta.add(1, 0, 3);
		nfa.delta.add(2, 0, 2); // self-loop that cannot reach a final
		nfa.final = {1, 3};
		nfa.initial = {0};
		CHECK(nfa.distances_to_final() == std::vector<State>{1, 0, Limits::max_state, 0, Limits::max_state});
		CHECK(nfa.get_terminating_states() == StateSet{0, 1, 3});
	}

	SECTION("num_of_states() comes from initial/final rather than delta") {
		Nfa nfa{};
		nfa.initial = {2};
		nfa.final = {5};
		CHECK(nfa.num_of_states() == 6);
		// Only the final state itself is terminating; distances keep one extra sentinel slot.
		CHECK(nfa.get_terminating_states() == StateSet{5});
		CHECK(
			nfa.distances_to_final() == std::vector<State>{
											Limits::max_state, Limits::max_state, Limits::max_state, Limits::max_state,
											Limits::max_state, 0, Limits::max_state
										}
		);
	}

	SECTION("unreachable final state is still a distance-0 target") {
		Nfa nfa{3};
		nfa.initial = {0};
		nfa.final = {2};
		nfa.delta.add(0, 0, 1);
		CHECK(nfa.get_terminating_states() == StateSet{2});
		CHECK(
			nfa.distances_to_final() == std::vector<State>{Limits::max_state, Limits::max_state, 0, Limits::max_state}
		);
	}
} // }}}

TEST_CASE("mata::Automaton::get_terminating_states matches the reverted reachability - #740") { // {{{
	std::mt19937 gen{741};
	for (size_t iteration{0}; iteration < 60; ++iteration) {
		const size_t num_states{std::uniform_int_distribution<size_t>(0, 35)(gen)};
		Nfa nfa{num_states};
		if (num_states == 0) {
			CHECK(nfa.get_terminating_states() == StateSet{});
			continue;
		}
		const auto max_state{static_cast<State>(num_states - 1)};
		for (State state{0}; state < num_states; ++state) {
			const size_t out_degree{std::uniform_int_distribution<size_t>(0, 4)(gen)};
			for (size_t i{0}; i < out_degree; ++i) {
				nfa.delta.add(
					state, std::uniform_int_distribution<mata::Symbol>(0, 3)(gen),
					std::uniform_int_distribution<mata::nfa::State>(0, max_state)(gen)
				);
			}
			if (std::uniform_int_distribution<int>(0, 2)(gen) == 0) { nfa.final.insert(state); }
		}
		// The slow oracle: revert the automaton and compute forward reachability, as get_terminating_states() used
		//  to be implemented. The returned set orders states in ascending order, unlike SparseSet insertion order.
		const StateSet oracle{revert(nfa).get_reachable_states()};
		CHECK(nfa.get_terminating_states() == oracle);
	}
} // }}}

TEST_CASE("mata::nfa::get_useful_states() with brute-force oracle") {
	// Brute-force oracle: simple independent forward and backward reachability
	auto oracle_useful_states = [](const Nfa& aut) -> mata::BoolVector {
		const size_t num_states = aut.num_of_states();
		mata::BoolVector useful(num_states, false);
		if (num_states == 0) { return useful; }

		// Forward reachability from initial states
		mata::BoolVector forward(num_states, false);
		std::vector<State> queue(aut.initial.begin(), aut.initial.end());
		for (const State s : queue) { forward[s] = true; }
		for (size_t i = 0; i < queue.size(); ++i) {
			const State s = queue[i];
			aut.delta.for_each_successor(s, [&](State t) {
				if (!forward[t]) {
					forward[t] = true;
					queue.push_back(t);
				}
			});
		}

		// Backward reachability from final states (using explicit predecessor collection)
		mata::BoolVector backward(num_states, false);
		queue.clear();
		for (const State s : aut.final) {
			if (forward[s]) {
				backward[s] = true;
				queue.push_back(s);
			}
		}

		// Build predecessor list by scanning all transitions
		std::vector<std::vector<State>> predecessors(num_states);
		for (State src = 0; src < num_states; ++src) {
			aut.delta.for_each_successor(src, [&](State tgt) { predecessors[tgt].push_back(src); });
		}

		// Backward BFS using the predecessor list
		for (size_t i = 0; i < queue.size(); ++i) {
			const State t = queue[i];
			for (const State pred : predecessors[t]) {
				if (!backward[pred]) {
					backward[pred] = true;
					queue.push_back(pred);
				}
			}
		}

		// Useful = forward AND backward (intersection)
		for (size_t i = 0; i < num_states; ++i) { useful[i] = forward[i] && backward[i]; }
		return useful;
	};

	SECTION("Empty automaton") {
		Nfa aut;
		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		CHECK(result.empty());
	}

	SECTION("Single initial and final, linear path") {
		Nfa aut(5, {0}, {4});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(2, 'c', 3);
		aut.delta.add(3, 'd', 4);

		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		CHECK(result == mata::BoolVector{1, 1, 1, 1, 1});
	}

	SECTION("Dead ends (unreachable final)") {
		Nfa aut(6, {0}, {5});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(2, 'c', 3);
		// States 4, 5 unreachable

		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		// Only 0, 1, 2, 3 forward-reachable; 3 is not final
		CHECK(result[4] == false);
		CHECK(result[5] == false);
	}

	SECTION("Irrelevant initial/final (non-terminating)") {
		Nfa aut(5, {0}, {3});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);
		aut.delta.add(2, 'c', 2); // Cycle, never reaches 3
		// State 3 is final but unreachable

		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		// No useful states since 3 is unreachable
		CHECK(result.count() == 0);
	}

	SECTION("Isolated useful state (initial equals final)") {
		Nfa aut(3, {0}, {0});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'b', 2);

		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		// Only state 0 (reachable from itself and final)
		CHECK(result == mata::BoolVector{1, 0, 0});
	}

	SECTION("Multiple initials and finals") {
		Nfa aut(7, {0, 1}, {5, 6});
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'b', 3);
		aut.delta.add(2, 'c', 5);
		aut.delta.add(3, 'd', 6);
		aut.delta.add(4, 'e', 5); // 4 unreachable

		const auto result = aut.get_useful_states();
		const auto oracle = oracle_useful_states(aut);
		CHECK(result == oracle);
		CHECK(result[4] == false); // Not reachable
	}

	SECTION("Randomized: 50 random graphs") {
		std::mt19937 gen(42); // Deterministic seed
		for (int test = 0; test < 50; ++test) {
			const size_t num_states = std::uniform_int_distribution<size_t>(5, 50)(gen);
			Nfa aut(num_states);

			// Random initials and finals
			const size_t num_init = std::max(size_t(1), num_states / 4);
			const size_t num_final = std::max(size_t(1), num_states / 4);
			const auto max_state{static_cast<State>(num_states - 1)};
			for (size_t i = 0; i < num_init; ++i) {
				aut.initial.insert(std::uniform_int_distribution<State>(0, max_state)(gen));
			}
			for (size_t i = 0; i < num_final; ++i) {
				aut.final.insert(std::uniform_int_distribution<State>(0, max_state)(gen));
			}

			// Random edges (allow duplicates, the delta will ignore them)
			const size_t num_edges{
				num_states / 2 + std::uniform_int_distribution<size_t>(num_states, 2 * num_states)(gen)
			};
			for (size_t i = 0; i < num_edges; ++i) {
				State src = std::uniform_int_distribution<State>(0, max_state)(gen);
				State tgt = std::uniform_int_distribution<State>(0, max_state)(gen);
				Symbol sym = std::uniform_int_distribution<Symbol>(0, 255)(gen);
				aut.delta.add(src, sym, tgt);
			}

			const auto result = aut.get_useful_states();
			const auto oracle = oracle_useful_states(aut);
			CHECK(result == oracle); // Verify equality with oracle
		}
	}

	SECTION("trim() preserves state renamings") {
		Nfa aut(10, {0}, {9});
		// Linear chain: all useful
		for (State s = 0; s < 9; ++s) { aut.delta.add(s, 'a', s + 1); }

		mata::nfa::StateRenaming renaming;
		const Nfa trimmed = nfa::trim(aut, &renaming);

		// All 10 states should be useful and mapped
		CHECK(renaming.size() == 10);
		for (State s = 0; s < 10; ++s) { CHECK(renaming.count(s) > 0); }
		// Trimmed NFA should have 10 states
		CHECK(trimmed.num_of_states() == 10);
	}
}

TEST_CASE("mata::Automaton::tarjan_scc_discover keeps components and callback behavior - #224") {
	Automaton aut{};
	aut.initial.insert(0);
	aut.delta.add(0, 'a', 1);
	aut.delta.add(1, 'a', 0);
	aut.delta.add(1, 'a', 2);
	aut.delta.add(2, 'b', 3);
	aut.delta.add(3, 'b', 2);
	aut.delta.add(3, 'c', 4);

	std::vector<std::vector<State>> components{};
	std::set<State> all_states{};
	size_t edge_callbacks{0};
	Automaton::TarjanDiscoverCallback callbacks{};
	callbacks.state_discover = [&all_states](const State state) {
		all_states.insert(state);
		return false;
	};
	callbacks.succ_state_discover = [&edge_callbacks](const State from, const State to) {
		REQUIRE(from <= 3);
		REQUIRE(to <= 4);
		++edge_callbacks;
	};
	callbacks.scc_state_discover = [&all_states](const State state) { all_states.insert(state); };
	callbacks.scc_discover = [&components](const std::vector<State>& scc, const std::vector<State>& remaining_stack) {
		(void) remaining_stack;
		components.push_back(scc);
		return false;
	};
	aut.tarjan_scc_discover(callbacks);

	for (std::vector<State>& component : components) { std::ranges::sort(component); }
	std::ranges::sort(components);
	CHECK(components == std::vector<std::vector<State>>{{0, 1}, {2, 3}, {4}});
	CHECK(all_states == std::set<State>{0, 1, 2, 3, 4});
	CHECK(edge_callbacks == 6); // Every reachable transition, once.

	SECTION("state discovery can stop before any SCC is emitted") {
		components.clear();
		callbacks.state_discover = [](const State) { return true; };
		aut.tarjan_scc_discover(callbacks);
		CHECK(components.empty());
	}

	SECTION("an initial-state subset changes the starting point, not the callback contract") {
		components.clear();
		callbacks.state_discover = [&all_states](const State state) {
			all_states.insert(state);
			return false;
		};
		const SparseSet<State> starting_states{std::initializer_list<State>{2}};
		aut.tarjan_scc_discover(callbacks, starting_states);
		for (std::vector<State>& component : components) { std::ranges::sort(component); }
		std::ranges::sort(components);
		CHECK(components == std::vector<std::vector<State>>{{2, 3}, {4}});
	}
	SECTION("a stateful callback keeps its state across traversals") {
		// The wrapper used to copy the std::functions, so the counter reset on every traversal.
		unsigned discovered{0};
		Automaton::TarjanDiscoverCallback stateful{};
		stateful.state_discover = [&discovered](const State) {
			++discovered;
			return discovered == 2 || discovered == 4;
		};
		aut.tarjan_scc_discover(stateful);
		CHECK(discovered == 2); // Stopped at the second state.
		aut.tarjan_scc_discover(stateful);
		CHECK(discovered == 4); // Continued counting, not restarted from the copy.
	}
}

TEST_CASE("mata::nfa::Nfa::print_to_dot() prints the edges of a state in ascending target order (#749)") {
	// Reproduces https://github.com/VeriFIT/mata/issues/749: hoisting the map grouping the symbols by target out of
	//  the per-source loop (in #915) kept its bucket count across sources, so the edges of a state printed in an
	//  order that depended on the states printed before it (state 1 printed 1 -> 14, 1 -> 2, 1 -> 1 here).
	Nfa nfa{15};
	for (State target{1}; target <= 14; ++target) { nfa.delta.add(0, 0, target); }
	for (const State target : {1u, 2u, 14u}) { nfa.delta.add(1, 0, target); }

	std::vector<std::string> edges_of_one;
	std::istringstream dot_lines{nfa.print_to_dot()};
	for (std::string line; std::getline(dot_lines, line);) {
		if (line.starts_with("1 -> ")) { edges_of_one.push_back(line); }
	}
	CHECK(
		edges_of_one ==
		std::vector<std::string>{"1 -> 1 [label=\"0\"];", "1 -> 2 [label=\"0\"];", "1 -> 14 [label=\"0\"];"}
	);
}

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
