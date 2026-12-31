/** @file
 * @brief String replacement operations for string solving.
 */

#include <stdexcept>
#include <string>
#include <utility>

#include "mata/alphabet.hh"
#include "mata/applications/strings.hh"
#include "mata/nfa/builder.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/ord-vector.hh"

#include "../../ffi/bridge/replace.hh"
#include "../../ffi/check.hh"

using namespace mata;
using applications::strings::replace::ReluctantReplace;
using applications::strings::replace::ReplaceMode;
using ffi::Replacement;
using nft::Nft;
using utils::OrdVector;

namespace {
nfa::Nfa dfa_from_regex(const std::string& regex) {
	// No simulation reduction: before determinization, it costs more than it saves.
	return nfa::determinize(nfa::builder::create_from_regex(regex, false));
}
} // namespace

nfa::Nfa applications::strings::replace::reluctant_nfa(nfa::Nfa nfa) {
	ffi::check(ffi::stop_at_finals(nfa));
	return nfa;
}

Nft applications::strings::replace::create_identity(const Alphabet* const alphabet, const size_t num_of_levels) {
	if (num_of_levels == 0) { throw std::runtime_error("NFT must have at least one level"); }
	const OrdVector<Symbol> symbols{alphabet->get_alphabet_symbols()};
	Nft nft{};
	ffi::check(ffi::nft_identity(symbols, num_of_levels, nft));
	return nft;
}

Nft applications::strings::replace::create_identity_with_single_symbol_replace(
	const Alphabet* const alphabet, const Symbol from_symbol, const Symbol replacement, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, Word{replacement}, replace_mode);
}

Nft applications::strings::replace::create_identity_with_single_symbol_replace(
	const Alphabet* const alphabet, const Symbol from_symbol, const Word& replacement, const ReplaceMode replace_mode
) {
	const OrdVector<Symbol> symbols{alphabet->get_alphabet_symbols()};
	const Replacement by{symbols, replacement, replace_mode};
	Nft nft{};
	ffi::check(ffi::nft_replace_symbol(by, from_symbol, nft));
	return nft;
}

Nft applications::strings::replace::replace_reluctant_regex(
	const std::string& regex,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol begin_marker
) {
	return replace_reluctant_regex(dfa_from_regex(regex), replacement, alphabet, replace_mode, begin_marker);
}

Nft applications::strings::replace::replace_reluctant_regex(
	nfa::Nfa aut,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol begin_marker
) {
	return ReluctantReplace::replace_regex(std::move(aut), replacement, alphabet, replace_mode, begin_marker);
}

Nft applications::strings::replace::replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol end_marker
) {
	return ReluctantReplace::replace_literal(literal, replacement, alphabet, replace_mode, end_marker);
}

Nft applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol, const Word& replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return ReluctantReplace::replace_symbol(from_symbol, replacement, alphabet, replace_mode);
}

Nft applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol, const Symbol replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return ReluctantReplace::replace_symbol(from_symbol, replacement, alphabet, replace_mode);
}

Nft ReluctantReplace::replace_regex(
	nfa::Nfa aut, const Word& replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode, const Symbol
) {
	const OrdVector<Symbol> symbols{alphabet->get_alphabet_symbols()};
	const Replacement by{symbols, replacement, replace_mode};
	Nft nft{};
	ffi::check(ffi::nft_replace_language(by, aut, nft));
	return nft;
}

Nft ReluctantReplace::replace_literal(
	const Word& literal,
	const Word& replacement,
	const Alphabet* const alphabet,
	const ReplaceMode replace_mode,
	const Symbol
) {
	const OrdVector<Symbol> symbols{alphabet->get_alphabet_symbols()};
	const Replacement by{symbols, replacement, replace_mode};
	Nft nft{};
	ffi::check(ffi::nft_replace_word(by, literal, nft));
	return nft;
}

Nft ReluctantReplace::replace_symbol(
	const Symbol from_symbol, const Symbol replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

Nft ReluctantReplace::replace_symbol(
	const Symbol from_symbol, const Word& replacement, const Alphabet* const alphabet, const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}
