/** @file
 * @brief Inclusion, equivalence and universality of automata over symbols or over intervals; not installed.
 */

#ifndef MATA_SRC_INCLUSION_HH_
#define MATA_SRC_INCLUSION_HH_

#include <algorithm>
#include <utility>

#include "ffi/bridge/inclusion.hh"
#include "ffi/check.hh"
#include "ffi/results.hh"
#include "mata/alphabet.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/nfaintv.hh"

namespace mata::internal {

/// @param[out] cex Gets the counterexample, or an empty run if there is none, unless it is null.
template <typename Automaton>
bool is_included_by(
	const ffi::InclusionAlgorithm algorithm, const Automaton& smaller, const Automaton& bigger, Run* const cex
) {
	bool is_included{false};
	ffi::Counterexample counterexample{cex};
	ffi::check(ffi::is_included(smaller, bigger, algorithm, is_included, counterexample));
	return is_included;
}

/// @param[out] cex Gets the counterexample, or an empty run if there is none, unless it is null.
template <typename Automaton>
bool are_equivalent_by(
	const ffi::InclusionAlgorithm algorithm, const Automaton& lhs, const Automaton& rhs, Run* const cex
) {
	bool are_equivalent{false};
	ffi::Counterexample counterexample{cex};
	ffi::check(ffi::are_equivalent(lhs, rhs, algorithm, are_equivalent, counterexample));
	return are_equivalent;
}

/// @name Automata and alphabets for the algorithms that read @c EPSILON as a letter
///@{

// EPSILON is the largest symbol, and it shares no interval, so only the last entry of a post can have it.
inline bool reads_epsilon(const StatePost& post) { return !post.empty() && post.back().symbol == nfa::EPSILON; }
inline bool reads_epsilon(const nfaintv::IntervalPost& post) {
	return !post.empty() && post.entries().back().lo == nfaintv::EPSILON;
}

/// Whether @p automaton has a transition under @c EPSILON.
template <typename Automaton> bool contains_epsilon(const Automaton& automaton) {
	for (State state{0}; state < automaton.delta.num_of_states(); ++state) {
		if (reads_epsilon(automaton.delta[state])) { return true; }
	}
	return false;
}

/// @p automaton without epsilon transitions, stored in @p storage only if @p automaton has some.
template <typename Automaton> const Automaton& epsilon_free(const Automaton& automaton, Automaton& storage) {
	if (!contains_epsilon(automaton)) { return automaton; }
	storage = remove_epsilon(automaton);
	return storage;
}

/// @p alphabet without @c EPSILON, stored in @p storage only if @p alphabet has it.
inline const Alphabet& epsilon_free(const Alphabet& alphabet, EnumAlphabet& storage) {
	utils::OrdVector<Symbol> symbols{alphabet.get_alphabet_symbols()};
	if (symbols.empty() || symbols.back() != nfa::EPSILON) { return alphabet; }
	symbols.pop_back();
	storage = EnumAlphabet{std::move(symbols)};
	return storage;
}

///@}

} // namespace mata::internal

#endif // MATA_SRC_INCLUSION_HH_
