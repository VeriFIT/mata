/** @file
 * @brief Merging the noodles of an equation that differ in one segment, shared by @c seg_nfa and @c seg_nfaintv.
 */

#ifndef MATA_APPLICATIONS_STRINGS_MERGE_NOODLES_HH_
#define MATA_APPLICATIONS_STRINGS_MERGE_NOODLES_HH_

#include <map>
#include <utility>
#include <vector>

#include "mata/applications/strings.hh"

namespace mata::applications::strings::internal {

/**
 * @brief Merge the noodles with equal counters that share every segment but one into one noodle whose segment there is
 *  the union of theirs, position by position.
 *
 * Segments are compared as objects (automaton and initial state), which noodlification shares between noodles, so no
 *  language is compared. Each merge keeps the tuples of segment words of the merged noodles exactly.
 * @param unite The segment of the union of the languages of the given segments.
 */
template <typename Segment, typename Unite>
std::vector<std::vector<std::pair<Segment, seg_nfa::VisitedEpsilonsCounterVector>>> merge_noodles(
	std::vector<std::vector<std::pair<Segment, seg_nfa::VisitedEpsilonsCounterVector>>>&& noodles, const Unite& unite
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

	std::vector<Segment> united{};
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
			for (const std::vector<size_t>& same : classes) {
				merged.push_back(std::move(members[same.front()]));
				if (same.size() == 1) { continue; }
				united.clear();
				united.push_back(segments[merged.back()[position]]);
				for (size_t other{1}; other < same.size(); ++other) {
					united.push_back(segments[members[same[other]][position]]);
				}
				merged.back()[position] = segments.size();
				segments.push_back(unite(united));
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
