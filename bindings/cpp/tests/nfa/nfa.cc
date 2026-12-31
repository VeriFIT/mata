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

	SECTION("inputs over different symbols throw until each is complete over the symbols of both") {
		Nfa rhs{1, {0}, {0}};
		rhs.delta.add(0, 'b', 0);
		CHECK_THROWS_AS(union_det_complete(lhs, rhs), std::invalid_argument);
		CHECK_THROWS_AS(union_det_complete(rhs, lhs), std::invalid_argument);

		// No word is missed when one input accepts none.
		Nfa no_words{rhs};
		no_words.final.clear();
		CHECK(are_equivalent(union_det_complete(lhs, no_words), lhs));
		CHECK(are_equivalent(union_det_complete(no_words, lhs), lhs));

		const mata::utils::OrdVector<Symbol> symbols{'a', 'b'};
		lhs.make_complete(symbols);
		CHECK_THROWS_AS(union_det_complete(lhs, rhs), std::invalid_argument);
		rhs.make_complete(symbols);
		const Nfa result{union_det_complete(lhs, rhs)};
		for (const mata::Word& word : std::vector<mata::Word>{{}, {'a'}, {'b'}, {'a', 'a'}, {'b', 'b'}}) {
			CHECK(result.is_in_lang(Run{word}));
		}
		CHECK(!result.is_in_lang(Run{mata::Word{'a', 'b'}}));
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

TEST_CASE("mata::nfa steps to states past the last one") {
	Nfa aut{300, {0}, {1}};
	StatePost& post{aut.delta.mutable_state_post(0)};
	post.push_back(SymbolPost{'a', StateSet{1, 700}});
	StateSet many{};
	for (State state{0}; state < 200; ++state) { many.push_back(3 * state + 2); }
	post.push_back(SymbolPost{'b', many});
	aut.delta.mutable_state_post(1).push_back(SymbolPost{'b', StateSet{1, 900}});
	aut.delta.mutable_state_post(1).push_back(SymbolPost{EPSILON, StateSet{800}});

	CHECK(aut.post(StateSet{0}, 'a') == StateSet{1, 700});
	many.insert(1);
	many.insert(900);
	CHECK(aut.post(StateSet{0, 1}, 'b') == many);
	CHECK(aut.mk_epsilon_closure(StateSet{0, 1}) == StateSet{0, 1, 800});
	CHECK(aut.is_in_lang(Word{'a', 'b'}));
	CHECK(!aut.is_complete(OrdVector<Symbol>{'a', 'b', EPSILON}));
	CHECK(aut.decode_utf8().delta.num_of_transitions() == 205);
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
