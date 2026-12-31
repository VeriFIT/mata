/** @file
 * @brief Builders of interval NFTs, and the reader and writer of their `@NFT-intervals` sections.
 */

#include "mata/nftintv/builder.hh"
#include "mata/nft/builder.hh"

#include "../ffi/bridge/nft.hh"
#include "../ffi/bridge/parser.hh"
#include "../ffi/bridge/printing.hh"
#include "../ffi/parser.hh"
#include "../ffi/text.hh"

#include <fstream>
#include <sstream>
#include <stdexcept>
#include <utility>

namespace mata::nftintv {

void print_to_mata(const NftIntv& aut, std::ostream& output) {
	ffi::Output target{output};
	target.finish(ffi::nft_write_mata(aut, target));
}

std::string print_to_mata(const NftIntv& aut) {
	std::ostringstream output;
	print_to_mata(aut, output);
	return std::move(output).str();
}

} // namespace mata::nftintv

namespace mata::nftintv::builder {

NftIntv create_single_word_nft(const Word& word) {
	return NftIntv::from_nft(nft::builder::create_single_word_nft(word));
}

NftIntv create_empty_string_nft(const size_t num_of_levels) { return NftIntv::with_levels(num_of_levels, 1, {0}, {0}); }

NftIntv create_sigma_star_nft(const size_t num_of_levels) {
	NftIntv aut{create_empty_string_nft(num_of_levels)};
	aut.add_transition(0, Interval{DONT_CARE}, 0);
	return aut;
}

NftIntv create_sigma_star_nft(const std::span<const Interval> alphabet, const size_t num_of_levels) {
	NftIntv aut{create_empty_string_nft(num_of_levels)};
	for (const Interval interval : alphabet) {
		if (interval.hi >= DONT_CARE) {
			throw std::invalid_argument("An identity alphabet cannot contain DONT_CARE or EPSILON");
		}
		aut.add_transition(0, interval, 0);
	}
	return aut;
}

NftIntv construct(const parser::ParsedSection& parsec, NameStateMap* state_map) {
	if (parsec.type != TYPE_NFT_INTERVALS) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFT_INTERVALS} + "\", got \"" +
			parsec.type + "\""
		);
	}
	NftIntv aut{};
	ffi::build_from_labels(parsec, state_map, [&](const auto& parts, auto& transitions, auto& names) {
		return ffi::nft_build_from_parts(parts, transitions, names, aut, aut.levels);
	});
	return aut;
}

NftIntv construct(const IntermediateAut& inter_aut, NameStateMap* state_map) {
	if (!inter_aut.is_nft() || inter_aut.alphabet_type != IntermediateAut::AlphabetType::Intervals) {
		throw std::runtime_error(
			std::string{__func__} + ": expecting type \"" + std::string{TYPE_NFT_INTERVALS} + "\""
		);
	}
	for (const auto& [source, formula] : inter_aut.transitions) {
		const FormulaGraphChildren children{formula.children()};
		if (children.size() != 2 || !children[0].node().is_operand() || !children[1].node().is_operand()) {
			throw std::runtime_error("Invalid transition");
		}
	}

	NftIntv aut{};
	ffi::SymbolReader symbols{nullptr};
	ffi::build_from(inter_aut, symbols, state_map, [&](const auto& parts, auto& transitions, auto& names) {
		return ffi::nft_build_from_parts(parts, transitions, names, aut, aut.levels);
	});
	return aut;
}

void construct(NftIntv* result, const IntermediateAut& inter_aut, NameStateMap* state_map) {
	*result = construct(inter_aut, state_map);
}

NftIntv parse_from_mata(const std::string& nft_in_mata, NameStateMap* state_map, const bool keep_quotes) {
	NftIntv aut{};
	ffi::StateNames names{state_map};
	ffi::check(ffi::nft_read_mata(nft_in_mata, keep_quotes, names, aut, aut.levels));
	return aut;
}

NftIntv parse_from_mata(std::istream& nft_stream, NameStateMap* state_map, const bool keep_quotes) {
	return parse_from_mata(parser::read_whole_stream(nft_stream), state_map, keep_quotes);
}

NftIntv parse_from_mata(const std::filesystem::path& nft_file, NameStateMap* state_map, const bool keep_quotes) {
	std::ifstream file_stream{nft_file};
	if (!file_stream) { throw std::runtime_error("Could not open file '" + nft_file.string() + "'"); }
	return parse_from_mata(file_stream, state_map, keep_quotes);
}

NftIntv from_nfa_with_levels_zero(
	const nfa::Nfa& nfa,
	const size_t num_of_levels,
	const bool explicit_transitions,
	const std::optional<Symbol> next_levels_symbol
) {
	return NftIntv::from_nft(
		nft::builder::from_nfa_with_levels_zero(nfa, num_of_levels, explicit_transitions, next_levels_symbol)
	);
}

NftIntv from_nfa_with_levels_zero(
	const nfaintv::NfaIntv& nfa,
	const size_t num_of_levels,
	const bool explicit_transitions,
	const std::optional<Symbol> next_levels_symbol
) {
	return from_nfa_with_levels_zero(nfa.to_nfa(), num_of_levels, explicit_transitions, next_levels_symbol);
}

NftIntv from_nfa_with_levels_advancing(nfa::Nfa nfa, const size_t num_of_levels) {
	return from_nfa_with_levels_advancing(nfaintv::NfaIntv::from_nfa(nfa), num_of_levels);
}

NftIntv from_nfa_with_levels_advancing(nfaintv::NfaIntv nfa, const size_t num_of_levels) {
	NftIntv nft{};
	ffi::check(ffi::nft_from_flat(nfa, num_of_levels, nft));
	return nft;
}

} // namespace mata::nftintv::builder
