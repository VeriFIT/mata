/** @file
 * @brief Products of interval NFAs, computed on the intervals: two entries synchronise on their overlap.
 *
 * Pairs are discovered in the order of @c mata::nfa::algorithms::product() and @c mata::nfa::is_intersection_empty()
 *  on the expanded automata: each overlap stands for its symbols, and the first of them discovers every pair the
 *  others would. So the products are the same, state numbers included, and so are the witnesses.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/two-dimensional-map.hh"

#include <algorithm>
#include <optional>
#include <span>
#include <utility>
#include <vector>

using namespace mata::nfaintv;

namespace {

using Entry = IntervalPost::Entry;

/// The entries of a post that synchronise, below @c first_epsilon, and those that move one side only, from
///  @c first_epsilon up. An entry holding @c first_epsilon belongs to both and is clipped on each side by the readers.
struct Sides {
	std::span<const Entry> ordinary;
	std::span<const Entry> epsilons;

	Sides(const IntervalPost& post, const Symbol first_epsilon) : Sides{post.entries(), first_epsilon} {}
	Sides(const std::span<const Entry> entries, const Symbol first_epsilon)
		: ordinary{entries.begin(), std::ranges::lower_bound(entries, first_epsilon, {}, &Entry::lo)},
		  epsilons{std::ranges::lower_bound(entries, first_epsilon, {}, &Entry::hi), entries.end()} {}
};

/**
 * @brief Calls @p visit(overlap, lhs_entry, rhs_entry) for the overlaps of the ordinary entries of @p lhs and @p rhs,
 *  in increasing order, while it returns true.
 * @return false if @p visit stopped the walk.
 */
template <typename Visit>
bool for_each_overlap(const Sides& lhs, const Sides& rhs, const Symbol first_epsilon, Visit&& visit) {
	size_t i{0};
	size_t j{0};
	while (i < lhs.ordinary.size() && j < rhs.ordinary.size()) {
		const Entry& a{lhs.ordinary[i]};
		const Entry& b{rhs.ordinary[j]};
		// An ordinary entry starts below first_epsilon, so first_epsilon - 1 does not wrap.
		const Symbol a_hi{std::min(a.hi, static_cast<Symbol>(first_epsilon - 1))};
		const Symbol b_hi{std::min(b.hi, static_cast<Symbol>(first_epsilon - 1))};
		const Symbol lo{std::max(a.lo, b.lo)};
		const Symbol hi{std::min(a_hi, b_hi)};
		if (lo <= hi && !visit(Interval{lo, hi}, a, b)) { return false; }
		if (a_hi < b_hi) {
			++i;
		} else {
			++j;
		}
	}
	return true;
}

/// The part of @p entry from @p first_epsilon up, where it moves one side only.
Interval epsilon_part(const Entry& entry, const Symbol first_epsilon) {
	return {std::max(entry.lo, first_epsilon), entry.hi};
}

} // namespace

NfaIntv algorithms::product(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	const Symbol first_epsilon,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* const product_map
) {
	NfaIntv product{};
	utils::TwoDimensionalMap<State, false> product_states{lhs.num_of_states(), rhs.num_of_states()};
	std::vector<std::pair<State, State>> pairs{}; // The pair of each product state.
	std::vector<State> worklist{};
	const auto get_or_create{[&](const State lhs_state, const State rhs_state) {
		const auto [state, inserted]{
			product_states.insert_if_absent(lhs_state, rhs_state, static_cast<State>(pairs.size()))
		};
		if (inserted) {
			pairs.emplace_back(lhs_state, rhs_state);
			worklist.push_back(state);
			if (product_map != nullptr) { (*product_map)[{lhs_state, rhs_state}] = state; }
			if (final_condition(lhs_state, rhs_state)) { product.final.insert(state); }
		}
		return state;
	}};

	for (const State lhs_state : lhs.initial) {
		for (const State rhs_state : rhs.initial) { product.initial.insert(get_or_create(lhs_state, rhs_state)); }
	}

	while (!worklist.empty()) {
		const State source{worklist.back()};
		worklist.pop_back();
		const auto [lhs_source, rhs_source]{pairs[source]};
		const Sides lhs_sides{lhs.delta[lhs_source], first_epsilon};
		const Sides rhs_sides{rhs.delta[rhs_source], first_epsilon};

		// Counting the overlaps first costs as much as growing the post, and leaves it no spare capacity.
		size_t num_of_overlaps{0};
		for_each_overlap(lhs_sides, rhs_sides, first_epsilon, [&](Interval, const Entry&, const Entry&) {
			++num_of_overlaps;
			return true;
		});
		IntervalPost post{};
		post.reserve(num_of_overlaps);
		for_each_overlap(
			lhs_sides, rhs_sides, first_epsilon, [&](const Interval overlap, const Entry& a, const Entry& b) {
				Targets targets{};
				targets.reserve(a.targets.size() * b.targets.size());
				for (const State lhs_target : a.targets) {
					for (const State rhs_target : b.targets) {
						targets.push_back(get_or_create(lhs_target, rhs_target));
					}
				}
				// The pairs are distinct, and so are their product states: sorting restores the order, nothing repeats.
				std::ranges::sort(targets);
				post.append(overlap, std::move(targets));
				return true;
			}
		);
		for (const Entry& entry : lhs_sides.epsilons) {
			const Interval interval{epsilon_part(entry, first_epsilon)};
			for (const State target : entry.targets) { post.add(interval, get_or_create(target, rhs_source)); }
		}
		for (const Entry& entry : rhs_sides.epsilons) {
			const Interval interval{epsilon_part(entry, first_epsilon)};
			for (const State target : entry.targets) { post.add(interval, get_or_create(lhs_source, target)); }
		}
		if (!post.empty()) { product.delta.mutable_post(source) = std::move(post); }
	}
	product.delta.allocate(pairs.size());
	return product;
}

bool mata::nfaintv::is_intersection_empty(
	const NfaIntv& lhs, const NfaIntv& rhs, Run* const witness, const Symbol first_epsilon
) {
	/// A visited pair and how it was reached: a pair reached from itself is initial.
	struct Visit {
		State lhs_state;
		State rhs_state;
		size_t parent;
		Symbol symbol;
	};
	utils::TwoDimensionalMap<State, false> visited{lhs.num_of_states(), rhs.num_of_states()};
	std::vector<Visit> visits{};
	std::vector<size_t> worklist{};
	std::optional<size_t> accepting{};
	// Records the pair; false once it is accepting, which stops the search.
	const auto visit{[&](const State lhs_state, const State rhs_state, const std::optional<size_t> parent,
						 const Symbol symbol) {
		const size_t index{visits.size()};
		if (!visited.insert_if_absent(lhs_state, rhs_state, static_cast<State>(index)).second) { return true; }
		visits.push_back(Visit{lhs_state, rhs_state, parent.value_or(index), symbol});
		if (lhs.final.contains(lhs_state) && rhs.final.contains(rhs_state)) {
			accepting = index;
			return false;
		}
		worklist.push_back(index);
		return true;
	}};

	for (const State lhs_state : lhs.initial) {
		for (const State rhs_state : rhs.initial) {
			if (!visit(lhs_state, rhs_state, std::nullopt, 0)) { break; }
		}
		if (accepting.has_value()) { break; }
	}
	while (!accepting.has_value() && !worklist.empty()) {
		const size_t source{worklist.back()};
		worklist.pop_back();
		const State lhs_source{visits[source].lhs_state};
		const State rhs_source{visits[source].rhs_state};
		const Sides lhs_sides{lhs.delta[lhs_source], first_epsilon};
		const Sides rhs_sides{rhs.delta[rhs_source], first_epsilon};
		const bool go_on{for_each_overlap(
			lhs_sides, rhs_sides, first_epsilon, [&](const Interval overlap, const Entry& a, const Entry& b) {
				for (const State lhs_target : a.targets) {
					for (const State rhs_target : b.targets) {
						if (!visit(lhs_target, rhs_target, source, overlap.lo)) { return false; }
					}
				}
				return true;
			}
		)};
		if (!go_on) { break; }
		const auto visit_epsilons{[&](const std::span<const Entry> entries, const bool lhs_moves) {
			for (const Entry& entry : entries) {
				const Symbol symbol{epsilon_part(entry, first_epsilon).lo};
				for (const State target : entry.targets) {
					const bool next{
						lhs_moves ? visit(target, rhs_source, source, symbol)
								  : visit(lhs_source, target, source, symbol)
					};
					if (!next) { return false; }
				}
			}
			return true;
		}};
		if (!visit_epsilons(lhs_sides.epsilons, true)) { break; }
		visit_epsilons(rhs_sides.epsilons, false);
	}

	if (!accepting.has_value()) { return true; }
	if (witness != nullptr) {
		// Epsilon moves happen on one side only and are left out, as by mata::nfa::is_intersection_empty().
		Word word{};
		for (size_t index{*accepting}; visits[index].parent != index; index = visits[index].parent) {
			if (visits[index].symbol < first_epsilon) { word.push_back(visits[index].symbol); }
		}
		std::ranges::reverse(word);
		witness->word = std::move(word);
		witness->path.clear();
	}
	return false;
}
