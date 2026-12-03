/** @file
 * @brief Tests of the concrete algorithms on interval NFAs against @c mata::nfa::algorithms.
 *
 * Each algorithm runs on small automata over the symbols 0 to 9 and is compared with the @c mata::nfa algorithm on
 *  the same automata expanded symbol by symbol. Wide intervals are covered by widening every symbol @c s to the
 *  interval @c [s * WIDTH, s * WIDTH + WIDTH - 1]: the partition, and so the result, keeps its shape.
 */

#include "mata/nfa/algorithms.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include <catch2/catch_test_macros.hpp>

#include <algorithm>
#include <cstdlib>
#include <optional>
#include <random>
#include <span>
#include <stdexcept>
#include <unordered_map>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using mata::EnumAlphabet;
using mata::Level;
using mata::ParameterMap;
using mata::nfa::Nfa;
using mata::utils::OrdVector;

namespace intv_alg = mata::nfaintv::algorithms;
namespace nfa_alg = mata::nfa::algorithms;

namespace {

constexpr Symbol WIDTH{Symbol{1} << 20};

/// A random automaton with @p num_of_states states over intervals inside [0, 7], with some epsilon transitions if
///  @p with_epsilon.
NfaIntv random_automaton(std::mt19937& rng, const size_t num_of_states, const bool with_epsilon) {
	std::uniform_int_distribution<State> state_dist{0, static_cast<State>(num_of_states - 1)};
	std::uniform_int_distribution<Symbol> lo_dist{0, 7};
	std::uniform_int_distribution<Symbol> width_dist{0, 3};
	std::bernoulli_distribution coin{0.4};
	NfaIntv aut{num_of_states};
	for (size_t i{0}; i < 3 * num_of_states; ++i) {
		const Symbol lo{lo_dist(rng)};
		const State source{state_dist(rng)};
		const Symbol hi{std::min<Symbol>(7, lo + width_dist(rng))};
		aut.add_transition(source, Interval{lo, hi}, state_dist(rng));
	}
	if (with_epsilon) {
		for (size_t i{0}; i < num_of_states; ++i) {
			const State source{state_dist(rng)};
			aut.add_transition(source, EPSILON, state_dist(rng));
		}
	}
	aut.initial.insert(0);
	if (coin(rng)) { aut.initial.insert(state_dist(rng)); }
	for (State state{0}; state < num_of_states; ++state) {
		if (coin(rng)) { aut.final.insert(state); }
	}
	return aut;
}

/// 0 -[0,3]-> 1, 0 -[2,7]-> 2, 1 -[0,7]-> 1, 2 -5-> 0, 2 -eps-> 1 (if @p with_epsilon); final 1 and 2.
NfaIntv hand_written(const bool with_epsilon) {
	NfaIntv aut{3};
	aut.initial.insert(0);
	aut.final.insert(1);
	aut.final.insert(2);
	aut.add_transition(0, Interval{0, 3}, 1);
	aut.add_transition(0, Interval{2, 7}, 2);
	aut.add_transition(1, Interval{0, 7}, 1);
	aut.add_transition(2, Symbol{5}, 0);
	if (with_epsilon) { aut.add_transition(2, EPSILON, 1); }
	return aut;
}

/// Random automata of sizes 1 to 6 and the hand-written one; with epsilon transitions in half of them if
///  @p with_epsilon.
std::vector<NfaIntv> sample_automata(const bool with_epsilon) {
	std::mt19937 rng{with_epsilon ? 20'261'203U : 3'122'026U};
	std::vector<NfaIntv> result;
	for (size_t i{0}; i < 24; ++i) { result.push_back(random_automaton(rng, 1 + i % 6, with_epsilon && i % 2 == 1)); }
	result.push_back(hand_written(with_epsilon));
	return result;
}

Interval widen(const Interval interval) {
	if (interval.is_epsilon()) { return interval; }
	return {interval.lo * WIDTH, interval.hi * WIDTH + (WIDTH - 1)};
}

std::vector<Interval> widen(const std::span<const Interval> intervals) {
	std::vector<Interval> result;
	for (const Interval interval : intervals) { result.push_back(widen(interval)); }
	return result;
}

/// @p aut with every symbol s replaced by [s * WIDTH, s * WIDTH + WIDTH - 1]. Never expanded by @c to_nfa().
NfaIntv widen(const NfaIntv& aut) {
	NfaIntv result{aut.num_of_states()};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		for (const auto& entry : aut.delta[source].entries()) {
			for (const State target : entry.targets) { result.add_transition(source, widen(entry.interval()), target); }
		}
	}
	for (const State state : aut.initial) { result.initial.insert(state); }
	for (const State state : aut.final) { result.final.insert(state); }
	return result;
}

/// The words over the representatives of the widened intervals.
Word widen(const Word& word) {
	Word result;
	for (const Symbol symbol : word) { result.push_back(symbol == EPSILON ? EPSILON : symbol * WIDTH); }
	return result;
}

/// Do @p result and @p expected have the same language, with EPSILON read as a letter?
bool same_language(const NfaIntv& result, const Nfa& expected) {
	return nfa_alg::are_equivalent_epsilon_as_symbol(result.to_nfa(), expected);
}

template <typename Map> bool same_keys(const Map& lhs, const Map& rhs) {
	return lhs.size() == rhs.size() &&
		   std::ranges::all_of(lhs, [&](const auto& key_value) { return rhs.contains(key_value.first); });
}

bool is_final(const NfaIntv& aut, const State state) { return aut.final.contains(state); }

/// A random automaton over singletons and intervals up to thousands of symbols, some with EPSILON or DONT_CARE.
NfaIntv native_sample_aut(std::mt19937& rng) {
	const State num_of_states{1 + static_cast<State>(rng() % 6)};
	NfaIntv aut{num_of_states};
	std::uniform_int_distribution<State> states{0, num_of_states - 1};
	for (size_t i{0}; i < 2 * num_of_states; ++i) {
		const State source{states(rng)};
		const State target{states(rng)};
		if (rng() % 7 == 0) {
			aut.add_transition(source, Interval{EPSILON}, target);
			continue;
		}
		const Symbol top{rng() % 3 == 0 ? DONT_CARE - 1 : 18};
		const Symbol lo{static_cast<Symbol>(rng() % (top + 1))};
		const uint64_t end{uint64_t{lo} + rng() % 1'300};
		aut.add_transition(source, Interval{lo, static_cast<Symbol>(std::min<uint64_t>(top, end))}, target);
	}
	for (State state{0}; state < num_of_states; ++state) {
		if (rng() % 3 == 0) { aut.final.insert(state); }
	}
	if (rng() % 12 == 0) { return aut; }
	aut.initial.insert(0);
	if (rng() % 3 == 0) { aut.initial.insert(states(rng)); }
	return aut;
}

/// A random deterministic automaton of the same kind.
NfaIntv native_sample_dfa(std::mt19937& rng) { return intv_alg::determinize_classical(native_sample_aut(rng)); }

std::vector<NfaIntv> native_samples() {
	std::mt19937 rng{2'026'120};
	std::vector<NfaIntv> samples{};
	for (size_t i{0}; i < 60; ++i) { samples.push_back(native_sample_aut(rng)); }
	NfaIntv empty{};
	samples.push_back(empty);
	NfaIntv initial_only{1};
	initial_only.initial.insert(0);
	samples.push_back(initial_only);
	initial_only.final.insert(0);
	samples.push_back(initial_only);
	NfaIntv touching{3};
	touching.initial.insert(0);
	touching.final.insert(1);
	touching.add_transition(0, Interval{0, 3}, 1);
	touching.add_transition(0, Symbol{4}, 2);
	touching.add_transition(0, Interval{5, 100}, 1);
	touching.add_transition(1, Interval{DONT_CARE - 3, DONT_CARE}, 1);
	touching.add_transition(1, Interval{0, 2}, 2);
	samples.push_back(touching);
	return samples;
}

/// The symbols of @p intervals as an alphabet, EPSILON retained as an ordinary letter.
EnumAlphabet alphabet_of(const std::span<const Interval> intervals) {
	OrdVector<Symbol> symbols;
	for (const Interval interval : intervals) {
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.push_back(static_cast<Symbol>(symbol));
		}
	}
	return EnumAlphabet{symbols};
}

/// The one-state complete universal automaton over @p interval.
NfaIntv universal_over(const Interval interval) {
	NfaIntv aut{1};
	aut.initial.insert(0);
	aut.final.insert(0);
	aut.add_transition(0, interval, 0);
	return aut;
}

void check_invariants(const NfaIntv& aut) {
	for (State state{0}; state < aut.delta.num_of_states(); ++state) { CHECK(aut.delta[state].check_invariants()); }
}

} // namespace

TEST_CASE("mata::nfaintv::algorithms::determinize_classical() and determinize_four_russians()") {
	SECTION("subset construction") {
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expanded{aut.to_nfa()};
			std::unordered_map<StateSet, State> intv_map;
			std::unordered_map<StateSet, State> nfa_map;
			const NfaIntv classical{intv_alg::determinize_classical(aut, &intv_map)};
			const Nfa expected{nfa_alg::determinize_classical(expanded, &nfa_map)};
			CHECK(classical.num_of_states() == expected.num_of_states());
			CHECK(same_keys(intv_map, nfa_map));
			CHECK(same_language(classical, expected));
			CHECK(intv_alg::determinize_classical(widen(aut)).is_identical(widen(classical)));

			intv_map.clear();
			nfa_map.clear();
			const NfaIntv russians{intv_alg::determinize_four_russians(aut, {}, &intv_map)};
			const Nfa expected_russians{nfa_alg::determinize_four_russians(expanded, {}, &nfa_map)};
			CHECK(russians.num_of_states() == expected_russians.num_of_states());
			CHECK(same_keys(intv_map, nfa_map));
			CHECK(same_language(russians, expected));
			CHECK(intv_alg::determinize_four_russians(widen(aut)).is_identical(widen(russians)));
		}
	}

	SECTION("restricted to some intervals") {
		const std::vector<Interval> restriction{{2, 5}};
		const OrdVector<Symbol> symbols{2, 3, 4, 5};
		const std::vector<Interval> none{};
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expanded{aut.to_nfa()};
			const Nfa expected{nfa_alg::determinize_classical(expanded, nullptr, std::nullopt, &symbols)};
			CHECK(same_language(intv_alg::determinize_classical(aut, nullptr, std::nullopt, &restriction), expected));
			CHECK(same_language(
				intv_alg::determinize_four_russians(aut, {}, nullptr, std::nullopt, &restriction),
				nfa_alg::determinize_four_russians(expanded, {}, nullptr, std::nullopt, &symbols)
			));
			// An empty restriction keeps no transition, as in mata::nfa.
			const OrdVector<Symbol> no_symbols{};
			CHECK(same_language(
				intv_alg::determinize_classical(aut, nullptr, std::nullopt, &none),
				nfa_alg::determinize_classical(expanded, nullptr, std::nullopt, &no_symbols)
			));
		}
	}

	SECTION("discovery callback") {
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expanded{aut.to_nfa()};
			// Both stop at the third discovered macrostate. The partial automata differ: the interval version adds a
			//  whole elementary interval where the expanded one adds symbols one by one, so the macrostates are what
			//  must agree.
			std::vector<std::pair<State, StateSet>> intv_discovered;
			const NfaIntv result{
				intv_alg::determinize_classical(aut, nullptr, [&](const NfaIntv&, State, const StateSet& set) {
					intv_discovered.push_back({0, set});
					return intv_discovered.size() < 3;
				})
			};
			std::vector<std::pair<State, StateSet>> nfa_discovered;
			const Nfa expected{
				nfa_alg::determinize_classical(expanded, nullptr, [&](const Nfa&, State, const StateSet& set) {
					nfa_discovered.push_back({0, set});
					return nfa_discovered.size() < 3;
				})
			};
			REQUIRE(intv_discovered.size() == nfa_discovered.size());
			CHECK(intv_discovered == nfa_discovered);
			CHECK(result.num_of_states() == expected.num_of_states());

			size_t intv_calls{0};
			size_t nfa_calls{0};
			const NfaIntv russians{intv_alg::determinize_four_russians(
				aut, {}, nullptr, [&](const NfaIntv&, State, const StateSet&) { return ++intv_calls < 3; }
			)};
			const Nfa expected_russians{nfa_alg::determinize_four_russians(
				expanded, {}, nullptr, [&](const Nfa&, State, const StateSet&) { return ++nfa_calls < 3; }
			)};
			CHECK(intv_calls == nfa_calls);
			CHECK(russians.num_of_states() == expected_russians.num_of_states());
		}
	}

	SECTION("reductions") {
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expected{nfa_alg::determinize_classical(aut.to_nfa())};
			for (const auto reduction :
				 {intv_alg::DeterminizationReduction::Bisimulation, intv_alg::DeterminizationReduction::Simulation,
				  intv_alg::DeterminizationReduction::Adaptive}) {
				CHECK(same_language(
					intv_alg::determinize_classical(aut, nullptr, std::nullopt, nullptr, reduction), expected
				));
				const intv_alg::FourRussiansOptions options{.block_size = 2, .reduction = reduction};
				CHECK(same_language(intv_alg::determinize_four_russians(aut, options), expected));
			}
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::minimize_*()") {
	for (const NfaIntv& aut : sample_automata(true)) {
		const Nfa expanded{aut.to_nfa()};
		const NfaIntv brzozowski{intv_alg::minimize_brzozowski(aut)};
		const Nfa expected{nfa_alg::minimize_brzozowski(expanded)};
		CHECK(brzozowski.num_of_states() == expected.num_of_states());
		CHECK(same_language(brzozowski, expected));
		CHECK(intv_alg::minimize_brzozowski(widen(aut)).is_identical(widen(brzozowski)));

		const NfaIntv nondet{intv_alg::minimize_hopcroft_nondet(aut)};
		CHECK(nondet.num_of_states() == nfa_alg::minimize_hopcroft_nondet(expanded).num_of_states());
		CHECK(same_language(nondet, expected));

		const NfaIntv automatic{intv_alg::minimize_auto(aut)};
		CHECK(automatic.num_of_states() == nfa_alg::minimize_auto(expanded).num_of_states());
		CHECK(same_language(automatic, expected));

		NfaIntv dfa{intv_alg::determinize_classical(aut)};
		dfa.trim();
		Nfa expanded_dfa{nfa_alg::determinize_classical(expanded)};
		expanded_dfa.trim();
		const NfaIntv hopcroft{intv_alg::minimize_hopcroft(dfa)};
		CHECK(hopcroft.num_of_states() == nfa_alg::minimize_hopcroft(expanded_dfa).num_of_states());
		CHECK(same_language(hopcroft, expected));
		CHECK(intv_alg::minimize_hopcroft(widen(dfa)).is_identical(widen(hopcroft)));
	}
}

TEST_CASE("mata::nfaintv::algorithms::identical_successor_classes()") {
	SECTION("posts that differ only in how the intervals are cut") {
		// 0 -[0,3]-> 2 and 1 -[0,1]-> 2, 1 -[2,3]-> 3, with 2 and 3 alike: 0 and 1 are alike, too.
		NfaIntv aut{4};
		aut.add_transition(0, Interval{0, 3}, 2);
		aut.add_transition(1, Interval{0, 1}, 2);
		aut.add_transition(1, Interval{2, 3}, 3);
		aut.final.insert(2);
		aut.final.insert(3);
		const std::vector<State> expected{0, 0, 1, 1};
		CHECK(intv_alg::identical_successor_classes(aut, 4) == expected);
		CHECK(nfa_alg::identical_successor_classes(aut.to_nfa(), 4) == expected);
		CHECK(intv_alg::identical_successor_classes(widen(aut), 4) == expected);
	}

	SECTION("against mata::nfa") {
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expanded{aut.to_nfa()};
			const size_t n{aut.num_of_states()};
			CHECK(intv_alg::identical_successor_classes(aut, n) == nfa_alg::identical_successor_classes(expanded, n));
			std::vector<Level> levels(n);
			for (size_t state{0}; state < n; ++state) { levels[state] = static_cast<Level>(state % 2); }
			CHECK(
				intv_alg::identical_successor_classes(aut, n, levels) ==
				nfa_alg::identical_successor_classes(expanded, n, levels)
			);
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::complement_classical() and complement_brzozowski()") {
	SECTION("against mata::nfa") {
		const std::vector<Interval> alphabet{{0, 9}};
		const OrdVector<Symbol> symbols{0, 1, 2, 3, 4, 5, 6, 7, 8, 9};
		for (const NfaIntv& aut : sample_automata(true)) {
			const Nfa expanded{aut.to_nfa()};
			const OrdVector<Symbol> used{expanded.delta.get_used_symbols()};
			CHECK(
				same_language(intv_alg::complement_classical(aut, {}), nfa_alg::complement_classical(expanded, used))
			);
			CHECK(
				same_language(intv_alg::complement_brzozowski(aut, {}), nfa_alg::complement_brzozowski(expanded, used))
			);
			const NfaIntv classical{intv_alg::complement_classical(aut, alphabet)};
			CHECK(same_language(classical, nfa_alg::complement_classical(expanded, symbols)));
			CHECK(same_language(
				intv_alg::complement_brzozowski(aut, alphabet), nfa_alg::complement_brzozowski(expanded, symbols)
			));
			CHECK(intv_alg::complement_classical(widen(aut), widen(alphabet)).is_identical(widen(classical)));
		}
	}

	SECTION("the whole symbol space") {
		const std::vector<Interval> everything{{0, EPSILON - 1}};
		NfaIntv universal{1};
		universal.initial.insert(0);
		universal.final.insert(0);
		universal.add_transition(0, Interval{0, EPSILON - 1}, 0);
		CHECK(intv_alg::complement_classical(universal, {}).is_lang_empty());
		CHECK(intv_alg::complement_brzozowski(universal, everything).is_lang_empty());

		NfaIntv empty{1};
		empty.initial.insert(0);
		for (const NfaIntv& complement :
			 {intv_alg::complement_classical(empty, everything), intv_alg::complement_brzozowski(empty, everything)}) {
			CHECK(intv_alg::is_universal_naive(complement, everything, nullptr));
			CHECK(intv_alg::are_equivalent_epsilon_as_symbol(complement, universal));
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::is_included_*()") {
	using IntvInclusion = decltype(&intv_alg::is_included_naive);
	using NfaInclusion = decltype(&nfa_alg::is_included_naive);
	const std::vector<std::pair<IntvInclusion, NfaInclusion>> algorithms{
		{intv_alg::is_included_naive, nfa_alg::is_included_naive},
		{intv_alg::is_included_antichains, nfa_alg::is_included_antichains},
		{intv_alg::is_included_hkc, nfa_alg::is_included_hkc},
	};
	const std::vector<Interval> alphabet{{0, 7}};
	const EnumAlphabet nfa_alphabet{0, 1, 2, 3, 4, 5, 6, 7};
	const std::vector<NfaIntv> automata{sample_automata(false)};
	const auto both_final{[](const NfaIntv& lhs, const NfaIntv& rhs) {
		return [&](const State l, const State r) { return is_final(lhs, l) && is_final(rhs, r); };
	}};
	for (size_t i{0}; i < automata.size(); ++i) {
		const NfaIntv& lhs{automata[i]};
		const NfaIntv& rhs{automata[(i + 1) % automata.size()]};
		const NfaIntv intersection{intv_alg::product(lhs, rhs, both_final(lhs, rhs))};
		for (const auto& [smaller, bigger] : std::vector<std::pair<const NfaIntv*, const NfaIntv*>>{
				 {&lhs, &rhs}, {&lhs, &lhs}, {&intersection, &rhs}
			 }) {
			const Nfa expanded_smaller{smaller->to_nfa()};
			const Nfa expanded_bigger{bigger->to_nfa()};
			for (const auto& [intv_algorithm, nfa_algorithm] : algorithms) {
				Run cex;
				const bool included{intv_algorithm(*smaller, *bigger, {}, &cex)};
				CHECK(included == nfa_algorithm(expanded_smaller, expanded_bigger, nullptr, nullptr));
				if (!included) {
					CHECK(expanded_smaller.is_in_lang(cex.word));
					CHECK(!expanded_bigger.is_in_lang(cex.word));
				}
				CHECK(
					intv_algorithm(*smaller, *bigger, alphabet, nullptr) ==
					nfa_algorithm(expanded_smaller, expanded_bigger, &nfa_alphabet, nullptr)
				);
				Run wide_cex;
				CHECK(intv_algorithm(widen(*smaller), widen(*bigger), {}, &wide_cex) == included);
				if (!included) { CHECK(wide_cex.word == widen(cex.word)); }
			}
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::are_equivalent_epsilon_as_symbol()") {
	for (const bool with_epsilon : {false, true}) {
		const std::vector<NfaIntv> automata{sample_automata(with_epsilon)};
		for (size_t i{0}; i < automata.size(); ++i) {
			const NfaIntv& lhs{automata[i]};
			const NfaIntv& rhs{automata[(i + 1) % automata.size()]};
			const NfaIntv minimal{intv_alg::minimize_brzozowski(lhs)};
			for (const std::string algorithm : {"naive", "antichains", "hkc"}) {
				const ParameterMap params{{"algorithm", algorithm}};
				CHECK(intv_alg::are_equivalent_epsilon_as_symbol(lhs, minimal, {}, params));
				Run cex;
				const bool equivalent{intv_alg::are_equivalent_epsilon_as_symbol(lhs, rhs, {}, params, &cex)};
				CHECK(
					equivalent ==
					nfa_alg::are_equivalent_epsilon_as_symbol(lhs.to_nfa(), rhs.to_nfa(), nullptr, params, nullptr)
				);
				if (!equivalent && !with_epsilon) {
					CHECK(lhs.to_nfa().is_in_lang(cex.word) != rhs.to_nfa().is_in_lang(cex.word));
				}
				const std::vector<Interval> alphabet{{0, 7}, Interval{EPSILON}};
				const EnumAlphabet nfa_alphabet{0, 1, 2, 3, 4, 5, 6, 7, EPSILON};
				CHECK(
					intv_alg::are_equivalent_epsilon_as_symbol(lhs, rhs, alphabet, params) ==
					nfa_alg::are_equivalent_epsilon_as_symbol(lhs.to_nfa(), rhs.to_nfa(), &nfa_alphabet, params)
				);
				CHECK(intv_alg::are_equivalent_epsilon_as_symbol(widen(lhs), widen(rhs), {}, params) == equivalent);
			}
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::is_universal_naive() and is_universal_antichains()") {
	using IntvUniversality = decltype(&intv_alg::is_universal_naive);
	using NfaUniversality = decltype(&nfa_alg::is_universal_naive);
	const std::vector<std::pair<IntvUniversality, NfaUniversality>> algorithms{
		{intv_alg::is_universal_naive, nfa_alg::is_universal_naive},
		{intv_alg::is_universal_antichains, nfa_alg::is_universal_antichains},
	};

	SECTION("against mata::nfa") {
		const std::vector<Interval> alphabet{{0, 3}};
		const EnumAlphabet nfa_alphabet{0, 1, 2, 3};
		std::vector<NfaIntv> automata{sample_automata(false)};
		// Universal over [0, 3] and over the intervals it uses.
		NfaIntv universal{2};
		universal.initial.insert(0);
		universal.final.insert(0);
		universal.final.insert(1);
		universal.add_transition(0, Interval{0, 3}, 1);
		universal.add_transition(1, Interval{0, 3}, 0);
		universal.add_transition(1, Interval{1, 2}, 1);
		automata.push_back(universal);
		for (const NfaIntv& aut : automata) {
			const Nfa expanded{aut.to_nfa()};
			const EnumAlphabet used{expanded.delta.get_used_symbols()};
			for (const auto& [intv_algorithm, nfa_algorithm] : algorithms) {
				Run cex;
				bool universal_verdict{intv_algorithm(aut, {}, &cex)};
				CHECK(universal_verdict == nfa_algorithm(expanded, used, nullptr));
				if (!universal_verdict) { CHECK(!expanded.is_in_lang(cex.word)); }
				universal_verdict = intv_algorithm(aut, alphabet, &cex);
				CHECK(universal_verdict == nfa_algorithm(expanded, nfa_alphabet, nullptr));
				if (!universal_verdict) {
					CHECK(!expanded.is_in_lang(cex.word));
					CHECK(std::ranges::all_of(cex.word, [](const Symbol symbol) { return symbol <= 3; }));
				}
			}
		}
		CHECK(intv_alg::is_universal_naive(universal, alphabet, nullptr));
	}

	SECTION("the whole symbol space") {
		const std::vector<Interval> everything{{0, EPSILON - 1}};
		NfaIntv aut{1};
		aut.initial.insert(0);
		aut.final.insert(0);
		aut.add_transition(0, Interval{0, EPSILON - 1}, 0);
		NfaIntv almost{1};
		almost.initial.insert(0);
		almost.final.insert(0);
		almost.add_transition(0, Interval{0, EPSILON - 2}, 0);
		for (const auto& algorithm_pair : algorithms) {
			const IntvUniversality intv_algorithm{algorithm_pair.first};
			CHECK(intv_algorithm(aut, everything, nullptr));
			Run cex;
			CHECK(!intv_algorithm(almost, everything, &cex));
			// Every rejected word holds the one missing symbol.
			CHECK(std::ranges::find(cex.word, EPSILON - 1) != cex.word.end());
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::compute_relation() and quotients by simulation") {
	for (const NfaIntv& aut : sample_automata(true)) {
		const Nfa expanded{aut.to_nfa()};
		const Simlib::Util::BinaryRelation relation{intv_alg::compute_relation(aut)};
		const Simlib::Util::BinaryRelation expected_relation{nfa_alg::compute_relation(expanded)};
		REQUIRE(relation.size() == expected_relation.size());
		bool same_relation{true};
		for (size_t row{0}; row < relation.size(); ++row) {
			for (size_t column{0}; column < relation.size(); ++column) {
				same_relation = same_relation && relation.get(row, column) == expected_relation.get(row, column);
			}
		}
		CHECK(same_relation);

		std::vector<size_t> projection;
		relation.get_symmetric_quotient_projection(projection);
		StateRenaming renaming;
		StateRenaming expected_renaming;
		const NfaIntv quotient{intv_alg::quotient_by_simulation(aut, relation, projection, nullptr, &renaming)};
		const Nfa expected_quotient{
			nfa_alg::quotient_by_simulation(expanded, expected_relation, projection, nullptr, &expected_renaming)
		};
		CHECK(quotient.is_identical(NfaIntv::from_nfa(expected_quotient)));
		CHECK(renaming == expected_renaming);

		const Simlib::Util::PartitionRelation partition_relation{intv_alg::compute_partition_relation(aut)};
		const Simlib::Util::PartitionRelation expected_partition_relation{
			nfa_alg::compute_partition_relation(expanded)
		};
		std::vector<size_t> partition_projection;
		std::vector<size_t> expected_projection;
		partition_relation.get_symmetric_quotient_projection(partition_projection);
		expected_partition_relation.get_symmetric_quotient_projection(expected_projection);
		CHECK(partition_projection == expected_projection);
		const mata::BoolVector states(aut.num_of_states(), true);
		CHECK(
			intv_alg::quotient_by_simulation(aut, partition_relation, partition_projection, &states)
				.is_identical(
					NfaIntv::from_nfa(
						nfa_alg::quotient_by_simulation(
							expanded, expected_partition_relation, expected_projection, &states
						)
					)
				)
		);

		// Only the forward simulation exists; the error of mata::nfa reaches the caller.
		const ParameterMap backward{{"relation", "simulation"}, {"direction", "backward"}};
		CHECK_THROWS_AS(intv_alg::compute_relation(aut, backward), std::runtime_error);
		CHECK_THROWS_AS(intv_alg::compute_partition_relation(aut, backward), std::runtime_error);
	}
}

TEST_CASE("mata::nfaintv::algorithms::reduce_simulation() and reduce_residual*()") {
	for (const NfaIntv& aut : sample_automata(true)) {
		const Nfa expanded{aut.to_nfa()};
		StateRenaming renaming;
		StateRenaming expected_renaming;
		const NfaIntv reduced{intv_alg::reduce_simulation(aut, renaming)};
		const Nfa expected{nfa_alg::reduce_simulation(expanded, expected_renaming)};
		CHECK(reduced.num_of_states() == expected.num_of_states());
		CHECK(renaming == expected_renaming);
		CHECK(same_language(reduced, expanded));

		for (const std::string type : {"with", "after"}) {
			for (const std::string direction : {"forward", "backward"}) {
				StateRenaming residual_renaming;
				StateRenaming expected_residual_renaming;
				const NfaIntv residual{intv_alg::reduce_residual(aut, residual_renaming, type, direction)};
				CHECK(
					residual.num_of_states() ==
					nfa_alg::reduce_residual(expanded, expected_residual_renaming, type, direction).num_of_states()
				);
				CHECK(same_language(residual, expanded));
			}
		}
		const NfaIntv with{intv_alg::reduce_residual_with(aut)};
		CHECK(with.num_of_states() == nfa_alg::reduce_residual_with(expanded).num_of_states());
		CHECK(same_language(with, expanded));
		const NfaIntv after{intv_alg::reduce_residual_after(aut)};
		CHECK(after.num_of_states() == nfa_alg::reduce_residual_after(expanded).num_of_states());
		CHECK(same_language(after, expanded));
		CHECK(intv_alg::reduce_residual_after(widen(aut)).is_identical(widen(after)));
	}
}

TEST_CASE("mata::nfaintv::algorithms::product()") {
	const std::vector<NfaIntv> automata{sample_automata(true)};
	for (size_t i{0}; i < automata.size(); ++i) {
		const NfaIntv& lhs{automata[i]};
		const NfaIntv& rhs{automata[(i + 3) % automata.size()]};
		const Nfa expanded_lhs{lhs.to_nfa()};
		const Nfa expanded_rhs{rhs.to_nfa()};
		const std::function<bool(State, State)> both{[&](const State l, const State r) {
			return is_final(lhs, l) && is_final(rhs, r);
		}};
		const std::function<bool(State, State)> either{[&](const State l, const State r) {
			return is_final(lhs, l) || is_final(rhs, r);
		}};
		for (const auto& final_condition : {both, either}) {
			for (const Symbol first_epsilon : {EPSILON, Symbol{6}}) {
				std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> map;
				std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>> expected_map;
				const NfaIntv result{intv_alg::product(lhs, rhs, final_condition, first_epsilon, &map)};
				const Nfa expected{
					nfa_alg::product(expanded_lhs, expanded_rhs, final_condition, first_epsilon, &expected_map)
				};
				CHECK(result.num_of_states() == expected.num_of_states());
				CHECK(map == expected_map);
				CHECK(same_language(result, expected));
				const Symbol wide_first_epsilon{first_epsilon == EPSILON ? EPSILON : first_epsilon * WIDTH};
				CHECK(
					intv_alg::product(widen(lhs), widen(rhs), final_condition, wide_first_epsilon)
						.is_identical(widen(result))
				);
			}
		}
	}
}

TEST_CASE("mata::nfaintv::algorithms::concatenate_eps()") {
	const std::vector<NfaIntv> automata{sample_automata(true)};
	for (size_t i{0}; i < automata.size(); ++i) {
		const NfaIntv& lhs{automata[i]};
		const NfaIntv& rhs{automata[(i + 5) % automata.size()]};
		const Nfa expanded_lhs{lhs.to_nfa()};
		const Nfa expanded_rhs{rhs.to_nfa()};
		for (const Symbol epsilon : {EPSILON, Symbol{5}}) {
			for (const bool use_epsilon : {false, true}) {
				StateRenaming lhs_renaming;
				StateRenaming rhs_renaming;
				StateRenaming expected_lhs_renaming;
				StateRenaming expected_rhs_renaming;
				const NfaIntv result{
					intv_alg::concatenate_eps(lhs, rhs, epsilon, use_epsilon, &lhs_renaming, &rhs_renaming)
				};
				const Nfa expected{nfa_alg::concatenate_eps(
					expanded_lhs, expanded_rhs, epsilon, use_epsilon, &expected_lhs_renaming, &expected_rhs_renaming
				)};
				CHECK(result.num_of_states() == expected.num_of_states());
				CHECK(lhs_renaming == expected_lhs_renaming);
				CHECK(rhs_renaming == expected_rhs_renaming);
				CHECK(same_language(result, expected));

				NfaIntv consumed_lhs{lhs};
				CHECK(
					intv_alg::concatenate_eps(std::move(consumed_lhs), rhs, epsilon, use_epsilon).is_identical(result)
				);
				// NOLINTNEXTLINE(bugprone-use-after-move): the moved-from state is exactly what is asserted here.
				CHECK(consumed_lhs.num_of_states() == 0);
				NfaIntv both_lhs{lhs};
				NfaIntv both_rhs{rhs};
				CHECK(
					intv_alg::concatenate_eps(std::move(both_lhs), std::move(both_rhs), epsilon, use_epsilon)
						.is_identical(result)
				);
				// NOLINTNEXTLINE(bugprone-use-after-move): the moved-from state is exactly what is asserted here.
				CHECK(both_rhs.num_of_states() == 0);
				NfaIntv aliased{lhs};
				CHECK(
					intv_alg::concatenate_eps(std::move(aliased), aliased, epsilon, use_epsilon)
						.is_identical(intv_alg::concatenate_eps(lhs, lhs, epsilon, use_epsilon))
				);
			}
		}
		CHECK(
			intv_alg::concatenate_eps(widen(lhs), widen(rhs), EPSILON, true)
				.is_identical(widen(intv_alg::concatenate_eps(lhs, rhs, EPSILON, true)))
		);
	}
}

TEST_CASE("mata::nfaintv::algorithms::macrostate_signature()") {
	CHECK(intv_alg::macrostate_signature(StateSet{0, 65}) == nfa_alg::macrostate_signature(StateSet{0, 65}));
}

namespace {
/// Words whose second last symbol is in [4, 7], over [0, 7]; its minimal NFA has three states.
NfaIntv second_last_is_high() {
	NfaIntv aut{3};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, Interval{0, 7}, 0);
	aut.add_transition(0, Interval{4, 7}, 1);
	aut.add_transition(1, Interval{0, 7}, 2);
	// A redundant copy of state 1 for the reduction to remove.
	aut.add_state(3);
	aut.add_transition(0, Interval{4, 7}, 3);
	aut.add_transition(3, Interval{0, 7}, 2);
	return aut;
}

/// Runs @p reduce, or skips the test if the solver is not available.
template <typename Reduce> NfaIntv reduce_or_skip(Reduce&& reduce) {
	try {
		return std::forward<Reduce>(reduce)();
	} catch (const intv_alg::ExternalSolverNotFound& error) {
		if (std::getenv("MATA_TESTS_REQUIRE_SOLVERS") != nullptr) { FAIL(error.what()); }
		SKIP(error.what());
	}
	return NfaIntv{};
}
} // namespace

TEST_CASE("mata::nfaintv::algorithms::reduce_sat()") {
	const NfaIntv aut{second_last_is_high()};
	const NfaIntv reduced{reduce_or_skip([&] { return intv_alg::reduce_sat(aut); })};
	const Nfa expected{nfa_alg::reduce_sat(aut.to_nfa())};
	CHECK(reduced.num_of_states() == expected.num_of_states());
	CHECK(reduced.num_of_states() == 3);
	CHECK(same_language(reduced, aut.to_nfa()));
	CHECK(intv_alg::reduce_sat(aut, "dfa").num_of_states() == nfa_alg::reduce_sat(aut.to_nfa(), "dfa").num_of_states());
}

TEST_CASE("mata::nfaintv::algorithms::reduce_qbf()") {
	const NfaIntv aut{second_last_is_high()};
	const NfaIntv reduced{reduce_or_skip([&] { return intv_alg::reduce_qbf(aut); })};
	CHECK(reduced.num_of_states() == nfa_alg::reduce_qbf(aut.to_nfa()).num_of_states());
	CHECK(same_language(reduced, aut.to_nfa()));
}

TEST_CASE("mata::nfaintv::algorithms native subset construction against mata on the expansion") {
	for (const NfaIntv& aut : native_samples()) {
		const Nfa expanded{aut.to_nfa()};

		SECTION("determinize: identical results, subset maps and discovery order") {
			std::unordered_map<StateSet, State> intv_map, nfa_map;
			const NfaIntv classical{intv_alg::determinize_classical(aut, &intv_map)};
			const Nfa expected{nfa_alg::determinize_classical(expanded, &nfa_map)};
			CHECK(classical.to_nfa().is_identical(expected));
			CHECK(intv_map == nfa_map);
			check_invariants(classical);

			std::vector<std::tuple<State, size_t, StateSet>> intv_seen, nfa_seen;
			const NfaIntv traced{intv_alg::determinize_classical(
				aut, nullptr, [&](const NfaIntv& partial, const State state, const StateSet& macrostate) {
					intv_seen.emplace_back(state, partial.num_of_states(), macrostate);
					return true;
				}
			)};
			nfa_alg::determinize_classical(
				expanded, nullptr, [&](const Nfa& partial, const State state, const StateSet& macrostate) {
					nfa_seen.emplace_back(state, partial.num_of_states(), macrostate);
					return true;
				}
			);
			CHECK(intv_seen == nfa_seen);
			CHECK(traced.is_identical(classical));

			intv_map.clear();
			nfa_map.clear();
			const NfaIntv russians{intv_alg::determinize_four_russians(aut, {}, &intv_map)};
			const Nfa expected_russians{nfa_alg::determinize_four_russians(expanded, {}, &nfa_map)};
			CHECK(russians.to_nfa().is_identical(expected));
			CHECK(intv_map == nfa_map);
			CHECK(russians.num_of_states() == expected_russians.num_of_states());
			CHECK(same_language(russians, expected_russians));

			CHECK(mata::nfaintv::determinize(aut, ParameterMap{{"algorithm", "classical"}}).is_identical(classical));
			CHECK(
				mata::nfaintv::determinize(aut, ParameterMap{{"algorithm", "four_russians"}}).is_identical(classical)
			);
			CHECK(mata::nfaintv::as_dfa(aut).is_identical(classical));
			NfaIntv consumed{aut};
			CHECK(mata::nfaintv::as_dfa(std::move(consumed)).is_identical(classical));
		}

		SECTION("restrict_to_symbols") {
			const std::vector<Interval> restriction{{0, 4}, {1'000, 2'000}, Interval{EPSILON}};
			const OrdVector<Symbol> symbols{alphabet_of(restriction).get_alphabet_symbols()};
			const NfaIntv restricted{intv_alg::determinize_classical(aut, nullptr, std::nullopt, &restriction)};
			CHECK(restricted.to_nfa().is_identical(
				nfa_alg::determinize_classical(expanded, nullptr, std::nullopt, &symbols)
			));
			const NfaIntv russians{intv_alg::determinize_four_russians(aut, {}, nullptr, std::nullopt, &restriction)};
			CHECK(russians.is_identical(restricted));
			CHECK(
				mata::nfaintv::determinize(
					aut, nullptr, std::nullopt, &restriction, ParameterMap{{"algorithm", "classical"}}
				)
					.is_identical(restricted)
			);
		}

		SECTION("complement") {
			const std::vector<Interval> alphabet{{0, 4}, {1'000, 2'000}, Interval{EPSILON}};
			const OrdVector<Symbol> symbols{alphabet_of(alphabet).get_alphabet_symbols()};
			const OrdVector<Symbol> used{expanded.delta.get_used_symbols()};
			for (const std::string algorithm : {"classical", "brzozowski"}) {
				const NfaIntv canned{
					algorithm == "classical" ? intv_alg::complement_classical(aut, alphabet)
											 : intv_alg::complement_brzozowski(aut, alphabet)
				};
				const Nfa reference{
					algorithm == "classical" ? nfa_alg::complement_classical(expanded, symbols)
											 : nfa_alg::complement_brzozowski(expanded, symbols)
				};
				CHECK(same_language(canned, reference));
				CHECK(canned.num_of_states() == reference.num_of_states());
				check_invariants(canned);
				const NfaIntv used_complement{
					algorithm == "classical" ? intv_alg::complement_classical(aut, {})
											 : intv_alg::complement_brzozowski(aut, {})
				};
				CHECK(same_language(
					used_complement, algorithm == "classical" ? nfa_alg::complement_classical(expanded, used)
															  : nfa_alg::complement_brzozowski(expanded, used)
				));
				const ParameterMap params{{"algorithm", algorithm}};
				const Nfa expected{mata::nfa::complement(expanded, symbols, params)};
				const NfaIntv result{mata::nfaintv::complement(aut, alphabet, params)};
				CHECK(same_language(result, expected));
				CHECK(result.num_of_states() == expected.num_of_states());
				NfaIntv consumed{aut};
				CHECK(mata::nfaintv::complement(std::move(consumed), alphabet, params).is_identical(result));
				OrdVector<Symbol> ordinary{used};
				ordinary.erase(EPSILON);
				CHECK(
					same_language(mata::nfaintv::complement(aut, {}, params), mata::nfa::complement(expanded, ordinary))
				);
			}
		}

		SECTION("minimize") {
			for (const std::string algorithm : {"auto", "brzozowski", "hopcroft_nondet"}) {
				const ParameterMap params{{"algorithm", algorithm}};
				const NfaIntv result{mata::nfaintv::minimize(aut, params)};
				const Nfa expected{mata::nfa::minimize(expanded, params)};
				CHECK(result.num_of_states() == expected.num_of_states());
				CHECK(same_language(result, expected));
				check_invariants(result);
			}
		}

		SECTION("universality") {
			const EnumAlphabet used{expanded.delta.get_used_symbols()};
			Run reference{};
			const bool expected{nfa_alg::is_universal_antichains(expanded, used, &reference)};
			using UniversalFn = bool (*)(const NfaIntv&, std::span<const Interval>, Run*);
			const std::initializer_list<UniversalFn> universal_fns{
				intv_alg::is_universal_naive, intv_alg::is_universal_antichains
			};
			for (const UniversalFn algorithm : universal_fns) {
				Run cex{};
				CHECK(algorithm(aut, {}, &cex) == expected);
				if (expected) {
					CHECK(cex.word.empty());
				} else {
					CHECK(!expanded.is_in_lang(cex.word, true));
					NfaIntv universe{universal_over(
						aut.get_used_intervals().empty() ? Interval{0, 0} : aut.get_used_intervals().front()
					)};
					for (const Interval interval : aut.get_used_intervals()) {
						universe.add_transition(0, interval, 0);
					}
					CHECK(universe.is_in_lang(cex.word, true));
				}
			}
			const std::optional<Word> word{aut.get_word_from_complement()};
			CHECK(word.has_value() == expanded.get_word_from_complement(&used).has_value());
			if (word.has_value()) { CHECK_FALSE(expanded.is_in_lang(*word, true)); }
		}
	}
}

TEST_CASE("mata::nfaintv native determinize of deterministic inputs") {
	const std::vector<NfaIntv> samples{native_samples()};
	for (size_t i{0}; i < samples.size(); i += 4) {
		const NfaIntv deterministic{intv_alg::determinize_classical(samples[i])};
		const Nfa expanded{deterministic.to_nfa()};
		std::unordered_map<StateSet, State> intv_map, nfa_map;
		const NfaIntv result{intv_alg::determinize_classical(deterministic, &intv_map)};
		CHECK(result.to_nfa().is_identical(nfa_alg::determinize_classical(expanded, &nfa_map)));
		CHECK(intv_map == nfa_map);
		CHECK(mata::nfaintv::as_dfa(deterministic).is_identical(deterministic));
	}
}
