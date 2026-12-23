/* Tests of the noodlification of interval automata against seg_nfa on the widened automata. */

#include <algorithm>
#include <array>
#include <chrono>
#include <filesystem>
#include <functional>
#include <iostream>
#include <map>
#include <memory>
#include <optional>
#include <random>
#include <set>
#include <span>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/applications/strings.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/nftintv/partition.hh"

using namespace mata::applications::strings;
using mata::EPSILON;
using mata::Symbol;
using mata::Word;
using mata::nfa::Nfa;
using mata::nfaintv::Interval;
using mata::nfaintv::NfaIntv;
using mata::nft::Nft;
using mata::nftintv::NftIntv;
using State = mata::State;

namespace {

constexpr Symbol WIDE_MAX{0x2'FF'FF};

/// Singletons, blocks and arbitrary intervals inside [@p offset, @p offset + @p max_symbol].
Interval random_interval(std::mt19937& rng, const Symbol max_symbol, const Symbol offset = 0) {
	const auto lo{static_cast<Symbol>(rng() % (max_symbol + 1))};
	switch (rng() % 4) {
		case 0:
			return Interval{static_cast<Symbol>(offset + lo)};
		case 1:
			return {offset, static_cast<Symbol>(offset + max_symbol)};
		default:
			return {static_cast<Symbol>(offset + lo), static_cast<Symbol>(offset + lo + rng() % (max_symbol + 1 - lo))};
	}
}

/// A random NFA with up to @p num_of_states states over intervals inside [@p offset, @p offset + @p max_symbol];
///  sometimes sigma star over that range.
NfaIntv random_nfa(std::mt19937& rng, const size_t num_of_states, const Symbol max_symbol, const Symbol offset = 0) {
	NfaIntv aut{num_of_states};
	aut.initial.insert(0);
	if (rng() % 5 == 0) {
		aut.final.insert(0);
		aut.delta.add(0, Interval{offset, static_cast<Symbol>(offset + max_symbol)}, 0);
		return aut;
	}
	if (num_of_states > 1 && rng() % 4 == 0) { aut.initial.insert(static_cast<State>(rng() % num_of_states)); }
	for (size_t i{0}, finals{1 + rng() % 2}; i < finals; ++i) {
		aut.final.insert(static_cast<State>(rng() % num_of_states));
	}
	for (State source{0}; source < num_of_states; ++source) {
		for (size_t edge{0}, edges{1 + rng() % 3}; edge < edges; ++edge) {
			aut.delta.add(source, random_interval(rng, max_symbol, offset), static_cast<State>(rng() % num_of_states));
		}
	}
	return aut;
}

/// A random two-level transducer without jumps over intervals inside [@p offset, @p offset + @p max_symbol], with some
///  EPSILON edges. With @p homomorphic, its initial state is the only one of level 0, initial and final.
NftIntv random_transducer(
	std::mt19937& rng, const size_t per_level, const Symbol max_symbol, const bool homomorphic, const Symbol offset = 0
) {
	const size_t level_zero{homomorphic ? 1 : per_level};
	NftIntv aut{NftIntv::with_levels(2)};
	for (size_t i{0}; i < level_zero; ++i) { aut.add_state_with_level(0); }
	for (size_t i{0}; i < per_level; ++i) { aut.add_state_with_level(1); }
	aut.initial.insert(0);
	aut.final.insert(homomorphic ? 0 : static_cast<State>(rng() % level_zero));
	const auto label = [&]() { return rng() % 6 == 0 ? Interval{EPSILON} : random_interval(rng, max_symbol, offset); };
	for (State source{0}; source < level_zero; ++source) {
		for (size_t edge{0}, edges{1 + rng() % 3}; edge < edges; ++edge) {
			aut.add_transition(source, label(), static_cast<State>(level_zero + rng() % per_level));
		}
	}
	for (State source{0}; source < per_level; ++source) {
		for (size_t edge{0}, edges{1 + rng() % 2}; edge < edges; ++edge) {
			aut.add_transition(
				static_cast<State>(level_zero + source), label(), static_cast<State>(rng() % level_zero)
			);
		}
	}
	return aut;
}

/// Copies of @p automata, each automaton once, keeping the aliasing of the shared pointers.
template <class Aut> std::vector<std::shared_ptr<Aut>> copy_all(const std::vector<std::shared_ptr<Aut>>& automata) {
	std::vector<std::shared_ptr<Aut>> copies{};
	for (size_t i{0}; i < automata.size(); ++i) {
		const auto alias{std::ranges::find(automata.begin(), automata.begin() + static_cast<long>(i), automata[i])};
		copies.push_back(
			alias != automata.begin() + static_cast<long>(i) ? copies[static_cast<size_t>(alias - automata.begin())]
															 : std::make_shared<Aut>(*automata[i])
		);
	}
	return copies;
}

/// Widened copies of @p automata, keeping the aliasing of the shared pointers.
std::vector<std::shared_ptr<Nfa>> widen_all(const std::vector<std::shared_ptr<NfaIntv>>& automata) {
	std::vector<std::shared_ptr<Nfa>> widened{};
	for (size_t i{0}; i < automata.size(); ++i) {
		const auto alias{std::ranges::find(automata.begin(), automata.begin() + static_cast<long>(i), automata[i])};
		widened.push_back(
			alias != automata.begin() + static_cast<long>(i) ? widened[static_cast<size_t>(alias - automata.begin())]
															 : std::make_shared<Nfa>(automata[i]->to_nfa())
		);
	}
	return widened;
}

bool same_language(const seg_nfaintv::NoodleSegment& actual, const seg_nfa::NoodleSegment& expected) {
	return mata::nfa::are_equivalent(actual.to_nfa().to_nfa(), expected.to_nfa());
}

void check_equation_noodles(
	const std::vector<seg_nfaintv::NoodleWithEpsilonsCounter>& actual,
	const std::vector<seg_nfa::NoodleWithEpsilonsCounter>& expected
) {
	REQUIRE(actual.size() == expected.size());
	for (size_t noodle{0}; noodle < actual.size(); ++noodle) {
		REQUIRE(actual[noodle].size() == expected[noodle].size());
		for (size_t segment{0}; segment < actual[noodle].size(); ++segment) {
			CHECK(actual[noodle][segment].second == expected[noodle][segment].second);
			CHECK(same_language(actual[noodle][segment].first, expected[noodle][segment].first));
		}
	}
}

void check_equation_noodles(
	const std::vector<seg_nfaintv::Noodle>& actual, const std::vector<seg_nfa::Noodle>& expected
) {
	REQUIRE(actual.size() == expected.size());
	for (size_t noodle{0}; noodle < actual.size(); ++noodle) {
		REQUIRE(actual[noodle].size() == expected[noodle].size());
		for (size_t segment{0}; segment < actual[noodle].size(); ++segment) {
			CHECK(same_language(actual[noodle][segment], expected[noodle][segment]));
		}
	}
}

/// Runs both noodlifications for equations on copies of the sides and compares them; returns the number of noodles.
size_t check_equation(
	const std::vector<std::shared_ptr<NfaIntv>>& lhs,
	const std::vector<std::shared_ptr<NfaIntv>>& rhs,
	const bool include_empty,
	const mata::ParameterMap& params
) {
	const auto expected{seg_nfa::noodlify_for_equation(widen_all(lhs), widen_all(rhs), include_empty, params)};
	const auto actual{seg_nfaintv::noodlify_for_equation(copy_all(lhs), copy_all(rhs), include_empty, params)};
	check_equation_noodles(actual, expected);

	std::vector<NfaIntv> lhs_copies{};
	std::vector<Nfa> lhs_widened{};
	for (const auto& aut : lhs) {
		lhs_copies.push_back(*aut);
		lhs_widened.push_back(aut->to_nfa());
	}
	const std::vector<std::reference_wrapper<NfaIntv>> lhs_refs{lhs_copies.begin(), lhs_copies.end()};
	const std::vector<std::reference_wrapper<Nfa>> lhs_widened_refs{lhs_widened.begin(), lhs_widened.end()};
	check_equation_noodles(
		seg_nfaintv::noodlify_for_equation(lhs_refs, *rhs.front(), include_empty, params),
		seg_nfa::noodlify_for_equation(lhs_widened_refs, rhs.front()->to_nfa(), include_empty, params)
	);
	return actual.size();
}

/**
 * @brief Whether the jump-free two-level @p lhs and @p rhs relate the same pairs of words, EPSILON being padding.
 *
 * @c nft::are_equivalent() reads EPSILON as a letter, so it tells apart transducers that differ only in rounds
 *  (EPSILON, EPSILON), which the reductions remove in different places. Each round (x, y) becomes one letter of an
 *  NFA over pairs, the round (EPSILON, EPSILON) an EPSILON transition.
 */
bool same_relation(const Nft& lhs, const Nft& rhs) {
	const NftIntv lhs_interval_nft{NftIntv::from_nft(lhs)};
	const NftIntv rhs_interval_nft{NftIntv::from_nft(rhs)};
	// Pair construction must see the joint interval classes, not every concrete symbol of the widened alphabet.
	const mata::nftintv::AlphabetPartition partition{{lhs_interval_nft, rhs_interval_nft}};
	const Nft lhs_numbered{partition.to_nft(lhs_interval_nft)};
	const Nft rhs_numbered{partition.to_nft(rhs_interval_nft)};
	std::map<std::pair<Symbol, Symbol>, Symbol> letters{};
	const auto pair_nfa = [&](const Nft& nft) -> std::optional<Nfa> {
		Nfa result{nft.num_of_states(), nft.initial, nft.final};
		for (State source{0}; source < nft.num_of_states(); ++source) {
			if (nft.levels[source] != 0) { continue; }
			for (const auto& first : nft.delta[source]) {
				for (const State middle : first.targets) {
					if (nft.levels[middle] != 1) { return std::nullopt; }
					for (const auto& second : nft.delta[middle]) {
						Symbol letter{EPSILON};
						if (first.symbol != EPSILON || second.symbol != EPSILON) {
							letter = letters.try_emplace({first.symbol, second.symbol}, letters.size()).first->second;
						}
						for (const State target : second.targets) { result.delta.add(source, letter, target); }
					}
				}
			}
		}
		return mata::nfa::remove_epsilon(result);
	};
	const std::optional<Nfa> lhs_pairs{pair_nfa(lhs_numbered)};
	const std::optional<Nfa> rhs_pairs{pair_nfa(rhs_numbered)};
	return lhs_pairs && rhs_pairs && mata::nfa::are_equivalent(*lhs_pairs, *rhs_pairs);
}

bool same_element(
	const seg_nfaintv::TransducerNoodleElement& actual, const seg_nfa::TransducerNoodleElement& expected
) {
	return actual.input_index == expected.input_index && actual.output_index == expected.output_index &&
		   same_relation(actual.transducer->to_nft().unwind_jumps(), expected.transducer->unwind_jumps()) &&
		   mata::nfa::are_equivalent(actual.input_aut->to_nfa(), *expected.input_aut) &&
		   mata::nfa::are_equivalent(actual.output_aut->to_nfa(), *expected.output_aut);
}

/// The noodles are equal up to the languages of their elements and their order; the products may differ in their
///  state numbering, which orders the noodles.
void check_transducer_noodles(
	const std::vector<seg_nfaintv::TransducerNoodle>& actual, const std::vector<seg_nfa::TransducerNoodle>& expected
) {
	REQUIRE(actual.size() == expected.size());
	std::vector<bool> matched(expected.size(), false);
	for (const seg_nfaintv::TransducerNoodle& noodle : actual) {
		bool found{false};
		for (size_t candidate{0}; candidate < expected.size() && !found; ++candidate) {
			if (matched[candidate] || expected[candidate].size() != noodle.size()) { continue; }
			found = true;
			for (size_t element{0}; element < noodle.size() && found; ++element) {
				found = same_element(noodle[element], expected[candidate][element]);
			}
			matched[candidate] = found;
		}
		CHECK(found);
	}
}

/// Runs both noodlifications for transducers on copies of the automata and compares them; @p expected_nft is the
///  widened transducer. Returns the number of noodles.
size_t check_transducer(
	const NftIntv& nft,
	const Nft& expected_nft,
	const std::vector<std::shared_ptr<NfaIntv>>& input,
	const std::vector<std::shared_ptr<NfaIntv>>& output,
	const bool reduce_intersection,
	const bool use_homomorphic_heuristic
) {
	const auto expected{seg_nfa::noodlify_for_transducer(
		std::make_shared<Nft>(expected_nft), widen_all(input), widen_all(output), reduce_intersection,
		use_homomorphic_heuristic
	)};
	const auto actual{seg_nfaintv::noodlify_for_transducer(
		std::make_shared<NftIntv>(nft), copy_all(input), copy_all(output), reduce_intersection,
		use_homomorphic_heuristic
	)};
	check_transducer_noodles(actual, expected);
	return actual.size();
}

/// Sigma star over @p alphabet.
NfaIntv sigma_star(const Interval alphabet) {
	NfaIntv aut{1};
	aut.initial.insert(0);
	aut.final.insert(0);
	aut.delta.add(0, alphabet, 0);
	return aut;
}

size_t num_of_transitions(const NfaIntv& aut) { return aut.delta.num_of_transitions(); }

} // namespace

TEST_CASE("seg_nfaintv::noodlify_for_equation() equals seg_nfa on random automata") {
	size_t num_of_noodles{0};
	size_t num_of_nonempty{0};
	for (const bool include_empty : {false, true}) {
		for (const char* const reduce : {"false", "forward", "backward", "bidirectional"}) {
			std::mt19937 rng{include_empty ? 7'130U : 5'021U};
			for (size_t round{0}; round < 25; ++round) {
				const Symbol max_symbol{round % 5 == 4 ? Symbol{300} : Symbol{7}};
				std::vector<std::shared_ptr<NfaIntv>> lhs{};
				for (size_t i{0}, count{1 + rng() % 3}; i < count; ++i) {
					if (i > 0 && rng() % 5 == 0) {
						lhs.push_back(lhs.front());
					} else {
						lhs.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 4, max_symbol)));
					}
				}
				std::vector<std::shared_ptr<NfaIntv>> rhs{};
				for (size_t i{0}, count{1 + rng() % 2}; i < count; ++i) {
					rhs.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 4, max_symbol)));
				}
				const size_t noodles{check_equation(lhs, rhs, include_empty, {{"reduce", reduce}})};
				num_of_noodles += noodles;
				num_of_nonempty += noodles > 0 ? 1 : 0;
			}
		}
	}
	// The comparison is not vacuous.
	CHECK(num_of_noodles > 500);
	CHECK(num_of_nonempty > 100);
}

TEST_CASE("seg_nfaintv::noodlify_for_equation() equals seg_nfa with ordered delimiters and merged noodles") {
	size_t num_of_noodles{0};
	for (const char* const order : {"false", "true"}) {
		for (const char* const merge : {"false", "true"}) {
			std::mt19937 rng{3'301U};
			for (size_t round{0}; round < 25; ++round) {
				std::vector<std::shared_ptr<NfaIntv>> lhs{};
				for (size_t i{0}, count{1 + rng() % 3}; i < count; ++i) {
					lhs.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 4, Symbol{7})));
				}
				std::vector<std::shared_ptr<NfaIntv>> rhs{};
				for (size_t i{0}, count{1 + rng() % 3}; i < count; ++i) {
					rhs.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 4, Symbol{7})));
				}
				num_of_noodles += check_equation(
					lhs, rhs, false, {{"reduce", "forward"}, {"order_delimiters", order}, {"merge_noodles", merge}}
				);
			}
		}
	}
	// The comparison is not vacuous.
	CHECK(num_of_noodles > 100);
}

TEST_CASE("seg_nfaintv::noodlify_for_equation() keeps a nonempty product when an order of delimiters empties it") {
	// The operands' own EPSILON and EPSILON - 1 transitions read as delimiters. The product of the first equation
	//  accepts only EPSILON EPSILON-1, which the right side's delimiter first refuses; that of the second only
	//  EPSILON-1 EPSILON, which the left side's first refuses; that of the third only words both orders refuse.
	const auto empty_word{std::make_shared<NfaIntv>(1)};
	empty_word->initial.insert(0);
	empty_word->final.insert(0);
	const auto one_symbol{[](const Symbol symbol) {
		const auto aut{std::make_shared<NfaIntv>(2)};
		aut->initial.insert(0);
		aut->final.insert(1);
		aut->delta.add(0, Interval{symbol}, 1);
		return aut;
	}};
	const auto epsilon{one_symbol(EPSILON)};
	const auto epsilon_minus_one{one_symbol(EPSILON - 1)};
	using Side = std::vector<std::shared_ptr<NfaIntv>>;
	const std::vector<std::pair<Side, Side>> equations{
		{{empty_word}, {epsilon, empty_word}},
		{{epsilon_minus_one, empty_word}, {empty_word}},
		{{epsilon_minus_one, empty_word}, {epsilon, empty_word}},
	};
	for (const char* const reduce : {"false", "forward"}) {
		for (size_t equation{0}; equation < equations.size(); ++equation) {
			INFO("equation " << equation << ", reduce " << reduce);
			const auto& [lhs, rhs]{equations[equation]};
			REQUIRE(check_equation(lhs, rhs, false, {{"reduce", reduce}}) > 0);
			CHECK(check_equation(lhs, rhs, false, {{"reduce", reduce}, {"order_delimiters", "true"}}) > 0);
		}
	}
}

TEST_CASE("seg_nfaintv::noodlify_for_equation() equals seg_nfa on character classes") {
	NfaIntv letters{sigma_star({'a', 'z'})};
	NfaIntv digits{2};
	digits.initial.insert(0);
	digits.final.insert(1);
	digits.delta.add(0, Interval{'0', '9'}, 1);
	digits.delta.add(1, Interval{'0', '9'}, 1);
	NfaIntv word{4};
	word.initial.insert(0);
	word.final.insert(3);
	word.delta.add(0, Interval{'a', 'z'}, 0);
	word.delta.add(0, Interval{'0', '9'}, 0);
	word.delta.add(0, Interval{'-'}, 1);
	word.delta.add(1, Interval{'0', '4'}, 2);
	word.delta.add(2, Interval{'a', 'c'}, 3);
	word.delta.add(3, Interval{'a', 'z'}, 3);
	NfaIntv empty{1};
	empty.initial.insert(0);

	const auto shared = [](const NfaIntv& aut) { return std::make_shared<NfaIntv>(aut); };
	SECTION("Several variables against one word") {
		for (const char* const reduce : {"false", "forward"}) {
			check_equation(
				{shared(letters), shared(sigma_star({'-', '-'})), shared(digits), shared(letters)}, {shared(word)},
				false, {{"reduce", reduce}}
			);
		}
	}
	SECTION("Both sides with several automata") {
		check_equation(
			{shared(letters), shared(digits)}, {shared(word), shared(sigma_star({'0', 'z'}))}, false,
			{{"reduce", "forward"}}
		);
	}
	SECTION("Empty languages") {
		check_equation({shared(letters), shared(empty)}, {shared(word)}, false, {{"reduce", "false"}});
		check_equation({shared(letters)}, {shared(empty)}, true, {{"reduce", "false"}});
		CHECK(seg_nfaintv::noodlify_for_equation({shared(digits)}, {shared(letters)}).empty());
	}
}

TEST_CASE("seg_nfaintv::noodlify_for_equation() does not enumerate wide ranges") {
	const Interval sigma{0, WIDE_MAX};
	NfaIntv with_a{3};
	with_a.initial.insert(0);
	with_a.final.insert(2);
	with_a.delta.add(0, sigma, 0);
	with_a.delta.add(0, Interval{'a'}, 2);
	with_a.delta.add(2, sigma, 2);

	const auto start{std::chrono::steady_clock::now()};
	const auto noodles{seg_nfaintv::noodlify_for_equation(
		{std::make_shared<NfaIntv>(sigma_star(sigma)), std::make_shared<NfaIntv>(sigma_star(sigma))},
		{std::make_shared<NfaIntv>(with_a)}, false, {{"reduce", "forward"}}
	)};
	NfaIntv lhs{sigma_star(sigma)};
	const auto single_noodles{seg_nfaintv::noodlify_for_equation({lhs, lhs}, with_a)};
	const auto elapsed{std::chrono::steady_clock::now() - start};
	CHECK(elapsed < std::chrono::milliseconds{50});

	// The 'a' is in the first or in the second variable; the other one is sigma star.
	REQUIRE(noodles.size() == 2);
	std::set<std::pair<bool, bool>> accepts_epsilon{};
	for (const auto& noodle : noodles) {
		REQUIRE(noodle.size() == 2);
		for (const auto& [segment, counters] : noodle) {
			const NfaIntv segment_nfa{segment.to_nfa()};
			CHECK(segment_nfa.num_of_states() <= 4);
			CHECK(num_of_transitions(segment_nfa) <= 6);
			// Wide symbols stay; the reduction drops the 'a' loops before the 'a' of a noodle.
			const bool keeps_wide_symbols{
				segment_nfa.is_in_lang(Word{WIDE_MAX, 'b', 0}) || segment_nfa.is_in_lang(Word{WIDE_MAX, 'b', 0, 'a'})
			};
			CHECK(keeps_wide_symbols);
			CHECK(counters.size() == 2);
		}
		accepts_epsilon.emplace(
			noodle[0].first.to_nfa().is_in_lang(Word{}), noodle[1].first.to_nfa().is_in_lang(Word{})
		);
	}
	CHECK(accepts_epsilon == std::set<std::pair<bool, bool>>{{false, true}, {true, false}});
	REQUIRE(single_noodles.size() == 2);
	for (const auto& noodle : single_noodles) {
		for (const auto& segment : noodle) { CHECK(num_of_transitions(segment.to_nfa()) <= 6); }
	}
}

TEST_CASE("seg_nfaintv::is_nft_homomorphic()") {
	NftIntv identity{NftIntv::with_levels(2, 1, {0}, {0})};
	identity.add_transition(0, Interval{'a', 'z'}, 0);
	CHECK(seg_nfaintv::is_nft_homomorphic(identity));
	const State middle{identity.add_state_with_level(1)};
	identity.add_transition(0, Interval{'0', '9'}, middle);
	identity.add_transition(middle, EPSILON, 0);
	CHECK(seg_nfaintv::is_nft_homomorphic(identity));

	NftIntv two_states{identity};
	const State second{two_states.add_state_with_level(0)};
	const State second_middle{two_states.add_state_with_level(1)};
	two_states.add_transition(middle, Interval{'x'}, second);
	two_states.add_transition(second, EPSILON, second_middle);
	two_states.add_transition(second_middle, Interval{'y'}, 0);
	CHECK(seg_nfaintv::is_nft_homomorphic(two_states));
	two_states.add_transition(second, Interval{'q'}, second_middle);
	CHECK(!seg_nfaintv::is_nft_homomorphic(two_states));

	NftIntv other_final{identity};
	other_final.final.insert(middle);
	CHECK(!seg_nfaintv::is_nft_homomorphic(other_final));
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() equals seg_nfa on random transducers") {
	std::mt19937 rng{20'261'205U};
	size_t num_of_noodles{0};
	size_t num_of_nonempty{0};
	for (size_t round{0}; round < 100; ++round) {
		const bool homomorphic{round % 3 == 0};
		// Near the top of the symbol space, [EPSILON - 11, EPSILON - 4] touches the delimiters EPSILON - 3 and
		//  EPSILON - 2, which interval posts may merge with it.
		const bool near_top{round % 10 == 9};
		const Symbol offset{near_top ? Symbol{EPSILON - 11} : Symbol{0}};
		const Symbol max_symbol{!near_top && round % 7 == 6 ? Symbol{200} : Symbol{7}};
		const NftIntv nft{random_transducer(rng, 1 + rng() % 3, max_symbol, homomorphic, offset)};
		std::vector<std::shared_ptr<NfaIntv>> input{};
		for (size_t i{0}, count{1 + rng() % 2}; i < count; ++i) {
			input.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 3, max_symbol, offset)));
		}
		std::vector<std::shared_ptr<NfaIntv>> output{};
		for (size_t i{0}, count{1 + rng() % 3}; i < count; ++i) {
			output.push_back(std::make_shared<NfaIntv>(random_nfa(rng, 1 + rng() % 3, max_symbol, offset)));
		}
		const size_t noodles{check_transducer(nft, nft.to_nft(), input, output, round % 2 == 0, round % 4 != 1)};
		// Again: the projections now come from the cache of noodlification-intv.cc.
		CHECK(check_transducer(nft, nft.to_nft(), input, output, round % 2 == 0, round % 4 != 1) == noodles);
		num_of_noodles += noodles;
		num_of_nonempty += noodles > 0 ? 1 : 0;
	}
	CHECK(num_of_noodles > 150);
	CHECK(num_of_nonempty > 50);
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() with RepeatSymbol identity jumps") {
	// The identity on [a, f] as one jump, 'x' replaced by "yz" and 'd' deleted.
	NftIntv nft{NftIntv::with_levels(2, 1, {0}, {0})};
	nft.add_transition(0, Interval{'a', 'f'}, 0);
	const State x_middle{nft.add_state_with_level(1)};
	const State z_source{nft.add_state_with_level(0)};
	const State z_middle{nft.add_state_with_level(1)};
	nft.add_transition(0, Interval{'x'}, x_middle);
	nft.add_transition(x_middle, Interval{'y'}, z_source);
	nft.add_transition(z_source, EPSILON, z_middle);
	nft.add_transition(z_middle, Interval{'z'}, 0);
	const State d_middle{nft.add_state_with_level(1)};
	nft.add_transition(0, Interval{'d'}, d_middle);
	nft.add_transition(d_middle, EPSILON, 0);
	REQUIRE(nft.contains_jump_transitions());

	// The oracle: the jumps of the widened transducer unwound by mata::nft into per-symbol paths.
	const Nft expected_nft{nft.to_nft().unwind_jumps()};
	REQUIRE(!expected_nft.contains_jump_transitions());

	const auto shared = [](const NfaIntv& aut) { return std::make_shared<NfaIntv>(aut); };
	NfaIntv ends_with_x{2};
	ends_with_x.initial.insert(0);
	ends_with_x.final.insert(1);
	ends_with_x.delta.add(0, Interval{'a', 'z'}, 0);
	ends_with_x.delta.add(0, Interval{'x'}, 1);
	NfaIntv yz{3};
	yz.initial.insert(0);
	yz.final.insert(2);
	yz.delta.add(0, Interval{'y'}, 1);
	yz.delta.add(1, Interval{'z'}, 2);
	for (const bool reduce_intersection : {false, true}) {
		for (const bool homomorphic_heuristic : {false, true}) {
			CHECK(
				check_transducer(
					nft, expected_nft, {shared(sigma_star({'a', 'z'})), shared(ends_with_x)},
					{shared(sigma_star({'a', 'f'})), shared(yz), shared(sigma_star({'a', 'z'}))}, reduce_intersection,
					homomorphic_heuristic
				) > 0
			);
			CHECK(
				check_transducer(
					nft, expected_nft, {shared(sigma_star({'a', 'z'}))}, {shared(yz), shared(sigma_star({'d', 'z'}))},
					reduce_intersection, homomorphic_heuristic
				) > 0
			);
		}
	}

	// 100 seeds, every combination of the flags; jumps added to random transducers, also over EPSILON.
	std::mt19937 rng{1'205U};
	size_t num_of_noodles{0};
	for (size_t round{0}; round < 100; ++round) {
		NftIntv random{random_transducer(rng, 1 + rng() % 3, 7, round % 2 == 0)};
		for (size_t jump{0}, jumps{1 + rng() % 3}; jump < jumps; ++jump) {
			const State source{static_cast<State>(rng() % random.num_of_states())};
			if (random.levels[source] != 0) { continue; }
			random.add_transition(
				source, rng() % 7 == 0 ? Interval{EPSILON} : random_interval(rng, 7),
				static_cast<State>(rng() % (round % 2 == 0 ? 1 : random.num_of_states()))
			);
		}
		random.add_transition(0, random_interval(rng, 7), 0);
		std::vector<std::shared_ptr<NfaIntv>> input;
		input.push_back(shared(random_nfa(rng, 1 + rng() % 3, 7)));
		if (rng() % 2 == 0) { input.push_back(shared(random_nfa(rng, 1 + rng() % 3, 7))); }
		std::vector<std::shared_ptr<NfaIntv>> output{
			shared(random_nfa(rng, 1 + rng() % 3, 7)), shared(random_nfa(rng, 1 + rng() % 3, 7))
		};
		REQUIRE(random.contains_jump_transitions());
		num_of_noodles += check_transducer(
			random, random.to_nft().unwind_jumps(), input, output, round % 2 == 0, (round / 2) % 2 == 0
		);
	}
	CHECK(num_of_noodles > 50);
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() on interval replace transducers") {
	const std::array<Interval, 3> alphabet{Interval{'0', '9'}, Interval{'a', 'z'}, Interval{0x1'00, 0x2'FF}};
	const auto shared = [](const NfaIntv& aut) { return std::make_shared<NfaIntv>(aut); };
	NftIntv identity{replace::create_identity(alphabet)};
	NftIntv amp{replace::replace_reluctant_literal(Word{'&', 'a', 'm', 'p'}, Word{'&'}, alphabet)};
	NftIntv lt{replace::replace_reluctant_literal(Word{'l', 't'}, Word{'<'}, alphabet)};
	NftIntv single{
		replace::replace_reluctant_literal(Word{'a', 'b'}, Word{'x', 'y', 'z'}, alphabet, replace::ReplaceMode::Single)
	};
	REQUIRE(identity.contains_jump_transitions());
	REQUIRE(lt.contains_jump_transitions());
	NfaIntv contains_lt{3};
	contains_lt.initial.insert(0);
	contains_lt.final.insert(2);
	contains_lt.delta.add(0, Interval{'0', 'z'}, 0);
	contains_lt.delta.add(0, Interval{'l'}, 1);
	contains_lt.delta.add(1, Interval{'t'}, 2);
	contains_lt.delta.add(2, Interval{'0', 'z'}, 2);
	NfaIntv words{sigma_star({'a', 'z'})};
	NfaIntv digits{sigma_star({'0', '9'})};
	NfaIntv everything{sigma_star({0, 0x2'FF})};
	size_t num_of_noodles{0};
	for (const NftIntv* const nft : {&identity, &amp, &lt, &single}) {
		for (const bool reduce_intersection : {false, true}) {
			for (const bool homomorphic_heuristic : {false, true}) {
				num_of_noodles += check_transducer(
					*nft, nft->to_nft().unwind_jumps(), {shared(contains_lt), shared(digits)},
					{shared(everything), shared(words)}, reduce_intersection, homomorphic_heuristic
				);
				num_of_noodles += check_transducer(
					*nft, nft->to_nft().unwind_jumps(), {shared(words)}, {shared(words), shared(digits), shared(words)},
					reduce_intersection, homomorphic_heuristic
				);
			}
		}
	}
	CHECK(num_of_noodles > 20);
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() keeps wide identity jumps") {
	const Interval sigma{0, WIDE_MAX};
	const NftIntv identity{replace::create_identity(std::span{&sigma, 1})};
	REQUIRE(identity.contains_jump_transitions());
	NfaIntv starts_with_a{2};
	starts_with_a.initial.insert(0);
	starts_with_a.final.insert(1);
	starts_with_a.delta.add(0, Interval{'a'}, 1);
	starts_with_a.delta.add(1, sigma, 1);
	for (const bool reduce_intersection : {false, true}) {
		for (const bool homomorphic_heuristic : {false, true}) {
			const auto start{std::chrono::steady_clock::now()};
			const auto noodles{seg_nfaintv::noodlify_for_transducer(
				std::make_shared<NftIntv>(identity),
				{std::make_shared<NfaIntv>(sigma_star(sigma)), std::make_shared<NfaIntv>(sigma_star(sigma))},
				{std::make_shared<NfaIntv>(starts_with_a), std::make_shared<NfaIntv>(sigma_star(sigma))},
				reduce_intersection, homomorphic_heuristic
			)};
			CHECK(std::chrono::steady_clock::now() - start < std::chrono::milliseconds{50});
			// Input words u1 u2 = output words v1 v2 with v1 starting with 'a': the cut is in u1, at u1 = v1, or in u2.
			REQUIRE(!noodles.empty());
			CHECK(noodles.size() <= 4);
			for (const auto& noodle : noodles) {
				for (const auto& element : noodle) {
					CHECK(element.transducer->num_of_states() <= 6);
					CHECK(element.transducer->delta.num_of_transitions() <= 10);
					CHECK(num_of_transitions(*element.input_aut) <= 6);
					CHECK(num_of_transitions(*element.output_aut) <= 6);
					// The copy stays a jump: no symbol is enumerated and (x, y) with x != y is not accepted.
					CHECK(element.transducer->contains_jump_transitions());
					CHECK(!element.transducer->is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
				}
			}
		}
	}
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() does not enumerate wide ranges") {
	const Interval sigma{0, WIDE_MAX};
	// Every pair of words of equal length, without a jump.
	NftIntv nft{NftIntv::with_levels(2, 1, {0}, {0})};
	const State middle{nft.add_state_with_level(1)};
	nft.add_transition(0, sigma, middle);
	nft.add_transition(middle, sigma, 0);
	NfaIntv starts_with_a{2};
	starts_with_a.initial.insert(0);
	starts_with_a.final.insert(1);
	starts_with_a.delta.add(0, Interval{'a'}, 1);
	starts_with_a.delta.add(1, sigma, 1);

	const auto start{std::chrono::steady_clock::now()};
	const auto noodles{seg_nfaintv::noodlify_for_transducer(
		std::make_shared<NftIntv>(nft), {std::make_shared<NfaIntv>(sigma_star(sigma))},
		{std::make_shared<NfaIntv>(sigma_star(sigma)), std::make_shared<NfaIntv>(starts_with_a)}
	)};
	const auto elapsed{std::chrono::steady_clock::now() - start};
	CHECK(elapsed < std::chrono::milliseconds{50});

	REQUIRE(noodles.size() == 1);
	REQUIRE(noodles[0].size() == 2);
	for (const auto& element : noodles[0]) {
		CHECK(element.transducer->num_of_states() <= 4);
		CHECK(element.transducer->delta.num_of_transitions() <= 6);
		CHECK(num_of_transitions(*element.input_aut) <= 4);
		CHECK(num_of_transitions(*element.output_aut) <= 4);
		CHECK(element.input_index == 0);
	}
	CHECK(noodles[0][0].output_index == 0);
	CHECK(noodles[0][1].output_index == 1);
	CHECK(noodles[0][1].output_aut->is_in_lang(Word{'a', WIDE_MAX}));
	CHECK(!noodles[0][1].output_aut->is_in_lang(Word{WIDE_MAX}));
	CHECK(noodles[0][0].transducer->is_in_lang_by_levels({Word{WIDE_MAX}, Word{0}}));
}

TEST_CASE("seg_nfaintv::noodlify_for_transducer() on dumped transducers", "[.bench]") {
	const std::filesystem::path directory{"/tmp/intv-dump"};
	if (!std::filesystem::exists(directory)) { SKIP("No dumped transducers in " + directory.string()); }
	std::vector<std::filesystem::path> files{};
	for (const auto& entry : std::filesystem::directory_iterator{directory}) {
		if (entry.path().extension() == ".mata") { files.push_back(entry.path()); }
	}
	std::ranges::sort(files);
	using Clock = std::chrono::steady_clock;
	const auto ms = [](const Clock::duration duration) {
		return std::chrono::duration<double, std::milli>(duration).count();
	};
	double total_plain{0};
	double total_intv{0};
	for (const auto& file : files) {
		const Nft plain_nft{mata::nft::builder::parse_from_mata(file)};
		const NftIntv intv_nft{NftIntv::from_nft(plain_nft)};
		Nfa sigma{1, {0}, {0}};
		for (const Symbol symbol : plain_nft.delta.get_used_symbols()) {
			if (symbol < mata::nft::DONT_CARE) { sigma.delta.add(0, symbol, 0); }
		}
		const NfaIntv intv_sigma{NfaIntv::from_nfa(sigma)};
		const auto plain_input = [&](size_t count) {
			std::vector<std::shared_ptr<Nfa>> automata{};
			for (size_t i{0}; i < count; ++i) { automata.push_back(std::make_shared<Nfa>(sigma)); }
			return automata;
		};
		const auto intv_input = [&](size_t count) {
			std::vector<std::shared_ptr<NfaIntv>> automata{};
			for (size_t i{0}; i < count; ++i) { automata.push_back(std::make_shared<NfaIntv>(intv_sigma)); }
			return automata;
		};
		constexpr int repeats{2};
		size_t plain_noodles{0};
		size_t plain_transitions{0};
		auto start{Clock::now()};
		for (int repeat{0}; repeat < repeats; ++repeat) {
			const auto noodles{
				seg_nfa::noodlify_for_transducer(std::make_shared<Nft>(plain_nft), plain_input(1), plain_input(2))
			};
			plain_noodles = noodles.size();
			plain_transitions = 0;
			for (const auto& noodle : noodles) {
				for (const auto& element : noodle) {
					plain_transitions += element.transducer->delta.num_of_transitions();
				}
			}
		}
		const double plain_ms{ms(Clock::now() - start) / repeats};
		size_t intv_noodles{0};
		size_t intv_transitions{0};
		start = Clock::now();
		for (int repeat{0}; repeat < repeats; ++repeat) {
			const auto noodles{
				seg_nfaintv::noodlify_for_transducer(std::make_shared<NftIntv>(intv_nft), intv_input(1), intv_input(2))
			};
			intv_noodles = noodles.size();
			intv_transitions = 0;
			for (const auto& noodle : noodles) {
				for (const auto& element : noodle) {
					intv_transitions += element.transducer->delta.num_of_transitions();
				}
			}
		}
		const double intv_ms{ms(Clock::now() - start) / repeats};
		total_plain += plain_ms;
		total_intv += intv_ms;
		CHECK(plain_noodles == intv_noodles);
		std::cout << file.filename().string() << ": nft transitions " << plain_nft.delta.num_of_transitions() << " / "
				  << intv_nft.delta.num_of_transitions() << ", noodles " << plain_noodles << " / " << intv_noodles
				  << ", noodle transducer transitions " << plain_transitions << " / " << intv_transitions << ", time "
				  << plain_ms << " ms / " << intv_ms << " ms (plain / interval)\n";
	}
	std::cout << "total: " << total_plain << " ms / " << total_intv << " ms (plain / interval)\n";
}

TEST_CASE("seg_nfaintv::noodlify_for_equation() on a wide alphabet", "[.bench]") {
	using Clock = std::chrono::steady_clock;
	const Interval sigma{0, WIDE_MAX};
	NfaIntv with_a{3};
	with_a.initial.insert(0);
	with_a.final.insert(2);
	with_a.delta.add(0, sigma, 0);
	with_a.delta.add(0, Interval{'a'}, 2);
	with_a.delta.add(2, sigma, 2);
	const NfaIntv lhs{sigma_star(sigma)};

	auto start{Clock::now()};
	const auto expected{seg_nfa::noodlify_for_equation(
		{std::make_shared<Nfa>(lhs.to_nfa()), std::make_shared<Nfa>(lhs.to_nfa())},
		{std::make_shared<Nfa>(with_a.to_nfa())}, false, {{"reduce", "forward"}}
	)};
	const double plain_ms{std::chrono::duration<double, std::milli>(Clock::now() - start).count()};
	start = Clock::now();
	const auto actual{seg_nfaintv::noodlify_for_equation(
		{std::make_shared<NfaIntv>(lhs), std::make_shared<NfaIntv>(lhs)}, {std::make_shared<NfaIntv>(with_a)}, false,
		{{"reduce", "forward"}}
	)};
	const double intv_ms{std::chrono::duration<double, std::milli>(Clock::now() - start).count()};
	check_equation_noodles(actual, expected);
	size_t plain_transitions{0};
	size_t intv_transitions{0};
	for (const auto& noodle : expected) {
		for (const auto& segment : noodle) { plain_transitions += segment.first.to_nfa().delta.num_of_transitions(); }
	}
	for (const auto& noodle : actual) {
		for (const auto& segment : noodle) { intv_transitions += num_of_transitions(segment.first.to_nfa()); }
	}
	std::cout << "wide equation: noodles " << expected.size() << " / " << actual.size() << ", segment transitions "
			  << plain_transitions << " / " << intv_transitions << ", time " << plain_ms << " ms / " << intv_ms
			  << " ms (plain on the widened automata / interval)\n";
}
