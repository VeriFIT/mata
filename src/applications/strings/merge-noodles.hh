/** @file
 * @brief Merging the noodles of an equation that differ in one segment, shared by @c seg_nfa and @c seg_nfaintv.
 */

#ifndef MATA_APPLICATIONS_STRINGS_MERGE_NOODLES_HH_
#define MATA_APPLICATIONS_STRINGS_MERGE_NOODLES_HH_

#include <algorithm>
#include <map>
#include <utility>
#include <vector>

#include "mata/applications/strings.hh"

namespace mata::applications::strings::internal {

/**
 * @brief Drop the noodles subsumed by another noodle with equal counters that shares every segment but one, in which
 *  the language of the dropped noodle is included, position by position.
 *
 * Segments are compared as objects (automaton and initial state), which noodlification shares between noodles; only
 *  the segments at the one differing position are compared by language. The kept noodles have the tuples of segment
 *  words of all noodles, and no segment gets a new language (a union instead would make the later noodlifications of
 *  the variables of a noodle multiply their noodles).
 * @param included Whether the language of the first segment is included in that of the second.
 */
template <typename Segment, typename Included>
std::vector<std::vector<std::pair<Segment, seg_nfa::VisitedEpsilonsCounterVector>>> merge_noodles(
	std::vector<std::vector<std::pair<Segment, seg_nfa::VisitedEpsilonsCounterVector>>>&& noodles,
	const Included& included
) {
	using Counters = std::vector<seg_nfa::VisitedEpsilonsCounterVector>;
	// Segments by their number, and the noodles as numbers of segments, grouped by their counters in order of
	// appearance.
	std::vector<Segment> segments{};
	std::map<std::pair<const void*, State>, size_t> number_of{};
	std::map<Counters, size_t> group_of{};
	std::vector<Counters> counters{};
	std::vector<std::vector<std::vector<size_t>>> groups{};
	for (auto& noodle : noodles) {
		Counters key{};
		std::vector<size_t> numbers{};
		key.reserve(noodle.size());
		numbers.reserve(noodle.size());
		for (auto& [segment, counter] : noodle) {
			key.push_back(std::move(counter));
			const auto [it, inserted]{
				number_of.try_emplace({segment.automaton.get(), segment.initial}, segments.size())
			};
			if (inserted) { segments.push_back(std::move(segment)); }
			numbers.push_back(it->second);
		}
		const auto [group, inserted]{group_of.try_emplace(std::move(key), groups.size())};
		if (inserted) {
			counters.push_back(group->first);
			groups.emplace_back();
		}
		groups[group->second].push_back(std::move(numbers));
	}
	noodles.clear();

	std::map<std::pair<size_t, size_t>, bool> inclusion_of{};
	const auto is_included = [&](const size_t lhs, const size_t rhs) {
		if (lhs == rhs) { return true; }
		const auto [it, inserted]{inclusion_of.try_emplace({lhs, rhs}, false)};
		if (inserted) { it->second = included(segments[lhs], segments[rhs]); }
		return it->second;
	};
	for (size_t group{0}; group < groups.size(); ++group) {
		std::vector<std::vector<size_t>>& members{groups[group]};
		const size_t length{counters[group].size()};
		for (size_t position{0}; position < length && members.size() > 1; ++position) {
			// The members with the same segments outside the position, in order of appearance.
			std::map<std::vector<size_t>, size_t> class_of{};
			std::vector<std::vector<size_t>> classes{};
			for (size_t member{0}; member < members.size(); ++member) {
				std::vector<size_t> rest{members[member]};
				rest.erase(rest.begin() + static_cast<std::ptrdiff_t>(position));
				const auto [it, inserted]{class_of.try_emplace(std::move(rest), classes.size())};
				if (inserted) { classes.emplace_back(); }
				classes[it->second].push_back(member);
			}
			std::vector<std::vector<size_t>> merged{};
			merged.reserve(classes.size());
			std::vector<size_t> kept{};
			for (const std::vector<size_t>& same : classes) {
				// The members whose segment at the position is not included in that of another kept member.
				kept.clear();
				for (const size_t member : same) {
					const size_t segment{members[member][position]};
					if (std::ranges::any_of(kept, [&](const size_t other) {
							return is_included(segment, members[other][position]);
						})) {
						continue;
					}
					std::erase_if(kept, [&](const size_t other) {
						return is_included(members[other][position], segment);
					});
					kept.push_back(member);
				}
				std::ranges::sort(kept);
				for (const size_t member : kept) { merged.push_back(std::move(members[member])); }
			}
			members = std::move(merged);
		}
		for (const std::vector<size_t>& numbers : members) {
			auto& noodle{noodles.emplace_back()};
			noodle.reserve(numbers.size());
			for (size_t position{0}; position < numbers.size(); ++position) {
				noodle.emplace_back(segments[numbers[position]], counters[group][position]);
			}
		}
	}
	return std::move(noodles);
}

} // namespace mata::applications::strings::internal

#endif // MATA_APPLICATIONS_STRINGS_MERGE_NOODLES_HH_
