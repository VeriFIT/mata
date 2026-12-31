// Made from bindings/cpp/mata-cpp/src/product.rs by the test `bridges` of that crate. Do not edit.
#include "../results.hh"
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
    struct ProductOptions;
    using PairCondition = ::mata::ffi::PairCondition;
    using ProductPairs = ::mata::ffi::ProductPairs;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions
// What a product of two transducers pairs.
struct ProductOptions final {
  // How jumps are read.
  ::mata::nft::JumpMode mode;
  // Whether `DONT_CARE` matches `EPSILON`. Otherwise, one transducer can also stay where it is while the other one
  // takes a transition under `EPSILON`.
  bool dont_care_matches_epsilon CXX_DEFAULT_VALUE(false);
  // The first state of the first transducer that is not paired with states of the second one from
  // `second_auxiliary` on.
  ::mata::ffi::State first_auxiliary;
  // The same for the second transducer.
  ::mata::ffi::State second_auxiliary;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatableOrArray<::mata::nft::JumpMode>::value,
    "type mata::nft::JumpMode should be trivially move constructible and trivially destructible in C++ to be used as a field of `ProductOptions` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as a field of `ProductOptions` or argument of `call`, `push` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `product`, `interval_product`, `intersection` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_apply_long_word` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$PairCondition$call(::mata::ffi::PairCondition const &self, ::mata::ffi::State *first, ::mata::ffi::State *second) noexcept {
  bool (::mata::ffi::PairCondition::*call$)(::mata::ffi::State, ::mata::ffi::State) const = &::mata::ffi::PairCondition::call;
  return (self.*call$)(::std::move(*first), ::std::move(*second));
}

void mata$ffi$cxxbridge1$206$ProductPairs$push(::mata::ffi::ProductPairs &self, ::mata::ffi::State *first, ::mata::ffi::State *second) noexcept {
  void (::mata::ffi::ProductPairs::*push$)(::mata::ffi::State, ::mata::ffi::State) = &::mata::ffi::ProductPairs::push;
  (self.*push$)(::std::move(*first), ::std::move(*second));
}

void mata$ffi$cxxbridge1$206$product(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_product(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$intersection(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_intersection(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, bool &is_empty, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_disjoint(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, bool &is_empty, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$find_common_word(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_find_common_word(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_product(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions *options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_product(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions *options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_intersection(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::ProductOptions *options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_intersection(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::ProductOptions *options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_apply_long_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *word, ::std::uint32_t level, ::mata::ffi::Nft &result, bool &is_made, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores a product, whose state is final if `is_final` holds for its pair of states.
::mata::ffi::Status product(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$product(first, second, is_final, first_epsilon, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status product(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_product(first, second, is_final, first_epsilon, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

// Stores a product whose final states are the pairs of final states, or an automaton without states if one of
// the two has no initial or no final state.
::mata::ffi::Status intersection(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$intersection(first, second, first_epsilon, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status intersection(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_intersection(first, second, first_epsilon, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether no word is accepted by both automata.
::mata::ffi::Status is_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, bool &is_empty) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_disjoint(first, second, first_epsilon, is_empty, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_disjoint(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, bool &is_empty) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_disjoint(first, second, first_epsilon, is_empty, &return$.value);
  return ::std::move(return$.value);
}

// Stores a word that both automata accept if there is any. It has the first symbol of the intervals, and none of
// those that move only one automaton.
::mata::ffi::Status find_common_word(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$find_common_word(first, second, first_epsilon, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status find_common_word(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_find_common_word(first, second, first_epsilon, word, &return$.value);
  return ::std::move(return$.value);
}

// Stores a product, whose state is final if `is_final` holds for its pair of states.
//
// The call fails if the numbers of levels differ.
::mata::ffi::Status nft_product(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_product(first, second, is_final, &options$.value, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_product(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_product(first, second, is_final, &options$.value, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

// Stores a product whose final states are the pairs of final states, or a transducer without states if one of
// the two has no initial or no final state.
//
// The call fails if the numbers of levels differ.
::mata::ffi::Status nft_intersection(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::ProductOptions options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_intersection(first, second, &options$.value, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_intersection(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::ProductOptions options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ProductOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_intersection(first, second, &options$.value, result, pairs, &return$.value);
  return ::std::move(return$.value);
}

// Stores a transducer with one tape for the words that a transducer with two tapes relates to the word on the
// tape `level`, and whether it was made.
//
// It is not made if a composition with an automaton for the word is the better way.
::mata::ffi::Status nft_apply_long_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList word, ::std::uint32_t level, ::mata::ffi::Nft &result, bool &is_made) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_apply_long_word(nft, &word$.value, level, result, is_made, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
