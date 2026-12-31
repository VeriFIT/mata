// Made from bindings/cpp/mata-cpp/src/determinize.rs by the test `bridges` of that crate. Do not edit.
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

#if __cplusplus >= 201402L
#define CXX_DEFAULT_VALUE(value) = value
#else
#define CXX_DEFAULT_VALUE(value)
#endif

namespace mata {
  namespace ffi {
    enum class SubsetConstruction : ::std::uint8_t;
    struct Determinization;
    enum class Complementation : ::std::uint8_t;
    using DfaObserver = ::mata::ffi::DfaObserver;
    using IntervalDfaObserver = ::mata::ffi::IntervalDfaObserver;
    using Macrostates = ::mata::ffi::Macrostates;
  }
  namespace nfa {
    namespace algorithms {
      using DeterminizationReduction = ::mata::nfa::algorithms::DeterminizationReduction;
    }
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$SubsetConstruction
#define CXXBRIDGE1_ENUM_mata$ffi$SubsetConstruction
// The algorithms for the subset construction.
enum class SubsetConstruction : ::std::uint8_t {
  // The one with the table of the posts of blocks of states.
  FourRussians = 0,
  // The one that walks the posts of all states of a macrostate.
  Classical = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$SubsetConstruction
} // namespace ffi

namespace nfa {
namespace algorithms {
static_assert(::std::is_enum<DeterminizationReduction>::value, "expected enum");
static_assert(sizeof(DeterminizationReduction) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(DeterminizationReduction::None) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(DeterminizationReduction::Bisimulation) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(DeterminizationReduction::Simulation) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(DeterminizationReduction::Adaptive) == 3, "disagrees with the value in #[cxx::bridge]");
} // namespace algorithms
} // namespace nfa

namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Determinization
#define CXXBRIDGE1_STRUCT_mata$ffi$Determinization
// How to determinize an automaton.
struct Determinization final {
  // The algorithm.
  ::mata::ffi::SubsetConstruction construction;
  // What is done first.
  ::mata::nfa::algorithms::DeterminizationReduction reduction;
  // The number of states of a block, or 0 if the algorithm chooses it.
  ::std::uint32_t block_size CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Determinization

#ifndef CXXBRIDGE1_ENUM_mata$ffi$Complementation
#define CXXBRIDGE1_ENUM_mata$ffi$Complementation
// The algorithms for the complement of a language.
enum class Complementation : ::std::uint8_t {
  // Exchanges the final states of a DFA for the others.
  Classical = 0,
  // Does the same with the minimal DFA by the algorithm of Brzozowski.
  Brzozowski = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$Complementation
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_determinize`, `interval_determinize_while`, `interval_complement` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call`, `push` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `determinize`, `interval_determinize`, `nft_determinize` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `determinize`, `determinize_while`, `complement` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$DfaObserver$call(::mata::ffi::DfaObserver const &self, ::mata::ffi::Automaton const &dfa, ::mata::ffi::State *state, ::mata::ffi::StateList *macrostate) noexcept {
  bool (::mata::ffi::DfaObserver::*call$)(::mata::ffi::Automaton const &, ::mata::ffi::State, ::mata::ffi::StateList) const = &::mata::ffi::DfaObserver::call;
  return (self.*call$)(dfa, ::std::move(*state), ::std::move(*macrostate));
}

bool mata$ffi$cxxbridge1$206$IntervalDfaObserver$call(::mata::ffi::IntervalDfaObserver const &self, ::mata::ffi::IntervalNfa const &dfa, ::mata::ffi::State *state, ::mata::ffi::StateList *macrostate) noexcept {
  bool (::mata::ffi::IntervalDfaObserver::*call$)(::mata::ffi::IntervalNfa const &, ::mata::ffi::State, ::mata::ffi::StateList) const = &::mata::ffi::IntervalDfaObserver::call;
  return (self.*call$)(dfa, ::std::move(*state), ::std::move(*macrostate));
}

bool mata$ffi$cxxbridge1$206$Macrostates$is_wanted(::mata::ffi::Macrostates const &self) noexcept {
  bool (::mata::ffi::Macrostates::*is_wanted$)() const = &::mata::ffi::Macrostates::is_wanted;
  return (self.*is_wanted$)();
}

void mata$ffi$cxxbridge1$206$Macrostates$reserve(::mata::ffi::Macrostates &self, ::std::size_t count) noexcept {
  void (::mata::ffi::Macrostates::*reserve$)(::std::size_t) = &::mata::ffi::Macrostates::reserve;
  (self.*reserve$)(count);
}

void mata$ffi$cxxbridge1$206$Macrostates$push(::mata::ffi::Macrostates &self, ::mata::ffi::StateList *states) noexcept {
  void (::mata::ffi::Macrostates::*push$)(::mata::ffi::StateList) = &::mata::ffi::Macrostates::push;
  (self.*push$)(::std::move(*states));
}

void mata$ffi$cxxbridge1$206$Macrostates$skip(::mata::ffi::Macrostates &self) noexcept {
  void (::mata::ffi::Macrostates::*skip$)() = &::mata::ffi::Macrostates::skip;
  (self.*skip$)();
}

void mata$ffi$cxxbridge1$206$determinize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization *options, bool is_restricted, ::mata::ffi::SymbolList *symbols, ::mata::ffi::Automaton &dfa, ::mata::ffi::Macrostates &macrostates, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_determinize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization *options, bool is_restricted, ::mata::ffi::IntervalList *symbols, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Macrostates &macrostates, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_determinize(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Macrostates &macrostates, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$determinize_while(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization *options, bool is_restricted, ::mata::ffi::SymbolList *symbols, ::mata::ffi::DfaObserver const &observer, ::mata::ffi::Automaton &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_determinize_while(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization *options, bool is_restricted, ::mata::ffi::IntervalList *symbols, ::mata::ffi::IntervalDfaObserver const &observer, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$minimize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_minimize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$minimize_brzozowski(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_minimize_brzozowski(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$minimize_dfa(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_minimize_dfa(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_minimal(::mata::ffi::Automaton const &automaton, bool &is_minimal, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_minimal(::mata::ffi::IntervalNfa const &automaton, bool &is_minimal, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$complement(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::Automaton &complement, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_complement(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList *symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::IntervalNfa &complement, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_complement(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *symbols, ::mata::ffi::Nft &complement, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$complement_in_place(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList *symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_complement_in_place(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList *symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores a DFA for the words of `automaton` and the sets of states of the DFA.
//
// If `is_restricted` is set, the words have only the sorted `symbols`.
::mata::ffi::Status determinize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::SymbolList symbols, ::mata::ffi::Automaton &dfa, ::mata::ffi::Macrostates &macrostates) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Determinization> options$(::std::move(options));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$determinize(automaton, &options$.value, is_restricted, &symbols$.value, dfa, macrostates, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status determinize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Macrostates &macrostates) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Determinization> options$(::std::move(options));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_determinize(automaton, &options$.value, is_restricted, &symbols$.value, dfa, macrostates, &return$.value);
  return ::std::move(return$.value);
}

// A state that also stands for the rest of a jump has no set.
::mata::ffi::Status determinize(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Macrostates &macrostates) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_determinize(nft, result, macrostates, &return$.value);
  return ::std::move(return$.value);
}

// Builds the same DFA as `determinize` in the place of `dfa` and calls `observer` for each new state, until it says
// to stop. There cannot be a reduction.
//
// The first call is for the initial state, and there is none if `automaton` has no transitions.
::mata::ffi::Status determinize_while(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::SymbolList symbols, ::mata::ffi::DfaObserver const &observer, ::mata::ffi::Automaton &dfa) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Determinization> options$(::std::move(options));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$determinize_while(automaton, &options$.value, is_restricted, &symbols$.value, observer, dfa, &return$.value);
  return ::std::move(return$.value);
}

// The construction is always the classical one.
::mata::ffi::Status determinize_while(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalDfaObserver const &observer, ::mata::ffi::IntervalNfa &dfa) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Determinization> options$(::std::move(options));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_determinize_while(automaton, &options$.value, is_restricted, &symbols$.value, observer, dfa, &return$.value);
  return ::std::move(return$.value);
}

// Stores the minimal DFA for the language of `automaton`, or one initial state for the empty language.
::mata::ffi::Status minimize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$minimize(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status minimize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_minimize(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

// Stores the minimal DFA for the language of `automaton`, found by the algorithm of Brzozowski.
::mata::ffi::Status minimize_brzozowski(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$minimize_brzozowski(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status minimize_brzozowski(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_minimize_brzozowski(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton with the equivalent states of a deterministic one merged.
::mata::ffi::Status minimize_dfa(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$minimize_dfa(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status minimize_dfa(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_minimize_dfa(automaton, dfa, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the automaton is the minimal deterministic one for its language.
::mata::ffi::Status is_minimal(::mata::ffi::Automaton const &automaton, bool &is_minimal) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_minimal(automaton, is_minimal, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_minimal(::mata::ffi::IntervalNfa const &automaton, bool &is_minimal) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_minimal(automaton, is_minimal, &return$.value);
  return ::std::move(return$.value);
}

// Stores a DFA for the words over the sorted `symbols` that `automaton` does not accept.
::mata::ffi::Status complement(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::Automaton &complement) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$complement(automaton, &symbols$.value, algorithm, complement, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status complement(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::IntervalNfa &complement) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_complement(automaton, &symbols$.value, algorithm, complement, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status complement(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, ::mata::ffi::Nft &complement) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_complement(nft, &symbols$.value, complement, &return$.value);
  return ::std::move(return$.value);
}

// Replaces the automaton by its complement, for which it may use the memory of a deterministic one.
::mata::ffi::Status complement_in_place(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::Complementation algorithm) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$complement_in_place(automaton, &symbols$.value, algorithm, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status complement_in_place(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::Complementation algorithm) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_complement_in_place(automaton, &symbols$.value, algorithm, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
