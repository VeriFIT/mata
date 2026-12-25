/** @file
 * @brief Tests for reachable, terminating and useful states of NFAs and for trimming.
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
