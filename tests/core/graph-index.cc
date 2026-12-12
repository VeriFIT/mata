#include <catch2/catch_test_macros.hpp>

#include "mata/core/graph-index.hh"
#include "mata/nfa/delta.hh"
#include "mata/nfa/nfa.hh"

#include <algorithm>
#include <random>
#include <set>
#include <vector>

using namespace mata;
using mata::internal::AnalysisContext;
using mata::internal::GraphFeature;
using mata::internal::GraphIndex;

namespace {

/// Reference: predecessors/successors/used keys by a direct scan of the delta, independent of the index layout.
struct DirectScan {
	std::vector<std::vector<State>> preds;
	std::vector<std::vector<State>> succs;
	std::vector<std::vector<Symbol>> labels;
	std::set<Symbol> keys;
};

DirectScan direct_scan(const nfa::Delta& delta, const size_t num_of_states, const BoolVector* const source_filter) {
	DirectScan scan{};
	scan.preds.assign(num_of_states, {});
	scan.succs.assign(num_of_states, {});
	scan.labels.resize(num_of_states);
	const size_t n{std::min(num_of_states, static_cast<size_t>(delta.num_of_states()))};
	for (State source{0}; source < n; ++source) {
		if (source_filter != nullptr && !(*source_filter)[source]) { continue; }
		for (const SymbolPost& post : delta[source]) {
			scan.keys.insert(post.symbol);
			for (const State target : post.targets) {
				scan.preds[target].push_back(source);
				scan.succs[source].push_back(target);
				scan.labels[source].push_back(post.symbol);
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
	const GraphIndex index{delta, num_of_states, features, source_filter};
	const DirectScan scan{direct_scan(delta, num_of_states, source_filter)};

	if (has_feature(features, GraphFeature::Incoming)) {
		for (State target{0}; target < num_of_states; ++target) {
			REQUIRE(std::ranges::equal(index.incoming().predecessors(target), scan.preds[target]));
		}
	}
	if (has_feature(features, GraphFeature::Outgoing)) {
		for (State source{0}; source < num_of_states; ++source) {
			REQUIRE(std::ranges::equal(index.successors(source), scan.succs[source]));
			REQUIRE(std::ranges::equal(index.outgoing_keys(source), scan.labels[source]));
		}
	}
	if (has_feature(features, GraphFeature::UsedKeys)) { REQUIRE(std::ranges::equal(index.used_keys(), scan.keys)); }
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
		// Sparse symbol ids and epsilons.
		std::uniform_int_distribution<Symbol> symbol{0, 8};
		const State source{state(rng)};
		const State target{state(rng)};
		Symbol sym{symbol(rng)};
		if (i % 17 == 0) { sym = nfa::EPSILON; }
		if (i % 7 == 1) { sym = 1'000'000; }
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
		const GraphIndex index{delta, n, GraphFeature::Incoming};
		REQUIRE_FALSE(index.has(GraphFeature::Outgoing));
		REQUIRE(index.used_keys().empty());
		check_against_scan(delta, n, GraphFeature::Incoming, nullptr);
	}
	SECTION("Outgoing only") {
		const GraphIndex index{delta, n, GraphFeature::Outgoing};
		REQUIRE(index.incoming().offsets.empty());
		REQUIRE(index.used_keys().empty());
		check_against_scan(delta, n, GraphFeature::Outgoing, nullptr);
	}
	SECTION("UsedKeys only") {
		const GraphIndex index{delta, n, GraphFeature::UsedKeys};
		REQUIRE(index.incoming().offsets.empty());
		REQUIRE_FALSE(index.has(GraphFeature::Outgoing));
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
	const GraphIndex index{delta, 8, all};
	for (State s{0}; s < 8; ++s) {
		REQUIRE(index.incoming().predecessors(s).empty());
		REQUIRE(index.successors(s).empty());
	}
	REQUIRE(index.used_keys().empty());
}

TEST_CASE("GraphIndex keeps self-loops and epsilon edges", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.allocate(3);
	delta.add(0, nfa::EPSILON, 0); // self-loop on epsilon
	delta.add(0, 1, 1);
	delta.add(1, 1, 0);
	const GraphFeature all{GraphFeature::Incoming | GraphFeature::Outgoing | GraphFeature::UsedKeys};
	check_against_scan(delta, 3, all, nullptr);
	const GraphIndex index{delta, 3, all};
	REQUIRE(index.incoming().predecessors(0).size() == 2);
	REQUIRE(index.successors(0).size() == 2); // to 0 (self-loop) and to 1
	REQUIRE(index.used_keys().contains(nfa::EPSILON));
}

TEST_CASE("GraphIndex rejects an unrepresentable state domain or an out-of-domain edge", "[core][graph-index]") {
	nfa::Delta delta{};
	delta.add(0, 3, 1);
	for (const GraphFeature view : {GraphFeature::Incoming, GraphFeature::Outgoing}) {
		REQUIRE_THROWS_AS(GraphIndex(delta, 1, view), std::out_of_range);
		REQUIRE_THROWS_AS(GraphIndex(delta, std::numeric_limits<size_t>::max(), view), std::length_error);
	}
}

TEST_CASE("AnalysisContext shares the relation but not reachability or final states", "[core][graph-index]") {
	nfa::Nfa aut{5, {0}, {2}};
	aut.delta.add(0, 1, 2);
	aut.delta.add(3, 2, 2); // Unreachable predecessor of a useful state.
	aut.delta.add(2, 3, 4);
	AnalysisContext ctx{aut};
	REQUIRE(ctx.distances_to_final() == aut.distances_to_final());
	const auto bytes{ctx.retained_bytes()};
	REQUIRE(bytes > 0);
	REQUIRE(ctx.get_terminating_states() == StateSet{0, 2, 3});
	REQUIRE(ctx.get_useful_states() == BoolVector{1, 0, 1, 0, 0});
	REQUIRE(ctx.reuse_count() == 2);
	const auto& extended{ctx.graph(GraphFeature::UsedKeys | GraphFeature::Outgoing)};
	REQUIRE(extended.has(GraphFeature::Incoming));
	REQUIRE(extended.used_keys() == aut.delta.get_used_symbols());
	REQUIRE(ctx.retained_bytes() > bytes);
	aut.initial.insert(3);
	aut.final.insert(4);
	REQUIRE(ctx.get_useful_states() == BoolVector{1, 0, 1, 1, 1});
	REQUIRE(ctx.distances_to_final()[4] == 0);
	aut.final.insert(10);
	REQUIRE(ctx.distances_to_final() == aut.distances_to_final());
	aut.delta.allocate(15);
	REQUIRE(ctx.get_useful_states() == aut.get_useful_states());
}

TEST_CASE("AnalysisContext never reuses replaced or editable transitions", "[core][graph-index]") {
	nfa::Nfa aut{4, {0}, {2}};
	aut.delta.add(0, 0, 2);
	AnalysisContext ctx{aut};
	REQUIRE(ctx.get_terminating_states() == StateSet{0, 2});
	nfa::Nfa other{4, {0}, {2}};
	other.delta.add(1, 0, 2);
	SECTION("copy assignment with equal epochs") {
		aut.delta = other.delta;
		REQUIRE(ctx.get_terminating_states() == StateSet{1, 2});
	}
	SECTION("move assignment with equal epochs") {
		AnalysisContext source{other};
		REQUIRE(source.get_terminating_states() == StateSet{1, 2});
		aut.delta = std::move(other.delta);
		REQUIRE(ctx.get_terminating_states() == StateSet{1, 2});
		REQUIRE(source.get_terminating_states() == StateSet{2});
	}
	SECTION("edits between queries through the same post reference") {
		auto& post{aut.delta.mutable_state_post(1)};
		REQUIRE(ctx.get_terminating_states() == StateSet{0, 2});
		post.insert(SymbolPost{3, StateSet{2}});
		REQUIRE(ctx.get_terminating_states() == StateSet{0, 1, 2});
		post = StatePost{};
		REQUIRE(aut.delta.num_of_transitions() == 1);
		REQUIRE(ctx.get_terminating_states() == StateSet{0, 2});
	}
	SECTION("ordinary mutations") {
		aut.delta.add(1, 1, 0);
		REQUIRE(ctx.distances_to_final()[1] == 2);
		aut.delta.remove(0, 0, 2);
		REQUIRE(ctx.get_terminating_states() == StateSet{2});
		aut.delta.clear();
		REQUIRE(ctx.distances_to_final() == aut.distances_to_final());
	}
}

TEST_CASE("AnalysisContext agrees with one-shot queries over changing graphs", "[core][graph-index]") {
	nfa::Nfa aut{};
	AnalysisContext ctx{aut};
	REQUIRE(ctx.distances_to_final() == aut.distances_to_final());
	std::mt19937 rng{91};
	for (unsigned iteration{0}; iteration < 100; ++iteration) {
		aut.delta = random_delta(rng, 12);
		aut.initial = {static_cast<State>(rng() % 12)};
		aut.final = {static_cast<State>(rng() % 12)};
		REQUIRE(ctx.get_useful_states() == aut.get_useful_states());
		REQUIRE(ctx.get_terminating_states() == aut.get_terminating_states());
		REQUIRE(ctx.distances_to_final() == aut.distances_to_final());
	}
}
