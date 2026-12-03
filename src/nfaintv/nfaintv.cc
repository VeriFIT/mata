/** @file
 * @brief Interval NFAs: conversions and the alphabet partition.
 */

#include "mata/nfaintv/nfaintv.hh"

#include <algorithm>
#include <stdexcept>

using namespace mata::nfaintv;
using mata::nfa::Nfa;

template class mata::AutomatonBase<Delta>;

namespace {
/// Copies the initial and final states of @p from to @p to.
template <typename From, typename To> void copy_initial_and_final(const From& from, To& to) {
	for (const State state : from.initial) { to.initial.insert(state); }
	for (const State state : from.final) { to.final.insert(state); }
}
} // namespace

NfaIntv NfaIntv::from_nfa(const Nfa& nfa) {
	NfaIntv result{nfa.num_of_states()};
	for (State source{0}; source < nfa.num_of_states(); ++source) {
		IntervalPost& post{result.delta.mutable_post(source)};
		for (const auto& symbol_post : nfa.delta[source]) {
			post.append(Interval{symbol_post.symbol}, Targets{symbol_post.targets.span()});
		}
	}
	copy_initial_and_final(nfa, result);
	return result;
}

Nfa NfaIntv::to_nfa() const {
	Nfa result{num_of_states()};
	for (State source{0}; source < delta.num_of_states(); ++source) {
		auto& state_post{result.delta.mutable_state_post(source)};
		for (const auto& entry : delta[source].entries()) {
			for (uint64_t symbol{entry.lo}; symbol <= entry.hi; ++symbol) {
				state_post.push_back(nfa::SymbolPost{static_cast<Symbol>(symbol), entry.targets});
			}
		}
	}
	copy_initial_and_final(*this, result);
	return result;
}

AlphabetPartition::AlphabetPartition(
	const std::initializer_list<std::reference_wrapper<const NfaIntv>> automata,
	const std::span<const Interval> intervals
) {
	for (const NfaIntv& aut : automata) {
		for (State source{0}; source < aut.delta.num_of_states(); ++source) {
			for (const auto& entry : aut.delta[source].entries()) { cut(entry.interval()); }
		}
	}
	for (const Interval interval : intervals) { cut(interval); }
	finish();
}

AlphabetPartition::AlphabetPartition(
	const std::span<const NfaIntv* const> automata, const std::span<const Interval> intervals
) {
	for (const NfaIntv* aut : automata) {
		for (State source{0}; source < aut->delta.num_of_states(); ++source) {
			for (const auto& entry : aut->delta[source].entries()) { cut(entry.interval()); }
		}
	}
	for (const Interval interval : intervals) { cut(interval); }
	finish();
}

void AlphabetPartition::cut(const Interval interval) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("AlphabetPartition: an interval with lo > hi"); }
	starts_.push_back(interval.lo);
	if (interval.hi < EPSILON) { starts_.push_back(interval.hi + 1); }
}

void AlphabetPartition::finish() {
	starts_.push_back(0);
	starts_.push_back(EPSILON);
	std::ranges::sort(starts_);
	starts_.erase(std::ranges::unique(starts_).begin(), starts_.end());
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
	Nfa result{aut.num_of_states()};
	for (State source{0}; source < aut.delta.num_of_states(); ++source) {
		auto& state_post{result.delta.mutable_state_post(source)};
		for (const auto& entry : aut.delta[source].entries()) {
			const auto [first, last]{numbers(entry.interval())};
			for (uint64_t number{first}; number <= last; ++number) {
				state_post.push_back(nfa::SymbolPost{static_cast<Symbol>(number), entry.targets});
			}
		}
	}
	copy_initial_and_final(aut, result);
	return result;
}

NfaIntv AlphabetPartition::from_nfa(const Nfa& nfa) const {
	NfaIntv result{nfa.num_of_states()};
	for (State source{0}; source < nfa.num_of_states(); ++source) {
		IntervalPost& post{result.delta.mutable_post(source)};
		// Numbers keep the order of symbols, so the intervals arrive in order.
		for (const auto& symbol_post : nfa.delta[source]) {
			post.append(interval(symbol_post.symbol), Targets{symbol_post.targets.span()});
		}
	}
	copy_initial_and_final(nfa, result);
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
