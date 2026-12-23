// Based on
/**
	SparseSet.h
	Implements a class template of a sparse
	set of unsigned integers.
  @author Sam Griffiths
  www.computist.xyz
	https://gist.github.com/sjgriffiths/06732c6076b9db8a7cf4dfe3a7aed43a
*/
// there may be better implementations out there, something in boost, or
// https://github.com/lluchs/sparsearray
// https://stackoverflow.com/questions/76205534/is-there-high-performance-data-structure-for-sparse-bit-map-set-semantic-queries
// https://gist.github.com/Gpinchon/19dd224d5e7fc92596e01f5df6508e2a
// https://www.codeproject.com/Articles/859324/Fast-Implementations-of-Sparse-Sets-in-Cplusplus

#ifndef LIBMATA_SPARSE_SET_HH
#define LIBMATA_SPARSE_SET_HH

#include <algorithm>
#include <concepts>
#include <cstddef>
#include <cstdint>
#include <iterator>
#include <ranges>
#include <type_traits>
#include <vector>

#include "assert.hh"
#include "ord-vector.hh"

namespace mata::utils {

template <typename T>
concept Iterable = requires(const T& t) {
	typename std::iterator_traits<decltype(std::ranges::begin(t))>::value_type;
	{ std::ranges::begin(t) } -> std::same_as<decltype(std::ranges::end(t))>;
};

/**
 * @brief  Implementation of a set of non-negative numbers using sparse-set.
 *
 * This class implements the interface of a set (similar to std::set) using sparse-set date structure,
 * that is, a pair of vectors dense and sparse (... google it).
 * Importantly
 * - Insertion and removal are constant time.
 * - Iteration is linear in the number of stored elements.
 * - Only the sparse index allocates as many indexes as the maximal stored number; the dense array grows with the
 *   number of stored elements.
 *
 * @tparam  Number  Number type: type of numbers contained in the container.
 */
template <typename Number> class SparseSet {
	static_assert(std::is_unsigned_v<Number>, "SparseSet can only contain unsigned integers");

  private:
	std::vector<Number> dense_{}; // Dense set of elements.
	std::vector<Number> sparse_{}; // Map of elements to dense set indices.

	/// Number of elements which are in the set (current size).
	size_t size_ = 0;

	/// @brief Over-approximation of Number in sparse set. It represents the Numbers which were in the set throughout
	/// the
	///  life of the set until now.
	///
	/// `truncate()` will update the domain size to the current maximal Number + 1.
	/// Constructor can preallocate the sparse set and set domain size to the requested value.
	/// The sparse index is preallocated to at least @c domain_size_ size; the dense array tracks @c size_ instead.
	size_t domain_size_ = 0;

  public:
	using iterator = typename std::vector<Number>::const_iterator;
	using const_iterator = typename std::vector<Number>::const_iterator;

	iterator begin() { return dense_.begin(); }

	const_iterator begin() const { return dense_.begin(); }

	iterator end() { return dense_.begin() + static_cast<std::ptrdiff_t>(size_); }

	const_iterator end() const { return dense_.begin() + static_cast<std::ptrdiff_t>(size_); }

	size_t size() const { return size_; }
	size_t domain_size() const { return domain_size_; }

	bool empty() const { return size_ == 0; }

	void clear() {
		size_ = 0;
		dense_.clear();
	}

	// TODO: maybe we could reserve space more efficiently, by something as doubling?
	//  But we should not create havoc with domain_size, which is used outside, namely for determining the states of an
	//  automaton.
	void reserve(size_t u) {
		if (u > domain_size_) {
			sparse_.resize(u, 0);
			domain_size_ = u;
		}
		MATA_ASSERT(sizes_consistent());
		MATA_EXPENSIVE_ASSERT(consistent());
	}

	bool contains(const Number val) const {
		return val < domain_size_ && sparse_[val] < size_ && dense_[sparse_[val]] == val;
	}

	void insert(const Number val) {
		MATA_ASSERT(sizes_consistent());
		MATA_EXPENSIVE_ASSERT(consistent());

		if (!contains(val)) {
			if (static_cast<size_t>(val) >= domain_size_) { reserve(static_cast<size_t>(val) + 1); }
			dense_.push_back(val);
			sparse_[val] = static_cast<Number>(size_);
			++size_;
		}

		MATA_ASSERT(sizes_consistent() && contains(val));
		MATA_EXPENSIVE_ASSERT(consistent());
	}

	/**
	 * Erase @p number from the set without checking for its existence.
	 * @param number Number to be erased.
	 * @pre @p number exists in the set.
	 */
	void erase_nocheck(const Number number) {
		dense_[sparse_[number]] = dense_[size_ - 1];
		sparse_[dense_[size_ - 1]] = sparse_[number];
		--size_;
		dense_.pop_back();
	}

	void erase(const Number val) {
		if (contains(val)) { erase_nocheck(val); }
	}

	//////////////////////////////////////////////////////////////////////////////////
	///     New Mata code
	//////////////////////////////////////////////////////////////////////////////////

	// Constructors:

	SparseSet() = default;
	/// Basic constructor where you may reserve a domain size.
	explicit SparseSet(Number domain_size) : sparse_(domain_size, 0), domain_size_(domain_size) {
		MATA_ASSERT(consistent());
	};

	SparseSet(std::initializer_list<Number> list) {
		insert(list.begin(), list.end());
		MATA_ASSERT(consistent());
	}

	template <class InputIterator> explicit SparseSet(InputIterator first, InputIterator last) {
		insert(first, last);
		MATA_ASSERT(consistent());
	}

	/// Construct from any range of numbers convertible to @c Number.
	///
	/// A forwarding reference keeps ranges whose @c begin()/@c end() are callable
	/// on a non-const object only (e.g. a named @c std::views::filter result) usable.
	/// Elements are converted from the references the range yields, built-in arrays work through range access, and
	/// the sentinel may differ from the iterator type.
	/// @c SparseSet and @c BoolVector are excluded so that the copy/move and
	/// bit-index constructors win over this greedy template.
	template <class T>
		requires std::ranges::input_range<T> && std::convertible_to<std::ranges::range_reference_t<T>, Number> &&
				 (!std::same_as<std::remove_cvref_t<T>, SparseSet>) &&
				 (!std::same_as<std::remove_cvref_t<T>, BoolVector>)
	explicit SparseSet(T&& container) {
		// The sentinel may have a type of its own: one combined declaration would require a common type.
		const auto end{std::ranges::end(container)};
		for (auto it{std::ranges::begin(container)}; it != end; ++it) {
			const Number element = *it;
			insert(element);
		}
		MATA_ASSERT(consistent());
	}

	// This is actually weird, what if the vector is not boolean values but values themselves?
	explicit SparseSet(const BoolVector& bv) {
		reserve(bv.size());
		for (size_t i = 0; i < bv.size(); i++) {
			if (bv[i]) { insert(static_cast<Number>(i)); }
		}
		MATA_ASSERT(consistent());
	}

	SparseSet(const SparseSet<Number>& rhs) = default;
	SparseSet(SparseSet<Number>&& other) noexcept
		: dense_{std::move(other.dense_)},
		  sparse_{std::move(other.sparse_)},
		  size_{other.size_},
		  domain_size_{other.domain_size_} {
		other.size_ = 0;
		other.domain_size_ = 0;
		MATA_ASSERT(consistent());
	}

	SparseSet<Number>& operator=(const SparseSet<Number>& rhs) = default;
	SparseSet<Number>& operator=(SparseSet<Number>&& other) noexcept {
		if (this != &other) {
			dense_ = std::move(other.dense_);
			sparse_ = std::move(other.sparse_);
			size_ = other.size_;
			domain_size_ = other.domain_size_;
			other.size_ = 0;
			other.domain_size_ = 0;
		}
		MATA_ASSERT(consistent());
		return *this;
	}
	~SparseSet() = default;

	/// Compare the contents: the sparse index keeps stale slots, and the order of the dense array and the domain size
	///  depend on the insertion history, so equal sets may differ member-wise.
	bool operator==(const SparseSet<Number>& other) const {
		if (size_ != other.size_) { return false; }
		for (size_t i{0}; i < size_; ++i) {
			if (!other.contains(dense_[i])) { return false; }
		}
		return true;
	}

	// Things

	/// The O(1) part of @c consistent(), cheap enough for every insertion.
	bool sizes_consistent() const {
		return domain_size_ >= size_ && dense_.size() == size_ && sparse_.size() >= domain_size_;
	}

	// Tests the basic invariant of the sparse set.
	bool consistent() const {
		return sizes_consistent() && (max() < domain_size_ || (size_ == 0 && domain_size_ == 0));
	}

	/**
	 * @return True if predicate for @p q is set. False otherwise (even if q is out of range of the predicate).
	 */
	bool operator[](Number q) const { return contains(q); }

	template <class InputIterator> void insert(InputIterator first, InputIterator last) {
		std::for_each(first, last, [this](const Number element) { insert(element); });
		MATA_ASSERT(consistent());
	}

	template <Iterable T> void insert(const T& set) { insert(std::ranges::begin(set), std::ranges::end(set)); }

	void insert(const std::initializer_list<Number>& list) { insert(list.begin(), list.end()); }

	template <class InputIterator> void erase(InputIterator first, InputIterator last) {
		while (first != last) {
			erase(*first);
			++first;
		}
		MATA_ASSERT(consistent());
	}

	// Ranges over our own dense array are erased back to front: erasing position i moves the last element into i, so
	//  positions below i keep their elements while iterators into the popped tail would be invalidated.
	template <Iterable T> void erase(const T& set) {
		const auto first{std::ranges::begin(set)};
		const auto last{std::ranges::end(set)};
		const auto address = [](const auto& iterator) -> const void* {
			if constexpr (std::contiguous_iterator<std::remove_cvref_t<decltype(iterator)>>) {
				return std::to_address(iterator);
			} else {
				return nullptr;
			}
		};
		const auto first_address{reinterpret_cast<std::uintptr_t>(address(first))};
		const auto last_address{reinterpret_cast<std::uintptr_t>(address(last))};
		const auto dense_begin{reinterpret_cast<std::uintptr_t>(dense_.data())};
		const auto dense_end{reinterpret_cast<std::uintptr_t>(dense_.data() + dense_.size())};
		if (first_address >= dense_begin && first_address <= dense_end && last_address >= dense_begin &&
			last_address <= dense_end) {
			const auto first_index{(first_address - dense_begin) / sizeof(Number)};
			for (auto index{(last_address - dense_begin) / sizeof(Number)}; index > first_index;) {
				--index;
				erase_nocheck(dense_[index]);
			}
			MATA_ASSERT(consistent());
		} else {
			erase(first, last);
		}
	}

	void erase(const std::initializer_list<Number>& list) { erase(list.begin(), list.end()); }

	// call this (instead of the friend are_disjoint) if you want the other container to be iterated (e.g. if it does
	// not have constant membership)
	template <class T> bool intersects_with(const T& set) const {
		return std::ranges::any_of(set, [this](const auto& element) { return contains(element); });
	}

	/*
	 * Complements the set with respect to a given number of elements = the maximum number + 1.
	 */
	void complement(const size_t new_domain_size) {
		const size_t old_domain_size = domain_size_;
		for (size_t i = 0; i < new_domain_size; ++i) {
			const auto number{static_cast<Number>(i)};
			if (contains(number)) {
				erase_nocheck(number);
			} else {
				insert(number);
			}
		}
		for (size_t i = new_domain_size; i < old_domain_size; ++i) { erase(static_cast<Number>(i)); }

		MATA_ASSERT(consistent());
	}

	template <typename F> void filter(F is_staying) {
		for (size_t i{0}; i < size_; ++i) {
			while (i < size_ && !is_staying(dense_[i])) { erase(dense_[i]); }
		}

		MATA_ASSERT(consistent());
	}

	void sort() {
		std::sort(dense_.begin(), dense_.begin() + static_cast<std::ptrdiff_t>(size_));
		for (size_t i = 0; i < size_; ++i) { sparse_[dense_[i]] = static_cast<Number>(i); }

		MATA_ASSERT(consistent());
	}

	template <typename F> void rename(F renaming) {
		for (size_t i = 0; i < size_; ++i) {
			if (dense_[i] != renaming(dense_[i])) {
				dense_[i] = renaming(dense_[i]);
				if (dense_[i] >= domain_size_) { reserve(static_cast<size_t>(dense_[i]) + 1); }
				sparse_[dense_[i]] = static_cast<Number>(i);
			}
		}

		MATA_ASSERT(consistent());
	}

	/// @brief Maximal Number in set.
	///
	/// Expensive operation as it has to compute the maximal Number in linear time. The index is a @c size_t: a full
	///  @c SparseSet<uint8_t> holds 256 elements, which a @c Number index could never reach.
	Number max() const {
		Number max = 0;
		for (size_t i = 0; i < size_; ++i) {
			if (max < dense_[i]) { max = dense_[i]; }
		}
		return max;
	}

	void truncate() {
		if (size_ == 0) {
			domain_size_ = 0;
		} else {
			domain_size_ = max() + 1;
		}

		MATA_ASSERT(consistent());
	}

	// This could be a template with types of A and B both as parameters, in utils?
	friend bool are_disjoint(const SparseSet& a, const SparseSet& b) {
		if (a.size() > b.size()) { return are_disjoint(b, a); }
		return !std::ranges::any_of(a, [&b](auto i) { return b.contains(i); });
	}
};
} // namespace mata::utils
#endif
