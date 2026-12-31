/** @file
 * @brief Complement of NFTs.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

#include "../ffi/bridge/determinize.hh"
#include "../ffi/check.hh"
#include "../parameter.hh"
#include "nft-internal.hh"

using namespace mata::nft;
using namespace mata::utils;
using mata::Symbol;

Nft algorithms::complement_classical(
	const Nft& aut, const OrdVector<Symbol>& symbols, const bool minimize_during_determinization
) {
	if (minimize_during_determinization) {
		throw std::runtime_error(
			std::string{__func__} +
			": unimplemented option 'minimize' = 'true' for the complementation algorithm on NFTs."
		);
	}
	// States past the end of the levels are on level 0, and levels past the last state do not count.
	if (aut.levels.size() != aut.num_of_states()) {
		Nft resized{aut};
		resized.levels.resize(aut.num_of_states());
		return complement_classical(resized, symbols, minimize_during_determinization);
	}

	internal::validate_nft_levels(aut, "complement");
	Nft result{};
	mata::ffi::check(mata::ffi::complement(aut, symbols, result));
	// Without an initial state, the complement is a transducer for all words and not a copy of this one.
	if (!aut.initial.empty()) { result.alphabets = aut.alphabets; }
	return result;
}

Nft mata::nft::complement(const Nft& nft, const Alphabet& alphabet, const ParameterMap& params) {
	return complement(nft, alphabet.get_alphabet_symbols(), params);
}

Nft mata::nft::complement(const Nft& nft, const OrdVector<Symbol>& symbols, const ParameterMap& params) {
	const std::string& algorithm{parameter::required(params, "algorithm", __func__)};
	if (algorithm != "classical") { parameter::throw_unknown(algorithm, "algorithm", __func__); }

	const std::string minimize{parameter::value_or(params, "minimize", "false")};
	if (minimize == "true") {
		throw std::runtime_error(
			std::string{__func__} +
			" received unimplemented option 'minimize' = 'true' for the complementation algorithm on NFTs."
		);
	}
	if (minimize != "false") { parameter::throw_unknown(minimize, "minimize", __func__); }
	return algorithms::complement_classical(nft, symbols, false);
}
