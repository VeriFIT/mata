/* nfa-complement.cc -- NFA complement
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

#include "../ffi/bridge/determinize.hh"
#include "../ffi/check.hh"
#include "../parameter.hh"

using namespace mata::nfa;
using namespace mata::utils;

namespace {

/// Complement the deterministic automaton @p aut in place.
void complement_in_place(Nfa& aut, const OrdVector<mata::Symbol>& symbols) {
	mata::ffi::check(mata::ffi::complement_in_place(aut, symbols, mata::ffi::Complementation::Classical));
}

/// Get the complementation algorithm requested by the "algorithm" key of @p params.
decltype(&algorithms::complement_classical) select_algorithm(const ParameterMap& params) {
	return mata::parameter::choose<decltype(&algorithms::complement_classical)>(
		params, "algorithm", "complement",
		{{"classical", algorithms::complement_classical}, {"brzozowski", algorithms::complement_brzozowski}}
	);
}

} // namespace

Nfa algorithms::complement_classical(const Nfa& aut, const OrdVector<Symbol>& symbols) {
	if (aut.is_deterministic()) {
		// The result keeps the alphabet of a deterministic automaton.
		Nfa result{aut};
		complement_in_place(result, symbols);
		return result;
	}
	Nfa result{};
	ffi::check(ffi::complement(aut, symbols, ffi::Complementation::Classical, result));
	return result;
}

Nfa algorithms::complement_brzozowski(const Nfa& aut, const OrdVector<Symbol>& symbols) {
	Nfa result{};
	ffi::check(ffi::complement(aut, symbols, ffi::Complementation::Brzozowski, result));
	return result;
}

Nfa mata::nfa::complement(const Nfa& aut, const Alphabet& alphabet, const ParameterMap& params) {
	return complement(aut, alphabet.get_alphabet_symbols(), params);
}

Nfa mata::nfa::complement(const Nfa& aut, const OrdVector<mata::Symbol>& symbols, const ParameterMap& params) {
	return select_algorithm(params)(aut, symbols);
}

Nfa mata::nfa::complement(Nfa&& aut, const OrdVector<mata::Symbol>& symbols, const ParameterMap& params) {
	const auto algorithm{select_algorithm(params)};
	// Only the classical algorithm can reuse the input. Brzozowski minimization builds a new automaton anyway and a
	//  nondeterministic input is replaced by its determinization.
	if (algorithm != algorithms::complement_classical || !aut.is_deterministic()) { return algorithm(aut, symbols); }
	complement_in_place(aut, symbols);
	return std::move(aut);
}
