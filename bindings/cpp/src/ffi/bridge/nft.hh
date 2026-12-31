// Made from bindings/cpp/mata-cpp/src/nft.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../text.hh"
#include <cstddef>
#include <cstdint>
#include <type_traits>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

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

namespace ffi {
// Stores the transducer whose first tape reads the words of `automaton`. The others read the same, or the symbol in
// `next_symbol`, if there is one, for each symbol.
::mata::ffi::Status nft_from_nfa(::mata::ffi::Automaton const &automaton, ::std::size_t num_levels, ::mata::ffi::SymbolList next_symbol, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &nft) noexcept;

// Stores the transducer with the states and transitions of `automaton`, which reads the symbols of `num_levels`
// tapes in turns and is left empty.
::mata::ffi::Status nft_from_flat(::mata::ffi::Automaton &automaton, ::std::size_t num_levels, ::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_from_flat(::mata::ffi::IntervalNfa &automaton, ::std::size_t num_levels, ::mata::ffi::IntervalNft &nft) noexcept;

// Stores the transducer with `label` in place of every label but `EPSILON` that is read from a level not among
// `kept`.
::mata::ffi::Status nft_one_letter(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList kept, ::std::uint32_t label, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_one_letter(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList kept, ::mata::ffi::Interval label, ::mata::ffi::IntervalNft &result) noexcept;

// Removes the states that are on no accepting run.
::mata::ffi::Status nft_trim(::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_trim(::mata::ffi::IntervalNft &nft) noexcept;

// Does the same as `nft_trim` and stores the old number of each state that stays.
::mata::ffi::Status nft_trim_renaming(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states) noexcept;

::mata::ffi::Status nft_trim_renaming(::mata::ffi::IntervalNft &nft, ::mata::ffi::StateBuffer &old_states) noexcept;

// Removes the states from which no run reaches a final state, and stores the old number of each state that stays.
::mata::ffi::Status nft_trim_reachable(::mata::ffi::Nft &nft, ::mata::ffi::StateBuffer &old_states) noexcept;

// Adds a state with the transitions of all initial states, which becomes the only initial state.
::mata::ffi::Status nft_add_unified_initial(::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_add_unified_initial(::mata::ffi::IntervalNft &nft) noexcept;

// Adds a state with transitions from all states that have one to a final state, which becomes the only final
// state.
::mata::ffi::Status nft_add_unified_final(::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_add_unified_final(::mata::ffi::IntervalNft &nft) noexcept;

// Stores whether some transition passes over a level.
::mata::ffi::Status nft_contains_jumps(::mata::ffi::Nft const &nft, bool &contains_jumps) noexcept;

::mata::ffi::Status nft_contains_jumps(::mata::ffi::IntervalNft const &nft, bool &contains_jumps) noexcept;

// Fails unless every state has a level below their number, the initial and the final states are on level 0, and
// every transition leads to a higher level or to level 0. The message starts with the name of the operation.
::mata::ffi::Status nft_check_levels(::mata::ffi::Nft const &nft, ::mata::ffi::Text operation) noexcept;

// Stores whether `nft_unwind_jumps` would change nothing.
::mata::ffi::Status nft_is_unwound(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList replacements, bool &is_unwound) noexcept;

// Replaces every transition that passes over levels by a path with a state on each of them.
//
// A transition under `DONT_CARE` becomes one under each of the sorted `replacements`, but it stays if `DONT_CARE`
// is the only one. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_unwind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList replacements, ::mata::ffi::Text operation) noexcept;

// Lets transitions pass over the states after level 0 whose transitions all have one symbol, where they read the
// same.
//
// The states stay. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_wind_jumps(::mata::ffi::Nft &nft, ::mata::nft::JumpMode mode) noexcept;

// Adds a path from `source` to the only `target` that reads the word from the level of `source` and the levels
// after it in turns. Without a target, it leads to a new state on the same level. Stores the state at its end.
::mata::ffi::Status nft_insert_word(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept;

::mata::ffi::Status nft_insert_word(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::IntervalList word, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept;

// Does the same for a path that reads one of the words from each level.
::mata::ffi::Status nft_insert_words(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::WordList words, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept;

::mata::ffi::Status nft_insert_words(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::WordList words, ::mata::ffi::StateList target, ::mata::ffi::State &end) noexcept;

// Adds a loop from `state` for each of the labels, which reads a symbol of the label from every level. It is the
// same symbol if the loop is one transition.
::mata::ffi::Status nft_insert_identity(::mata::ffi::Nft &nft, ::mata::ffi::State state, ::mata::ffi::SymbolList labels, ::mata::nft::JumpMode mode) noexcept;

::mata::ffi::Status nft_insert_identity(::mata::ffi::IntervalNft &nft, ::mata::ffi::State state, ::mata::ffi::IntervalList labels, ::mata::nft::JumpMode mode) noexcept;

// Adds a transition from `source` that reads `label` from `length` levels, or a path if there are no jumps.
// Stores the new state at its end, or `source` if `length` is 0.
::mata::ffi::Status nft_insert_transition_of_length(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::std::uint32_t label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end) noexcept;

::mata::ffi::Status nft_insert_transition_of_length(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::Interval label, ::std::size_t length, ::mata::nft::JumpMode mode, ::mata::ffi::State &end) noexcept;

// Adds transitions from `source` that read `label` to all `targets`, which are on one level, or a path to them if
// there are no jumps.
::mata::ffi::Status nft_insert_transitions(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::std::uint32_t label, ::mata::ffi::StateList targets, ::mata::nft::JumpMode mode) noexcept;

::mata::ffi::Status nft_insert_transitions(::mata::ffi::IntervalNft &nft, ::mata::ffi::State source, ::mata::ffi::Interval label, ::mata::ffi::StateList targets, ::mata::nft::JumpMode mode) noexcept;

// Adds a transition from `source` to `target` under the symbol with a name, or a path if the name stands for
// different symbols on the levels.
::mata::ffi::Status nft_insert_named_transition(::mata::ffi::Nft &nft, ::mata::ffi::State source, ::mata::ffi::Text name, ::mata::ffi::State target, ::mata::ffi::SymbolReader &symbols) noexcept;

// Stores the transducer without the tapes of `levels`.
//
// The call fails if there are no `levels`, if no other level is left, if the transducer does not have one of them,
// or if the level of a state is not below their number.
::mata::ffi::Status nft_project_out(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_project_out(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the transducer with only the tapes of `levels`.
//
// The call fails if there are no `levels`, if the transducer does not have one of them, or if the level of a state
// is not below their number.
::mata::ffi::Status nft_project_to(::mata::ffi::Nft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_project_to(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList levels, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the transducer with a new tape for every item of `is_new_level` that is not 0, on which it reads any
// symbols.
//
// Every other item stands for one of the old tapes. The call fails if they are not as many as the levels of the
// transducer, or if the level of a state is not below their number.
::mata::ffi::Status nft_insert_levels(::mata::ffi::Nft const &nft, ::mata::ffi::ByteList is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_insert_levels(::mata::ffi::IntervalNft const &nft, ::mata::ffi::ByteList is_new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept;

// Does the same for the new tape `new_level` only. If the transducer has fewer levels, the ones before it are new
// too.
//
// The call fails if the level of a state is not below the number of levels, or if there are too many.
::mata::ffi::Status nft_insert_level(::mata::ffi::Nft const &nft, ::mata::ffi::Level new_level, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_insert_level(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Level new_level, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the transducer whose runs are those of `nft` from the end to the start.
::mata::ffi::Status nft_revert(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_revert(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the transducer with the tapes in the opposite order. The call fails like `nft_check_levels`.
::mata::ffi::Status nft_invert_levels(::mata::ffi::Nft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::Nft &result) noexcept;

::mata::ffi::Status nft_invert_levels(::mata::ffi::IntervalNft const &nft, ::mata::nft::JumpMode mode, ::mata::ffi::IntervalNft &result) noexcept;

// Removes rounds through all levels that read nothing under `epsilon`, but keeps all states.
::mata::ffi::Status nft_remove_epsilon(::mata::ffi::Nft &nft, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status nft_remove_epsilon(::mata::ffi::IntervalNft &nft, ::std::uint32_t epsilon) noexcept;

// Stores whether some run under `EPSILON` comes back to its first state.
::mata::ffi::Status nft_has_epsilon_cycle(::mata::ffi::Nft const &nft, bool &has_cycle) noexcept;

::mata::ffi::Status nft_has_epsilon_cycle(::mata::ffi::IntervalNft const &nft, bool &has_cycle) noexcept;

// Stores whether the transducer has one initial state and at most one next state for every state and symbol.
::mata::ffi::Status nft_is_deterministic(::mata::ffi::Nft const &nft, bool &is_deterministic) noexcept;

::mata::ffi::Status nft_is_deterministic(::mata::ffi::IntervalNft const &nft, bool &is_deterministic) noexcept;

// Stores whether every reachable state has a transition under each of the sorted `symbols`. It is an error if one
// has a transition under another symbol.
::mata::ffi::Status nft_is_complete(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, bool &is_complete) noexcept;

::mata::ffi::Status nft_is_complete(::mata::ffi::IntervalNft const &nft, ::mata::ffi::IntervalList symbols, bool &is_complete) noexcept;

// Adds a transition to a sink wherever a state has none under one of the sorted `symbols`, and stores whether there
// was such a state.
//
// There is one sink for each level. Without any `sinks`, they are new states, which the transducer gets also if no
// transition leads to them.
::mata::ffi::Status nft_make_complete(::mata::ffi::Nft &nft, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sinks, bool &is_changed) noexcept;

::mata::ffi::Status nft_make_complete(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sinks, bool &is_changed) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
