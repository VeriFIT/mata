/* ord-vector.hh -- Implementation of a set (ordered vector) using std::vector.
 */

#ifndef MATA_ORD_VECTOR_HH_
#define MATA_ORD_VECTOR_HH_

#include <algorithm>
#include <concepts>
#include <iterator>
#include <ranges>
#include <span>
#include <type_traits>
#include <vector>

#include "assert.hh"
#include "utils.hh"

namespace mata::utils {

template <class Key, class Allocator = std::allocator<Key>> class OrdVector;

template <class T> bool are_disjoint(const utils::OrdVector<T>& lhs, const utils::OrdVector<T>& rhs) {
	auto it_lhs = lhs.begin();
	auto it_rhs = rhs.begin();
	while (it_lhs != lhs.end() && it_rhs != rhs.end()) {
		if (*it_lhs == *it_rhs) { return false; }
		if (*it_lhs < *it_rhs) {
			++it_lhs;
		} else {
			++it_rhs;
		}
	}
	return true;
}

template <class Key, class Allocator> bool is_sorted(const std::vector<Key, Allocator>& vec) {
	// Needs only operator<, and an empty vector has no cbegin() + 1 to start from.
	return std::adjacent_find(vec.cbegin(), vec.cend(), [](const Key& lhs, const Key& rhs) { return !(lhs < rhs); }) ==
		   vec.cend();
}

/**
 * @brief Tag selecting the @c OrdVector constructor that adopts an already sorted, duplicate-free vector.
 *
 * Without it, the @c OrdVector(VectorType&&) overload would be ambiguous with the one that sorts and
 *  deduplicates. The precondition is only checked by @c MATA_EXPENSIVE_ASSERT.
 */
struct sorted_unique_t {
	explicit sorted_unique_t() = default;
};
inline constexpr sorted_unique_t sorted_unique{};

/**
 * @brief  Implementation of a set using ordered vector
 *
 * This class implements the interface of a set (the same interface as
 * std::set) using ordered vector as the underlying data structure.
 * Replacing it with @c std::flat_set, or its merge and search with alternatives, was measured and rejected:
 *  see EXP-1 in docs/experiments/.
 *
 * @tparam  Key  Key type: type of the elements contained in the container.
 *               Each element in a set is also its key.
 */
template <class Key, class Allocator> class OrdVector {
  public: // Public data types
	using VectorType = std::vector<Key, Allocator>;
	using value_type = Key;
	using size_type = size_t;
	using iterator = VectorType::iterator;
	using const_iterator = VectorType::const_iterator;
	using const_reference = VectorType::const_reference;
	using reference = VectorType::reference;

  private:
	// Private data members
	VectorType vec_;

	// Private methods
	bool is_sorted() const { return mata::utils::is_sorted(vec_); }

	/**
	 * @brief Converts an object to string.
	 *
	 * Static method for conversion of an object of any class with the << output operator into a string
	 *
	 * @param[in] n The object for the conversion.
	 *
	 * @returns  The string representation of the object.
	 */
	template <typename T> static std::string to_str(const T& n) {
		// The output stream for the string.
		std::ostringstream oss;
		// Insert the object into the stream.
		oss << n;
		// Return the string.
		return oss.str();
		// return std::format("{}", n);
	}

  public:
	OrdVector() : vec_() {}
	explicit OrdVector(const VectorType& vec) : vec_(vec) { utils::sort_and_rmdupl(vec_); }
	/// Adopt @p vec and sort and deduplicate it in place, saving the copy of the lvalue overload.
	explicit OrdVector(VectorType&& vec) : vec_{std::move(vec)} { utils::sort_and_rmdupl(vec_); }
	/// Adopt @p vec as it is; @p vec has to be sorted and free of duplicates already.
	OrdVector(sorted_unique_t /*tag*/, VectorType&& vec) : vec_{std::move(vec)} { MATA_EXPENSIVE_ASSERT(is_sorted()); }
	/// @note @c std::set is already sorted and free of duplicates, so its elements are copied as they are.
	explicit OrdVector(const std::set<Key>& set) : vec_{set.begin(), set.end()} {}
	/// Construct from any input range whose elements convert to @c Key. A forwarding reference keeps ranges with
	///  non-const @c begin() (e.g. a named @c std::views::filter result) usable; the elements are converted from the
	///  references the range yields, and a sentinel of a different type than the iterator is supported.
	/// @c VectorType and @c std::set<Key> are excluded, also as mutable lvalues: their own constructors keep the
	///  vector's allocator and skip sorting the already sorted set.
	template <class T>
		requires std::ranges::input_range<T> && std::convertible_to<std::ranges::range_reference_t<T>, Key> &&
				 (!std::same_as<std::remove_cvref_t<T>, OrdVector>) &&
				 (!std::same_as<std::remove_cvref_t<T>, VectorType>) &&
				 (!std::same_as<std::remove_cvref_t<T>, std::set<Key>>)
	explicit OrdVector(T&& set) : vec_() {
		if constexpr (std::ranges::sized_range<T>) { vec_.reserve(std::ranges::size(set)); }
		// The sentinel may have a type of its own: one combined declaration would require a common type.
		const auto end{std::ranges::end(set)};
		for (auto it{std::ranges::begin(set)}; it != end; ++it) { vec_.push_back(*it); }
		utils::sort_and_rmdupl(vec_);
	}
	OrdVector(std::initializer_list<Key> list) : vec_(list) { utils::sort_and_rmdupl(vec_); }
	OrdVector(const OrdVector& rhs) = default;
	OrdVector(OrdVector&& other) noexcept : vec_{std::move(other.vec_)} {}
	explicit OrdVector(const Key& key) : vec_(1, key) {}
	// Constrained: `{symbol, state}` with two equally typed integers must not pick this constructor.
	template <std::input_iterator InputIterator>
	explicit OrdVector(InputIterator first, InputIterator last) : vec_(first, last) {
		utils::sort_and_rmdupl(vec_);
	}

	OrdVector& operator=(const OrdVector& other) {
		if (&other != this) { vec_ = other.vec_; }
		return *this;
	}

	OrdVector& operator=(OrdVector&& other) noexcept(std::is_nothrow_move_assignable_v<VectorType>) {
		if (&other != this) { vec_ = std::move(other.vec_); }
		return *this;
	}

	~OrdVector() = default;

	/**
	 * Create OrdVector with reserved @p capacity.
	 * @param[in] capacity Capacity of OrdVector to reserve.
	 * @return Newly create OrdVector.
	 */
	static OrdVector with_reserved(const size_t capacity) {
		OrdVector ord_vector{};
		ord_vector.vec_.reserve(capacity);
		return ord_vector;
	}

	std::pair<iterator, bool> insert(iterator itr, const Key& x) {
		if ((itr == end() || x < *itr) && (itr == begin() || *(itr - 1) < x)) { return {vec_.insert(itr, x), true}; }
		// Equivalence under `<` only: a key with relational operators and no `==` has to work here as well.
		if (itr != end() && !(*itr < x) && !(x < *itr)) { return {itr, false}; }
		// The hint was wrong: fall back to the binary search.
		return insert(x);
	}

	// EMPLACE_BACK WHICH BREAKS SORTEDNESS,
	// dangerous,
	// but useful in NFA where temporarily breaking the sortedness invariant allows for a faster algorithm (e.g. revert)
	template <typename... Args> reference emplace_back(Args&&... args) {
		// Forwarding the variadic template pack of arguments to the emplace_back() of the underlying container.
		return vec_.emplace_back(std::forward<Args>(args)...);
	}

	// PUSH_BACK WHICH BREAKS SORTEDNESS,
	// dangerous,
	// but useful in NFA where temporarily breaking the sortedness invariant allows for a faster algorithm (e.g. revert)
	reference push_back(const Key& t) { return emplace_back(t); }

	// PUSH_BACK WHICH BREAKS SORTEDNESS,
	// dangerous,
	// but useful in NFA where temporarily breaking the sortedness invariant allows for a faster algorithm (e.g. revert)
	reference push_back(Key&& t) { return emplace_back(std::move(t)); }

	void reserve(size_t size) { vec_.reserve(size); }
	void resize(size_t size) { vec_.resize(size); }

	iterator erase(const_iterator pos) { return vec_.erase(pos); }
	iterator erase(const_iterator first, const_iterator last) { return vec_.erase(first, last); }
	template <class Pred> size_type erase_if(Pred&& should_erase) {
		return std::erase_if(vec_, std::forward<Pred>(should_erase));
	}

	std::pair<iterator, bool> insert(const Key& x) {
		MATA_EXPENSIVE_ASSERT(is_sorted());

		// An append fast path for keys above the maximum and a branchless lower bound were measured without an
		//  end-to-end gain: see EXP-1 in docs/experiments/.
		auto pos = std::lower_bound(vec_.begin(), vec_.end(), x);
		bool inserted{false};
		if (pos == vec_.end() || x < *pos) { // lower_bound gives !(*pos < x), so `x < *pos` is the only way to differ.
			pos = vec_.insert(pos, x);
			inserted = true;
		}

		MATA_ASSERT(pos == vec_.begin() || *std::prev(pos) < *pos);
		MATA_ASSERT(std::next(pos) == vec_.end() || *pos < *std::next(pos));
		MATA_EXPENSIVE_ASSERT(is_sorted());
		return {pos, inserted};
	}

	/**
	 * @brief Insert @p x, moving from it when it is not present yet.
	 *
	 * Without this overload, an @c insert(std::move(x)) call binds to @c insert(const Key&) and copies @p x, which
	 *  matters for keys that own memory (e.g. @c SymbolPost).
	 */
	std::pair<iterator, bool> insert(Key&& x) {
		MATA_EXPENSIVE_ASSERT(is_sorted());

		auto pos = std::lower_bound(vec_.begin(), vec_.end(), x);
		bool inserted{false};
		if (pos == vec_.end() || x < *pos) { // lower_bound gives !(*pos < x), so `x < *pos` is the only way to differ.
			pos = vec_.insert(pos, std::move(x));
			inserted = true;
		}

		MATA_ASSERT(pos == vec_.begin() || *std::prev(pos) < *pos);
		MATA_ASSERT(std::next(pos) == vec_.end() || *pos < *std::next(pos));
		MATA_EXPENSIVE_ASSERT(is_sorted());
		return {pos, inserted};
	}

	/// Construct a key from @p args and insert it, moving it into place.
	template <typename... Args> std::pair<iterator, bool> emplace(Args&&... args) {
		return insert(Key(std::forward<Args>(args)...));
	}

	/// Insert the sorted, duplicate-free @p keys, such as another @c OrdVector or a @c SmallOrdVector.
	/// @return True iff @p keys has an element that was not in this set.
	bool insert(const std::span<const Key> keys) {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		MATA_EXPENSIVE_ASSERT(std::ranges::is_sorted(keys));
		if (keys.empty()) { return false; }
		if (empty() || vec_.back() < keys.front()) {
			vec_.insert(vec_.end(), keys.begin(), keys.end());
			return true;
		}

		// The merge buffer is local. It used to be a function-local `static` shared by every thread in
		//  the process, which corrupted the result of concurrent unions over unrelated containers.
		VectorType merged{};
		merged.reserve(vec_.size() + keys.size());
		std::ranges::set_union(vec_, keys, std::back_inserter(merged));
		const bool inserted{merged.size() > vec_.size()};
		vec_ = std::move(merged);
		MATA_EXPENSIVE_ASSERT(is_sorted());
		return inserted;
	}

	void clear() { vec_.clear(); }

	size_t size() const { return vec_.size(); }

	size_t count(const Key& key) const {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		return contains(key) ? 1 : 0;
	}

	/**
	 * Compute set difference as @c this minus @p rhs.
	 * @param rhs Other vector with symbols to be excluded.
	 * @return @c this minus @p rhs.
	 */
	OrdVector difference(const OrdVector& rhs) const { return difference(*this, rhs); }

	OrdVector intersection(const OrdVector& rhs) const { return intersection(*this, rhs); }

	// Lookups use equivalence under `<`, as insert() does, so a key with relational operators only works as well.
	const_iterator find(const Key& key) const {
		MATA_EXPENSIVE_ASSERT(is_sorted());

		auto it = std::lower_bound(vec_.begin(), vec_.end(), key);
		if (it == vec_.end() || key < *it) { return vec_.end(); }
		return it;
	}

	iterator find(const Key& key) {
		MATA_EXPENSIVE_ASSERT(is_sorted());

		auto it = std::lower_bound(vec_.begin(), vec_.end(), key);
		if (it == vec_.end() || key < *it) { return vec_.end(); }
		return it;
	}

	const Key& front() const { return vec_[0]; }
	Key& front() { return vec_[0]; }

	const Key& min() const {
		if (vec_.empty()) { throw std::out_of_range("Cannot get min from an empty OrdVector"); }
		return vec_.front();
	}

	Key& min() {
		if (vec_.empty()) { throw std::out_of_range("Cannot get min from an empty OrdVector"); }
		return vec_.front();
	}

	const Key& max() const {
		if (vec_.empty()) { throw std::out_of_range("Cannot get max from an empty OrdVector"); }
		return vec_.back();
	}

	Key& max() {
		if (vec_.empty()) { throw std::out_of_range("Cannot get max from an empty OrdVector"); }
		return vec_.back();
	}

	const Key& at(const size_t index) const { return vec_.at(index); }
	Key& at(const size_t index) { return vec_.at(index); }

	/**
	 * Check whether @p key exists in the ordered vector.
	 */
	bool contains(const Key& key) const { return find(key) != end(); }

	/**
	 * @brief Remove @p k from sorted vector.
	 *
	 * This function expects the vector to be sorted.
	 */
	size_t erase(const Key& k) {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		const auto found_value_it = find(k);
		if (found_value_it == vec_.end()) { return 0; }
		vec_.erase(found_value_it);
		MATA_EXPENSIVE_ASSERT(is_sorted());
		return 1;
	}

	bool empty() const { return vec_.empty(); }

	// Indexes which ar staying are shifted left to take place of those that are not staying.
	template <typename Fun> void filter_indexes(Fun is_staying) { utils::filter_indexes(vec_, std::move(is_staying)); }

	// Indexes with content which is staying are shifted left to take place of indexes with content that is not staying.
	template <typename Fun> void filter(Fun is_staying) { utils::filter(vec_, std::move(is_staying)); }

	const_reference back() const { return vec_.back(); }

	/**
	 * @brief Get reference to the last element in the vector.
	 *
	 * Modifying the underlying value in the reference could break sortedness.
	 */
	reference back() { return vec_.back(); }

	void pop_back() { return vec_.pop_back(); }

	const_iterator begin() const { return vec_.begin(); }
	const_iterator end() const { return vec_.end(); }

	iterator begin() { return vec_.begin(); }
	iterator end() { return vec_.end(); }

	const_iterator cbegin() const { return begin(); }
	const_iterator cend() const { return end(); }

	/**
	 * @brief  Overloaded << operator
	 *
	 * Overloaded << operator for output stream.
	 *
	 * @see  to_str()
	 *
	 * @param[in]  os    The output stream
	 * @param[in]  vec   Assignment to the variables
	 *
	 * @returns  Modified output stream
	 */
	friend std::ostream& operator<<(std::ostream& os, const OrdVector& vec) {
		std::string result = "{";

		for (auto it = vec.cbegin(); it != vec.cend(); ++it) {
			result += ((it != vec.begin()) ? ", " : " ") + to_str(*it);
		}

		return os << (result + "}");
	}

	bool operator==(const OrdVector& rhs) const {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());
		return vec_ == rhs.vec_;
	}

	std::weak_ordering operator<=>(const OrdVector& rhs) const {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());
		return vec_ <=> rhs.vec_;
	}

	const VectorType& to_vector() const { return vec_; }
	VectorType& to_vector_mut() { return vec_; }

	bool is_subset_of(const OrdVector& bigger) const {
		return std::includes(bigger.cbegin(), bigger.cend(), this->cbegin(), this->cend());
	}

	bool is_intersection_empty_with(const OrdVector& rhs) const {
		MATA_EXPENSIVE_ASSERT(is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());

		const_iterator it_lhs = begin();
		const_iterator it_rhs = rhs.begin();

		while ((it_lhs != end()) &&
			   (it_rhs != rhs.end())) { // until we drop out of the array (or find a common element)
			if (*it_lhs == *it_rhs) { // in case there exists a common element
				return false;
			}
			if (*it_lhs < *it_rhs) { // in case the element in lhs is smaller
				++it_lhs;
			} else { // in case the element in rhs is smaller
				MATA_ASSERT(*it_lhs > *it_rhs);
				++it_rhs;
			}
		}
		return true;
	}

	// Renames numbers in the vector according to the renaming, q becomes renaming[q]. The renaming may reorder or
	//  merge elements, so the result is sorted and deduplicated again.
	void rename(const std::vector<Key>& renaming) {
		utils::rename(vec_, renaming);
		utils::sort_and_rmdupl(vec_);
	}

	static OrdVector difference(const OrdVector& lhs, const OrdVector& rhs) {
		MATA_EXPENSIVE_ASSERT(lhs.is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());

		OrdVector result{};
		auto lhs_it{lhs.begin()};
		auto rhs_it{rhs.begin()};

		while (lhs_it != lhs.end()) {
			if (rhs_it == rhs.end()) {
				result.push_back(*lhs_it);
				++lhs_it;
			} else if (*lhs_it == *rhs_it) {
				++lhs_it;
				++rhs_it;
			} else if (*lhs_it < *rhs_it) {
				result.push_back(*lhs_it);
				++lhs_it;
			} else if (*lhs_it > *rhs_it) {
				++rhs_it;
			}
		}

		MATA_EXPENSIVE_ASSERT(result.is_sorted());
		return result;
	}

	/**
	 * @brief Write the union of @p lhs and @p rhs into @p result.
	 *
	 * @p result has to be empty: the elements are appended to it, and the return value counts them against
	 *  @p lhs. Passing a cleared buffer instead of a fresh vector keeps its capacity across calls, which is
	 *  what makes this overload worth having next to @c set_union(lhs, rhs).
	 * @return @c true iff @p rhs has an element that is not in @p lhs.
	 */
	static bool set_union(const OrdVector& lhs, const OrdVector& rhs, OrdVector& result) {
		MATA_ASSERT(result.empty());
		MATA_EXPENSIVE_ASSERT(lhs.is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());

		const bool rhs_empty{rhs.empty()};
		if (lhs.empty()) {
			result = rhs;
			return !rhs_empty;
		}
		if (rhs_empty) {
			result = lhs;
			return false;
		}

		result.reserve(lhs.size() + rhs.size());
		std::ranges::set_union(lhs.vec_, rhs.vec_, std::back_inserter(result.vec_));

		MATA_EXPENSIVE_ASSERT(result.is_sorted());
		return result.size() > lhs.size();
	}

	static OrdVector set_union(const OrdVector& lhs, const OrdVector& rhs) {
		OrdVector result{};
		set_union(lhs, rhs, result);
		return result;
	}

	static OrdVector intersection(const OrdVector& lhs, const OrdVector& rhs) {
		MATA_EXPENSIVE_ASSERT(lhs.is_sorted());
		MATA_EXPENSIVE_ASSERT(rhs.is_sorted());

		OrdVector result{};

		auto lhs_it = lhs.begin();
		auto rhs_it = rhs.vec_.begin();

		while ((lhs_it != lhs.end()) && (rhs_it != rhs.end())) { // Until we get to the end of both vectors.
			if (*lhs_it == *rhs_it) {
				result.push_back(*lhs_it);
				++lhs_it;
				++rhs_it;
			} else if (*lhs_it < *rhs_it) {
				++lhs_it;
			} else if (*rhs_it < *lhs_it) {
				++rhs_it;
			}
		}

		MATA_EXPENSIVE_ASSERT(result.is_sorted());
		return result;
	}
}; // Class OrdVector.

} // Namespace mata::utils.

template <class Key, class Allocator> struct std::hash<mata::utils::OrdVector<Key, Allocator>> {
	std::size_t operator()(const mata::utils::OrdVector<Key, Allocator>& vec) const {
		return mata::utils::hash_range(vec.begin(), vec.end());
	}
};

#endif // MATA_ORD_VECTOR_HH_.
