/** @file
 * @brief String replacement transducers over interval alphabets.
 */

#include "mata/applications/strings.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/nftintv/builder.hh"
#include "mata/nftintv/nftintv.hh"

#include "../../ffi/bridge/replace.hh"
#include "../../ffi/check.hh"

#include <span>
#include <stdexcept>

using namespace mata;
using applications::strings::replace::ReplaceMode;
using nfaintv::Interval;
using nfaintv::NfaIntv;
using nftintv::NftIntv;

NftIntv mata::applications::strings::replace::create_identity(
	const std::span<const Interval> alphabet, const size_t num_of_levels
) {
	ffi::check(ffi::check_replace_alphabet(alphabet));
	if (num_of_levels == 0) { throw std::invalid_argument("NFT must have at least one level"); }
	return nftintv::builder::create_sigma_star_nft(alphabet, num_of_levels);
}

NftIntv mata::applications::strings::replace::create_identity_with_single_symbol_replace(
	const std::span<const Interval> alphabet,
	const Symbol from_symbol,
	const Symbol replacement,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, Word{replacement}, replace_mode);
}

NftIntv mata::applications::strings::replace::create_identity_with_single_symbol_replace(
	const std::span<const Interval> alphabet,
	const Symbol from_symbol,
	const Word& replacement,
	const ReplaceMode replace_mode
) {
	const ffi::IntervalReplacement by{alphabet, replacement, replace_mode};
	NftIntv nft{};
	ffi::check(ffi::nft_replace_symbol(by, from_symbol, nft));
	return nft;
}

NftIntv mata::applications::strings::replace::replace_reluctant_literal(
	const Word& literal,
	const Word& replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	const ffi::IntervalReplacement by{alphabet, replacement, replace_mode};
	NftIntv nft{};
	ffi::check(ffi::nft_replace_word(by, literal, nft));
	return nft;
}

NftIntv mata::applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol,
	const Symbol replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

NftIntv mata::applications::strings::replace::replace_reluctant_single_symbol(
	const Symbol from_symbol,
	const Word& replacement,
	const std::span<const Interval> alphabet,
	const ReplaceMode replace_mode
) {
	return create_identity_with_single_symbol_replace(alphabet, from_symbol, replacement, replace_mode);
}

NftIntv mata::applications::strings::replace::replace_reluctant_regex(
	NfaIntv aut, const Word& replacement, const std::span<const Interval> alphabet, const ReplaceMode replace_mode
) {
	const ffi::IntervalReplacement by{alphabet, replacement, replace_mode};
	NftIntv nft{};
	ffi::check(ffi::nft_replace_language(by, aut, nft));
	return nft;
}
