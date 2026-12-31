/** @file
 * @brief Determinization, minimization and complement of interval NFAs.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"

#include "../ffi/bridge/determinize.hh"
#include "../nfa/determinize-internal.hh"
#include "../parameter.hh"

#include <algorithm>

using namespace mata::nfaintv;
using mata::ParameterMap;
using mata::SubsetMap;
using mata::ffi::Complementation;
using mata::ffi::Determinization;
using mata::ffi::SubsetConstruction;

namespace {

/// @param symbols The alphabet of the complement; empty means no symbols.
NfaIntv complement_over(const NfaIntv& aut, const std::span<const Interval> symbols, const Complementation algorithm) {
	NfaIntv result{};
	mata::ffi::check(mata::ffi::complement(aut, symbols, algorithm, result));
	return result;
}

/// The alphabet of a complement: @p alphabet, or the ordinary intervals used by @p aut when it is empty.
std::vector<Interval> complement_alphabet(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (!alphabet.empty()) { return {alphabet.begin(), alphabet.end()}; }
	std::vector<Interval> used{aut.get_used_intervals()};
	if (!used.empty() && used.back().is_epsilon()) { used.pop_back(); }
	return used;
}

/// The algorithm that @p params select. Throws for an unknown one.
Complementation complement_algorithm(const ParameterMap& params) {
	return mata::parameter::choose<Complementation>(
		params, "algorithm", "complement",
		{{"classical", Complementation::Classical}, {"brzozowski", Complementation::Brzozowski}}
	);
}

} // namespace

NfaIntv algorithms::determinize_four_russians(
	const NfaIntv& aut,
	const FourRussiansOptions& options,
	SubsetMap* const subset_map,
	std::optional<MacrostateDiscover> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols
) {
	return nfa::internal::determinize(
		aut,
		{.construction = SubsetConstruction::FourRussians,
		 .reduction = options.reduction,
		 .block_size = options.block_size},
		subset_map, macrostate_discover, restrict_to_symbols
	);
}

NfaIntv algorithms::determinize_classical(
	const NfaIntv& aut,
	SubsetMap* const subset_map,
	std::optional<MacrostateDiscover> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols,
	const DeterminizationReduction reduction
) {
	return nfa::internal::determinize(
		aut, {.construction = SubsetConstruction::Classical, .reduction = reduction, .block_size = 0}, subset_map,
		macrostate_discover, restrict_to_symbols
	);
}

NfaIntv mata::nfaintv::determinize(
	const NfaIntv& aut,
	SubsetMap* const subset_map,
	std::optional<std::function<bool(const NfaIntv&, State, const StateSet&)>> macrostate_discover,
	const std::vector<Interval>* const restrict_to_symbols,
	const ParameterMap& params
) {
	// A deterministic automaton needs no algorithm.
	const bool has_reduction{parameter::value_or(params, "reduction", "none") != "none"};
	const Determinization options{
		!has_reduction && aut.is_deterministic()
			? Determinization{.construction = SubsetConstruction::Classical, .reduction = nfa::algorithms::DeterminizationReduction::None, .block_size = 0}
			: nfa::internal::parse_determinization(params)
	};
	return nfa::internal::determinize(aut, options, subset_map, macrostate_discover, restrict_to_symbols);
}

NfaIntv mata::nfaintv::as_dfa(const NfaIntv& aut) { return aut.is_deterministic() ? aut : determinize(aut); }

NfaIntv mata::nfaintv::as_dfa(NfaIntv&& aut) {
	if (aut.is_deterministic()) { return std::move(aut); }
	return determinize(aut);
}

NfaIntv algorithms::minimize_brzozowski(const NfaIntv& aut) {
	NfaIntv result{};
	ffi::check(ffi::minimize_brzozowski(aut, result));
	return result;
}

NfaIntv algorithms::minimize_hopcroft(const NfaIntv& dfa_trimmed) {
	NfaIntv result{};
	ffi::check(ffi::minimize_dfa(dfa_trimmed, result));
	return result;
}

NfaIntv algorithms::minimize_hopcroft_nondet(const NfaIntv& aut) {
	NfaIntv result{};
	ffi::check(ffi::minimize(aut, result));
	return result;
}

NfaIntv algorithms::minimize_auto(const NfaIntv& aut) { return minimize_hopcroft_nondet(aut); }

NfaIntv mata::nfaintv::minimize(const NfaIntv& aut, const ParameterMap& params) {
	const auto algorithm{parameter::choose<decltype(&algorithms::minimize_auto)>(
		params, "algorithm", __func__,
		{{"auto", algorithms::minimize_auto},
		 {"brzozowski", algorithms::minimize_brzozowski},
		 {"hopcroft", algorithms::minimize_hopcroft},
		 {"hopcroft_nondet", algorithms::minimize_hopcroft_nondet}}
	)};
	return algorithm(aut);
}

bool NfaIntv::is_minimal() const {
	bool is_minimal{false};
	ffi::check(ffi::is_minimal(*this, is_minimal));
	return is_minimal;
}

NfaIntv algorithms::complement_classical(const NfaIntv& aut, const std::span<const Interval> symbols) {
	if (symbols.empty()) { return complement_over(aut, aut.get_used_intervals(), Complementation::Classical); }
	return complement_over(aut, symbols, Complementation::Classical);
}

NfaIntv algorithms::complement_brzozowski(const NfaIntv& aut, const std::span<const Interval> symbols) {
	if (symbols.empty()) { return complement_over(aut, aut.get_used_intervals(), Complementation::Brzozowski); }
	return complement_over(aut, symbols, Complementation::Brzozowski);
}

NfaIntv mata::nfaintv::complement(
	const NfaIntv& aut, const std::span<const Interval> alphabet, const ParameterMap& params
) {
	return complement_over(aut, complement_alphabet(aut, alphabet), complement_algorithm(params));
}

NfaIntv mata::nfaintv::complement(NfaIntv&& aut, const std::span<const Interval> alphabet, const ParameterMap& params) {
	const std::vector<Interval> symbols{complement_alphabet(aut, alphabet)};
	ffi::check(ffi::complement_in_place(aut, symbols, complement_algorithm(params)));
	return std::move(aut);
}
