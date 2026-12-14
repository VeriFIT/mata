// PROTOTYPE (proto/nft-compose-flat): the flat pair-arc composition against nft::compose().
#include <catch2/catch_test_macros.hpp>
#include <map>
#include <set>
#include <tuple>
#include <vector>
#include <optional>
#include <random>
#include <utility>
#include "mata/nfa/nfa.hh"
#include "mata/nft/flat.hh"
#include "mata/nft/nft.hh"

using namespace mata::nft;
using mata::EPSILON;
using mata::State;
using mata::Symbol;

namespace {

/// A random two-level NFT over input and output symbols {0, 1, 2} and EPSILON, with EPSILON:EPSILON moves.
Nft random_two_level(std::mt19937& rng, const size_t num_of_states, const size_t num_of_arcs) {
	std::uniform_int_distribution<State> state(0, static_cast<State>(num_of_states - 1));
	std::uniform_int_distribution<int> symbol(0, 3); // 3 is EPSILON.
	const auto to_symbol{[](const int s) { return s == 3 ? EPSILON : static_cast<Symbol>(s); }};
	Nft nft{Nft::with_levels(2, num_of_states)};
	for (size_t k{0}; k < num_of_arcs; ++k) {
		const State source{state(rng)};
		const State target{state(rng)};
		const Symbol in{to_symbol(symbol(rng))};
		const Symbol out{to_symbol(symbol(rng))};
		if (in == EPSILON && out == EPSILON && (rng() % 2 == 0)) {
			nft.delta.add(source, EPSILON, target); // A fast EPSILON:EPSILON move.
			continue;
		}
		const State middle{nft.add_state_with_level(1)};
		nft.delta.add(source, in, middle);
		nft.delta.add(middle, out, target);
	}
	nft.initial.insert(state(rng));
	if (rng() % 3 == 0) { nft.initial.insert(state(rng)); }
	nft.final.insert(state(rng));
	nft.final.insert(state(rng));
	return nft;
}

/// The relation of a two-level NFT as an NFA over pair symbols; EPSILON:EPSILON is EPSILON.
mata::nfa::Nfa pair_nfa(const Nft& nft, std::map<std::pair<Symbol, Symbol>, Symbol>& pairs) {
	const std::optional<flat::FlatNft> f{flat::FlatNft::from_nft(nft)};
	REQUIRE(f.has_value());
	mata::nfa::Nfa nfa{f->num_of_states()};
	for (State s{0}; s < f->num_of_states(); ++s) {
		for (size_t a{f->offsets[s]}; a < f->offsets[s + 1]; ++a) {
			Symbol symbol{EPSILON};
			if (f->input[a] != EPSILON || f->output[a] != EPSILON) {
				symbol = pairs.try_emplace({f->input[a], f->output[a]}, static_cast<Symbol>(pairs.size())).first->second;
			}
			nfa.delta.add(s, symbol, f->target[a]);
		}
		if (f->final[s]) { nfa.final.insert(s); }
	}
	for (const State s : f->initial) { nfa.initial.insert(s); }
	return nfa;
}

/**
 * The pairs (input word, output word) of @p nft with both words at most @p bound long: a search over configurations
 *  (state, input so far, output so far), which are finitely many, so EPSILON:EPSILON cycles end.
 */
std::set<std::pair<mata::Word, mata::Word>> bounded_relation(const Nft& nft, const size_t bound) {
	const std::optional<flat::FlatNft> f{flat::FlatNft::from_nft(nft)};
	REQUIRE(f.has_value());
	using Configuration = std::tuple<State, mata::Word, mata::Word>;
	std::set<Configuration> seen;
	std::vector<Configuration> stack;
	for (const State s : f->initial) {
		if (seen.insert({s, {}, {}}).second) { stack.push_back({s, {}, {}}); }
	}
	std::set<std::pair<mata::Word, mata::Word>> relation;
	while (!stack.empty()) {
		const auto [s, in, out]{stack.back()};
		stack.pop_back();
		if (f->final[s]) { relation.insert({in, out}); }
		for (size_t a{f->offsets[s]}; a < f->offsets[s + 1]; ++a) {
			mata::Word next_in{in};
			mata::Word next_out{out};
			if (f->input[a] != EPSILON) { next_in.push_back(f->input[a]); }
			if (f->output[a] != EPSILON) { next_out.push_back(f->output[a]); }
			if (next_in.size() > bound || next_out.size() > bound) { continue; }
			Configuration next{f->target[a], std::move(next_in), std::move(next_out)};
			if (seen.insert(next).second) { stack.push_back(std::move(next)); }
		}
	}
	return relation;
}

/**
 * @p actual (the flat composition) against @p expected (nft::compose() without the epsilon filter, which keeps every
 *  order of one-sided moves): the paths of @p actual are some of those of @p expected, and both relate the same words
 *  up to @p bound symbols per tape.
 */
void check_same_relation(const Nft& actual, const Nft& expected, const size_t bound) {
	std::map<std::pair<Symbol, Symbol>, Symbol> pairs;
	const mata::nfa::Nfa actual_pairs{pair_nfa(actual, pairs)};
	const mata::nfa::Nfa expected_pairs{pair_nfa(expected, pairs)};
	CHECK(mata::nfa::is_included(actual_pairs, expected_pairs, static_cast<mata::Run*>(nullptr)));
	CHECK(bounded_relation(actual, bound) == bounded_relation(expected, bound));
}

} // namespace

TEST_CASE("mata::nft::flat round trip keeps the relation") {
	for (uint32_t seed{0}; seed < 200; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const Nft nft{random_two_level(rng, 2 + seed % 6, 1 + seed % 12)};
		const std::optional<flat::FlatNft> f{flat::FlatNft::from_nft(nft)};
		REQUIRE(f.has_value());
		std::map<std::pair<Symbol, Symbol>, Symbol> pairs;
		CHECK(mata::nfa::are_equivalent(pair_nfa(nft, pairs), pair_nfa(f->to_nft(), pairs)));
	}
}

TEST_CASE("mata::nft::flat::compose relates the same words as nft::compose") {
	for (uint32_t seed{0}; seed < 500; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		const Nft lhs{random_two_level(rng, 2 + seed % 5, 1 + seed % 10)};
		const Nft rhs{random_two_level(rng, 2 + (seed / 5) % 5, 1 + (seed / 3) % 10)};
		const Nft expected{compose(lhs, rhs, 1, 0, true, JumpMode::NoJump)};
		const std::optional<Nft> actual{flat::compose(lhs, rhs)};
		REQUIRE(actual.has_value());
		check_same_relation(*actual, expected, 4);
	}
}

TEST_CASE("mata::nft::flat::compose of a sequence equals the nested compositions") {
	for (uint32_t seed{0}; seed < 100; ++seed) {
		CAPTURE(seed);
		std::mt19937 rng{seed};
		std::vector<Nft> nfts;
		std::vector<flat::FlatNft> flats;
		for (int k{0}; k < 3; ++k) {
			nfts.push_back(random_two_level(rng, 3, 8));
			flats.push_back(*flat::FlatNft::from_nft(nfts.back()));
		}
		const Nft expected{
			compose(compose(nfts[0], nfts[1], 1, 0, true, JumpMode::NoJump), nfts[2], 1, 0, true, JumpMode::NoJump)
		};
		check_same_relation(flat::compose(flats).to_nft(), expected, 3);
	}
}

TEST_CASE("mata::nft::flat::FlatNft::from_nft refuses what it cannot represent") {
	Nft three{Nft::with_levels(3, 1)};
	three.initial.insert(0);
	CHECK_FALSE(flat::FlatNft::from_nft(three).has_value());
	Nft jump{Nft::with_levels(2, 2)};
	jump.delta.add(0, 1, 1); // A jump from level 0 to level 0 on a real symbol.
	jump.initial.insert(0);
	CHECK_FALSE(flat::FlatNft::from_nft(jump).has_value());
}

namespace {
mata::nfa::Nfa random_nfa(std::mt19937& rng, const size_t num_of_states, const size_t num_of_transitions) {
	std::uniform_int_distribution<size_t> state(0, num_of_states - 1);
	std::uniform_int_distribution<mata::Symbol> symbol(0, 2);
	mata::nfa::Nfa nfa{num_of_states};
	for (size_t k{0}; k < num_of_transitions; ++k) { nfa.delta.add(state(rng), symbol(rng), state(rng)); }
	nfa.initial.insert(0);
	nfa.final.insert(state(rng));
	if (rng() % 2) { nfa.final.insert(state(rng)); }
	return nfa;
}
} // namespace

TEST_CASE("mata::nft::flat::compose of identities intersects the NFAs, trimmed or not") {
	for (unsigned seed{0}; seed < 300; ++seed) {
		std::mt19937 rng{seed};
		std::vector<mata::nfa::Nfa> nfas;
		for (size_t k{0}; k < 2 + seed % 3; ++k) { nfas.push_back(random_nfa(rng, 2 + rng() % 6, 4 + rng() % 14)); }
		mata::nfa::Nfa expected{nfas[0]};
		for (size_t k{1}; k < nfas.size(); ++k) { expected = mata::nfa::intersection(expected, nfas[k]); }
		std::vector<flat::FlatNft> identities;
		for (const auto& nfa : nfas) {
			identities.push_back(flat::identity(nfa));
			CHECK(identities.back().order == flat::ArcOrder::Both);
		}
		for (const bool trim : {true, false}) {
			INFO("seed " << seed << ", trim " << trim);
			const flat::FlatNft product{flat::compose(identities, flat::ComposeOptions{.trim = trim})};
			CHECK(product.order == flat::ArcOrder::Both);
			for (size_t s{0}; s < product.num_of_states(); ++s) {
				for (size_t a{product.offsets[s] + 1}; a < product.offsets[s + 1]; ++a) {
					CHECK(product.input[a - 1] <= product.input[a]);
				}
			}
			CHECK(mata::nfa::are_equivalent(flat::project_output(product), expected));
			if (!trim) { CHECK(product.num_of_states() >= flat::compose(identities).num_of_states()); }
		}
	}
}

TEST_CASE("mata::nft::flat::compose trims chains of arcs back to earlier states") {
	// State 0 reaches 1..k on symbols 1..k (so they are numbered in that order), each i > 1 goes back to i - 1, only
	//  state 1 is final, and 0 also reaches a dead state. Marking the useful states then needs a sweep per state of
	//  the chain, more than the sweeps compose() makes before it falls back to a backward search.
	for (const size_t k : {2, 5, 12, 40}) {
		INFO("k " << k);
		mata::nfa::Nfa nfa{k + 2};
		for (size_t i{1}; i <= k; ++i) { nfa.delta.add(0, static_cast<mata::Symbol>(i), i); }
		for (size_t i{2}; i <= k; ++i) { nfa.delta.add(i, 0, i - 1); }
		nfa.delta.add(0, static_cast<mata::Symbol>(k + 1), k + 1);
		nfa.delta.add(k + 1, 0, k + 1);
		nfa.initial.insert(0);
		nfa.final.insert(1);
		const flat::FlatNft id{flat::identity(nfa)};
		const flat::FlatNft trimmed{flat::compose(id, id)};
		CHECK(trimmed.num_of_states() == k + 1);
		CHECK(trimmed.num_of_arcs() == 2 * k - 1);
		CHECK(trimmed.initial.size() == 1);
		CHECK(mata::nfa::are_equivalent(flat::project_output(trimmed), nfa));
		const flat::FlatNft full{flat::compose(id, id, flat::ComposeOptions{.trim = false})};
		CHECK(full.num_of_states() == k + 2);
	}
}
