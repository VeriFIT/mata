/** @file
 * @brief The union of the sorted target sets of several symbol posts, as one sorted set.
 */

#ifndef MATA_UNITE_TARGET_SETS_HH
#define MATA_UNITE_TARGET_SETS_HH

#include <algorithm>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <vector>

#include "mata/types.hh"
#include "mata/utils/detail/bitmap.hh"

namespace mata::internal {

/// Frontier sets with fewer states are kept sorted and duplicate-free on insertion.
inline constexpr size_t MIN_GATHERED_FRONTIER_TARGETS{32};
/// Bound of the frontier bitmap (8 KiB).
inline constexpr size_t MAX_FRONTIER_BITMAP_WORDS{1'024};

/// Insert @p state into the frontier set @p states: in order while it is small, appended with duplicates afterwards.
inline void insert_frontier_target(std::vector<State>& states, const State state) {
	if (states.size() >= MIN_GATHERED_FRONTIER_TARGETS) {
		states.push_back(state);
		return;
	}
	const auto it{std::ranges::lower_bound(states, state)};
	if (it == states.end() || *it != state) { states.insert(it, state); }
}

/// Sort and deduplicate the frontier set @p states, through the reused bitmap @p words when it is dense.
inline void sort_and_deduplicate_frontier(std::vector<State>& states, std::vector<uint64_t>& words) {
	if (states.size() < MIN_GATHERED_FRONTIER_TARGETS) { return; }
	// Duplicate-heavy gathers usually find an inversion at the first source boundary; ordered unique ones need no work.
	if (std::ranges::adjacent_find(states, [](const State lhs, const State rhs) { return lhs >= rhs; }) ==
		states.end()) {
		return;
	}
	const auto [min_it, max_it]{std::ranges::minmax_element(states)};
	const utils::detail::BitmapWindow window{*min_it, *max_it};
	const size_t num_of_words{window.num_of_words};
	if (num_of_words > states.size() || num_of_words > MAX_FRONTIER_BITMAP_WORDS) {
		utils::sort_and_rmdupl(states);
		return;
	}
	words.assign(num_of_words, 0);
	const utils::detail::BitSpan bits{words};
	const size_t base{window.first_bit()};
	for (const State state : states) { bits.set(state - base); }
	states.clear();
	bits.for_each([&](const size_t bit) { states.push_back(static_cast<State>(base + bit)); });
}

/**
 * @brief The union of the target sets @p targets_of gives for the elements of @p posts.
 *
 * One set is copied and two are merged. More are marked in a bitmap over the words spanning the targets when there
 *  are no more words than targets, which costs the targets and the words instead of a sort; otherwise they are sorted
 *  once. @p words and @p buffer are reused scratch.
 */
template <class Posts, class TargetsOf>
StateSet unite_target_sets(
	const Posts& posts, TargetsOf&& targets_of, std::vector<uint64_t>& words, std::vector<State>& buffer
) {
	const size_t num_of_posts{static_cast<size_t>(std::ranges::distance(posts))};
	if (num_of_posts == 0) { return {}; }
	const auto first{std::ranges::begin(posts)};
	if (num_of_posts == 1) {
		const auto& targets{targets_of(*first)};
		StateSet result{StateSet::with_reserved(targets.size())};
		std::ranges::copy(targets, std::back_inserter(result));
		return result;
	}
	if (num_of_posts == 2) {
		const auto& lhs{targets_of(*first)};
		const auto& rhs{targets_of(*std::next(first))};
		StateSet result{StateSet::with_reserved(lhs.size() + rhs.size())};
		std::ranges::set_union(lhs, rhs, std::back_inserter(result));
		return result;
	}

	size_t num_of_targets{0};
	State min_target{Limits::max_state};
	State max_target{0};
	for (const auto& post : posts) {
		const auto& targets{targets_of(post)};
		if (targets.empty()) { continue; }
		num_of_targets += targets.size();
		min_target = std::min(min_target, targets.front());
		max_target = std::max(max_target, targets.back());
	}
	if (num_of_targets == 0) { return {}; }

	const utils::detail::BitmapWindow window{min_target, max_target};
	if (window.num_of_words <= num_of_targets) {
		words.assign(window.num_of_words, 0);
		const utils::detail::BitSpan bits{words};
		for (const auto& post : posts) {
			for (const State target : targets_of(post)) { bits.set(target - window.first_bit()); }
		}
		size_t num_of_unique{0};
		for (const uint64_t word : words) { num_of_unique += static_cast<size_t>(std::popcount(word)); }
		StateSet result{StateSet::with_reserved(num_of_unique)};
		bits.for_each([&](const size_t bit) { result.push_back(static_cast<State>(window.first_bit() + bit)); });
		return result;
	}

	buffer.clear();
	buffer.reserve(num_of_targets);
	for (const auto& post : posts) {
		const auto& targets{targets_of(post)};
		buffer.insert(buffer.end(), targets.begin(), targets.end());
	}
	std::ranges::sort(buffer);
	buffer.erase(std::ranges::unique(buffer).begin(), buffer.end());
	// The buffer is reused by the next call, so its content is copied out rather than moved.
	StateSet result{StateSet::with_reserved(buffer.size())};
	for (const State target : buffer) { result.push_back(target); }
	return result;
}

} // namespace mata::internal

#endif // MATA_UNITE_TARGET_SETS_HH
