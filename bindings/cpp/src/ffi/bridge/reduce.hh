// Made from bindings/cpp/mata-cpp/src/reduce.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../bridge.hh"
#include "mata/simlib/util/binary_relation.hh"
#include "mata/simlib/util/partition_relation.hh"
#include <cstddef>
#include <cstdint>
#include <type_traits>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
  namespace ffi {
    enum class CoverRemoval : ::std::uint8_t;
    enum class ReductionGoal : ::std::uint8_t;
    enum class BoundedWords : ::std::uint8_t;
  }
  namespace nfa {
    using ReductionDirection = ::mata::nfa::ReductionDirection;
  }
}
namespace Simlib {
  namespace Util {
    using BinaryRelation = ::Simlib::Util::BinaryRelation;
    using PartitionRelation = ::Simlib::Util::PartitionRelation;
  }
}

namespace mata {
namespace nfa {
static_assert(::std::is_enum<ReductionDirection>::value, "expected enum");
static_assert(sizeof(ReductionDirection) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(ReductionDirection::Forward) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(ReductionDirection::Backward) == 1, "disagrees with the value in #[cxx::bridge]");
} // namespace nfa

namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval
#define CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval
// When a subset construction gives up the states that others cover.
enum class CoverRemoval : ::std::uint8_t {
  // When the construction has ended.
  After = 0,
  // As soon as they are covered.
  During = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval

#ifndef CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal
#define CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal
// What to look for, and with what.
enum class ReductionGoal : ::std::uint8_t {
  // A nondeterministic automaton, with a SAT solver.
  NfaBySat = 0,
  // A deterministic automaton, with a SAT solver.
  DfaBySat = 1,
  // A nondeterministic automaton, with a QBF solver.
  NfaByQbf = 2,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal

#ifndef CXXBRIDGE1_ENUM_mata$ffi$BoundedWords
#define CXXBRIDGE1_ENUM_mata$ffi$BoundedWords
// Which words of bounded length are compared.
enum class BoundedWords : ::std::uint8_t {
  // The accepted ones.
  Accepted = 0,
  // All that can be read.
  Readable = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$BoundedWords

// Stores for every state its class among the states with the same finality, the same level and, under every
// symbol, transitions to the same classes. The classes are numbered by their smallest states.
//
// States without an item in `levels` have level 0.
::mata::ffi::Status identical_successor_classes(::mata::ffi::Automaton const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList levels, ::mata::ffi::StateBuffer &class_of) noexcept;

// Does the same over intervals.
::mata::ffi::Status identical_successor_classes(::mata::ffi::IntervalNfa const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList levels, ::mata::ffi::StateBuffer &class_of) noexcept;

// Stores the forward simulation as blocks of states and a relation on them.
//
// Block `b` is related to the blocks at the positions from `first_related[b]` to `first_related[b + 1]` of
// `related`.
::mata::ffi::Status block_simulation(::mata::ffi::Automaton const &automaton, ::mata::ffi::SizeBuffer &block_of, ::mata::ffi::SizeBuffer &first_related, ::mata::ffi::SizeBuffer &related) noexcept;

// Stores the automaton reduced by its simulation in the given direction and the new number of every state.
::mata::ffi::Status reduce_by_simulation(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &reduced, ::mata::ffi::StateBuffer &new_states) noexcept;

// Stores the quotient of a part of the automaton by the forward simulation `relation` and the new number of every
// state, which is the largest number for a state outside of the part.
//
// The states with the same item in `projection` are merged. The part has the states whose item in `is_kept` is not
// 0, or all states if there are no items. No transition leaves the part.
::mata::ffi::Status quotient_by_simulation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::BinaryRelation const &relation, ::mata::ffi::SizeList projection, ::mata::ffi::ByteList is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states) noexcept;

::mata::ffi::Status quotient_by_simulation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::PartitionRelation const &relation, ::mata::ffi::SizeList projection, ::mata::ffi::ByteList is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states) noexcept;

// Stores the residual automaton for the language of the automaton.
::mata::ffi::Status residual_automaton(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual) noexcept;

// Stores the subset construction of the automaton without the states that others cover.
::mata::ffi::Status residual_subset_construction(::mata::ffi::Automaton const &automaton, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual) noexcept;

// Stores the forward simulation as a row of bits per state, one after the other. Bit `q` of row `p` is set if `q`
// simulates `p`. Only states on the same level are related.
::mata::ffi::Status nft_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::BitBuffer &rows) noexcept;

// Stores the transducer reduced by its forward simulation and the new number of every state.
::mata::ffi::Status nft_reduce_by_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states) noexcept;

// Stores the transducer with bisimilar states merged and the new number of every state.
//
// With `once`, states are merged backward and then forward. Otherwise this goes on until no two states are
// bisimilar in either direction. The call fails if a state has no level or one that is not below their number.
::mata::ffi::Status nft_reduce_by_bisimulation(::mata::ffi::Nft const &nft, bool once, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states) noexcept;

// Stores an automaton of the same language with as few states as possible. The symbol EPSILON is like the others.
//
// The text is the program of the solver with its arguments. If it is empty, the solver comes from the environment.
::mata::ffi::Status reduce_exactly(::mata::ffi::Automaton const &automaton, ::mata::ffi::ReductionGoal goal, ::mata::ffi::Text solver, ::mata::ffi::Automaton &result) noexcept;

// Stores `automaton` with the states merged that agree on all words with at most `length` symbols.
::mata::ffi::Status collapse_by_length(::mata::ffi::Automaton const &automaton, ::std::size_t length, ::mata::ffi::BoundedWords words, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed) noexcept;

// Stores `automaton` with the states merged that have words in common with the same states of the predicates, or,
// with `whole_languages`, with the same predicates.
::mata::ffi::Status collapse_by_predicates(::mata::ffi::Automaton const &automaton, ::mata::ffi::AutomatonList predicates, bool whole_languages, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
