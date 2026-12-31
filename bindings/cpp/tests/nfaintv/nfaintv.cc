/** @file
 * @brief Tests of the interval NFA core: posts, the relation, conversions and the alphabet partition.
 */

#include "mata/nfa/nfa.hh"
#include "mata/applications/strings.hh"
#include "mata/nfaintv/nfaintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <cstdint>
#include <map>
#include <random>
#include <set>
#include <stdexcept>
#include <vector>

using namespace mata::nfaintv;

namespace {
/// The post as a map from symbol to targets: the oracle of the interval operations.
using Oracle = std::map<Symbol, std::set<State>>;

Oracle expand(const IntervalPost& post) {
	Oracle result;
	for (const auto& entry : post.entries()) {
		for (uint64_t s{entry.lo}; s <= entry.hi; ++s) {
			result[static_cast<Symbol>(s)].insert(entry.targets.begin(), entry.targets.end());
		}
	}
	return result;
}
} // namespace

TEST_CASE("mata::nfaintv::IntervalPost add and remove keep the invariants") {
	SECTION("splitting and merging") {
		IntervalPost post;
		post.add({1, 4}, 0);
		post.add({5, 5}, 0);
		CHECK(post.size() == 1); // Merged into [1, 4] ∪ [5, 5] = [1, 5].
		post.add({3, 7}, 1);
		// [1, 2] -> {0}, [3, 5] -> {0, 1}, [6, 7] -> {1}.
		REQUIRE(post.size() == 3);
		CHECK(post.entries()[1].interval() == Interval{3, 5});
		post.remove({3, 5}, 1);
		// Back to [1, 5] -> {0} and [6, 7] -> {1}.
		REQUIRE(post.size() == 2);
		CHECK(post.entries()[0].interval() == Interval{1, 5});
		CHECK(post.check_invariants());
	}

	SECTION("the top of the symbol space") {
		IntervalPost post;
		post.add({EPSILON - 2, EPSILON - 1}, 3);
		post.add(Interval{EPSILON}, 3);
		// The explicitly added wide label may cover DONT_CARE, but EPSILON must not join it. Subsequent edits preserve
		// DONT_CARE as its own boundary too.
		REQUIRE(post.size() == 2);
		CHECK(post.check_invariants());
		CHECK(post.find(EPSILON - 1)->contains(3));
		CHECK(post.find(EPSILON)->contains(3));
		post.remove(Interval{EPSILON - 1}, 3);
		post.add(Interval{EPSILON - 1}, 3);
		CHECK(post.size() == 3);
		CHECK_THROWS_AS(post.add({EPSILON - 1, EPSILON}, 3), std::invalid_argument);

		IntervalPost appended;
		appended.append({5, EPSILON - 1}, Targets{1});
		appended.append(Interval{EPSILON}, Targets{1});
		CHECK(appended.size() == 2);
		CHECK(appended.check_invariants());
		CHECK_THROWS_AS(appended.append({EPSILON - 1, EPSILON}, Targets{1}), std::invalid_argument);
		CHECK_THROWS_AS(appended.append({3, 2}, Targets{1}), std::invalid_argument);
	}

	SECTION("appended intervals") {
		IntervalPost post;
		post.reserve(3);
		post.append({1, 2}, Targets{0, 1});
		post.append({3, 4}, Targets{0, 1});
		post.append({5, 6}, Targets{});
		post.append({7, 8}, Targets{1});
		REQUIRE(post.size() == 2);
		CHECK(post.entries()[0].interval() == Interval{1, 4});
		CHECK(post.entries()[0].targets == Targets{0, 1});
		CHECK(post.entries()[1].interval() == Interval{7, 8});

		post.shift(3);
		REQUIRE(post.size() == 2);
		CHECK(post.entries()[0].targets == Targets{3, 4});
		CHECK(post.entries()[1].targets == Targets{4});
		CHECK(post.check_invariants());

		post.clear();
		CHECK(post.empty());
	}

	SECTION("DONT_CARE is not swallowed by a touching interval") {
		IntervalPost post;
		post.add({EPSILON - 3, EPSILON - 2}, 3);
		post.add(Interval{DONT_CARE}, 3);
		REQUIRE(post.size() == 2);
		CHECK(post.check_invariants());
		post.remove(Interval{DONT_CARE}, 3);
		post.add(Interval{DONT_CARE}, 3);
		CHECK(post.size() == 2);
		CHECK(post.check_invariants());
		// An interval explicitly covering the value can still exist; its boundaries are simply not coalesced.
		post.add({0, DONT_CARE}, 4);
		CHECK(post.check_invariants());
	}

	SECTION("removing a single symbol coalesces touching neighbours") {
		// [1, 2] -> {0}, [3, 3] -> {0, 1}, [4, 5] -> {0}.
		const auto three_entries{[] {
			IntervalPost post;
			post.add({1, 5}, 0);
			post.add(Interval{3}, 1);
			REQUIRE(post.size() == 3);
			return post;
		}};
		IntervalPost post{three_entries()};
		post.remove(Interval{3}, 1);
		REQUIRE(post.size() == 1);
		CHECK(post.entries()[0].interval() == Interval{1, 5});
		CHECK(post.entries()[0].targets == Targets{0});
		CHECK(post.check_invariants());

		// Only the right neighbour: [3, 3] -> {0, 1}, [4, 5] -> {0}.
		post = three_entries();
		post.remove({1, 2}, 0);
		post.remove(Interval{3}, 1);
		REQUIRE(post.size() == 1);
		CHECK(post.entries()[0].interval() == Interval{3, 5});
		CHECK(post.entries()[0].targets == Targets{0});
		CHECK(post.check_invariants());

		// Only the left neighbour: [1, 2] -> {0}, [3, 3] -> {0, 1}.
		post = three_entries();
		post.remove({4, 5}, 0);
		post.remove(Interval{3}, 1);
		REQUIRE(post.size() == 1);
		CHECK(post.entries()[0].interval() == Interval{1, 3});
		CHECK(post.entries()[0].targets == Targets{0});
		CHECK(post.check_invariants());

		// The remaining targets differ from both neighbours: nothing to merge.
		post = three_entries();
		post.add(Interval{3}, 2);
		post.remove(Interval{3}, 1);
		REQUIRE(post.size() == 3);
		CHECK(post.entries()[1].interval() == Interval{3});
		CHECK(post.entries()[1].targets == (Targets{0, 2}));
		CHECK(post.check_invariants());

		// Emptying the entry leaves a gap, so its neighbours stay apart even with equal targets.
		post = three_entries();
		post.remove(Interval{3}, 0);
		post.remove(Interval{3}, 1);
		REQUIRE(post.size() == 2);
		CHECK(post.entries()[0].interval() == Interval{1, 2});
		CHECK(post.entries()[1].interval() == Interval{4, 5});
		CHECK(post.find(3) == nullptr);
		CHECK(post.check_invariants());

		// A symbol inside a wider entry and an absent target take the general path.
		post = three_entries();
		post.remove(Interval{2}, 0);
		post.remove(Interval{4}, 1);
		REQUIRE(post.size() == 3);
		CHECK(post.entries()[0].interval() == Interval{1});
		CHECK(post.entries()[1].interval() == Interval{3});
		CHECK(post.entries()[2].interval() == Interval{4, 5});
		CHECK(post.check_invariants());

		// DONT_CARE is not coalesced with a touching ordinary neighbour, in either direction.
		IntervalPost top;
		top.add({EPSILON - 3, EPSILON - 2}, 3);
		top.add(Interval{DONT_CARE}, 3);
		top.add(Interval{DONT_CARE}, 4);
		top.add(Interval{EPSILON - 2}, 4);
		REQUIRE(top.size() == 3);
		top.remove(Interval{DONT_CARE}, 4);
		top.remove(Interval{EPSILON - 2}, 4);
		REQUIRE(top.size() == 2);
		CHECK(top.entries()[0].interval() == Interval{EPSILON - 3, EPSILON - 2});
		CHECK(top.entries()[1].interval() == Interval{DONT_CARE});
		CHECK(top.check_invariants());
	}

	SECTION("random operations against a per-symbol oracle") {
		std::mt19937 rng{20'261'203};
		for (int trial{0}; trial < 300; ++trial) {
			IntervalPost post;
			Oracle oracle;
			const Symbol base{trial % 2 == 0 ? Symbol{0} : EPSILON - 40};
			for (int step{0}; step < 30; ++step) {
				const Symbol lo{static_cast<Symbol>(base + rng() % 30)};
				const Symbol hi{static_cast<Symbol>(lo + rng() % 8)};
				const State target{static_cast<State>(rng() % 3)};
				if (rng() % 3 == 0) {
					post.remove({lo, hi}, target);
					for (uint64_t s{lo}; s <= hi; ++s) {
						auto it{oracle.find(static_cast<Symbol>(s))};
						if (it == oracle.end()) { continue; }
						it->second.erase(target);
						if (it->second.empty()) { oracle.erase(it); }
					}
				} else {
					post.add({lo, hi}, target);
					for (uint64_t s{lo}; s <= hi; ++s) { oracle[static_cast<Symbol>(s)].insert(target); }
				}
				REQUIRE(post.check_invariants());
				REQUIRE(expand(post) == oracle);
			}
		}
	}
}

TEST_CASE("mata::nfaintv::IntervalPostBuilder") {
	std::mt19937 rng{20'261'204};
	IntervalPostBuilder builder;
	for (int trial{0}; trial < 600; ++trial) {
		// Low symbols, the top of the symbol space with DONT_CARE and EPSILON, and disjoint blocks without a sweep.
		const Symbol base{trial % 3 == 0 ? EPSILON - 30 : Symbol{0}};
		const bool blocks{trial % 3 == 2};
		IntervalPost reference;
		IntervalPost first;
		IntervalPost second;
		const size_t num_of_pairs{rng() % 25};
		for (size_t i{0}; i < num_of_pairs; ++i) {
			Interval interval{static_cast<Symbol>(base + rng() % 31)};
			if (blocks) {
				const auto block{static_cast<Symbol>(4 * (rng() % 8))};
				interval = rng() % 2 == 0 ? Interval{block, block + 3} : Interval{block};
			} else if (rng() % 4 != 0 && interval.lo != EPSILON) {
				interval.hi = static_cast<Symbol>(std::min<uint64_t>(EPSILON - 1, uint64_t{interval.lo} + rng() % 10));
			}
			const auto target{static_cast<State>(rng() % 6)};
			reference.add(interval, target);
			// Every pair goes to the builder twice: directly, and through one of two posts united by it.
			builder.add(interval, target);
			(rng() % 2 == 0 ? first : second).add(interval, target);
		}
		const IntervalPost built{builder.build()};
		CHECK(built.check_invariants());
		CHECK(expand(built) == expand(reference));
		CHECK(built == reference);
		CHECK(builder.empty());

		builder.add(first);
		builder.add(second);
		CHECK(builder.build() == reference);
	}
	CHECK(builder.build().empty());
}

TEST_CASE("mata::nfaintv::Delta") {
	Delta delta;
	delta.add(0, {'a', 'z'}, 1);
	delta.add(1, Interval{'b'}, 1);
	CHECK(delta.num_of_states() == 2);
	CHECK(delta.num_of_transitions() == 2);
	CHECK(delta.contains(0, 'q', 1));
	CHECK(!delta.contains(0, '0', 1));
	CHECK(delta.has_self_loop(1));
	CHECK(!delta.has_self_loop(0));
	Delta larger{delta};
	larger.allocate(5);
	CHECK(larger == delta);
	CHECK(delta == larger);
	delta.remove(0, {'a', 'z'}, 1);
	CHECK(delta.num_of_transitions() == 1);
	CHECK(delta[0].empty());
	CHECK(delta != larger);

	delta.mutable_post(3).append({'c', 'd'}, Targets{0, 1});
	CHECK(delta.num_of_states() == 4);
	CHECK(delta.num_of_transitions() == 3);
	CHECK(delta[3].size() == 1);

	const Delta moved{std::move(delta)};
	CHECK(moved.num_of_transitions() == 3);
	CHECK(moved[3].size() == 1);
}

TEST_CASE("mata::nfaintv::NfaIntv conversions and trim") {
	mata::nfa::Nfa nfa{4};
	nfa.initial.insert(0);
	nfa.final.insert(2);
	for (Symbol s{'a'}; s <= 'f'; ++s) { nfa.delta.add(0, s, 1); }
	nfa.delta.add(0, 'h', 1);
	nfa.delta.add(1, 'x', 2);
	nfa.delta.add(3, 'x', 2); // State 3 is unreachable.

	NfaIntv aut{NfaIntv::from_nfa(nfa)};
	REQUIRE(aut.delta[0].size() == 2);
	CHECK(aut.delta[0].entries()[0].interval() == Interval{'a', 'f'});
	CHECK(aut.delta[0].entries()[1].interval() == Interval{'h'});
	CHECK(aut.to_nfa().is_identical(nfa));

	aut.trim();
	CHECK(aut.num_of_states() == 3);
	CHECK(aut.delta.num_of_transitions() == 3);
}

TEST_CASE("mata::nfaintv::AlphabetPartition") {
	NfaIntv lhs;
	lhs.add_transition(0, {10, 19}, 1);
	NfaIntv rhs;
	rhs.add_transition(0, {15, 30}, 1);
	rhs.add_transition(0, Interval{EPSILON}, 0);
	const AlphabetPartition partition{{lhs, rhs}};

	// [0, 9], [10, 14], [15, 19], [20, 30], [31, EPSILON - 1], [EPSILON].
	CHECK(partition.size() == 6);
	CHECK(partition.numbers({10, 19}) == std::pair<Symbol, Symbol>{1, 2});
	CHECK(partition.numbers({15, 30}) == std::pair<Symbol, Symbol>{2, 3});
	CHECK(partition.number(EPSILON) == EPSILON);
	CHECK(partition.interval(4) == Interval{31, EPSILON - 1});
	CHECK(partition.representative(2) == 15);

	const mata::nfa::Nfa numbered{partition.to_nfa(rhs)};
	CHECK(numbered.delta.num_of_transitions() == 3); // 2, 3 and EPSILON.
	CHECK(partition.from_nfa(numbered).is_identical(rhs));
}

TEST_CASE("mata::nfaintv string helpers preserve concrete helper semantics") {
	NfaIntv aut{2, {0}, {1}};
	aut.add_transition(0, {'a', 'c'}, 1);
	mata::nfa::Nfa widened{aut.to_nfa()};
	CHECK(
		mata::applications::strings::get_accepted_symbols(aut) ==
		mata::applications::strings::get_accepted_symbols(widened)
	);
	CHECK_FALSE(mata::applications::strings::is_lang_eps(aut));
	aut.add_transition(1, Interval{EPSILON}, 1);
	widened.delta.add(1, mata::EPSILON, 1);
	CHECK(mata::applications::strings::get_word_lengths(aut) == mata::applications::strings::get_word_lengths(widened));
	CHECK(mata::applications::strings::get_word_lengths(aut) == std::set<std::pair<int, int>>{{1, 1}});

	NfaIntv epsilon_only{2, {0}, {0}};
	epsilon_only.add_transition(0, {'a', 'c'}, 1);
	CHECK(mata::applications::strings::is_lang_eps(epsilon_only));
}
