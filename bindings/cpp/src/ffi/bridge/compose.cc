// Made from bindings/cpp/mata-cpp/src/compose.rs by the test `bridges` of that crate. Do not edit.
#include "../results.hh"
#include "mata/nft/chain.hh"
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

namespace {
template <typename T>
struct IsRelocatableOrArray : IsRelocatable<T> {};
template <typename T, ::std::size_t N>
struct IsRelocatableOrArray<T[N]> : IsRelocatableOrArray<T> {};
} // namespace
} // namespace cxxbridge1
} // namespace rust

#if __cplusplus >= 201402L
#define CXX_DEFAULT_VALUE(value) = value
#else
#define CXX_DEFAULT_VALUE(value)
#endif

namespace mata {
  namespace ffi {
    enum class CompositionWay : ::std::uint8_t;
    struct SyncLevels;
    struct Composition;
    using LevelOwner = ::mata::ffi::LevelOwner;
    using CompositionSchedule = ::mata::ffi::CompositionSchedule;
  }
  namespace nft {
    using CompositionNormalization = ::mata::nft::CompositionNormalization;
    using ChainMinimization = ::mata::nft::ChainMinimization;
  }
}

namespace mata {
namespace nft {
static_assert(::std::is_enum<CompositionNormalization>::value, "expected enum");
static_assert(sizeof(CompositionNormalization) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::None) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::GeneratedOnly) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Full) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Auto) == 3, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Trim) == 4, "disagrees with the value in #[cxx::bridge]");
} // namespace nft

namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$CompositionWay
#define CXXBRIDGE1_ENUM_mata$ffi$CompositionWay
// Which composition is built.
enum class CompositionWay : ::std::uint8_t {
  // `OnLevel` for one common level, if the mode is `NoJump` or the relation is that of `General`. Otherwise
  // `General`, or `Identities` over intervals if it is possible.
  Auto = 0,
  // The one on one level of each transducer, where `DONT_CARE` does not match `EPSILON`.
  OnLevel = 1,
  // The one for any levels.
  General = 2,
  // The same, but there is no result if the levels break a rule or if both transducers have only one level.
  Direct = 3,
  // The same relation, as a product of copies of the two transducers that have all levels of both.
  Padded = 4,
  // The one of transducers over intervals with jumps that copy symbols in the mode `RepeatSymbol`, if it is
  // possible.
  Identities = 5,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$CompositionWay

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels
#define CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels
// The levels that two transducers of a composition read together.
struct SyncLevels final {
  // Levels of the left transducer, in a strictly increasing order.
  ::mata::ffi::LevelList left;
  // The levels of the right transducer that are read with those at the same places in `left`.
  ::mata::ffi::LevelList right;
  // Whether the result has them too.
  bool are_kept CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Composition
#define CXXBRIDGE1_STRUCT_mata$ffi$Composition
// How two transducers are composed.
struct Composition final {
  // The common levels.
  ::mata::ffi::SyncLevels levels;
  // How jumps are read.
  ::mata::nft::JumpMode jumps;
  // What happens to the result.
  ::mata::nft::CompositionNormalization normalization;
  // Which composition is built.
  ::mata::ffi::CompositionWay way;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Composition

static_assert(::std::is_enum<LevelOwner>::value, "expected enum");
static_assert(sizeof(LevelOwner) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Lhs) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Rhs) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Sync) == 2, "disagrees with the value in #[cxx::bridge]");
} // namespace ffi

namespace nft {
static_assert(::std::is_enum<ChainMinimization>::value, "expected enum");
static_assert(sizeof(ChainMinimization) == sizeof(::std::int32_t), "incorrect size");
static_assert(static_cast<::std::int32_t>(ChainMinimization::None) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::int32_t>(ChainMinimization::Auto) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::int32_t>(ChainMinimization::Always) == 2, "disagrees with the value in #[cxx::bridge]");
} // namespace nft
} // namespace mata

static_assert(
    ::rust::IsRelocatableOrArray<::mata::nft::JumpMode>::value,
    "type mata::nft::JumpMode should be trivially move constructible and trivially destructible in C++ to be used as a field of `Composition` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LevelList>::value,
    "type mata::ffi::LevelList should be trivially move constructible and trivially destructible in C++ to be used as a field of `SyncLevels` or argument of `nft_align_levels` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::NftList>::value,
    "type mata::ffi::NftList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_compose_chain`, `nft_is_chain_empty`, `nft_apply_chain` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `nft_check_composition`, `interval_nft_check_composition`, `nft_compose` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_apply_chain` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_check_composition`, `interval_nft_check_composition`, `nft_compose` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$push_position(::mata::ffi::CompositionSchedule &schedule, ::mata::ffi::LevelOwner owner, ::std::uint32_t left, ::std::uint32_t right) noexcept {
  void (*push_position$)(::mata::ffi::CompositionSchedule &, ::mata::ffi::LevelOwner, ::std::uint32_t, ::std::uint32_t) = ::mata::ffi::push_position;
  push_position$(schedule, owner, left, right);
}

void mata$ffi$cxxbridge1$206$nft_check_composition(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::SyncLevels *levels, ::mata::ffi::Text *operation, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_check_composition(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::SyncLevels *levels, ::mata::ffi::Text *operation, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_compose(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::Composition *composition, ::mata::ffi::Text *operation, ::mata::ffi::Nft &result, bool &is_composed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_compose(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::Composition *composition, ::mata::ffi::Text *operation, ::mata::ffi::IntervalNft &result, bool &is_composed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_align_levels(::std::size_t num_left, ::std::size_t num_right, ::mata::ffi::LevelList *left_levels, ::mata::ffi::LevelList *right_levels, ::mata::ffi::CompositionSchedule &schedule, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_compose_chain(::mata::ffi::NftList *transducers, ::mata::nft::ChainMinimization minimization, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_chain_empty(::mata::ffi::NftList *transducers, bool &is_empty, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_apply_chain(::mata::ffi::NftList *transducers, ::mata::ffi::SymbolList *word, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Fails unless two transducers can be composed on the given levels.
::mata::ffi::Status nft_check_composition(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::SyncLevels levels, ::mata::ffi::Text operation) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SyncLevels> levels$(::std::move(levels));
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_check_composition(left, right, &levels$.value, &operation$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_check_composition(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::SyncLevels levels, ::mata::ffi::Text operation) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SyncLevels> levels$(::std::move(levels));
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_check_composition(left, right, &levels$.value, &operation$.value, &return$.value);
  return ::std::move(return$.value);
}

// Composes two transducers and stores whether there is a result, which only `Direct` and `Identities` can lack.
//
// The call fails if they cannot be composed on the given levels. `OnLevel`, and `Auto` on one level of each, also
// fail if they have jumps in a mode without them.
::mata::ffi::Status nft_compose(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::Composition composition, ::mata::ffi::Text operation, ::mata::ffi::Nft &result, bool &is_composed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Composition> composition$(::std::move(composition));
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_compose(left, right, &composition$.value, &operation$.value, result, is_composed, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_compose(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::Composition composition, ::mata::ffi::Text operation, ::mata::ffi::IntervalNft &result, bool &is_composed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Composition> composition$(::std::move(composition));
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_compose(left, right, &composition$.value, &operation$.value, result, is_composed, &return$.value);
  return ::std::move(return$.value);
}

// Adds the steps of a round of a composition of transducers with `num_left` and `num_right` levels, which read
// `left_levels` and `right_levels` together.
//
// The call fails unless both lists are strictly increasing, equally long and not empty and the transducers have
// these levels.
::mata::ffi::Status nft_align_levels(::std::size_t num_left, ::std::size_t num_right, ::mata::ffi::LevelList left_levels, ::mata::ffi::LevelList right_levels, ::mata::ffi::CompositionSchedule &schedule) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> left_levels$(::std::move(left_levels));
  ::rust::ManuallyDrop<::mata::ffi::LevelList> right_levels$(::std::move(right_levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_align_levels(num_left, num_right, &left_levels$.value, &right_levels$.value, schedule, &return$.value);
  return ::std::move(return$.value);
}

// Stores the composition of transducers with two tapes, where each one reads what the one before it writes.
//
// Every state of the result is on an accepting run. The call fails if there is no transducer, or if one of them
// does not have two levels, has a transition under `DONT_CARE` or fails `nft_check_levels`.
::mata::ffi::Status nft_compose_chain(::mata::ffi::NftList transducers, ::mata::nft::ChainMinimization minimization, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::NftList> transducers$(::std::move(transducers));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_compose_chain(&transducers$.value, minimization, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the composition of the transducers relates no words. The call fails like `nft_compose_chain`.
::mata::ffi::Status nft_is_chain_empty(::mata::ffi::NftList transducers, bool &is_empty) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::NftList> transducers$(::std::move(transducers));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_chain_empty(&transducers$.value, is_empty, &return$.value);
  return ::std::move(return$.value);
}

// Stores a transducer with one tape for the words to which the composition of the transducers relates `word`.
//
// `EPSILON` in the word stands for no letter. The call fails like `nft_compose_chain` and if the word has a
// `DONT_CARE`.
::mata::ffi::Status nft_apply_chain(::mata::ffi::NftList transducers, ::mata::ffi::SymbolList word, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::NftList> transducers$(::std::move(transducers));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_apply_chain(&transducers$.value, &word$.value, result, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
