/** @file
 * @brief NFT universality.
 */

#include <utility>

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

#include "../ffi/bridge/inclusion.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../parameter.hh"
#include "nft-internal.hh"

using namespace mata::nft;
using namespace mata::utils;
using mata::Symbol;

bool mata::nft::algorithms::is_universal_antichains(const Nft& nft, const Alphabet& alphabet, Run* const cex) {
	// States past the end of the levels are on level 0, and levels past the last state do not count.
	if (nft.levels.size() != nft.num_of_states()) {
		Nft resized{nft};
		resized.levels.resize(nft.num_of_states());
		return is_universal_antichains(resized, alphabet, cex);
	}

	const OrdVector<Symbol> symbols{alphabet.get_alphabet_symbols()};
	internal::validate_nft_levels(nft, "is_universal");
	bool is_universal{false};
	Run rejected{};
	mata::ffi::Counterexample counterexample{cex == nullptr ? nullptr : &rejected};
	mata::ffi::check(mata::ffi::is_universal(nft, symbols, is_universal, counterexample));
	if (cex != nullptr && !is_universal) { cex->word = std::move(rejected.word); }
	return is_universal;
}

bool mata::nft::Nft::is_universal(const Alphabet& alphabet, Run* const cex, const ParameterMap& params) const {
	const std::string& algorithm{parameter::required(params, "algorithm", __func__)};
	if (algorithm == "naive") {
		throw std::runtime_error(std::string{__func__} + " naive algorithm is not implemented for NFTs");
	}
	if (algorithm != "antichains") { parameter::throw_unknown(algorithm, "algorithm", __func__); }
	return algorithms::is_universal_antichains(*this, alphabet, cex);
}

bool mata::nft::Nft::is_universal(const Alphabet& alphabet, const ParameterMap& params) const {
	return this->is_universal(alphabet, nullptr, params);
}
