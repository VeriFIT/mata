/** @file
 * @brief The transition relation of interval NFAs.
 */

#include "mata/nfaintv/delta.hh"

#include <algorithm>
#include <cstdint>
#include <stdexcept>
#include <utility>

using namespace mata::nfaintv;

namespace {
/// Replaces @p count entries from @p first by @p replacement, shifting the tail at most once.
void splice(
	std::vector<IntervalPost::Entry>& entries,
	const size_t first,
	const size_t count,
	std::vector<IntervalPost::Entry>&& replacement
) {
	const size_t n_new{replacement.size()};
	const auto at{[&](const size_t i) { return entries.begin() + static_cast<std::ptrdiff_t>(i); }};
	if (n_new > count) {
		entries.insert(at(first + count), n_new - count, IntervalPost::Entry{});
	} else {
		entries.erase(at(first + n_new), at(first + count));
	}
	std::move(replacement.begin(), replacement.end(), at(first));
}

/// Throws for an empty interval and for one that joins ordinary symbols and @c EPSILON.
void check_interval(const Interval interval) {
	if (interval.lo > interval.hi) { throw std::invalid_argument("an interval with lo > hi"); }
	if (interval.hi == EPSILON && interval.lo != EPSILON) {
		throw std::invalid_argument("an interval joins ordinary symbols and EPSILON");
	}
}
} // namespace

const Targets* IntervalPost::find(const Symbol symbol) const {
	// Disjoint and sorted: ordered by `hi` exactly as by `lo`.
	const auto it{std::ranges::lower_bound(entries_, symbol, {}, &Entry::hi)};
	return it != entries_.end() && it->lo <= symbol ? &it->targets : nullptr;
}

void IntervalPost::add(const Interval interval, const State target) {
	check_interval(interval);
	const uint64_t lo{interval.lo};
	const uint64_t end{uint64_t{interval.hi} + 1};
	// The entries touching or overlapping the interval: only they can split or merge.
	const auto first{std::ranges::lower_bound(entries_, lo, {}, [](const Entry& e) { return uint64_t{e.hi} + 1; })};
	auto last{first};
	while (last != entries_.end() && uint64_t{last->lo} <= end) { ++last; }

	std::vector<Entry> out;
	out.reserve(static_cast<size_t>(2 * (last - first) + 1));
	const auto push{[&](const uint64_t l, const uint64_t h, Targets&& targets) {
		if (!out.empty() && internal::touches(out.back().hi, l) && out.back().targets == targets) {
			out.back().hi = static_cast<Symbol>(h);
		} else {
			out.push_back(Entry{std::move(targets), static_cast<Symbol>(l), static_cast<Symbol>(h)});
		}
	}};
	const auto with_target{[&](Targets targets) {
		targets.insert(target);
		return targets;
	}};
	uint64_t cursor{lo};
	for (auto it{first}; it != last; ++it) {
		Entry& e{*it};
		if (uint64_t{e.hi} < lo) { // Touches from the left.
			push(e.lo, e.hi, std::move(e.targets));
			continue;
		}
		if (uint64_t{e.lo} >= end) { // Touches from the right.
			if (cursor < end) { push(cursor, end - 1, Targets{target}); }
			cursor = end;
			push(e.lo, e.hi, std::move(e.targets));
			continue;
		}
		if (e.lo < lo) { push(e.lo, lo - 1, Targets{e.targets}); }
		if (cursor < e.lo) { push(cursor, uint64_t{e.lo} - 1, Targets{target}); }
		const uint64_t overlap_hi{std::min<uint64_t>(e.hi, end - 1)};
		push(std::max<uint64_t>(e.lo, lo), overlap_hi, with_target(e.targets));
		cursor = overlap_hi + 1;
		if (uint64_t{e.hi} >= end) { push(end, e.hi, std::move(e.targets)); }
	}
	if (cursor < end) { push(cursor, end - 1, Targets{target}); }
	splice(entries_, static_cast<size_t>(first - entries_.begin()), static_cast<size_t>(last - first), std::move(out));
}

void IntervalPost::remove(const Interval interval, const State target) {
	check_interval(interval);
	const uint64_t lo{interval.lo};
	const uint64_t end{uint64_t{interval.hi} + 1};
	// The entries overlapping the interval, and one touching neighbour on each side: a piece losing the target may
	//  become equal to it.
	auto first{std::ranges::lower_bound(entries_, lo, {}, [](const Entry& e) { return uint64_t{e.hi} + 1; })};
	if (first != entries_.begin()) { --first; }
	auto last{first};
	while (last != entries_.end() && uint64_t{last->lo} <= end) { ++last; }

	std::vector<Entry> out;
	out.reserve(static_cast<size_t>(2 * (last - first) + 1));
	const auto push{[&](const uint64_t l, const uint64_t h, Targets&& targets) {
		if (targets.empty()) { return; }
		if (!out.empty() && internal::touches(out.back().hi, l) && out.back().targets == targets) {
			out.back().hi = static_cast<Symbol>(h);
		} else {
			out.push_back(Entry{std::move(targets), static_cast<Symbol>(l), static_cast<Symbol>(h)});
		}
	}};
	for (auto it{first}; it != last; ++it) {
		Entry& e{*it};
		if (uint64_t{e.hi} < lo || uint64_t{e.lo} >= end || !e.targets.contains(target)) {
			push(e.lo, e.hi, std::move(e.targets));
			continue;
		}
		if (e.lo < lo) { push(e.lo, lo - 1, Targets{e.targets}); }
		const uint64_t overlap_hi{std::min<uint64_t>(e.hi, end - 1)};
		Targets without{e.targets};
		without.erase(target);
		push(std::max<uint64_t>(e.lo, lo), overlap_hi, std::move(without));
		if (uint64_t{e.hi} >= end) { push(end, e.hi, std::move(e.targets)); }
	}
	splice(entries_, static_cast<size_t>(first - entries_.begin()), static_cast<size_t>(last - first), std::move(out));
}

bool IntervalPost::check_invariants() const {
	for (size_t i{0}; i < entries_.size(); ++i) {
		const Entry& e{entries_[i]};
		if (e.targets.empty() || e.lo > e.hi) { return false; }
		if (e.hi == EPSILON && e.lo != EPSILON) { return false; }
		if (i == 0) { continue; }
		const Entry& prev{entries_[i - 1]};
		if (prev.hi >= e.lo) { return false; }
		if (internal::touches(prev.hi, e.lo) && prev.targets == e.targets) { return false; }
	}
	return true;
}

const IntervalPost& Delta::operator[](const State source) const {
	static const IntervalPost empty{};
	return source < posts_.size() ? posts_[source] : empty;
}

void Delta::remove(const State source, const Interval interval, const State target) {
	if (source < posts_.size()) { posts_[source].remove(interval, target); }
}

bool Delta::contains(const State source, const Symbol symbol, const State target) const {
	const Targets* targets{(*this)[source].find(symbol)};
	return targets != nullptr && targets->contains(target);
}

size_t Delta::num_of_transitions() const {
	size_t n{0};
	for (const IntervalPost& post : posts_) {
		for (const Entry& entry : post.entries()) { n += entry.targets.size(); }
	}
	return n;
}

std::vector<IntervalTransition> Delta::transitions() const {
	std::vector<IntervalTransition> result;
	for (State source{0}; source < posts_.size(); ++source) {
		for (const Entry& entry : posts_[source].entries()) {
			for (const State target : entry.targets) { result.push_back({source, entry.interval(), target}); }
		}
	}
	return result;
}

bool Delta::has_self_loop(const State source) const {
	return std::ranges::any_of((*this)[source].entries(), [&](const Entry& e) { return e.targets.contains(source); });
}

void Delta::defragment(const BoolVector& is_staying, const std::vector<State>& renaming) {
	std::vector<IntervalPost> result;
	for (size_t source{0}; source < posts_.size(); ++source) {
		if (source >= is_staying.size() || !is_staying[source]) { continue; }
		IntervalPost post;
		for (const Entry& entry : posts_[source].entries()) {
			Targets renamed;
			for (const State target : entry.targets) {
				if (target < is_staying.size() && is_staying[target]) { renamed.push_back(renaming[target]); }
			}
			// The renaming is ascending, so the renamed targets stay sorted.
			if (!renamed.empty()) { post.append(entry.interval(), std::move(renamed)); }
		}
		result.push_back(std::move(post));
	}
	posts_ = std::move(result);
}

bool Delta::operator==(const Delta& other) const {
	const size_t common{std::min(posts_.size(), other.posts_.size())};
	if (!std::equal(posts_.begin(), posts_.begin() + static_cast<std::ptrdiff_t>(common), other.posts_.begin())) {
		return false;
	}
	const auto empty_from{[&](const std::vector<IntervalPost>& posts) {
		return std::all_of(posts.begin() + static_cast<std::ptrdiff_t>(common), posts.end(), [](const auto& p) {
			return p.empty();
		});
	}};
	return empty_from(posts_) && empty_from(other.posts_);
}
