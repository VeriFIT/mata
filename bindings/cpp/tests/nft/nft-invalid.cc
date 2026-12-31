/// Transducers whose levels are missing or too high, and wrong arguments.

#include "mata/nft/nft.hh"
#include "mata/alphabet.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/builder.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/nftintv/operations.hh"
#include "mata/parser/inter-aut.hh"
#include "mata/parser/parser.hh"

#include <format>
#include <limits>
#include <memory>
#include <set>
#include <stdexcept>
#include <string>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/generators/catch_generators.hpp>
#include <catch2/matchers/catch_matchers_exception.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

using namespace mata::nft;
using Catch::Matchers::ContainsSubstring;
using Catch::Matchers::MessageMatches;
using mata::Word;
using mata::utils::OrdVector;

namespace {
/// A path from state 0 to state 2 through a state on @p level, with levels for the first @p num_of_listed states.
Nft path_through(const Level level, const size_t num_of_listed) {
	Nft nft{Nft::with_levels(2, 3, {0}, {2})};
	nft.delta.add(0, 1, 1);
	nft.delta.add(1, 2, 2);
	nft.levels = Levels{2, {0, 0, 0}};
	nft.levels[1] = level;
	nft.levels.resize(num_of_listed);
	return nft;
}

/// Transducers with a level that is too high, with too few levels and with none.
std::vector<Nft> with_wrong_levels() { return {path_through(5, 3), path_through(1, 1), path_through(1, 0)}; }

const Nft valid{path_through(1, 3)};
} // namespace

TEST_CASE("mata::nft::Nft prints wrong levels") {
	CHECK(
		path_through(5, 3).print_to_mata() ==
		"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n%Levels q0:0 q1:5 q2:0\n%LevelsNum 2\n"
		"q0 1 q1\nq1 2 q2\n"
	);
	CHECK(
		path_through(1, 1).print_to_mata() ==
		"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n%Levels q0:0 q1:0 q2:0\n%LevelsNum 2\n"
		"q0 1 q1\nq1 2 q2\n"
	);
	CHECK(
		path_through(1, 0).print_to_mata() ==
		"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n%LevelsNum 2\nq0 1 q1\nq1 2 q2\n"
	);

	for (Nft nft : with_wrong_levels()) {
		CAPTURE(nft.levels.size());
		CHECK(nft.print_to_dot().contains("1 -> 2 [label=\"2\"];\n"));

		nft.alphabets = std::make_shared<mata::AlphabetLevels>(std::make_shared<mata::IntAlphabet>());
		CHECK(nft.print_to_mata().contains("\nq1 2 q2\n"));
		CHECK(nft.print_to_dot().contains("1 -> 2 [label=\"2\"];\n"));
	}

	SECTION("without an alphabet for the level") {
		Nft nft{path_through(5, 3)};
		const auto alphabet{std::make_shared<mata::IntAlphabet>()};
		nft.alphabets =
			std::make_shared<mata::AlphabetLevels>(std::vector<std::shared_ptr<mata::Alphabet>>{alphabet, alphabet});
		CHECK_THROWS_AS(nft.print_to_mata(), std::runtime_error);
		CHECK_THROWS_AS(nft.print_to_dot(), std::runtime_error);
	}
}

TEST_CASE("mata::nft::union_nondet() and concatenate() of transducers with wrong levels") {
	const auto check_levels{[](const Nft& nft, const Nft& lhs, const Nft& rhs) {
		REQUIRE(nft.levels.size() == nft.num_of_states());
		CHECK(nft.levels.num_of_levels == 2);
		for (State state{0}; state < 3; ++state) {
			CHECK(nft.levels[state] == (state < lhs.levels.size() ? lhs.levels[state] : 0));
			CHECK(nft.levels[3 + state] == (state < rhs.levels.size() ? rhs.levels[state] : 0));
		}
	}};

	for (const Nft& wrong : with_wrong_levels()) {
		CAPTURE(wrong.levels.size());
		for (const auto& [lhs, rhs] : {std::pair{wrong, valid}, std::pair{valid, wrong}, std::pair{wrong, wrong}}) {
			const Nft united{union_nondet(lhs, rhs)};
			CHECK(united.num_of_states() == 6);
			CHECK(united.delta.num_of_transitions() == 4);
			check_levels(united, lhs, rhs);

			const Nft connected{concatenate(lhs, rhs)};
			CHECK(connected.num_of_states() == 6);
			CHECK(connected.delta.contains(2, 1, 4));
			check_levels(connected, lhs, rhs);

			const Nft over_epsilon{concatenate(lhs, rhs, true)};
			CHECK(over_epsilon.num_of_states() == 7);
			CHECK(over_epsilon.delta.contains(2, EPSILON, 6));
			CHECK(over_epsilon.delta.contains(6, EPSILON, 3));
			check_levels(over_epsilon, lhs, rhs);
		}
		const Nft square{concatenate_nth_power(wrong, 2)};
		CHECK(square.num_of_states() == 7);
		CHECK(square.levels.size() == 7);
	}

	SECTION("a final state on a level that is too high") {
		Nft wrong{valid};
		wrong.levels[2] = 5;
		const Nft connected{concatenate(wrong, valid, true)};
		CHECK(connected.num_of_states() == 7);
		CHECK(connected.levels[2] == 5);
		CHECK(connected.levels[6] == 0);
	}
}

TEST_CASE("mata::nft::Nft checks what is inserted") {
	Nft nft{valid};
	const std::vector<Word> no_words{{}, {}};

	SECTION("an empty word") {
		CHECK_THROWS_AS(nft.insert_word(0, {}, 2), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word(0, {}), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_by_levels(0, {}, 2), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word(7, {}), std::invalid_argument);
	}

	SECTION("states that do not exist") {
		CHECK_THROWS_AS(nft.insert_word_by_levels(7, {{1}, {2}}, 0), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word_by_levels(0, {{1}, {2}}, 7), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word_by_levels(7, {{1}, {2}}), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_length(7, 1, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_target(7, 1, 0), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_target(0, 1, 7), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_same_level_targets(0, 1, {}), std::invalid_argument);
		mata::IntAlphabet alphabet{};
		CHECK_THROWS_AS(nft.add_transition(7, "1", 0, &alphabet), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition(0, "1", 7, &alphabet), std::invalid_argument);
	}

	SECTION("levels that do not follow each other") {
		CHECK_THROWS_WITH(
			nft.insert_word(0, {1}, 1), "Inserting word between source and target states with different levels."
		);
		CHECK_THROWS_AS(nft.insert_word_by_levels(0, {{1}, {2}}, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_target(1, 1, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_same_level_targets(0, 1, {1, 2}), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_length(1, 1, 2), std::invalid_argument);
	}

	SECTION("words that do not fit the levels") {
		CHECK_THROWS_AS(nft.insert_word_by_levels(0, {{1}}, 2), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word_by_levels(0, {{1}, {2}, {3}}, 2), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word_by_levels(0, {}), std::invalid_argument);
	}

	CHECK(nft.is_identical(valid));

	SECTION("no words on the levels are one step over epsilon") {
		CHECK(nft.insert_word_by_levels(0, no_words, 2) == 2);
		CHECK(nft.num_of_states() == 4);
		CHECK(nft.delta.contains(0, EPSILON, 3));
		CHECK(nft.delta.contains(3, EPSILON, 2));
	}

	SECTION("no words on a single level") {
		Nft single{Nft::with_levels(1, 2)};
		CHECK_THROWS_AS(single.insert_word_by_levels(0, {{}}, 1), std::invalid_argument);
	}
}

TEST_CASE("mata::nft::Nft checks the levels before an insertion") {
	Nft without_levels{valid};
	without_levels.levels.num_of_levels = 0;

	for (Nft nft : {path_through(5, 3), without_levels}) {
		CAPTURE(nft.levels.num_of_levels);
		CHECK_THROWS_AS(nft.insert_word(1, {1, 2}, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word(1, {1, 2}), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_word_by_levels(1, {{1}, {2}}, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.insert_identity(1, std::vector<mata::Symbol>{1, 2}), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_length(1, 1, 1), std::invalid_argument);
		CHECK_THROWS_AS(nft.add_transition_with_target(1, 1, 2), std::invalid_argument);
	}

	SECTION("too few levels") {
		Nft nft{path_through(1, 1)};
		CHECK(nft.insert_word(1, {3, 4}, 2) == 2);
		CHECK(nft.levels == std::vector<Level>{0, 0, 0, 1});
		CHECK(nft.insert_identity(2, 5, JumpMode::NoJump).num_of_states() == 5);
		CHECK(nft.levels == std::vector<Level>{0, 0, 0, 1, 1});

		mata::IntAlphabet alphabet{};
		Nft named{path_through(1, 0)};
		named.add_transition(1, "6", 2, &alphabet);
		CHECK(named.delta.contains(1, 6, 2));
		const mata::EnumAlphabet letters{7};
		CHECK(named.insert_identity(2, &letters).num_of_states() == 3);
	}
}

TEST_CASE("mata::nft::builder reads the levels of every kind of parsed text") {
	const std::string text{"@NFT-explicit\n%Initial q0\n%Final q0\n%Levels q0:0 q1:2 q2:1\n%LevelsNum 3\n"
						   "q0 a q2\nq2 b q1\nq1 c q0\n"};
	const mata::parser::Parsed sections{mata::parser::parse_mf(text)};
	const std::vector<mata::IntermediateAut> automata{mata::IntermediateAut::parse_from_mf(sections)};
	mata::OnTheFlyAlphabet alphabet{};
	const Nft nft{builder::construct(sections.front(), &alphabet)};
	CHECK(nft.levels == Levels{3, {0, 2, 1}});
	CHECK(builder::construct(automata.front(), &alphabet).is_identical(nft));

	const auto alphabets{std::make_shared<mata::AlphabetLevels>(std::make_shared<mata::OnTheFlyAlphabet>())};
	const Nft with_alphabets{builder::construct(automata.front(), alphabets)};
	CHECK(with_alphabets.levels == nft.levels);
	CHECK(with_alphabets.alphabets == alphabets);
}

TEST_CASE("mata::nft::builder rejects a state on two levels") {
	const auto text{[](const std::string& levels) {
		return "@NFT-explicit\n%Initial q0\n%Final q0\n%Levels " + levels + "\nq0 1 q1\nq1 2 q0\n";
	}};
	mata::OnTheFlyAlphabet alphabet{};

	const Nft nft{builder::parse_from_mata(text("q1:1 q0:0 q1:1"))};
	CHECK(nft.levels == Levels{2, {0, 1}});

	const std::string wrong{text("q1:0 q0:0 q1:1")};
	const mata::parser::Parsed sections{mata::parser::parse_mf(wrong)};
	const auto matches{MessageMatches(ContainsSubstring("1 has the levels 0 and 1"))};
	CHECK_THROWS_MATCHES(builder::parse_from_mata(wrong), std::runtime_error, matches);
	CHECK_THROWS_MATCHES(builder::construct(sections.front(), &alphabet), std::runtime_error, matches);
	CHECK_THROWS_MATCHES(
		builder::construct(mata::IntermediateAut::parse_from_mf(sections).front(), &alphabet), std::runtime_error,
		matches
	);
}

TEST_CASE("mata::nft::builder rejects a transducer without levels and one with too many") {
	const std::string num_of_levels{GENERATE("0", "4294967296")};
	const std::string text{"@NFT-explicit\n%Initial q0\n%Final q0\n%LevelsNum " + num_of_levels + "\n"};
	mata::OnTheFlyAlphabet alphabet{};
	const mata::parser::Parsed sections{mata::parser::parse_mf(text)};
	CHECK_THROWS_AS(builder::parse_from_mata(text), std::runtime_error);
	CHECK_THROWS_AS(builder::construct(sections.front(), &alphabet), std::runtime_error);
	CHECK_THROWS_AS(
		builder::construct(mata::IntermediateAut::parse_from_mf(sections).front(), &alphabet), std::runtime_error
	);
}

TEST_CASE("mata::nft::Nft with the most levels and with too many") {
	constexpr size_t most_levels{std::numeric_limits<Level>::max()};
	// Reads a letter from all tapes, always the same one.
	Nft nft{Nft::with_levels(most_levels, 1, {0}, {0})};
	nft.delta.add(0, 1, 0);
	CHECK(project_to(nft, 0).get_words(1) == std::set<Word>{{}, {1}});
	CHECK_THROWS_AS(insert_level(nft, 0), std::invalid_argument);

	nft.levels.num_of_levels = most_levels + 1;
	const OrdVector<mata::Symbol> symbols{1, 2};
	const mata::EnumAlphabet alphabet{1, 2};
	CHECK_THROWS_AS(project_to(nft, 0), std::invalid_argument);
	CHECK_THROWS_AS(nft.unwind_jumps(), std::invalid_argument);
	CHECK_THROWS_AS(insert_level(nft, 0), std::invalid_argument);
	CHECK_THROWS_AS(complement(nft, symbols), std::invalid_argument);
	CHECK_THROWS_AS(nft.is_complete(symbols), std::invalid_argument);
	CHECK_THROWS_AS(nft.make_complete(symbols), std::invalid_argument);
	CHECK_THROWS_AS(nft.is_universal(alphabet), std::invalid_argument);
	CHECK_THROWS_AS(nft.get_words(1), std::invalid_argument);
	CHECK_THROWS_AS(nft.insert_identity(0, 1), std::invalid_argument);
	CHECK_THROWS_AS(compose(nft, valid, OrdVector<Level>{0}, OrdVector<Level>{0}), std::invalid_argument);
	CHECK_THROWS_AS(intersection(nft, nft), std::invalid_argument);
	CHECK_THROWS_AS(concatenate(nft, nft), std::invalid_argument);
	CHECK_THROWS_AS(revert(nft), std::invalid_argument);
}

TEST_CASE("mata::nft::Nft with the most levels in operations that need no state for each") {
	Nft nft{Nft::with_levels(std::numeric_limits<Level>::max(), 1, {0}, {0})};
	nft.delta.add(0, 1, 0);
	const auto alphabet{std::make_shared<mata::EnumAlphabet>(mata::EnumAlphabet{1, 2})};
	const OrdVector<mata::Symbol> symbols{1, 2};

	CHECK(!nft.is_complete(symbols));
	CHECK(!nft.is_universal(*alphabet));
	CHECK(nft.is_universal(mata::EnumAlphabet{1}));
	CHECK(nft.is_in_lang(mata::Run{}));
	CHECK(nft.read_word(mata::Run{}) == StateSet{0});
	CHECK(are_equivalent(revert(nft), nft));
	CHECK(are_equivalent(invert_levels(nft), nft));
	CHECK(are_equivalent(intersection(nft, nft), nft));
	CHECK(are_equivalent(concatenate(nft, nft), nft));

	const Level last{std::numeric_limits<Level>::max() - 1};
	const std::vector<Word> words{{1}, {1}};
	CHECK(nft.post(0, words, std::vector<Level>{0, last}) == StateSet{0});
	CHECK(nft.post(0, {{1}, {2}}, std::vector<Level>{0, last}).empty());

	// The levels of both but the common ones have to fit too.
	CHECK_THROWS_AS(compose(nft, nft, OrdVector<Level>{0, last}, OrdVector<Level>{0, last}), std::invalid_argument);
	nft.levels.num_of_levels = size_t{1} << 31;
	const OrdVector<Level> common_levels{0, last / 2};
	CHECK(compose(nft, nft, common_levels, common_levels).levels.num_of_levels == (size_t{1} << 32) - 4);
}

TEST_CASE("mata::nft::insert_level() far above the last level") {
	const Level new_level{std::numeric_limits<Level>::max() - 1};
	const Nft inserted{insert_level(valid, new_level)};
	CHECK(inserted.levels.num_of_levels == std::numeric_limits<Level>::max());
	CHECK(inserted.num_of_states() == 4);
	CHECK(are_equivalent(project_to(inserted, OrdVector<Level>{0, 1}), valid));
	CHECK(!project_to(inserted, new_level).is_universal(mata::EnumAlphabet{1}));
	CHECK_THROWS_AS(insert_level(valid, new_level + 1), std::invalid_argument);

	const auto intervals{mata::nftintv::NftIntv::from_nft(valid)};
	CHECK(insert_level(intervals, new_level).to_nft().is_identical(inserted));

	// With an alphabet for each level, there is an entry for each new one.
	Nft with_alphabets{valid};
	const auto alphabet{std::make_shared<mata::EnumAlphabet>(mata::EnumAlphabet{1, 2})};
	with_alphabets.alphabets =
		std::make_shared<mata::AlphabetLevels>(mata::AlphabetLevels::multi_level_mode({alphabet, alphabet}));
	CHECK_THROWS_AS(insert_level(with_alphabets, new_level), std::length_error);
	CHECK(insert_level(with_alphabets, 4, alphabet).alphabets->size() == 5);
}

TEST_CASE("mata::nft::Nft stops at the limit for transducers with many levels") {
	Nft nft{Nft::with_levels(std::numeric_limits<Level>::max(), 1, {0}, {0})};
	nft.delta.add(0, 1, 0);
	const OrdVector<mata::Symbol> symbols{1, 2};
	const std::string message{std::format("the automaton would have more than {} states", MAX_SIZE_WITH_MANY_LEVELS)};
	const auto too_long{MessageMatches(ContainsSubstring(message))};
	const mata::EnumAlphabet alphabet{1, 2};
	const Word word{1};
	mata::Run cex{};

	CHECK_THROWS_MATCHES(nft.unwind_jumps(), std::length_error, too_long);
	CHECK_THROWS_MATCHES(minimize(nft), std::length_error, too_long);
	CHECK_THROWS_MATCHES(complement(nft, symbols), std::length_error, too_long);
	CHECK_THROWS_MATCHES(nft.make_complete(symbols), std::length_error, too_long);
	CHECK_THROWS_MATCHES(nft.insert_identity(0, 1, JumpMode::NoJump), std::length_error, too_long);
	CHECK_THROWS_MATCHES(nft.get_word_for_path({{}, {0, 0}}), std::length_error, too_long);
	CHECK_THROWS_MATCHES(nft.is_universal(alphabet, &cex), std::length_error, too_long);
	const Nft empty_word{Nft::with_levels(nft.levels.num_of_levels, 1, {0}, {0})};
	CHECK_THROWS_MATCHES(is_included(nft, empty_word, &cex), std::length_error, too_long);
	CHECK_THROWS_MATCHES(
		builder::from_nfa_with_levels_zero(project_to(nft, 0).to_nfa_copy(), nft.levels.num_of_levels, true, 2),
		std::length_error, too_long
	);
	CHECK_THROWS_AS(nft.get_words(1), std::length_error);
	CHECK_THROWS_AS(nft.mk_level_word_from_word({}), std::length_error);
	CHECK_THROWS_AS(nft.levels.map_levels_to(StateSet{0}), std::length_error);

	// Nothing has changed.
	CHECK(nft.num_of_states() == 1);
	CHECK(nft.delta.num_of_transitions() == 1);

	// Transducers with few levels have no limit but the memory, and others have results up to the limit.
	nft.levels.num_of_levels = 5'000;
	CHECK(nft.unwind_jumps().num_of_states() == 5'000);
	CHECK(nft.get_words(1) == std::set<Word>{{}, Word(5'000, 1)});
}
