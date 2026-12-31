/** @file
 * @brief Inclusion and equivalence of interval NFAs.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "../inclusion.hh"
#include "../parameter.hh"

#include <optional>
#include <string>

using namespace mata::nfaintv;
using mata::EnumAlphabet;
using mata::ParameterMap;
using mata::ffi::InclusionAlgorithm;
using mata::internal::are_equivalent_by;
using mata::internal::epsilon_free;
using mata::internal::is_included_by;

bool algorithms::is_included_naive(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> alphabet, Run* const cex
) {
	const AlphabetPartition partition{{smaller, bigger}, alphabet};
	std::optional<EnumAlphabet> letters{};
	if (!alphabet.empty()) { letters.emplace(partition.to_symbols(alphabet)); }
	const bool is_included{nfa::algorithms::is_included_naive(
		partition.to_nfa(smaller), partition.to_nfa(bigger), letters.has_value() ? &*letters : nullptr, cex
	)};
	if (cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return is_included;
}

bool algorithms::is_included_antichains(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> /*alphabet*/, Run* const cex
) {
	return is_included_by(InclusionAlgorithm::Antichains, smaller, bigger, cex);
}

bool algorithms::is_included_hkc(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> /*alphabet*/, Run* const cex
) {
	return is_included_by(InclusionAlgorithm::Congruence, smaller, bigger, cex);
}

bool algorithms::are_equivalent_epsilon_as_symbol(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::span<const Interval> alphabet,
	const ParameterMap& params,
	Run* const cex
) {
	const std::string& algorithm{parameter::required(params, "algorithm", __func__)};
	if (algorithm == "naive") {
		return is_included_naive(lhs, rhs, alphabet, cex) && is_included_naive(rhs, lhs, alphabet, cex);
	}
	return are_equivalent_by(
		parameter::choose<InclusionAlgorithm>(
			algorithm, "algorithm", __func__,
			{{"antichains", InclusionAlgorithm::Antichains}, {"hkc", InclusionAlgorithm::Congruence}}
		),
		lhs, rhs, cex
	);
}

bool mata::nfaintv::is_included(
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	Run* const cex,
	const std::span<const Interval> alphabet,
	const ParameterMap& params
) {
	const auto algorithm{parameter::choose<decltype(&algorithms::is_included_naive)>(
		params, "algorithm", __func__,
		{{"naive", algorithms::is_included_naive},
		 {"antichains", algorithms::is_included_antichains},
		 {"hkc", algorithms::is_included_hkc}}
	)};
	NfaIntv smaller_storage{};
	NfaIntv bigger_storage{};
	return algorithm(epsilon_free(smaller, smaller_storage), epsilon_free(bigger, bigger_storage), alphabet, cex);
}

bool mata::nfaintv::are_equivalent(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::span<const Interval> alphabet,
	const ParameterMap& params,
	Run* const cex
) {
	NfaIntv lhs_storage{};
	NfaIntv rhs_storage{};
	return algorithms::are_equivalent_epsilon_as_symbol(
		epsilon_free(lhs, lhs_storage), epsilon_free(rhs, rhs_storage), alphabet, params, cex
	);
}

bool mata::nfaintv::are_equivalent(const NfaIntv& lhs, const NfaIntv& rhs, const ParameterMap& params, Run* const cex) {
	return are_equivalent(lhs, rhs, std::span<const Interval>{}, params, cex);
}
