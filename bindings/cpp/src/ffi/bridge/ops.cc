// Made from bindings/cpp/mata-cpp/src/ops.rs by the test `bridges` of that crate. Do not edit.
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
} // namespace cxxbridge1
} // namespace rust

namespace mata {
  namespace ffi {
    using DifferenceObserver = ::mata::ffi::DifferenceObserver;
  }
}

static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `unite`, `interval_unite`, `nft_unite` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `order_adjacent_markers`, `interval_order_adjacent_markers` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$DifferenceObserver$call(::mata::ffi::DifferenceObserver const &self, ::mata::ffi::StateList *included, ::mata::ffi::StateList *excluded, ::mata::ffi::State *state, ::mata::ffi::Automaton const &difference) noexcept {
  bool (::mata::ffi::DifferenceObserver::*call$)(::mata::ffi::StateList, ::mata::ffi::StateList, ::mata::ffi::State, ::mata::ffi::Automaton const &) const = &::mata::ffi::DifferenceObserver::call;
  return (self.*call$)(::std::move(*included), ::std::move(*excluded), ::std::move(*state), difference);
}

void mata$ffi$cxxbridge1$206$unite(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_unite(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_unite(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_unite(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$concatenate(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_concatenate(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_concatenate(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_concatenate(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$concatenate_over(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_concatenate_over(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_concatenate_over(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_concatenate_over(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$concatenate_and_remove_epsilon(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_concatenate_and_remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_concatenate_and_remove_epsilon(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_concatenate_and_remove_epsilon(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$power(::mata::ffi::Automaton &automaton, ::std::uint32_t exponent, ::mata::ffi::Automaton &power, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_power(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t exponent, ::mata::ffi::IntervalNfa &power, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_power(::mata::ffi::Nft &nft, ::std::uint32_t exponent, ::mata::ffi::Nft &power, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_power(::mata::ffi::IntervalNft &nft, ::std::uint32_t exponent, ::mata::ffi::IntervalNft &power, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$revert(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &reverted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$left_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &prefixes, ::std::uint32_t first_epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$right_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &suffixes, ::std::uint32_t first_epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$order_adjacent_markers(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *markers, ::mata::ffi::Automaton &ordered, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_order_adjacent_markers(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *markers, ::mata::ffi::IntervalNfa &ordered, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$build_difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::DifferenceObserver const &observer, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$build_difference_until_final(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Makes `automaton` accept the words of `other` too, and leaves `other` empty.
::mata::ffi::Status unite(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$unite(automaton, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status unite(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_unite(automaton, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status unite(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_unite(nft, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status unite(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_unite(nft, other, &return$.value);
  return ::std::move(return$.value);
}

// Makes `automaton` accept its words followed by words of `other`, and leaves `other` empty.
::mata::ffi::Status concatenate(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$concatenate(automaton, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_concatenate(automaton, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_concatenate(nft, other, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_concatenate(nft, other, &return$.value);
  return ::std::move(return$.value);
}

// Connects the final states of `automaton` with the initial states of `other` by transitions or paths under
// `epsilon`, and leaves `other` empty.
::mata::ffi::Status concatenate_over(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$concatenate_over(automaton, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_over(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_concatenate_over(automaton, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_over(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_concatenate_over(nft, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_over(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_concatenate_over(nft, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Does the same as `concatenate`, and removes the transitions under `epsilon`, which read nothing, and the states
// at the end that are left without transitions. A transducer keeps these states.
::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$concatenate_and_remove_epsilon(automaton, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_concatenate_and_remove_epsilon(automaton, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_concatenate_and_remove_epsilon(nft, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_concatenate_and_remove_epsilon(nft, other, epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton of the words that consist of `exponent` words of `automaton`, which is left empty.
::mata::ffi::Status power(::mata::ffi::Automaton &automaton, ::std::uint32_t exponent, ::mata::ffi::Automaton &power) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$power(automaton, exponent, power, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status power(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t exponent, ::mata::ffi::IntervalNfa &power) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_power(automaton, exponent, power, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status power(::mata::ffi::Nft &nft, ::std::uint32_t exponent, ::mata::ffi::Nft &power) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_power(nft, exponent, power, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status power(::mata::ffi::IntervalNft &nft, ::std::uint32_t exponent, ::mata::ffi::IntervalNft &power) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_power(nft, exponent, power, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that accepts the words of `automaton` read backwards.
::mata::ffi::Status revert(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &reverted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$revert(automaton, reverted, &return$.value);
  return ::std::move(return$.value);
}

// Removes the words of `prefixes` from the front of the words of `automaton`.
//
// The symbols from `first_epsilon` on read nothing.
::mata::ffi::Status left_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &prefixes, ::std::uint32_t first_epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$left_quotient(automaton, prefixes, first_epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Removes the words of `suffixes` from the end of the words of `automaton`.
//
// The symbols from `first_epsilon` on read nothing.
::mata::ffi::Status right_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &suffixes, ::std::uint32_t first_epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$right_quotient(automaton, suffixes, first_epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton of the words of `automaton` in which adjacent markers are in the order of `markers`.
::mata::ffi::Status order_adjacent_markers(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList markers, ::mata::ffi::Automaton &ordered) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> markers$(::std::move(markers));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$order_adjacent_markers(automaton, &markers$.value, ordered, &return$.value);
  return ::std::move(return$.value);
}

// Does the same over intervals.
::mata::ffi::Status order_adjacent_markers(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList markers, ::mata::ffi::IntervalNfa &ordered) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> markers$(::std::move(markers));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_order_adjacent_markers(automaton, &markers$.value, ordered, &return$.value);
  return ::std::move(return$.value);
}

// Stores an automaton for the words that `included` accepts and `excluded` rejects.
::mata::ffi::Status difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$difference(included, excluded, result, &return$.value);
  return ::std::move(return$.value);
}

// Builds the difference in `result`, which is empty, until `observer` says to stop.
::mata::ffi::Status build_difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::DifferenceObserver const &observer, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$build_difference(included, excluded, observer, result, &return$.value);
  return ::std::move(return$.value);
}

// Builds the difference in `result`, which is empty, until it accepts a word.
::mata::ffi::Status build_difference_until_final(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$build_difference_until_final(included, excluded, result, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
