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
#include <span>
#include <type_traits>
#include <vector>

#include "assert.hh"
#include "detail/owned.hh"
#include "mata/core/post-workspace.hh"
#include "ord-vector.hh"

namespace mata::utils {

template <typename T>
concept Iterable = requires(const T& t) {
	typename std::iterator_traits<decltype(std::ranges::begin(t))>::value_type;
	{ std::ranges::begin(t) } -> std::same_as<decltype(std::ranges::end(t))>;
};

namespace detail {

/// Whether @p number is in the set with the numbers @p dense and their indices @p sparse.
template <typename Number>
bool is_member(const std::span<const Number> dense, const std::span<const Number> sparse, const Number number) {
	return number < sparse.size() && sparse[number] < dense.size() && dense[sparse[number]] == number;
}

/// The numbers of a @c SparseSet and the index of each of them.
template <typename Set, typename Number> class SparseSetStorage {
  protected:
	using const_iterator = typename std::vector<Number>::const_iterator;

	const std::vector<Number>& members_() const { return dense_; }
	const std::vector<Number>& indices_() const { return sparse_; }
	/// Adds a number unless it is there.
	void insert_(const Number number) {
		if (is_member<Number>(dense_, sparse_, number)) { return; }
		extend_domain_(static_cast<size_t>(number) + 1);
		sparse_[number] = static_cast<Number>(dense_.size());
		dense_.push_back(number);
	}
	/// Removes a number if it is there. The last one takes its place.
	void erase_(const Number number) {
		if (!is_member<Number>(dense_, sparse_, number)) { return; }
		dense_[sparse_[number]] = dense_.back();
		sparse_[dense_.back()] = sparse_[number];
		dense_.pop_back();
	}
	void clear_() { dense_.clear(); }
	void extend_domain_(const size_t size) {
		if (size > sparse_.size()) { sparse_.resize(size, 0); }
	}
	/// Lowers the domain size to the largest number + 1.
	void shrink_domain_() {
		sparse_.resize(dense_.empty() ? 0 : static_cast<size_t>(*std::ranges::max_element(dense_)) + 1);
	}

  private:
	std::vector<Number> dense_{}; ///< The numbers, in the order of insertion until one is erased.
	/// The index of every member in @c dense_, and anything for the other numbers of the domain. Its size is the
	///  domain size.
	std::vector<Number> sparse_{};
};

/// @name Edits of sets of states, which belong to the Rust code
/// @see @c SparseSetStorage for what they do.
///@{
void insert_state(SparseSet<State>& states, State state);
void erase_state(SparseSet<State>& states, State state) noexcept;
void clear_states(SparseSet<State>& states) noexcept;
void extend_domain(SparseSet<State>& states, size_t size);
void shrink_domain(SparseSet<State>& states) noexcept;
///@}

/// The members of a set of states: its states and the index of each of them.
struct StatesMembers {
	List<State> dense{};
	List<State> sparse{};
};

template <typename Set> class SparseSetStorage<Set, State> : protected Owned<Set, StatesMembers> {
  protected:
	using const_iterator = typename std::span<const State>::iterator;

	std::span<const State> members_() const { return this->owned_.dense; }
	std::span<const State> indices_() const { return this->owned_.sparse; }
	void insert_(const State state) { insert_state(self(), state); }
	void erase_(const State state) { erase_state(self(), state); }
	void clear_() { clear_states(self()); }
	void extend_domain_(const size_t size) { extend_domain(self(), size); }
	void shrink_domain_() { shrink_domain(self()); }

  private:
	Set& self() { return static_cast<Set&>(*this); }
};

} // namespace detail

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
template <typename Number> class SparseSet : detail::SparseSetStorage<SparseSet<Number>, Number> {
	static_assert(std::is_unsigned_v<Number>, "SparseSet can only contain unsigned integers");

	using Storage = detail::SparseSetStorage<SparseSet, Number>;
	friend Storage;
	friend detail::Owned<SparseSet, detail::StatesMembers>;
	using Storage::clear_;
	using Storage::erase_;
	using Storage::extend_domain_;
	using Storage::indices_;
	using Storage::insert_;
	using Storage::members_;
	using Storage::shrink_domain_;

  public:
	using typename Storage::const_iterator;
	using iterator = const_iterator;

	const_iterator begin() const { return members_().begin(); }

	const_iterator end() const { return members_().end(); }

	size_t size() const { return members_().size(); }

	/// @brief An upper bound of the numbers that were in the set throughout its life.
	///
	/// @c truncate() lowers it to the largest element + 1, and a constructor can start with a given domain size.
	size_t domain_size() const { return indices_().size(); }

	bool empty() const { return members_().empty(); }

	void clear() { clear_(); }

	// TODO: maybe we could reserve space more efficiently, by something as doubling?
	//  But we should not create havoc with domain_size, which is used outside, namely for determining the states of an
	//  automaton.
	void reserve(size_t u) {
		extend_domain_(u);
		MATA_ASSERT(sizes_consistent());
		MATA_EXPENSIVE_ASSERT(consistent());
	}

	bool contains(const Number val) const { return detail::is_member<Number>(members_(), indices_(), val); }

	void insert(const Number val) {
		MATA_ASSERT(sizes_consistent());
		MATA_EXPENSIVE_ASSERT(consistent());

		insert_(val);

		MATA_ASSERT(sizes_consistent() && contains(val));
		MATA_EXPENSIVE_ASSERT(consistent());
	}

	/**
	 * Erase @p number from the set without checking for its existence.
	 * @param number Number to be erased.
	 * @pre @p number exists in the set.
	 */
	void erase_nocheck(const Number number) { erase_(number); }

	void erase(const Number val) { erase_(val); }

	//////////////////////////////////////////////////////////////////////////////////
	///     New Mata code
	//////////////////////////////////////////////////////////////////////////////////

	// Constructors:

	SparseSet() = default;
	/// Basic constructor where you may reserve a domain size.
	explicit SparseSet(Number domain_size) { reserve(domain_size); }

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
	/// Leaves @p other empty, with an empty domain.
	SparseSet(SparseSet<Number>&& other) noexcept = default;

	SparseSet<Number>& operator=(const SparseSet<Number>& rhs) = default;
	/// Leaves @p other empty, with an empty domain.
	SparseSet<Number>& operator=(SparseSet<Number>&& other) noexcept = default;
	~SparseSet() = default;

	/// Compare the contents: the sparse index keeps stale slots, and the order of the dense array and the domain size
	///  depend on the insertion history, so equal sets may differ member-wise.
	bool operator==(const SparseSet<Number>& other) const {
		if (size() != other.size()) { return false; }
		return std::ranges::all_of(members_(), [&other](const Number number) { return other.contains(number); });
	}

	// Things

	/// The O(1) part of @c consistent(), cheap enough for every insertion.
	bool sizes_consistent() const { return domain_size() >= size(); }

	// Tests the basic invariant of the sparse set.
	bool consistent() const { return sizes_consistent() && (max() < domain_size() || (empty() && domain_size() == 0)); }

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
		const auto dense_begin{reinterpret_cast<std::uintptr_t>(members_().data())};
		const auto dense_end{reinterpret_cast<std::uintptr_t>(members_().data() + size())};
		if (first_address >= dense_begin && first_address <= dense_end && last_address >= dense_begin &&
			last_address <= dense_end) {
			const auto first_index{(first_address - dense_begin) / sizeof(Number)};
			for (auto index{(last_address - dense_begin) / sizeof(Number)}; index > first_index;) {
				--index;
				erase_nocheck(members_()[index]);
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
		const size_t old_domain_size = domain_size();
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
		for (size_t i{0}; i < size(); ++i) {
			while (i < size() && !is_staying(members_()[i])) { erase(members_()[i]); }
		}

		MATA_ASSERT(consistent());
	}

	void sort() {
		std::vector<Number> numbers(begin(), end());
		std::ranges::sort(numbers);
		replace_members_(numbers);
	}

	template <typename F> void rename(F renaming) {
		std::vector<Number> numbers(begin(), end());
		for (Number& number : numbers) { number = renaming(number); }
		replace_members_(numbers);
	}

	/// @brief Maximal Number in set.
	///
	/// Expensive operation as it has to compute the maximal Number in linear time. The index is a @c size_t: a full
	///  @c SparseSet<uint8_t> holds 256 elements, which a @c Number index could never reach.
	Number max() const {
		Number max = 0;
		for (const Number number : members_()) { max = std::max(max, number); }
		return max;
	}

	void truncate() {
		shrink_domain_();

		MATA_ASSERT(consistent());
	}

	// This could be a template with types of A and B both as parameters, in utils?
	friend bool are_disjoint(const SparseSet& a, const SparseSet& b) {
		if (a.size() > b.size()) { return are_disjoint(b, a); }
		return !std::ranges::any_of(a, [&b](auto i) { return b.contains(i); });
	}

  private:
	/// Puts @p numbers in the place of all members and keeps the domain.
	void replace_members_(const std::vector<Number>& numbers) {
		clear();
		for (const Number number : numbers) { insert_(number); }
		MATA_ASSERT(consistent());
	}
};
} // namespace mata::utils
#endif
