// Made from bindings/cpp/mata-cpp/src/determinize.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include <cstddef>
#include <cstdint>
#include <type_traits>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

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

// Stores a DFA for the words of `automaton` and the sets of states of the DFA.
//
// If `is_restricted` is set, the words have only the sorted `symbols`.
::mata::ffi::Status determinize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::SymbolList symbols, ::mata::ffi::Automaton &dfa, ::mata::ffi::Macrostates &macrostates) noexcept;

::mata::ffi::Status determinize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalNfa &dfa, ::mata::ffi::Macrostates &macrostates) noexcept;

// A state that also stands for the rest of a jump has no set.
::mata::ffi::Status determinize(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &result, ::mata::ffi::Macrostates &macrostates) noexcept;

// Builds the same DFA as `determinize` in the place of `dfa` and calls `observer` for each new state, until it says
// to stop. There cannot be a reduction.
//
// The first call is for the initial state, and there is none if `automaton` has no transitions.
::mata::ffi::Status determinize_while(::mata::ffi::Automaton const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::SymbolList symbols, ::mata::ffi::DfaObserver const &observer, ::mata::ffi::Automaton &dfa) noexcept;

// The construction is always the classical one.
::mata::ffi::Status determinize_while(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Determinization options, bool is_restricted, ::mata::ffi::IntervalList symbols, ::mata::ffi::IntervalDfaObserver const &observer, ::mata::ffi::IntervalNfa &dfa) noexcept;

// Stores the minimal DFA for the language of `automaton`, or one initial state for the empty language.
::mata::ffi::Status minimize(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept;

::mata::ffi::Status minimize(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept;

// Stores the minimal DFA for the language of `automaton`, found by the algorithm of Brzozowski.
::mata::ffi::Status minimize_brzozowski(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept;

::mata::ffi::Status minimize_brzozowski(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept;

// Stores the automaton with the equivalent states of a deterministic one merged.
::mata::ffi::Status minimize_dfa(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &dfa) noexcept;

::mata::ffi::Status minimize_dfa(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalNfa &dfa) noexcept;

// Stores whether the automaton is the minimal deterministic one for its language.
::mata::ffi::Status is_minimal(::mata::ffi::Automaton const &automaton, bool &is_minimal) noexcept;

::mata::ffi::Status is_minimal(::mata::ffi::IntervalNfa const &automaton, bool &is_minimal) noexcept;

// Stores a DFA for the words over the sorted `symbols` that `automaton` does not accept.
::mata::ffi::Status complement(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::Automaton &complement) noexcept;

::mata::ffi::Status complement(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::Complementation algorithm, ::mata::ffi::IntervalNfa &complement) noexcept;

::mata::ffi::Status complement(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, ::mata::ffi::Nft &complement) noexcept;

// Replaces the automaton by its complement, for which it may use the memory of a deterministic one.
::mata::ffi::Status complement_in_place(::mata::ffi::Automaton &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::Complementation algorithm) noexcept;

::mata::ffi::Status complement_in_place(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::Complementation algorithm) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
