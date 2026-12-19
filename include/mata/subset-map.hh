#ifndef MATA_SUBSET_MAP_HH
#define MATA_SUBSET_MAP_HH

#include <algorithm>
#include <cstddef>
#include <functional>
#include <initializer_list>
#include <stdexcept>
#include <utility>
#include <vector>

#include "mata/types.hh"
#include "mata/utils/detail/flat-table.hh"

namespace mata {

/**
 * @brief Maps input macrostates to result states of a subset construction.
 *
 * Pass a @c mata::SubsetMap to determinize in place of @c std::unordered_map<StateSet, State>.
 * Lookup and updates use @c at(), @c contains(), @c find(), @c operator[](), @c emplace() and @c insert_or_assign().
 * Iteration is read-only and visits entries in insertion order. Growth may invalidate iterators and references.
 */
class SubsetMap {
  public:
	using value_type = std::pair<StateSet, State>;
	using const_iterator = std::vector<value_type>::const_iterator;

	SubsetMap() = default;
	SubsetMap(std::initializer_list<value_type> entries) {
		reserve(entries.size());
		for (const auto& entry : entries) { insert(entry); }
	}

	const_iterator begin() const { return table_.entries().begin(); }
	const_iterator end() const { return table_.entries().end(); }
	size_t size() const { return table_.size(); }
	bool empty() const { return size() == 0; }
	void clear() { table_.clear(); }
	void reserve(const size_t count) { table_.reserve(count); }

	const_iterator find(const StateSet& key) const {
		const State id{table_.find(key)};
		return id == Table::no_id ? end() : begin() + id;
	}
	bool contains(const StateSet& key) const { return table_.find(key) != Table::no_id; }

	State& at(const StateSet& key) { return table_[checked_id(key)].second; }
	const State& at(const StateSet& key) const { return table_[checked_id(key)].second; }
	State& operator[](const StateSet& key) { return table_[table_.insert(key, State{}).first].second; }
	State& operator[](StateSet&& key) { return table_[table_.insert(std::move(key), State{}).first].second; }

	/// Inserts the entry if the key is absent; the boolean result says whether it was inserted.
	std::pair<const_iterator, bool> insert(const value_type& entry) { return emplace(entry.first, entry.second); }
	std::pair<const_iterator, bool> insert(value_type&& entry) { return emplace(std::move(entry.first), entry.second); }
	std::pair<const_iterator, bool> emplace(const StateSet& key, const State value) {
		return update<false>(key, value);
	}
	std::pair<const_iterator, bool> emplace(StateSet&& key, const State value) {
		return update<false>(std::move(key), value);
	}

	/// Inserts a new entry or overwrites the existing value; the boolean result says whether a key was inserted.
	std::pair<const_iterator, bool> insert_or_assign(const StateSet& key, const State value) {
		return update<true>(key, value);
	}
	std::pair<const_iterator, bool> insert_or_assign(StateSet&& key, const State value) {
		return update<true>(std::move(key), value);
	}

	value_type erase(const const_iterator entry) { return table_.erase(static_cast<size_t>(entry - begin())); }

	bool operator==(const SubsetMap& other) const {
		return size() == other.size() && std::ranges::all_of(*this, [&](const value_type& entry) {
				   const auto found{other.find(entry.first)};
				   return found != other.end() && found->second == entry.second;
			   });
	}

  private:
	struct KeyOf {
		const StateSet& operator()(const value_type& entry) const { return entry.first; }
	};
	using Table = utils::detail::FlatTable<value_type, KeyOf, std::hash<StateSet>, State>;

	State checked_id(const StateSet& key) const {
		const State id{table_.find(key)};
		if (id == Table::no_id) { throw std::out_of_range("SubsetMap::at: key not found"); }
		return id;
	}

	template <bool Overwrite, class Key> std::pair<const_iterator, bool> update(Key&& key, const State value) {
		const auto [id, inserted]{table_.insert(std::forward<Key>(key), value)};
		if constexpr (Overwrite) {
			if (!inserted) { table_[id].second = value; }
		}
		return {begin() + id, inserted};
	}

	Table table_{};
};

} // namespace mata

#endif // MATA_SUBSET_MAP_HH
