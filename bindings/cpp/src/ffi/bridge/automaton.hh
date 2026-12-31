// Made from bindings/cpp/mata-cpp/src/automaton.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../bridge.hh"
#include <cstddef>
#include <cstdint>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
namespace ffi {
// Stores the automaton that accepts only `word`, whose length has to be the number of a state.
::mata::ffi::Status nfa_from_word(::mata::ffi::SymbolList word, ::mata::ffi::Automaton &result) noexcept;

::mata::ffi::Status nfa_from_word(::mata::ffi::SymbolList word, ::mata::ffi::IntervalNfa &result) noexcept;

// Stores the automaton that accepts all words over `symbols`.
::mata::ffi::Status nfa_from_symbols(::mata::ffi::SymbolList symbols, ::mata::ffi::Automaton &result) noexcept;

// Stores the automaton that accepts all words over `symbols`, which can overlap.
::mata::ffi::Status nfa_from_symbols(::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalNfa &result) noexcept;

// Stores the random automaton of `seed` with `num_states` states and `num_finals` final ones. It has
// `num_transitions` transitions with each of the first `num_symbols` symbols.
::mata::ffi::Status random_nfa(::std::size_t num_states, ::std::size_t num_symbols, ::std::size_t num_transitions, ::std::size_t num_finals, ::std::uint32_t seed, ::mata::ffi::Automaton &result) noexcept;

// Marks every state that a run from `initial` can reach.
::mata::ffi::Status reachable_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks) noexcept;

::mata::ffi::Status reachable_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::BoolVector &marks) noexcept;

// Marks every state from which a run can reach a final state.
::mata::ffi::Status terminating_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::BoolVector &marks) noexcept;

::mata::ffi::Status terminating_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::BoolVector &marks) noexcept;

// Marks every state on a run from one of `initial` to one of `finals`.
::mata::ffi::Status useful_states(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks) noexcept;

::mata::ffi::Status useful_states(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::BoolVector &marks) noexcept;

// Stores for every state the length of the shortest path to it from an initial state, or the largest number if
// there is none.
::mata::ffi::Status distances_from_initial(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept;

::mata::ffi::Status distances_from_initial(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept;

// Stores for every state the length of the shortest path from it to a final state, or the largest number if there
// is none.
::mata::ffi::Status distances_to_final(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept;

::mata::ffi::Status distances_to_final(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &lengths) noexcept;

// Stores whether no word is accepted.
::mata::ffi::Status is_lang_empty(::mata::ffi::Automaton const &automaton, bool &is_empty) noexcept;

::mata::ffi::Status is_lang_empty(::mata::ffi::IntervalNfa const &automaton, bool &is_empty) noexcept;

// Stores the states of a shortest accepting run, or nothing if no word is accepted.
::mata::ffi::Status accepting_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateBuffer &path) noexcept;

::mata::ffi::Status accepting_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateBuffer &path) noexcept;

// Stores whether no state that a run can reach lies on a cycle.
::mata::ffi::Status is_acyclic(::mata::ffi::Automaton const &automaton, bool &is_acyclic) noexcept;

::mata::ffi::Status is_acyclic(::mata::ffi::IntervalNfa const &automaton, bool &is_acyclic) noexcept;

// Stores whether every state that a run can reach has at most one transition to its own strongly connected
// component, where every symbol counts.
::mata::ffi::Status is_flat(::mata::ffi::Automaton const &automaton, bool &is_flat) noexcept;

::mata::ffi::Status is_flat(::mata::ffi::IntervalNfa const &automaton, bool &is_flat) noexcept;

// Stores whether every state that a run can reach has a transition under each of the sorted `symbols`.
::mata::ffi::Status is_complete(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, bool &is_complete) noexcept;

::mata::ffi::Status is_complete(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, bool &is_complete) noexcept;

// Adds a transition to the state in `sink`, or to a new state if there is none, wherever a state has none under one
// of the sorted `symbols`. Stores whether there was any to add.
::mata::ffi::Status make_complete(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sink, bool &is_changed) noexcept;

::mata::ffi::Status make_complete(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sink, bool &is_changed) noexcept;

// Turns a deterministic automaton into one for the words over the sorted `symbols` that it rejects.
//
// It is completed with the state in `sink` first, or with a new state if there is none.
::mata::ffi::Status complement_deterministic(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::StateList sink) noexcept;

::mata::ffi::Status complement_deterministic(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::StateList sink) noexcept;

// Stores the automaton with `label` in place of the label of every transition.
::mata::ffi::Status one_letter_automaton(::mata::ffi::Automaton const &automaton, ::std::uint32_t label, ::mata::ffi::Automaton &result) noexcept;

::mata::ffi::Status one_letter_automaton(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Interval label, ::mata::ffi::IntervalNfa &result) noexcept;

// Stores the automaton that reads code points where this one reads their bytes in UTF-8.
::mata::ffi::Status decode_utf8(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &decoded) noexcept;

::mata::ffi::Status decode_utf8(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &decoded) noexcept;

// Whether there is one initial state and at most one transition from every state under every symbol.
bool is_deterministic(::mata::ffi::Automaton const &automaton) noexcept;

bool is_deterministic(::mata::ffi::IntervalNfa const &automaton) noexcept;

// Adds a state with the transitions of all initial states, which becomes the only initial state.
::mata::ffi::Status add_unified_initial(::mata::ffi::Automaton &automaton) noexcept;

::mata::ffi::Status add_unified_initial(::mata::ffi::IntervalNfa &automaton) noexcept;

// Adds a state with transitions from all states that have one to a final state, which becomes the only final
// state.
::mata::ffi::Status add_unified_final(::mata::ffi::Automaton &automaton) noexcept;

::mata::ffi::Status add_unified_final(::mata::ffi::IntervalNfa &automaton) noexcept;

// Adds a path from `source` to `target` that reads the word.
::mata::ffi::Status insert_word(::mata::ffi::Automaton &automaton, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::State target) noexcept;

::mata::ffi::Status insert_word(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::State source, ::mata::ffi::SymbolList word, ::mata::ffi::State target) noexcept;

// Removes the transitions under `epsilon`, which read nothing, and the states at the end that are left without
// transitions.
::mata::ffi::Status remove_epsilon(::mata::ffi::Automaton &automaton, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t epsilon) noexcept;

// Stores the part of the automaton that lies on runs from one of `initial` to one of `finals`, and the old number
// of each of its states.
::mata::ffi::Status trimmed(::mata::ffi::Automaton const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::Automaton &trimmed, ::mata::ffi::StateBuffer &old_states) noexcept;

::mata::ffi::Status trimmed(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::States const &initial, ::mata::ffi::States const &finals, ::mata::ffi::IntervalNfa &trimmed, ::mata::ffi::StateBuffer &old_states) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
