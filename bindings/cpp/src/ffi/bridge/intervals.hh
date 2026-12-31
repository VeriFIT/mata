// Made from bindings/cpp/mata-cpp/src/intervals.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../bridge.hh"

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
namespace ffi {
// Stores the automaton with intervals in place of symbols in a row that have the same targets.
::mata::ffi::Status to_intervals(::mata::ffi::Automaton const &automaton, ::mata::ffi::IntervalNfa &result) noexcept;

// Does the same for a transducer.
::mata::ffi::Status nft_to_intervals(::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the automaton with a transition under every symbol of each interval.
::mata::ffi::Status to_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept;

// Does the same for a transducer.
::mata::ffi::Status nft_to_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result) noexcept;

// Stores the symbols of all transitions as sorted intervals with a gap between any two of them.
::mata::ffi::Status used_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols) noexcept;

// Does the same for a transducer, or only for the states on the level in `level` if there is one. `DONT_CARE` is
// always an interval of its own.
::mata::ffi::Status nft_used_symbols(::mata::ffi::IntervalNft const &nft, ::mata::ffi::LevelList level, ::mata::ffi::IntervalBuffer &symbols) noexcept;

// Stores the first symbols of the classes of the partition for the intervals of all automata and for `intervals`.
::mata::ffi::Status partition(::mata::ffi::IntervalNfaList automata, ::mata::ffi::IntervalList intervals, ::mata::ffi::Word &starts) noexcept;

// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
::mata::ffi::Status partition_to_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept;

// Stores the automaton that reads the symbols of a class where `nfa` reads the number of the class.
::mata::ffi::Status partition_from_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::IntervalNfa &result) noexcept;

// Stores the first symbols of the classes of the partition for the intervals of all transducers and for
// `intervals`. With `has_single_jumps`, every symbol of a jump is a class of its own.
::mata::ffi::Status nft_partition(::mata::ffi::IntervalNftList nfts, ::mata::ffi::IntervalList intervals, bool has_single_jumps, ::mata::ffi::Word &starts) noexcept;

// Stores the numbers of all classes with a symbol of one of `intervals`, sorted.
::mata::ffi::Status nft_partition_numbers(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalList intervals, ::mata::ffi::Word &numbers) noexcept;

// Stores the transducer that reads the number of a class where `nft` reads the symbols of the class.
::mata::ffi::Status nft_partition_to_nft(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNft const &nft, ::mata::ffi::Nft &result) noexcept;

// Stores the transducer that reads the symbols of a class where `nft` reads the number of the class.
::mata::ffi::Status nft_partition_from_nft(::mata::ffi::SymbolList starts, ::mata::ffi::Nft const &nft, ::mata::ffi::IntervalNft &result) noexcept;

// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
::mata::ffi::Status nft_partition_to_nfa(::mata::ffi::SymbolList starts, ::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Automaton &result) noexcept;

// Stores the automaton with a transition under every symbol of a class where `nfa` reads the number of the class.
::mata::ffi::Status nft_partition_expand(::mata::ffi::SymbolList starts, ::mata::ffi::Automaton const &nfa, ::mata::ffi::Automaton &result) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
