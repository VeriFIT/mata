/* nft-normalization.cc -- Tests of relation-preserving NFT symbol-placement normalization. */

#include <catch2/catch_test_macros.hpp>

#include <array>
#include <deque>
#include <set>
#include <stdexcept>
#include <utility>
#include <vector>

#include "mata/nft/nft.hh"

using namespace mata;
using namespace mata::nft;

namespace {

Nft path_nft(const std::vector<std::vector<Word>>& rounds) {
	Nft nft{Nft::with_levels(rounds.front().size())};
	State source{nft.add_state_with_level(0)};
	nft.initial.insert(source);
	for (const auto& round : rounds) {
		const State target{nft.add_state_with_level(0)};
		nft.insert_word_by_levels(source, round, target);
		source = target;
	}
	nft.final.insert(source);
	return nft;
}

std::vector<Word> tokens_on_only_path(const Nft& nft) {
	std::vector<Word> tokens(nft.levels.num_of_levels);
	State state{*nft.initial.begin()};
	BoolVector visited(nft.num_of_states(), false);
	while (true) {
		for (const SymbolPost& post : nft.delta[state]) {
			for (const State target : post.targets) {
				if (post.symbol != EPSILON) { tokens[nft.levels[state]].push_back(post.symbol); }
				state = target;
				goto next;
			}
		}
		break;
	next:
		REQUIRE(!visited[state]);
		visited[state] = true;
	}
	return tokens;
}

/// Bounded relation membership, with EPSILON consumed silently and jumps read as repeating their symbol.
std::set<std::vector<Word>> bounded_tuples(const Nft& nft, const size_t alphabet_size, const size_t max_length) {
	using Configuration = std::pair<State, std::vector<Word>>;
	std::set<Configuration> visited{};
	std::deque<Configuration> worklist{};
	std::set<std::vector<Word>> result{};
	for (const State state : nft.initial) {
		Configuration initial{state, std::vector<Word>(nft.levels.num_of_levels)};
		if (visited.insert(initial).second) { worklist.push_back(std::move(initial)); }
	}
	while (!worklist.empty()) {
		const auto [source, words]{std::move(worklist.front())};
		worklist.pop_front();
		if (nft.final[source]) { result.insert(words); }
		for (const SymbolPost& post : nft.delta[source]) {
			std::vector<Symbol> symbols{};
			if (post.symbol == DONT_CARE) {
				for (Symbol symbol{0}; symbol < alphabet_size; ++symbol) { symbols.push_back(symbol); }
			} else {
				symbols.push_back(post.symbol);
			}
			for (const State target : post.targets) {
				const Level end_level{
					nft.levels[target] == 0 ? static_cast<Level>(nft.levels.num_of_levels) : nft.levels[target]
				};
				for (const Symbol symbol : symbols) {
					Configuration next{target, words};
					bool within_bound{true};
					for (Level level{nft.levels[source]}; symbol != EPSILON && level < end_level; ++level) {
						next.second[level].push_back(symbol);
						within_bound = within_bound && next.second[level].size() <= max_length;
					}
					if (within_bound && visited.insert(next).second) { worklist.push_back(std::move(next)); }
				}
			}
		}
	}
	return result;
}

} // namespace

TEST_CASE("mata::nft::normalize_prefixes compacts padding on every tape", "[nft][normalization]") {
	const Nft original{path_nft({{{'a'}, {EPSILON}}, {{EPSILON}, {'b'}}, {{'c'}, {'d'}}})};
	const Nft normalized{normalize_prefixes(original)};
	CHECK(tokens_on_only_path(normalized) == std::vector<Word>{{'a', 'c'}, {'b', 'd'}});
	CHECK(bounded_tuples(normalized, 128, 3) == bounded_tuples(original, 128, 3));
	CHECK(tokens_on_only_path(normalize_prefixes(normalized)) == tokens_on_only_path(normalized));
}

TEST_CASE("mata::nft::normalize_prefixes compacts long padding corridors", "[nft][normalization]") {
	constexpr size_t length{17};
	std::vector<std::vector<Word>> rounds(length, {{EPSILON}});
	rounds.insert(rounds.end(), length, {{'a'}});
	const Nft original{path_nft(rounds)};
	const Nft normalized{normalize_prefixes(original)};
	CHECK(tokens_on_only_path(normalized) == std::vector<Word>{Word(length, 'a')});
}

TEST_CASE("mata::nft::normalize_prefixes orders retained epsilon markers", "[nft][normalization]") {
	constexpr Symbol eps0{10};
	constexpr Symbol eps1{11};
	constexpr Symbol eps2{12};
	const Nft original{path_nft({{{'a'}, {eps1}}, {{eps2}, {eps0}}, {{eps1}, {'b'}}, {{eps0}, {eps0}}})};
	const Nft normalized{normalize_prefixes(original, JumpMode::RepeatSymbol, {eps0, eps1, eps2})};
	CHECK(tokens_on_only_path(normalized) == std::vector<Word>{{'a', eps0, eps1, eps2}, {eps0, eps1, 'b', eps0}});
	const Nft twice{normalize_prefixes(normalized, JumpMode::RepeatSymbol, {eps0, eps1, eps2})};
	CHECK(tokens_on_only_path(twice) == tokens_on_only_path(normalized));
}

TEST_CASE("mata::nft::normalize_prefixes fences markers at initial and final states", "[nft][normalization]") {
	constexpr Symbol eps0{10};
	constexpr Symbol eps1{11};
	Nft nft{Nft::with_levels(1, 3)};
	nft.initial.insert({0, 1});
	nft.final.insert({1, 2});
	nft.delta.add(0, eps1, 1);
	nft.delta.add(1, eps0, 2);
	const Nft normalized{normalize_prefixes(nft, JumpMode::RepeatSymbol, {eps0, eps1})};
	CHECK(tokens_on_only_path(normalized) == std::vector<Word>{{eps1, eps0}});
}

TEST_CASE("mata::nft::normalize_prefixes respects incoming capacity", "[nft][normalization]") {
	Nft nft{Nft::with_levels(1, 4)};
	nft.initial.insert(0);
	nft.final.insert({2, 3});
	nft.delta.add(0, 'x', 1);
	nft.delta.add(1, 'a', 2);
	nft.delta.add(1, 'a', 3);
	const Nft normalized{normalize_prefixes(nft)};
	CHECK(normalized.delta.contains(0, 'x', 1));
	CHECK(normalized.delta.contains(1, 'a', 2));
	CHECK(normalized.delta.contains(1, 'a', 3));
	CHECK(bounded_tuples(normalized, 128, 3) == bounded_tuples(nft, 128, 3));
}

TEST_CASE("mata::nft::normalize_prefixes handles branches and final states", "[nft][normalization]") {
	Nft branching{Nft::with_levels(1, 4)};
	branching.initial.insert(0);
	branching.final.insert({2, 3});
	branching.delta.add(0, EPSILON, 1);
	branching.delta.add(1, 'a', 2);
	branching.delta.add(1, 'b', 3);
	const Nft normalized_branching{normalize_prefixes(branching)};
	CHECK(bounded_tuples(normalized_branching, 128, 3) == bounded_tuples(branching, 128, 3));

	Nft final_with_output{Nft::with_levels(1, 2)};
	final_with_output.initial.insert(0);
	final_with_output.final.insert({0, 1});
	final_with_output.delta.add(0, 'a', 1);
	const Nft normalized_final{normalize_prefixes(final_with_output)};
	CHECK(bounded_tuples(normalized_final, 128, 3) == bounded_tuples(final_with_output, 128, 3));
}

TEST_CASE("mata::nft::normalize_prefixes terminates on cycles", "[nft][normalization]") {
	Nft epsilon_cycle{Nft::with_levels(1, 2)};
	epsilon_cycle.initial.insert(0);
	epsilon_cycle.final.insert(1);
	epsilon_cycle.delta.add(0, EPSILON, 0);
	epsilon_cycle.delta.add(0, 'a', 1);
	const Nft normalized_epsilon{normalize_prefixes(epsilon_cycle)};
	CHECK(bounded_tuples(normalized_epsilon, 128, 3) == bounded_tuples(epsilon_cycle, 128, 3));

	Nft output_cycle{Nft::with_levels(1, 2)};
	output_cycle.initial.insert(0);
	output_cycle.final.insert(1);
	output_cycle.delta.add(0, 'a', 0);
	output_cycle.delta.add(0, 'b', 1);
	const Nft normalized_output{normalize_prefixes(output_cycle)};
	CHECK(bounded_tuples(normalized_output, 128, 3) == bounded_tuples(output_cycle, 128, 3));
}

TEST_CASE("mata::nft::normalize_prefixes keeps dont-care opaque", "[nft][normalization]") {
	Nft nft{Nft::with_levels(1, 3)};
	nft.initial.insert(0);
	nft.final.insert(2);
	nft.delta.add(0, EPSILON, 1);
	nft.delta.add(1, DONT_CARE, 2);
	const Nft normalized{normalize_prefixes(nft)};
	CHECK(bounded_tuples(normalized, 2, 2) == bounded_tuples(nft, 2, 2));
}

TEST_CASE("mata::nft::normalize_prefixes unwinds jumps in their selected mode", "[nft][normalization]") {
	for (const JumpMode mode : {JumpMode::RepeatSymbol, JumpMode::AppendDontCares}) {
		Nft nft{Nft::with_levels(2, 2)};
		nft.initial.insert(0);
		nft.final.insert(1);
		nft.delta.add(0, 'a', 1);
		const Nft normalized{normalize_prefixes(nft, mode)};
		const Nft unwound{nft.unwind_jumps({DONT_CARE}, mode)};
		CHECK_FALSE(normalized.contains_jump_transitions());
		CHECK(bounded_tuples(normalized, 2, 2) == bounded_tuples(unwound, 2, 2));
	}
}

TEST_CASE("mata::nft::normalize_prefixes preserves seeded bounded relations", "[nft][normalization]") {
	for (State seed{0}; seed < 60; ++seed) {
		Nft nft{Nft::with_levels(2, 6)};
		nft.initial.insert(0);
		nft.final.insert({0, 4, 5});
		for (State source{0}; source < 6; ++source) {
			for (State target{0}; target < 6; ++target) {
				if ((source * 11 + target * 7 + seed * 13) % 9 < 2) {
					constexpr std::array<Symbol, 3> symbols{EPSILON, 'a', 'b'};
					const Symbol symbol{symbols[(source + target + seed) % 3]};
					const State inner{nft.add_state_with_level(1)};
					nft.delta.add(source, symbol, inner);
					nft.delta.add(inner, symbols[(source * 3 + target + seed) % 3], target);
				}
			}
		}
		const Nft normalized{normalize_prefixes(nft)};
		INFO("seed " << seed);
		CHECK(bounded_tuples(normalized, 128, 3) == bounded_tuples(nft, 128, 3));
	}
}

TEST_CASE("mata::nft::normalize_prefixes leaves marker cycles through a fence unchanged", "[nft][normalization]") {
	constexpr Symbol eps0{10};
	constexpr Symbol eps1{11};
	Nft nft{Nft::with_levels(1, 3)};
	nft.initial.insert(0);
	nft.final.insert(2);
	nft.delta.add(0, eps1, 1);
	nft.delta.add(1, eps0, 0);
	nft.delta.add(0, 'a', 2);
	CHECK(normalize_prefixes(nft, JumpMode::RepeatSymbol, {eps0, eps1}).is_identical(nft));
}

TEST_CASE("mata::nft::normalize_prefixes rejects missing levels", "[nft][normalization]") {
	Nft nft{Nft::with_levels(1, 2)};
	nft.initial.insert(0);
	nft.final.insert(1);
	nft.delta.add(0, 'a', 1);
	Nft surplus{nft};
	surplus.levels.resize(5);
	CHECK(bounded_tuples(normalize_prefixes(surplus), 128, 2) == bounded_tuples(nft, 128, 2));
	nft.levels.resize(1);
	CHECK_THROWS_AS(normalize_prefixes(nft), std::invalid_argument);
}

TEST_CASE("mata::nft::normalize_prefixes compares a token loop with its own suffix", "[nft][normalization]") {
	// The accepting suffix of 1 starts with 'b', but its loop reads 'a' first, so nothing moves before 1.
	Nft nft{Nft::with_levels(1, 3)};
	nft.initial.insert(0);
	nft.final.insert(2);
	nft.delta.add(0, EPSILON, 1);
	nft.delta.add(1, 'a', 1);
	nft.delta.add(1, 'b', 2);
	CHECK(bounded_tuples(normalize_prefixes(nft), 128, 3) == bounded_tuples(nft, 128, 3));
}

TEST_CASE("mata::nft::normalize_prefixes normalizes separate equal accepting suffixes", "[nft][normalization]") {
	// A_i reads 'a' into A_{i+1} and B_{i+1}, B_i only into B_{i+1}; A_n and B_n are final. Every arc already holds a
	//  token, so nothing moves. Without sharing the two equal suffix chains, comparing the prefixes walks them token
	//  by token and takes quadratic time in the layers.
	constexpr size_t num_of_layers{2'000};
	Nft nft{Nft::with_levels(1, 2 * num_of_layers + 1)};
	nft.initial.insert(0);
	nft.final.insert({num_of_layers, 2 * num_of_layers});
	for (State layer{0}; layer < num_of_layers; ++layer) {
		nft.delta.add(layer, 'a', layer + 1);
		nft.delta.add(layer, 'a', num_of_layers + layer + 1);
		nft.delta.add(num_of_layers + layer, 'a', num_of_layers + layer + 1);
	}
	CHECK(normalize_prefixes(nft).is_identical(nft));
}

TEST_CASE("mata::nft::normalize_prefixes handles long token chains", "[nft][normalization]") {
	// Two states per layer, each reading 'a' into both states of the next layer: the accepting suffixes of a layer
	//  differ in their first token only and share the rest. The layers are numbered from the final state 0, so the
	//  longest suffixes belong to the last states.
	constexpr State num_of_layers{200'000};
	Nft nft{Nft::with_levels(1, 2 * num_of_layers + 1)};
	nft.initial.insert({2 * num_of_layers - 1, 2 * num_of_layers});
	nft.final.insert(0);
	nft.delta.add(1, 'a', 0);
	nft.delta.add(2, 'a', 0);
	for (State layer{2}; layer <= num_of_layers; ++layer) {
		for (const State source : {2 * layer - 1, 2 * layer}) {
			nft.delta.add(source, 'a', 2 * layer - 3);
			nft.delta.add(source, 'a', 2 * layer - 2);
		}
	}
	CHECK(normalize_prefixes(nft).is_identical(nft));
}
