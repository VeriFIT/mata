/** @file
 * @brief Functions to build predefined types of NFTs, to create them from regular expressions, and to load them from
 *  files.
 */

#include "mata/nft/builder.hh"
#include "mata/utils/assert.hh"

#include "../ffi/bridge/nft.hh"
#include "../ffi/bridge/parser.hh"
#include "../ffi/parser.hh"
#include "../ffi/text.hh"

#include <fstream>

using namespace mata::nft;
using mata::Symbol;
using mata::ffi::StateNames;
using mata::ffi::SymbolReader;
using mata::nft::Nft;

namespace {
/// The transducer in @p source, a section or an intermediate automaton. Its symbols are named by @p alphabet, or by
///  @p alphabets of its levels without one.
template <typename Source>
Nft build(
	const Source& source,
	mata::Alphabet* const alphabet,
	mata::AlphabetLevels* const alphabets,
	builder::NameStateMap* const state_map
) {
	Nft nft;
	SymbolReader symbols{alphabet, alphabets};
	mata::ffi::build_from(source, symbols, state_map, [&](const auto& parts, auto& transitions, auto& names) {
		return mata::ffi::nft_build_from_parts(parts, transitions, names, symbols, nft, nft.levels);
	});
	return nft;
}

/// Throws unless @p inter_aut is a transducer over symbols.
void check_type(const mata::IntermediateAut& inter_aut) {
	// The label `[a-c]` of a transducer over intervals would be read as the name of one symbol.
	if (!inter_aut.is_nft() || inter_aut.alphabet_type == mata::IntermediateAut::AlphabetType::Intervals) {
		throw std::runtime_error("construct: expecting type \"" + TYPE_NFT + "\"");
	}
}
} // namespace

Nft builder::construct(const mata::parser::ParsedSection& parsec, mata::Alphabet* alphabet, NameStateMap* state_map) {
	MATA_ASSERT(nullptr != alphabet);

	// The name of the type may end with the way in which the symbols are given.
	if (parsec.type != TYPE_NFT && parsec.type != TYPE_NFT + "-explicit") {
		throw std::runtime_error(std::string(__FUNCTION__) + ": expecting type \"" + TYPE_NFT + "\"");
	}

	return build(parsec, alphabet, nullptr, state_map);
}

Nft builder::construct(const mata::IntermediateAut& inter_aut, mata::Alphabet* alphabet, NameStateMap* state_map) {
	MATA_ASSERT(nullptr != alphabet);
	check_type(inter_aut);
	return build(inter_aut, alphabet, nullptr, state_map);
}

void builder::construct(
	mata::nft::Nft* result,
	const mata::IntermediateAut& inter_aut,
	mata::Alphabet* alphabet,
	mata::nft::builder::NameStateMap* state_map
) {
	*result = construct(inter_aut, alphabet, state_map);
}

Nft builder::construct(
	const mata::IntermediateAut& inter_aut,
	const std::shared_ptr<mata::AlphabetLevels>& alphabets,
	NameStateMap* state_map
) {
	MATA_ASSERT(nullptr != alphabets);
	check_type(inter_aut);
	Nft nft{build(inter_aut, nullptr, alphabets.get(), state_map)};
	nft.alphabets = alphabets;
	return nft;
}

void builder::construct(
	mata::nft::Nft* result,
	const mata::IntermediateAut& inter_aut,
	const std::shared_ptr<mata::AlphabetLevels>& alphabets,
	mata::nft::builder::NameStateMap* state_map
) {
	*result = construct(inter_aut, alphabets, state_map);
}

Nft builder::create_single_word_nft(const std::vector<Symbol>& word) {
	return Nft(mata::nfa::builder::create_single_word_nfa(word));
}

Nft builder::create_single_word_nft(const std::vector<std::string>& word, std::shared_ptr<mata::Alphabet> alphabet) {
	return Nft(mata::nfa::builder::create_single_word_nfa(word, std::move(alphabet)));
}

Nft builder::create_empty_string_nft(const size_t num_of_levels) {
	Nft nft{nfa::builder::create_empty_string_nfa()};
	nft.levels.num_of_levels = num_of_levels;
	return nft;
}

Nft builder::create_sigma_star_nft(const size_t num_of_levels) {
	Nft nft{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
	nft.delta.add(0, DONT_CARE, 0);
	return nft;
}

Nft builder::create_sigma_star_nft(const std::shared_ptr<mata::Alphabet>& alphabet, const size_t num_of_levels) {
	Nft nft{Nft::with_levels({num_of_levels, {0}}, 1, {0}, {0})};
	// A null alphabet means no symbols, like an empty one: the result then accepts only the empty string.
	if (alphabet) { nft.insert_identity(0, alphabet->get_alphabet_symbols().to_vector(), JumpMode::NoJump); }
	return nft;
}

std::optional<Nft>
	builder::parse_explicit_from_mata(const std::string_view nft_in_mata, Alphabet* alphabet, NameStateMap* state_map) {
	Nft nft;
	SymbolReader symbols{alphabet};
	StateNames names{state_map};
	bool is_read{false};
	symbols.check(ffi::nft_read_explicit_mata(nft_in_mata, names, symbols, nft, nft.levels, is_read));
	return is_read ? std::optional{std::move(nft)} : std::nullopt;
}

Nft builder::parse_from_mata(const std::string& nft_in_mata) {
	Nft nft;
	SymbolReader symbols{nullptr};
	StateNames names{nullptr};
	ffi::check(ffi::nft_read_mata(nft_in_mata, names, symbols, nft, nft.levels));
	return nft;
}

Nft builder::parse_from_mata(std::istream& nft_stream) {
	return parse_from_mata(parser::read_whole_stream(nft_stream));
}

Nft builder::parse_from_mata(const std::filesystem::path& nft_file) {
	std::ifstream file_stream{nft_file};
	if (!file_stream) { throw std::runtime_error("Could not open file \'" + nft_file.string() + "'\n"); }
	return parse_from_mata(file_stream);
}

Nft builder::from_nfa_with_levels_zero(
	const nfa::Nfa& nfa,
	const size_t num_of_levels,
	const bool explicit_transitions,
	const std::optional<Symbol> next_levels_symbol
) {
	Nft nft;
	const JumpMode jump_mode{explicit_transitions ? JumpMode::NoJump : JumpMode::RepeatSymbol};
	ffi::check(ffi::nft_from_nfa(nfa, num_of_levels, next_levels_symbol, jump_mode, nft));
	return nft;
}

Nft builder::from_nfa_with_levels_advancing(mata::nfa::Nfa nfa, const size_t num_of_levels) {
	Nft nft;
	ffi::check(ffi::nft_from_flat(nfa, num_of_levels, nft));
	return nft;
}
