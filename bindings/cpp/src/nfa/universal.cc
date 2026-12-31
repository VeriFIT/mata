/** @file
 * @brief Universality of NFAs.
 */

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

#include "../ffi/bridge/inclusion.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "../inclusion.hh"
#include "../parameter.hh"

using namespace mata::nfa;
using namespace mata::utils;

bool mata::nfa::algorithms::is_universal_naive(const Nfa& aut, const Alphabet& alphabet, Run* const cex) {
	std::optional<Word> rejected_word{aut.get_word_from_complement(&alphabet)};
	const bool is_universal{!rejected_word.has_value()};
	if (cex != nullptr) { *cex = {.word = std::move(rejected_word).value_or(Word{})}; }
	return is_universal;
}

bool mata::nfa::algorithms::is_universal_antichains(const Nfa& aut, const Alphabet& alphabet, Run* const cex) {
	// Some alphabets cannot list their symbols, and here none is needed.
	if (are_disjoint(aut.initial, aut.final)) {
		if (cex != nullptr) { *cex = {}; }
		return false;
	}

	const OrdVector<Symbol> symbols{alphabet.get_alphabet_symbols()};
	bool is_universal{false};
	ffi::Counterexample counterexample{cex};
	ffi::check(ffi::is_universal(aut, symbols, is_universal, counterexample));
	return is_universal;
}

bool mata::nfa::Nfa::is_universal(const Alphabet& alphabet, Run* const cex, const ParameterMap& params) const {
	const auto algorithm{parameter::choose<decltype(&algorithms::is_universal_naive)>(
		params, "algorithm", __func__,
		{{"naive", algorithms::is_universal_naive}, {"antichains", algorithms::is_universal_antichains}}
	)};
	// Both algorithms read EPSILON as a letter, so it has to go from the automaton and from the alphabet.
	Nfa storage{};
	EnumAlphabet alphabet_storage{};
	return algorithm(
		mata::internal::epsilon_free(*this, storage), mata::internal::epsilon_free(alphabet, alphabet_storage), cex
	);
}

bool mata::nfa::Nfa::is_universal(const Alphabet& alphabet, const ParameterMap& params) const {
	return this->is_universal(alphabet, nullptr, params);
}
