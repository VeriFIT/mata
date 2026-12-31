// Made from bindings/cpp/mata-cpp/src/inclusion.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include <cstdint>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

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

// Stores whether every word that `smaller` accepts is accepted by `bigger`. The counterexample is an accepting run
// of `smaller` over a word that `bigger` rejects.
::mata::ffi::Status is_included(::mata::ffi::Automaton const &smaller, ::mata::ffi::Automaton const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept;

::mata::ffi::Status is_included(::mata::ffi::IntervalNfa const &smaller, ::mata::ffi::IntervalNfa const &bigger, ::mata::ffi::InclusionAlgorithm algorithm, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept;

// A transition under `DONT_CARE` reads each of the sorted `letters`. If `DONT_CARE` is the only one of them, it
// is a symbol like others. Inside a jump, the path of the counterexample has the largest number.
::mata::ffi::Status is_included(::mata::ffi::Nft const &smaller, ::mata::ffi::Nft const &bigger, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList letters, bool &is_included, ::mata::ffi::Counterexample &counterexample) noexcept;

// Stores whether the two automata accept the same words. The counterexample is an accepting run of one of them
// over a word that the other one rejects.
::mata::ffi::Status are_equivalent(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample) noexcept;

::mata::ffi::Status are_equivalent(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::InclusionAlgorithm algorithm, bool &are_equivalent, ::mata::ffi::Counterexample &counterexample) noexcept;

// The `letters` are those of `is_included`.
::mata::ffi::Status are_equivalent(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::nft::JumpMode mode, ::mata::ffi::SymbolList letters, bool &are_equivalent) noexcept;

// Stores whether no word is accepted by both automata, which read every symbol together. The counterexample is a
// shortest accepting run of `first` over such a word.
::mata::ffi::Status are_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, bool &are_disjoint, ::mata::ffi::Counterexample &counterexample) noexcept;

// Stores whether the automaton accepts every word over the sorted `symbols`. The counterexample is a word that is
// rejected, without a path.
::mata::ffi::Status is_universal(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept;

// The symbols have no order.
::mata::ffi::Status is_universal(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept;

::mata::ffi::Status is_universal(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList symbols, bool &is_universal, ::mata::ffi::Counterexample &counterexample) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
