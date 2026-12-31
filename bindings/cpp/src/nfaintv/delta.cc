/** @file
 * @brief The transition relation of interval NFAs.
 */

#include "mata/nfaintv/delta.hh"
#include "mata/utils/assert.hh"

#include "../ffi/bridge/delta.hh"
#include "../ffi/check.hh"

#include <algorithm>
#include <cstdint>
#include <span>
#include <type_traits>
#include <utility>

using namespace mata::nfaintv;

// Rust code reads and writes these types in place, so their sizes and the order of their members are fixed.
static_assert(std::is_standard_layout_v<Interval> && sizeof(Interval) == 2 * sizeof(Symbol));
static_assert(std::is_standard_layout_v<IntervalMove>);

const Targets* IntervalPost::find(const Symbol symbol) const {
	// Disjoint and sorted: ordered by `hi` exactly as by `lo`.
	const std::span<const Entry> entries{this->entries()};
	const auto it{std::ranges::lower_bound(entries, symbol, {}, &Entry::hi)};
	return it != entries.end() && it->lo <= symbol ? &it->targets : nullptr;
}

void IntervalPost::reserve(const size_t n) { ffi::check(ffi::post_reserve(*this, n)); }

void IntervalPost::clear() { ffi::post_clear(*this); }

void IntervalPost::add(const Interval interval, const State target) {
	ffi::check(ffi::post_insert(*this, interval, target));
}

void IntervalPost::remove(const Interval interval, const State target) {
	ffi::check(ffi::post_remove(*this, interval, target));
}

void IntervalPost::append(const Interval interval, const Targets& targets) {
	ffi::check(ffi::post_insert_all(*this, interval, targets));
}

void IntervalPost::shift(const State offset) {
	IntervalPost shifted{};
	shifted.reserve(size());
	for (const Entry& entry : *this) {
		Targets targets{};
		targets.reserve(entry.targets.size());
		for (const State target : entry.targets) { targets.push_back(target + offset); }
		shifted.append(entry.interval(), targets);
	}
	*this = std::move(shifted);
}

bool IntervalPost::check_invariants() const {
	const std::span<const Entry> entries{this->entries()};
	for (size_t i{0}; i < entries.size(); ++i) {
		const Entry& e{entries[i]};
		if (e.targets.empty() || e.lo > e.hi) { return false; }
		if (e.hi == EPSILON && e.lo != EPSILON) { return false; }
		if (i == 0) { continue; }
		const Entry& prev{entries[i - 1]};
		if (prev.hi >= e.lo) { return false; }
		if (internal::touches(prev.hi, e.lo) && prev.targets == e.targets) { return false; }
	}
	return true;
}

void IntervalPostBuilder::add(const Interval interval, const Targets& targets) {
	for (const State target : targets) { add(interval, target); }
}

void IntervalPostBuilder::add(const IntervalPost& post) {
	for (const IntervalPost::Entry& entry : post.entries()) { add(entry.interval(), entry.targets); }
}

IntervalPost IntervalPostBuilder::build() {
	IntervalPost post{};
	const ffi::Status status{ffi::post_from_moves(moves_, post)};
	moves_.clear();
	ffi::check(status);
	return post;
}

void Delta::grow_(const size_t num_of_states) {
	check_num_of_states(num_of_states);
	ffi::check(ffi::delta_allocate(*this, num_of_states));
}

void Delta::clear() { ffi::delta_clear(*this); }

IntervalPost& Delta::mutable_post(const State source) {
	num_of_states_for(source); // Throws if it cannot be a state.
	return *ffi::delta_post(*this, source);
}

void Delta::add(const State source, const Interval interval, const State target) {
	num_of_states_for(std::max(source, target));
	ffi::check(ffi::delta_insert(*this, source, interval, target));
}

void Delta::remove(const State source, const Interval interval, const State target) {
	ffi::check(ffi::delta_remove(*this, source, interval, target));
}

bool Delta::contains(const State source, const Symbol symbol, const State target) const {
	const Targets* targets{(*this)[source].find(symbol)};
	return targets != nullptr && targets->contains(target);
}

size_t Delta::num_of_transitions() const { return ffi::delta_num_transitions(*this); }

std::vector<IntervalTransition> Delta::transitions() const {
	std::vector<IntervalTransition> result;
	for (State source{0}; source < num_of_states(); ++source) {
		for (const Entry& entry : (*this)[source]) {
			for (const State target : entry.targets) { result.push_back({source, entry.interval(), target}); }
		}
	}
	return result;
}

bool Delta::has_self_loop(const State source) const {
	return std::ranges::any_of((*this)[source].entries(), [&](const Entry& e) { return e.targets.contains(source); });
}

void Delta::append_shifted(const Delta& other, const State offset) { append_shifted(Delta{other}, offset); }

void Delta::append_shifted(Delta&& other, const State offset) {
	MATA_ASSERT(num_of_states() <= offset);
	if (this == &other) {
		append_shifted(Delta{other}, offset);
		return;
	}
	check_num_of_states(offset + other.num_of_states());
	ffi::check(ffi::delta_append_shifted(*this, other, offset));
}

Delta Delta::reverted(const size_t num_of_states) const {
	Delta reverted{};
	ffi::check(ffi::delta_revert(*this, num_of_states, reverted));
	return reverted;
}

void Delta::defragment(const BoolVector& is_staying, const std::vector<State>& renaming) {
	ffi::check(ffi::delta_defragment(*this, is_staying, renaming));
}

Delta Delta::defragmented(const BoolVector& is_staying, const std::vector<State>& renaming) const {
	Delta result{*this};
	result.defragment(is_staying, renaming);
	return result;
}

void Delta::shrink_to_used() { ffi::check(ffi::delta_drop_unused_states(*this)); }

bool Delta::operator==(const Delta& other) const {
	const size_t num_of_states{std::max(this->num_of_states(), other.num_of_states())};
	for (State source{0}; source < num_of_states; ++source) {
		if ((*this)[source] != other[source]) { return false; }
	}
	return true;
}
