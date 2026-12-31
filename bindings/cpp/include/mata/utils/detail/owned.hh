/** @file
 * @brief The base of the classes whose objects belong to the Rust code.
 */

#ifndef MATA_UTILS_DETAIL_OWNED_HH
#define MATA_UTILS_DETAIL_OWNED_HH

#include <array>
#include <cstddef>
#include <type_traits>
#include <utility>

#include "mata/core/post-workspace.hh"

namespace mata {
class Delta;
class StatePost;
} // namespace mata

namespace mata::nfaintv {
class Delta;
class IntervalPost;
} // namespace mata::nfaintv

namespace mata::nft::internal {
class LevelItems;
} // namespace mata::nft::internal

namespace mata::utils {
template <typename Number> class SparseSet;
} // namespace mata::utils

namespace mata::utils::detail {

/// @name From the start to the end of an object
/// The first two functions get the place for a new object: @c create() starts an empty one there, @c copy() a copy.
///@{
void create(Delta* delta) noexcept;
void create(StatePost* state_post) noexcept;
void create(nfaintv::Delta* delta) noexcept;
void create(nfaintv::IntervalPost* post) noexcept;
void create(nft::internal::LevelItems* levels) noexcept;
void create(SparseSet<State>* states) noexcept;

void copy(const Delta& delta, Delta* copied) noexcept;
void copy(const StatePost& state_post, StatePost* copied) noexcept;
void copy(const nfaintv::Delta& delta, nfaintv::Delta* copied) noexcept;
void copy(const nfaintv::IntervalPost& post, nfaintv::IntervalPost* copied) noexcept;
void copy(const nft::internal::LevelItems& levels, nft::internal::LevelItems* copied) noexcept;
void copy(const SparseSet<State>& states, SparseSet<State>* copied) noexcept;

void destroy(Delta* delta) noexcept;
void destroy(StatePost* state_post) noexcept;
void destroy(nfaintv::Delta* delta) noexcept;
void destroy(nfaintv::IntervalPost* post) noexcept;
void destroy(nft::internal::LevelItems* levels) noexcept;
void destroy(SparseSet<State>* states) noexcept;
///@}

/**
 * @brief The head of a list in the memory of the Rust code, a @c Vec there.
 *
 * C++ code reads the items in place, and it leaves everything else to the Rust code. That one does not compile if its
 *  lists have these members in another order.
 */
template <typename T> class List {
  public:
	T* data() noexcept { return start_; }
	const T* data() const noexcept { return start_; }
	const T* begin() const noexcept { return start_; }
	const T* end() const noexcept { return start_ + size_; }
	std::size_t size() const noexcept { return size_; }
	std::size_t capacity() const noexcept { return capacity_; }

  private:
	std::size_t capacity_{0};
	T* start_{nullptr};
	std::size_t size_{0};
};

/**
 * @brief The base of a class whose objects are objects of the Rust code.
 *
 * C++ code moves them by moving their members and reads their lists. Everything else is a call.
 *
 * @tparam T The derived class, which adds no data members.
 * @tparam Members The members of an object. None of them owns anything in the eyes of C++ code.
 */
template <typename T, typename Members> class Owned {
	static_assert(std::is_trivially_copyable_v<Members> && std::is_standard_layout_v<Members>);

  protected:
	Owned() noexcept { create(static_cast<T*>(this)); }
	Owned(const Owned& other) noexcept { copy(static_cast<const T&>(other), static_cast<T*>(this)); }
	/// Leaves @p other empty.
	Owned(Owned&& other) noexcept : Owned{} { std::swap(owned_, other.owned_); }
	Owned& operator=(const Owned& other) noexcept {
		if (this != &other) { *this = Owned{other}; }
		return *this;
	}
	/// Leaves @p other empty.
	Owned& operator=(Owned&& other) noexcept {
		if (this != &other) {
			Owned moved{std::move(other)};
			std::swap(owned_, moved.owned_);
		}
		return *this;
	}
	~Owned() { destroy(static_cast<T*>(this)); }

	Members owned_{};
};

/// The members of a relation.
template <typename StatePost> struct RelationMembers {
	List<StatePost> state_posts{};
	std::array<std::size_t, 6> caches{}; ///< What the Rust code remembers of the transitions.
};

} // namespace mata::utils::detail

#endif // MATA_UTILS_DETAIL_OWNED_HH
