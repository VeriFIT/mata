/**
 * @file delta-caches.hh
 * @brief What a relation remembers about its transitions.
 */

#ifndef MATA_CORE_DELTA_CACHES_HH
#define MATA_CORE_DELTA_CACHES_HH

#include <atomic>
#include <cstddef>
#include <limits>
#include <memory>
#include <utility>

#include "mata/utils/assert.hh"
#include "mata/utils/ord-vector.hh"

namespace mata::posts::internal {

/// The counts that a change of one entry updates. A missing entry counts as nothing.
struct Counts {
	size_t transitions{0};
	/// Entries that have not exactly one target.
	size_t non_unique_entries{0};

	static constexpr Counts of_entry(const size_t num_of_targets) {
		return {.transitions = num_of_targets, .non_unique_entries = num_of_targets == 1 ? size_t{0} : size_t{1}};
	}
	constexpr Counts& operator+=(const Counts& other) {
		transitions += other.transitions;
		non_unique_entries += other.non_unique_entries;
		return *this;
	}
};

/**
 * @brief The @c Counts of a relation, unknown after an edit that does not say what it changed.
 *
 * The members are atomic because concurrent const queries may recount and store the same numbers. Mutators run
 *  exclusively.
 */
class CachedCounts {
  public:
	CachedCounts() = default;
	CachedCounts(const CachedCounts& other) { set(other.get()); }
	CachedCounts& operator=(const CachedCounts& other) {
		if (this != &other) { set(other.get()); }
		return *this;
	}
	~CachedCounts() = default;

	bool are_known() const { return transitions_.load(std::memory_order_acquire) != unknown; }

	/// The counts. Their number of transitions is the largest @c size_t unless @c are_known().
	Counts get() const {
		// The first one publishes the other.
		const size_t transitions{transitions_.load(std::memory_order_acquire)};
		return {.transitions = transitions, .non_unique_entries = non_unique_entries_.load(std::memory_order_relaxed)};
	}

	void set(const Counts counts) const {
		non_unique_entries_.store(counts.non_unique_entries, std::memory_order_relaxed);
		transitions_.store(counts.transitions, std::memory_order_release);
	}

	void forget() { transitions_.store(unknown, std::memory_order_relaxed); }

	/// Replaces the counts of an entry before a change by those after it, unless the counts are unknown.
	void replace(const Counts before, const Counts after) {
		const size_t transitions{transitions_.load(std::memory_order_relaxed)};
		if (transitions == unknown) { return; }
		MATA_ASSERT(transitions + after.transitions >= before.transitions);
		const size_t non_unique_entries{non_unique_entries_.load(std::memory_order_relaxed)};
		transitions_.store(transitions + after.transitions - before.transitions, std::memory_order_relaxed);
		non_unique_entries_.store(
			non_unique_entries + after.non_unique_entries - before.non_unique_entries, std::memory_order_relaxed
		);
	}

  private:
	static constexpr size_t unknown{std::numeric_limits<size_t>::max()};

	mutable std::atomic<size_t> transitions_{0};
	mutable std::atomic<size_t> non_unique_entries_{0};
};

/// The sorted keys of a relation, stored by the first query. Null while nothing is stored.
template <typename Key> class KeyCache {
	using Keys = utils::OrdVector<Key>;

  public:
	KeyCache() = default;
	KeyCache(const KeyCache&) = delete;
	KeyCache& operator=(const KeyCache&) = delete;
	~KeyCache() { reset(); }

	/// The stored keys, or a null pointer.
	const Keys* get() const { return keys_.load(std::memory_order_acquire); }

	/// Stores @p keys, unless a concurrent query was faster, and returns the stored ones.
	const Keys& store(Keys keys) const {
		auto stored{std::make_unique<const Keys>(std::move(keys))};
		const Keys* other{nullptr};
		return keys_.compare_exchange_strong(other, stored.get(), std::memory_order_acq_rel) ? *stored.release()
																							 : *other;
	}

	/// Every edit of the relation calls this, mostly without anything stored.
	void reset() noexcept {
		if (keys_.load(std::memory_order_relaxed) != nullptr) {
			const std::unique_ptr<const Keys> keys{keys_.exchange(nullptr, std::memory_order_relaxed)};
		}
	}

  private:
	mutable std::atomic<const Keys*> keys_{nullptr};
};

} // namespace mata::posts::internal.

#endif // MATA_CORE_DELTA_CACHES_HH
