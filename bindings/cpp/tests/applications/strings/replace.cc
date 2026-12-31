// TODO: some header

#include <string_view>
#include <vector>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>

#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nft/builder.hh"
#include "mata/nft/nft.hh"

using namespace mata;
using namespace mata::nft;
using namespace mata::applications::strings;
using namespace mata::applications::strings::replace;
using IntAlphabet = mata::IntAlphabet;
using OnTheFlyAlphabet = mata::OnTheFlyAlphabet;
using mata::EnumAlphabet;

namespace {
Word word(const std::string_view text) { return {text.begin(), text.end()}; }

/// Checks that @p nft relates @p input to @p output and to no other word.
void check_replaced(const Nft& nft, const std::string_view input, const std::string_view output) {
	CAPTURE(input, output);
	const nfa::Nfa image = nft.apply(word(input)).to_nfa_move().remove_epsilon();
	CHECK(nfa::are_equivalent(image, nfa::builder::create_single_word_nfa(word(output))));
}

/// Checks that @p nft and @p expected relate each word over a, b and c with at most seven symbols to the same words.
/// Where the runs read or write nothing on the way does not matter.
void check_same_images(const Nft& nft, const Nft& expected) {
	std::vector<Word> inputs{Word{}};
	for (size_t index = 0; index < inputs.size(); ++index) {
		const Word input = inputs[index];
		CAPTURE(input);
		const auto image_of = [&](const Nft& transducer) {
			return transducer.apply(input).to_nfa_move().remove_epsilon();
		};
		CHECK(nfa::are_equivalent(image_of(nft), image_of(expected)));
		if (input.size() < 7) {
			for (const Symbol symbol : Word{'a', 'b', 'c'}) {
				inputs.push_back(input);
				inputs.back().push_back(symbol);
			}
		}
	}
}
} // namespace

TEST_CASE("nft::create_identity()") {
	Nft nft{};
	nft.initial = {0};
	nft.final = {0};
	SECTION("small identity nft") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, 1, 2, 3});
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 0, 2);
		nft.delta.add(2, 0, 0);
		nft.delta.add(0, 1, 3);
		nft.delta.add(3, 1, 4);
		nft.delta.add(4, 1, 0);
		nft.delta.add(0, 2, 5);
		nft.delta.add(5, 2, 6);
		nft.delta.add(6, 2, 0);
		nft.delta.add(0, 3, 7);
		nft.delta.add(7, 3, 8);
		nft.delta.add(8, 3, 0);
		nft.levels.num_of_levels = 3;
		nft.levels.resize(nft.levels.num_of_levels * (alphabet->get_number_of_symbols() - 1));
		nft.levels[0] = 0;
		nft.levels[1] = 1;
		nft.levels[2] = 2;
		nft.levels[3] = 1;
		nft.levels[4] = 2;
		nft.levels[5] = 1;
		nft.levels[6] = 2;
		nft.levels[7] = 1;
		nft.levels[8] = 2;
		Nft nft_identity{create_identity(alphabet.get(), 3)};
		CHECK(nft::are_equivalent(nft_identity, nft));
	}

	SECTION("identity nft no symbols") {
		auto alphabet = std::make_shared<EnumAlphabet>();
		nft.levels.num_of_levels = 3;
		nft.levels.resize(1);
		nft.levels[0] = 0;
		Nft nft_identity{create_identity(alphabet.get(), 3)};
		CHECK(nft::are_equivalent(nft_identity, nft));
	}

	SECTION("identity nft one symbol") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0});
		nft.levels.num_of_levels = 2;
		nft.levels.resize(2);
		nft.levels[0] = 0;
		nft.levels[1] = 1;
		nft.delta.add(0, 0, 1);
		nft.delta.add(1, 0, 0);
		Nft nft_identity{create_identity(alphabet.get(), 2)};
		CHECK(nft::are_equivalent(nft_identity, nft));
		nft_identity = create_identity(alphabet.get());
		CHECK(nft::are_equivalent(nft_identity, nft));
	}

	SECTION("small identity nft one level") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, 1, 2, 3});
		nft.delta.add(0, 0, 0);
		nft.delta.add(0, 1, 0);
		nft.delta.add(0, 2, 0);
		nft.delta.add(0, 3, 0);
		nft.levels.num_of_levels = 1;
		nft.levels.resize(1);
		nft.levels[0] = 0;
		Nft nft_identity{create_identity(alphabet.get(), 1)};
		CHECK(nft::are_equivalent(nft_identity, nft));
	}
}

TEST_CASE("nft::create_identity_with_single_symbol_replace()") {
	Nft expected{};
	expected.initial = {0};
	expected.final = {0};
	SECTION("small identity nft") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, 1, 2, 3});
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 0, 0);
		expected.delta.add(0, 1, 2);
		expected.delta.add(2, 3, 0);
		expected.delta.add(0, 2, 3);
		expected.delta.add(3, 2, 0);
		expected.delta.add(0, 3, 4);
		expected.delta.add(4, 3, 0);
		expected.levels.num_of_levels = 2;
		expected.levels.resize(5);
		expected.levels[0] = 0;
		expected.levels[1] = 1;
		expected.levels[2] = 1;
		expected.levels[3] = 1;
		expected.levels[4] = 1;
		Nft nft_identity_with_replace{create_identity_with_single_symbol_replace(alphabet.get(), 1, 3)};
		CHECK(nft::are_equivalent(nft_identity_with_replace, expected));
	}

	SECTION("identity nft no symbols") {
		EnumAlphabet alphabet{};
		CHECK_THROWS(create_identity_with_single_symbol_replace(&alphabet, 1, 2));
	}

	SECTION("identity nft one symbol") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0});
		expected.levels.num_of_levels = 2;
		expected.levels.resize(2);
		expected.levels[0] = 0;
		expected.levels[1] = 1;
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 1, 0);
		Nft nft_identity{create_identity_with_single_symbol_replace(alphabet.get(), 0, 1)};
		CHECK(nft::are_equivalent(nft_identity, expected));
	}

	SECTION("small identity expected longer replace") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, 1, 2, 3});
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 0, 0);
		expected.delta.add(0, 1, 2);
		expected.delta.add(2, 5, 5);
		expected.delta.add(5, EPSILON, 6);
		expected.delta.add(6, 6, 7);
		expected.delta.add(7, EPSILON, 8);
		expected.delta.add(8, 7, 0);
		expected.delta.add(0, 2, 3);
		expected.delta.add(3, 2, 0);
		expected.delta.add(0, 3, 4);
		expected.delta.add(4, 3, 0);
		expected.levels.num_of_levels = 2;
		expected.levels.resize(9);
		expected.levels[0] = 0;
		expected.levels[1] = 1;
		expected.levels[2] = 1;
		expected.levels[3] = 1;
		expected.levels[4] = 1;
		expected.levels[5] = 0;
		expected.levels[6] = 1;
		expected.levels[7] = 0;
		expected.levels[8] = 1;
		Nft nft_identity_with_replace{create_identity_with_single_symbol_replace(alphabet.get(), 1, Word{5, 6, 7})};
		CHECK(nft::are_equivalent(nft_identity_with_replace, expected));
	}

	SECTION("small identity expected replace symbol with empty string") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0, 1, 2, 3});
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 0, 0);
		expected.delta.add(0, 1, 2);
		expected.delta.add(2, EPSILON, 0);
		expected.delta.add(0, 2, 3);
		expected.delta.add(3, 2, 0);
		expected.delta.add(0, 3, 4);
		expected.delta.add(4, 3, 0);
		expected.levels.num_of_levels = 2;
		expected.levels.resize(5);
		expected.levels[0] = 0;
		expected.levels[1] = 1;
		expected.levels[2] = 1;
		expected.levels[3] = 1;
		expected.levels[4] = 1;
		Nft nft_identity_with_replace{create_identity_with_single_symbol_replace(alphabet.get(), 1, Word{})};
		CHECK(nft::are_equivalent(nft_identity_with_replace, expected));
	}

	SECTION("identity expected one symbol with word replace") {
		auto alphabet = std::make_shared<EnumAlphabet>(EnumAlphabet{0});
		expected.levels.num_of_levels = 2;
		expected.levels.resize(2);
		expected.levels[0] = 0;
		expected.levels[1] = 1;
		expected.delta.add(0, 0, 1);
		expected.delta.add(1, 0, 0);
		Nft nft_identity{create_identity_with_single_symbol_replace(alphabet.get(), 0, Word{0})};
		CHECK(nft::are_equivalent(nft_identity, expected));
	}

	SECTION("small identity expected longer replace single replacement") {
		EnumAlphabet alphabet{0, 1, 2, 3};
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q9\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:1 "
				"q7:0 q8:1 q9:0 q10:1 q11:1 q12:1 q13:1\n%LevelsNum 2\nq0 0 q1\nq0 1 q2\nq0 2 q3\nq0 3 q4\nq1 0 q0\nq2 "
				"5 q5\nq3 2 q0\nq4 3 q0\nq5 4294967295 q6\nq6 6 q7\nq7 4294967295 q8\nq8 7 q9\nq9 0 q10\nq9 1 q11\nq9 "
				"2 q12\nq9 3 q13\nq10 0 q9\nq11 1 q9\nq12 2 q9\nq13 3 q9\n"
			)
		);
		Nft nft_identity_with_replace{
			create_identity_with_single_symbol_replace(&alphabet, 1, Word{5, 6, 7}, ReplaceMode::Single)
		};
		CHECK(nft::are_equivalent(nft_identity_with_replace, expected));
	}

	SECTION("small identity expected replace symbol with empty string single replace") {
		EnumAlphabet alphabet{0, 1, 2, 3};
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q5\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:1 "
				"q7:1 q8:1 q9:1\n%LevelsNum 2\nq0 0 q1\nq0 1 q2\nq0 2 q3\nq0 3 q4\nq1 0 q0\nq2 4294967295 q5\nq3 2 "
				"q0\nq4 3 q0\nq5 0 q6\nq5 1 q7\nq5 2 q8\nq5 3 q9\nq6 0 q5\nq7 1 q5\nq8 2 q5\nq9 3 q5\n"
			)
		);
		Nft nft_identity_with_replace{
			create_identity_with_single_symbol_replace(&alphabet, 1, Word{}, ReplaceMode::Single)
		};
		CHECK(nft::are_equivalent(nft_identity_with_replace, expected));
	}

	SECTION("identity expected one symbol with word replace single replace") {
		EnumAlphabet alphabet{0};
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q2\n%Levels q0:0 q1:1 q2:0 q3:1\n%LevelsNum "
				"2\nq0 0 q1\nq1 0 q2\nq2 0 q3\nq3 0 q2\n"
			)
		);
		Nft nft_identity{create_identity_with_single_symbol_replace(&alphabet, 0, Word{0}, ReplaceMode::Single)};
		CHECK(nft::are_equivalent(nft_identity, expected));
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex(): starts and ends of matches") {
	const EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("regex cb+a+") {
		const Nft all = replace_reluctant_regex("cb+a+", Word{'d'}, &alphabet, ReplaceMode::All);
		check_replaced(all, "cba", "d");
		check_replaced(all, "cbbaa", "da");
		check_replaced(all, "cbacba", "dd");
		check_replaced(all, "ccbaab", "cdab");
		check_replaced(all, "bcb", "bcb");
		const Nft single = replace_reluctant_regex("cb+a+", Word{'d'}, &alphabet, ReplaceMode::Single);
		check_replaced(single, "cbacba", "dcba");
		check_replaced(single, "bcb", "bcb");
	}

	SECTION("regex ab+a+") {
		const Nft all = replace_reluctant_regex("ab+a+", Word{'d'}, &alphabet, ReplaceMode::All);
		check_replaced(all, "aba", "d");
		check_replaced(all, "abbaa", "da");
		// The next match does not start inside of the last one.
		check_replaced(all, "ababa", "dba");
		check_replaced(all, "abaaba", "dd");
		check_replaced(all, "aabac", "adc");
		check_replaced(all, "abca", "abca");
		const Nft single = replace_reluctant_regex("ab+a+", Word{'d'}, &alphabet, ReplaceMode::Single);
		check_replaced(single, "abaaba", "daba");
	}

	SECTION("regex a+b+c") {
		const Nft all = replace_reluctant_regex("a+b+c", Word{'d'}, &alphabet, ReplaceMode::All);
		check_replaced(all, "abc", "d");
		check_replaced(all, "abbccc", "dcc");
		// Of the two matches with the same end, the one that starts first is replaced.
		check_replaced(all, "aabc", "d");
		check_replaced(all, "bc", "bc");
		check_replaced(all, "aabbbabc", "aabbbd");
		check_replaced(all, "aabbbcabc", "dd");
		const Nft single = replace_reluctant_regex("a+b+c", Word{'d'}, &alphabet, ReplaceMode::Single);
		check_replaced(single, "aabbbcabc", "dabc");
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex(): shortest matches") {
	const EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("nothing is read after a match - issue #795") {
		for (const char* const regex : {"a", "(a|b)*c(a|b)", "cb+a+"}) {
			CAPTURE(regex);
			for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
				const Nft nft = replace_reluctant_regex(regex, Word{'d'}, &alphabet, mode);
				CHECK(Nft{nft}.trim().num_of_states() == nft.num_of_states());
			}
		}
		check_replaced(replace_reluctant_regex("a", Word{'d'}, &alphabet, ReplaceMode::All), "aa", "dd");
		check_replaced(replace_reluctant_regex("a", Word{'d'}, &alphabet, ReplaceMode::Single), "aa", "da");
		check_replaced(replace_reluctant_regex("(a|b)*c(a|b)", Word{'d'}, &alphabet, ReplaceMode::All), "abcaa", "da");
		check_replaced(replace_reluctant_regex("cb+a+", Word{'d'}, &alphabet, ReplaceMode::All), "cbaa", "da");
	}

	SECTION("symbols outside the alphabet are dropped") {
		const Nft nft = replace_reluctant_regex("a(d|b)", Word{'c'}, &alphabet, ReplaceMode::All);
		check_replaced(nft, "aabb", "acb");
		CHECK(nft.apply(word("ad")).is_lang_empty());
		CHECK(Nft{nft}.trim().num_of_states() == nft.num_of_states());
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex(): replacements") {
	const EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("all 'cb+a+' replaced with 'ddd'") {
		const Nft nft = replace_reluctant_regex("cb+a+", Word{'d', 'd', 'd'}, &alphabet, ReplaceMode::All);
		check_replaced(nft, "acbab", "adddb");
	}

	SECTION("all 'a' replaced with 'f': no isolated state - issue #568") {
		const EnumAlphabet alphabet_af{'a', 'f'};
		const Nft nft = replace_reluctant_regex("a", Word{'f'}, &alphabet_af, ReplaceMode::All);
		CHECK(Nft{nft}.trim().num_of_states() == nft.num_of_states());
		check_replaced(nft, "a", "f");
		check_replaced(nft, "aa", "ff");
		check_replaced(nft, "faa", "fff");
	}

	SECTION("single 'a+b+c' replaced with '' (empty string)") {
		const Nft nft = replace_reluctant_regex("a+b+c", Word{}, &alphabet, ReplaceMode::Single);
		check_replaced(nft, "aaabbccbac", "cbac");
		check_replaced(nft, "aaabbccbababcabcb", "cbababcabcb");
	}

	SECTION("all 'a+b+c' replaced with 'd'") {
		const Nft nft = replace_reluctant_regex("a+b+c", Word{'d'}, &alphabet, ReplaceMode::All);
		check_replaced(nft, "aaabbccbac", "dcbac");
		check_replaced(nft, "aaabbccbababcabcb", "dcbabddb");
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_literal()") {
	Nft nft{};
	Nft expected{};
	EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("Flush an incomplete match after replacing a full match") {
		const Nft replace = replace_reluctant_literal(Word{'a', 'a', 'a', 'b'}, Word{'c'}, &alphabet);
		CHECK(
			nfa::are_equivalent(
				replace.apply(Word{'a', 'a'}).to_nfa_move(), nfa::builder::create_single_word_nfa(Word{'a', 'a'})
			)
		);
		CHECK(
			nfa::are_equivalent(
				replace.apply(Word{'a', 'a', 'a', 'b', 'a', 'a', 'a'}).to_nfa_move(),
				nfa::builder::create_single_word_nfa(Word{'c', 'a', 'a', 'a'})
			)
		);
	}

	SECTION("'' replace with 'abc' replace single") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{}, Word{'a', 'b', 'c'}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels({{'b', 'b'}, {'a', 'b', 'c', 'b', 'b'}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'b'}, {'a', 'b', 'c', 'a', 'b'}}));
	}

	SECTION("'' replace with 'abc' replace all") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{}, Word{'a', 'b', 'c'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels({{'b', 'b'}, {'b', 'b'}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'b'}, {'a', 'b'}}));
	}

	SECTION("'abcc' replace with 'a' replace all") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{'a', 'b', 'c', 'c'}, Word{'a'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels({{'a', 'b', 'c', 'c'}, {'a'}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'a', 'b', 'c', 'c'}, {'a', 'a'}}));
		CHECK(nft.is_in_lang_by_levels({{'c', 'a', 'b', 'c', 'c'}, {'c', 'a'}}));
		CHECK(nft.is_in_lang_by_levels({{'c', 'a', 'b', 'c', 'c', 'a'}, {'c', 'a', 'a'}}));
		CHECK(nft.is_in_lang_by_levels({{'c', 'a', 'b', 'c', 'c', 'a', 'a', 'b', 'c', 'c'}, {'c', 'a', 'a', 'a'}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'c', 'a', 'b', 'c', 'c', 'a', 'a', 'b', 'c', 'c'}, {'a', 'c', 'a', 'a', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'c', 'c', 'a', 'a', 'b', 'c', 'c', 'a'},
			 {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'a', 'a', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'b', 'c'}, {'a', 'b', 'c'}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'b', 'c'}, {'a', 'b', 'c'}}));
		CHECK(nft.is_in_lang_by_levels({{'c', 'c', 'c'}, {'c', 'c', 'c'}}));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q35\n%Levels q0:0 q1:0 q2:0 q3:0 q4:0 q5:1 q6:1 "
				"q7:1 q8:1 q9:1 q10:1 q11:0 q12:1 q13:1 q14:0 q15:1 q16:1 q17:0 q18:1 q19:0 q20:1 q21:1 q22:1 q23:0 "
				"q24:1 q25:0 q26:1 q27:1 q28:0 q29:1 q30:0 q31:1 q32:0 q33:1 q34:1 q35:0 q36:1 q37:1 q38:1 q39:1 q40:0 "
				"q41:1 q42:1 q43:0 q44:1 q45:0 q46:1\n%LevelsNum 2\nq0 97 q5\nq0 98 q6\nq0 99 q7\nq0 4294967295 "
				"q37\nq1 97 q8\nq1 98 q9\nq1 99 q10\nq1 4294967295 q38\nq2 97 q13\nq2 98 q16\nq2 99 q21\nq2 4294967295 "
				"q39\nq3 97 q22\nq3 98 q27\nq3 99 q34\nq3 4294967295 q42\nq4 4294967295 q36\nq5 4294967295 q1\nq6 98 "
				"q0\nq7 99 q0\nq8 97 q1\nq9 4294967295 q2\nq10 97 q11\nq11 4294967295 q12\nq12 99 q0\nq13 97 q14\nq14 "
				"4294967295 q15\nq15 98 q1\nq16 97 q17\nq17 4294967295 q18\nq18 98 q19\nq19 4294967295 q20\nq20 98 "
				"q0\nq21 4294967295 q3\nq22 97 q23\nq23 4294967295 q24\nq24 98 q25\nq25 4294967295 q26\nq26 99 q1\nq27 "
				"97 q28\nq28 4294967295 q29\nq29 98 q30\nq30 4294967295 q31\nq31 99 q32\nq32 4294967295 q33\nq33 98 "
				"q0\nq34 4294967295 q4\nq36 97 q0\nq37 4294967295 q35\nq38 97 q35\nq39 97 q40\nq40 4294967295 q41\nq41 "
				"98 q35\nq42 97 q43\nq43 4294967295 q44\nq44 98 q45\nq45 4294967295 q46\nq46 99 q35\n"
			)
		);
		check_same_images(nft, expected);
	}

	SECTION("'abcc' replace with 'bbb' replace single") {
		nft = replace_reluctant_literal(Word{'a', 'b', 'c', 'c'}, Word{'b', 'b', 'b'}, &alphabet, ReplaceMode::Single);
		check_replaced(nft, "aaabaaabccaabcc", "aaabaabbbaabcc");
		check_replaced(nft, "aaabaaabc", "aaabaaabc");
	}

	SECTION("'abcc' replace with 'dd' replace single") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{'a', 'b', 'c', 'c'}, Word{'d', 'd'}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'c', 'c', 'a', 'a', 'b', 'c', 'c', 'a'},
			 {'a', 'a', 'a', 'b', 'a', 'a', 'd', 'd', 'a', 'a', 'b', 'c', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'c'}, {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'c'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q5\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:0 "
				"q7:1 q8:1 q9:1 q10:1 q11:0 q12:1 q13:0 q14:1 q15:1 q16:1 q17:1 q18:0 q19:1 q20:0 q21:1 q22:1 q23:1 "
				"q24:1 q25:0 q26:1 q27:0 q28:1 q29:0 q30:1 q31:0 q32:1 q33:0 q34:1 q35:1 q36:1 q37:1 q38:0 q39:1 q40:0 "
				"q41:1 q42:0 q43:1 q44:0 q45:1 q46:0 q47:1 q48:0 q49:1 q50:0 q51:1 q52:0 q53:1\n%LevelsNum 2\nq0 97 "
				"q1\nq0 98 q2\nq0 99 q3\nq0 4294967295 q4\nq1 4294967295 q6\nq2 98 q0\nq3 99 q0\nq4 4294967295 q5\nq6 "
				"97 q7\nq6 98 q8\nq6 99 q9\nq6 4294967295 q10\nq7 97 q6\nq8 4294967295 q13\nq9 97 q11\nq10 97 q5\nq11 "
				"4294967295 q12\nq12 99 q0\nq13 97 q14\nq13 98 q15\nq13 99 q16\nq13 4294967295 q17\nq14 97 q52\nq15 97 "
				"q48\nq16 4294967295 q20\nq17 97 q18\nq18 4294967295 q19\nq19 98 q5\nq20 97 q21\nq20 98 q22\nq20 99 "
				"q23\nq20 4294967295 q24\nq21 97 q44\nq22 97 q38\nq23 4294967295 q29\nq24 97 q25\nq25 4294967295 "
				"q26\nq26 98 q27\nq27 4294967295 q28\nq28 99 q5\nq29 4294967295 q30\nq30 100 q31\nq31 4294967295 "
				"q32\nq32 100 q33\nq33 97 q34\nq33 98 q35\nq33 99 q36\nq33 4294967295 q37\nq34 97 q33\nq35 98 q33\nq36 "
				"99 q33\nq37 4294967295 q5\nq38 4294967295 q39\nq39 98 q40\nq40 4294967295 q41\nq41 99 q42\nq42 "
				"4294967295 q43\nq43 98 q0\nq44 4294967295 q45\nq45 98 q46\nq46 4294967295 q47\nq47 99 q6\nq48 "
				"4294967295 q49\nq49 98 q50\nq50 4294967295 q51\nq51 98 q0\nq52 4294967295 q53\nq53 98 q6\n"
			)
		);
		check_same_images(nft, expected);
	}

	SECTION("'aabac' replace with 'd' replace all") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{'a', 'a', 'b', 'a', 'c'}, Word{'d'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'a', 'a', 'a', 'b', 'a', 'd', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q5\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:0 "
				"q7:1 q8:1 q9:1 q10:1 q11:0 q12:1 q13:0 q14:1 q15:0 q16:1 q17:1 q18:1 q19:1 q20:0 q21:1 q22:0 q23:1 "
				"q24:0 q25:1 q26:0 q27:1 q28:1 q29:1 q30:1 q31:0 q32:1 q33:0 q34:1 q35:0 q36:1 q37:0 q38:1 q39:0 q40:1 "
				"q41:0 q42:1 q43:0 q44:1 q45:0 q46:1 q47:0 q48:1 q49:1 q50:1 q51:1 q52:0 q53:1 q54:0 q55:1 q56:0 q57:1 "
				"q58:0 q59:1 q60:0 q61:1 q62:0 q63:1 q64:0 q65:1 q66:0 q67:1 q68:0 q69:1 q70:0 q71:1\n%LevelsNum 2\nq0 "
				"97 q1\nq0 98 q2\nq0 99 q3\nq0 4294967295 q4\nq1 4294967295 q6\nq2 98 q0\nq3 99 q0\nq4 4294967295 "
				"q5\nq6 97 q7\nq6 98 q8\nq6 99 q9\nq6 4294967295 q10\nq7 4294967295 q15\nq8 97 q13\nq9 97 q11\nq10 97 "
				"q5\nq11 4294967295 q12\nq12 99 q0\nq13 4294967295 q14\nq14 98 q0\nq15 97 q16\nq15 98 q17\nq15 99 "
				"q18\nq15 4294967295 q19\nq16 97 q15\nq17 4294967295 q26\nq18 97 q22\nq19 97 q20\nq20 4294967295 "
				"q21\nq21 97 q5\nq22 4294967295 q23\nq23 97 q24\nq24 4294967295 q25\nq25 99 q0\nq26 97 q27\nq26 98 "
				"q28\nq26 99 q29\nq26 4294967295 q30\nq27 4294967295 q47\nq28 97 q41\nq29 97 q35\nq30 97 q31\nq31 "
				"4294967295 q32\nq32 97 q33\nq33 4294967295 q34\nq34 98 q5\nq35 4294967295 q36\nq36 97 q37\nq37 "
				"4294967295 q38\nq38 98 q39\nq39 4294967295 q40\nq40 99 q0\nq41 4294967295 q42\nq42 97 q43\nq43 "
				"4294967295 q44\nq44 98 q45\nq45 4294967295 q46\nq46 98 q0\nq47 97 q48\nq47 98 q49\nq47 99 q50\nq47 "
				"4294967295 q51\nq48 97 q68\nq49 97 q60\nq50 4294967295 q58\nq51 97 q52\nq52 4294967295 q53\nq53 97 "
				"q54\nq54 4294967295 q55\nq55 98 q56\nq56 4294967295 q57\nq57 97 q5\nq58 4294967295 q59\nq59 100 "
				"q0\nq60 4294967295 q61\nq61 97 q62\nq62 4294967295 q63\nq63 98 q64\nq64 4294967295 q65\nq65 97 "
				"q66\nq66 4294967295 q67\nq67 98 q0\nq68 4294967295 q69\nq69 97 q70\nq70 4294967295 q71\nq71 98 q15\n"
			)
		);
		check_same_images(nft, expected);
	}

	SECTION("drop all 'aabac'") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{'a', 'a', 'b', 'a', 'c'}, Word{}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a', 'a', 'b', 'a', 'c'}, {'a', 'a', 'a', 'b', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q5\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:0 "
				"q7:1 q8:1 q9:1 q10:1 q11:0 q12:1 q13:0 q14:1 q15:0 q16:1 q17:1 q18:1 q19:1 q20:0 q21:1 q22:0 q23:1 "
				"q24:0 q25:1 q26:0 q27:1 q28:1 q29:1 q30:1 q31:0 q32:1 q33:0 q34:1 q35:0 q36:1 q37:0 q38:1 q39:0 q40:1 "
				"q41:0 q42:1 q43:0 q44:1 q45:0 q46:1 q47:0 q48:1 q49:1 q50:1 q51:1 q52:0 q53:1 q54:0 q55:1 q56:0 q57:1 "
				"q58:0 q59:1 q60:0 q61:1 q62:0 q63:1 q64:0 q65:1 q66:0 q67:1 q68:0 q69:1 q70:0 q71:1\n%LevelsNum 2\nq0 "
				"97 q1\nq0 98 q2\nq0 99 q3\nq0 4294967295 q4\nq1 4294967295 q6\nq2 98 q0\nq3 99 q0\nq4 4294967295 "
				"q5\nq6 97 q7\nq6 98 q8\nq6 99 q9\nq6 4294967295 q10\nq7 4294967295 q15\nq8 97 q13\nq9 97 q11\nq10 97 "
				"q5\nq11 4294967295 q12\nq12 99 q0\nq13 4294967295 q14\nq14 98 q0\nq15 97 q16\nq15 98 q17\nq15 99 "
				"q18\nq15 4294967295 q19\nq16 97 q15\nq17 4294967295 q26\nq18 97 q22\nq19 97 q20\nq20 4294967295 "
				"q21\nq21 97 q5\nq22 4294967295 q23\nq23 97 q24\nq24 4294967295 q25\nq25 99 q0\nq26 97 q27\nq26 98 "
				"q28\nq26 99 q29\nq26 4294967295 q30\nq27 4294967295 q47\nq28 97 q41\nq29 97 q35\nq30 97 q31\nq31 "
				"4294967295 q32\nq32 97 q33\nq33 4294967295 q34\nq34 98 q5\nq35 4294967295 q36\nq36 97 q37\nq37 "
				"4294967295 q38\nq38 98 q39\nq39 4294967295 q40\nq40 99 q0\nq41 4294967295 q42\nq42 97 q43\nq43 "
				"4294967295 q44\nq44 98 q45\nq45 4294967295 q46\nq46 98 q0\nq47 97 q48\nq47 98 q49\nq47 99 q50\nq47 "
				"4294967295 q51\nq48 97 q68\nq49 97 q60\nq50 4294967295 q58\nq51 97 q52\nq52 4294967295 q53\nq53 97 "
				"q54\nq54 4294967295 q55\nq55 98 q56\nq56 4294967295 q57\nq57 97 q5\nq58 4294967295 q59\nq59 "
				"4294967295 q0\nq60 4294967295 q61\nq61 97 q62\nq62 4294967295 q63\nq63 98 q64\nq64 4294967295 "
				"q65\nq65 97 q66\nq66 4294967295 q67\nq67 98 q0\nq68 4294967295 q69\nq69 97 q70\nq70 4294967295 "
				"q71\nq71 98 q15\n"
			)
		);
		check_same_images(nft, expected);
	}

	SECTION("drop single 'aabac'") {
		nft = applications::strings::replace::replace_reluctant_literal(
			Word{'a', 'a', 'b', 'a', 'c'}, Word{}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a', 'a', 'b', 'a', 'c'},
			 {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q5\n%Levels q0:0 q1:1 q2:1 q3:1 q4:1 q5:0 q6:0 "
				"q7:1 q8:1 q9:1 q10:1 q11:0 q12:1 q13:0 q14:1 q15:0 q16:1 q17:1 q18:1 q19:1 q20:0 q21:1 q22:0 q23:1 "
				"q24:0 q25:1 q26:0 q27:1 q28:1 q29:1 q30:1 q31:0 q32:1 q33:0 q34:1 q35:0 q36:1 q37:0 q38:1 q39:0 q40:1 "
				"q41:0 q42:1 q43:0 q44:1 q45:0 q46:1 q47:0 q48:1 q49:1 q50:1 q51:1 q52:0 q53:1 q54:0 q55:1 q56:0 q57:1 "
				"q58:0 q59:1 q60:0 q61:1 q62:1 q63:1 q64:1 q65:0 q66:1 q67:0 q68:1 q69:0 q70:1 q71:0 q72:1 q73:0 q74:1 "
				"q75:0 q76:1\n%LevelsNum 2\nq0 97 q1\nq0 98 q2\nq0 99 q3\nq0 4294967295 q4\nq1 4294967295 q6\nq2 98 "
				"q0\nq3 99 q0\nq4 4294967295 q5\nq6 97 q7\nq6 98 q8\nq6 99 q9\nq6 4294967295 q10\nq7 4294967295 "
				"q15\nq8 97 q13\nq9 97 q11\nq10 97 q5\nq11 4294967295 q12\nq12 99 q0\nq13 4294967295 q14\nq14 98 "
				"q0\nq15 97 q16\nq15 98 q17\nq15 99 q18\nq15 4294967295 q19\nq16 97 q15\nq17 4294967295 q26\nq18 97 "
				"q22\nq19 97 q20\nq20 4294967295 q21\nq21 97 q5\nq22 4294967295 q23\nq23 97 q24\nq24 4294967295 "
				"q25\nq25 99 q0\nq26 97 q27\nq26 98 q28\nq26 99 q29\nq26 4294967295 q30\nq27 4294967295 q47\nq28 97 "
				"q41\nq29 97 q35\nq30 97 q31\nq31 4294967295 q32\nq32 97 q33\nq33 4294967295 q34\nq34 98 q5\nq35 "
				"4294967295 q36\nq36 97 q37\nq37 4294967295 q38\nq38 98 q39\nq39 4294967295 q40\nq40 99 q0\nq41 "
				"4294967295 q42\nq42 97 q43\nq43 4294967295 q44\nq44 98 q45\nq45 4294967295 q46\nq46 98 q0\nq47 97 "
				"q48\nq47 98 q49\nq47 99 q50\nq47 4294967295 q51\nq48 97 q73\nq49 97 q65\nq50 4294967295 q58\nq51 97 "
				"q52\nq52 4294967295 q53\nq53 97 q54\nq54 4294967295 q55\nq55 98 q56\nq56 4294967295 q57\nq57 97 "
				"q5\nq58 4294967295 q59\nq59 4294967295 q60\nq60 97 q61\nq60 98 q62\nq60 99 q63\nq60 4294967295 "
				"q64\nq61 97 q60\nq62 98 q60\nq63 99 q60\nq64 4294967295 q5\nq65 4294967295 q66\nq66 97 q67\nq67 "
				"4294967295 q68\nq68 98 q69\nq69 4294967295 q70\nq70 97 q71\nq71 4294967295 q72\nq72 98 q0\nq73 "
				"4294967295 q74\nq74 97 q75\nq75 4294967295 q76\nq76 98 q15\n"
			)
		);
		check_same_images(nft, expected);
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_single_symbol()") {
	Nft nft{};
	Nft expected{};
	EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("'a' replace with 'b' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_single_symbol('a', 'd', &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'d', 'd', 'd', 'b', 'd', 'd', 'd', 'b', 'd', 'c', 'd'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'d', 'd', 'd', 'b', 'd', 'd', 'd', 'b', 'd', 'd'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n%Levels q0:0 q1:1 q2:1 q3:1\n%LevelsNum 2\nq0 "
				"97 q1\nq0 98 q2\nq0 99 q3\nq1 100 q0\nq2 98 q0\nq3 99 q0\n"
			)
		);
		CHECK(nft::are_equivalent(nft, expected));

		// Use replace symbol with literal containing a single symbol.
		nft = applications::strings::replace::replace_reluctant_single_symbol(
			'a', Word{'d'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'d', 'd', 'd', 'b', 'd', 'd', 'd', 'b', 'd', 'c', 'd'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'d', 'd', 'd', 'b', 'd', 'd', 'd', 'b', 'd', 'd'}}
		));
		CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("'a' replace with 'b' replace single") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_single_symbol('a', 'd', &alphabet, ReplaceMode::Single);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'d', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'d', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q4\n%Levels q0:0 q1:1 q2:1 q3:1 q4:0 q5:1 q6:1 "
				"q7:1\n%LevelsNum 2\nq0 97 q1\nq0 98 q2\nq0 99 q3\nq1 100 q4\nq2 98 q0\nq3 99 q0\nq4 97 q5\nq4 98 "
				"q6\nq4 99 q7\nq5 97 q4\nq6 98 q4\nq7 99 q4\n"
			)
		);
		CHECK(nft::are_equivalent(nft, expected));

		// Use replace symbol with literal containing a single symbol.
		nft = applications::strings::replace::replace_reluctant_single_symbol(
			'a', Word{'d'}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'d', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'d', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'b', 'b', 'b', 'b', 'a', 'a', 'a', 'b', 'a', 'a'}, {'b', 'b', 'b', 'b', 'd', 'a', 'a', 'b', 'a', 'a'}}
		));
		CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("'a' replace with 'bb' replace all") {
		nft = applications::strings::replace::replace_reluctant_single_symbol(
			'a', Word{'b', 'b'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'c', 'b', 'b'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}, {'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n%Levels q0:0 q1:1 q2:1 q3:1 q4:0 "
				"q5:1\n%LevelsNum 2\nq0 97 q1\nq0 98 q2\nq0 99 q3\nq1 98 q4\nq2 98 q0\nq3 99 q0\nq4 4294967295 q5\nq5 "
				"98 q0\n"
			)
		);
		CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop all 'a'") {
		nft = applications::strings::replace::replace_reluctant_single_symbol('a', Word{}, &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels({{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'b', 'b', 'c'}}));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}, {'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0\n%Levels q0:0 q1:1 q2:1 q3:1\n%LevelsNum 2\nq0 "
				"97 q1\nq0 98 q2\nq0 99 q3\nq1 4294967295 q0\nq2 98 q0\nq3 99 q0\n"
			)
		);
		CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop single 'a'") {
		nft = applications::strings::replace::replace_reluctant_single_symbol(
			'a', Word{}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}, {'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b', 'b'}}
		));
		expected = nft::builder::parse_from_mata(
			std::string(
				"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q0 q4\n%Levels q0:0 q1:1 q2:1 q3:1 q4:0 q5:1 q6:1 "
				"q7:1\n%LevelsNum 2\nq0 97 q1\nq0 98 q2\nq0 99 q3\nq1 4294967295 q4\nq2 98 q0\nq3 99 q0\nq4 97 q5\nq4 "
				"98 q6\nq4 99 q7\nq5 97 q4\nq6 98 q4\nq7 99 q4\n"
			)
		);
		CHECK(nft::are_equivalent(nft, expected));
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex()") {
	Nft nft{};
	Nft expected{};
	EnumAlphabet alphabet{'a', 'b', 'c'};

	SECTION("'' replace with 'abc' replace single") {
		nft = applications::strings::replace::replace_reluctant_regex(
			"a*", Word{'b', 'b', 'b'}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels({{'a', 'b', 'b'}, {'b', 'b', 'b', 'a', 'b', 'b'}}));
		CHECK(nft.is_in_lang_by_levels({{'c', 'c'}, {'b', 'b', 'b', 'c', 'c'}}));
	}

	SECTION("'' replace with 'abc' replace all") {
		nft = applications::strings::replace::replace_reluctant_regex(
			"a*", Word{'a', 'b', 'c'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels({{'b', 'b'}, {'b', 'b'}}));
		CHECK(nft.is_in_lang_by_levels({{'a', 'a', 'b'}, {'a', 'b', 'c', 'a', 'b', 'c', 'b'}}));
	}

	SECTION("'a+b+c' replace with 'dd' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex(
			"a+b+c", Word{'d', 'd'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'b', 'c', 'c', 'a', 'a'},
			 {'a', 'a', 'a', 'b', 'd', 'd', 'c', 'a', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'c', 'a', 'a', 'a', 'b', 'b', 'a', 'a', 'b', 'c'},
			 {'d', 'd', 'a', 'a', 'a', 'b', 'b', 'd', 'd'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'c', 'a', 'a', 'a', 'b', 'b', 'a', 'a', 'b', 'c', 'c', 'a', 'b', 'a', 'c'},
			 {'d', 'd', 'a', 'a', 'a', 'b', 'b', 'd', 'd', 'c', 'a', 'b', 'a', 'c'}}
		));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("'a' replace with 'd' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex("a", Word{'d'}, &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'d', 'd', 'd', 'b', 'd', 'd', 'd', 'b', 'd', 'c', 'd'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop 'a' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex("a", Word{}, &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels({{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'b', 'b', 'c'}}));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop 'a' replace single") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex("a", Word{}, &alphabet, ReplaceMode::Single);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop 'a+b' replace single") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex("a+b", Word{}, &alphabet, ReplaceMode::Single);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("drop 'a+b' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex("a+b", Word{}, &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels({{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'a', 'c', 'a'}}));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("replace 'a+b' with 'dd' replace all") {
		// Use replace symbol with symbol.
		nft =
			applications::strings::replace::replace_reluctant_regex("a+b", Word{'d', 'd'}, &alphabet, ReplaceMode::All);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'d', 'd', 'd', 'd', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("replace 'a+b' with 'dd' replace single") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex(
			"a+b", Word{'d', 'd'}, &alphabet, ReplaceMode::Single
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}, {'d', 'd', 'a', 'a', 'a', 'b', 'a', 'c', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("replace 'a*b*c' with 'dd' replace all") {
		// Use replace symbol with symbol.
		nft = applications::strings::replace::replace_reluctant_regex(
			"a*b*c", Word{'d', 'd'}, &alphabet, ReplaceMode::All
		);
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'a', 'c', 'a'},
			 {'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'd', 'd', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'a', 'a', 'a', 'b', 'c', 'a'}, {'a', 'a', 'a', 'b', 'd', 'd', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'a', 'a', 'a', 'b', 'c', 'a', 'a', 'a', 'b', 'c', 'a'}, {'d', 'd', 'd', 'd', 'a'}}
		));
		CHECK(nft.is_in_lang_by_levels({{}, {}}));
		//        expected = nft::builder::parse_from_mata(std::string(
		//        ));
		//        CHECK(nft::are_equivalent(nft, expected));
	}

	SECTION("bugfix: replace from Noodler") {
		nfa::Nfa regex = nfa::builder::parse_from_mata(
			std::string(
				"@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q7\nq0 60 q1\nq1 83 q2\nq2 67 q3\nq3 82 q4\nq4 73 "
				"q5\nq5 80 q6\nq6 84 q7\nq7 48 q7\nq7 49 q7\nq7 50 q7\nq7 51 q7\nq7 52 q7\nq7 53 q7\nq7 54 q7\nq7 55 "
				"q7\nq7 56 q7\nq7 57 q7\nq7 60 q7\nq7 66 q7\nq7 67 q7\nq7 68 q7\nq7 69 q7\nq7 70 q7\nq7 71 q7\nq7 72 "
				"q7\nq7 73 q7\nq7 74 q7\nq7 75 q7\nq7 76 q7\nq7 78 q7\nq7 79 q7\nq7 80 q7\nq7 82 q7\nq7 83 q7\nq7 84 "
				"q7\nq7 86 q7\nq7 87 q7\nq7 92 q7\nq7 97 q7\nq7 98 q7\nq7 99 q7\nq7 100 q7\nq7 101 q7\nq7 102 q7\nq7 "
				"103 q7\nq7 104 q7\nq7 105 q7\nq7 106 q7\nq7 107 q7\nq7 108 q7\nq7 109 q7\nq7 110 q7\nq7 112 q7\nq7 "
				"114 q7\nq7 115 q7\nq7 116 q7\nq7 119 q7\nq7 120 q7\nq7 121 q7\nq7 196608 q7\n"
			)
		);
		mata::Word replacement{66, 76, 79, 67, 75, 69, 68};
		alphabet = mata::EnumAlphabet{48,  49,	50,	 51,  52,  53,	54,	 55,  56,  57,	60,		66,	 67,  68,
									  69,  70,	71,	 72,  73,  74,	75,	 76,  78,  79,	80,		82,	 83,  84,
									  86,  87,	92,	 97,  98,  99,	100, 101, 102, 103, 104,	105, 106, 107,
									  108, 109, 110, 112, 114, 115, 116, 119, 120, 121, 196'608};
		nft = applications::strings::replace::replace_reluctant_regex(regex, replacement, &alphabet, ReplaceMode::All);

		CHECK(nft.is_in_lang_by_levels(
			{{'<', 'S', 'C', 'R', 'I', 'P', 'T', '<', '<', '<', '<'},
			 {'B', 'L', 'O', 'C', 'K', 'E', 'D', '<', '<', '<', '<'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'<', '<', 'S', 'C', 'R', 'I', 'P', 'T', '<', '<', '<', '<'},
			 {'<', 'B', 'L', 'O', 'C', 'K', 'E', 'D', '<', '<', '<', '<'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'<', 'S', '<', 'S', 'C', 'R', 'I', 'P', 'T', '<', '<', '<', '<'},
			 {'<', 'S', 'B', 'L', 'O', 'C', 'K', 'E', 'D', '<', '<', '<', '<'}}
		));
		CHECK(nft.is_in_lang_by_levels(
			{{'<', 'S', '<', 'S', 'C', 'R', 'I', 'P', 'T', 'T', 'T', '<', '<'},
			 {'<', 'S', 'B', 'L', 'O', 'C', 'K', 'E', 'D', 'T', 'T', '<', '<'}}
		));
		CHECK(!nft.is_in_lang_by_levels(
			{{'<', 'S', '<', 'S', 'C', 'R', 'I', 'P', 'T', 'T', 'T', '<', '<'},
			 {'<', 'S', 'B', 'L', 'O', 'C', 'K', 'E', 'D', 'T', '<', '<'}}
		));
		CHECK(!nft.is_in_lang_by_levels(
			{{'<', 's', '<', 's', 'c', 'r', 'i', 'p', 't', 't', 't', '<', '<'},
			 {'<', 's', 'B', 'L', 'O', 'C', 'K', 'E', 'D', 't', 't', '<', '<'}}
		));
	}
}

TEST_CASE("mata::applications::strings::replace: symbol outside the alphabet (#764)") {
	EnumAlphabet alphabet{'a', 'b'};
	const Symbol missing{'z'};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		CHECK_THROWS_AS(create_identity_with_single_symbol_replace(&alphabet, missing, 'c', mode), std::runtime_error);
		CHECK_THROWS_AS(
			create_identity_with_single_symbol_replace(&alphabet, missing, Word{'c'}, mode), std::runtime_error
		);
		CHECK_THROWS_AS(replace_reluctant_single_symbol(missing, 'c', &alphabet, mode), std::runtime_error);
		CHECK_THROWS_AS(replace_reluctant_single_symbol(missing, Word{'c'}, &alphabet, mode), std::runtime_error);
	}
	CHECK_NOTHROW(replace_reluctant_single_symbol('a', 'b', &alphabet, ReplaceMode::All));
}

TEST_CASE("mata::applications::strings::replace: marker in the alphabet") {
	const EnumAlphabet alphabet{'a', 'b', 'c'};
	const Word replacement{'c', 'a'};
	const nfa::Nfa aut{nfa::builder::create_from_regex("ab+")};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		// Another symbol is the marker then.
		CHECK(
			nft::are_equivalent(
				replace_reluctant_regex(aut, replacement, &alphabet, mode, 'b'),
				replace_reluctant_regex(aut, replacement, &alphabet, mode)
			)
		);
		CHECK(
			nft::are_equivalent(
				replace_reluctant_literal(Word{'a', 'b'}, replacement, &alphabet, mode, 'a'),
				replace_reluctant_literal(Word{'a', 'b'}, replacement, &alphabet, mode)
			)
		);
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex() with a nondeterministic automaton") {
	const EnumAlphabet alphabet{'a', 'b'};
	nfa::Nfa aut{4};
	aut.initial = {0, 2};
	aut.final = {1, 3};
	aut.delta.add(0, 'a', 0);
	aut.delta.add(0, 'a', 1);
	aut.delta.add(2, 'a', 3);
	aut.delta.add(3, 'b', 3);
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		const Nft nft{replace_reluctant_regex(aut, Word{'b'}, &alphabet, mode)};
		CHECK(nft::are_equivalent(nft, replace_reluctant_regex(nfa::determinize(aut), Word{'b'}, &alphabet, mode)));
		CHECK(nft.is_in_lang_by_levels({{'a', 'b'}, {'b', 'b'}}));
		CHECK(!nft.is_in_lang_by_levels({{'a', 'b'}, {'b'}}));
	}
}

TEST_CASE("mata::applications::strings::replace: unknown mode") {
	const EnumAlphabet alphabet{'a'};
	constexpr auto UNKNOWN{static_cast<ReplaceMode>(7)};
	CHECK_THROWS_AS(replace_reluctant_single_symbol('a', 'a', &alphabet, UNKNOWN), std::runtime_error);
	CHECK_THROWS_AS(replace_reluctant_literal(Word{'a'}, Word{}, &alphabet, UNKNOWN), std::runtime_error);
	CHECK_THROWS_AS(replace_reluctant_regex("a", Word{}, &alphabet, UNKNOWN), std::runtime_error);
}
