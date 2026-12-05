/** @file
 * @brief Differential tests of the interval replace transducers against the replace transducers over widened
 *  alphabets.
 */

#include <random>
#include <set>
#include <stdexcept>
#include <string>
#include <tuple>
#include <vector>

#include <catch2/catch_test_macros.hpp>

#include "mata/alphabet.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"

using namespace mata;
using namespace mata::applications::strings::replace;
using mata::nfaintv::Interval;
using mata::nfaintv::NfaIntv;
using mata::nftintv::NftIntv;

namespace {
std::vector<Symbol> symbols_of(const std::vector<Interval>& alphabet) {
	std::vector<Symbol> symbols{};
	for (const Interval interval : alphabet) {
		for (uint64_t symbol{interval.lo}; symbol <= interval.hi; ++symbol) {
			symbols.push_back(static_cast<Symbol>(symbol));
		}
	}
	return symbols;
}

EnumAlphabet enum_alphabet(const std::vector<Interval>& alphabet) {
	const std::vector<Symbol> symbols{symbols_of(alphabet)};
	return EnumAlphabet{utils::OrdVector<Symbol>{symbols}};
}

/**
 * @brief The outputs of the two-level @p transducer for the input @p word, at most @p max_output long.
 *
 * Enumerates runs directly: a transition between level-zero states is a RepeatSymbol jump writing its symbol on both
 *  levels; otherwise a level-zero symbol is read and the following level-one symbol is written. @c EPSILON is
 *  nothing on its level. @c nft::Nft::apply() is not used: it loses the copy of RepeatSymbol jumps.
 */
std::set<Word> run_outputs(const nft::Nft& transducer, const Word& word, const size_t max_output) {
	using Configuration = std::tuple<State, size_t, Word>;
	std::set<Configuration> seen{};
	std::vector<Configuration> stack{};
	std::set<Word> outputs{};
	const auto push = [&](const State state, const size_t position, Word output) {
		if (output.size() > max_output) { return; }
		Configuration configuration{state, position, std::move(output)};
		if (seen.insert(configuration).second) { stack.push_back(std::move(configuration)); }
	};
	for (const State initial : transducer.initial) { push(initial, 0, {}); }
	while (!stack.empty()) {
		const auto [state, position, output]{std::move(stack.back())};
		stack.pop_back();
		if (transducer.levels[state] != 0) { throw std::logic_error("a run reached level one between steps"); }
		if (position == word.size() && transducer.final.contains(state)) { outputs.insert(output); }
		for (const nfa::SymbolPost& symbol_post : transducer.delta[state]) {
			const Symbol read{symbol_post.symbol};
			size_t next_position{position};
			if (read != EPSILON) {
				if (position == word.size() || word[position] != read) { continue; }
				++next_position;
			}
			for (const State middle : symbol_post.targets) {
				if (transducer.levels[middle] == 0) {
					Word next_output{output};
					if (read != EPSILON) { next_output.push_back(read); }
					push(middle, next_position, std::move(next_output));
					continue;
				}
				if (transducer.levels[middle] != 1) { throw std::logic_error("a two-level NFT has another level"); }
				for (const nfa::SymbolPost& written : transducer.delta[middle]) {
					for (const State target : written.targets) {
						Word next_output{output};
						if (written.symbol != EPSILON) { next_output.push_back(written.symbol); }
						push(target, next_position, std::move(next_output));
					}
				}
			}
		}
	}
	return outputs;
}

/// Checks that @p expected and @p actual map every word over @p symbols up to @p max_length to the same outputs.
void check_same_images(
	const nft::Nft& expected, const NftIntv& actual, const std::vector<Symbol>& symbols, const size_t max_length
) {
	REQUIRE(actual.levels.num_of_levels == 2);
	const nft::Nft widened{actual.to_nft()};
	std::vector<Word> layer{Word{}};
	size_t num_of_words{0};
	std::vector<Word> mismatches{};
	size_t num_of_non_functional{0};
	for (size_t length{0}; length <= max_length; ++length) {
		std::vector<Word> next_layer{};
		for (const Word& word : layer) {
			++num_of_words;
			const size_t max_output{4 * (length + 2)};
			const std::set<Word> expected_outputs{run_outputs(expected, word, max_output)};
			// Replace is a total function, so a vacuous comparison of empty images cannot pass unnoticed.
			if (expected_outputs.size() != 1) { ++num_of_non_functional; }
			if (expected_outputs != run_outputs(widened, word, max_output)) { mismatches.push_back(word); }
			if (length == max_length) { continue; }
			for (const Symbol symbol : symbols) {
				next_layer.push_back(word);
				next_layer.back().push_back(symbol);
			}
		}
		layer = std::move(next_layer);
	}
	INFO("words checked: " << num_of_words);
	CHECK(num_of_non_functional == 0);
	std::string first{};
	if (!mismatches.empty()) {
		for (const Symbol symbol : mismatches.front()) { first += std::to_string(symbol) + " "; }
	}
	INFO("first mismatching input: " << first);
	CHECK(mismatches.empty());
}

/// The single output of @p transducer for @p word.
Word output_of(const NftIntv& transducer, const Word& word) {
	const std::set<Word> words{run_outputs(transducer.to_nft(), word, 4 * word.size() + 8)};
	REQUIRE(words.size() == 1);
	return *words.begin();
}

Word to_word(const std::string& string) { return Word{string.begin(), string.end()}; }

/// Does every jump stay on level zero, and does every other edge alternate between the two levels?
bool has_replace_shape(const NftIntv& transducer) {
	for (const nfaintv::IntervalTransition& transition : transducer.delta.transitions()) {
		const nft::Level source_level{transducer.levels[transition.source]};
		const nft::Level target_level{transducer.levels[transition.target]};
		if (source_level == 1 && (target_level != 0 || transition.interval.lo != transition.interval.hi)) {
			return false;
		}
		if (source_level == 0 && target_level == 0 && transition.interval.is_epsilon()) { return false; }
	}
	return true;
}

const std::vector<Interval> SMALL_ALPHABET{{'0', '1'}, {'a', 'c'}};
} // namespace

TEST_CASE("mata::applications::strings::replace::create_identity() over intervals") {
	const std::vector<Interval> alphabet{{0, 3}, {10, 10}, {20, 0x2'FF'FF}};
	const NftIntv identity{create_identity(alphabet)};
	CHECK(identity.num_of_states() == 1);
	CHECK(identity.delta.num_of_transitions() == alphabet.size());
	CHECK(identity.levels.num_of_levels == 2);
	CHECK(create_identity(alphabet, 3).levels.num_of_levels == 3);

	const std::vector<Interval> small{{0, 3}, {10, 10}};
	const EnumAlphabet small_enum{enum_alphabet(small)};
	CHECK(nft::are_equivalent(create_identity(small).to_nft(), create_identity(&small_enum)));
	CHECK(nft::are_equivalent(create_identity(small, 3).to_nft(), create_identity(&small_enum, 3)));
	CHECK(create_identity(std::vector<Interval>{}).delta.num_of_transitions() == 0);

	CHECK_THROWS_AS(create_identity(std::vector<Interval>{{3, 5}, {5, 6}}), std::invalid_argument);
	CHECK_THROWS_AS(create_identity(std::vector<Interval>{{3, EPSILON}}), std::invalid_argument);
	CHECK_THROWS_AS(create_identity(std::vector<Interval>{Interval{nfaintv::DONT_CARE}}), std::invalid_argument);
	CHECK_THROWS_AS(create_identity(small, 0), std::invalid_argument);
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_literal() over intervals") {
	const EnumAlphabet enum_alph{enum_alphabet(SMALL_ALPHABET)};
	const std::vector<Symbol> symbols{symbols_of(SMALL_ALPHABET)};
	const std::vector<Word> literals{
		{},
		to_word("a"),
		to_word("ab"),
		to_word("aab"),
		to_word("aaa"),
		to_word("abab"),
		to_word("aba"),
		to_word("a0b"),
		to_word("az"),
		to_word("za")
	};
	const std::vector<Word> replacements{{}, to_word("c"), to_word("xyz"), to_word("aa")};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		for (const Word& literal : literals) {
			for (const Word& replacement : replacements) {
				INFO(
					"literal " << std::string(literal.begin(), literal.end()) << ", replacement "
							   << std::string(replacement.begin(), replacement.end()) << ", single "
							   << (mode == ReplaceMode::Single)
				);
				const NftIntv actual{replace_reluctant_literal(literal, replacement, SMALL_ALPHABET, mode)};
				CHECK(has_replace_shape(actual));
				check_same_images(
					replace_reluctant_literal(literal, replacement, &enum_alph, mode), actual, symbols, 5
				);
			}
		}
	}

	SECTION("semantics") {
		const NftIntv aab{replace_reluctant_literal(to_word("aab"), to_word("X"), SMALL_ALPHABET)};
		CHECK(output_of(aab, to_word("aaab")) == to_word("aX"));
		CHECK(output_of(aab, to_word("aabaab")) == to_word("XX"));
		CHECK(output_of(aab, to_word("aa")) == to_word("aa"));
		const NftIntv aaa{replace_reluctant_literal(to_word("aaa"), {}, SMALL_ALPHABET)};
		CHECK(output_of(aaa, to_word("aaaaa")) == to_word("aa"));
		const NftIntv first{
			replace_reluctant_literal(to_word("ab"), to_word("c"), SMALL_ALPHABET, ReplaceMode::Single)
		};
		CHECK(output_of(first, to_word("abab")) == to_word("cab"));
		const NftIntv prepend{replace_reluctant_literal({}, to_word("c"), SMALL_ALPHABET, ReplaceMode::Single)};
		CHECK(output_of(prepend, to_word("ab")) == to_word("cab"));
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_literal() over intervals, randomized") {
	std::mt19937 rng{20'261'205};
	const std::vector<Interval> alphabet{{'a', 'b'}, {'d', 'e'}};
	const EnumAlphabet enum_alph{enum_alphabet(alphabet)};
	const std::vector<Symbol> symbols{symbols_of(alphabet)};
	const std::string letters{"abcde"};
	const auto random_word = [&](const size_t max_length) {
		Word word(rng() % (max_length + 1));
		for (Symbol& symbol : word) { symbol = static_cast<Symbol>(letters[rng() % letters.size()]); }
		return word;
	};
	for (size_t round{0}; round < 100; ++round) {
		const Word literal{random_word(4)};
		const Word replacement{random_word(3)};
		const ReplaceMode mode{rng() % 2 == 0 ? ReplaceMode::All : ReplaceMode::Single};
		INFO("round " << round);
		check_same_images(
			replace_reluctant_literal(literal, replacement, &enum_alph, mode),
			replace_reluctant_literal(literal, replacement, alphabet, mode), symbols, 5
		);
	}
}

TEST_CASE("mata::applications::strings::replace single symbol over intervals") {
	const EnumAlphabet enum_alph{enum_alphabet(SMALL_ALPHABET)};
	const std::vector<Symbol> symbols{symbols_of(SMALL_ALPHABET)};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		for (const Word& replacement : {Word{}, to_word("b"), to_word("bxa")}) {
			check_same_images(
				create_identity_with_single_symbol_replace(&enum_alph, 'b', replacement, mode),
				create_identity_with_single_symbol_replace(SMALL_ALPHABET, 'b', replacement, mode), symbols, 5
			);
			check_same_images(
				replace_reluctant_single_symbol('0', replacement, &enum_alph, mode),
				replace_reluctant_single_symbol('0', replacement, SMALL_ALPHABET, mode), symbols, 5
			);
		}
		check_same_images(
			create_identity_with_single_symbol_replace(&enum_alph, 'a', 'z', mode),
			create_identity_with_single_symbol_replace(SMALL_ALPHABET, 'a', 'z', mode), symbols, 5
		);
		check_same_images(
			replace_reluctant_single_symbol('c', '1', &enum_alph, mode),
			replace_reluctant_single_symbol('c', '1', SMALL_ALPHABET, mode), symbols, 5
		);
	}
	CHECK_THROWS_AS(create_identity_with_single_symbol_replace(SMALL_ALPHABET, 'z', 'a'), std::runtime_error);
	const std::vector<Interval> wide{{0, 0x2'FF'FF}};
	const NftIntv wide_replace{create_identity_with_single_symbol_replace(wide, 'a', to_word("bc"))};
	CHECK(wide_replace.delta.num_of_transitions() <= 8);
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex() over intervals") {
	const EnumAlphabet enum_alph{enum_alphabet(SMALL_ALPHABET)};
	const std::vector<Symbol> symbols{symbols_of(SMALL_ALPHABET)};
	const std::vector<std::string> regexes{"a",		  "ab",	   "a+b",	   "a*",		 "[a-c]b", "(ab)*", "ab|ba",
										   "(a|b)*c", "[01]+", "a(0|1)*b", "aa",		 "b*a",	   "a?",	"aab",
										   "aaa",	  "zz",	   "[a-z]",	   "(a|1)(b|0)", "(a|b)*", "[ab]?c"};
	const std::vector<Word> replacements{{}, to_word("c"), to_word("xy")};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		for (const std::string& regex : regexes) {
			const nfa::Nfa dfa{nfa::determinize(nfa::builder::create_from_regex(regex, false))};
			const NfaIntv interval_dfa{NfaIntv::from_nfa(dfa)};
			for (const Word& replacement : replacements) {
				INFO(
					"regex " << regex << ", replacement " << std::string(replacement.begin(), replacement.end())
							 << ", single " << (mode == ReplaceMode::Single)
				);
				const NftIntv actual{replace_reluctant_regex(interval_dfa, replacement, SMALL_ALPHABET, mode)};
				CHECK(has_replace_shape(actual));
				check_same_images(
					replace_reluctant_regex(interval_dfa.to_nfa(), replacement, &enum_alph, mode), actual, symbols, 5
				);
			}
		}
	}

	SECTION("empty language") {
		NfaIntv empty{};
		empty.initial.insert(empty.add_state());
		empty.add_transition(0, Interval{'a', 'c'}, 0);
		for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
			const NftIntv actual{replace_reluctant_regex(empty, to_word("x"), SMALL_ALPHABET, mode)};
			check_same_images(create_identity(&enum_alph), actual, symbols, 4);
		}
	}

	SECTION("nondeterministic regex") {
		const NfaIntv nondeterministic{NfaIntv::from_nfa(nfa::builder::create_from_regex("(a|ab)(c|bcd)"))};
		for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
			check_same_images(
				replace_reluctant_regex(nfa::determinize(nondeterministic.to_nfa()), to_word("x"), &enum_alph, mode),
				replace_reluctant_regex(nondeterministic, to_word("x"), SMALL_ALPHABET, mode), symbols, 5
			);
		}
	}

	SECTION("semantics") {
		const NfaIntv digits{NfaIntv::from_nfa(nfa::determinize(nfa::builder::create_from_regex("[01]+")))};
		const NftIntv all{replace_reluctant_regex(digits, to_word("N"), SMALL_ALPHABET)};
		CHECK(output_of(all, to_word("a01b1")) == to_word("aNNbN"));
		const NftIntv single{replace_reluctant_regex(digits, to_word("N"), SMALL_ALPHABET, ReplaceMode::Single)};
		CHECK(output_of(single, to_word("a01b1")) == to_word("aN1b1"));
		const NfaIntv star{NfaIntv::from_nfa(nfa::determinize(nfa::builder::create_from_regex("a*")))};
		CHECK(
			output_of(
				replace_reluctant_regex(star, to_word("N"), SMALL_ALPHABET, ReplaceMode::Single), to_word("ab")
			) == to_word("Nab")
		);
		CHECK(output_of(replace_reluctant_regex(star, to_word("N"), SMALL_ALPHABET), to_word("aab")) == to_word("NNb"));
	}
}

TEST_CASE("mata::applications::strings::replace::replace_reluctant_regex() over intervals, randomized") {
	std::mt19937 rng{1'205};
	const std::vector<Interval> alphabet{{'a', 'b'}, {'d', 'e'}};
	const EnumAlphabet enum_alph{enum_alphabet(alphabet)};
	const std::vector<Symbol> symbols{symbols_of(alphabet)};
	const std::vector<Interval> labels{Interval{'a'}, Interval{'b'}, {'a', 'b'}, {'b', 'e'},
									   {'c', 'd'},	  {'e', 'z'},	 {0, 'a'}};
	for (size_t round{0}; round < 100; ++round) {
		NfaIntv regex{};
		const size_t num_of_states{1 + rng() % 4};
		for (size_t state{0}; state < num_of_states; ++state) { regex.add_state(); }
		regex.initial.insert(0);
		for (State state{0}; state < num_of_states; ++state) {
			if (rng() % 3 == 0) { regex.final.insert(state); }
			for (size_t edge{rng() % 3}; edge > 0; --edge) {
				regex.add_transition(state, labels[rng() % labels.size()], static_cast<State>(rng() % num_of_states));
			}
		}
		const Word replacement(rng() % 3, 'x');
		const ReplaceMode mode{rng() % 2 == 0 ? ReplaceMode::All : ReplaceMode::Single};
		INFO("round " << round);
		check_same_images(
			replace_reluctant_regex(nfa::determinize(regex.to_nfa()), replacement, &enum_alph, mode),
			replace_reluctant_regex(regex, replacement, alphabet, mode), symbols, 5
		);
	}
}

TEST_CASE("mata::applications::strings::replace over intervals keeps wide alphabets compressed") {
	const std::vector<Interval> wide{{0, 0x2'FF'FF}};
	const std::vector<Interval> ascii{{0, 127}};
	const Word literal{to_word("&#39;")};
	const Word replacement{to_word("'")};
	for (const ReplaceMode mode : {ReplaceMode::All, ReplaceMode::Single}) {
		const NftIntv wide_replace{replace_reluctant_literal(literal, replacement, wide, mode)};
		// O(n^2 d + n k + m) transitions for literal length n, d distinct literal symbols, k alphabet intervals and
		//  replacement length m: independent of the alphabet size.
		CHECK(
			wide_replace.delta.num_of_transitions() <=
			4 * (literal.size() + 1) * (literal.size() + 1) + 2 * replacement.size()
		);
		CHECK(
			wide_replace.delta.num_of_transitions() ==
			replace_reluctant_literal(literal, replacement, ascii, mode).delta.num_of_transitions()
		);
		CHECK(
			output_of(replace_reluctant_literal(literal, replacement, ascii, mode), to_word("a&#39;&#3;")) ==
			to_word("a'&#3;")
		);
	}

	const NfaIntv number{NfaIntv::from_nfa(nfa::determinize(nfa::builder::create_from_regex("[0-9]+;")))};
	const NftIntv wide_regex{replace_reluctant_regex(number, to_word("N"), wide)};
	CHECK(wide_regex.delta.num_of_transitions() <= 40);
	CHECK(
		wide_regex.delta.num_of_transitions() ==
		replace_reluctant_regex(number, to_word("N"), ascii).delta.num_of_transitions()
	);
	CHECK(output_of(replace_reluctant_regex(number, to_word("N"), ascii), to_word("a12;3")) == to_word("aN3"));
}
