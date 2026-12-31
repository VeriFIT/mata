/** @file
 * @brief Tests of the builders of interval NFAs and of their `.mata` reader and writer.
 */

#include "mata/nfa/builder.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/builder.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"
#include "mata/parser/re2parser.hh"

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <algorithm>
#include <memory>
#include <random>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using mata::nfa::Nfa;

namespace {

constexpr Symbol MAX_SYMBOL{EPSILON - 1};

/// Names every state of @p aut as the printer does, so that reading the printed automaton keeps its numbering.
builder::NameStateMap printed_names(const NfaIntv& aut, const std::string& prefix = "q") {
	builder::NameStateMap names;
	for (State state{0}; state < aut.num_of_states(); ++state) { names.emplace(prefix + std::to_string(state), state); }
	return names;
}

/// A random automaton over the symbols up to 46, with epsilon transitions, and with @p wide also intervals up to
///  the last symbol.
NfaIntv random_aut(std::mt19937& rng, const bool wide) {
	const State num_of_states{std::uniform_int_distribution<State>{1, 6}(rng)};
	NfaIntv aut{num_of_states};
	std::uniform_int_distribution<State> state_dist{0, num_of_states - 1};
	std::uniform_int_distribution<Symbol> lo_dist{0, 40};
	std::uniform_int_distribution<Symbol> length_dist{0, 6};
	std::uniform_int_distribution<int> kind_dist{0, 9};
	aut.initial.insert(state_dist(rng));
	aut.final.insert(state_dist(rng));
	const int num_of_transitions{std::uniform_int_distribution<int>{0, 12}(rng)};
	for (int i{0}; i < num_of_transitions; ++i) {
		const State source{state_dist(rng)};
		const State target{state_dist(rng)};
		const int kind{kind_dist(rng)};
		if (kind == 0) {
			aut.add_transition(source, Interval{EPSILON}, target);
		} else if (wide && kind == 1) {
			aut.add_transition(source, Interval{lo_dist(rng), MAX_SYMBOL}, target);
		} else {
			const Symbol lo{lo_dist(rng)};
			aut.add_transition(source, Interval{lo, lo + length_dist(rng)}, target);
		}
	}
	return aut;
}

/// A section with the single transition `q0 label q1`.
std::string single_transition(const std::string& label) {
	return "@NFA-intervals\n%Initial q0\n%Final q1\nq0 " + label + " q1\n";
}

/// The transitions `q0 -interval-> q1` for each of @p intervals.
std::vector<IntervalTransition> transitions_of(const std::vector<Interval>& intervals) {
	std::vector<IntervalTransition> result;
	for (const Interval interval : intervals) { result.push_back({0, interval, 1}); }
	return result;
}

} // namespace

TEST_CASE("mata::nfaintv::print_to_mata and builder::parse_from_mata round trip") {
	SECTION("hand-written, with wide intervals, epsilon and characters to escape") {
		NfaIntv aut{4};
		aut.initial.insert(2);
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.add_transition(0, Interval{0, MAX_SYMBOL}, 1);
		aut.add_transition(0, Interval{'a', 'z'}, 2);
		aut.add_transition(1, Interval{EPSILON}, 3);
		aut.add_transition(2, Symbol{'-'}, 3);
		for (const Symbol special :
			 {Symbol{' '}, Symbol{'"'}, Symbol{'#'}, Symbol{']'}, Symbol{'\\'}, Symbol{'|'}, Symbol{'%'},
			  Symbol{0x1'7E}, Symbol{0}, MAX_SYMBOL}) {
			aut.add_transition(3, special, 0);
		}

		const std::string printed{print_to_mata(aut)};
		CHECK(printed.starts_with("@NFA-intervals\n"));
		builder::NameStateMap names{printed_names(aut)};
		CHECK(builder::parse_from_mata(printed, &names).is_identical(aut));

		std::ostringstream output;
		print_to_mata(aut, output);
		CHECK(output.str() == printed);
		std::istringstream input{printed};
		names = printed_names(aut);
		CHECK(builder::parse_from_mata(input, &names).is_identical(aut));

		// The general reader of the format reads the printed automaton too, with the state markers left out of names.
		const mata::IntermediateAut inter_aut{mata::IntermediateAut::parse_from_mf(mata::parser::parse_mf(printed))[0]};
		names = printed_names(aut, "");
		CHECK(builder::construct(inter_aut, &names).is_identical(aut));
		NfaIntv constructed;
		names = printed_names(aut, "");
		builder::construct(&constructed, inter_aut, &names);
		CHECK(constructed.is_identical(aut));
	}

	SECTION("random") {
		std::mt19937 rng{20'261'203};
		for (int i{0}; i < 300; ++i) {
			const bool wide{i % 2 == 0};
			const NfaIntv aut{random_aut(rng, wide)};
			const std::string printed{print_to_mata(aut)};
			builder::NameStateMap names{printed_names(aut)};
			CHECK(builder::parse_from_mata(printed, &names).is_identical(aut));
			names = printed_names(aut);
			CHECK(builder::parse_from_mata(printed, &names, true).is_identical(aut));
			if (!wide) {
				// Without the names, the states are numbered in the order of the input, and the language stays.
				CHECK(mata::nfa::are_equivalent(builder::parse_from_mata(printed).to_nfa(), aut.to_nfa()));
			}
		}
	}

	SECTION("empty automaton") {
		const NfaIntv aut{};
		CHECK(builder::parse_from_mata(print_to_mata(aut)).is_identical(aut));
	}
}

TEST_CASE("mata::nfaintv::builder::parse_from_mata reads the @NFA-intervals format") {
	SECTION("the example of the format") {
		const NfaIntv aut{builder::parse_from_mata(std::string{R"(@NFA-intervals
%Alphabet-utf
%States-auto
%Initial q
%Final s
q [a-z] s
)"})};
		NfaIntv expected{2};
		expected.initial.insert(0);
		expected.final.insert(1);
		expected.add_transition(0, Interval{'a', 'z'}, 1);
		CHECK(aut.is_identical(expected));
	}

	SECTION("a disjunction of the classes of the format") {
		const NfaIntv aut{builder::parse_from_mata(std::string{R"(@NFA-intervals
%Alphabet-utf
%Initial q
%Final s
q [a-z] | [2-7] | [\u{1c}-\u{5c}] s
)"})};
		CHECK(aut.delta.transitions() == transitions_of({{0x1C, 0x5C}, {'a', 'z'}}));
	}

	SECTION("labels") {
		const std::vector<std::pair<std::string, std::vector<Interval>>> labels{
			{"[a-z]", {{'a', 'z'}}},
			{"[^a-z]", {{0, 'a' - 1}, {'z' + 1, MAX_SYMBOL}}},
			{"[abcd-hij-z]", {{'a', 'z'}}},
			{"[ac]", {Interval{'a'}, Interval{'c'}}},
			// '-' (0x2D) stands alone; '[', '\\', ']', '^' (0x5B-0x5E) are consecutive with equal targets, so they
			// merge.
			{R"([\-\\\^\]\[])", {Interval{'-'}, {'[', '^'}}},
			{"[a^]", {Interval{'^'}, Interval{'a'}}},
			{R"([\min-\max])", {{0, MAX_SYMBOL}}},
			{R"([^\min])", {{1, MAX_SYMBOL}}},
			{R"([^\max])", {{0, MAX_SYMBOL - 1}}},
			{R"([^\u{0}-\u{fffffffe}])", {}},
			{"[^]", {{0, MAX_SYMBOL}}},
			{"[]", {}},
			{"a", {Interval{'a'}}},
			{"-", {Interval{'-'}}},
			{"^", {Interval{'^'}}},
			{"]", {Interval{']'}}},
			{R"(\[)", {Interval{'['}}},
			{R"(\u{10FFFF})", {Interval{0x10'FF'FF}}},
			{R"(\m)", {Interval{'m'}}},
			{R"(\max)", {Interval{MAX_SYMBOL}}},
			{"[á-ž]", {{0xE1, 0x1'7E}}},
			{"€", {Interval{0x20'AC}}},
			{"\U0001F600", {Interval{0x1'F6'00}}},
			{"<eps>", {Interval{EPSILON}}},
			{R"("[ #!]")", {{' ', '!'}, Interval{'#'}}},
			{R"("[\"]")", {}},
		};
		for (const auto& [label, intervals] : labels) {
			INFO("label " << label);
			if (label == R"("[\"]")") {
				// The quotes of a quoted token are no letter.
				CHECK_THROWS_AS(builder::parse_from_mata(single_transition(label)), std::runtime_error);
				continue;
			}
			for (const bool keep_quotes : {false, true}) {
				const NfaIntv aut{builder::parse_from_mata(single_transition(label), nullptr, keep_quotes)};
				CHECK(aut.delta.transitions() == transitions_of(intervals));
				CHECK(aut.initial.size() == 1);
				CHECK(aut.final.size() == 1);
			}
		}
	}

	SECTION("overlapping labels of one state are merged") {
		const NfaIntv aut{builder::parse_from_mata(std::string{R"(@NFA-intervals
%Initial q0
%Final q1
q0 [a-m] q1
q0 [h-z] q1
q0 [k-p] q0
)"})};
		CHECK(aut.delta[0].size() == 3);
		CHECK(
			aut.delta.transitions() == std::vector<IntervalTransition>{
										   {0, {'a', 'j'}, 1},
										   {0, {'k', 'p'}, 0},
										   {0, {'k', 'p'}, 1},
										   {0, {'q', 'z'}, 1},
									   }
		);
		CHECK(aut.delta[0].check_invariants());
	}

	SECTION("rejected inputs") {
		for (const std::string label : {"[z-a]",	 "[a-]",	  "[-a]",	  "[a--b]",
										"[abc",		 "ab",		  "[a]b",	  R"(\u{ffffffff})",
										R"(\u{})",	 R"(\u{1g})", R"(\u{1)",  R"(\u{100000000})",
										"\xff",		 "\xc3",	  "\xc0\x80", "[a] [b]",
										"[a] & [b]", "[a] |",	  "&",		  "!"}) {
			INFO("label " << label);
			CHECK_THROWS_AS(builder::parse_from_mata(single_transition(label)), std::runtime_error);
		}
		CHECK_THROWS_AS(
			builder::parse_from_mata(std::string{"@NFA-explicit\n%Initial q0\nq0 a q1\n"}), std::runtime_error
		);
		CHECK_THROWS_AS(
			builder::parse_from_mata(std::string{"@NFA-intervals\nq0 a q1\n@NFA-intervals\nq0 a q1\n"}),
			std::runtime_error
		);
		CHECK_THROWS_AS(builder::parse_from_mata(std::string{"@NFA-intervals\nq0 q1\n"}), std::runtime_error);
		CHECK_THROWS_AS(
			builder::parse_from_mata(std::filesystem::path{"/nonexistent/nfaintv.mata"}), std::runtime_error
		);
	}

	SECTION("formulas of the final states") {
		const auto text{[](const std::string& formula) {
			return "@NFA-intervals\n%Initial q0\n%Final " + formula + "\nq0 [a] q1\nq1 [b] q2\n";
		}};
		const std::vector<std::pair<std::string, std::vector<State>>> formulas{
			{"q1 q2", {1, 2}},	{"q1 | q2", {1, 2}},   {"!q1", {0, 2}},
			{"!q1 & !q2", {0}}, {"\\true", {0, 1, 2}}, {"\\false", {}},
		};
		for (const auto& [formula, states] : formulas) {
			CAPTURE(formula);
			const NfaIntv aut{builder::parse_from_mata(text(formula))};
			CHECK(aut.num_of_states() == 3);
			CHECK(std::ranges::equal(aut.final, states));
			std::istringstream input{text(formula)};
			CHECK(builder::parse_from_mata(input).is_identical(aut));
		}

		for (const std::string formula : {"!q1 | q2", "q1 & q2"}) {
			CAPTURE(formula);
			CHECK_THROWS_WITH(
				builder::parse_from_mata(text(formula)),
				Catch::Matchers::ContainsSubstring("Unsupported formula of the final states")
			);
			const mata::parser::Parsed sections{mata::parser::parse_mf(text(formula))};
			CHECK_THROWS_WITH(
				builder::construct(mata::IntermediateAut::parse_from_mf(sections).front()),
				Catch::Matchers::ContainsSubstring("Unsupported formula of the final states")
			);
		}
	}

	SECTION("a state map keeps the states of its names") {
		builder::NameStateMap names{{"s", 5}};
		const NfaIntv aut{builder::parse_from_mata(std::string{"@NFA-intervals\n%Initial q0\nq0 [a] s\n"}, &names)};
		CHECK(names.at("q0") == 0);
		CHECK(names.at("s") == 5);
		CHECK(aut.delta.transitions() == std::vector<IntervalTransition>{{0, Interval{'a'}, 5}});
	}
}

TEST_CASE("mata::nfaintv::builder builds what mata::nfa::builder builds") {
	SECTION("single word") {
		for (const Word& word : {Word{}, Word{1}, Word{1, 2, 3, 2}, Word{EPSILON, 4}}) {
			CHECK(
				builder::create_single_word_nfa(word).to_nfa().is_identical(
					mata::nfa::builder::create_single_word_nfa(word)
				)
			);
		}
		const NfaIntv wide{builder::create_single_word_nfa({MAX_SYMBOL, 0})};
		CHECK(
			wide.delta.transitions() ==
			std::vector<IntervalTransition>{{0, Interval{MAX_SYMBOL}, 1}, {1, Interval{0}, 2}}
		);
		CHECK(wide.final.size() == 1);
		CHECK(wide.final.contains(2));
	}

	SECTION("empty string") {
		CHECK(builder::create_empty_string_nfa().to_nfa().is_identical(mata::nfa::builder::create_empty_string_nfa()));
		CHECK(builder::create_empty_string_nfa().num_of_states() == 1);
	}

	SECTION("sigma star") {
		const std::vector<Interval> alphabet{{0, 4}, {5, 9}, {20, 30}};
		const NfaIntv sigma_star{builder::create_sigma_star_nfa(alphabet)};
		// The touching intervals [0, 4] and [5, 9] are one entry.
		CHECK(sigma_star.delta[0].size() == 2);
		std::vector<Symbol> symbols;
		for (const Interval interval : alphabet) {
			for (Symbol symbol{interval.lo}; symbol <= interval.hi; ++symbol) { symbols.push_back(symbol); }
		}
		const Nfa expected{mata::nfa::builder::create_sigma_star_nfa(
			std::make_shared<mata::EnumAlphabet>(symbols.begin(), symbols.end())
		)};
		CHECK(sigma_star.to_nfa().is_identical(expected));

		CHECK(
			builder::create_sigma_star_nfa(std::vector{Interval{0, MAX_SYMBOL}}).delta.transitions() ==
			std::vector<IntervalTransition>{{0, {0, MAX_SYMBOL}, 0}}
		);
		CHECK(builder::create_sigma_star_nfa().is_identical(builder::create_empty_string_nfa()));
	}

	SECTION("Tabakov-Vardi") {
		CHECK(builder::create_random_nfa_tabakov_vardi(0, 0, 0, 0).num_of_states() == 0);
		for (const unsigned seed : {1U, 7U, 42U}) {
			const NfaIntv aut{builder::create_random_nfa_tabakov_vardi(10, 5, 0.5, 0.5, seed)};
			CHECK(
				aut.to_nfa().is_identical(mata::nfa::builder::create_random_nfa_tabakov_vardi(10, 5, 0.5, 0.5, seed))
			);
			CHECK(aut.num_of_states() == 10);
		}
	}

	SECTION("regex") {
		for (const std::string regex : {"a[b-y]*z", "(ab|c)*[^a]", "[a-z0-9]+@x", "", "a|b|c|d", "(a|b)*abb"}) {
			INFO("regex " << regex);
			const NfaIntv aut{builder::create_from_regex(regex)};
			CHECK(aut.to_nfa().is_identical(mata::nfa::builder::create_from_regex(regex)));
			CHECK(
				builder::create_from_regex(regex, false)
					.to_nfa()
					.is_identical(mata::nfa::builder::create_from_regex(regex, false))
			);
		}
		// Consecutive symbols with equal targets are one interval.
		CHECK(builder::create_from_regex("[a-z]").delta.num_of_transitions() == 1);
		CHECK(builder::create_from_regex("[^a]").delta.num_of_transitions() == 2);

		SECTION("options, with epsilon transitions over EPSILON") {
			const mata::parser::Re2Options options{.keep_epsilon = true, .trim = false, .reduce = false};
			const NfaIntv aut{builder::create_from_regex("a*b", options)};
			mata::parser::Re2Options nfa_options{options};
			nfa_options.epsilon = EPSILON;
			CHECK(aut.to_nfa().is_identical(mata::nfa::builder::create_from_regex("a*b", nfa_options)));
			CHECK(std::ranges::any_of(aut.delta.transitions(), [](const IntervalTransition& transition) {
				return transition.interval.is_epsilon();
			}));
			CHECK(mata::nfa::are_equivalent(aut.to_nfa(), mata::nfa::builder::create_from_regex("a*b")));
		}
	}
}
