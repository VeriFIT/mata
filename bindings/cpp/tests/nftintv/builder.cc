/** @file
 * @brief Tests of interval-NFT builders and of their `@NFT-intervals` reader and writer.
 */

#include "mata/nft/builder.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_exception.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include <memory>
#include <span>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

using namespace mata::nftintv;
using Catch::Matchers::ContainsSubstring;
using Catch::Matchers::MessageMatches;
using mata::nfa::Nfa;
using mata::nft::Nft;
namespace nfaintv = mata::nfaintv;

namespace {

/// Names every state as the printer does, so parsing retains the original numbering.
builder::NameStateMap printed_names(const NftIntv& aut) {
	builder::NameStateMap names;
	for (State state{0}; state < aut.num_of_states(); ++state) { names.emplace("q" + std::to_string(state), state); }
	return names;
}

} // namespace

TEST_CASE("mata::nftintv::print_to_mata and builder::parse_from_mata round trip") {
	SECTION("mixed levels, jumps, special symbols and isolated states") {
		NftIntv aut{NftIntv::with_levels(Levels{3, std::vector<Level>{0, 1, 2, 0, 1, 0, 0}}, 7)};
		aut.initial.insert(0);
		aut.final.insert(3);
		aut.final.insert(6);
		aut.add_transition(0, Interval{'a', 'c'}, 1);
		aut.add_transition(1, Interval{'d', 'f'}, 2);
		aut.add_transition(2, Interval{EPSILON}, 3);
		aut.add_transition(3, Interval{'x', 'z'}, 4);
		aut.add_transition(4, Interval{DONT_CARE}, 3);
		// Both endpoints are at level zero: this is one identity jump, without an identity-specific label.
		aut.add_transition(3, Interval{0, 2}, 6);
		for (const Symbol symbol :
			 {Symbol{' '}, Symbol{'"'}, Symbol{'#'}, Symbol{']'}, Symbol{'\\'}, Symbol{'|'}, Symbol{'%'},
			  Symbol{0x1'7E}}) {
			aut.add_transition(6, symbol, 3);
		}

		const std::string printed{print_to_mata(aut)};
		CHECK(printed.starts_with("@NFT-intervals\n"));
		CHECK(printed.find("%Levels q0:0 q1:1 q2:2 q3:0 q4:1 q5:0 q6:0\n") != std::string::npos);
		CHECK(printed.find("%LevelsNum 3\n") != std::string::npos);
		CHECK(printed.find("q3 [x-z] q4\n") != std::string::npos);
		CHECK(printed.find(mata::DONT_CARE_NAME) != std::string::npos);
		CHECK(printed.find(mata::EPSILON_NAME) != std::string::npos);

		builder::NameStateMap names{printed_names(aut)};
		CHECK(builder::parse_from_mata(printed, &names).is_identical(aut));
		names = printed_names(aut);
		CHECK(builder::parse_from_mata(printed, &names, true).is_identical(aut));

		std::ostringstream output;
		print_to_mata(aut, output);
		CHECK(output.str() == printed);
		std::istringstream input{printed};
		names = printed_names(aut);
		CHECK(builder::parse_from_mata(input, &names).is_identical(aut));
	}

	SECTION("empty automaton") {
		const NftIntv aut{};
		CHECK(builder::parse_from_mata(print_to_mata(aut)).is_identical(aut));
	}

	SECTION("missing input file") {
		CHECK_THROWS_AS(
			builder::parse_from_mata(std::filesystem::path{"/nonexistent/nftintv.mata"}), std::runtime_error
		);
	}
}

TEST_CASE("mata::nftintv::builder reads interval labels and NFT level metadata") {
	const std::string input{R"(@NFT-intervals
%Alphabet-utf
%States-auto
%Initial q0
%Final q2
%Levels q0:0 q1:1 q2:0
%LevelsNum 2
q0 "[ #!]" | [a-c] q1
q1 <dntcr> q2
q2 <eps> q0
q0 [d-f] q2
)"};
	NftIntv expected{NftIntv::with_levels(Levels{2, {0, 1, 0}}, 3, {0}, {2})};
	expected.add_transition(0, Interval{' ', '!'}, 1);
	expected.add_transition(0, '#', 1);
	expected.add_transition(0, Interval{'a', 'c'}, 1);
	expected.add_transition(1, DONT_CARE, 2);
	expected.add_transition(2, EPSILON, 0);
	expected.add_transition(0, Interval{'d', 'f'}, 2);

	for (const bool keep_quotes : {false, true}) {
		builder::NameStateMap names{{"q0", 0}, {"q1", 1}, {"q2", 2}};
		CHECK(builder::parse_from_mata(input, &names, keep_quotes).is_identical(expected));
	}

	CHECK_THROWS_AS(builder::parse_from_mata(std::string{"@NFT-explicit\n%Initial q0\nq0 a q0\n"}), std::runtime_error);
	CHECK_THROWS_AS(builder::parse_from_mata(std::string{"@NFT-intervals\n%Levels q0\nq0 a q0\n"}), std::runtime_error);
	CHECK_THROWS_AS(
		builder::parse_from_mata(std::string{"@NFT-intervals\n%LevelsNum 2 3\nq0 a q0\n"}), std::runtime_error
	);
	CHECK_THROWS_AS(builder::parse_from_mata(std::string{"@NFT-intervals\nq0 [z-a] q0\n"}), std::runtime_error);
}

TEST_CASE("mata::nftintv::builder reads the levels of every kind of parsed text") {
	const auto text{[](const std::string& levels) {
		return "@NFT-intervals\n%Initial q0\n%Final q0\n" + levels + "q0 [a] q2\nq2 [b] q1\nq1 [c] q0\n";
	}};

	SECTION("levels") {
		const std::string input{text("%Levels q0:0 q1:2 q2:1 q1:2\n%LevelsNum 3\n")};
		const mata::parser::Parsed sections{mata::parser::parse_mf(input)};
		const NftIntv aut{builder::parse_from_mata(input)};
		CHECK(aut.levels == Levels{3, {0, 2, 1}});
		CHECK(builder::construct(sections.front()).is_identical(aut));
		CHECK(builder::construct(mata::IntermediateAut::parse_from_mf(sections).front()).is_identical(aut));
	}

	SECTION("wrong levels") {
		const std::vector<std::pair<std::string, std::string>> wrong{
			{"%LevelsNum 0\n", "a transducer needs at least one level"},
			{"%Levels q1:0 q2:1 q1:1\n", "1 has the levels 0 and 1"},
			{"%Levels q1:2 q2:1\n%LevelsNum 2\n", "state 1 has level 2 outside [0, 2)"},
			{"%Levels q1:1000000000\n%LevelsNum 2\n", "state 1 has level 1000000000 outside [0, 2)"},
		};
		for (const auto& [levels, message] : wrong) {
			CAPTURE(levels);
			const mata::parser::Parsed sections{mata::parser::parse_mf(text(levels))};
			const auto matches{MessageMatches(ContainsSubstring(message))};
			CHECK_THROWS_MATCHES(builder::parse_from_mata(text(levels)), std::runtime_error, matches);
			CHECK_THROWS_MATCHES(builder::construct(sections.front()), std::runtime_error, matches);
			CHECK_THROWS_MATCHES(
				builder::construct(mata::IntermediateAut::parse_from_mf(sections).front()), std::runtime_error, matches
			);
		}
	}
}

TEST_CASE("mata::nftintv identity jumps differ from explicit per-level edges") {
	NftIntv identity{NftIntv::with_levels(2, 2, {0}, {1})};
	identity.add_transition(0, Interval{'a', 'c'}, 1);
	const Nft identity_expanded{identity.to_nft()};
	CHECK(identity_expanded.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK_FALSE(identity_expanded.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));

	const NftIntv pair{builder::parse_from_mata(std::string{R"(@NFT-intervals
%Initial q0
%Final q2
%Levels q0:0 q1:1 q2:0
%LevelsNum 2
q0 [a-c] q1
q1 [a-c] q2
)"})};
	const Nft pair_expanded{pair.to_nft()};
	CHECK(pair_expanded.is_in_lang_by_levels({Word{'a'}, Word{'a'}}));
	CHECK(pair_expanded.is_in_lang_by_levels({Word{'a'}, Word{'b'}}));
}

TEST_CASE("mata::nftintv::builder constructs an IntermediateAut without level metadata") {
	const mata::IntermediateAut inter_aut{mata::IntermediateAut::parse_from_mf(mata::parser::parse_mf(std::string{R"(
@NFT-intervals
%Alphabet-utf
%Initial q
%Final s
q [a-c] s
)"}))[0]};
	NftIntv aut{builder::construct(inter_aut)};
	REQUIRE(aut.initial.size() == 1);
	REQUIRE(aut.final.size() == 1);
	REQUIRE(aut.levels.num_of_levels == mata::nft::DEFAULT_NUM_OF_LEVELS);
	CHECK(aut.levels[*aut.initial.begin()] == 0);
	CHECK(aut.levels[*aut.final.begin()] == 0);
	REQUIRE(aut.delta[*aut.initial.begin()].size() == 1);
	CHECK(aut.delta[*aut.initial.begin()].entries()[0].interval() == Interval{'a', 'c'});

	NftIntv assigned;
	builder::construct(&assigned, inter_aut);
	CHECK(assigned.is_identical(aut));
}

TEST_CASE("mata::nftintv::builder builds what nft and NfaIntv builders build") {
	SECTION("single word") {
		for (const Word& word : {Word{}, Word{1}, Word{1, 2, 3, 2}, Word{EPSILON, 4}, Word{DONT_CARE}}) {
			CHECK(
				builder::create_single_word_nft(word).to_nft().is_identical(
					mata::nft::builder::create_single_word_nft(word)
				)
			);
		}
	}

	SECTION("empty string") {
		const NftIntv aut{builder::create_empty_string_nft(3)};
		CHECK(aut.is_identical(NftIntv::from_nft(mata::nft::builder::create_empty_string_nft(3))));
		CHECK(aut.num_of_states() == 1);
		CHECK(aut.levels.num_of_levels == 3);
	}

	SECTION("DONT_CARE sigma star is not an identity") {
		const NftIntv aut{builder::create_sigma_star_nft(2)};
		CHECK(aut.is_identical(NftIntv::from_nft(mata::nft::builder::create_sigma_star_nft(2))));
		const Nft expanded{aut.to_nft()};
		CHECK(expanded.is_in_lang_by_levels({Word{'x'}, Word{'x'}}));
		CHECK(expanded.is_in_lang_by_levels({Word{'x'}, Word{'y'}}));
	}

	SECTION("interval sigma star contains only identities") {
		const std::vector<Interval> alphabet{{'a', 'c'}, {'x', 'z'}};
		const NftIntv aut{builder::create_sigma_star_nft(alphabet, 3)};
		REQUIRE(aut.num_of_states() == 1);
		CHECK(aut.delta.num_of_transitions() == 2);

		Nft expected{Nft::with_levels(3, 1, {0}, {0})};
		std::vector<Symbol> symbols;
		for (const Interval interval : alphabet) {
			for (Symbol symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
				symbols.push_back(symbol);
				expected.add_transition_with_target(0, symbol, 0, JumpMode::RepeatSymbol);
			}
		}
		CHECK(aut.to_nft().is_identical(expected));
		CHECK(expected.is_in_lang_by_levels({Word{'b'}, Word{'b'}, Word{'b'}}));
		CHECK_FALSE(expected.is_in_lang_by_levels({Word{'b'}, Word{'b'}, Word{'c'}}));

		const Nft ordinary_builder{mata::nft::builder::create_sigma_star_nft(
			std::make_shared<mata::EnumAlphabet>(symbols.begin(), symbols.end()), 3
		)};
		CHECK(mata::nft::are_equivalent(expected, ordinary_builder));

		const NftIntv empty{builder::create_sigma_star_nft(std::span<const Interval>{}, 3)};
		CHECK(empty.is_identical(builder::create_empty_string_nft(3)));
		for (const std::vector<Interval>& special :
			 {std::vector<Interval>{Interval{DONT_CARE}}, std::vector<Interval>{Interval{EPSILON}}}) {
			CHECK_THROWS_AS(builder::create_sigma_star_nft(special, 2), std::invalid_argument);
		}
	}
}

TEST_CASE("mata::nftintv::builder converts NFA level layouts through nft") {
	Nfa nfa{4};
	nfa.initial.insert(0);
	nfa.final.insert(3);
	nfa.delta.add(0, 'a', 1);
	nfa.delta.add(1, 'b', 2);
	nfa.delta.add(2, EPSILON, 3);
	nfa.delta.add(3, 'c', 3);
	const nfaintv::NfaIntv intv{nfaintv::NfaIntv::from_nfa(nfa)};

	SECTION("levels zero") {
		for (const bool explicit_transitions : {false, true}) {
			const Nft expected{
				mata::nft::builder::from_nfa_with_levels_zero(nfa, 3, explicit_transitions, std::optional<Symbol>{})
			};
			const NftIntv from_nfa{
				builder::from_nfa_with_levels_zero(nfa, 3, explicit_transitions, std::optional<Symbol>{})
			};
			const NftIntv from_intv{
				builder::from_nfa_with_levels_zero(intv, 3, explicit_transitions, std::optional<Symbol>{})
			};
			CHECK(from_nfa.is_identical(NftIntv::from_nft(expected)));
			CHECK(from_intv.is_identical(from_nfa));
		}

		const Nft expected{mata::nft::builder::from_nfa_with_levels_zero(nfa, 2, true, EPSILON)};
		CHECK(builder::from_nfa_with_levels_zero(nfa, 2, true, EPSILON).is_identical(NftIntv::from_nft(expected)));
		CHECK(
			builder::from_nfa_with_levels_zero(intv, 2, true, EPSILON)
				.is_identical(builder::from_nfa_with_levels_zero(nfa, 2, true, EPSILON))
		);
	}

	SECTION("levels advancing") {
		CHECK(builder::from_nfa_with_levels_zero(nfa, 2).num_of_states() > nfa.num_of_states());
		Nfa advancing{3};
		advancing.initial.insert(0);
		advancing.final.insert(2);
		advancing.delta.add(0, 'a', 1);
		advancing.delta.add(1, 'b', 2);
		const nfaintv::NfaIntv advancing_intv{nfaintv::NfaIntv::from_nfa(advancing)};
		const NftIntv expected{NftIntv::from_nft(mata::nft::builder::from_nfa_with_levels_advancing(advancing, 2))};
		CHECK(builder::from_nfa_with_levels_advancing(advancing, 2).is_identical(expected));
		CHECK(builder::from_nfa_with_levels_advancing(advancing_intv, 2).is_identical(expected));
	}
}
