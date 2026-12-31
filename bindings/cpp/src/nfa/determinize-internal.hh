/** @file
 * @brief The determinization of NFAs over symbols and over intervals; not installed.
 */

#ifndef MATA_SRC_NFA_DETERMINIZE_INTERNAL_HH_
#define MATA_SRC_NFA_DETERMINIZE_INTERNAL_HH_

#include <functional>
#include <optional>

#include "../ffi/bridge/determinize.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "mata/nfa/algorithms.hh"

namespace mata::nfa::internal {

/// The determinization that the parameters of @c determinize() choose.
ffi::Determinization parse_determinization(const ParameterMap& params);

/// Determinizes @p aut.
/// @param symbols The symbols that the DFA reads, or @c nullptr for all.
template <class Automaton, class Symbols>
Automaton determinize(
	const Automaton& aut,
	const ffi::Determinization& options,
	SubsetMap* const subset_map,
	const std::optional<std::function<bool(const Automaton&, State, const StateSet&)>>& macrostate_discover,
	const Symbols* const symbols
) {
	const bool is_restricted{symbols != nullptr};
	const Symbols no_symbols{};
	const Symbols& kept_symbols{is_restricted ? *symbols : no_symbols};
	Automaton result{};
	if (!macrostate_discover.has_value()) {
		ffi::Macrostates macrostates{subset_map};
		ffi::check(ffi::determinize(aut, options, is_restricted, kept_symbols, result, macrostates));
		return result;
	}

	using Base = AutomatonBase<decltype(aut.delta)>;
	using Signature = bool(const Base&, State, ffi::StateList);
	const std::function<Signature> discover{[&](const Base& dfa, const State state, const ffi::StateList macrostate) {
		const StateSet states{ffi::to_state_set(macrostate)};
		if (subset_map != nullptr) { subset_map->insert_or_assign(states, state); }
		return (*macrostate_discover)(static_cast<const Automaton&>(dfa), state, states);
	}};
	const ffi::Visitor<Signature> observer{discover, false};
	observer.check(ffi::determinize_while(aut, options, is_restricted, kept_symbols, observer, result));
	// Without transitions there is only the initial macrostate and no call for it.
	if (subset_map != nullptr && aut.delta.num_of_transitions() == 0) {
		subset_map->insert_or_assign(StateSet{aut.initial}, 0);
	}
	return result;
}

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_DETERMINIZE_INTERNAL_HH_
