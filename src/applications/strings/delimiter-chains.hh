/** @file
 * @brief Choosing the order of adjacent delimiters of an equation product, shared by @c seg_nfa and @c seg_nfaintv.
 */

#ifndef MATA_APPLICATIONS_STRINGS_DELIMITER_CHAINS_HH_
#define MATA_APPLICATIONS_STRINGS_DELIMITER_CHAINS_HH_

#include <algorithm>
#include <cstddef>
#include <optional>
#include <utility>
#include <vector>

#include "mata/types.hh"

namespace mata::applications::strings::internal {

/**
 * @brief Whether a delimiter transition of the automaton leads to a state with a transition over the other delimiter,
 *  that is, whether the order of adjacent delimiters is a choice at all.
 *
 * @param for_each_transition Called as `for_each_transition(state, visit)`; calls `visit(delimiter, target)` for
 *  every transition, @c delimiter being the delimiter read, or @c std::nullopt for a letter.
 */
template <class ForEachTransition>
bool has_adjacent_delimiters(const size_t num_of_states, const ForEachTransition& for_each_transition) {
	// The delimiters leaving each state, as a bit mask: 1 for the left delimiter, 2 for the right one.
	std::vector<unsigned char> leaving(num_of_states, 0);
	for (State state{0}; state < num_of_states; ++state) {
		for_each_transition(state, [&](const std::optional<unsigned> delimiter, State) {
			if (delimiter) { leaving[state] |= static_cast<unsigned char>(1U << *delimiter); }
		});
	}
	for (State state{0}; state < num_of_states; ++state) {
		if (leaving[state] == 0) { continue; }
		bool found{false};
		for_each_transition(state, [&](const std::optional<unsigned> delimiter, const State target) {
			if (delimiter && (leaving[target] & ~(1U << *delimiter)) != 0) { found = true; }
		});
		if (found) { return true; }
	}
	return false;
}

/**
 * @brief The number of sequences of delimiter transitions, one after another over letters, from an initial to a final
 *  state: the noodles of the automaton, up to the noodles told apart only by segments with the language {ε}.
 *
 * Counts in @c double: the counts only decide which of two orders of delimiters to keep, and grow exponentially.
 * @param for_each_transition As in @c has_adjacent_delimiters().
 */
template <class Initial, class IsFinal, class ForEachTransition>
double count_delimiter_chains(
	const size_t num_of_states,
	const Initial& initial,
	const IsFinal& is_final,
	const ForEachTransition& for_each_transition
) {
	// Each round spreads the chains entering states over the letters and moves them over one more delimiter. The
	//  delimiters of a path of an equation product are bounded, so the rounds end; the bound guards other automata.
	std::vector<double> entering(num_of_states, 0.0);
	std::vector<double> reaching(num_of_states, 0.0);
	std::vector<char> is_entry(num_of_states, 0);
	std::vector<char> is_touched(num_of_states, 0);
	std::vector<char> reached(num_of_states, 0);
	std::vector<State> entries{};
	std::vector<State> next_entries{};
	std::vector<State> touched{};
	std::vector<State> stack{};
	std::vector<State> closure{};
	const auto enter = [&](const State state, const double weight, std::vector<State>& into) {
		if (is_entry[state] == 0) {
			is_entry[state] = 1;
			into.push_back(state);
		}
		entering[state] += weight;
	};
	for (const State state : initial) { enter(state, 1.0, entries); }
	double chains{0.0};
	for (size_t round{0}; !entries.empty() && round <= num_of_states; ++round) {
		for (const State entry : entries) {
			// The states an entry reaches over letters, each once, whatever the number of letter paths.
			const double weight{entering[entry]};
			entering[entry] = 0.0;
			is_entry[entry] = 0;
			stack.assign(1, entry);
			reached[entry] = 1;
			closure.clear();
			while (!stack.empty()) {
				const State state{stack.back()};
				stack.pop_back();
				closure.push_back(state);
				for_each_transition(state, [&](const std::optional<unsigned> delimiter, const State target) {
					if (!delimiter && reached[target] == 0) {
						reached[target] = 1;
						stack.push_back(target);
					}
				});
			}
			for (const State state : closure) {
				reached[state] = 0;
				if (is_touched[state] == 0) {
					is_touched[state] = 1;
					touched.push_back(state);
				}
				reaching[state] += weight;
			}
		}
		for (const State state : touched) {
			const double weight{reaching[state]};
			reaching[state] = 0.0;
			is_touched[state] = 0;
			if (is_final(state)) { chains += weight; }
			for_each_transition(state, [&](const std::optional<unsigned> delimiter, const State target) {
				if (delimiter) { enter(target, weight, next_entries); }
			});
		}
		touched.clear();
		entries.swap(next_entries);
		next_entries.clear();
	}
	return chains;
}

/**
 * @brief Of the products with the left side's delimiter first, the right side's first, and the unordered one, the one
 *  with the fewest delimiter chains; ties keep @p lhs_first, then @p rhs_first.
 *
 * The operands' own EPSILON and EPSILON - 1 transitions read as delimiters, so an order can empty the nonempty
 *  @p unordered; an empty order, @c std::nullopt, is never kept.
 * @param count_chains Called as `count_chains(aut)`; the delimiter chains of `aut` (count_delimiter_chains()).
 */
template <class Aut, class CountChains>
Aut fewest_delimiter_chains(
	std::optional<Aut>&& lhs_first, std::optional<Aut>&& rhs_first, Aut&& unordered, const CountChains& count_chains
) {
	// Empty orders rank after every nonempty product, even one whose count overflows to infinity.
	const auto rank{[&](const std::optional<Aut>& aut) {
		return aut ? std::pair{false, count_chains(*aut)} : std::pair{true, 0.0};
	}};
	const std::pair<bool, double> lhs_first_rank{rank(lhs_first)};
	const std::pair<bool, double> rhs_first_rank{rank(rhs_first)};
	if (std::pair{false, count_chains(unordered)} < std::min(lhs_first_rank, rhs_first_rank)) {
		return std::move(unordered);
	}
	if (rhs_first_rank < lhs_first_rank) { return std::move(*rhs_first); }
	return std::move(*lhs_first);
}

} // namespace mata::applications::strings::internal

#endif // MATA_APPLICATIONS_STRINGS_DELIMITER_CHAINS_HH_
