#ifndef MATA_UTILS_DETAIL_FLAT_TABLE_HH
#define MATA_UTILS_DETAIL_FLAT_TABLE_HH

#include <cstddef>
#include <cstdint>
#include <functional>
#include <limits>
#include <stdexcept>
#include <utility>
#include <vector>

namespace mata::utils::detail {

/// Entries in insertion order, indexed by a linear-probing table at most half full. Hash must mix into the low 32 bits.
template <class Entry, class KeyOf, class Hash, class IdType, class KeyEqual = std::equal_to<>> class FlatTable {
  public:
	using Id = IdType;
	static constexpr Id no_id{std::numeric_limits<Id>::max()};

	FlatTable() = default;
	FlatTable(const FlatTable&) = default;
	FlatTable(FlatTable&&) noexcept = default;
	~FlatTable() = default;
	FlatTable& operator=(const FlatTable& other) {
		FlatTable copy{other};
		entries_.swap(copy.entries_);
		slots_.swap(copy.slots_);
		return *this;
	}
	FlatTable& operator=(FlatTable&&) noexcept = default;

	/// The id of the entry with @p key and whether it is new; construct the entry only on a miss.
	template <class Key, class... Args> [[gnu::always_inline]] std::pair<Id, bool> insert(Key&& key, Args&&... args) {
		const auto hash{static_cast<uint32_t>(Hash{}(key))};
		size_t slot{0};
		if (!slots_.empty()) {
			for (slot = hash & slot_mask(); slots_[slot].id != no_id; slot = (slot + 1) & slot_mask()) {
				const Slot found{slots_[slot]};
				if (found.hash == hash && KeyEqual{}(KeyOf{}(entries_[found.id]), key)) { return {found.id, false}; }
			}
		}
		return {add(slot, hash, std::forward<Key>(key), std::forward<Args>(args)...), true};
	}

	template <class Key> [[gnu::always_inline]] Id find(const Key& key) const {
		if (slots_.empty()) { return no_id; }
		const auto hash{static_cast<uint32_t>(Hash{}(key))};
		for (size_t slot{hash & slot_mask()}; slots_[slot].id != no_id; slot = (slot + 1) & slot_mask()) {
			const Slot found{slots_[slot]};
			if (found.hash == hash && KeyEqual{}(KeyOf{}(entries_[found.id]), key)) { return found.id; }
		}
		return no_id;
	}

	const Entry& operator[](const size_t id) const { return entries_[id]; }
	Entry& operator[](const size_t id) { return entries_[id]; }
	const std::vector<Entry>& entries() const { return entries_; }
	std::vector<Entry>& entries() { return entries_; }
	size_t size() const { return entries_.size(); }

	/// Erase an entry by index and rebuild the index. Valid only for algorithms that can afford O(n) erasure.
	Entry erase(const size_t id) {
		Entry removed{std::move(entries_[id])};
		entries_.erase(entries_.begin() + static_cast<std::ptrdiff_t>(id));
		reindex();
		return removed;
	}

	void clear() {
		entries_.clear();
		slots_.assign(slots_.size(), empty_slot);
	}

	void reserve(const size_t count) {
		if (count > no_id || count > slots_.max_size() / 2) { throw std::length_error("FlatTable: too many entries"); }
		if (count > slots_.size() / 2) {
			size_t capacity{slots_.empty() ? initial_slots : slots_.size()};
			while (count > capacity / 2) { capacity *= 2; }
			rehash(capacity);
		}
		entries_.reserve(count);
	}

  private:
	struct Slot {
		Id id;
		uint32_t hash;
	};
	static constexpr Slot empty_slot{.id = no_id, .hash = 0};
	static constexpr size_t initial_slots{16};

	size_t slot_mask() const { return slots_.size() - 1; }

	/// Keep the hit path small enough to inline.
	template <class Key, class... Args>
	[[gnu::noinline]] Id add(size_t slot, const uint32_t hash, Key&& key, Args&&... args) {
		if (entries_.size() == no_id) { throw std::length_error("FlatTable: too many entries"); }
		if (entries_.size() == slots_.size() / 2) {
			rehash(slots_.empty() ? initial_slots : 2 * slots_.size());
			slot = empty_slot_for(hash);
		}
		const auto id{static_cast<Id>(entries_.size())};
		entries_.emplace_back(std::forward<Key>(key), std::forward<Args>(args)...);
		slots_[slot] = Slot{.id = id, .hash = hash};
		return id;
	}

	size_t empty_slot_for(const uint32_t hash) const {
		size_t slot{hash & slot_mask()};
		while (slots_[slot].id != no_id) { slot = (slot + 1) & slot_mask(); }
		return slot;
	}

	void reindex() {
		slots_.assign(slots_.size(), empty_slot);
		for (Id id{0}; id < entries_.size(); ++id) {
			const auto hash{static_cast<uint32_t>(Hash{}(KeyOf{}(entries_[id])))};
			slots_[empty_slot_for(hash)] = Slot{.id = id, .hash = hash};
		}
	}

	void rehash(const size_t capacity) {
		std::vector<Slot> old_slots(capacity, empty_slot);
		old_slots.swap(slots_);
		for (const Slot slot : old_slots) {
			if (slot.id != no_id) { slots_[empty_slot_for(slot.hash)] = slot; }
		}
	}

	std::vector<Entry> entries_{};
	std::vector<Slot> slots_{};
};

} // namespace mata::utils::detail

#endif // MATA_UTILS_DETAIL_FLAT_TABLE_HH
