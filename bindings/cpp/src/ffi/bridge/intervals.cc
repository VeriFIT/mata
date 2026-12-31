// Made from bindings/cpp/mata-cpp/src/intervals.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include <cstddef>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __GNUC__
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

static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `partition`, `nft_partition`, `nft_partition_numbers` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalNfaList>::value,
    "type mata::ffi::IntervalNfaList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `partition` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalNftList>::value,
    "type mata::ffi::IntervalNftList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_partition` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LevelList>::value,
    "type mata::ffi::LevelList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_used_symbols` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `to_intervals`, `nft_to_intervals`, `to_symbols` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `partition_to_nfa`, `partition_from_nfa`, `nft_partition_numbers` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$to_intervals(::mata::ffi::Automaton const &automaton, ::mata::ffi::IntervalNfa &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_to_intervals(::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$to_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_to_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$used_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_used_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList *level, ::mata::ffi::IntervalBuffer &symbols, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$partition(::mata::ffi::IntervalNfaList *automata, ::mata::ffi::IntervalList *intervals, ::mata::ffi::Word &starts, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$partition_to_nfa(::mata::ffi::SymbolList *starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$partition_from_nfa(::mata::ffi::SymbolList *starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::IntervalNfa &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition(::mata::ffi::IntervalNftList *nfts, ::mata::ffi::IntervalList *intervals, bool has_single_jumps, ::mata::ffi::Word &starts, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition_numbers(::mata::ffi::SymbolList *starts, ::mata::ffi::IntervalList *intervals, ::mata::ffi::Word &numbers, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition_to_nft(::mata::ffi::SymbolList *starts, ::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition_from_nft(::mata::ffi::SymbolList *starts, ::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition_to_nfa(::mata::ffi::SymbolList *starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_partition_expand(::mata::ffi::SymbolList *starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores the automaton with intervals in place of symbols in a row that have the same targets.
::mata::ffi::Status to_intervals(::mata::ffi::Automaton const &automaton, ::mata::ffi::IntervalNfa &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$to_intervals(automaton, result, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for a transducer.
::mata::ffi::Status nft_to_intervals(::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_to_intervals(nft, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton with a transition under every symbol of each interval.
::mata::ffi::Status to_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$to_symbols(automaton, result, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for a transducer.
::mata::ffi::Status nft_to_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_to_symbols(nft, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the symbols of all transitions as sorted intervals with a gap between any two of them.
::mata::ffi::Status used_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$used_symbols(automaton, symbols, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for a transducer, or only for the states on the level in `level` if there is one. `DONT_CARE` is
// always an interval of its own.
::mata::ffi::Status nft_used_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList level, ::mata::ffi::IntervalBuffer &symbols) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> level$(::std::move(level));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_used_symbols(nft, &level$.value, symbols, &return$.value);
  return ::std::move(return$.value);
}

// Stores the first symbols of the classes of the partition for the intervals of all automata and for `intervals`.
::mata::ffi::Status partition(::mata::ffi::IntervalNfaList automata, ::mata::ffi::IntervalList intervals, ::mata::ffi::Word &starts) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNfaList> automata$(::std::move(automata));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> intervals$(::std::move(intervals));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$partition(&automata$.value, &intervals$.value, starts, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
::mata::ffi::Status partition_to_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$partition_to_nfa(&starts$.value, automaton, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that reads the symbols of a class where `nfa` reads the number of the class.
::mata::ffi::Status partition_from_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::IntervalNfa &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$partition_from_nfa(&starts$.value, nfa, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the first symbols of the classes of the partition for the intervals of all transducers and for
// `intervals`. With `has_single_jumps`, every symbol of a jump is a class of its own.
::mata::ffi::Status nft_partition(::mata::ffi::IntervalNftList nfts, ::mata::ffi::IntervalList intervals, bool has_single_jumps, ::mata::ffi::Word &starts) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalNftList> nfts$(::std::move(nfts));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> intervals$(::std::move(intervals));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition(&nfts$.value, &intervals$.value, has_single_jumps, starts, &return$.value);
  return ::std::move(return$.value);
}

// Stores the numbers of all classes with a symbol of one of `intervals`, sorted.
::mata::ffi::Status nft_partition_numbers(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalList intervals, ::mata::ffi::Word &numbers) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> intervals$(::std::move(intervals));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition_numbers(&starts$.value, &intervals$.value, numbers, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that reads the number of a class where `nft` reads the symbols of the class.
::mata::ffi::Status nft_partition_to_nft(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition_to_nft(&starts$.value, nft, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that reads the symbols of a class where `nft` reads the number of the class.
::mata::ffi::Status nft_partition_from_nft(::mata::ffi::SymbolList starts, ::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition_from_nft(&starts$.value, nft, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
::mata::ffi::Status nft_partition_to_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition_to_nfa(&starts$.value, automaton, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton with a transition under every symbol of a class where `nfa` reads the number of the class.
::mata::ffi::Status nft_partition_expand(::mata::ffi::SymbolList starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> starts$(::std::move(starts));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_partition_expand(&starts$.value, nfa, result, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
