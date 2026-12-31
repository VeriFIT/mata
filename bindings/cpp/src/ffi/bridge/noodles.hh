// Made from bindings/cpp/mata-cpp/src/noodles.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../noodles.hh"
#include <cstddef>
#include <cstdint>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Weffc++"
namespace rust {
inline namespace cxxbridge1 {
// #include "rust/cxx.h"

#ifndef CXXBRIDGE1_RUST_BOX
#define CXXBRIDGE1_RUST_BOX
template <typename T>
class Box final {
public:
  using element_type = T;
  using const_pointer =
      typename std::add_pointer<typename std::add_const<T>::type>::type;
  using pointer = typename std::add_pointer<T>::type;

  Box() = delete;
  Box(Box &&) noexcept;
  ~Box() noexcept;

  explicit Box(const T &);
  explicit Box(T &&);

  Box &operator=(Box &&) & noexcept;

  const T *operator->() const noexcept;
  const T &operator*() const noexcept;
  T *operator->() noexcept;
  T &operator*() noexcept;

  template <typename... Fields>
  static Box in_place(Fields &&...);

  void swap(Box &) noexcept;

  static Box from_raw(T *) noexcept;

  T *into_raw() noexcept;

  /* Deprecated */ using value_type = element_type;

private:
  class uninit;
  class allocation;
  Box(uninit) noexcept;
  void drop() noexcept;

  friend void swap(Box &lhs, Box &rhs) noexcept { lhs.swap(rhs); }

  T *ptr;
};

template <typename T>
class Box<T>::uninit {};

template <typename T>
class Box<T>::allocation {
  static T *alloc() noexcept;
  static void dealloc(T *) noexcept;

public:
  allocation() noexcept : ptr(alloc()) {}
  ~allocation() noexcept {
    if (this->ptr) {
      dealloc(this->ptr);
    }
  }
  T *ptr;
};

template <typename T>
Box<T>::Box(Box &&other) noexcept : ptr(other.ptr) {
  other.ptr = nullptr;
}

template <typename T>
Box<T>::Box(const T &val) {
  allocation alloc;
  ::new (alloc.ptr) T(val);
  this->ptr = alloc.ptr;
  alloc.ptr = nullptr;
}

template <typename T>
Box<T>::Box(T &&val) {
  allocation alloc;
  ::new (alloc.ptr) T(std::move(val));
  this->ptr = alloc.ptr;
  alloc.ptr = nullptr;
}

template <typename T>
Box<T>::~Box() noexcept {
  if (this->ptr) {
    this->drop();
  }
}

template <typename T>
Box<T> &Box<T>::operator=(Box &&other) & noexcept {
  if (this->ptr) {
    this->drop();
  }
  this->ptr = other.ptr;
  other.ptr = nullptr;
  return *this;
}

template <typename T>
const T *Box<T>::operator->() const noexcept {
  return this->ptr;
}

template <typename T>
const T &Box<T>::operator*() const noexcept {
  return *this->ptr;
}

template <typename T>
T *Box<T>::operator->() noexcept {
  return this->ptr;
}

template <typename T>
T &Box<T>::operator*() noexcept {
  return *this->ptr;
}

template <typename T>
template <typename... Fields>
Box<T> Box<T>::in_place(Fields &&...fields) {
  allocation alloc;
  auto ptr = alloc.ptr;
  ::new (ptr) T{std::forward<Fields>(fields)...};
  alloc.ptr = nullptr;
  return from_raw(ptr);
}

template <typename T>
void Box<T>::swap(Box &rhs) noexcept {
  using std::swap;
  swap(this->ptr, rhs.ptr);
}

template <typename T>
Box<T> Box<T>::from_raw(T *raw) noexcept {
  Box box = uninit{};
  box.ptr = raw;
  return box;
}

template <typename T>
T *Box<T>::into_raw() noexcept {
  T *raw = this->ptr;
  this->ptr = nullptr;
  return raw;
}

template <typename T>
Box<T>::Box(uninit) noexcept {}
#endif // CXXBRIDGE1_RUST_BOX

#ifndef CXXBRIDGE1_RUST_OPAQUE
#define CXXBRIDGE1_RUST_OPAQUE
class Opaque {
public:
  Opaque() = delete;
  Opaque(const Opaque &) = delete;
  ~Opaque() = delete;
};
#endif // CXXBRIDGE1_RUST_OPAQUE

#ifndef CXXBRIDGE1_IS_COMPLETE
#define CXXBRIDGE1_IS_COMPLETE
namespace detail {
namespace {
template <typename T, typename = std::size_t>
struct is_complete : std::false_type {};
template <typename T>
struct is_complete<T, decltype(sizeof(T))> : std::true_type {};
} // namespace
} // namespace detail
#endif // CXXBRIDGE1_IS_COMPLETE

#ifndef CXXBRIDGE1_LAYOUT
#define CXXBRIDGE1_LAYOUT
class layout {
  template <typename T>
  friend std::size_t size_of();
  template <typename T>
  friend std::size_t align_of();
  template <typename T>
  static typename std::enable_if<std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_size_of() {
    return T::layout::size();
  }
  template <typename T>
  static typename std::enable_if<!std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_size_of() {
    return sizeof(T);
  }
  template <typename T>
  static
      typename std::enable_if<detail::is_complete<T>::value, std::size_t>::type
      size_of() {
    return do_size_of<T>();
  }
  template <typename T>
  static typename std::enable_if<std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_align_of() {
    return T::layout::align();
  }
  template <typename T>
  static typename std::enable_if<!std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_align_of() {
    return alignof(T);
  }
  template <typename T>
  static
      typename std::enable_if<detail::is_complete<T>::value, std::size_t>::type
      align_of() {
    return do_align_of<T>();
  }
};

template <typename T>
std::size_t size_of() {
  return layout::size_of<T>();
}

template <typename T>
std::size_t align_of() {
  return layout::align_of<T>();
}
#endif // CXXBRIDGE1_LAYOUT
} // namespace cxxbridge1
} // namespace rust

#if __cplusplus >= 201402L
#define CXX_DEFAULT_VALUE(value) = value
#else
#define CXX_DEFAULT_VALUE(value)
#endif

namespace mata {
  namespace ffi {
    struct NoodleOptions;
    struct NoodleStep;
    struct StepBlock;
    struct TransitionBlock;
    enum class ProductReduction : ::std::uint8_t;
    struct TransducerProductOptions;
    using NoodleOrderKind = ::mata::ffi::NoodleOrderKind;
    using AutomatonStore = ::mata::ffi::AutomatonStore;
    using IntervalNfaStore = ::mata::ffi::IntervalNfaStore;
    using IntervalNftStore = ::mata::ffi::IntervalNftStore;
    using NoodleWalkOwner = ::mata::ffi::NoodleWalkOwner;
    using SegmentPartObserver = ::mata::ffi::SegmentPartObserver;
    using SegmentationOwner = ::mata::ffi::SegmentationOwner;
    struct NoodleWalk;
    struct Segmentation;
  }
}

namespace mata {
namespace ffi {
static_assert(::std::is_enum<NoodleOrderKind>::value, "expected enum");
static_assert(sizeof(NoodleOrderKind) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(NoodleOrderKind::Forward) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(NoodleOrderKind::Reverse) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(NoodleOrderKind::SmallestFirst) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(NoodleOrderKind::LargestFirst) == 3, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(NoodleOrderKind::Random) == 4, "disagrees with the value in #[cxx::bridge]");

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$NoodleOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$NoodleOptions
// Which noodles there are and in which order they come.
struct NoodleOptions final {
  ::mata::ffi::NoodleOrderKind order;
  // The start of the random numbers, which only the random order needs.
  ::std::uint64_t seed CXX_DEFAULT_VALUE(0);
  // Whether noodles may have segments that accept nothing.
  bool keeps_empty CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$NoodleOptions

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$NoodleStep
#define CXXBRIDGE1_STRUCT_mata$ffi$NoodleStep
// A segment of a noodle.
struct NoodleStep final {
  // The number of the automaton in the store.
  ::std::size_t automaton CXX_DEFAULT_VALUE(0);
  // The state of the automaton where the segment starts.
  ::mata::ffi::State initial;
  // How often each of the sorted delimiters is read before the segment, or null if this is not counted.
  ::std::uint32_t const *counts CXX_DEFAULT_VALUE(nullptr);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$NoodleStep

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$StepBlock
#define CXXBRIDGE1_STRUCT_mata$ffi$StepBlock
// Where the segments of a noodle are.
struct StepBlock final {
  ::mata::ffi::NoodleStep const *start CXX_DEFAULT_VALUE(nullptr);
  ::std::size_t size CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$StepBlock

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TransitionBlock
#define CXXBRIDGE1_STRUCT_mata$ffi$TransitionBlock
// Where some transitions are.
struct TransitionBlock final {
  ::mata::ffi::Transition const *start CXX_DEFAULT_VALUE(nullptr);
  ::std::size_t size CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TransitionBlock

#ifndef CXXBRIDGE1_ENUM_mata$ffi$ProductReduction
#define CXXBRIDGE1_ENUM_mata$ffi$ProductReduction
// How the segment automaton of an equation is made smaller.
enum class ProductReduction : ::std::uint8_t {
  // Not at all.
  None = 0,
  // By the forward simulation.
  Forward = 1,
  // By the backward simulation.
  Backward = 2,
  // By the forward simulation and then by the backward one.
  Both = 3,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$ProductReduction

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TransducerProductOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$TransducerProductOptions
// How a transducer is combined with the automata for its tapes.
struct TransducerProductOptions final {
  // Whether the result is reduced by simulation.
  bool is_reduced CXX_DEFAULT_VALUE(false);
  // Whether the transducer is composed with one input automaton after the other if this gives the same relation.
  bool splits_input CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TransducerProductOptions

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$NoodleWalk
#define CXXBRIDGE1_STRUCT_mata$ffi$NoodleWalk
// A walk over noodles.
struct NoodleWalk final : public ::rust::Opaque {
  // Stores where the segments of the next noodle are, and whether there is any. They stay valid until the walk goes
  // on or ends.
  ::mata::ffi::Status next(::mata::ffi::StepBlock &noodle, bool &is_found) noexcept;

  ~NoodleWalk() = delete;

private:
  friend ::rust::layout;
  struct layout {
    static ::std::size_t size() noexcept;
    static ::std::size_t align() noexcept;
  };
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$NoodleWalk

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Segmentation
#define CXXBRIDGE1_STRUCT_mata$ffi$Segmentation
// Where a segment automaton is cut into segments.
struct Segmentation final : public ::rust::Opaque {
  // The number of segments, at least one.
  ::std::size_t num_segments() const noexcept;

  // The transitions from the segment number `index` to the next one, none if there is no next one.
  ::mata::ffi::TransitionBlock cut(::std::size_t index) const noexcept;

  // The transitions from `state` to the next segment.
  ::mata::ffi::TransitionBlock cuts_from(::mata::ffi::State state) const noexcept;

  // How often a run to `state` reads each of the sorted delimiters, or null if there is no run with a transition.
  ::std::uint32_t const *delimiter_counts(::mata::ffi::State state) const noexcept;

  // Stores the segment number `index` of the automaton in which the segments were found. The states keep their
  // numbers.
  ::mata::ffi::Status segment(::mata::ffi::Automaton const &automaton, ::std::size_t index, ::mata::ffi::Automaton &segment) const noexcept;

  ~Segmentation() = delete;

private:
  friend ::rust::layout;
  struct layout {
    static ::std::size_t size() noexcept;
    static ::std::size_t align() noexcept;
  };
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Segmentation

// Starts a walk over the noodles of a segment automaton with one delimiter, and stores its number of segments.
::mata::ffi::Status noodles(::mata::ffi::Automaton const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept;

::mata::ffi::Status noodles(::mata::ffi::IntervalNfa const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept;

// Does the same for the sorted `delimiters`. Here, segments that accept only the empty word are left out, and the
// delimiters before the others are counted.
::mata::ffi::Status counted_noodles(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept;

::mata::ffi::Status counted_noodles(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept;

// The states of a segment keep their levels.
::mata::ffi::Status counted_noodles(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNftStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept;

// Finds the parts of `segments` between all their ends, of which noodles consist. Those without a word are left
// out unless `keeps_empty` is set.
::mata::ffi::Status segment_parts(::mata::ffi::AutomatonList segments, bool keeps_empty, ::mata::ffi::AutomatonStore &store, ::mata::ffi::SegmentPartObserver const &observer) noexcept;

// Leaves out noodles of which another noodle accepts all words, and stores the numbers of the others.
//
// The segments of all noodles follow each other, and each noodle has as many as `num_segments` says. A segment
// has an automaton, the state where it starts, and the numbers of the delimiters before it.
::mata::ffi::Status merge_noodles(::mata::ffi::AutomatonList automata, ::mata::ffi::StateList initials, ::mata::ffi::CountLists counts, ::mata::ffi::SizeList num_segments, ::mata::ffi::SizeBuffer &kept) noexcept;

::mata::ffi::Status merge_noodles(::mata::ffi::IntervalNfaList automata, ::mata::ffi::StateList initials, ::mata::ffi::CountLists counts, ::mata::ffi::SizeList num_segments, ::mata::ffi::SizeBuffer &kept) noexcept;

// Finds the segments of an automaton between transitions under the sorted `delimiters`.
::mata::ffi::Status find_segments(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::SegmentationOwner &owner) noexcept;

// Stores the segment automaton for the words that a concatenation of the `left` automata and the one on the
// `right` accept, and whether there are any. The delimiter is `EPSILON`.
::mata::ffi::Status left_side_product(::mata::ffi::AutomatonList left, ::mata::ffi::Automaton const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found) noexcept;

::mata::ffi::Status left_side_product(::mata::ffi::IntervalNfaList left, ::mata::ffi::IntervalNfa const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found) noexcept;

// Stores the segment automaton for the words that a concatenation of the `left` automata and one of the `right`
// automata accept, and whether there are any.
//
// The delimiter of the left side is `EPSILON`, and the one of the right side is the symbol before it. If
// `orders_delimiters` is set, adjacent delimiters stay only in the order that leaves the fewest noodles.
::mata::ffi::Status equation_product(::mata::ffi::AutomatonList left, ::mata::ffi::AutomatonList right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found) noexcept;

::mata::ffi::Status equation_product(::mata::ffi::IntervalNfaList left, ::mata::ffi::IntervalNfaList right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found) noexcept;

// Stores the segment automaton for `nft` between a concatenation of the `inputs` and one of the `outputs`, and
// whether it relates any words of them.
//
// The call fails if the transducer does not have two levels or if it has jumps.
::mata::ffi::Status transducer_product(::mata::ffi::Nft const &nft, ::mata::ffi::AutomatonList inputs, ::mata::ffi::AutomatonList outputs, ::mata::ffi::TransducerProductOptions options, ::mata::ffi::Automaton &product, bool &is_found) noexcept;

// Here, the states of the product have levels, and its delimiters are jumps.
::mata::ffi::Status transducer_product(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNfaList inputs, ::mata::ffi::IntervalNfaList outputs, ::mata::ffi::TransducerProductOptions options, ::mata::ffi::IntervalNft &product, bool &is_found) noexcept;

// Stores the transducer that a segment of a noodle of `transducer_product` stands for, and the words on its two
// tapes. The segment starts in the state `initial` of `product`.
::mata::ffi::Status transducer_segment(::mata::ffi::Automaton const &product, ::mata::ffi::State initial, ::mata::ffi::Nft &transducer, ::mata::ffi::Automaton &input, ::mata::ffi::Automaton &output) noexcept;

::mata::ffi::Status transducer_segment(::mata::ffi::IntervalNft const &product, ::mata::ffi::State initial, ::mata::ffi::IntervalNft &transducer, ::mata::ffi::IntervalNfa &input, ::mata::ffi::IntervalNfa &output) noexcept;

// Stores a deterministic automaton for the same words if it is found soon and has fewer states, and whether it
// is.
::mata::ffi::Status minimal_if_smaller(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &minimal, bool &is_found) noexcept;

// Stores whether the transducer has two levels and only one state, which is the initial and the final one, reads
// symbols from the input.
::mata::ffi::Status reads_in_one_state(::mata::ffi::IntervalNft const &nft, bool &reads_in_one_state) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
#pragma GCC diagnostic pop
