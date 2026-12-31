/** @file
 * @brief Composition and application of chains of two-tape NFTs.
 */

#include <algorithm>
#include <memory>
#include <span>
#include <stdexcept>
#include <vector>

#include "mata/nft/chain.hh"

#include "../ffi/bridge/compose.hh"
#include "../ffi/check.hh"

namespace mata::nft {
namespace {

bool is_global(const AlphabetLevels& alphabets) { return alphabets.mode() == AlphabetLevels::Mode::Global; }

/// The alphabet of the tape @p level of an operand with alphabets, which all tapes can share.
std::shared_ptr<Alphabet> alphabet_of(const Nft& nft, const Level level) {
	return nft.alphabets->at(is_global(*nft.alphabets) ? Level{0} : level);
}

/// A composition loses the alphabets as soon as one operand has none.
bool has_alphabets(const std::span<const Nft> chain) {
	return std::ranges::none_of(chain, [](const Nft& nft) { return nft.alphabets == nullptr; });
}

/// The operands for the Rust code, which checks everything but their alphabets.
std::vector<const Nft*> operands_of(const std::span<const Nft> chain) {
	std::vector<const Nft*> operands{};
	operands.reserve(chain.size());
	for (const Nft& nft : chain) {
		if (nft.alphabets != nullptr && nft.alphabets->size() < (is_global(*nft.alphabets) ? 1U : 2U)) {
			throw std::invalid_argument("NFT chain: an alphabet is missing for a tape");
		}
		operands.push_back(&nft);
	}
	return operands;
}

} // namespace

Nft compose_chain(const std::span<const Nft> chain) { return compose_chain(chain, ChainMinimization::Auto); }

bool is_compose_chain_lang_empty(const std::span<const Nft> chain) {
	bool is_empty{};
	ffi::check(ffi::nft_is_chain_empty(operands_of(chain), is_empty));
	return is_empty;
}

Nft compose_chain(const std::span<const Nft> chain, const ChainMinimization minimization) {
	Nft result{};
	ffi::check(ffi::nft_compose_chain(operands_of(chain), minimization, result));
	if (chain.size() == 1) {
		result.alphabets = chain.front().alphabets;
	} else if (has_alphabets(chain)) {
		result.alphabets =
			std::make_shared<AlphabetLevels>(std::vector{alphabet_of(chain.front(), 0), alphabet_of(chain.back(), 1)});
	}
	return result;
}

Nft apply_chain(const std::span<const Nft> chain, const Word& input) {
	Nft result{};
	ffi::check(ffi::nft_apply_chain(operands_of(chain), input, result));
	if (has_alphabets(chain)) { result.alphabets = std::make_shared<AlphabetLevels>(alphabet_of(chain.back(), 1)); }
	return result;
}

} // namespace mata::nft
