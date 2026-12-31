// Made from bindings/cpp/mata-cpp/src/inclusion.rs by the test `bridges` of that crate. Do not edit.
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
    enum class InclusionAlgorithm : ::std::uint8_t;
    using Counterexample = ::mata::ffi::Counterexample;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$InclusionAlgorithm
#define CXXBRIDGE1_ENUM_mata$ffi$InclusionAlgorithm
// How to decide the inclusion of languages.
enum class InclusionAlgorithm : ::std::uint8_t {
  // By antichains of pairs of a state and a set of states.
  Antichains = 0,
  // By bisimulation up to congruence.
  Congruence = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$InclusionAlgorithm
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_is_universal` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::nft::JumpMode>::value,
    "type mata::nft::JumpMode should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_is_included`, `nft_are_equivalent` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `is_included`, `interval_is_included`, `nft_is_included` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign`, `nft_is_included`, `nft_are_equivalent` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$Counterexample$is_wanted(::mata::ffi::Counterexample const &self) noexcept {
  bool (::mata::ffi::Counterexample::*is_wanted$)() const = &::mata::ffi::Counterexample::is_wanted;
  return (self.*is_wanted$)();
}

void mata$ffi$cxxbridge1$206$Counterexample$assign(::mata::ffi::Counterexample &self, ::mata::ffi::SymbolList *word, ::mata::ffi::StateList *path) noexcept {
  void (::mata::ffi::Counterexample::*assign$)(::mata::ffi::SymbolList, ::mata::ffi::StateList) = &::mata::ffi::Counterexample::assign;
  (self.*assign$)(::std::move(*word), ::std::move(*path));
}

void mata$ffi$cxxbridge1$206$is_included(::mata::ffi::Automaton const &smaller, ::mata::ffi::Automaton const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_included(::mata::ffi::IntervalNfa const &smaller, ::mata::ffi::IntervalNfa const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_included(::mata::ffi::Nft const &smaller, ::mata::ffi::Nft const &bigger, ::mata::nft::JumpMode *mode, ::mata::ffi::SymbolList *letters, bool &is_included, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$are_equivalent(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_are_equivalent(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_are_equivalent(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::nft::JumpMode *mode, ::mata::ffi::SymbolList *letters, bool &are_equivalent, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$are_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, bool &are_disjoint, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_universal(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_universal(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList *symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_universal(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores whether every word that `smaller` accepts is accepted by `bigger`. The counterexample is an accepting run
// of `smaller` over a word that `bigger` rejects.
::mata::ffi::Status is_included(::mata::ffi::Automaton const &smaller, ::mata::ffi::Automaton const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_included(smaller, bigger, algorithm, is_included, counterexample, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_included(::mata::ffi::IntervalNfa const &smaller, ::mata::ffi::IntervalNfa const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_included(smaller, bigger, algorithm, is_included, counterexample, &return$.value);
  return ::std::move(return$.value);
}

// A transition under `DONT_CARE` reads each of the sorted `letters`. If `DONT_CARE` is the only one of them, it
// is a symbol like others. Inside a jump, the path of the counterexample has the largest number.
::mata::ffi::Status is_included(::mata::ffi::Nft const &smaller, ::mata::ffi::Nft const &bigger, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList letters, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::ManuallyDrop<::mata::nft::JumpMode> mode$(::std::move(mode));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> letters$(::std::move(letters));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_included(smaller, bigger, &mode$.value, &letters$.value, is_included, counterexample, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the two automata accept the same words. The counterexample is an accepting run of one of them
// over a word that the other one rejects.
::mata::ffi::Status are_equivalent(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$are_equivalent(first, second, algorithm, are_equivalent, counterexample, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status are_equivalent(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_are_equivalent(first, second, algorithm, are_equivalent, counterexample, &return$.value);
  return ::std::move(return$.value);
}

// The `letters` are those of `is_included`.
::mata::ffi::Status are_equivalent(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList letters, bool &are_equivalent) noexcept {
  ::rust::ManuallyDrop<::mata::nft::JumpMode> mode$(::std::move(mode));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> letters$(::std::move(letters));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_are_equivalent(first, second, &mode$.value, &letters$.value, are_equivalent, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether no word is accepted by both automata, which read every symbol together. The counterexample is a
// shortest accepting run of `first` over such a word.
::mata::ffi::Status are_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, bool &are_disjoint, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$are_disjoint(first, second, are_disjoint, counterexample, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the automaton accepts every word over the sorted `symbols`. The counterexample is a word that is
// rejected, without a path.
::mata::ffi::Status is_universal(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_universal(automaton, &symbols$.value, is_universal, counterexample, &return$.value);
  return ::std::move(return$.value);
}

// The symbols have no order.
::mata::ffi::Status is_universal(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_universal(automaton, &symbols$.value, is_universal, counterexample, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_universal(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_universal(nft, &symbols$.value, is_universal, counterexample, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
