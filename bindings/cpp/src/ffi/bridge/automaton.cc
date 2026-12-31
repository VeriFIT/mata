// Made from bindings/cpp/mata-cpp/src/automaton.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include <cstddef>
#include <cstdint>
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
    ::rust::IsRelocatable<::mata::ffi::Interval>::value,
    "type mata::ffi::Interval should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_one_letter_automaton` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_nfa_from_symbols`, `interval_is_complete`, `interval_make_complete` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `insert_word`, `interval_insert_word` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `make_complete`, `interval_make_complete`, `complement_deterministic` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `nfa_from_word`, `interval_nfa_from_word`, `nfa_from_symbols` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nfa_from_word`, `interval_nfa_from_word`, `nfa_from_symbols` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$nfa_from_word(::mata::ffi::SymbolList *word, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nfa_from_word(::mata::ffi::SymbolList *word, ::mata::ffi::IntervalNfa &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nfa_from_symbols(::mata::ffi::SymbolList *symbols, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nfa_from_symbols(::mata::ffi::IntervalList *symbols, ::mata::ffi::IntervalNfa &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$random_nfa(::std::size_t num_states, ::std::size_t num_symbols, ::std::size_t num_transitions, ::std::size_t num_finals, ::std::uint32_t seed, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$reachable_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_reachable_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$terminating_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_terminating_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$useful_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_useful_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$distances_from_initial(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_distances_from_initial(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$distances_to_final(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_distances_to_final(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_lang_empty(::mata::ffi::Automaton const &automaton, bool &is_empty, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_lang_empty(::mata::ffi::IntervalNfa const &automaton, bool &is_empty, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$accepting_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &path, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_accepting_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &path, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_acyclic(::mata::ffi::Automaton const &automaton, bool &is_acyclic, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_acyclic(::mata::ffi::IntervalNfa const &automaton, bool &is_acyclic, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_flat(::mata::ffi::Automaton const &automaton, bool &is_flat, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_flat(::mata::ffi::IntervalNfa const &automaton, bool &is_flat, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$is_complete(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *symbols, bool &is_complete, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_is_complete(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList *symbols, bool &is_complete, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$make_complete(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList *symbols, ::mata::ffi::StateList *sink, bool &is_changed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_make_complete(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList *symbols, ::mata::ffi::StateList *sink, bool &is_changed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$complement_deterministic(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList *symbols, ::mata::ffi::StateList *sink, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_complement_deterministic(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList *symbols, ::mata::ffi::StateList *sink, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$one_letter_automaton(::mata::ffi::Automaton const &automaton, ::std::uint32_t label, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_one_letter_automaton(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Interval *label, ::mata::ffi::IntervalNfa &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$decode_utf8(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &decoded, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_decode_utf8(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &decoded, ::mata::ffi::Status *return$) noexcept;

bool mata$ffi$cxxbridge1$206$is_deterministic(::mata::ffi::Automaton const &automaton) noexcept;

bool mata$ffi$cxxbridge1$206$interval_is_deterministic(::mata::ffi::IntervalNfa const &automaton) noexcept;

void mata$ffi$cxxbridge1$206$add_unified_initial(::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_add_unified_initial(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$add_unified_final(::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_add_unified_final(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$insert_word(::mata::ffi::Automaton &automaton, ::mata::ffi::State *source, ::mata::ffi::SymbolList *word, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_insert_word(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::State *source, ::mata::ffi::SymbolList *word, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$remove_epsilon(::mata::ffi::Automaton &automaton, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$trimmed(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::Automaton &trimmed, ::mata::ffi::StateBuffer &old_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_trimmed(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::IntervalNfa &trimmed, ::mata::ffi::StateBuffer &old_states, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores the automaton that accepts only `word`, whose length has to be the number of a state.
::mata::ffi::Status nfa_from_word(::mata::ffi::SymbolList word, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nfa_from_word(&word$.value, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nfa_from_word(::mata::ffi::SymbolList word, ::mata::ffi::IntervalNfa &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nfa_from_word(&word$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that accepts all words over `symbols`.
::mata::ffi::Status nfa_from_symbols(::mata::ffi::SymbolList symbols, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nfa_from_symbols(&symbols$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that accepts all words over `symbols`, which can overlap.
::mata::ffi::Status nfa_from_symbols(::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalNfa &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nfa_from_symbols(&symbols$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the random automaton of `seed` with `num_states` states and `num_finals` final ones. It has
// `num_transitions` transitions with each of the first `num_symbols` symbols.
::mata::ffi::Status random_nfa(::std::size_t num_states, ::std::size_t num_symbols, ::std::size_t num_transitions, ::std::size_t num_finals, ::std::uint32_t seed, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$random_nfa(num_states, num_symbols, num_transitions, num_finals, seed, result, &return$.value);
  return ::std::move(return$.value);
}

// Marks every state that a run from `initial` can reach.
::mata::ffi::Status reachable_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$reachable_states(automaton, initial, marks, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status reachable_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_reachable_states(automaton, initial, marks, &return$.value);
  return ::std::move(return$.value);
}

// Marks every state from which a run can reach a final state.
::mata::ffi::Status terminating_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$terminating_states(automaton, marks, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status terminating_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_terminating_states(automaton, marks, &return$.value);
  return ::std::move(return$.value);
}

// Marks every state on a run from one of `initial` to one of `finals`.
::mata::ffi::Status useful_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$useful_states(automaton, initial, finals, marks, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status useful_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_useful_states(automaton, initial, finals, marks, &return$.value);
  return ::std::move(return$.value);
}

// Stores for every state the length of the shortest path to it from an initial state, or the largest number if
// there is none.
::mata::ffi::Status distances_from_initial(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$distances_from_initial(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status distances_from_initial(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_distances_from_initial(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

// Stores for every state the length of the shortest path from it to a final state, or the largest number if there
// is none.
::mata::ffi::Status distances_to_final(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$distances_to_final(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status distances_to_final(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_distances_to_final(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether no word is accepted.
::mata::ffi::Status is_lang_empty(::mata::ffi::Automaton const &automaton, bool &is_empty) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_lang_empty(automaton, is_empty, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_lang_empty(::mata::ffi::IntervalNfa const &automaton, bool &is_empty) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_lang_empty(automaton, is_empty, &return$.value);
  return ::std::move(return$.value);
}

// Stores the states of a shortest accepting run, or nothing if no word is accepted.
::mata::ffi::Status accepting_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &path) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$accepting_path(automaton, path, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status accepting_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &path) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_accepting_path(automaton, path, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether no state that a run can reach lies on a cycle.
::mata::ffi::Status is_acyclic(::mata::ffi::Automaton const &automaton, bool &is_acyclic) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_acyclic(automaton, is_acyclic, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_acyclic(::mata::ffi::IntervalNfa const &automaton, bool &is_acyclic) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_acyclic(automaton, is_acyclic, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether every state that a run can reach has at most one transition to its own strongly connected
// component, where every symbol counts.
::mata::ffi::Status is_flat(::mata::ffi::Automaton const &automaton, bool &is_flat) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_flat(automaton, is_flat, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_flat(::mata::ffi::IntervalNfa const &automaton, bool &is_flat) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_flat(automaton, is_flat, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether every state that a run can reach has a transition under each of the sorted `symbols`.
::mata::ffi::Status is_complete(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, bool &is_complete) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$is_complete(automaton, &symbols$.value, is_complete, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status is_complete(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, bool &is_complete) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_is_complete(automaton, &symbols$.value, is_complete, &return$.value);
  return ::std::move(return$.value);
}

// Adds a transition to the state in `sink`, or to a new state if there is none, wherever a state has none under one
// of the sorted `symbols`. Stores whether there was any to add.
::mata::ffi::Status make_complete(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sink, bool &is_changed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sink$(::std::move(sink));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$make_complete(automaton, &symbols$.value, &sink$.value, is_changed, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status make_complete(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sink, bool &is_changed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sink$(::std::move(sink));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_make_complete(automaton, &symbols$.value, &sink$.value, is_changed, &return$.value);
  return ::std::move(return$.value);
}

// Turns a deterministic automaton into one for the words over the sorted `symbols` that it rejects.
//
// It is completed with the state in `sink` first, or with a new state if there is none.
::mata::ffi::Status complement_deterministic(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sink) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sink$(::std::move(sink));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$complement_deterministic(automaton, &symbols$.value, &sink$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status complement_deterministic(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sink) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sink$(::std::move(sink));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_complement_deterministic(automaton, &symbols$.value, &sink$.value, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton with `label` in place of the label of every transition.
::mata::ffi::Status one_letter_automaton(::mata::ffi::Automaton const &automaton, ::std::uint32_t label, ::mata::ffi::Automaton &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$one_letter_automaton(automaton, label, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status one_letter_automaton(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Interval label, ::mata::ffi::IntervalNfa &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Interval> label$(::std::move(label));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_one_letter_automaton(automaton, &label$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton that reads code points where this one reads their bytes in UTF-8.
::mata::ffi::Status decode_utf8(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &decoded) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$decode_utf8(automaton, decoded, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status decode_utf8(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &decoded) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_decode_utf8(automaton, decoded, &return$.value);
  return ::std::move(return$.value);
}

// Whether there is one initial state and at most one transition from every state under every symbol.
bool is_deterministic(::mata::ffi::Automaton const &automaton) noexcept {
  return mata$ffi$cxxbridge1$206$is_deterministic(automaton);
}

bool is_deterministic(::mata::ffi::IntervalNfa const &automaton) noexcept {
  return mata$ffi$cxxbridge1$206$interval_is_deterministic(automaton);
}

// Adds a state with the transitions of all initial states, which becomes the only initial state.
::mata::ffi::Status add_unified_initial(::mata::ffi::Automaton &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$add_unified_initial(automaton, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status add_unified_initial(::mata::ffi::IntervalNfa &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_add_unified_initial(automaton, &return$.value);
  return ::std::move(return$.value);
}

// Adds a state with transitions from all states that have one to a final state, which becomes the only final
// state.
::mata::ffi::Status add_unified_final(::mata::ffi::Automaton &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$add_unified_final(automaton, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status add_unified_final(::mata::ffi::IntervalNfa &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_add_unified_final(automaton, &return$.value);
  return ::std::move(return$.value);
}

// Adds a path from `source` to `target` that reads the word.
::mata::ffi::Status insert_word(::mata::ffi::Automaton &automaton, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$insert_word(automaton, &source$.value, &word$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status insert_word(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_insert_word(automaton, &source$.value, &word$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes the transitions under `epsilon`, which read nothing, and the states at the end that are left without
// transitions.
::mata::ffi::Status remove_epsilon(::mata::ffi::Automaton &automaton, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$remove_epsilon(automaton, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_remove_epsilon(automaton, epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Stores the part of the automaton that lies on runs from one of `initial` to one of `finals`, and the old number
// of each of its states.
::mata::ffi::Status trimmed(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::Automaton &trimmed, ::mata::ffi::StateBuffer &old_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$trimmed(automaton, initial, finals, trimmed, old_states, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status trimmed(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::IntervalNfa &trimmed, ::mata::ffi::StateBuffer &old_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_trimmed(automaton, initial, finals, trimmed, old_states, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
