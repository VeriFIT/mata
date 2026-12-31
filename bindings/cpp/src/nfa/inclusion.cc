/** @file
 * @brief Inclusion and equivalence of NFAs.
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
using mata::Alphabet;
using mata::Symbol;
using mata::ffi::Counterexample;
using mata::ffi::InclusionAlgorithm;
using mata::internal::are_equivalent_by;
using mata::internal::epsilon_free;
using mata::internal::is_included_by;

bool mata::nfa::algorithms::is_included_naive(
	const Nfa& smaller, const Nfa& bigger, const Alphabet* const alphabet, Run* const cex
) {
	if (cex == nullptr && smaller.final.empty()) { return true; }

	const OrdVector<Symbol> used_letters{
		OrdVector<Symbol>::set_union(smaller.delta.get_used_symbols(), bigger.delta.get_used_symbols())
	};
	const OrdVector<Symbol> letters{alphabet == nullptr ? used_letters : alphabet->get_alphabet_symbols()};

	// The search for a difference stops at the first word, but it determinizes `smaller` too and does not know its
	// runs.
	if (cex == nullptr && letters == used_letters && smaller.is_deterministic()) {
		const bool accepts_all_words{
			!bigger.initial.empty() && bigger.final.size() == bigger.num_of_states() && bigger.is_complete(letters)
		};
		return accepts_all_words || !get_word_from_lang_difference(smaller, bigger).has_value();
	}

	bool are_disjoint{false};
	Counterexample counterexample{cex};
	ffi::check(ffi::are_disjoint(smaller, complement(bigger, letters), are_disjoint, counterexample));
	return are_disjoint;
}

bool mata::nfa::algorithms::is_included_antichains(
	const Nfa& smaller, const Nfa& bigger, const Alphabet* const /*alphabet*/, Run* const cex
) {
	return is_included_by(InclusionAlgorithm::Antichains, smaller, bigger, cex);
}

bool mata::nfa::algorithms::is_included_hkc(
	const Nfa& smaller, const Nfa& bigger, const Alphabet* const /*alphabet*/, Run* const cex
) {
	return is_included_by(InclusionAlgorithm::Congruence, smaller, bigger, cex);
}

bool mata::nfa::algorithms::are_equivalent_epsilon_as_symbol(
	const Nfa& lhs, const Nfa& rhs, const Alphabet* const alphabet, const ParameterMap& params, Run* const cex
) {
	const std::string& algorithm{mata::parameter::required(params, "algorithm", __func__)};
	if (algorithm == "naive") {
		return is_included_naive(lhs, rhs, alphabet, cex) && is_included_naive(rhs, lhs, alphabet, cex);
	}
	return are_equivalent_by(
		mata::parameter::choose<InclusionAlgorithm>(
			algorithm, "algorithm", __func__,
			{{"antichains", InclusionAlgorithm::Antichains}, {"hkc", InclusionAlgorithm::Congruence}}
		),
		lhs, rhs, cex
	);
}

bool mata::nfa::is_included(
	const Nfa& smaller, const Nfa& bigger, Run* const cex, const Alphabet* const alphabet, const ParameterMap& params
) {
	const auto algorithm{mata::parameter::choose<decltype(&algorithms::is_included_naive)>(
		params, "algorithm", __func__,
		{{"naive", algorithms::is_included_naive},
		 {"antichains", algorithms::is_included_antichains},
		 {"hkc", algorithms::is_included_hkc}}
	)};
	Nfa smaller_storage{};
	Nfa bigger_storage{};
	return algorithm(epsilon_free(smaller, smaller_storage), epsilon_free(bigger, bigger_storage), alphabet, cex);
}

bool mata::nfa::are_equivalent(
	const Nfa& lhs, const Nfa& rhs, const Alphabet* const alphabet, const ParameterMap& params, Run* const cex
) {
	Nfa lhs_storage{};
	Nfa rhs_storage{};
	return algorithms::are_equivalent_epsilon_as_symbol(
		epsilon_free(lhs, lhs_storage), epsilon_free(rhs, rhs_storage), alphabet, params, cex
	);
}

bool mata::nfa::are_equivalent(const Nfa& lhs, const Nfa& rhs, const ParameterMap& params, Run* const cex) {
	return are_equivalent(lhs, rhs, nullptr, params, cex);
}
