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
	// Single-symbol removal of a whole single-point entry: erase the target in place and coalesce the neighbours,
	//  instead of rebuilding the overlap range with fresh target-set copies. Epsilon removal hits only this case.
	if (interval.lo == interval.hi) {
		const Symbol symbol{interval.lo};
		auto it{std::ranges::lower_bound(entries_, symbol, {}, &Entry::hi)};
		if (it == entries_.end() || it->lo != symbol || it->hi != symbol || !it->targets.contains(target)) {
			// Not a whole single-point entry: the general path below splits wider entries.
			if (it == entries_.end() || it->lo > symbol || it->hi < symbol || !it->targets.contains(target)) { return; }
		} else {
			it->targets.erase(target);
			if (it->targets.empty()) {
				it = entries_.erase(it);
				// The neighbours around the removed entry became adjacent: coalesce them if they now match.
				if (it != entries_.begin() && it != entries_.end()) {
					auto next{it};
					auto prev{std::prev(it)};
					if (internal::touches(prev->hi, next->lo) && prev->targets == next->targets) {
						prev->hi = next->hi;
						entries_.erase(next);
					}
				}
			} else {
				// Losing the target may make this entry equal to a touching neighbour on either side.
				if (std::next(it) != entries_.end()) {
					auto next{std::next(it)};
					if (internal::touches(it->hi, next->lo) && it->targets == next->targets) {
						it->hi = next->hi;
						entries_.erase(next);
					}
				}
				if (it != entries_.begin()) {
					auto prev{std::prev(it)};
					if (internal::touches(prev->hi, it->lo) && prev->targets == it->targets) {
						prev->hi = it->hi;
						entries_.erase(it);
					}
				}
			}
			return;
		}
	}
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

void IntervalPost::shift(const State offset) {
	for (Entry& entry : entries_) {
		for (State& target : entry.targets) { target += offset; }
	}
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

void IntervalPostBuilder::add(const Interval interval, const Targets& targets) {
	for (const State target : targets) { items_.push_back({interval.lo, interval.hi, target}); }
}

void IntervalPostBuilder::add(const IntervalPost& post) {
	for (const IntervalPost::Entry& entry : post.entries()) { add(entry.interval(), entry.targets); }
}

void IntervalPostBuilder::emit(IntervalPost& post, const uint64_t lo, const uint64_t hi) const {
	std::vector<IntervalPost::Entry>& entries{post.entries_};
	if (!entries.empty() && internal::touches(entries.back().hi, lo) &&
		std::ranges::equal(entries.back().targets, active_)) {
		entries.back().hi = static_cast<Symbol>(hi);
	} else {
		entries.push_back(
			IntervalPost::Entry{
				Targets{std::span<const State>{active_}}, static_cast<Symbol>(lo), static_cast<Symbol>(hi)
			}
		);
	}
}

IntervalPost IntervalPostBuilder::build() {
	IntervalPost post;
	std::ranges::sort(items_, [](const Item& lhs, const Item& rhs) {
		if (lhs.lo != rhs.lo) { return lhs.lo < rhs.lo; }
		if (lhs.hi != rhs.hi) { return lhs.hi < rhs.hi; }
		return lhs.target < rhs.target;
	});
	// Equal or disjoint intervals, as in one post or in the posts of a minterm alphabet, need no sweep.
	const bool overlapping{std::ranges::adjacent_find(items_, [](const Item& prev, const Item& item) {
							   return item.lo == prev.lo ? item.hi != prev.hi : item.lo <= prev.hi;
						   }) != items_.end()};
	if (overlapping) {
		sweep(post);
	} else {
		for (size_t first{0}; first < items_.size();) {
			active_.clear();
			size_t last{first};
			for (; last < items_.size() && items_[last].lo == items_[first].lo && items_[last].hi == items_[first].hi;
				 ++last) {
				if (active_.empty() || active_.back() != items_[last].target) {
					active_.push_back(items_[last].target);
				}
			}
			emit(post, items_[first].lo, items_[first].hi);
			first = last;
		}
	}
	items_.clear();
	active_.clear();
	return post;
}

void IntervalPostBuilder::sweep(IntervalPost& post) {
	by_end_.assign(items_.begin(), items_.end());
	std::ranges::sort(by_end_, {}, &Item::hi);
	const State max_target{std::ranges::max(items_, {}, &Item::target).target};
	if (active_count_.size() <= max_target) { active_count_.resize(size_t{max_target} + 1, 0); }
	active_.clear();
	const size_t size{items_.size()};
	size_t next_start{0};
	size_t next_end{0};
	uint64_t from{0};
	// Every piece between two consecutive bounds has the targets of the items active over it.
	while (next_end < size) {
		const uint64_t end_at{uint64_t{by_end_[next_end].hi} + 1};
		const uint64_t at{next_start < size ? std::min<uint64_t>(items_[next_start].lo, end_at) : end_at};
		if (!active_.empty() && from < at) { emit(post, from, at - 1); }
		for (; next_start < size && items_[next_start].lo == at; ++next_start) {
			const State target{items_[next_start].target};
			if (active_count_[target]++ == 0) { active_.insert(std::ranges::upper_bound(active_, target), target); }
		}
		for (; next_end < size && uint64_t{by_end_[next_end].hi} + 1 == at; ++next_end) {
			const State target{by_end_[next_end].target};
			if (--active_count_[target] == 0) { active_.erase(std::ranges::lower_bound(active_, target)); }
		}
		from = at;
	}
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

void Delta::append_shifted(const Delta& other, const State offset) {
	// Indices, not iterators: @p other may be this relation.
	const size_t count{other.posts_.size()};
	allocate(offset);
	posts_.reserve(size_t{offset} + count);
	for (size_t source{0}; source < count; ++source) {
		posts_.push_back(other.posts_[source]);
		posts_.back().shift(offset);
	}
}

void Delta::append_shifted(Delta&& other, const State offset) {
	allocate(offset);
	posts_.reserve(size_t{offset} + other.posts_.size());
	for (IntervalPost& post : other.posts_) {
		posts_.push_back(std::move(post));
		posts_.back().shift(offset);
	}
	other.posts_.clear();
}

Delta Delta::reverted(const size_t num_of_states) const {
	// The reversed transitions are bucketed by their new source, then each bucket is built into a post.
	std::vector<size_t> bucket_begin(std::max(num_of_states, posts_.size()) + 1, 0);
	for (const IntervalPost& post : posts_) {
		for (const Entry& entry : post.entries()) {
			for (const State target : entry.targets) {
				if (size_t{target} + 1 >= bucket_begin.size()) { bucket_begin.resize(size_t{target} + 2, 0); }
				++bucket_begin[size_t{target} + 1];
			}
		}
	}
	const size_t num_of_sources{bucket_begin.size() - 1};
	for (size_t source{0}; source < num_of_sources; ++source) { bucket_begin[source + 1] += bucket_begin[source]; }
	// The reversed transitions: interval and new target.
	std::vector<std::pair<Interval, State>> moves(bucket_begin.back());
	std::vector<size_t> next{bucket_begin.begin(), bucket_begin.end() - 1};
	for (State source{0}; source < posts_.size(); ++source) {
		for (const Entry& entry : posts_[source].entries()) {
			for (const State target : entry.targets) { moves[next[target]++] = {entry.interval(), source}; }
		}
	}
	Delta result(num_of_sources);
	IntervalPostBuilder builder;
	for (size_t source{0}; source < num_of_sources; ++source) {
		const size_t begin{bucket_begin[source]};
		const size_t end{bucket_begin[source + 1]};
		if (begin == end) { continue; }
		for (size_t move{begin}; move < end; ++move) { builder.add(moves[move].first, moves[move].second); }
		result.posts_[source] = builder.build();
	}
	return result;
}

Delta Delta::defragmented(const BoolVector& is_staying, const std::vector<State>& renaming) const {
	Delta result;
	for (size_t source{0}; source < posts_.size(); ++source) {
		if (source >= is_staying.size() || !is_staying[source]) { continue; }
		IntervalPost& post{result.posts_.emplace_back()};
		for (const Entry& entry : posts_[source].entries()) {
			Targets renamed;
			for (const State target : entry.targets) {
				if (target < is_staying.size() && is_staying[target]) { renamed.push_back(renaming[target]); }
			}
			// The renaming is ascending, so the renamed targets stay sorted.
			if (!renamed.empty()) { post.append(entry.interval(), std::move(renamed)); }
		}
	}
	return result;
}

void Delta::shrink_to_used() {
	if (posts_.empty() || !posts_.back().empty()) { return; }
	size_t used{0};
	for (size_t source{0}; source < posts_.size(); ++source) {
		for (const Entry& entry : posts_[source].entries()) {
			used = std::max({used, source + 1, size_t{entry.targets.back()} + 1});
		}
	}
	posts_.resize(used);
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
