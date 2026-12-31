#include <catch2/catch_test_macros.hpp>

#include "mata/core/graph-index.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"

#include <algorithm>
#include <limits>
#include <random>
#include <stdexcept>
#include <vector>

using namespace mata;
using mata::internal::build_predecessor_index;

namespace {

/// Reference: the sources of every target by a direct scan of the relation, one for each transition.
std::vector<std::vector<State>>
	scan_predecessors(const nfa::Delta& delta, const size_t num_of_states, const BoolVector* const source_filter) {
	std::vector<std::vector<State>> predecessors(num_of_states);
	for (const auto& [source, symbol, target] : delta.transitions()) {
		if (source_filter == nullptr || (*source_filter)[source]) { predecessors[target].push_back(source); }
	}
	return predecessors;
}

void check_against_scan(const nfa::Delta& delta, const size_t num_of_states, const BoolVector* const source_filter) {
	const auto index{
		source_filter == nullptr ? build_predecessor_index(delta, num_of_states)
								 : build_predecessor_index(delta, num_of_states, source_filter)
	};
	const auto expected{scan_predecessors(delta, num_of_states, source_filter)};
	for (State target{0}; target < num_of_states; ++target) {
		REQUIRE(std::ranges::equal(index.predecessors(target), expected[target]));
	}
}

/// A random relation with empty posts, sparse symbols, epsilons, self-loops and duplicate insertions.
nfa::Delta random_delta(std::mt19937& rng, const size_t num_of_states) {
	nfa::Delta delta{};
	delta.allocate(num_of_states);
	const std::vector<Symbol> symbols{0, 1, 2, 3, 1'000'000, nfa::EPSILON};
	for (size_t i{0}, count{rng() % (num_of_states * 3 + 1)}; i < count; ++i) {
		const auto source{static_cast<State>(rng() % num_of_states)};
		const auto target{static_cast<State>(rng() % num_of_states)};
		const Symbol symbol{symbols[rng() % symbols.size()]};
		delta.add(source, symbol, target);
		if (i % 5 == 0) { delta.add(source, symbol, target); }
	}
	return delta;
}

} // namespace

TEST_CASE("mata::internal::build_predecessor_index() lists the sources of every target", "[core][graph-index]") {
	std::mt19937 rng{7};
	for (unsigned round{0}; round < 200; ++round) {
		const size_t num_of_states{1 + rng() % 24};
		const nfa::Delta delta{random_delta(rng, num_of_states)};
		INFO("round " << round);
		check_against_scan(delta, num_of_states, nullptr);

		BoolVector even(num_of_states, false);
		for (size_t state{0}; state < num_of_states; state += 2) { even[state] = true; }
		check_against_scan(delta, num_of_states, &even);
	}
}

TEST_CASE("mata::internal::build_predecessor_index() of a relation without transitions", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.allocate(8);
	const auto index{build_predecessor_index(delta, 8)};
	for (State target{0}; target < 8; ++target) { CHECK(index.predecessors(target).empty()); }
}

TEST_CASE("mata::internal::build_predecessor_index() rejects a wrong number of states", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.add(0, 3, 1);
	CHECK_THROWS_AS(build_predecessor_index(delta, 1), std::out_of_range);
	CHECK_THROWS_AS(build_predecessor_index(delta, std::numeric_limits<size_t>::max()), std::length_error);
}
