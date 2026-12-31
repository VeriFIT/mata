/* nfa-strings.cc -- Operations on NFAs for string solving.
 */

#include "mata/applications/strings.hh"

#include <algorithm>
#include <cstdint>
#include <optional>
#include <set>
#include <utility>
#include <vector>

#include "../../ffi/bridge/words.hh"
#include "../../ffi/check.hh"
#include "../../ffi/words.hh"

using namespace mata::nfa;
using namespace mata::applications::strings;
using mata::ffi::WordWalk;

std::set<mata::Word> mata::applications::strings::get_shortest_words(const Nfa& nfa) {
	return WordWalk::over_shortest(nfa).collect();
}

std::set<mata::Word> ShortestWordsMap::get_shortest_words_from(const State state) const {
	return get_shortest_words_from(StateSet{state});
}

std::set<mata::Word> ShortestWordsMap::get_shortest_words_from(const StateSet& states) const {
	return WordWalk::over_shortest_from(aut_, states, distances_).collect();
}

std::optional<std::set<mata::Word>> mata::applications::strings::get_longest_words(const Nfa& nfa) {
	return WordWalk::over_longest(nfa).transform([](WordWalk words) { return words.collect(); });
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
namespace {
std::generator<mata::Word> generate_words(WordWalk words) {
	while (const auto word{words.next()}) { co_yield mata::Word{word->begin(), word->end()}; }
}
} // namespace
MATA_GENERATOR_COROUTINE_END

std::optional<std::generator<mata::Word>> mata::applications::strings::get_longest_words_lazy(const Nfa& nfa) {
	return WordWalk::over_longest(nfa).transform([](WordWalk words) { return generate_words(std::move(words)); });
}
#endif

std::set<mata::Symbol> mata::applications::strings::get_accepted_symbols(const Nfa& nfa) {
	Word symbols{};
	ffi::check(ffi::accepted_symbols(nfa, symbols));
	return {symbols.begin(), symbols.end()};
}

std::set<std::pair<int, int>> mata::applications::strings::get_word_lengths(const Nfa& aut) {
	std::set<std::pair<int, int>> lengths{};
	ffi::check(ffi::word_lengths(aut, lengths));
	return lengths;
}

std::set<std::pair<int, int>> mata::applications::strings::get_word_lengths(const nfaintv::NfaIntv& aut) {
	std::set<std::pair<int, int>> lengths{};
	ffi::check(ffi::word_lengths(aut, lengths));
	return lengths;
}

std::set<mata::Symbol> mata::applications::strings::get_accepted_symbols(const nfaintv::NfaIntv& aut) {
	std::vector<nfaintv::Interval> intervals{};
	ffi::check(ffi::accepted_symbols(aut, intervals));
	std::set<mata::Symbol> accepted_symbols;
	for (const nfaintv::Interval interval : intervals) {
		for (uint64_t symbol = interval.lo; symbol <= interval.hi; ++symbol) {
			accepted_symbols.insert(accepted_symbols.end(), static_cast<Symbol>(symbol));
		}
	}
	return accepted_symbols;
}

bool mata::applications::strings::is_lang_eps(const nfaintv::NfaIntv& nfa) {
	bool is_only_epsilon{false};
	ffi::check(ffi::accepts_only_empty_word(nfa, is_only_epsilon));
	return is_only_epsilon;
}

bool mata::applications::strings::is_lang_eps(const Nfa& nfa) {
	bool is_only_epsilon{false};
	ffi::check(ffi::accepts_only_empty_word(nfa, is_only_epsilon));
	return is_only_epsilon;
}

std::optional<std::vector<mata::Word>>
	mata::applications::strings::get_words_of_lengths(const Nft& nft, const std::vector<unsigned>& lengths) {
	std::optional<Word> symbols{};
	ffi::check(ffi::nft_words_of_lengths(nft, lengths, symbols));
	if (!symbols.has_value()) { return std::nullopt; }
	std::vector<Word> words{};
	words.reserve(lengths.size());
	const Symbol* next{symbols->data()};
	for (const unsigned length : lengths) {
		words.emplace_back(next, next + length);
		next += length;
	}
	return words;
}
