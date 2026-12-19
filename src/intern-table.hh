/** @file
 * @brief A flat table that numbers distinct keys 0, 1, 2, ... in the order they are first inserted.
 *
 * The subset constructions number their macrostates this way. A node-based @c std::unordered_map costs a heap node
 *  per key and a pointer chase per lookup; this table keeps the keys in one vector and indexes them with an
 *  open-addressing table of 8-byte slots (EXP-17).
 */

#ifndef MATA_INTERN_TABLE_HH
#define MATA_INTERN_TABLE_HH

#include <cstddef>
#include <cstdint>
#include <functional>
#include <limits>
#include <stdexcept>
#include <utility>
#include <vector>

namespace mata::utils {

/**
 * @brief Numbers distinct keys densely in insertion order: the keys in a vector, indexed by a linear-probing table at
 *  most half full.
 *
 * A slot keeps the low 32 bits of the hash, so that most probes need not compare keys; @p Hash must therefore mix
 *  into the low bits (as @c mata::utils::hash_range() does; @c std::hash of an integer does not).
 */
template <class Key, class Hash = std::hash<Key>, class KeyEqual = std::equal_to<>> class InternTable {
  public:
	using Id = uint32_t;
	static constexpr Id no_id{std::numeric_limits<Id>::max()};

	/// Id of @p key, and whether it is new; a new key gets id @c size() before the call and is moved or copied in.
	template <class K> [[gnu::always_inline]] std::pair<Id, bool> insert(K&& key) {
		const auto hash{static_cast<uint32_t>(Hash{}(key))};
		size_t slot{hash & slot_mask()};
		for (; slots_[slot].id != no_id; slot = (slot + 1) & slot_mask()) {
			const Slot found{slots_[slot]};
			if (found.hash == hash && KeyEqual{}(keys_[found.id], key)) { return {found.id, false}; }
		}
		return {add(slot, hash, std::forward<K>(key)), true};
	}

	/// Id of @p key, or @c no_id.
	template <class K> [[gnu::always_inline]] Id find(const K& key) const {
		const auto hash{static_cast<uint32_t>(Hash{}(key))};
		for (size_t slot{hash & slot_mask()}; slots_[slot].id != no_id; slot = (slot + 1) & slot_mask()) {
			const Slot found{slots_[slot]};
			if (found.hash == hash && KeyEqual{}(keys_[found.id], key)) { return found.id; }
		}
		return no_id;
	}

	/// The key numbered @p id. The reference is invalidated by the next insertion.
	const Key& operator[](const size_t id) const { return keys_[id]; }

	size_t size() const { return keys_.size(); }

	/// Forgets the keys; keeps the memory.
	void clear() {
		keys_.clear();
		slots_.assign(slots_.size(), empty_slot);
	}

	/// The keys, by id; leaves the table empty.
	std::vector<Key> release() {
		std::vector<Key> keys{std::move(keys_)};
		keys_.clear();
		slots_.assign(initial_slots, empty_slot);
		return keys;
	}

  private:
	struct Slot {
		Id id; ///< no_id if the slot is empty.
		uint32_t hash;
	};
	static constexpr Slot empty_slot{.id = no_id, .hash = 0};
	static constexpr size_t initial_slots{16};

	size_t slot_mask() const { return slots_.size() - 1; }

	/// Out of line, so that the lookup in @c insert() stays small enough to inline: most calls find their key.
	template <class K> [[gnu::noinline]] Id add(const size_t slot, const uint32_t hash, K&& key) {
		if (keys_.size() >= size_t{no_id}) { throw std::length_error("InternTable: too many keys"); }
		const auto id{static_cast<Id>(keys_.size())};
		keys_.emplace_back(std::forward<K>(key));
		slots_[slot] = Slot{.id = id, .hash = hash};
		if (2 * keys_.size() > slots_.size()) { rehash(2 * slots_.size()); }
		return id;
	}

	void rehash(const size_t num_of_slots) {
		std::vector<Slot> old_slots(num_of_slots, empty_slot);
		old_slots.swap(slots_);
		for (const Slot old_slot : old_slots) {
			if (old_slot.id == no_id) { continue; }
			size_t slot{old_slot.hash & slot_mask()};
			while (slots_[slot].id != no_id) { slot = (slot + 1) & slot_mask(); }
			slots_[slot] = old_slot;
		}
	}

	std::vector<Key> keys_{};
	std::vector<Slot> slots_ = std::vector<Slot>(initial_slots, empty_slot);
};

} // namespace mata::utils

#endif // MATA_INTERN_TABLE_HH
