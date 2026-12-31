// Made from bindings/cpp/mata-cpp/src/nft.rs by the test `bridges` of that crate. Do not edit.
#include "../text.hh"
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

namespace mata {
  namespace nft {
    using JumpMode = ::mata::nft::JumpMode;
  }
}

namespace mata {
namespace nft {
static_assert(::std::is_enum<JumpMode>::value, "expected enum");
static_assert(sizeof(JumpMode) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(JumpMode::RepeatSymbol) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(JumpMode::AppendDontCares) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(JumpMode::NoJump) == 2, "disagrees with the value in #[cxx::bridge]");
} // namespace nft
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::ByteList>::value,
    "type mata::ffi::ByteList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_insert_levels`, `interval_nft_insert_levels` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Interval>::value,
    "type mata::ffi::Interval should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_nft_one_letter`, `interval_nft_insert_transition_of_length`, `interval_nft_insert_transitions` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_nft_insert_word`, `interval_nft_insert_identity`, `interval_nft_is_complete` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Level>::value,
    "type mata::ffi::Level should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_insert_level`, `interval_nft_insert_level` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LevelList>::value,
    "type mata::ffi::LevelList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_one_letter`, `interval_nft_one_letter`, `nft_project_out` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_insert_word`, `interval_nft_insert_word`, `nft_insert_words` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_insert_word`, `interval_nft_insert_word`, `nft_insert_words` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `nft_from_nfa`, `nft_from_flat`, `interval_nft_from_flat` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_from_nfa`, `nft_is_unwound`, `nft_unwind_jumps` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_check_levels`, `nft_unwind_jumps`, `nft_insert_named_transition` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::WordList>::value,
    "type mata::ffi::WordList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_insert_words`, `interval_nft_insert_words` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$nft_from_nfa(::mata::ffi::Automaton const &automaton, ::std::size_t num_levels, ::mata::ffi::SymbolList *next_symbol, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_from_flat(::mata::ffi::Automaton &automaton, ::std::size_t num_levels, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_from_flat(::mata::ffi::IntervalNfa &automaton, ::std::size_t num_levels, ::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_one_letter(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList *kept, ::std::uint32_t label, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_one_letter(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList *kept, ::mata::ffi::Interval *label, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_trim(::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_trim(::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_trim_renaming(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_trim_renaming(::mata::ffi::IntervalNft &nft, ::mata::ffi::StateBuffer &old_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_trim_reachable(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_add_unified_initial(::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_add_unified_initial(::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_add_unified_final(::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_add_unified_final(::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_contains_jumps(::mata::ffi::Nft const &nft, bool &contains_jumps, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_contains_jumps(::mata::ffi::IntervalNft const &nft, bool &contains_jumps, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_check_levels(::mata::ffi::Nft const &nft, ::mata::ffi::Text *operation, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_unwound(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *replacements, bool &is_unwound, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_unwind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList *replacements, ::mata::ffi::Text *operation, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_wind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_word(::mata::ffi::Nft &nft, ::mata::ffi::State *source, ::mata::ffi::SymbolList *word, ::mata::ffi::StateList *target, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_word(::mata::ffi::IntervalNft &nft, ::mata::ffi::State *source, ::mata::ffi::IntervalList *word, ::mata::ffi::StateList *target, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_words(::mata::ffi::Nft &nft, ::mata::ffi::State *source, ::mata::ffi::WordList *words, ::mata::ffi::StateList *target, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_words(::mata::ffi::IntervalNft &nft, ::mata::ffi::State *source, ::mata::ffi::WordList *words, ::mata::ffi::StateList *target, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_identity(::mata::ffi::Nft &nft, ::mata::ffi::State *state, ::mata::ffi::SymbolList *labels, ::mata::nft::JumpMode mode, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_identity(::mata::ffi::IntervalNft &nft, ::mata::ffi::State *state, ::mata::ffi::IntervalList *labels, ::mata::nft::JumpMode mode, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_transition_of_length(::mata::ffi::Nft &nft, ::mata::ffi::State *source, ::std::uint32_t label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_transition_of_length(::mata::ffi::IntervalNft &nft, ::mata::ffi::State *source, ::mata::ffi::Interval *label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_transitions(::mata::ffi::Nft &nft, ::mata::ffi::State *source, ::std::uint32_t label, ::mata::ffi::StateList *targets, ::mata::nft::JumpMode mode, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_transitions(::mata::ffi::IntervalNft &nft, ::mata::ffi::State *source, ::mata::ffi::Interval *label, ::mata::ffi::StateList *targets, ::mata::nft::JumpMode mode, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_named_transition(::mata::ffi::Nft &nft, ::mata::ffi::State *source, ::mata::ffi::Text *name, ::mata::ffi::State *target, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_project_out(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList *levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_project_out(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList *levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_project_to(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList *levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_project_to(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList *levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_levels(::mata::ffi::Nft const &nft, ::mata::ffi::ByteList *is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_levels(::mata::ffi::IntervalNft const &nft, ::mata::ffi::ByteList *is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_insert_level(::mata::ffi::Nft const &nft, ::mata::ffi::Level *new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_insert_level(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Level *new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_revert(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_revert(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_invert_levels(::mata::ffi::Nft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_invert_levels(::mata::ffi::IntervalNft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_remove_epsilon(::mata::ffi::Nft &nft, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_remove_epsilon(::mata::ffi::IntervalNft &nft, ::std::uint32_t epsilon, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_has_epsilon_cycle(::mata::ffi::Nft const &nft, bool &has_cycle, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_has_epsilon_cycle(::mata::ffi::IntervalNft const &nft, bool &has_cycle, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_deterministic(::mata::ffi::Nft const &nft, bool &is_deterministic, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_is_deterministic(::mata::ffi::IntervalNft const &nft, bool &is_deterministic, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_is_complete(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *symbols, bool &is_complete, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_is_complete(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalList *symbols, bool &is_complete, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_make_complete(::mata::ffi::Nft &nft, ::mata::ffi::SymbolList *symbols, ::mata::ffi::StateList *sinks, bool &is_changed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_make_complete(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalList *symbols, ::mata::ffi::StateList *sinks, bool &is_changed, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores the transducer whose first tape reads the words of `automaton`. The others read the same, or the symbol in
// `next_symbol`, if there is one, for each symbol.
::mata::ffi::Status nft_from_nfa(::mata::ffi::Automaton const &automaton, ::std::size_t num_levels, ::mata::ffi::SymbolList next_symbol, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &nft) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> next_symbol$(::std::move(next_symbol));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_from_nfa(automaton, num_levels, &next_symbol$.value, mode, nft, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with the states and transitions of `automaton`, which reads the symbols of `num_levels`
// tapes in turns and is left empty.
::mata::ffi::Status nft_from_flat(::mata::ffi::Automaton &automaton, ::std::size_t num_levels, ::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_from_flat(automaton, num_levels, nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_from_flat(::mata::ffi::IntervalNfa &automaton, ::std::size_t num_levels, ::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_from_flat(automaton, num_levels, nft, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with `label` in place of every label but `EPSILON` that is read from a level not among
// `kept`.
::mata::ffi::Status nft_one_letter(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList kept, ::std::uint32_t label, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> kept$(::std::move(kept));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_one_letter(nft, &kept$.value, label, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_one_letter(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList kept, ::mata::ffi::Interval label, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> kept$(::std::move(kept));
  ::rust::ManuallyDrop<::mata::ffi::Interval> label$(::std::move(label));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_one_letter(nft, &kept$.value, &label$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Removes the states that are on no accepting run.
::mata::ffi::Status nft_trim(::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_trim(nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_trim(::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_trim(nft, &return$.value);
  return ::std::move(return$.value);
}

// Does the same as `nft_trim` and stores the old number of each state that stays.
::mata::ffi::Status nft_trim_renaming(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_trim_renaming(nft, old_states, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_trim_renaming(::mata::ffi::IntervalNft &nft, ::mata::ffi::StateBuffer &old_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_trim_renaming(nft, old_states, &return$.value);
  return ::std::move(return$.value);
}

// Removes the states from which no run reaches a final state, and stores the old number of each state that stays.
::mata::ffi::Status nft_trim_reachable(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_trim_reachable(nft, old_states, &return$.value);
  return ::std::move(return$.value);
}

// Adds a state with the transitions of all initial states, which becomes the only initial state.
::mata::ffi::Status nft_add_unified_initial(::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_add_unified_initial(nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_add_unified_initial(::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_add_unified_initial(nft, &return$.value);
  return ::std::move(return$.value);
}

// Adds a state with transitions from all states that have one to a final state, which becomes the only final
// state.
::mata::ffi::Status nft_add_unified_final(::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_add_unified_final(nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_add_unified_final(::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_add_unified_final(nft, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether some transition passes over a level.
::mata::ffi::Status nft_contains_jumps(::mata::ffi::Nft const &nft, bool &contains_jumps) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_contains_jumps(nft, contains_jumps, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_contains_jumps(::mata::ffi::IntervalNft const &nft, bool &contains_jumps) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_contains_jumps(nft, contains_jumps, &return$.value);
  return ::std::move(return$.value);
}

// Fails unless every state has a level below their number, the initial and the final states are on level 0, and
// every transition leads to a higher level or to level 0. The message starts with the name of the operation.
::mata::ffi::Status nft_check_levels(::mata::ffi::Nft const &nft, ::mata::ffi::Text operation) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_check_levels(nft, &operation$.value, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether `nft_unwind_jumps` would change nothing.
::mata::ffi::Status nft_is_unwound(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList replacements, bool &is_unwound) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> replacements$(::std::move(replacements));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_unwound(nft, &replacements$.value, is_unwound, &return$.value);
  return ::std::move(return$.value);
}

// Replaces every transition that passes over levels by a path with a state on each of them.
//
// A transition under `DONT_CARE` becomes one under each of the sorted `replacements`, but it stays if `DONT_CARE`
// is the only one. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_unwind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList replacements, ::mata::ffi::Text operation) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> replacements$(::std::move(replacements));
  ::rust::ManuallyDrop<::mata::ffi::Text> operation$(::std::move(operation));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_unwind_jumps(nft, mode, &replacements$.value, &operation$.value, &return$.value);
  return ::std::move(return$.value);
}

// Lets transitions pass over the states after level 0 whose transitions all have one symbol, where they read the
// same.
//
// The states stay. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_wind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_wind_jumps(nft, mode, &return$.value);
  return ::std::move(return$.value);
}

// Adds a path from `source` to the only `target` that reads the word from the level of `source` and the levels
// after it in turns. Without a target, it leads to a new state on the same level. Stores the state at its end.
::mata::ffi::Status nft_insert_word(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::ManuallyDrop<::mata::ffi::StateList> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_word(nft, &source$.value, &word$.value, &target$.value, end, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_word(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::IntervalList word, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> word$(::std::move(word));
  ::rust::ManuallyDrop<::mata::ffi::StateList> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_word(nft, &source$.value, &word$.value, &target$.value, end, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for a path that reads one of the words from each level.
::mata::ffi::Status nft_insert_words(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::WordList words, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::WordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::StateList> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_words(nft, &source$.value, &words$.value, &target$.value, end, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_words(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::WordList words, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::WordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::StateList> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_words(nft, &source$.value, &words$.value, &target$.value, end, &return$.value);
  return ::std::move(return$.value);
}

// Adds a loop from `state` for each of the labels, which reads a symbol of the label from every level. It is the
// same symbol if the loop is one transition.
::mata::ffi::Status nft_insert_identity(::mata::ffi::Nft &nft, ::mata::ffi::State state, ::mata::ffi::SymbolList labels, ::mata::nft::JumpMode mode) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> labels$(::std::move(labels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_identity(nft, &state$.value, &labels$.value, mode, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_identity(::mata::ffi::IntervalNft &nft, ::mata::ffi::State state, ::mata::ffi::IntervalList labels, ::mata::nft::JumpMode mode) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> labels$(::std::move(labels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_identity(nft, &state$.value, &labels$.value, mode, &return$.value);
  return ::std::move(return$.value);
}

// Adds a transition from `source` that reads `label` from `length` levels, or a path if there are no jumps.
// Stores the new state at its end, or `source` if `length` is 0.
::mata::ffi::Status nft_insert_transition_of_length(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::std::uint32_t label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_transition_of_length(nft, &source$.value, label, length, mode, end, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_transition_of_length(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::Interval label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::Interval> label$(::std::move(label));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_transition_of_length(nft, &source$.value, &label$.value, length, mode, end, &return$.value);
  return ::std::move(return$.value);
}

// Adds transitions from `source` that read `label` to all `targets`, which are on one level, or a path to them if
// there are no jumps.
::mata::ffi::Status nft_insert_transitions(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::std::uint32_t label, ::mata::ffi::StateList targets, ::mata::nft::JumpMode mode) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::StateList> targets$(::std::move(targets));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_transitions(nft, &source$.value, label, &targets$.value, mode, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_transitions(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::Interval label, ::mata::ffi::StateList targets, ::mata::nft::JumpMode mode) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::Interval> label$(::std::move(label));
  ::rust::ManuallyDrop<::mata::ffi::StateList> targets$(::std::move(targets));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_transitions(nft, &source$.value, &label$.value, &targets$.value, mode, &return$.value);
  return ::std::move(return$.value);
}

// Adds a transition from `source` to `target` under the symbol with a name, or a path if the name stands for
// different symbols on the levels.
::mata::ffi::Status nft_insert_named_transition(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::Text name, ::mata::ffi::State target, ::mata::ffi::SymbolReader &symbols) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::Text> name$(::std::move(name));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_named_transition(nft, &source$.value, &name$.value, &target$.value, symbols, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer without the tapes of `levels`.
//
// The call fails if there are no `levels`, if no other level is left, if the transducer does not have one of them,
// or if the level of a state is not below their number.
::mata::ffi::Status nft_project_out(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_project_out(nft, &levels$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_project_out(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_project_out(nft, &levels$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with only the tapes of `levels`.
//
// The call fails if there are no `levels`, if the transducer does not have one of them, or if the level of a state
// is not below their number.
::mata::ffi::Status nft_project_to(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_project_to(nft, &levels$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_project_to(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_project_to(nft, &levels$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with a new tape for every item of `is_new_level` that is not 0, on which it reads any
// symbols.
//
// Every other item stands for one of the old tapes. The call fails if they are not as many as the levels of the
// transducer, or if the level of a state is not below their number.
::mata::ffi::Status nft_insert_levels(::mata::ffi::Nft const &nft, ::mata::ffi::ByteList is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_new_level$(::std::move(is_new_level));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_levels(nft, &is_new_level$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_levels(::mata::ffi::IntervalNft const &nft, ::mata::ffi::ByteList is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_new_level$(::std::move(is_new_level));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_levels(nft, &is_new_level$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for the new tape `new_level` only. If the transducer has fewer levels, the ones before it are new
// too.
//
// The call fails if the level of a state is not below the number of levels, or if there are too many.
::mata::ffi::Status nft_insert_level(::mata::ffi::Nft const &nft, ::mata::ffi::Level new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Level> new_level$(::std::move(new_level));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_insert_level(nft, &new_level$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_insert_level(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Level new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Level> new_level$(::std::move(new_level));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_insert_level(nft, &new_level$.value, mode, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer whose runs are those of `nft` from the end to the start.
::mata::ffi::Status nft_revert(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_revert(nft, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_revert(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_revert(nft, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with the tapes in the opposite order. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_invert_levels(::mata::ffi::Nft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_invert_levels(nft, mode, result, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_invert_levels(::mata::ffi::IntervalNft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_invert_levels(nft, mode, result, &return$.value);
  return ::std::move(return$.value);
}

// Removes rounds through all levels that read nothing under `epsilon`, but keeps all states.
::mata::ffi::Status nft_remove_epsilon(::mata::ffi::Nft &nft, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_remove_epsilon(nft, epsilon, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_remove_epsilon(::mata::ffi::IntervalNft &nft, ::std::uint32_t epsilon) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_remove_epsilon(nft, epsilon, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether some run under `EPSILON` comes back to its first state.
::mata::ffi::Status nft_has_epsilon_cycle(::mata::ffi::Nft const &nft, bool &has_cycle) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_has_epsilon_cycle(nft, has_cycle, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_has_epsilon_cycle(::mata::ffi::IntervalNft const &nft, bool &has_cycle) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_has_epsilon_cycle(nft, has_cycle, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the transducer has one initial state and at most one next state for every state and symbol.
::mata::ffi::Status nft_is_deterministic(::mata::ffi::Nft const &nft, bool &is_deterministic) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_deterministic(nft, is_deterministic, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_is_deterministic(::mata::ffi::IntervalNft const &nft, bool &is_deterministic) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_is_deterministic(nft, is_deterministic, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether every reachable state has a transition under each of the sorted `symbols`. It is an error if one
// has a transition under another symbol.
::mata::ffi::Status nft_is_complete(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, bool &is_complete) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_is_complete(nft, &symbols$.value, is_complete, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_is_complete(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalList symbols, bool &is_complete) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_is_complete(nft, &symbols$.value, is_complete, &return$.value);
  return ::std::move(return$.value);
}

// Adds a transition to a sink wherever a state has none under one of the sorted `symbols`, and stores whether there
// was such a state.
//
// There is one sink for each level. Without any `sinks`, they are new states, which the transducer gets also if no
// transition leads to them.
::mata::ffi::Status nft_make_complete(::mata::ffi::Nft &nft, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sinks, bool &is_changed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sinks$(::std::move(sinks));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_make_complete(nft, &symbols$.value, &sinks$.value, is_changed, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_make_complete(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sinks, bool &is_changed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::ManuallyDrop<::mata::ffi::StateList> sinks$(::std::move(sinks));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_make_complete(nft, &symbols$.value, &sinks$.value, is_changed, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
