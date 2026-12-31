/** @file
 * @brief Inclusion and equivalence of NFTs.
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"

#include "../ffi/bridge/inclusion.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../ffi/text.hh"
#include "../parameter.hh"
#include "nft-internal.hh"

using namespace mata::nft;
using namespace mata::utils;
using mata::Symbol;

namespace {
/// The replacements of DONT_CARE that the unwinding of @p lhs and @p rhs uses: the symbols of @p alphabet, or the
///  concrete symbols of both transducers. Without any concrete symbol, all of them behave alike, so one is enough.
OrdVector<Symbol> unwinding_symbols(const Nft& lhs, const Nft& rhs, const mata::Alphabet* const alphabet) {
	if (alphabet != nullptr) { return alphabet->get_alphabet_symbols(); }
	OrdVector<Symbol> symbols{OrdVector<Symbol>::set_union(lhs.delta.get_used_symbols(), rhs.delta.get_used_symbols())};
	// The symbols of create_alphabet(lhs, rhs): DONT_CARE and EPSILON sort last and are no letters.
	while (!symbols.empty() && symbols.back() >= DONT_CARE) { symbols.pop_back(); }
	if (symbols.empty()) { symbols.insert(Symbol{0}); }
	return symbols;
}

} // namespace

bool mata::nft::algorithms::is_included_naive(
	const Nft& smaller, const Nft& bigger, const Alphabet* const alphabet, Run* const cex, const JumpMode jump_mode
) {
	internal::validate_nft_levels(smaller, "is_included_naive");
	internal::validate_nft_levels(bigger, "is_included_naive");
	if (smaller.levels.num_of_levels != bigger.levels.num_of_levels) { return false; }

	// The alphabet only says what DONT_CARE stands for. All letters of the unwound automata count, EPSILON among them.
	const OrdVector<Symbol> symbols{unwinding_symbols(smaller, bigger, alphabet)};
	const bool is_included{nfa::algorithms::is_included_naive(
		smaller.to_nfa_update_copy(symbols, jump_mode), bigger.to_nfa_update_copy(symbols, jump_mode), nullptr, cex
	)};
	if (cex != nullptr) {
		// The states inside jumps come after those of the transducer.
		for (State& state : cex->path) {
			if (state >= smaller.num_of_states()) { state = Limits::max_state; }
		}
	}
	return is_included;
}

bool mata::nft::algorithms::is_included_antichains(
	const Nft& smaller, const Nft& bigger, const Alphabet* const alphabet, Run* const cex, const JumpMode jump_mode
) {
	internal::validate_nft_levels(smaller, "is_included_antichains");
	internal::validate_nft_levels(bigger, "is_included_antichains");
	if (smaller.levels.num_of_levels != bigger.levels.num_of_levels) { return false; }

	const OrdVector<Symbol> symbols{unwinding_symbols(smaller, bigger, alphabet)};
	bool is_included{false};
	mata::ffi::Counterexample counterexample{cex};
	mata::ffi::check(mata::ffi::is_included(smaller, bigger, jump_mode, symbols, is_included, counterexample));
	return is_included;
}

bool mata::nft::algorithms::is_included_antichains_unwound(
	const Nft& smaller, const Nft& bigger, const Alphabet* const alphabet, Run* const cex, const JumpMode jump_mode
) {
	internal::validate_nft_levels(smaller, "is_included_antichains_unwound");
	internal::validate_nft_levels(bigger, "is_included_antichains_unwound");
	if (smaller.levels.num_of_levels != bigger.levels.num_of_levels) { return false; }

	const OrdVector<Symbol> symbols{unwinding_symbols(smaller, bigger, alphabet)};
	return nfa::algorithms::is_included_antichains(
		smaller.to_nfa_update_copy(symbols, jump_mode), bigger.to_nfa_update_copy(symbols, jump_mode), alphabet, cex
	);
}

bool mata::nft::is_included(
	const Nft& smaller,
	const Nft& bigger,
	Run* const cex,
	const Alphabet* const alphabet,
	const JumpMode jump_mode,
	const ParameterMap& params
) {
	const auto algorithm{mata::parameter::choose<decltype(&algorithms::is_included_naive)>(
		params, "algorithm", __func__,
		{{"naive", algorithms::is_included_naive}, {"antichains", algorithms::is_included_antichains}}
	)};
	return algorithm(smaller, bigger, alphabet, cex, jump_mode);
}

bool mata::nft::are_equivalent(
	const Nft& lhs, const Nft& rhs, const Alphabet* alphabet, const JumpMode jump_mode, const ParameterMap& params
) {
	internal::validate_nft_levels(lhs, "are_equivalent");
	internal::validate_nft_levels(rhs, "are_equivalent");
	if (lhs.levels.num_of_levels != rhs.levels.num_of_levels) { return false; }

	const OrdVector<Symbol> symbols{unwinding_symbols(lhs, rhs, alphabet)};
	if (const auto algorithm{params.find("algorithm")};
		algorithm != params.end() && algorithm->second == "antichains") {
		bool are_equivalent{false};
		mata::ffi::check(mata::ffi::are_equivalent(lhs, rhs, jump_mode, symbols, are_equivalent));
		return are_equivalent;
	}

	// EPSILON reads nothing from one tape only, so it is a letter of the unwound automata. All of their letters count,
	// as the alphabet only says what DONT_CARE stands for.
	return nfa::algorithms::are_equivalent_epsilon_as_symbol(
		lhs.to_nfa_update_copy(symbols, jump_mode), rhs.to_nfa_update_copy(symbols, jump_mode), nullptr, params
	);
}

bool mata::nft::are_equivalent(const Nft& lhs, const Nft& rhs, const JumpMode jump_mode, const ParameterMap& params) {
	return are_equivalent(lhs, rhs, nullptr, jump_mode, params);
}
