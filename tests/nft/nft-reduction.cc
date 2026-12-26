/** @file
 * @brief Tests for minimization and size reduction of NFTs.
 */

#include <algorithm>
#include <limits>
#include <optional>
#include <random>
#include <ranges>
#include <sstream>
#include <unordered_set>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "../../src/simulation-pairs.hh"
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

TEST_CASE("mata::nft::minimize() for profiling", "[.profiling],[minimize]") {
	Nft aut(4);
	Nft result;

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

TEST_CASE("mata::nft::minimize()", "[minimize]") {
	SECTION("Equivalent branches merge") {
		Nft aut{Nft::with_levels(2, 1, {0}, {0})};
		aut.insert_word(0, {'a', 'x'}, 0);
		aut.insert_word(0, {'b', 'x'}, 0);
		aut.insert_word(0, {'a', 'x'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.is_deterministic());
		CHECK(minimized.num_of_states() == 2);
		CHECK(minimized.levels.num_of_levels == 2);
	}

	SECTION("Nondeterminism is resolved") {
		Nft aut{Nft::with_levels(2, 2, {0}, {1})};
		aut.insert_word(0, {'a', 'x'}, 1);
		aut.insert_word(0, {'a', 'y'}, 1);
		aut.insert_word(0, {'a', 'x', 'b', 'z'}, 1);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.is_deterministic());
		CHECK(minimized.num_of_states() == 5);
		CHECK(minimized.is_in_lang_by_levels({{'a', 'b'}, {'x', 'z'}}));
		CHECK_FALSE(minimized.is_in_lang_by_levels({{'a', 'b'}, {'y', 'z'}}));
	}

	SECTION("Jumps are read by the jump mode") {
		// (aaa)* and (b c c)* interleaved: a jump over a whole round, and a jump over the last two levels.
		Nft aut{Nft::with_levels(3, 1, {0}, {0})};
		const State middle{aut.add_state_with_level(1)};
		aut.delta.add(0, 'a', 0);
		aut.delta.add(0, 'b', middle);
		aut.delta.add(middle, 'c', 0);
		const Nft repeated{minimize(aut, JumpMode::RepeatSymbol)};
		CHECK(are_equivalent(repeated, aut, JumpMode::RepeatSymbol));
		CHECK_FALSE(repeated.contains_jump_transitions());
		CHECK(repeated.num_of_states() == 5);
		CHECK(repeated.is_in_lang_by_levels({{'b', 'a'}, {'c', 'a'}, {'c', 'a'}}));
		const Nft appended{minimize(aut, JumpMode::AppendDontCares)};
		CHECK(are_equivalent(appended, aut, JumpMode::AppendDontCares));
		CHECK_FALSE(appended.contains_jump_transitions());
		// After "a DONT_CARE" and "b c", only DONT_CARE completes the round.
		CHECK(appended.num_of_states() == 4);
	}

	SECTION("EPSILON is a literal symbol") {
		Nft aut{Nft::with_levels(2, 1, {0}, {0})};
		aut.insert_word(0, {'a', EPSILON}, 0);
		aut.insert_word(0, {EPSILON, 'a'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.num_of_states() == 3);
		CHECK(minimized.is_in_lang_by_levels({{'a'}, {'a'}}));
		CHECK(minimized.is_in_lang_by_levels({{'a'}, {}}));
		CHECK_FALSE(minimized.is_in_lang_by_levels({{'b'}, {}}));
	}

	SECTION("Empty language") {
		Nft aut{Nft::with_levels(3, 1, {0}, {})};
		aut.insert_word(0, {'a', 'b', 'c'}, 0);
		const Nft minimized{minimize(aut)};
		CHECK(minimized.is_lang_empty());
		CHECK(minimized.num_of_states() == 1);
		CHECK(minimized.levels.num_of_levels == 3);
	}

	SECTION("One level, with the alphabets kept") {
		Nft aut{Nft::with_levels(1, 3, {0}, {1, 2})};
		aut.alphabets = std::make_shared<AlphabetLevels>(AlphabetLevels{std::make_shared<IntAlphabet>()});
		aut.delta.add(0, 'a', 1);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(1, 'b', 1);
		aut.delta.add(2, 'b', 2);
		const Nft minimized{minimize(aut)};
		CHECK(are_equivalent(minimized, aut));
		CHECK(minimized.num_of_states() == 2);
		CHECK(minimized.alphabets == aut.alphabets);
	}
}

TEST_CASE("mata::nft::fw-direct-simulation()") { // {{{
	Nft aut;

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

	Nft aut_big(9);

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

	SECTION("more than one level") {
		aut.add_state_with_level(0, 0);
		aut.add_state_with_level(1, 0);
		aut.add_state_with_level(2, 1);
		aut.add_state_with_level(3, 0);

		aut.initial.insert(0);
		aut.final.insert(3);

		aut.delta.add(0, 'a', 1);
		aut.delta.add(1, 'a', 3);
		aut.delta.add(0, 'a', 2);
		aut.delta.add(2, 'a', 3);

		Simlib::Util::BinaryRelation sim_for_nfa = mata::nfa::algorithms::compute_relation(aut.to_nfa_copy());
		Simlib::Util::BinaryRelation sim_for_nft = compute_relation(aut);

		CHECK(sim_for_nfa.get(0, 0));
		CHECK(!sim_for_nfa.get(0, 1));
		CHECK(!sim_for_nfa.get(0, 2));
		CHECK(!sim_for_nfa.get(0, 3));
		CHECK(!sim_for_nfa.get(1, 0));
		CHECK(sim_for_nfa.get(1, 1));
		CHECK(sim_for_nfa.get(1, 2));
		CHECK(!sim_for_nfa.get(1, 3));
		CHECK(!sim_for_nfa.get(2, 0));
		CHECK(sim_for_nfa.get(2, 1));
		CHECK(sim_for_nfa.get(2, 2));
		CHECK(!sim_for_nfa.get(2, 3));
		CHECK(!sim_for_nfa.get(3, 0));
		CHECK(!sim_for_nfa.get(3, 1));
		CHECK(!sim_for_nfa.get(3, 2));
		CHECK(sim_for_nfa.get(3, 3));

		CHECK(sim_for_nft.get(0, 0));
		CHECK(!sim_for_nft.get(0, 1));
		CHECK(!sim_for_nft.get(0, 2));
		CHECK(!sim_for_nft.get(0, 3));
		CHECK(!sim_for_nft.get(1, 0));
		CHECK(sim_for_nft.get(1, 1));
		CHECK(!sim_for_nft.get(1, 2));
		CHECK(!sim_for_nft.get(1, 3));
		CHECK(!sim_for_nft.get(2, 0));
		CHECK(!sim_for_nft.get(2, 1));
		CHECK(sim_for_nft.get(2, 2));
		CHECK(!sim_for_nft.get(2, 3));
		CHECK(!sim_for_nft.get(3, 0));
		CHECK(!sim_for_nft.get(3, 1));
		CHECK(!sim_for_nft.get(3, 2));
		CHECK(sim_for_nft.get(3, 3));
	}

	// The level and final constraints used to be self-loops over `max_used_symbol + 1` and
	//  `max_used_symbol + 2 + level`. EPSILON is the largest `Symbol`, so an NFT that uses it made
	//  those markers wrap onto the real symbols 0, 1, 2, ... and states on different levels became
	//  indistinguishable from each other.
	SECTION("EPSILON in the delta does not relate states on different levels - issue #727") {
		Nft nft{Nft::with_levels(2, 3)};
		nft.levels[0] = 0;
		nft.levels[1] = 1;
		nft.levels[2] = 0;
		nft.initial.insert(0);
		nft.delta.add(2, EPSILON, 2); // Makes EPSILON the largest used symbol.
		nft.delta.add(0, 2, 0); // Symbol 2 is what the old level marker of level 0 wrapped onto.
		nft.delta.add(1, 1, 1); // Symbol 1 is what the old level marker of level 1 wrapped onto.
		REQUIRE(nft.delta.get_max_symbol() == EPSILON);

		const Simlib::Util::BinaryRelation relation{
			algorithms::compute_relation(nft, ParameterMap{{"relation", "simulation"}, {"direction", "forward"}})
		};
		CHECK(!relation.get(0, 1));
		CHECK(!relation.get(1, 0));
		CHECK(!relation.get(1, 2));
		CHECK(!relation.get(2, 1));

		// States 0 and 1 used to simulate each other, so the reduction merged two levels into one.
		const Nft reduced{reduce(nft, nullptr, ParameterMap{{"algorithm", "simulation"}})};
		CHECK(reduced.num_of_states() == 3);
		CHECK(reduced.levels.num_of_levels == 2);
	}
} // }}

TEST_CASE("mata::nft::reduce() is the quotient by the simulation of large transducers") {
	// Large enough even after merging the states with identical successors, and with few symbols, so that the
	//  simulation is not computed by rows of bits.
	constexpr size_t num_of_states{6'000};
	const ParameterMap simulation_params{{"relation", "simulation"}, {"direction", "forward"}};
	Nft nft{Nft::with_levels(2)};
	for (State state{0}; state < num_of_states; ++state) { nft.add_state_with_level(state % 2); }
	nft.initial.insert(0);
	bool are_pairs_expected{true};

	SECTION("acyclic with wide posts") {
		std::mt19937 rng{42};
		const auto draw = [&](const size_t bound) { return static_cast<size_t>(rng() % bound); };
		for (State state{0}; state < num_of_states; ++state) {
			if (draw(16) == 0) { nft.final.insert(state); }
			const size_t num_of_later{(num_of_states - state) / 2};
			for (size_t i{0}, degree{1 + draw(3)}; i < degree && num_of_later > 0; ++i) {
				const Symbol symbol{'a' + static_cast<Symbol>(draw(3))};
				nft.delta.add(state, symbol, static_cast<State>(state + 1 + (2 * draw(num_of_later))));
			}
		}
		for (State source{0}; source < 4; ++source) {
			for (size_t i{0}; i < 200; ++i) {
				nft.delta.add(source, 'd', static_cast<State>(source + 1 + (2 * draw(2'000))));
			}
		}
		// Two states with different successors simulate each other: a target of the second one is simulated by the
		//  common target.
		size_t num_of_added{0};
		for (State target{0}; target < num_of_states && num_of_added < 10; ++target) {
			if (nft.delta[target].size() < 2) { continue; }
			++num_of_added;
			const Level level{nft.levels[target]};
			const State simulated{nft.add_state_with_level(level)};
			nft.delta.mutable_state_post(simulated).push_back(SymbolPost{nft.delta[target].front()});
			const State first{nft.add_state_with_level(1 - level)};
			const State second{nft.add_state_with_level(1 - level)};
			nft.delta.add(first, 'e', target);
			nft.delta.add(second, 'e', target);
			nft.delta.add(second, 'e', simulated);
			nft.delta.add(first, 'f', target);
			nft.delta.add(second, 'f', target);
		}
		REQUIRE(num_of_added == 10);
	}

	SECTION("one cycle, whose states differ only in the distance to the final state") {
		for (State state{0}; state < num_of_states; ++state) {
			nft.delta.add(state, 'a', static_cast<State>((state + 1) % num_of_states));
		}
		nft.final.insert(0);
	}

	SECTION("one cycle of final states, which are too similar to compare only some pairs") {
		are_pairs_expected = false;
		for (State state{0}; state < num_of_states; ++state) {
			nft.delta.add(state, 'a', static_cast<State>((state + 1) % num_of_states));
			nft.final.insert(state);
		}
	}

	SECTION("similar states, whose many common targets are too many to compare for every pair") {
		are_pairs_expected = false;
		constexpr State num_of_similar{200};
		constexpr State simulating{3 * num_of_similar};
		constexpr State final_state{simulating + 1};
		nft = Nft::with_levels(1);
		for (State state{0}; state <= final_state; ++state) { nft.add_state_with_level(0); }
		nft.initial.insert(0);
		nft.final.insert(final_state);
		for (State source{0}; source < num_of_similar; ++source) {
			const State common{num_of_similar + source};
			const State distinct{2 * num_of_similar + source};
			for (State i{0}; i < num_of_similar; ++i) { nft.delta.add(source, 'a', num_of_similar + i); }
			nft.delta.add(source, 'a', distinct);
			// The distinct targets simulate each other, although their successors differ.
			nft.delta.add(distinct, 'b', common);
			nft.delta.add(distinct, 'b', simulating);
			const Symbol symbol{'c' + static_cast<Symbol>(source)};
			nft.delta.add(common, symbol, final_state);
			nft.delta.add(simulating, symbol, final_state);
		}
	}

	SECTION("states, which have to be compared with states with many more symbols") {
		are_pairs_expected = false;
		constexpr State num_of_simulated{200};
		constexpr State source{num_of_simulated + 4};
		constexpr State final_state{source + 1};
		nft = Nft::with_levels(1);
		for (State state{0}; state <= final_state; ++state) { nft.add_state_with_level(0); }
		nft.initial.insert(source);
		nft.final.insert(final_state);
		for (State state{0}; state < source; ++state) {
			nft.delta.add(source, 0, state);
			if (state >= num_of_simulated) {
				for (Symbol symbol{1}; symbol < 1'500; ++symbol) { nft.delta.add(state, symbol, final_state); }
			}
			nft.delta.add(state, 1'500, final_state);
		}
	}

	const std::span<const Level> levels{nft.levels.data(), nft.levels.size()};
	CHECK(mata::simulation::pair_fw_direct_simulation(nft, levels).has_value() == are_pairs_expected);

	const auto relation{algorithms::compute_relation(nft, simulation_params)};
	std::vector<size_t> representatives;
	relation.get_symmetric_quotient_projection(representatives);
	StateRenaming renaming;
	const Nft reduced{reduce(nft, &renaming)};

	size_t num_of_classes{0};
	bool are_classes_same{true};
	bool are_posts_same{true};
	for (State state{0}; state < nft.num_of_states(); ++state) {
		are_classes_same &= renaming.at(state) == renaming.at(static_cast<State>(representatives[state]));
		if (representatives[state] != state) { continue; }
		++num_of_classes;
		StatePost expected;
		for (const SymbolPost& symbol_post : nft.delta[state]) {
			SmallStateSet targets;
			for (const State target : symbol_post.targets) {
				if (std::ranges::none_of(symbol_post.targets, [&](const State other) {
						return representatives[target] != representatives[other] && relation.get(target, other);
					})) {
					targets.insert(renaming.at(target));
				}
			}
			expected.push_back(SymbolPost{symbol_post.symbol, std::move(targets)});
		}
		are_posts_same &= reduced.delta[renaming.at(state)] == expected;
	}
	CHECK(are_classes_same);
	CHECK(are_posts_same);
	CHECK(reduced.num_of_states() == num_of_classes);
}

TEST_CASE("mata::nft::reduce_size_by_simulation()") {
	Nft aut;
	StateRenaming state_renaming;

	SECTION("empty automaton") {
		Nft result = reduce(aut, &state_renaming);

		REQUIRE(result.delta.empty());
		REQUIRE(result.initial.empty());
		REQUIRE(result.final.empty());
	}

	SECTION("simple automaton") {
		aut.add_state(2);
		aut.initial.insert(1);

		aut.final.insert(2);
		Nft result = reduce(aut, &state_renaming);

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

		Nft result = reduce(aut, &state_renaming);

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
		Nft result = reduce(aut.trim(), &state_renaming);
		CHECK(are_equivalent(result, aut));
	}

	SECTION("multiple tapes") {
		aut.add_state_with_level(0, 0);
		aut.add_state_with_level(1, 0);
		aut.initial = {0};
		aut.final = {1};
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		aut.add_transition_by_levels(0, {'a', 'a'}, 1);
		REQUIRE(aut.num_of_states() == 5);
		Nft result = reduce(aut, &state_renaming);
		CHECK(are_equivalent(result, aut));
		REQUIRE(result.num_of_states() == 3);
		REQUIRE(state_renaming.size() == 5);
		State middle_state = state_renaming.at(2);
		CHECK(middle_state == state_renaming.at(3));
		CHECK(middle_state == state_renaming.at(4));
		CHECK(result.delta.contains(state_renaming.at(0), 'a', middle_state));
		CHECK(result.delta.contains(middle_state, 'a', state_renaming.at(1)));
		REQUIRE(result.levels.num_of_levels == 2);
		CHECK(result.levels[state_renaming.at(0)] == 0);
		CHECK(result.levels[state_renaming.at(1)] == 0);
		CHECK(result.levels[middle_state] == 1);
	}

	SECTION("states with identical successors on different levels stay apart") {
		// State 1 reads `a` on the second tape only; state 2 jumps over both tapes with it.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'c', 2);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(2, 'a', 3);

		const Nft reduced{reduce(nft, &state_renaming)};
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("states whose successors become identical by a merge on different levels stay apart") {
		// States 3 and 4 are merged first; only then do states 1 and 2 have identical successors.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0, 0}}, 5, {0}, {3, 4})};
		nft.delta.add(0, 'b', 1);
		nft.delta.add(0, 'c', 2);
		nft.delta.add(1, 'a', 3);
		nft.delta.add(2, 'a', 4);

		const Nft reduced{reduce(nft, &state_renaming)};
		CHECK(state_renaming.at(3) == state_renaming.at(4));
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("mapped targets deduplicate exactly at the bitmap boundaries") {
		for (const State padding : {State{0}, State{60}, State{61}, State{64}, State{65}, State{2'100}}) {
			CAPTURE(padding);
			for (const State fanout : {State{31}, State{32}, State{33}, State{64}, State{65}, State{128}}) {
				CAPTURE(fanout);
				Nft nft{Nft::with_levels(1, padding + fanout + 1)};
				for (State q{0}; q < padding; ++q) {
					nft.final.insert(q);
					nft.delta.add(q, 2'000 + q, q);
				}
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) { nft.final.insert(q); }
				nft.initial.insert(padding + fanout);
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) {
					nft.delta.add(padding + fanout, 1, q);
				}

				const Nft reduced{reduce(nft, &state_renaming)};
				Nft expected{Nft::with_levels(Levels{1, std::vector<Level>(padding + 2, 0)}, padding + 2)};
				for (State q{0}; q < padding; ++q) {
					expected.final.insert(q);
					expected.delta.add(q, 2'000 + q, q);
				}
				expected.initial.insert(padding + 1);
				expected.final.insert(padding);
				expected.delta.add(padding + 1, 1, padding);

				CHECK(reduced.is_identical(expected));
				for (State q{0}; q < padding; ++q) { CHECK(state_renaming.at(q) == q); }
				for (State q{static_cast<State>(padding)}; q < padding + fanout; ++q) {
					CHECK(state_renaming.at(q) == padding);
				}
				CHECK(state_renaming.at(padding + fanout) == padding + 1);
			}
		}
	}

	// The marker self-loops that encoded "final" and "level" were derived from the largest used symbol
	//  in `Symbol` arithmetic. EPSILON is the largest `Symbol`, so an NFT using it wrapped the final
	//  marker onto symbol 0 and the level markers onto 1 + level; with DONT_CARE (EPSILON - 1) as the
	//  largest symbol the level markers wrapped onto the level numbers themselves. Either way the
	//  markers landed on real transitions and the reduction merged states it must keep apart.
	SECTION("EPSILON in the delta does not change the language - issue #727") {
		Nft nft{Nft::with_levels(Levels{1, std::vector<Level>(4, 0)}, 4, {0, 3}, {1})};
		nft.delta.add(0, 0, 0);
		nft.delta.add(3, 5, 1);
		nft.delta.add(0, EPSILON, 2);
		nft.delta.add(1, EPSILON, 2);

		const Nft reduced{reduce(nft)};
		const std::vector<Word> word{{5}};
		REQUIRE(nft.is_in_lang_by_levels(word));
		CHECK(reduced.is_in_lang_by_levels(word));
		CHECK(are_equivalent(nft, reduced));
	}

	SECTION("DONT_CARE as the largest symbol does not change the language - issue #727") {
		Nft nft{Nft::with_levels(Levels{1, std::vector<Level>(5, 0)}, 5, {0, 2}, {3})};
		nft.delta.add(0, 7, 1);
		nft.delta.add(1, 0, 1);
		nft.delta.add(1, 5, 3);
		nft.delta.add(2, 5, 3);
		nft.delta.add(3, DONT_CARE, 4);

		const Nft reduced{reduce(nft)};
		const std::vector<Word> word{{0, 5}};
		REQUIRE(!nft.is_in_lang_by_levels(word));
		CHECK(!reduced.is_in_lang_by_levels(word));
		CHECK(are_equivalent(nft, reduced));
	}
}

TEST_CASE("mata::nft::reduce() by bisimulation") {
	StateRenaming state_renaming;

	SECTION("states with the same predecessors merge, which simulation cannot do") {
		// States 1 and 2 are entered the same way but continue differently: neither simulates the other.
		Nft nft{Nft::with_levels(Levels{1, {0, 0, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 3);
		nft.delta.add(2, 'c', 3);
		REQUIRE(reduce(nft).num_of_states() == 4);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(reduced.num_of_states() == 3);
		CHECK(state_renaming.at(1) == state_renaming.at(2));
		CHECK(are_equivalent(reduced, nft));
	}

	SECTION("states with the same predecessors on different levels stay apart") {
		// State 1 reads the second tape; state 2 is a zero-level state reached by a jump over both tapes.
		Nft nft{Nft::with_levels(Levels{2, {0, 1, 0, 0}}, 4, {0}, {3})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 3);
		nft.delta.add(2, 'b', 3);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(state_renaming.at(1) != state_renaming.at(2));
		CHECK(reduced.levels[state_renaming.at(1)] == 1);
		CHECK(reduced.levels[state_renaming.at(2)] == 0);
		CHECK(are_equivalent(reduced, nft));
	}

	SECTION("an initial and a non-initial state with the same predecessors stay apart") {
		Nft nft{Nft::with_levels(Levels{1, {0, 0, 0}}, 3, {0, 1}, {2})};
		nft.delta.add(0, 'a', 1);
		nft.delta.add(0, 'a', 2);
		nft.delta.add(1, 'b', 2);

		const Nft reduced{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(are_equivalent(reduced, nft));
		CHECK(!reduced.is_in_lang(Word{'a', 'a'}));
	}

	SECTION("one pair stops before the fixed point") {
		Nft nft{Nft::with_levels(1, 4)};
		nft.initial = {0};
		nft.final = {3};
		nft.delta.add(0, 1, 1);
		nft.delta.add(0, 1, 2);
		nft.delta.add(1, 1, 0);
		nft.delta.add(3, 0, 0);
		nft.delta.add(3, 3, 3);
		const Nft once{reduce(nft, &state_renaming, {{"algorithm", "bisimulation-once"}})};
		CHECK(once.num_of_states() == 2);
		CHECK(once.delta.num_of_transitions() == 3);
		CHECK(are_equivalent(once, nft));
		const Nft exhaustive{reduce(nft, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(exhaustive.num_of_states() == 2);
		CHECK(exhaustive.delta.num_of_transitions() == 3);
		CHECK(are_equivalent(exhaustive, nft));

		Nft transitions_only{Nft::with_levels(1, 3)};
		transitions_only.initial = {0};
		transitions_only.final = {2};
		transitions_only.delta.add(2, 1, 1);
		transitions_only.delta.add(2, 1, 2);
		const Nft once_transitions{reduce(transitions_only, nullptr, {{"algorithm", "bisimulation-once"}})};
		CHECK(once_transitions.num_of_states() == 2);
		CHECK(once_transitions.delta.num_of_transitions() == 1);
		CHECK(are_equivalent(once_transitions, transitions_only));
		const Nft exhaustive_transitions{reduce(transitions_only, nullptr, {{"algorithm", "bisimulation"}})};
		CHECK(exhaustive_transitions.num_of_states() == 2);
		CHECK(exhaustive_transitions.delta.num_of_transitions() == 2);
		CHECK(are_equivalent(exhaustive_transitions, transitions_only));
	}

	SECTION("a level outside the declared range is rejected") {
		const Nft parsed{
			builder::parse_from_mata(std::string{"@NFT-explicit\n%LevelsNum 2\n%Levels q:3\n%Initial q\n%Final q\n"})
		};
		Nft missing{Nft::with_levels(Levels{2, {0, 0}}, 2, {0}, {1})};
		missing.levels.resize(1);
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			CHECK_THROWS_AS(reduce(parsed, nullptr, {{"algorithm", algorithm}}), std::invalid_argument);
			CHECK_THROWS_AS(reduce(missing, nullptr, {{"algorithm", algorithm}}), std::invalid_argument);
		}
	}

	SECTION("unused declared levels do not determine storage") {
		const Nft nft{
			builder::parse_from_mata(std::string{"@NFT-explicit\n%LevelsNum 100000000\n%Initial q\n%Final q\n"})
		};
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			const Nft reduced{reduce(nft, nullptr, {{"algorithm", algorithm}})};
			CHECK(reduced.num_of_states() == 1);
		}
	}

	SECTION("used levels above the number of states are kept apart") {
		constexpr Level high{99'999'998};
		// States 1 and 2 are bisimilar; state 3 differs from them only in its level.
		Nft nft{Nft::with_levels(Levels{100'000'000, {0, high, high, high + 1, 0}}, 5, {0}, {4})};
		for (State state{1}; state <= 3; ++state) {
			nft.delta.add(0, 'a', state);
			nft.delta.add(state, 'b', 4);
		}
		for (const char* const algorithm : {"bisimulation", "bisimulation-once"}) {
			const Nft reduced{reduce(nft, nullptr, {{"algorithm", algorithm}})};
			CHECK(reduced.num_of_states() == 4);
			CHECK(std::ranges::count(reduced.levels, high) == 1);
			CHECK(std::ranges::count(reduced.levels, high + 1) == 1);
		}
	}

	SECTION("many levels do not make distance seeding quadratic") {
		constexpr size_t num_of_levels{10'000};
		std::vector<Level> levels(num_of_levels + 1, 0);
		for (State state{1}; state < num_of_levels; ++state) { levels[state] = state; }
		Nft nft{Nft::with_levels(Levels{num_of_levels, std::move(levels)}, num_of_levels + 1, {0}, {num_of_levels})};
		for (State state{0}; state < num_of_levels; ++state) { nft.delta.add(state, 'a', state + 1); }
		const Nft reduced{reduce(nft, nullptr, {{"algorithm", "bisimulation-once"}})};
		CHECK(reduced.num_of_states() == num_of_levels + 1);
	}

	SECTION("empty automaton") {
		const Nft reduced{reduce(Nft{}, &state_renaming, {{"algorithm", "bisimulation"}})};
		CHECK(reduced.num_of_states() == 0);
		CHECK(state_renaming.empty());
	}
}
