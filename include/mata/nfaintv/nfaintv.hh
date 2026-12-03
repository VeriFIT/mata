/** @file
 * @brief NFAs whose transitions are labelled by symbol intervals.
 *
 * @c NfaIntv stores one transition per maximal interval of symbols with equal targets, where @c mata::nfa::Nfa stores
 *  one per symbol. Operations that treat symbols as opaque labels run on @c mata::nfa::Nfa through an
 *  @c AlphabetPartition: the intervals of the operands are cut at their common boundaries, the resulting elementary
 *  intervals are numbered densely, the existing algorithm runs on the numbered automata, and its result is mapped
 *  back.
 */

#ifndef MATA_NFAINTV_NFAINTV_HH
#define MATA_NFAINTV_NFAINTV_HH

#include "mata/core/automaton.hh"
#include "mata/nfa/nfa.hh"
#include "mata/nfaintv/delta.hh"
#include "mata/nfaintv/types.hh"

#include <functional>
#include <initializer_list>
#include <span>
#include <vector>

namespace mata::nfaintv {

/// An NFA whose transitions are labelled by symbol intervals.
class NfaIntv : public AutomatonBase<Delta> {
  public:
	using Base = AutomatonBase<Delta>;
	using Base::Base;

	/// Adds a state with no transitions and returns it.
	State add_state() { return Base::add_state(); }
	/// Makes @p state a state of the automaton, with every state below it, and returns it.
	State add_state(const State state) { return Base::add_state(state); }
	using Base::clear;

	void add_transition(const State source, const Interval interval, const State target) {
		delta.add(source, interval, target);
	}
	void add_transition(const State source, const Symbol symbol, const State target) {
		delta.add(source, Interval{symbol}, target);
	}

	/// Converts @p nfa, merging runs of consecutive symbols with equal targets into one interval.
	static NfaIntv from_nfa(const nfa::Nfa& nfa);
	/**
	 * @brief The same automaton with one transition per symbol.
	 * @warning Expands every interval symbol by symbol: an interval over the whole symbol space gives four billion
	 *  transitions. Operations go through an @c AlphabetPartition instead.
	 */
	nfa::Nfa to_nfa() const;

	/// Is @p symbol a key of the epsilon interval?
	static bool is_epsilon(const Symbol symbol) { return symbol == EPSILON; }
};

/**
 * @brief The coarsest partition of the symbol space that respects a set of intervals: every interval is a union of
 *  its elementary intervals. Elementary intervals are numbered in order, so the numbering keeps the order of symbols.
 *
 * The epsilon interval @c [EPSILON, EPSILON] is always elementary and is numbered @c EPSILON, so the epsilon handling
 *  of @c mata::nfa algorithms carries over. Every other elementary interval gets a number below the number of
 *  elementary intervals.
 */
class AlphabetPartition {
  public:
	AlphabetPartition() { finish(); }
	/// The partition respecting the intervals of @p automata and @p intervals.
	explicit AlphabetPartition(
		std::initializer_list<std::reference_wrapper<const NfaIntv>> automata, std::span<const Interval> intervals = {}
	);
	explicit AlphabetPartition(std::span<const NfaIntv* const> automata, std::span<const Interval> intervals = {});

	/// The number of elementary intervals, including the epsilon one.
	size_t size() const { return starts_.size(); }
	/// The numbers of the first and last elementary interval inside @p interval.
	std::pair<Symbol, Symbol> numbers(Interval interval) const;
	/// The number of the elementary interval holding @p symbol.
	Symbol number(Symbol symbol) const;
	/// The elementary interval numbered @p number.
	Interval interval(Symbol number) const;
	/// A symbol of the elementary interval numbered @p number: its lowest one.
	Symbol representative(const Symbol number) const { return interval(number).lo; }

	/// @p aut with every interval replaced by the numbers of its elementary intervals.
	nfa::Nfa to_nfa(const NfaIntv& aut) const;
	/// @p nfa over numbers, with every number replaced by its elementary interval and touching intervals merged.
	NfaIntv from_nfa(const nfa::Nfa& nfa) const;
	/// @p intervals as the ordered set of the numbers of their elementary intervals.
	utils::OrdVector<Symbol> to_symbols(std::span<const Interval> intervals) const;
	/// @p word over numbers as a word over symbols, each number replaced by its representative.
	Word to_word(const Word& word) const;

  private:
	void cut(Interval interval);
	void finish();

	std::vector<Symbol> starts_{}; ///< The lowest symbol of each elementary interval, ascending; the last is EPSILON.
};

} // namespace mata::nfaintv

namespace mata {
extern template class AutomatonBase<nfaintv::Delta>;
} // namespace mata

#endif // MATA_NFAINTV_NFAINTV_HH
