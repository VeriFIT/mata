// Made from bindings/cpp/mata-cpp/src/noodles.rs by the test `bridges` of that crate. Do not edit.
#include "../noodles.hh"
#include <cstddef>
#include <cstdint>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __GNUC__
#pragma GCC diagnostic ignored "-Wmissing-declarations"
#pragma GCC diagnostic ignored "-Wshadow"
#ifdef __clang__
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__
#endif // __GNUC__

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

#ifndef CXXBRIDGE1_RELOCATABLE
#define CXXBRIDGE1_RELOCATABLE
namespace detail {
template <typename... Ts>
struct make_void {
  using type = void;
};

template <typename... Ts>
using void_t = typename make_void<Ts...>::type;

template <typename Void, template <typename...> class, typename...>
struct detect : std::false_type {};
template <template <typename...> class T, typename... A>
struct detect<void_t<T<A...>>, T, A...> : std::true_type {};

template <template <typename...> class T, typename... A>
using is_detected = detect<void, T, A...>;

template <typename T>
using detect_IsRelocatable = typename T::IsRelocatable;

template <typename T>
struct get_IsRelocatable
    : std::is_same<typename T::IsRelocatable, std::true_type> {};
} // namespace detail

template <typename T>
struct IsRelocatable
    : std::conditional<
          detail::is_detected<detail::detect_IsRelocatable, T>::value,
          detail::get_IsRelocatable<T>,
          std::integral_constant<
              bool, std::is_trivially_move_constructible<T>::value &&
                        std::is_trivially_destructible<T>::value>>::type {};
#endif // CXXBRIDGE1_RELOCATABLE

namespace detail {
template <typename T, typename = void *>
struct operator_new {
  void *operator()(::std::size_t sz) { return ::operator new(sz); }
};

template <typename T>
struct operator_new<T, decltype(T::operator new(sizeof(T)))> {
  void *operator()(::std::size_t sz) { return T::operator new(sz); }
};
} // namespace detail

template <typename T>
union ManuallyDrop {
  T value;
  ManuallyDrop(T &&value) : value(::std::move(value)) {}
  ~ManuallyDrop() {}
};

template <typename T>
union MaybeUninit {
  T value;
  void *operator new(::std::size_t sz) { return detail::operator_new<T>{}(sz); }
  MaybeUninit() {}
  ~MaybeUninit() {}
};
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::AutomatonList>::value,
    "type mata::ffi::AutomatonList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `segment_parts`, `merge_noodles`, `left_side_product` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::CountLists>::value,
    "type mata::ffi::CountLists should be trivially move constructible and trivially destructible in C++ to be used as an argument of `merge_noodles`, `interval_merge_noodles` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalNfaList>::value,
    "type mata::ffi::IntervalNfaList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_merge_noodles`, `interval_left_side_product`, `interval_equation_product` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `merge_noodles`, `interval_merge_noodles` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as a field of `NoodleStep` or argument of `call`, `cuts_from`, `delimiter_counts` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `merge_noodles`, `interval_merge_noodles` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `noodles`, `interval_noodles`, `counted_noodles` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `counted_noodles`, `interval_counted_noodles`, `interval_nft_counted_noodles` in Rust");

namespace mata {
namespace ffi {
extern "C" {
::mata::ffi::Automaton const *mata$ffi$cxxbridge1$206$AutomatonStore$keep(::mata::ffi::AutomatonStore &self, ::mata::ffi::Automaton &automaton, ::std::size_t &index) noexcept {
  ::mata::ffi::Automaton const &(::mata::ffi::AutomatonStore::*keep$)(::mata::ffi::Automaton &, ::std::size_t &) = &::mata::ffi::AutomatonStore::keep;
  return &(self.*keep$)(automaton, index);
}

::mata::ffi::IntervalNfa const *mata$ffi$cxxbridge1$206$IntervalNfaStore$keep(::mata::ffi::IntervalNfaStore &self, ::mata::ffi::IntervalNfa &automaton, ::std::size_t &index) noexcept {
  ::mata::ffi::IntervalNfa const &(::mata::ffi::IntervalNfaStore::*keep$)(::mata::ffi::IntervalNfa &, ::std::size_t &) = &::mata::ffi::IntervalNfaStore::keep;
  return &(self.*keep$)(automaton, index);
}

::mata::ffi::IntervalNft const *mata$ffi$cxxbridge1$206$IntervalNftStore$keep(::mata::ffi::IntervalNftStore &self, ::mata::ffi::IntervalNft &nft, ::std::size_t &index) noexcept {
  ::mata::ffi::IntervalNft const &(::mata::ffi::IntervalNftStore::*keep$)(::mata::ffi::IntervalNft &, ::std::size_t &) = &::mata::ffi::IntervalNftStore::keep;
  return &(self.*keep$)(nft, index);
}

void mata$ffi$cxxbridge1$206$give_noodles(::mata::ffi::NoodleWalkOwner &owner, ::mata::ffi::NoodleWalk *walk) noexcept {
  void (*give_noodles$)(::mata::ffi::NoodleWalkOwner &, ::rust::Box<::mata::ffi::NoodleWalk>) = ::mata::ffi::give;
  give_noodles$(owner, ::rust::Box<::mata::ffi::NoodleWalk>::from_raw(walk));
}

bool mata$ffi$cxxbridge1$206$SegmentPartObserver$call(::mata::ffi::SegmentPartObserver const &self, ::mata::ffi::State *start, ::mata::ffi::State *end, ::std::size_t automaton, ::mata::ffi::State *initial) noexcept {
  bool (::mata::ffi::SegmentPartObserver::*call$)(::mata::ffi::State, ::mata::ffi::State, ::std::size_t, ::mata::ffi::State) const = &::mata::ffi::SegmentPartObserver::call;
  return (self.*call$)(::std::move(*start), ::std::move(*end), automaton, ::std::move(*initial));
}

void mata$ffi$cxxbridge1$206$give_segmentation(::mata::ffi::SegmentationOwner &owner, ::mata::ffi::Segmentation *segmentation) noexcept {
  void (*give_segmentation$)(::mata::ffi::SegmentationOwner &, ::rust::Box<::mata::ffi::Segmentation>) = ::mata::ffi::give;
  give_segmentation$(owner, ::rust::Box<::mata::ffi::Segmentation>::from_raw(segmentation));
}
::std::size_t mata$ffi$cxxbridge1$206$NoodleWalk$operator$sizeof() noexcept;
::std::size_t mata$ffi$cxxbridge1$206$NoodleWalk$operator$alignof() noexcept;

void mata$ffi$cxxbridge1$206$noodles(::mata::ffi::Automaton const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions *options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_noodles(::mata::ffi::IntervalNfa const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions *options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$counted_noodles(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *delimiters, ::mata::ffi::NoodleOptions *options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_counted_noodles(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *delimiters, ::mata::ffi::NoodleOptions *options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_counted_noodles(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList *delimiters, ::mata::ffi::NoodleOptions *options, ::mata::ffi::IntervalNftStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$NoodleWalk$next(::mata::ffi::NoodleWalk &self, ::mata::ffi::StepBlock &noodle, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$segment_parts(::mata::ffi::AutomatonList *segments, bool keeps_empty, ::mata::ffi::AutomatonStore &store, ::mata::ffi::SegmentPartObserver const &observer, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$merge_noodles(::mata::ffi::AutomatonList *automata, ::mata::ffi::StateList *initials, ::mata::ffi::CountLists *counts, ::mata::ffi::SizeList *num_segments, ::mata::ffi::SizeBuffer &kept, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_merge_noodles(::mata::ffi::IntervalNfaList *automata, ::mata::ffi::StateList *initials, ::mata::ffi::CountLists *counts, ::mata::ffi::SizeList *num_segments, ::mata::ffi::SizeBuffer &kept, ::mata::ffi::Status *return$) noexcept;
::std::size_t mata$ffi$cxxbridge1$206$Segmentation$operator$sizeof() noexcept;
::std::size_t mata$ffi$cxxbridge1$206$Segmentation$operator$alignof() noexcept;

void mata$ffi$cxxbridge1$206$find_segments(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *delimiters, ::mata::ffi::SegmentationOwner &owner, ::mata::ffi::Status *return$) noexcept;

::std::size_t mata$ffi$cxxbridge1$206$Segmentation$num_segments(::mata::ffi::Segmentation const &self) noexcept;

void mata$ffi$cxxbridge1$206$Segmentation$cut(::mata::ffi::Segmentation const &self, ::std::size_t index, ::mata::ffi::TransitionBlock *return$) noexcept;

void mata$ffi$cxxbridge1$206$Segmentation$cuts_from(::mata::ffi::Segmentation const &self, ::mata::ffi::State *state, ::mata::ffi::TransitionBlock *return$) noexcept;

::std::uint32_t const *mata$ffi$cxxbridge1$206$Segmentation$delimiter_counts(::mata::ffi::Segmentation const &self, ::mata::ffi::State *state) noexcept;

void mata$ffi$cxxbridge1$206$Segmentation$segment(::mata::ffi::Segmentation const &self, ::mata::ffi::Automaton const &automaton, ::std::size_t index, ::mata::ffi::Automaton &segment, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$left_side_product(::mata::ffi::AutomatonList *left, ::mata::ffi::Automaton const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_left_side_product(::mata::ffi::IntervalNfaList *left, ::mata::ffi::IntervalNfa const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$equation_product(::mata::ffi::AutomatonList *left, ::mata::ffi::AutomatonList *right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_equation_product(::mata::ffi::IntervalNfaList *left, ::mata::ffi::IntervalNfaList *right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$transducer_product(::mata::ffi::Nft const &nft, ::mata::ffi::AutomatonList *inputs, ::mata::ffi::AutomatonList *outputs, ::mata::ffi::TransducerProductOptions *options, ::mata::ffi::Automaton &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_transducer_product(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNfaList *inputs, ::mata::ffi::IntervalNfaList *outputs, ::mata::ffi::TransducerProductOptions *options, ::mata::ffi::IntervalNft &product, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$transducer_segment(::mata::ffi::Automaton const &product, ::mata::ffi::State *initial, ::mata::ffi::Nft &transducer, ::mata::ffi::Automaton &input, ::mata::ffi::Automaton &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_transducer_segment(::mata::ffi::IntervalNft const &product, ::mata::ffi::State *initial, ::mata::ffi::IntervalNft &transducer, ::mata::ffi::IntervalNfa &input, ::mata::ffi::IntervalNfa &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$minimal_if_smaller(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &minimal, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$reads_in_one_state(::mata::ffi::IntervalNft const &nft, bool &reads_in_one_state, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

::std::size_t NoodleWalk::layout::size() noexcept {
  return mata$ffi$cxxbridge1$206$NoodleWalk$operator$sizeof();
}

::std::size_t NoodleWalk::layout::align() noexcept {
  return mata$ffi$cxxbridge1$206$NoodleWalk$operator$alignof();
}

// Starts a walk over the noodles of a segment automaton with one delimiter, and stores its number of segments.
::mata::ffi::Status noodles(::mata::ffi::Automaton const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::NoodleOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$noodles(automaton, delimiter, &options$.value, store, owner, num_segments, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status noodles(::mata::ffi::IntervalNfa const &automaton, ::std::uint32_t delimiter, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::NoodleOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_noodles(automaton, delimiter, &options$.value, store, owner, num_segments, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for the sorted `delimiters`. Here, segments that accept only the empty word are left out, and the
// delimiters before the others are counted.
::mata::ffi::Status counted_noodles(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::AutomatonStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> delimiters$(::std::move(delimiters));
  ::rust::ManuallyDrop<::mata::ffi::NoodleOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$counted_noodles(automaton, &delimiters$.value, &options$.value, store, owner, num_segments, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status counted_noodles(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNfaStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> delimiters$(::std::move(delimiters));
  ::rust::ManuallyDrop<::mata::ffi::NoodleOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_counted_noodles(automaton, &delimiters$.value, &options$.value, store, owner, num_segments, &return$.value);
  return ::std::move(return$.value);
}

// The states of a segment keep their levels.
::mata::ffi::Status counted_noodles(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList delimiters, ::mata::ffi::NoodleOptions options, ::mata::ffi::IntervalNftStore &store, ::mata::ffi::NoodleWalkOwner &owner, ::std::size_t &num_segments) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> delimiters$(::std::move(delimiters));
  ::rust::ManuallyDrop<::mata::ffi::NoodleOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_counted_noodles(nft, &delimiters$.value, &options$.value, store, owner, num_segments, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status NoodleWalk::next(::mata::ffi::StepBlock &noodle, bool &is_found) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$NoodleWalk$next(*this, noodle, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Finds the parts of `segments` between all their ends, of which noodles consist. Those without a word are left
// out unless `keeps_empty` is set.
::mata::ffi::Status segment_parts(::mata::ffi::AutomatonList segments, bool keeps_empty, ::mata::ffi::AutomatonStore &store, ::mata::ffi::SegmentPartObserver const &observer) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> segments$(::std::move(segments));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$segment_parts(&segments$.value, keeps_empty, store, observer, &return$.value);
  return ::std::move(return$.value);
}

// Leaves out noodles of which another noodle accepts all words, and stores the numbers of the others.
//
// The segments of all noodles follow each other, and each noodle has as many as `num_segments` says. A segment
// has an automaton, the state where it starts, and the numbers of the delimiters before it.
::mata::ffi::Status merge_noodles(::mata::ffi::AutomatonList automata, ::mata::ffi::StateList initials, ::mata::ffi::CountLists counts, ::mata::ffi::SizeList num_segments, ::mata::ffi::SizeBuffer &kept) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> automata$(::std::move(automata));
  ::rust::ManuallyDrop<::mata::ffi::StateList> initials$(::std::move(initials));
  ::rust::ManuallyDrop<::mata::ffi::CountLists> counts$(::std::move(counts));
  ::rust::ManuallyDrop<::mata::ffi::SizeList> num_segments$(::std::move(num_segments));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$merge_noodles(&automata$.value, &initials$.value, &counts$.value, &num_segments$.value, kept, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status merge_noodles(::mata::ffi::IntervalNfaList automata, ::mata::ffi::StateList initials, ::mata::ffi::CountLists counts, ::mata::ffi::SizeList num_segments, ::mata::ffi::SizeBuffer &kept) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> automata$(::std::move(automata));
  ::rust::ManuallyDrop<::mata::ffi::StateList> initials$(::std::move(initials));
  ::rust::ManuallyDrop<::mata::ffi::CountLists> counts$(::std::move(counts));
  ::rust::ManuallyDrop<::mata::ffi::SizeList> num_segments$(::std::move(num_segments));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_merge_noodles(&automata$.value, &initials$.value, &counts$.value, &num_segments$.value, kept, &return$.value);
  return ::std::move(return$.value);
}

::std::size_t Segmentation::layout::size() noexcept {
  return mata$ffi$cxxbridge1$206$Segmentation$operator$sizeof();
}

::std::size_t Segmentation::layout::align() noexcept {
  return mata$ffi$cxxbridge1$206$Segmentation$operator$alignof();
}

// Finds the segments of an automaton between transitions under the sorted `delimiters`.
::mata::ffi::Status find_segments(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList delimiters, ::mata::ffi::SegmentationOwner &owner) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> delimiters$(::std::move(delimiters));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$find_segments(automaton, &delimiters$.value, owner, &return$.value);
  return ::std::move(return$.value);
}

::std::size_t Segmentation::num_segments() const noexcept {
  return mata$ffi$cxxbridge1$206$Segmentation$num_segments(*this);
}

::mata::ffi::TransitionBlock Segmentation::cut(::std::size_t index) const noexcept {
  ::rust::MaybeUninit<::mata::ffi::TransitionBlock> return$;
  mata$ffi$cxxbridge1$206$Segmentation$cut(*this, index, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::TransitionBlock Segmentation::cuts_from(::mata::ffi::State state) const noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::MaybeUninit<::mata::ffi::TransitionBlock> return$;
  mata$ffi$cxxbridge1$206$Segmentation$cuts_from(*this, &state$.value, &return$.value);
  return ::std::move(return$.value);
}

::std::uint32_t const *Segmentation::delimiter_counts(::mata::ffi::State state) const noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  return mata$ffi$cxxbridge1$206$Segmentation$delimiter_counts(*this, &state$.value);
}

::mata::ffi::Status Segmentation::segment(::mata::ffi::Automaton const &automaton, ::std::size_t index, ::mata::ffi::Automaton &segment) const noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Segmentation$segment(*this, automaton, index, segment, &return$.value);
  return ::std::move(return$.value);
}

// Stores the segment automaton for the words that a concatenation of the `left` automata and the one on the
// `right` accept, and whether there are any. The delimiter is `EPSILON`.
::mata::ffi::Status left_side_product(::mata::ffi::AutomatonList left, ::mata::ffi::Automaton const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> left$(::std::move(left));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$left_side_product(&left$.value, right, reduction, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status left_side_product(::mata::ffi::IntervalNfaList left, ::mata::ffi::IntervalNfa const &right, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> left$(::std::move(left));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_left_side_product(&left$.value, right, reduction, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores the segment automaton for the words that a concatenation of the `left` automata and one of the `right`
// automata accept, and whether there are any.
//
// The delimiter of the left side is `EPSILON`, and the one of the right side is the symbol before it. If
// `orders_delimiters` is set, adjacent delimiters stay only in the order that leaves the fewest noodles.
::mata::ffi::Status equation_product(::mata::ffi::AutomatonList left, ::mata::ffi::AutomatonList right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::Automaton &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> left$(::std::move(left));
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> right$(::std::move(right));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$equation_product(&left$.value, &right$.value, orders_delimiters, reduction, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status equation_product(::mata::ffi::IntervalNfaList left, ::mata::ffi::IntervalNfaList right, bool orders_delimiters, ::mata::ffi::ProductReduction reduction, ::mata::ffi::IntervalNfa &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> left$(::std::move(left));
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> right$(::std::move(right));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_equation_product(&left$.value, &right$.value, orders_delimiters, reduction, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores the segment automaton for `nft` between a concatenation of the `inputs` and one of the `outputs`, and
// whether it relates any words of them.
//
// The call fails if the transducer does not have two levels or if it has jumps.
::mata::ffi::Status transducer_product(::mata::ffi::Nft const &nft, ::mata::ffi::AutomatonList inputs, ::mata::ffi::AutomatonList outputs, ::mata::ffi::TransducerProductOptions options, ::mata::ffi::Automaton &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> inputs$(::std::move(inputs));
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> outputs$(::std::move(outputs));
  ::rust::ManuallyDrop<::mata::ffi::TransducerProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$transducer_product(nft, &inputs$.value, &outputs$.value, &options$.value, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Here, the states of the product have levels, and its delimiters are jumps.
::mata::ffi::Status transducer_product(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNfaList inputs, ::mata::ffi::IntervalNfaList outputs, ::mata::ffi::TransducerProductOptions options, ::mata::ffi::IntervalNft &product, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> inputs$(::std::move(inputs));
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> outputs$(::std::move(outputs));
  ::rust::ManuallyDrop<::mata::ffi::TransducerProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_transducer_product(nft, &inputs$.value, &outputs$.value, &options$.value, product, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that a segment of a noodle of `transducer_product` stands for, and the words on its two
// tapes. The segment starts in the state `initial` of `product`.
::mata::ffi::Status transducer_segment(::mata::ffi::Automaton const &product, ::mata::ffi::State initial, ::mata::ffi::Nft &transducer, ::mata::ffi::Automaton &input, ::mata::ffi::Automaton &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> initial$(::std::move(initial));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$transducer_segment(product, &initial$.value, transducer, input, output, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status transducer_segment(::mata::ffi::IntervalNft const &product, ::mata::ffi::State initial, ::mata::ffi::IntervalNft &transducer, ::mata::ffi::IntervalNfa &input, ::mata::ffi::IntervalNfa &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> initial$(::std::move(initial));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_transducer_segment(product, &initial$.value, transducer, input, output, &return$.value);
  return ::std::move(return$.value);
}

// Stores a deterministic automaton for the same words if it is found soon and has fewer states, and whether it
// is.
::mata::ffi::Status minimal_if_smaller(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &minimal, bool &is_found) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$minimal_if_smaller(automaton, minimal, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the transducer has two levels and only one state, which is the initial and the final one, reads
// symbols from the input.
::mata::ffi::Status reads_in_one_state(::mata::ffi::IntervalNft const &nft, bool &reads_in_one_state) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$reads_in_one_state(nft, reads_in_one_state, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata

extern "C" {
::mata::ffi::NoodleWalk *cxxbridge1$box$mata$ffi$NoodleWalk$alloc() noexcept;
void cxxbridge1$box$mata$ffi$NoodleWalk$dealloc(::mata::ffi::NoodleWalk *) noexcept;
void cxxbridge1$box$mata$ffi$NoodleWalk$drop(::rust::Box<::mata::ffi::NoodleWalk> *ptr) noexcept;

::mata::ffi::Segmentation *cxxbridge1$box$mata$ffi$Segmentation$alloc() noexcept;
void cxxbridge1$box$mata$ffi$Segmentation$dealloc(::mata::ffi::Segmentation *) noexcept;
void cxxbridge1$box$mata$ffi$Segmentation$drop(::rust::Box<::mata::ffi::Segmentation> *ptr) noexcept;
} // extern "C"

namespace rust {
inline namespace cxxbridge1 {
template <>
::mata::ffi::NoodleWalk *Box<::mata::ffi::NoodleWalk>::allocation::alloc() noexcept {
  return cxxbridge1$box$mata$ffi$NoodleWalk$alloc();
}
template <>
void Box<::mata::ffi::NoodleWalk>::allocation::dealloc(::mata::ffi::NoodleWalk *ptr) noexcept {
  cxxbridge1$box$mata$ffi$NoodleWalk$dealloc(ptr);
}
template <>
void Box<::mata::ffi::NoodleWalk>::drop() noexcept {
  cxxbridge1$box$mata$ffi$NoodleWalk$drop(this);
}
template <>
::mata::ffi::Segmentation *Box<::mata::ffi::Segmentation>::allocation::alloc() noexcept {
  return cxxbridge1$box$mata$ffi$Segmentation$alloc();
}
template <>
void Box<::mata::ffi::Segmentation>::allocation::dealloc(::mata::ffi::Segmentation *ptr) noexcept {
  cxxbridge1$box$mata$ffi$Segmentation$dealloc(ptr);
}
template <>
void Box<::mata::ffi::Segmentation>::drop() noexcept {
  cxxbridge1$box$mata$ffi$Segmentation$drop(this);
}
} // namespace cxxbridge1
} // namespace rust
#pragma GCC diagnostic pop
