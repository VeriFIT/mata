/** @file
 * @brief Interval NFAs: queries of the graph, conversions and the alphabet partition.
 */

#include "mata/nfaintv/nfaintv.hh"

#include "../ffi/bridge/automaton.hh"
#include "../ffi/bridge/intervals.hh"
#include "../ffi/check.hh"
#include "../ffi/text.hh"

#include <algorithm>
#include <limits>
#include <stdexcept>

using namespace mata::nfaintv;
using mata::BoolVector;
using mata::nfa::Nfa;
using mata::utils::sorted_unique;
using mata::utils::SparseSet;

/// @name Members of the automaton written in Rust
///@{
template <> BoolVector mata::AutomatonBase<Delta>::reachable_states_(const SparseSet<State>& initial_states) const {
	BoolVector reachable{};
	ffi::check(ffi::reachable_states(*this, initial_states, reachable));
	return reachable;
}

template <> mata::StateSet mata::AutomatonBase<Delta>::get_terminating_states() const {
	BoolVector terminating{};
	ffi::check(ffi::terminating_states(*this, terminating));
	std::vector<State> states{};
	return StateSet{sorted_unique, std::move(terminating.get_elements(states))};
}

template <>
BoolVector mata::AutomatonBase<Delta>::get_useful_states(
	const std::optional<std::reference_wrapper<const SparseSet<State>>> initial_states,
	const std::optional<std::reference_wrapper<const SparseSet<State>>> final_states
) const {
	BoolVector useful{};
	ffi::check(ffi::useful_states(*this, initial_states.value_or(initial), final_states.value_or(final), useful));
	return useful;
}

template <> std::vector<mata::State> mata::AutomatonBase<Delta>::distances_from_initial() const {
	std::vector<State> distances{};
	distances.reserve(num_of_states() + 1);
	ffi::check(ffi::distances_from_initial(*this, distances));
	distances.push_back(std::numeric_limits<State>::max());
	return distances;
}

template <> std::vector<mata::State> mata::AutomatonBase<Delta>::distances_to_final() const {
	std::vector<State> distances{};
	distances.reserve(num_of_states() + 1);
	ffi::check(ffi::distances_to_final(*this, distances));
	distances.push_back(std::numeric_limits<State>::max());
	return distances;
}

template <> bool mata::AutomatonBase<Delta>::find_accepting_path_(std::vector<State>& path) const {
	std::vector<State> found{};
	ffi::check(ffi::accepting_path(*this, found));
	if (found.empty()) { return false; }
	path = std::move(found);
	return true;
}

template <> bool mata::AutomatonBase<Delta>::has_no_accepting_path() const {
	bool is_empty{false};
	ffi::check(ffi::is_lang_empty(*this, is_empty));
	return is_empty;
}

template <> bool mata::AutomatonBase<Delta>::is_acyclic() const {
	bool is_acyclic{false};
	ffi::check(ffi::is_acyclic(*this, is_acyclic));
	return is_acyclic;
}
///@}

template class mata::AutomatonBase<Delta>;

// Rust code reads and writes these types in place.
static_assert(std::is_standard_layout_v<AlphabetPartition> && sizeof(AlphabetPartition) == 3 * sizeof(std::size_t));

NfaIntv NfaIntv::from_nfa(const Nfa& nfa) {
	NfaIntv result{};
	ffi::check(ffi::to_intervals(nfa, result));
	return result;
}

Nfa NfaIntv::to_nfa() const {
	Nfa result{};
	ffi::check(ffi::to_symbols(*this, result));
	return result;
}

AlphabetPartition::AlphabetPartition(
	const std::initializer_list<std::reference_wrapper<const NfaIntv>> automata,
	const std::span<const Interval> intervals
) {
	std::vector<const NfaIntv::Base*> pointers{};
	pointers.reserve(automata.size());
	for (const NfaIntv& aut : automata) { pointers.push_back(&aut); }
	respect(pointers, intervals);
}

AlphabetPartition::AlphabetPartition(
	const std::span<const NfaIntv* const> automata, const std::span<const Interval> intervals
) {
	respect(std::vector<const NfaIntv::Base*>{automata.begin(), automata.end()}, intervals);
}

void AlphabetPartition::respect(
	const std::span<const NfaIntv::Base* const> automata, const std::span<const Interval> intervals
) {
	ffi::check(ffi::partition(automata, intervals, starts_));
}

Symbol AlphabetPartition::number(const Symbol symbol) const {
	if (symbol == EPSILON) { return EPSILON; }
	return static_cast<Symbol>(std::ranges::upper_bound(starts_, symbol) - starts_.begin() - 1);
}

std::pair<Symbol, Symbol> AlphabetPartition::numbers(const Interval interval) const {
	if (interval.is_epsilon()) { return {EPSILON, EPSILON}; }
	if (interval.hi == EPSILON) {
		throw std::invalid_argument("AlphabetPartition: an interval joins ordinary symbols and EPSILON");
	}
	return {number(interval.lo), number(interval.hi)};
}

Interval AlphabetPartition::interval(const Symbol number) const {
	if (number == EPSILON) { return Interval{EPSILON}; }
	if (number + size_t{1} >= starts_.size()) {
		throw std::out_of_range("AlphabetPartition: no elementary interval with this number");
	}
	return {starts_[number], static_cast<Symbol>(starts_[number + 1] - 1)};
}

Nfa AlphabetPartition::to_nfa(const NfaIntv& aut) const {
	Nfa result{};
	ffi::check(ffi::partition_to_nfa(starts_, aut, result));
	return result;
}

NfaIntv AlphabetPartition::from_nfa(const Nfa& nfa) const {
	NfaIntv result{};
	ffi::check(ffi::partition_from_nfa(starts_, nfa, result));
	return result;
}

mata::utils::OrdVector<Symbol> AlphabetPartition::to_symbols(const std::span<const Interval> intervals) const {
	std::vector<Symbol> symbols;
	for (const Interval interval : intervals) {
		const auto [first, last]{numbers(interval)};
		for (uint64_t number{first}; number <= last; ++number) { symbols.push_back(static_cast<Symbol>(number)); }
	}
	return utils::OrdVector<Symbol>{symbols};
}

Word AlphabetPartition::to_word(const Word& word) const {
	Word result;
	result.reserve(word.size());
	for (const Symbol number : word) { result.push_back(representative(number)); }
	return result;
}
