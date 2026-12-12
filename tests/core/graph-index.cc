#include <catch2/catch_test_macros.hpp>

#include "mata/core/graph-index.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"

#include <algorithm>
#include <random>
#include <set>
#include <vector>

using namespace mata;
using mata::internal::build_graph_index;
using mata::internal::GraphFeature;

namespace {

/// Reference: predecessors/successors/used keys by a direct scan of the delta, independent of the index layout.
struct DirectScan {
	std::vector<std::vector<State>> preds;
	std::vector<std::vector<State>> succs;
	std::set<Symbol> keys;
};

DirectScan direct_scan(const nfa::Delta& delta, const size_t num_of_states, const BoolVector* const source_filter) {
	DirectScan scan{};
	scan.preds.assign(num_of_states, {});
	scan.succs.assign(num_of_states, {});
	const size_t n{std::min(num_of_states, static_cast<size_t>(delta.num_of_states()))};
	for (State source{0}; source < n; ++source) {
		if (source_filter != nullptr && !(*source_filter)[source]) { continue; }
		for (const SymbolPost& post : delta[source]) {
			scan.keys.insert(post.symbol);
			for (const State target : post.targets) {
				scan.preds[target].push_back(source);
				scan.succs[source].push_back(target);
			}
		}
	}
	return scan;
}

void check_against_scan(
	const nfa::Delta& delta,
	const size_t num_of_states,
	const GraphFeature features,
	const BoolVector* const source_filter
) {
	const auto index{build_graph_index(delta, num_of_states, features, source_filter)};
	const DirectScan scan{direct_scan(delta, num_of_states, source_filter)};

	if (has_feature(features, GraphFeature::Incoming)) {
		for (State target{0}; target < num_of_states; ++target) {
			const auto slice{index.predecessors(target)};
			REQUIRE(std::vector<State>{slice.begin(), slice.end()} == scan.preds[target]);
		}
	}
	if (has_feature(features, GraphFeature::Outgoing)) {
		for (State source{0}; source < num_of_states; ++source) {
			const auto slice{index.successors(source)};
			REQUIRE(std::vector<State>{slice.begin(), slice.end()} == scan.succs[source]);
		}
	}
	if (has_feature(features, GraphFeature::UsedKeys)) {
		const std::set<Symbol> from_index{index.used_keys.begin(), index.used_keys.end()};
		REQUIRE(from_index == scan.keys);
		REQUIRE(std::ranges::is_sorted(index.used_keys));
	}
}

/// A random delta with the traps from the issue: empty posts, sparse state and symbol ids, epsilons, self-loops,
///  and duplicate insertions. Duplicate adds must not create duplicate index entries, because Delta::add dedups.
nfa::Delta random_delta(std::mt19937& rng, const size_t num_of_states) {
	nfa::Delta delta{};
	delta.allocate(num_of_states);
	std::uniform_int_distribution<size_t> num_transitions{0, num_of_states * 3};
	const size_t count{num_transitions(rng)};
	for (size_t i{0}; i < count; ++i) {
		std::uniform_int_distribution<State> state{0, static_cast<State>(num_of_states - 1)};
		// Sparse, sometimes large symbol ids, plus epsilons and DONT_CARE-like reserved keys.
		std::uniform_int_distribution<Symbol> symbol{0, 8};
		const State source{state(rng)};
		const State target{state(rng)};
		Symbol sym{symbol(rng)};
		if (i % 17 == 0) { sym = nfa::EPSILON; }
		delta.add(source, sym, target);
		if (i % 5 == 0) { delta.add(source, sym, target); } // duplicate: must be a no-op
	}
	return delta;
}

} // namespace

TEST_CASE("GraphIndex matches a direct delta scan on random deltas", "[core][graph-index]") {
	const GraphFeature all{GraphFeature::Incoming | GraphFeature::Outgoing | GraphFeature::UsedKeys};
	for (unsigned seed{0}; seed < 200; ++seed) {
		std::mt19937 rng{seed};
		std::uniform_int_distribution<size_t> num_states_dist{1, 24};
		const size_t num_of_states{num_states_dist(rng)};
		const nfa::Delta delta{random_delta(rng, num_of_states)};
		INFO("seed " << seed << " states " << num_of_states);
		check_against_scan(delta, num_of_states, all, nullptr);
	}
}

TEST_CASE("GraphIndex feature flags build only the requested views", "[core][graph-index]") {
	std::mt19937 rng{7};
	const nfa::Delta delta{random_delta(rng, 12)};
	const size_t n{delta.num_of_states()};

	SECTION("Incoming only") {
		const auto index{build_graph_index(delta, n, GraphFeature::Incoming)};
		REQUIRE(index.outgoing_offsets.empty());
		REQUIRE(index.outgoing_targets.empty());
		REQUIRE(index.used_keys.empty());
		check_against_scan(delta, n, GraphFeature::Incoming, nullptr);
	}
	SECTION("Outgoing only") {
		const auto index{build_graph_index(delta, n, GraphFeature::Outgoing)};
		REQUIRE(index.incoming_offsets.empty());
		REQUIRE(index.incoming_sources.empty());
		REQUIRE(index.used_keys.empty());
		check_against_scan(delta, n, GraphFeature::Outgoing, nullptr);
	}
	SECTION("UsedKeys only") {
		const auto index{build_graph_index(delta, n, GraphFeature::UsedKeys)};
		REQUIRE(index.incoming_offsets.empty());
		REQUIRE(index.outgoing_offsets.empty());
		check_against_scan(delta, n, GraphFeature::UsedKeys, nullptr);
	}
}

TEST_CASE("GraphIndex honors the source filter in both count and fill", "[core][graph-index]") {
	const GraphFeature all{GraphFeature::Incoming | GraphFeature::Outgoing | GraphFeature::UsedKeys};
	for (unsigned seed{0}; seed < 50; ++seed) {
		std::mt19937 rng{seed + 1'000};
		const size_t num_of_states{12};
		const nfa::Delta delta{random_delta(rng, num_of_states)};
		BoolVector filter(num_of_states, false);
		for (State s{0}; s < num_of_states; ++s) { filter[s] = (s % 2 == 0); }
		INFO("seed " << seed);
		check_against_scan(delta, num_of_states, all, &filter);
	}
}

TEST_CASE("GraphIndex on an empty delta yields empty slices", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.allocate(8);
	const GraphFeature all{GraphFeature::Incoming | GraphFeature::Outgoing | GraphFeature::UsedKeys};
	const auto index{build_graph_index(delta, 8, all)};
	for (State s{0}; s < 8; ++s) {
		REQUIRE(index.predecessors(s).empty());
		REQUIRE(index.successors(s).empty());
	}
	REQUIRE(index.used_keys.empty());
}

TEST_CASE("GraphIndex keeps self-loops and epsilon edges", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.allocate(3);
	delta.add(0, nfa::EPSILON, 0); // self-loop on epsilon
	delta.add(0, 1, 1);
	delta.add(1, 1, 0);
	const GraphFeature all{GraphFeature::Incoming | GraphFeature::Outgoing | GraphFeature::UsedKeys};
	check_against_scan(delta, 3, all, nullptr);
	const auto index{build_graph_index(delta, 3, all)};
	REQUIRE(index.predecessors(0).size() == 2); // from 0 (self-loop) and from 1
	REQUIRE(index.successors(0).size() == 2); // to 0 (self-loop) and to 1
	REQUIRE(index.used_keys.contains(nfa::EPSILON));
}
