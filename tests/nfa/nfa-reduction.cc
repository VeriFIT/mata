/** @file
 * @brief Tests for minimization and size reduction of NFAs.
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
#include "../../src/simulation-pairs.hh"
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

TEST_CASE("mata::nfa::reduce() is the quotient by the simulation of large cyclic automata") {
	// With few symbols, the automaton stays too large for bit rows even after merging bisimilar states.
	constexpr size_t num_of_states{6'000};
	std::mt19937 rng{42};
	const auto draw = [&](const size_t bound) { return static_cast<State>(rng() % bound); };
	Nfa nfa{num_of_states};
	nfa.initial.insert(0);
	const auto check_quotient = [&] {
		const auto relation{compute_partition_relation(nfa, {{"relation", "simulation"}, {"direction", "forward"}})};
		std::vector<size_t> representatives;
		relation.get_symmetric_quotient_projection(representatives);
		StateRenaming expected_renaming;
		const Nfa expected{quotient_by_simulation(nfa, relation, representatives, nullptr, &expected_renaming)};
		StateRenaming renaming;
		CHECK(reduce(nfa, &renaming).is_identical(expected));
		CHECK(renaming == expected_renaming);
		return expected.num_of_states();
	};

	SECTION("few similar states") {
		const bool has_posts_without_targets{GENERATE(false, true)};
		// The states of a single cycle differ only in the distance to the final state.
		const bool is_single_cycle{GENERATE(false, true)};
		CAPTURE(has_posts_without_targets, is_single_cycle);
		if (is_single_cycle) { nfa.final.insert(0); }
		for (State state{0}; state < num_of_states; ++state) {
			nfa.delta.add(state, 'a', static_cast<State>((state + 1) % num_of_states));
			if (is_single_cycle) { continue; }
			for (size_t i{0}; i < 2; ++i) { nfa.delta.add(state, 'a' + draw(3), draw(num_of_states)); }
			if (draw(16) == 0) { nfa.final.insert(state); }
		}
		// Two states with different successors simulate each other: a target of the second one is simulated by the
		//  common target.
		for (State target{0}; target < 10; ++target) {
			const State simulated{nfa.add_state()};
			nfa.delta.add(simulated, 'a', target + 1);
			nfa.delta.add(target, 'b', target + 1); // The simulated state is not bisimilar to the target.
			const State first{nfa.add_state()};
			const State second{nfa.add_state()};
			nfa.delta.add(first, 'a', target);
			nfa.delta.add(second, 'a', target);
			nfa.delta.add(second, 'a', simulated);
			if (has_posts_without_targets) {
				// No transitions, so the states still simulate each other. No state reads 'd', the rarest symbol.
				nfa.delta.mutable_state_post(second).emplace_back('b');
				nfa.delta.mutable_state_post(second).emplace_back('d');
			}
		}
		CHECK(mata::simulation::pair_fw_direct_simulation(nfa).has_value());
		const size_t num_of_classes{check_quotient()};
		CHECK(num_of_classes < nfa.num_of_states());
		CHECK(num_of_classes > num_of_states / 2);
	}

	SECTION("all states are equivalent") {
		for (State state{0}; state < num_of_states; ++state) {
			nfa.delta.add(state, 'a', static_cast<State>((state + 1) % num_of_states));
			nfa.delta.add(state, 'a', draw(num_of_states));
			nfa.final.insert(state);
		}
		CHECK_FALSE(mata::simulation::pair_fw_direct_simulation(nfa).has_value());
		CHECK(check_quotient() == 1);
	}
	SECTION("dense automata use the simulation engine directly") {
		constexpr State dense_states{256};
		Nfa dense{dense_states};
		for (State p{0}; p < dense_states; ++p) {
			if (p % 2 == 0) { dense.final.insert(p); }
			for (State q{0}; q < dense_states; ++q) { dense.delta.add(p, 'a', q); }
		}
		CHECK_FALSE(mata::simulation::pair_fw_direct_simulation(dense).has_value());
	}
	SECTION("dense root candidates use the simulation engine directly") {
		constexpr State dense_states{64};
		Nfa dense{dense_states};
		for (State p{0}; p < dense_states; ++p) {
			for (State q{0}; q < dense_states; ++q) { dense.delta.add(p, 'a', q); }
		}
		CHECK_FALSE(mata::simulation::pair_fw_direct_simulation(dense).has_value());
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
