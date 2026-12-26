#include <algorithm>
#include <cstdint>
#include <optional>
#include <set>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include "glue.hh"
#include "mata/applications/strings.hh"
#include "mata/nftintv/builder.hh"

namespace {
using mata::EnumAlphabet;
using mata::Symbol;
using mata::Word;
using mata::nfaintv::Interval;
using mata::nfaintv::NfaIntv;
using mata::nft::Nft;
using mata::nftintv::NftIntv;
namespace strings = mata::applications::strings;
namespace replace = strings::replace;

constexpr uint32_t SHORTEST{0};
constexpr uint32_t LONGEST{1};
constexpr uint32_t LENGTHS{2};
constexpr uint32_t ACCEPTED_SYMBOLS{3};
constexpr uint32_t IS_LANG_EPS{4};

constexpr uint32_t IDENTITY{0};
constexpr uint32_t IDENTITY_REPLACE{1};
constexpr uint32_t SINGLE_SYMBOL{2};
constexpr uint32_t LITERAL{3};
constexpr uint32_t REGEX{4};
constexpr uint32_t REGEX_PATTERN{5};

const EnumAlphabet& alphabet() {
	static const EnumAlphabet value{mata::utils::OrdVector<Symbol>{0, 1, 2, 3, 'a', 'b', 'c', 'x', 'y'}};
	return value;
}

const std::vector<Interval>& interval_alphabet() {
	static const std::vector<Interval> value{{0, 3}, {'a', 'c'}, {'x', 'y'}};
	return value;
}

replace::ReplaceMode mode(const uint32_t value) {
	return value == 0 ? replace::ReplaceMode::Single : replace::ReplaceMode::All;
}

const Word& replacement() {
	static const Word value{'x', 'y', 0};
	return value;
}

const Word& literal() {
	static const Word value{'a', 'b'};
	return value;
}

void append_word(std::vector<uint32_t>& out, const Word& word) {
	out.push_back(static_cast<uint32_t>(word.size()));
	out.insert(out.end(), word.begin(), word.end());
}

std::vector<uint32_t> encode_words(const std::set<Word>& words) {
	std::vector<uint32_t> out{static_cast<uint32_t>(words.size())};
	for (const Word& word : words) { append_word(out, word); }
	return out;
}

std::vector<uint32_t> encode_longest(const std::optional<std::set<Word>>& words) {
	if (!words.has_value()) { return {0}; }
	std::vector<uint32_t> out{1, static_cast<uint32_t>(words->size())};
	for (const Word& word : *words) { append_word(out, word); }
	return out;
}

std::vector<uint32_t> encode_lengths(const std::set<std::pair<int, int>>& lengths) {
	std::vector<uint32_t> out;
	for (const auto& [u, v] : lengths) {
		out.push_back(static_cast<uint32_t>(u));
		out.push_back(static_cast<uint32_t>(v));
	}
	return out;
}

std::vector<uint32_t> nfa_results(const Nfa& aut, const uint32_t kind) {
	switch (kind) {
		case SHORTEST:
			return encode_words(strings::get_shortest_words(aut));
		case LONGEST:
			return encode_longest(strings::get_longest_words(aut));
		case LENGTHS:
			return encode_lengths(strings::get_word_lengths(aut));
		case ACCEPTED_SYMBOLS: {
			const auto symbols{strings::get_accepted_symbols(aut)};
			return {symbols.begin(), symbols.end()};
		}
		case IS_LANG_EPS:
			return {static_cast<uint32_t>(strings::is_lang_eps(aut))};
		default:
			throw std::invalid_argument("Unknown string NFA query");
	}
}

std::vector<uint32_t> nfa_intv_results(const Nfa& aut, const uint32_t kind) {
	const NfaIntv converted{NfaIntv::from_nfa(aut)};
	switch (kind) {
		case LENGTHS:
			return encode_lengths(strings::get_word_lengths(converted));
		case ACCEPTED_SYMBOLS: {
			const auto symbols{strings::get_accepted_symbols(converted)};
			return {symbols.begin(), symbols.end()};
		}
		case IS_LANG_EPS:
			return {static_cast<uint32_t>(strings::is_lang_eps(converted))};
		default:
			throw std::invalid_argument("Unknown interval string NFA query");
	}
}

std::vector<uint32_t> nft_results(const Nft& aut) {
	const std::vector<unsigned> lengths(aut.levels.num_of_levels, 1);
	const auto words{strings::get_words_of_lengths(aut, lengths)};
	if (!words.has_value()) { return {0}; }
	std::vector<uint32_t> out{1, static_cast<uint32_t>(words->size())};
	for (const Word& word : *words) { append_word(out, word); }
	return out;
}

Nft explicit_replace(const Nfa& aut, const uint32_t kind, const uint32_t replace_mode) {
	switch (kind) {
		case IDENTITY:
			return replace::create_identity(&alphabet(), 3);
		case IDENTITY_REPLACE:
			return replace::create_identity_with_single_symbol_replace(
				&alphabet(), 'a', replacement(), mode(replace_mode)
			);
		case SINGLE_SYMBOL:
			return replace::replace_reluctant_single_symbol('a', replacement(), &alphabet(), mode(replace_mode));
		case LITERAL:
			return replace::replace_reluctant_literal(
				literal(), replacement(), &alphabet(), mode(replace_mode), replace::END_MARKER
			);
		case REGEX:
			return replace::replace_reluctant_regex(
				aut, replacement(), &alphabet(), mode(replace_mode), replace::BEGIN_MARKER
			);
		case REGEX_PATTERN:
			return replace::replace_reluctant_regex(
				"a+b", replacement(), &alphabet(), mode(replace_mode), replace::BEGIN_MARKER
			);
		default:
			throw std::invalid_argument("Unknown explicit string replacement");
	}
}

NftIntv interval_replace(const Nfa& aut, const uint32_t kind, const uint32_t replace_mode) {
	const NfaIntv converted{NfaIntv::from_nfa(aut)};
	switch (kind) {
		case IDENTITY:
			return replace::create_identity(interval_alphabet(), 3);
		case IDENTITY_REPLACE:
			return replace::create_identity_with_single_symbol_replace(
				interval_alphabet(), 'a', replacement(), mode(replace_mode)
			);
		case SINGLE_SYMBOL:
			return replace::replace_reluctant_single_symbol(
				'a', replacement(), interval_alphabet(), mode(replace_mode)
			);
		case LITERAL:
			return replace::replace_reluctant_literal(
				literal(), replacement(), interval_alphabet(), mode(replace_mode)
			);
		case REGEX:
			return replace::replace_reluctant_regex(converted, replacement(), interval_alphabet(), mode(replace_mode));
		default:
			throw std::invalid_argument("Unknown interval string replacement");
	}
}

uint32_t* copy_words(const std::vector<uint32_t>& words, size_t* const len) {
	*len = words.size();
	auto* const result{new uint32_t[*len]};
	std::ranges::copy(words, result);
	return result;
}

template <typename F> std::string* text(F&& f) noexcept {
	return guarded([&] { return new std::string(std::forward<F>(f)()); }, static_cast<std::string*>(nullptr));
}
} // namespace

extern "C" uint32_t* mcb_strings_nfa(const Nfa* const aut, const uint32_t kind, size_t* const len) {
	return guarded([&] { return copy_words(nfa_results(*aut, kind), len); }, static_cast<uint32_t*>(nullptr));
}

extern "C" uint32_t* mcb_strings_nfa_intv(const Nfa* const aut, const uint32_t kind, size_t* const len) {
	return guarded([&] { return copy_words(nfa_intv_results(*aut, kind), len); }, static_cast<uint32_t*>(nullptr));
}

extern "C" uint32_t* mcb_strings_nft(const Nft* const aut, size_t* const len) {
	try {
		return copy_words(nft_results(*aut), len);
	} catch (const std::exception& error) {
		// get_words_of_lengths rejects jump transitions; treat such inputs as inapplicable.
		if (std::string{error.what()}.find("jump transitions") != std::string::npos) {
			*len = static_cast<size_t>(-1);
			return nullptr;
		}
		throw;
	}
}

extern "C" std::string* mcb_strings_replace(const Nfa* const aut, const uint32_t kind, const uint32_t replace_mode) {
	return text([&] { return explicit_replace(*aut, kind, replace_mode).print_to_mata(); });
}

extern "C" std::string*
	mcb_strings_replace_intv(const Nfa* const aut, const uint32_t kind, const uint32_t replace_mode) {
	return text([&] { return mata::nftintv::print_to_mata(interval_replace(*aut, kind, replace_mode)); });
}
