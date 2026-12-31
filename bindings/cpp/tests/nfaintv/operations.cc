/** @file
 * @brief Tests of the operations on interval NFAs against the same operations of @c mata::nfa.
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <functional>
#include <optional>
#include <random>
#include <span>
#include <sstream>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using mata::nfa::Nfa;
using mata::utils::OrdVector;
namespace nfa = mata::nfa;

namespace {

using ProductMap = std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>;

/// The random automata use the symbols 0 to MAX_SYMBOL, so their expansions with @c to_nfa() stay small.
constexpr Symbol MAX_SYMBOL{7};
constexpr Symbol MIDDLE_EPSILON{5};
constexpr int TRIALS{80};

/// A random automaton over [0, MAX_SYMBOL] whose state 0 is initial, with epsilon transitions if @p with_epsilon.
NfaIntv random_aut(std::mt19937& rng, const bool with_epsilon) {
	const size_t num_of_states{1 + rng() % 5};
	NfaIntv aut{num_of_states};
	const size_t num_of_transitions{rng() % (3 * num_of_states + 1)};
	for (size_t i{0}; i < num_of_transitions; ++i) {
		const auto source{static_cast<State>(rng() % num_of_states)};
		const auto target{static_cast<State>(rng() % num_of_states)};
		if (with_epsilon && rng() % 5 == 0) {
			aut.add_transition(source, Interval{EPSILON}, target);
			continue;
		}
		const auto lo{static_cast<Symbol>(rng() % (MAX_SYMBOL + 1))};
		const auto hi{std::min(MAX_SYMBOL, static_cast<Symbol>(lo + rng() % 4))};
		aut.add_transition(source, Interval{lo, hi}, target);
	}
	for (State state{0}; state < num_of_states; ++state) {
		if (state == 0 || rng() % 4 == 0) { aut.initial.insert(state); }
		if (rng() % 3 == 0) { aut.final.insert(state); }
	}
	return aut;
}

/// A random deterministic automaton complete over [0, MAX_SYMBOL].
NfaIntv random_complete_dfa(std::mt19937& rng) {
	Nfa dfa{nfa::determinize(random_aut(rng, false).to_nfa())};
	OrdVector<Symbol> symbols{};
	for (Symbol symbol{0}; symbol <= MAX_SYMBOL; ++symbol) { symbols.insert(symbol); }
	dfa.make_complete(symbols);
	return NfaIntv::from_nfa(dfa);
}

/// Does @p result accept the language of @p expected? Compared by @c mata::nfa on the expansion of @p result.
bool same_language(const NfaIntv& result, const Nfa& expected) {
	return nfa::are_equivalent(result.to_nfa(), expected);
}

/// The single word of one symbol: [@p lo, @p hi] from state 0 to the final state 1.
NfaIntv one_symbol(const Symbol lo, const Symbol hi) {
	NfaIntv aut{2};
	aut.initial.insert(0);
	aut.final.insert(1);
	aut.add_transition(0, Interval{lo, hi}, 1);
	return aut;
}

/// The labels of the special automata below DONT_CARE, so that the expansions stay small.
constexpr Symbol SPECIAL_MAX_SYMBOL{99};

/**
 * @brief A random automaton, possibly empty, with the labels the native operations must keep apart: wide, adjacent
 *  and overlapping intervals, singletons, @c DONT_CARE next to an ordinary interval ending below it, and @c EPSILON.
 */
NfaIntv random_special_aut(std::mt19937& rng) {
	const size_t num_of_states{rng() % 7};
	NfaIntv aut{num_of_states};
	if (num_of_states == 0) { return aut; }
	const size_t num_of_transitions{rng() % (4 * num_of_states + 1)};
	for (size_t i{0}; i < num_of_transitions; ++i) {
		const auto source{static_cast<State>(rng() % num_of_states)};
		const auto target{static_cast<State>(rng() % num_of_states)};
		const auto lo{static_cast<Symbol>(rng() % 40)};
		const auto block{static_cast<Symbol>(10 * (rng() % 4))};
		switch (rng() % 6) {
			case 0:
				aut.add_transition(source, Interval{EPSILON}, target);
				break;
			case 1:
				aut.add_transition(source, Interval{DONT_CARE}, target);
				break;
			case 2:
				aut.add_transition(source, Interval{DONT_CARE - 3, DONT_CARE - 1}, target);
				break;
			case 3:
				aut.add_transition(source, Interval{lo, static_cast<Symbol>(lo + rng() % 60)}, target);
				break;
			case 4:
				aut.add_transition(source, Interval{block, block + 9}, target);
				break;
			default:
				aut.add_transition(source, static_cast<Symbol>(rng() % (SPECIAL_MAX_SYMBOL + 1)), target);
				break;
		}
	}
	for (State state{0}; state < num_of_states; ++state) {
		if (rng() % 3 == 0) { aut.initial.insert(state); }
		if (rng() % 3 == 0) { aut.final.insert(state); }
	}
	return aut;
}

/// Every symbol of the special automata but EPSILON.
OrdVector<Symbol> special_symbols() {
	OrdVector<Symbol> symbols{};
	for (Symbol symbol{0}; symbol <= SPECIAL_MAX_SYMBOL; ++symbol) { symbols.insert(symbol); }
	for (Symbol symbol{DONT_CARE - 3}; symbol <= DONT_CARE; ++symbol) { symbols.insert(symbol); }
	return symbols;
}

/// A random deterministic automaton complete over @c special_symbols().
NfaIntv random_special_complete_dfa(std::mt19937& rng) {
	Nfa dfa{nfa::determinize(nfa::remove_epsilon(random_special_aut(rng).to_nfa()))};
	dfa.make_complete(special_symbols());
	return NfaIntv::from_nfa(dfa);
}

/**
 * @brief A random sparse automaton of 2 * @p half states over [0, @p max_symbol]: a random part, many of whose states
 *  enter state 0 over 0, and a copy of it without some transitions, whose states are then simulated by others.
 */
NfaIntv random_sparse_aut(std::mt19937& rng, const size_t half, const Symbol max_symbol) {
	NfaIntv aut{2 * half};
	const auto add = [&](const State source, const Interval interval, const State target) {
		aut.add_transition(source, interval, target);
		if (rng() % 8 != 0) {
			aut.add_transition(
				static_cast<State>(half + source), interval, rng() % 2 == 0 ? target : static_cast<State>(half + target)
			);
		}
	};
	for (State source{0}; source < half; ++source) {
		const size_t out_degree{1 + rng() % 2};
		for (size_t i{0}; i < out_degree; ++i) {
			const auto lo{static_cast<Symbol>(rng() % (max_symbol + 1))};
			const Interval interval{lo, std::min(max_symbol, static_cast<Symbol>(lo + rng() % 2))};
			add(source, interval, static_cast<State>(rng() % half));
		}
		if (rng() % 5 == 0) { add(source, Interval{0}, 0); }
		if (rng() % 6 == 0) {
			aut.final.insert(source);
			aut.final.insert(static_cast<State>(half + source));
		}
	}
	aut.initial.insert(0);
	aut.initial.insert(static_cast<State>(half));
	return aut;
}

/// Are the posts of @p aut valid, and is @p aut @p expected, state numbers and number of states included?
bool same_automaton(const NfaIntv& aut, const Nfa& expected) {
	for (State state{0}; state < aut.delta.num_of_states(); ++state) {
		if (!aut.delta[state].check_invariants()) { return false; }
	}
	return aut.num_of_states() == expected.num_of_states() && aut.is_identical(NfaIntv::from_nfa(expected));
}

/// The result of @p is_complete, or nothing when it throws because a transition symbol is outside the alphabet.
template <typename IsComplete> std::optional<bool> completeness(IsComplete&& is_complete) {
	try {
		return is_complete();
	} catch (const std::runtime_error&) { return std::nullopt; }
}

} // namespace

TEST_CASE("mata::nfaintv::union_nondet") {
	std::mt19937 rng{1};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_aut(rng, true)};
		const NfaIntv rhs{random_aut(rng, true)};
		const Nfa expected{nfa::union_nondet(lhs.to_nfa(), rhs.to_nfa())};
		CHECK(union_nondet(lhs, rhs).to_nfa().is_identical(expected));

		NfaIntv consumed_lhs{lhs};
		CHECK(union_nondet(std::move(consumed_lhs), rhs).to_nfa().is_identical(expected));
		CHECK(consumed_lhs.delta.num_of_transitions() == 0);
		CHECK(consumed_lhs.initial.empty());

		NfaIntv both_lhs{lhs};
		NfaIntv both_rhs{rhs};
		CHECK(union_nondet(std::move(both_lhs), std::move(both_rhs)).to_nfa().is_identical(expected));
		CHECK(both_rhs.initial.empty());

		NfaIntv aliased{lhs};
		CHECK(union_nondet(std::move(aliased), aliased)
				  .to_nfa()
				  .is_identical(nfa::union_nondet(lhs.to_nfa(), lhs.to_nfa())));
	}

	SECTION("wide intervals") {
		const NfaIntv lhs{one_symbol(0, 3'000'000'000)};
		const NfaIntv rhs{one_symbol(5, 4'000'000'000)};
		const NfaIntv result{union_nondet(lhs, rhs)};
		CHECK(result.delta.num_of_transitions() == 2);
		CHECK(is_included(lhs, result));
		CHECK(is_included(rhs, result));
		CHECK(is_included(result, one_symbol(0, 4'000'000'000)));
	}
}

TEST_CASE("mata::nfaintv::union_det_complete") {
	std::mt19937 rng{2};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_complete_dfa(rng)};
		const NfaIntv rhs{random_complete_dfa(rng)};
		CHECK(same_language(union_det_complete(lhs, rhs), nfa::union_det_complete(lhs.to_nfa(), rhs.to_nfa())));
	}

	NfaIntv nondeterministic{3};
	nondeterministic.initial.insert(0);
	nondeterministic.add_transition(0, Interval{0, 3}, 1);
	nondeterministic.add_transition(0, Interval{2, 5}, 2);
	CHECK_THROWS_AS(union_det_complete(nondeterministic, nondeterministic), std::invalid_argument);

	SECTION("inputs over different symbols throw until each is complete over the symbols of both") {
		NfaIntv lhs{1, {0}, {0}};
		lhs.add_transition(0, Interval{'a', 'f'}, 0);
		NfaIntv rhs{1, {0}, {0}};
		rhs.add_transition(0, Interval{'e', 'h'}, 0);
		CHECK_THROWS_AS(union_det_complete(lhs, rhs), std::invalid_argument);
		CHECK_THROWS_AS(union_det_complete(rhs, lhs), std::invalid_argument);

		// No word is missed when one input accepts none.
		NfaIntv no_words{rhs};
		no_words.final.clear();
		CHECK(are_equivalent(union_det_complete(lhs, no_words), lhs));
		CHECK(are_equivalent(union_det_complete(no_words, lhs), lhs));

		const std::vector<Interval> symbols{{'a', 'h'}};
		lhs.make_complete(symbols);
		CHECK_THROWS_AS(union_det_complete(lhs, rhs), std::invalid_argument);
		rhs.make_complete(symbols);
		CHECK(are_equivalent(union_det_complete(lhs, rhs), union_nondet(lhs, rhs)));
	}

	SECTION("inputs over the same symbols in other intervals") {
		NfaIntv lhs{2, {0}, {0}};
		lhs.add_transition(0, Interval{'a', 'c'}, 0);
		lhs.add_transition(0, Interval{'d', 'f'}, 1);
		lhs.add_transition(1, Interval{'a', 'f'}, 1);
		NfaIntv rhs{1, {0}, {0}};
		rhs.add_transition(0, Interval{'a', 'f'}, 0);
		CHECK(are_equivalent(union_det_complete(lhs, rhs), rhs));
	}
}

TEST_CASE("mata::nfaintv::product and intersection") {
	std::mt19937 rng{3};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_aut(rng, true)};
		const NfaIntv rhs{random_aut(rng, true)};
		const Nfa lhs_nfa{lhs.to_nfa()};
		const Nfa rhs_nfa{rhs.to_nfa()};
		for (const Symbol first_epsilon : {EPSILON, MIDDLE_EPSILON}) {
			// Pairs are discovered in mata's order, so the product is mata's on the expansions, state numbers included.
			ProductMap prod_map{};
			ProductMap expected_prod_map{};
			CHECK(intersection(lhs, rhs, first_epsilon, &prod_map)
					  .is_identical(
						  NfaIntv::from_nfa(nfa::intersection(lhs_nfa, rhs_nfa, first_epsilon, &expected_prod_map))
					  ));
			CHECK(prod_map == expected_prod_map);

			CHECK(product(lhs, rhs, mata::ProductFinalStateCondition::Or, first_epsilon)
					  .is_identical(
						  NfaIntv::from_nfa(
							  nfa::product(lhs_nfa, rhs_nfa, mata::ProductFinalStateCondition::Or, first_epsilon)
						  )
					  ));
		}
	}

	SECTION("wide intervals") {
		const NfaIntv result{intersection(one_symbol(0, 1'000), one_symbol(500, 2'000'000))};
		REQUIRE(result.delta.num_of_transitions() == 1);
		CHECK(result.delta.transitions().front().interval == Interval{500, 1'000});
	}

	SECTION("first epsilon inside a wide interval") {
		NfaIntv empty_word{1};
		empty_word.initial.insert(0);
		empty_word.final.insert(0);
		// Symbols from 1000 up move the left automaton alone: the product reads [1000, 2000] only.
		const NfaIntv result{intersection(one_symbol(0, 2'000), empty_word, 1'000)};
		REQUIRE(result.delta.num_of_transitions() == 1);
		CHECK(result.delta.transitions().front().interval == Interval{1'000, 2'000});
	}
}

TEST_CASE("mata::nfaintv::is_intersection_empty") {
	std::mt19937 rng{4};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_aut(rng, true)};
		const NfaIntv rhs{random_aut(rng, true)};
		const Nfa lhs_nfa{lhs.to_nfa()};
		const Nfa rhs_nfa{rhs.to_nfa()};
		for (const Symbol first_epsilon : {EPSILON, MIDDLE_EPSILON}) {
			Run witness{};
			Run expected_witness{};
			const bool empty{is_intersection_empty(lhs, rhs, &witness, first_epsilon)};
			CHECK(empty == nfa::is_intersection_empty(lhs_nfa, rhs_nfa, &expected_witness, first_epsilon));
			// The search follows mata's on the expansions, so it finds the same word.
			if (!empty) { CHECK(witness.word == expected_witness.word); }
		}
	}

	SECTION("wide intervals") {
		Run witness{};
		REQUIRE(!is_intersection_empty(one_symbol(0, 1'000), one_symbol(500, 2'000'000), &witness));
		REQUIRE(witness.word.size() == 1);
		CHECK(Interval(500, 1'000).contains(witness.word.front()));

		NfaIntv empty_word{1};
		empty_word.initial.insert(0);
		empty_word.final.insert(0);
		CHECK(is_intersection_empty(one_symbol(0, 2'000), empty_word));
		CHECK(!is_intersection_empty(one_symbol(0, 2'000), empty_word, nullptr, 1'000));
	}
}

TEST_CASE("mata::nfaintv::lang_difference") {
	std::mt19937 rng{5};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv included{random_aut(rng, false)};
		const NfaIntv excluded{random_aut(rng, false)};
		const Nfa included_nfa{included.to_nfa()};
		const Nfa excluded_nfa{excluded.to_nfa()};
		CHECK(same_language(lang_difference(included, excluded), nfa::lang_difference(included_nfa, excluded_nfa)));

		size_t discovered{0};
		bool operands_passed{true};
		const NfaIntv with_callback{lang_difference(
			included, excluded,
			[&](const NfaIntv& lhs, const NfaIntv& rhs, const StateSet&, const StateSet&, State, const NfaIntv&) {
				operands_passed = operands_passed && &lhs == &included && &rhs == &excluded;
				++discovered;
				return true;
			}
		)};
		size_t expected_discovered{0};
		nfa::lang_difference(
			included_nfa, excluded_nfa,
			[&](const Nfa&, const Nfa&, const StateSet&, const StateSet&, State, const Nfa&) {
				++expected_discovered;
				return true;
			}
		);
		CHECK(discovered == expected_discovered);
		CHECK(operands_passed);
		CHECK(same_language(with_callback, nfa::lang_difference(included_nfa, excluded_nfa)));

		const std::optional<Word> word{get_word_from_lang_difference(included, excluded)};
		CHECK(word.has_value() == nfa::get_word_from_lang_difference(included_nfa, excluded_nfa).has_value());
		if (word.has_value()) {
			CHECK(included_nfa.is_in_lang(*word));
			CHECK(!excluded_nfa.is_in_lang(*word));
		}
	}

	SECTION("wide intervals") {
		const std::optional<Word> word{get_word_from_lang_difference(one_symbol(0, 1'000), one_symbol(0, 499))};
		CHECK(word == Word{500});
		CHECK(are_equivalent(lang_difference(one_symbol(0, 1'000), one_symbol(0, 499)), one_symbol(500, 1'000)));
	}
}

TEST_CASE("mata::nfaintv::left_quotient and right_quotient") {
	std::mt19937 rng{6};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, true)};
		const NfaIntv affixes{random_aut(rng, true)};
		const Nfa aut_nfa{aut.to_nfa()};
		const Nfa affixes_nfa{affixes.to_nfa()};
		for (const Symbol first_epsilon : {EPSILON, MIDDLE_EPSILON}) {
			const Nfa expected_left{nfa::left_quotient(aut_nfa, affixes_nfa, first_epsilon)};
			const Nfa expected_right{nfa::right_quotient(aut_nfa, affixes_nfa, first_epsilon)};
			CHECK(same_language(left_quotient(aut, affixes, first_epsilon), expected_left));
			CHECK(same_language(right_quotient(aut, affixes, first_epsilon), expected_right));
			NfaIntv consumed{aut};
			CHECK(same_language(left_quotient(std::move(consumed), affixes, first_epsilon), expected_left));
			consumed = aut;
			CHECK(same_language(right_quotient(std::move(consumed), affixes, first_epsilon), expected_right));
		}
	}

	SECTION("wide intervals") {
		NfaIntv two_symbols{3};
		two_symbols.initial.insert(0);
		two_symbols.final.insert(2);
		two_symbols.add_transition(0, Interval{0, 1'000'000}, 1);
		two_symbols.add_transition(1, Interval{0, 1'000'000}, 2);
		CHECK(are_equivalent(left_quotient(two_symbols, one_symbol(10, 20)), one_symbol(0, 1'000'000)));
		CHECK(are_equivalent(right_quotient(two_symbols, one_symbol(10, 20)), one_symbol(0, 1'000'000)));
	}
}

TEST_CASE("mata::nfaintv::concatenate") {
	std::mt19937 rng{7};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_aut(rng, true)};
		const NfaIntv rhs{random_aut(rng, true)};
		for (const bool use_epsilon : {false, true}) {
			StateRenaming lhs_renaming{};
			StateRenaming rhs_renaming{};
			StateRenaming expected_lhs_renaming{};
			StateRenaming expected_rhs_renaming{};
			const Nfa expected{nfa::concatenate(
				lhs.to_nfa(), rhs.to_nfa(), use_epsilon, &expected_lhs_renaming, &expected_rhs_renaming
			)};
			CHECK(concatenate(lhs, rhs, use_epsilon, &lhs_renaming, &rhs_renaming).to_nfa().is_identical(expected));
			CHECK(lhs_renaming == expected_lhs_renaming);
			CHECK(rhs_renaming == expected_rhs_renaming);

			NfaIntv consumed_lhs{lhs};
			CHECK(concatenate(std::move(consumed_lhs), rhs, use_epsilon).to_nfa().is_identical(expected));
			NfaIntv both_lhs{lhs};
			NfaIntv both_rhs{rhs};
			CHECK(concatenate(std::move(both_lhs), std::move(both_rhs), use_epsilon).to_nfa().is_identical(expected));
		}
	}

	SECTION("a state that the result does not have is left out of the renamings") {
		const NfaIntv lhs{one_symbol(100, 1'000'000)};
		// Only an epsilon transition leads to state 2 of rhs, which is a dead end.
		NfaIntv rhs{3};
		rhs.initial.insert(0);
		rhs.final.insert(1);
		rhs.add_transition(0, Interval{10, 20}, 1);
		rhs.add_transition(1, Interval{EPSILON}, 2);
		const StateRenaming expected_lhs_renaming{{0, 0}, {1, 1}};

		StateRenaming lhs_renaming{{7, 7}};
		StateRenaming rhs_renaming{{7, 7}};
		CHECK(concatenate(lhs, rhs, false, &lhs_renaming, &rhs_renaming).num_of_states() == 4);
		CHECK(lhs_renaming == expected_lhs_renaming);
		CHECK(rhs_renaming == StateRenaming{{0, 2}, {1, 3}});

		// The epsilon transitions stay, and so does the state.
		CHECK(concatenate(lhs, rhs, true, &lhs_renaming, &rhs_renaming).num_of_states() == 5);
		CHECK(lhs_renaming == expected_lhs_renaming);
		CHECK(rhs_renaming == StateRenaming{{0, 2}, {1, 3}, {2, 4}});

		// The renamings of an empty result describe the full concatenation.
		rhs.final.clear();
		CHECK(concatenate(lhs, rhs, false, &lhs_renaming, &rhs_renaming).num_of_states() == 0);
		CHECK(lhs_renaming == expected_lhs_renaming);
		CHECK(rhs_renaming == StateRenaming{{0, 2}, {1, 3}, {2, 4}});
	}

	SECTION("wide intervals over epsilon") {
		const NfaIntv lhs{one_symbol(100, 1'000'000)};
		const NfaIntv rhs{one_symbol(2'000'000, 3'000'000)};
		const NfaIntv result{concatenate(lhs, rhs, true)};
		bool has_epsilon{false};
		for (const IntervalTransition& transition : result.delta.transitions()) {
			has_epsilon = has_epsilon || transition.interval.is_epsilon();
		}
		CHECK(has_epsilon);
		CHECK(are_equivalent(remove_epsilon(result), concatenate(lhs, rhs)));
	}
}

TEST_CASE("mata::nfaintv::concatenate_nth_power") {
	std::mt19937 rng{8};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		for (unsigned power{0}; power <= 3; ++power) {
			CHECK(same_language(concatenate_nth_power(aut, power), nfa::concatenate_nth_power(aut.to_nfa(), power)));
		}
	}

	SECTION("wide intervals") {
		NfaIntv two_symbols{3};
		two_symbols.initial.insert(0);
		two_symbols.final.insert(2);
		two_symbols.add_transition(0, Interval{0, 1'000'000}, 1);
		two_symbols.add_transition(1, Interval{0, 1'000'000}, 2);
		CHECK(are_equivalent(concatenate_nth_power(one_symbol(0, 1'000'000), 2), two_symbols));
	}
}

TEST_CASE("mata::nfaintv::complement") {
	std::mt19937 rng{9};
	const std::vector<Interval> full{{0, MAX_SYMBOL}};
	const OrdVector<Symbol> full_symbols{0, 1, 2, 3, 4, 5, 6, 7};
	const std::vector<Interval> low{{0, 3}};
	const OrdVector<Symbol> low_symbols{0, 1, 2, 3};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		const Nfa aut_nfa{aut.to_nfa()};
		OrdVector<Symbol> used{aut_nfa.delta.get_used_symbols()};
		for (const std::string algorithm : {"classical", "brzozowski"}) {
			const mata::ParameterMap params{{"algorithm", algorithm}};
			CHECK(same_language(complement(aut, full, params), nfa::complement(aut_nfa, full_symbols, params)));
			CHECK(same_language(complement(aut, low, params), nfa::complement(aut_nfa, low_symbols, params)));
			CHECK(same_language(
				complement(aut, std::span<const Interval>{}, params), nfa::complement(aut_nfa, used, params)
			));
			NfaIntv consumed{aut};
			CHECK(same_language(
				complement(std::move(consumed), full, params), nfa::complement(aut_nfa, full_symbols, params)
			));
		}
	}

	SECTION("wide intervals") {
		NfaIntv loop{1};
		loop.initial.insert(0);
		loop.final.insert(0);
		loop.add_transition(0, Interval{10, 1'000'000}, 0);
		const std::vector<Interval> everything{{0, EPSILON - 1}};
		const NfaIntv result{complement(loop, everything)};
		// A word is in the complement iff it reads a symbol outside [10, 1'000'000].
		NfaIntv expected{2};
		expected.initial.insert(0);
		expected.final.insert(1);
		expected.add_transition(0, Interval{10, 1'000'000}, 0);
		expected.add_transition(0, Interval{0, 9}, 1);
		expected.add_transition(0, Interval{1'000'001, EPSILON - 1}, 1);
		expected.add_transition(1, Interval{0, EPSILON - 1}, 1);
		CHECK(are_equivalent(result, expected));
		CHECK(result.delta.num_of_transitions() <= 4);
		// Over the used intervals only, the loop accepts every word.
		CHECK(complement(loop, std::span<const Interval>{}).is_lang_empty());
	}
}

TEST_CASE("mata::nfaintv::minimize") {
	std::mt19937 rng{10};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		for (const std::string algorithm : {"auto", "brzozowski", "hopcroft_nondet"}) {
			const mata::ParameterMap params{{"algorithm", algorithm}};
			const NfaIntv result{minimize(aut, params)};
			const Nfa expected{nfa::minimize(aut.to_nfa(), params)};
			CHECK(same_language(result, expected));
			CHECK(result.num_of_states() == expected.num_of_states());
		}
	}

	SECTION("wide intervals") {
		NfaIntv aut{3};
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.final.insert(2);
		aut.add_transition(0, Interval{0, 1'000}, 1);
		aut.add_transition(0, Interval{0, 1'000}, 2);
		const NfaIntv result{minimize(aut)};
		CHECK(result.num_of_states() == 2);
		CHECK(result.delta.num_of_transitions() == 1);
	}
}

TEST_CASE("mata::nfaintv::collapse_by_length") {
	std::mt19937 rng{11};
	const std::vector<mata::ParameterMap> all_params{
		{{"languages", "words"}, {"direction", "forward"}},
		{{"languages", "traces"}, {"direction", "backward"}},
	};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		for (size_t length{0}; length <= 2; ++length) {
			for (const mata::ParameterMap& params : all_params) {
				CHECK(same_language(
					collapse_by_length(aut, length, params), nfa::collapse_by_length(aut.to_nfa(), length, params)
				));
			}
		}
	}
}

TEST_CASE("mata::nfaintv::collapse_by_predicates") {
	std::mt19937 rng{12};
	const mata::ParameterMap languages{{"granularity", "languages"}, {"direction", "backward"}};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		const NfaIntv first{random_aut(rng, false)};
		const NfaIntv second{random_aut(rng, false)};
		const Nfa aut_nfa{aut.to_nfa()};
		const Nfa first_nfa{first.to_nfa()};
		const Nfa second_nfa{second.to_nfa()};
		const Nfa expected{nfa::collapse_by_predicates(aut_nfa, {first_nfa, second_nfa})};
		CHECK(same_language(collapse_by_predicates(aut, {first, second}), expected));
		CHECK(same_language(collapse_by_predicates(aut, std::vector<NfaIntv>{first, second}), expected));
		const std::vector<const NfaIntv*> view{&first, &second};
		CHECK(same_language(collapse_by_predicates(aut, std::span<const NfaIntv* const>{view}), expected));
		CHECK(same_language(
			collapse_by_predicates(aut, {first, second}, languages),
			nfa::collapse_by_predicates(aut_nfa, {first_nfa, second_nfa}, languages)
		));
	}

	const NfaIntv aut{one_symbol(0, 1'000)};
	const std::vector<const NfaIntv*> with_null{&aut, nullptr};
	CHECK_THROWS_AS(collapse_by_predicates(aut, std::span<const NfaIntv* const>{with_null}), std::invalid_argument);
}

TEST_CASE("mata::nfaintv::determinize") {
	std::mt19937 rng{13};
	const std::vector<Interval> restriction{{0, 2}};
	const OrdVector<Symbol> numbered_restriction{0, 1, 2};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		const Nfa aut_nfa{aut.to_nfa()};

		mata::SubsetMap subset_map{};
		mata::SubsetMap expected_subset_map{};
		const NfaIntv result{determinize(aut, &subset_map)};
		CHECK(same_language(result, nfa::determinize(aut_nfa, &expected_subset_map)));
		CHECK(result.to_nfa().is_deterministic());
		CHECK(subset_map.size() == expected_subset_map.size());
		for (const auto& entry : expected_subset_map) { CHECK(subset_map.contains(entry.first)); }

		CHECK(same_language(
			determinize(aut, nullptr, std::nullopt, &restriction),
			nfa::determinize(aut_nfa, nullptr, std::nullopt, &numbered_restriction)
		));

		const mata::ParameterMap classical{{"algorithm", "classical"}};
		CHECK(same_language(determinize(aut, classical), nfa::determinize(aut_nfa, classical)));

		size_t discovered{0};
		determinize(aut, nullptr, [&](const NfaIntv&, State, const StateSet&) {
			++discovered;
			return true;
		});
		size_t expected_discovered{0};
		nfa::determinize(aut_nfa, nullptr, [&](const Nfa&, State, const StateSet&) {
			++expected_discovered;
			return true;
		});
		CHECK(discovered == expected_discovered);
	}

	SECTION("wide intervals") {
		NfaIntv aut{3};
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.final.insert(2);
		aut.add_transition(0, Interval{0, 100}, 1);
		aut.add_transition(0, Interval{50, 200}, 2);
		const NfaIntv result{determinize(aut)};
		REQUIRE(result.initial.size() == 1);
		const IntervalPost& post{result.delta[*result.initial.begin()]};
		REQUIRE(post.size() == 3);
		CHECK(post.entries()[0].interval() == Interval{0, 49});
		CHECK(post.entries()[1].interval() == Interval{50, 100});
		CHECK(post.entries()[2].interval() == Interval{101, 200});
		CHECK(are_equivalent(result, aut));
	}
}

TEST_CASE("mata::nfaintv::as_dfa") {
	std::mt19937 rng{14};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		const NfaIntv result{as_dfa(aut)};
		CHECK(same_language(result, nfa::as_dfa(aut.to_nfa())));
		CHECK(result.to_nfa().is_deterministic());
		NfaIntv consumed{aut};
		CHECK(same_language(as_dfa(std::move(consumed)), nfa::as_dfa(aut.to_nfa())));

		const NfaIntv dfa{random_complete_dfa(rng)};
		CHECK(as_dfa(dfa).is_identical(dfa));
	}
}

TEST_CASE("mata::nfaintv::reduce") {
	std::mt19937 rng{15};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, false)};
		StateRenaming renaming{};
		StateRenaming expected_renaming{};
		const NfaIntv result{reduce(aut, &renaming)};
		const Nfa expected{nfa::reduce(aut.to_nfa(), &expected_renaming)};
		CHECK(same_language(result, expected));
		CHECK(result.num_of_states() == expected.num_of_states());
		CHECK(renaming == expected_renaming);
	}

	SECTION("wide intervals") {
		NfaIntv aut{3};
		aut.initial.insert(0);
		aut.final.insert(1);
		aut.final.insert(2);
		aut.add_transition(0, Interval{0, 1'000'000}, 1);
		aut.add_transition(0, Interval{0, 1'000'000}, 2);
		CHECK(reduce(aut).num_of_states() == 2);
	}
}

TEST_CASE("mata::nfaintv::reduce of large sparse automata") {
	std::mt19937 rng{18};
	const mata::ParameterMap simulation{{"relation", "simulation"}, {"direction", "forward"}};
	for (const Symbol max_symbol : {Symbol{3}, Symbol{40}}) {
		for (int trial{0}; trial < 12; ++trial) {
			const NfaIntv aut{random_sparse_aut(rng, 60 + (rng() % 600), max_symbol)};
			// The quotient by the relation of the simulation engine, which reduce() replaces on sparse automata.
			const Nfa expanded{aut.to_nfa()};
			const Simlib::Util::BinaryRelation relation{nfa::algorithms::compute_relation(expanded, simulation)};
			std::vector<size_t> quot_proj;
			relation.get_symmetric_quotient_projection(quot_proj);
			StateRenaming expected_renaming{};
			const Nfa expected{
				nfa::algorithms::quotient_by_simulation(expanded, relation, quot_proj, nullptr, &expected_renaming)
			};
			StateRenaming renaming{};
			const NfaIntv result{reduce(aut, &renaming)};
			CHECK(same_automaton(result, expected));
			CHECK(renaming == expected_renaming);
			CHECK(result.num_of_states() < aut.num_of_states());
		}
	}
}

TEST_CASE("mata::nfaintv::is_included and are_equivalent") {
	std::mt19937 rng{16};
	const std::vector<Interval> alphabet{{0, MAX_SYMBOL}};
	const mata::EnumAlphabet numbered_alphabet{OrdVector<Symbol>{0, 1, 2, 3, 4, 5, 6, 7}};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv lhs{random_aut(rng, true)};
		// Every other pair has equal languages.
		const NfaIntv rhs{trial % 2 == 0 ? random_aut(rng, true) : remove_epsilon(union_nondet(lhs, lhs))};
		const Nfa lhs_nfa{lhs.to_nfa()};
		const Nfa rhs_nfa{rhs.to_nfa()};

		for (const std::string algorithm : {"antichains", "naive"}) {
			const mata::ParameterMap params{{"algorithm", algorithm}};
			Run cex{};
			Run expected_cex{};
			const bool included{is_included(lhs, rhs, &cex, {}, params)};
			CHECK(included == nfa::is_included(lhs_nfa, rhs_nfa, &expected_cex, nullptr, params));
			if (!included) {
				CHECK(lhs_nfa.is_in_lang(cex.word, true));
				CHECK(!rhs_nfa.is_in_lang(cex.word, true));
				// The antichain search follows mata's on the expansions, so it finds the same run.
				if (algorithm == "antichains") {
					CHECK(cex.word == expected_cex.word);
					CHECK(cex.path == expected_cex.path);
				}
			}
			CHECK(
				is_included(lhs, rhs, alphabet, params) ==
				nfa::is_included(lhs_nfa, rhs_nfa, &numbered_alphabet, params)
			);

			Run equivalence_cex{};
			Run expected_equivalence_cex{};
			const bool equivalent{are_equivalent(lhs, rhs, params, &equivalence_cex)};
			CHECK(equivalent == nfa::are_equivalent(lhs_nfa, rhs_nfa, params, &expected_equivalence_cex));
			if (!equivalent) {
				CHECK(lhs_nfa.is_in_lang(equivalence_cex.word, true) != rhs_nfa.is_in_lang(equivalence_cex.word, true));
				if (algorithm == "antichains") { CHECK(equivalence_cex.word == expected_equivalence_cex.word); }
			}
			CHECK(
				are_equivalent(lhs, rhs, alphabet, params) ==
				nfa::are_equivalent(lhs_nfa, rhs_nfa, &numbered_alphabet, params)
			);
		}
	}

	SECTION("wide intervals") {
		NfaIntv split{3};
		split.initial.insert(0);
		split.final.insert(1);
		split.final.insert(2);
		split.add_transition(0, Interval{0, 499}, 1);
		split.add_transition(0, Interval{501, 1'000}, 2);
		Run cex{};
		CHECK(!is_included(one_symbol(0, 1'000), split, &cex));
		CHECK(cex.word == Word{500});
		CHECK(is_included(split, one_symbol(0, 1'000)));
		split.add_transition(0, Interval{500}, 2);
		CHECK(are_equivalent(split, one_symbol(0, 1'000)));
	}
}

TEST_CASE("mata::nfaintv::revert") {
	std::mt19937 rng{17};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, true)};
		CHECK(revert(aut).to_nfa().is_identical(nfa::revert(aut.to_nfa())));
	}
	CHECK(revert(one_symbol(0, 4'000'000'000)).delta.contains(1, 3'999'999'999, 0));
}

TEST_CASE("mata::nfaintv::remove_epsilon") {
	std::mt19937 rng{18};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, true)};
		CHECK(remove_epsilon(aut).to_nfa().is_identical(nfa::remove_epsilon(aut.to_nfa())));
		// A custom epsilon cuts its interval out of the wider ones.
		CHECK(remove_epsilon(aut, 3).to_nfa().is_identical(nfa::remove_epsilon(aut.to_nfa(), 3)));
	}
}

TEST_CASE("mata::nfaintv::order_adjacent_markers") {
	std::mt19937 rng{21};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, true)};
		// The markers lie inside the intervals of the random entries, which split around them.
		const std::vector<Symbol> markers{5, 3};
		const Nfa ordered{order_adjacent_markers(aut, markers).to_nfa()};
		CHECK(nfa::are_equivalent(ordered, nfa::order_adjacent_markers(aut.to_nfa(), markers)));
	}
}

TEST_CASE("mata::nfaintv::trim") {
	std::mt19937 rng{19};
	for (int trial{0}; trial < TRIALS; ++trial) {
		const NfaIntv aut{random_aut(rng, true)};
		const Nfa aut_nfa{aut.to_nfa()};
		StateRenaming renaming{};
		StateRenaming expected_renaming{};
		CHECK(trim(aut, &renaming).to_nfa().is_identical(nfa::trim(aut_nfa, &expected_renaming)));
		CHECK(renaming == expected_renaming);

		mata::utils::SparseSet<State> initial_states{};
		initial_states.insert(static_cast<State>(aut.num_of_states() - 1));
		CHECK(trim(aut, nullptr, std::cref(initial_states))
				  .to_nfa()
				  .is_identical(nfa::trim(aut_nfa, nullptr, std::cref(initial_states))));
	}
}

TEST_CASE("mata::nfaintv::operator<<") {
	NfaIntv aut{one_symbol(10, 3'000'000'000)};
	aut.add_transition(1, Interval{EPSILON}, 0);
	std::ostringstream stream{};
	stream << aut;
	CHECK(stream.str() == print_to_mata(aut));
}

TEST_CASE("mata::nfaintv::symbol-blind operations on special labels") {
	std::mt19937 rng{20};
	const std::vector<Interval> special_alphabet{
		Interval{0, SPECIAL_MAX_SYMBOL}, Interval{DONT_CARE - 3, DONT_CARE - 1}, Interval{DONT_CARE}
	};
	const OrdVector<Symbol> symbols{special_symbols()};
	for (int trial{0}; trial < 400; ++trial) {
		const NfaIntv lhs{random_special_aut(rng)};
		const NfaIntv rhs{trial % 5 == 0 ? NfaIntv{} : random_special_aut(rng)};
		const Nfa lhs_nfa{lhs.to_nfa()};
		const Nfa rhs_nfa{rhs.to_nfa()};

		CHECK(same_automaton(union_nondet(lhs, rhs), nfa::union_nondet(lhs_nfa, rhs_nfa)));
		NfaIntv consumed_lhs{lhs};
		NfaIntv consumed_rhs{rhs};
		CHECK(same_automaton(
			union_nondet(std::move(consumed_lhs), std::move(consumed_rhs)), nfa::union_nondet(lhs_nfa, rhs_nfa)
		));
		CHECK(same_automaton(revert(lhs), nfa::revert(lhs_nfa)));
		for (const Symbol epsilon : {EPSILON, DONT_CARE, Symbol{15}, Symbol{0}}) {
			CHECK(same_automaton(remove_epsilon(lhs, epsilon), nfa::remove_epsilon(lhs_nfa, epsilon)));
		}

		StateRenaming renaming{};
		StateRenaming expected_renaming{};
		CHECK(same_automaton(trim(lhs, &renaming), nfa::trim(lhs_nfa, &expected_renaming)));
		CHECK(renaming == expected_renaming);
		mata::utils::SparseSet<State> initial_states{};
		mata::utils::SparseSet<State> final_states{};
		for (State state{0}; state < lhs.num_of_states(); ++state) {
			if (rng() % 2 == 0) { initial_states.insert(state); }
			if (rng() % 2 == 0) { final_states.insert(state); }
		}
		CHECK(same_automaton(
			trim(lhs, &renaming, std::cref(initial_states), std::cref(final_states)),
			nfa::trim(lhs_nfa, &expected_renaming, std::cref(initial_states), std::cref(final_states))
		));
		CHECK(renaming == expected_renaming);

		for (const bool use_epsilon : {false, true}) {
			StateRenaming lhs_renaming{};
			StateRenaming rhs_renaming{};
			StateRenaming expected_lhs_renaming{};
			StateRenaming expected_rhs_renaming{};
			const Nfa expected{
				nfa::concatenate(lhs_nfa, rhs_nfa, use_epsilon, &expected_lhs_renaming, &expected_rhs_renaming)
			};
			CHECK(same_automaton(concatenate(lhs, rhs, use_epsilon, &lhs_renaming, &rhs_renaming), expected));
			CHECK(lhs_renaming == expected_lhs_renaming);
			CHECK(rhs_renaming == expected_rhs_renaming);
			NfaIntv moved_lhs{lhs};
			CHECK(same_automaton(concatenate(std::move(moved_lhs), rhs, use_epsilon), expected));
			CHECK(moved_lhs.num_of_states() == 0);
			moved_lhs = lhs;
			NfaIntv moved_rhs{rhs};
			CHECK(same_automaton(concatenate(std::move(moved_lhs), std::move(moved_rhs), use_epsilon), expected));
			CHECK(moved_rhs.num_of_states() == 0);
			NfaIntv aliased{lhs};
			CHECK(same_automaton(
				concatenate(std::move(aliased), std::move(aliased), use_epsilon),
				nfa::concatenate(lhs_nfa, lhs_nfa, use_epsilon)
			));
			// An ordinary symbol, also one inside an interval, as the connecting epsilon.
			for (const Symbol epsilon : {Symbol{15}, DONT_CARE}) {
				CHECK(same_automaton(
					algorithms::concatenate_eps(lhs, rhs, epsilon, use_epsilon, &lhs_renaming, &rhs_renaming),
					nfa::algorithms::concatenate_eps(
						lhs_nfa, rhs_nfa, epsilon, use_epsilon, &expected_lhs_renaming, &expected_rhs_renaming
					)
				));
				CHECK(lhs_renaming == expected_lhs_renaming);
				CHECK(rhs_renaming == expected_rhs_renaming);
			}
		}
		CHECK(same_automaton(NfaIntv{lhs}.concatenate(rhs), Nfa{lhs_nfa}.concatenate(rhs_nfa)));
		NfaIntv self{lhs};
		self.concatenate(self);
		CHECK(same_automaton(self, Nfa{lhs_nfa}.concatenate(lhs_nfa)));
		for (unsigned power{0}; power <= 3; ++power) {
			CHECK(same_automaton(concatenate_nth_power(lhs, power), nfa::concatenate_nth_power(lhs_nfa, power)));
		}

		for (const std::optional<Symbol> first_epsilon :
			 {std::optional<Symbol>{}, std::optional<Symbol>{EPSILON}, std::optional<Symbol>{DONT_CARE},
			  std::optional<Symbol>{15}, std::optional<Symbol>{0}}) {
			CHECK(lhs.get_word(first_epsilon) == lhs_nfa.get_word(first_epsilon));
			CHECK(lhs.get_shortest_word(first_epsilon) == lhs_nfa.get_shortest_word(first_epsilon));
		}

		CHECK(completeness([&] { return lhs.is_complete(); }) == completeness([&] { return lhs_nfa.is_complete(); }));
		CHECK(completeness([&] { return lhs.is_complete(special_alphabet); }) == completeness([&] {
				  return lhs_nfa.is_complete(symbols);
			  }));
		const NfaIntv lhs_dfa{random_special_complete_dfa(rng)};
		const NfaIntv rhs_dfa{random_special_complete_dfa(rng)};
		CHECK(lhs_dfa.is_complete(special_alphabet) == lhs_dfa.to_nfa().is_complete(symbols));
		CHECK(lhs_dfa.is_complete() == lhs_dfa.to_nfa().is_complete());
		const Nfa lhs_dfa_nfa{lhs_dfa.to_nfa()};
		const Nfa rhs_dfa_nfa{rhs_dfa.to_nfa()};
		// Determinizing an automaton without initial states gives none, which is no deterministic automaton.
		if (lhs_dfa_nfa.is_deterministic() && rhs_dfa_nfa.is_deterministic()) {
			CHECK(
				same_automaton(union_det_complete(lhs_dfa, rhs_dfa), nfa::union_det_complete(lhs_dfa_nfa, rhs_dfa_nfa))
			);
		} else {
			CHECK_THROWS_AS(union_det_complete(lhs_dfa, rhs_dfa), std::invalid_argument);
		}
	}

	NfaIntv incomplete{one_symbol(0, 10)};
	incomplete.add_transition(1, Interval{0, 9}, 1);
	CHECK_THROWS_AS(union_det_complete(incomplete, incomplete), std::invalid_argument);
	CHECK_THROWS_AS(incomplete.is_complete(std::vector<Interval>{Interval{0, 9}}), std::runtime_error);
}
