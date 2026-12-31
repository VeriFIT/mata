/** @file
 * @brief Tests of the member operations of interval NFAs against the ones of @c mata::nfa::Nfa.
 */

#include "mata/alphabet.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nfaintv/plumbing.hh"

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <algorithm>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <limits>
#include <memory>
#include <random>
#include <set>
#include <sstream>
#include <stdexcept>
#include <vector>

using namespace mata::nfaintv;
using mata::nfa::Nfa;
using mata::utils::OrdVector;

namespace {

constexpr Symbol ALPHABET_SIZE{4};
constexpr unsigned NUM_OF_RANDOM{40};

/// A random automaton over the symbols @p first, ..., @p first + ALPHABET_SIZE - 1, optionally with epsilons.
NfaIntv random_aut(std::mt19937& rng, const size_t num_of_states, const bool with_epsilon, const Symbol first = 0) {
	NfaIntv aut{num_of_states};
	std::uniform_int_distribution<State> state_dist(0, static_cast<State>(num_of_states - 1));
	std::bernoulli_distribution transition(0.35);
	std::bernoulli_distribution rare(0.2);
	for (State source{0}; source < num_of_states; ++source) {
		for (Symbol symbol{first}; symbol < first + ALPHABET_SIZE; ++symbol) {
			if (transition(rng)) { aut.add_transition(source, symbol, state_dist(rng)); }
			if (rare(rng)) { aut.add_transition(source, symbol, state_dist(rng)); }
		}
		if (with_epsilon && rare(rng)) { aut.add_transition(source, EPSILON, state_dist(rng)); }
		if (transition(rng)) { aut.final.insert(source); }
	}
	aut.initial.insert(0);
	if (rare(rng)) { aut.initial.insert(state_dist(rng)); }
	return aut;
}

/// An automaton with intervals of thousands of symbols, still small enough to expand.
NfaIntv wide_aut() {
	NfaIntv aut{3};
	aut.initial.insert(0);
	aut.final.insert(2);
	aut.add_transition(0, Interval{10, 2'000}, 1);
	aut.add_transition(0, Interval{1'500, 2'999}, 2);
	aut.add_transition(1, Interval{0, 99}, 1);
	aut.add_transition(1, Interval{100, 2'999}, 2);
	aut.add_transition(2, Interval{2'000}, 0);
	return aut;
}

/// The wide automaton with epsilon transitions.
NfaIntv wide_eps_aut() {
	NfaIntv aut{wide_aut()};
	aut.add_transition(0, EPSILON, 2);
	aut.add_transition(2, EPSILON, 1);
	return aut;
}

/// The test automata: random ones over a small alphabet, the wide ones, and the empty one.
std::vector<NfaIntv> test_automata(const bool with_epsilon, const unsigned seed = 7) {
	std::mt19937 rng{seed};
	std::vector<NfaIntv> automata;
	for (unsigned i{0}; i < NUM_OF_RANDOM; ++i) { automata.push_back(random_aut(rng, 2 + i % 5, with_epsilon)); }
	automata.push_back(wide_aut());
	if (with_epsilon) { automata.push_back(wide_eps_aut()); }
	automata.emplace_back();
	return automata;
}

bool identical(const NfaIntv& aut, const Nfa& nfa) { return aut.is_identical(NfaIntv::from_nfa(nfa)); }

std::string read_and_remove(const std::filesystem::path& path) {
	std::ifstream input{path};
	std::stringstream contents;
	contents << input.rdbuf();
	input.close();
	std::filesystem::remove(path);
	return contents.str();
}

/// The used symbols of an interval automaton with small intervals.
Symbol max_symbol(const NfaIntv& aut) {
	Symbol result{0};
	for (const Interval interval : aut.get_used_intervals()) {
		if (!interval.is_epsilon()) { result = std::max(result, interval.hi); }
	}
	return result;
}

std::vector<Word> words_up_to(const size_t max_length, const Symbol alphabet_size) {
	std::vector<Word> words{Word{}};
	for (size_t begin{0}, length{0}; length < max_length; ++length) {
		const size_t end{words.size()};
		for (size_t i{begin}; i < end; ++i) {
			for (Symbol symbol{0}; symbol < alphabet_size; ++symbol) {
				Word word{words[i]};
				word.push_back(symbol);
				words.push_back(word);
			}
		}
		begin = end;
	}
	return words;
}

/// The words of symbols a set of words of intervals stands for.
std::set<Word> expand(const std::set<std::vector<Interval>>& interval_words) {
	std::set<Word> result;
	for (const std::vector<Interval>& interval_word : interval_words) {
		std::vector<Word> words{Word{}};
		for (const Interval interval : interval_word) {
			std::vector<Word> extended;
			for (const Word& word : words) {
				for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
					Word longer{word};
					longer.push_back(static_cast<Symbol>(symbol));
					extended.push_back(longer);
				}
			}
			words = std::move(extended);
		}
		result.insert(words.begin(), words.end());
	}
	return result;
}

} // namespace

TEST_CASE("mata::nfaintv::NfaIntv constructors") {
	const NfaIntv by_states{3, {0}, {2}};
	CHECK(by_states.num_of_states() == 3);
	CHECK(by_states.initial[0]);
	CHECK(by_states.final[2]);
	Delta delta;
	delta.add(0, Interval{'a', 'c'}, 1);
	const NfaIntv by_delta{delta, {0}, {1}};
	CHECK(by_delta.num_of_states() == 2);
	CHECK(by_delta.is_in_lang(Word{'b'}));
	CHECK_FALSE(by_delta.is_in_lang(Word{'d'}));
}

TEST_CASE("mata::nfaintv::NfaIntv::insert_word") {
	NfaIntv aut{2, {0}, {1}};
	Nfa nfa{2, {0}, {1}};
	CHECK(aut.insert_word(0, {'a', 'b', 'c'}, 1) == nfa.insert_word(0, {'a', 'b', 'c'}, 1));
	CHECK(aut.insert_word(0, {'d'}, 1) == nfa.insert_word(0, {'d'}, 1));
	CHECK(aut.insert_word(1, {'x', 'y'}) == nfa.insert_word(1, {'x', 'y'}));
	CHECK(identical(aut, nfa));
	CHECK(aut.is_in_lang(Word{'a', 'b', 'c'}));
}

TEST_CASE("mata::nfaintv::NfaIntv unify_initial, unify_final and swap_final_nonfinal") {
	for (NfaIntv aut : test_automata(true)) {
		aut.initial.insert(static_cast<State>(aut.num_of_states() / 2));
		for (const bool force : {false, true}) {
			Nfa nfa{aut.to_nfa()};
			CHECK(identical(NfaIntv{aut}.unify_initial(force), nfa.unify_initial(force)));
			nfa = aut.to_nfa();
			CHECK(identical(NfaIntv{aut}.unify_final(force), nfa.unify_final(force)));
			NfaIntv lvalue{aut};
			lvalue.unify_initial(force).unify_final(force);
			CHECK(identical(lvalue, aut.to_nfa().unify_initial(force).unify_final(force)));
		}
		CHECK(identical(NfaIntv{aut}.swap_final_nonfinal(), aut.to_nfa().swap_final_nonfinal()));
	}
}

TEST_CASE("mata::nfaintv::NfaIntv::decode_utf8") {
	NfaIntv aut{4, {0}, {3}};
	aut.add_transition(0, Interval{'A', 'C'}, 1);
	aut.add_transition(1, Symbol{0xC3}, 2);
	aut.add_transition(2, Interval{0xA0, 0xA9}, 3); // 'à' to 'é'.
	aut.add_transition(1, EPSILON, 3);
	aut.add_transition(0, Interval{0xE2}, 2); // An invalid sequence.
	const NfaIntv decoded{aut.decode_utf8()};
	CHECK(identical(decoded, aut.to_nfa().decode_utf8()));
	CHECK(decoded.is_in_lang(Word{'B', 0xE9}));
	CHECK_FALSE(decoded.is_in_lang(Word{'B', 0xEA}));

	aut.add_transition(3, Interval{'a', 0x1'00}, 3);
	CHECK_THROWS_AS(aut.decode_utf8(), std::invalid_argument);
}

TEST_CASE("mata::nfaintv::NfaIntv::mk_epsilon_closure and post") {
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		mata::PostWorkspace workspace{};
		const Symbol top{std::min<Symbol>(max_symbol(aut) + 2, 30)};
		for (State state{0}; state < aut.num_of_states(); ++state) {
			const StateSet states{state, 0};
			CHECK(aut.mk_epsilon_closure(states) == nfa.mk_epsilon_closure(states));
			const std::vector<Symbol> epsilons{EPSILON, 1};
			CHECK(aut.mk_epsilon_closure(states, epsilons, workspace) == nfa.mk_epsilon_closure(states, epsilons));
			for (Symbol symbol{0}; symbol <= top; ++symbol) {
				for (const auto opt :
					 {mata::EpsilonClosureOpt::None, mata::EpsilonClosureOpt::Before, mata::EpsilonClosureOpt::After,
					  mata::EpsilonClosureOpt::BeforeAndAfter}) {
					CHECK(aut.post(states, symbol, opt) == nfa.post(states, symbol, opt));
					CHECK(aut.post(states, symbol, opt, workspace) == nfa.post(states, symbol, opt));
					CHECK(aut.post(state, symbol, opt) == nfa.post(state, symbol, opt));
				}
				CHECK(aut.post(state, symbol) == nfa.post(state, symbol));
			}
			for (const auto opt : {mata::EpsilonClosureOpt::None, mata::EpsilonClosureOpt::BeforeAndAfter}) {
				CHECK(aut.post(states, EPSILON, opt) == nfa.post(states, EPSILON, opt));
			}
		}
	}
	// A symbol inside a wide interval, without expanding it.
	NfaIntv aut{2};
	aut.add_transition(0, Interval{0, EPSILON - 1}, 1);
	CHECK(aut.post(0, 4'000'000'000U) == Targets{1});
	CHECK(aut.post(StateSet{0}, 7, mata::EpsilonClosureOpt::BeforeAndAfter) == StateSet{1});
	CHECK(aut.post(1, 7).empty());
}

TEST_CASE("mata::nfaintv::NfaIntv::get_shortest_accepting_run_from_state") {
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		const std::vector<State> distances{aut.distances_to_final()};
		REQUIRE(distances == nfa.distances_to_final());
		for (State state{0}; state < aut.num_of_states(); ++state) {
			if (distances[state] == std::numeric_limits<State>::max()) { continue; }
			const Run run{aut.get_shortest_accepting_run_from_state(state, distances)};
			const Run expected{nfa.get_shortest_accepting_run_from_state(state, distances)};
			CHECK(run.word == expected.word);
			CHECK(run.path == expected.path);
		}
	}
}

TEST_CASE("mata::nfaintv::NfaIntv::remove_epsilon") {
	for (const NfaIntv& aut : test_automata(true)) {
		NfaIntv removed{aut};
		removed.remove_epsilon();
		Nfa nfa{aut.to_nfa()};
		nfa.remove_epsilon();
		CHECK(identical(removed, nfa));

		// An ordinary symbol inside an interval as the epsilon.
		removed = aut;
		removed.remove_epsilon(1);
		nfa = aut.to_nfa();
		nfa.remove_epsilon(1);
		CHECK(identical(removed, nfa));
	}
}

TEST_CASE("mata::nfaintv::NfaIntv::remove_epsilon with symbols without targets") {
	Nfa nfa{4};
	nfa.initial.insert(0);
	nfa.final.insert(1);
	nfa.delta.add(0, EPSILON, 1);
	nfa.delta.add(1, 5, 1);
	nfa.delta.mutable_state_post(0).insert(mata::nfa::SymbolPost{3});
	nfa.delta.mutable_state_post(2).insert(mata::nfa::SymbolPost{3});

	NfaIntv aut{NfaIntv::from_nfa(nfa)};
	CHECK(aut.num_of_states() == 4);
	CHECK(aut.delta[0].check_invariants());
	CHECK(aut.delta[2].empty());

	aut.remove_epsilon();
	CHECK(aut.num_of_states() == 2);
	CHECK(aut.delta[0].check_invariants());
	CHECK(aut.is_in_lang(Word{5, 5}));
	CHECK(!aut.is_in_lang(Word{3}));
}

TEST_CASE("mata::nfaintv::NfaIntv::concatenate and unite_nondet_with") {
	const std::vector<NfaIntv> automata{test_automata(true)};
	for (size_t i{0}; i + 1 < automata.size(); ++i) {
		const NfaIntv& lhs{automata[i]};
		const NfaIntv& rhs{automata[automata.size() - 1 - i]};
		CHECK(identical(NfaIntv{lhs}.concatenate(rhs), lhs.to_nfa().concatenate(rhs.to_nfa())));
		NfaIntv consumed{rhs};
		NfaIntv result{lhs};
		result.concatenate(std::move(consumed));
		CHECK(identical(result, lhs.to_nfa().concatenate(rhs.to_nfa())));
		CHECK(consumed.num_of_states() == 0);

		CHECK(identical(NfaIntv{lhs}.unite_nondet_with(rhs), lhs.to_nfa().unite_nondet_with(rhs.to_nfa())));
		consumed = rhs;
		result = lhs;
		result.unite_nondet_with(std::move(consumed));
		CHECK(identical(result, lhs.to_nfa().unite_nondet_with(rhs.to_nfa())));
		CHECK(consumed.num_of_states() == 0);
	}
	NfaIntv self{wide_aut()};
	self.concatenate(self);
	CHECK(identical(self, wide_aut().to_nfa().concatenate(wide_aut().to_nfa())));
	self = wide_aut();
	self.unite_nondet_with(self);
	CHECK(self.is_identical(wide_aut()));
}

TEST_CASE("mata::nfaintv::NfaIntv::get_one_letter_aut") {
	for (const NfaIntv& aut : test_automata(true)) {
		CHECK(identical(aut.get_one_letter_aut(), aut.to_nfa().get_one_letter_aut()));
		NfaIntv result;
		aut.get_one_letter_aut(result);
		CHECK(identical(result, aut.to_nfa().get_one_letter_aut()));

		const NfaIntv digraph{aut.get_one_letter_aut(Interval{5, 100'000})};
		for (State state{0}; state < aut.num_of_states(); ++state) {
			const auto entries{digraph.delta[state].entries()};
			if (aut.delta[state].empty()) {
				CHECK(entries.empty());
				continue;
			}
			REQUIRE(entries.size() == 1);
			CHECK(entries[0].interval() == Interval{5, 100'000});
			const std::vector<State> targets{entries[0].targets.begin(), entries[0].targets.end()};
			CHECK(StateSet{targets} == aut.to_nfa().delta.get_successors(state));
		}
	}
}

TEST_CASE("mata::nfaintv::NfaIntv::print_to_dot") {
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		CHECK(aut.print_to_dot(false, true) == nfa.print_to_dot(false, true));
		CHECK(aut.print_to_dot(true, true, 5) == nfa.print_to_dot(true, true, 5));
		CHECK(aut.print_to_dot(false, true, 0) == nfa.print_to_dot(false, true, 0));
		std::stringstream stream;
		aut.print_to_dot(stream, true, true);
		CHECK(stream.str() == nfa.print_to_dot(true, true));
	}

	// Without use_intervals, single symbols print as mata::nfa::Nfa prints them.
	NfaIntv singles{3, {0}, {2}};
	singles.add_transition(0, Symbol{'a'}, 1);
	singles.add_transition(0, Symbol{'c'}, 1);
	singles.add_transition(0, EPSILON, 2);
	singles.add_transition(1, Symbol{'"'}, 2);
	CHECK(singles.print_to_dot() == singles.to_nfa().print_to_dot());
	CHECK(singles.print_to_dot(true) == singles.to_nfa().print_to_dot(true));

	NfaIntv wide{2, {0}, {1}};
	wide.add_transition(0, Interval{0, EPSILON - 1}, 1);
	wide.add_transition(0, Interval{EPSILON}, 1);
	CHECK_THAT(wide.print_to_dot(), Catch::Matchers::ContainsSubstring("[0-4294967294],<eps>"));

	const std::filesystem::path path{"./temp-test-nfaintv-print_to_dot.dot"};
	wide.print_to_dot(path.string(), false, true);
	CHECK(read_and_remove(path) == wide.print_to_dot(false, true));
}

TEST_CASE("mata::nfaintv::NfaIntv::print_to_regex") {
	std::mt19937 rng{11};
	for (unsigned i{0}; i < NUM_OF_RANDOM; ++i) {
		const NfaIntv aut{random_aut(rng, 2 + i % 4, i % 2 == 0, 'a')};
		const Nfa expected{mata::nfa::remove_epsilon(aut.to_nfa())};
		for (const auto mode : {mata::nfa::RegexPrintMode::Fast, mata::nfa::RegexPrintMode::Readable}) {
			const std::string regex{aut.print_to_regex(mode)};
			CHECK(mata::nfa::are_equivalent(mata::nfa::builder::create_from_regex(regex), expected));
		}
	}

	NfaIntv aut{2, {0}, {1}};
	aut.add_transition(0, Interval{'a', 'z'}, 1);
	CHECK(aut.print_to_regex() == "[a-z]");
	aut.add_transition(1, Interval{'0', '1'}, 1);
	aut.add_transition(1, Interval{0x80, 0xFF}, 1);
	// Two states leave one elimination order, so the classes of mata::nfa::Nfa come out as the intervals.
	CHECK(aut.print_to_regex() == aut.to_nfa().print_to_regex());
	CHECK_THAT(aut.print_to_regex(), Catch::Matchers::ContainsSubstring("[01\\x80-\\xFF]"));
	std::stringstream stream;
	aut.print_to_regex(stream);
	CHECK(stream.str() == aut.print_to_regex());
	const std::filesystem::path path{"./temp-test-nfaintv-print_to_regex.re2"};
	aut.print_to_regex(path.string());
	CHECK(read_and_remove(path) == aut.print_to_regex());
	CHECK(mata::nfa::are_equivalent(mata::nfa::builder::create_from_regex(aut.print_to_regex()), aut.to_nfa()));

	NfaIntv wide{2, {0}, {1}};
	wide.add_transition(0, Interval{0x1'00, 0x20'00}, 1);
	CHECK(wide.print_to_regex() == "[\\x{100}-\\x{2000}]");
	CHECK(NfaIntv{}.print_to_regex() == Nfa{}.print_to_regex());
	wide.add_transition(0, Interval{0xD0'00, 0xE0'00}, 1);
	CHECK_THROWS_AS(wide.print_to_regex(), std::invalid_argument);
	NfaIntv too_large{2, {0}, {1}};
	too_large.add_transition(0, Interval{0x11'00'00}, 1);
	CHECK_THROWS_AS(too_large.print_to_regex(), std::invalid_argument);
}

TEST_CASE("mata::nfaintv::NfaIntv::is_lang_empty and get_word_for_path") {
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		CHECK(aut.is_lang_empty() == nfa.is_lang_empty());
		Run cex{};
		Run expected{};
		REQUIRE(aut.is_lang_empty(&cex) == nfa.is_lang_empty(&expected));
		if (!nfa.is_lang_empty()) {
			CHECK(cex.path == expected.path);
			CHECK(cex.word == expected.word);
			CHECK(aut.get_word_for_path(cex).first.word == nfa.get_word_for_path(cex).first.word);
			CHECK(aut.get_word_for_path(cex).second);
		}
	}
	const NfaIntv wide{wide_aut()};
	CHECK_FALSE(wide.get_word_for_path(Run{.word = {}, .path = {0, 0}}).second);
	CHECK(wide.get_word_for_path(Run{.word = {}, .path = {0, 1, 1, 2}}).first.word == Word{10, 0, 100});
}

TEST_CASE("mata::nfaintv::NfaIntv::is_deterministic and is_minimal") {
	for (const NfaIntv& aut : test_automata(false)) {
		const Nfa nfa{aut.to_nfa()};
		CHECK(aut.is_deterministic() == nfa.is_deterministic());
		CHECK(aut.is_minimal() == nfa.is_minimal());
		const Nfa minimal{mata::nfa::minimize(nfa)};
		CHECK(NfaIntv::from_nfa(minimal).is_minimal() == minimal.is_minimal());
		const Nfa deterministic{mata::nfa::determinize(nfa)};
		CHECK(NfaIntv::from_nfa(deterministic).is_deterministic());
		CHECK(NfaIntv::from_nfa(deterministic).is_minimal() == deterministic.is_minimal());
	}
}

TEST_CASE("mata::nfaintv::NfaIntv::is_complete, make_complete and complement_deterministic") {
	const std::vector<Interval> alphabet{Interval{0, ALPHABET_SIZE - 1}};
	const OrdVector<Symbol> symbols{0, 1, 2, 3};
	for (const NfaIntv& aut : test_automata(false)) {
		if (max_symbol(aut) >= ALPHABET_SIZE) { continue; }
		const Nfa nfa{aut.to_nfa()};
		CHECK(aut.is_complete(alphabet) == nfa.is_complete(symbols));
		CHECK(aut.is_complete() == nfa.is_complete());

		NfaIntv completed{aut};
		Nfa nfa_completed{nfa};
		CHECK(completed.make_complete(alphabet) == nfa_completed.make_complete(symbols));
		CHECK(identical(completed, nfa_completed));
		CHECK(completed.is_complete(alphabet));
		completed = aut;
		nfa_completed = nfa;
		CHECK(completed.make_complete({}, 0) == nfa_completed.make_complete(nullptr, 0));
		CHECK(identical(completed, nfa_completed));

		const Nfa deterministic{mata::nfa::determinize(nfa)};
		NfaIntv complemented{NfaIntv::from_nfa(deterministic)};
		complemented.complement_deterministic(alphabet);
		CHECK(identical(complemented, Nfa{deterministic}.complement_deterministic(symbols)));
		CHECK(identical(
			NfaIntv::from_nfa(deterministic).complement_deterministic(alphabet, 0),
			Nfa{deterministic}.complement_deterministic(symbols, 0)
		));
	}

	NfaIntv outside{1, {0}, {0}};
	outside.add_transition(0, Symbol{7}, 0);
	CHECK_THROWS_AS(outside.is_complete(alphabet), std::runtime_error);

	// Completing over the whole symbol space fills the gaps around a wide interval.
	NfaIntv wide{1, {0}, {0}};
	wide.add_transition(0, Interval{5, 10}, 0);
	const std::vector<Interval> everything{Interval{0, EPSILON - 1}};
	CHECK_FALSE(wide.is_complete(everything));
	CHECK(wide.make_complete(everything));
	REQUIRE(wide.delta[0].size() == 3);
	CHECK(wide.delta[0].entries()[0].interval() == Interval{0, 4});
	CHECK(wide.delta[0].entries()[0].targets == Targets{1});
	CHECK(wide.delta[0].entries()[2].interval() == Interval{11, EPSILON - 1});
	REQUIRE(wide.delta[1].size() == 1);
	CHECK(wide.delta[1].entries()[0].interval() == Interval{0, EPSILON - 1});
	CHECK(wide.is_complete(everything));
	CHECK_FALSE(wide.make_complete(everything));

	NfaIntv complement{1, {0}, {0}};
	complement.add_transition(0, Interval{5, 10}, 0);
	complement.complement_deterministic(everything);
	CHECK(complement.is_in_lang(Word{4'000'000'000U}));
	CHECK_FALSE(complement.is_in_lang(Word{5, 10}));
	CHECK(complement.is_in_lang(Word{5, 11}));
}

TEST_CASE("mata::nfaintv::NfaIntv::is_flat") {
	for (const NfaIntv& aut : test_automata(true)) { CHECK(aut.is_flat() == aut.to_nfa().is_flat()); }
	NfaIntv loop{1, {0}, {0}};
	loop.add_transition(0, Symbol{3}, 0);
	CHECK(loop.is_flat());
	loop.add_transition(0, Symbol{4}, 0);
	CHECK_FALSE(loop.is_flat()); // One interval [3, 4], two transitions of mata::nfa::Nfa.
}

TEST_CASE("mata::nfaintv::NfaIntv::get_used_intervals") {
	for (const NfaIntv& aut : test_automata(true)) {
		std::vector<Symbol> symbols;
		for (const Interval interval : aut.get_used_intervals()) {
			for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
				symbols.push_back(static_cast<Symbol>(symbol));
			}
		}
		CHECK(OrdVector<Symbol>{symbols} == aut.to_nfa().delta.get_used_symbols());
	}
	NfaIntv aut{2};
	aut.add_transition(0, Interval{5, EPSILON - 1}, 1);
	aut.add_transition(1, Interval{0, 7}, 1);
	aut.add_transition(1, EPSILON, 0);
	CHECK(aut.get_used_intervals() == std::vector<Interval>{{0, EPSILON - 1}, Interval{EPSILON}});
}

TEST_CASE("mata::nfaintv::NfaIntv::is_universal and get_word_from_complement") {
	const std::vector<Interval> alphabet{Interval{0, ALPHABET_SIZE - 1}};
	const mata::EnumAlphabet symbols{OrdVector<Symbol>{0, 1, 2, 3}};
	std::vector<NfaIntv> automata{test_automata(false)};
	NfaIntv universal{2, {0}, {0, 1}};
	universal.add_transition(0, Interval{0, 1}, 1);
	universal.add_transition(0, Interval{2, 3}, 0);
	universal.add_transition(1, Interval{0, 3}, 0);
	automata.push_back(universal);
	for (const NfaIntv& aut : automata) {
		if (max_symbol(aut) >= ALPHABET_SIZE) { continue; }
		const Nfa nfa{aut.to_nfa()};
		for (const char* const algorithm : {"antichains", "naive"}) {
			const mata::ParameterMap params{{"algorithm", algorithm}};
			const bool expected{nfa.is_universal(symbols, params)};
			CHECK(aut.is_universal(alphabet, params) == expected);
			Run cex{};
			CHECK(aut.is_universal(alphabet, &cex, params) == expected);
			if (!expected) {
				CHECK_FALSE(aut.is_in_lang(cex.word));
				CHECK(std::ranges::all_of(cex.word, [](const Symbol symbol) { return symbol < ALPHABET_SIZE; }));
			}
		}
		CHECK(aut.is_universal({}) == nfa.is_universal(mata::EnumAlphabet{nfa.delta.get_used_symbols()}));

		const std::optional<Word> word{aut.get_word_from_complement(alphabet)};
		CHECK(word.has_value() == nfa.get_word_from_complement(&symbols).has_value());
		if (word.has_value()) {
			CHECK_FALSE(aut.is_in_lang(*word));
			CHECK(std::ranges::all_of(*word, [](const Symbol symbol) { return symbol < ALPHABET_SIZE; }));
		}
		CHECK(aut.get_word_from_complement().has_value() == nfa.get_word_from_complement().has_value());
	}

	NfaIntv everything{1, {0}, {0}};
	everything.add_transition(0, Interval{0, EPSILON - 1}, 0);
	CHECK(everything.is_universal({}));
	CHECK_FALSE(everything.get_word_from_complement().has_value());
	NfaIntv gap{1, {0}, {0}};
	gap.add_transition(0, Interval{5, 10}, 0);
	const std::vector<Interval> whole{Interval{0, EPSILON - 1}};
	Run cex{};
	CHECK_FALSE(gap.is_universal(whole, &cex));
	CHECK_FALSE(gap.is_in_lang(cex.word));
	CHECK(gap.get_word_from_complement(whole) == Word{0});
}

TEST_CASE("mata::nfaintv::NfaIntv word membership") {
	const std::vector<Word> words{words_up_to(3, ALPHABET_SIZE + 1)};
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		for (const Word& word : words) {
			for (const bool use_epsilon : {false, true}) {
				CHECK(aut.is_in_lang(word, use_epsilon) == nfa.is_in_lang(word, use_epsilon));
				CHECK(aut.is_in_lang_prefix(word, use_epsilon) == nfa.is_in_lang_prefix(word, use_epsilon));
				CHECK(aut.read_word(word, use_epsilon) == nfa.read_word(word, use_epsilon));
				const Run run{.word = word, .path = {}};
				CHECK(aut.is_in_lang(run, use_epsilon, true) == nfa.is_in_lang(run, use_epsilon, true));
				CHECK(aut.read_word(run, use_epsilon) == nfa.read_word(run, use_epsilon));
				CHECK(aut.is_in_lang_prefix(run, use_epsilon) == nfa.is_in_lang_prefix(run, use_epsilon));
			}
		}
		if (aut.delta.num_of_states() == 0) { continue; }
		const Nfa deterministic{mata::nfa::determinize(mata::nfa::remove_epsilon(nfa))};
		const NfaIntv det_aut{NfaIntv::from_nfa(deterministic)};
		for (const Word& word : words) {
			CHECK(det_aut.read_word_det(word) == deterministic.read_word_det(word));
			CHECK(det_aut.read_word_det(Run{.word = word, .path = {}}) == deterministic.read_word_det(word));
		}
	}
	const NfaIntv wide{wide_eps_aut()};
	CHECK(wide.is_in_lang(Word{1'999, 50, 2'999}));
	CHECK_FALSE(wide.is_in_lang(Word{1'999, 3'000}));
	CHECK(wide.is_in_lang(Word{}, true));
	CHECK_FALSE(wide.is_in_lang(Word{}));
}

TEST_CASE("mata::nfaintv::NfaIntv::get_words and get_words_lazy") {
	for (const NfaIntv& aut : test_automata(true)) {
		if (max_symbol(aut) >= ALPHABET_SIZE) { continue; }
		const std::set<std::vector<Interval>> interval_words{aut.get_words(3)};
		CHECK(expand(interval_words) == aut.to_nfa().get_words(3));
#if MATA_HAS_GENERATOR_SUPPORT
		std::set<std::vector<Interval>> lazy;
		for (std::vector<Interval> word : aut.get_words_lazy(3)) { lazy.insert(std::move(word)); }
		CHECK(lazy == interval_words);
		std::unique_ptr<mata::utils::LazyGenerator<std::vector<Interval>>> lazy_ptr{
			plumbing::get_words_lazy_ptr(aut, 3)
		};
		std::set<std::vector<Interval>> lazy_from_ptr;
		while (!lazy_ptr->done()) { lazy_from_ptr.insert(lazy_ptr->next()); }
		CHECK(lazy_from_ptr == interval_words);
#endif
	}
	// Words of intervals stand for millions of words of symbols.
	const std::set<std::vector<Interval>> words{wide_aut().get_words(2)};
	CHECK(words.contains({Interval{1'500, 1'999}}));
	CHECK(words.contains({Interval{10, 99}, Interval{100, 1'499}}));
	// [1500-1999], [2000] and [2001-2999] of length 1; 16 of length 2.
	CHECK(words.size() == 19);
}

#if MATA_HAS_GENERATOR_SUPPORT
TEST_CASE("mata::nfaintv::NfaIntv::get_words_lazy after the automaton is gone") {
	const auto get_automaton{[] {
		NfaIntv aut{2, {0}, {1}};
		aut.add_transition(0, Interval{'a', 'c'}, 1);
		aut.add_transition(1, Interval{'x', 'z'}, 1);
		return aut;
	}};
	std::vector<std::vector<Interval>> words{};

	SECTION("Temporary automaton") {
		// A loop over the call itself would keep the automaton.
		auto generator{get_automaton().get_words_lazy(3)};
		for (const std::vector<Interval>& word : generator) { words.push_back(word); }
	}

	SECTION("Automaton cleared before the first word") {
		NfaIntv aut{get_automaton()};
		auto generator{aut.get_words_lazy(3)};
		aut.clear();
		for (const std::vector<Interval>& word : generator) { words.push_back(word); }
	}

	const Interval first{'a', 'c'};
	const Interval later{'x', 'z'};
	CHECK(words == std::vector<std::vector<Interval>>{{first}, {first, later}, {first, later, later}});
}
#endif // MATA_HAS_GENERATOR_SUPPORT

TEST_CASE("mata::nfaintv::NfaIntv::get_word and get_shortest_word") {
	for (const NfaIntv& aut : test_automata(true)) {
		const Nfa nfa{aut.to_nfa()};
		for (const std::optional<Symbol> first_epsilon :
			 {std::optional<Symbol>{EPSILON}, std::optional<Symbol>{2}, std::optional<Symbol>{0},
			  std::optional<Symbol>{}}) {
			CHECK(aut.get_word(first_epsilon) == nfa.get_word(first_epsilon));
			CHECK(aut.get_shortest_word(first_epsilon) == nfa.get_shortest_word(first_epsilon));
		}
		CHECK(aut.get_word() == nfa.get_word());
		CHECK(aut.get_shortest_word() == nfa.get_shortest_word());
	}
	CHECK(wide_aut().get_shortest_word() == Word{1'500});
	CHECK(wide_eps_aut().get_shortest_word() == Word{});
}
