/** @file
 * @brief Determinization: mata::nfa::determinize(), the classical subset construction
 *  (algorithms::determinize_classical()), the "Four Russians" subset construction
 *  (algorithms::determinize_four_russians()), and their reductions.
 */

#include <functional>
#include <optional>
#include <string>

#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"

#include "../parameter.hh"
#include "determinize-internal.hh"

using namespace mata::nfa;
using mata::SubsetMap;
using mata::Symbol;
using mata::ffi::Determinization;
using mata::ffi::SubsetConstruction;
using mata::nfa::algorithms::DeterminizationReduction;
using mata::nfa::algorithms::FourRussiansOptions;
using mata::utils::OrdVector;

Determinization internal::parse_determinization(const ParameterMap& params) {
	const std::string& algorithm{mata::parameter::required(params, "algorithm", "determinize")};
	const auto reduction{mata::parameter::choose<DeterminizationReduction>(
		mata::parameter::value_or(params, "reduction", "none"), "reduction", "determinize",
		{{"none", DeterminizationReduction::None},
		 {"bisimulation", DeterminizationReduction::Bisimulation},
		 {"simulation", DeterminizationReduction::Simulation},
		 {"adaptive", DeterminizationReduction::Adaptive}}
	)};
	const auto construction{mata::parameter::choose<SubsetConstruction>(
		algorithm, "algorithm", "determinize",
		{{"four_russians", SubsetConstruction::FourRussians}, {"classical", SubsetConstruction::Classical}}
	)};
	return {.construction = construction, .reduction = reduction, .block_size = 0};
}

Nfa mata::nfa::algorithms::determinize_classical(
	const Nfa& aut,
	SubsetMap* subset_map,
	std::optional<std::function<bool(const Nfa&, const State, const StateSet&)>> macrostate_discover,
	const OrdVector<Symbol>* const restrict_to_symbols,
	const DeterminizationReduction reduction
) {
	return internal::determinize(
		aut, {.construction = SubsetConstruction::Classical, .reduction = reduction, .block_size = 0}, subset_map,
		macrostate_discover, restrict_to_symbols
	);
}

Nfa mata::nfa::algorithms::determinize_four_russians(
	const Nfa& aut,
	const FourRussiansOptions& options,
	SubsetMap* subset_map,
	std::optional<std::function<bool(const Nfa&, State, const StateSet&)>> macrostate_discover,
	const mata::utils::OrdVector<Symbol>* const restrict_to_symbols
) {
	return internal::determinize(
		aut,
		{.construction = SubsetConstruction::FourRussians,
		 .reduction = options.reduction,
		 .block_size = options.block_size},
		subset_map, macrostate_discover, restrict_to_symbols
	);
}

Nfa mata::nfa::determinize(
	const Nfa& aut,
	SubsetMap* subset_map,
	std::optional<std::function<bool(const Nfa&, const State, const StateSet&)>> macrostate_discover,
	const OrdVector<Symbol>* const restrict_to_symbols,
	const ParameterMap& params
) {
	return internal::determinize(
		aut, internal::parse_determinization(params), subset_map, macrostate_discover, restrict_to_symbols
	);
}
