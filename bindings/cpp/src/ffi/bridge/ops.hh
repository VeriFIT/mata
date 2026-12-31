// Made from bindings/cpp/mata-cpp/src/ops.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include <cstdint>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
  namespace ffi {
    using DifferenceObserver = ::mata::ffi::DifferenceObserver;
  }
}

namespace mata {
namespace ffi {
// Makes `automaton` accept the words of `other` too, and leaves `other` empty.
::mata::ffi::Status unite(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other) noexcept;

::mata::ffi::Status unite(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other) noexcept;

::mata::ffi::Status unite(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other) noexcept;

::mata::ffi::Status unite(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other) noexcept;

// Makes `automaton` accept its words followed by words of `other`, and leaves `other` empty.
::mata::ffi::Status concatenate(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other) noexcept;

::mata::ffi::Status concatenate(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other) noexcept;

::mata::ffi::Status concatenate(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other) noexcept;

::mata::ffi::Status concatenate(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other) noexcept;

// Connects the final states of `automaton` with the initial states of `other` by transitions or paths under
// `epsilon`, and leaves `other` empty.
::mata::ffi::Status concatenate_over(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_over(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_over(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_over(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon) noexcept;

// Does the same as `concatenate`, and removes the transitions under `epsilon`, which read nothing, and the states
// at the end that are left without transitions. A transducer keeps these states.
::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::IntervalNfa &automaton, ::mata::ffi::IntervalNfa &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::Nft &nft, ::mata::ffi::Nft &other, ::std::uint32_t epsilon) noexcept;

::mata::ffi::Status concatenate_and_remove_epsilon(::mata::ffi::IntervalNft &nft, ::mata::ffi::IntervalNft &other, ::std::uint32_t epsilon) noexcept;

// Stores the automaton of the words that consist of `exponent` words of `automaton`, which is left empty.
::mata::ffi::Status power(::mata::ffi::Automaton &automaton, ::std::uint32_t exponent, ::mata::ffi::Automaton &power) noexcept;

::mata::ffi::Status power(::mata::ffi::IntervalNfa &automaton, ::std::uint32_t exponent, ::mata::ffi::IntervalNfa &power) noexcept;

::mata::ffi::Status power(::mata::ffi::Nft &nft, ::std::uint32_t exponent, ::mata::ffi::Nft &power) noexcept;

::mata::ffi::Status power(::mata::ffi::IntervalNft &nft, ::std::uint32_t exponent, ::mata::ffi::IntervalNft &power) noexcept;

// Stores the automaton that accepts the words of `automaton` read backwards.
::mata::ffi::Status revert(::mata::ffi::Automaton const &automaton, ::mata::ffi::Automaton &reverted) noexcept;

// Removes the words of `prefixes` from the front of the words of `automaton`.
//
// The symbols from `first_epsilon` on read nothing.
::mata::ffi::Status left_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &prefixes, ::std::uint32_t first_epsilon) noexcept;

// Removes the words of `suffixes` from the end of the words of `automaton`.
//
// The symbols from `first_epsilon` on read nothing.
::mata::ffi::Status right_quotient(::mata::ffi::Automaton &automaton, ::mata::ffi::Automaton const &suffixes, ::std::uint32_t first_epsilon) noexcept;

// Stores the automaton of the words of `automaton` in which adjacent markers are in the order of `markers`.
::mata::ffi::Status order_adjacent_markers(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList markers, ::mata::ffi::Automaton &ordered) noexcept;

// Does the same over intervals.
::mata::ffi::Status order_adjacent_markers(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList markers, ::mata::ffi::IntervalNfa &ordered) noexcept;

// Stores an automaton for the words that `included` accepts and `excluded` rejects.
::mata::ffi::Status difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result) noexcept;

// Builds the difference in `result`, which is empty, until `observer` says to stop.
::mata::ffi::Status build_difference(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::DifferenceObserver const &observer, ::mata::ffi::Automaton &result) noexcept;

// Builds the difference in `result`, which is empty, until it accepts a word.
::mata::ffi::Status build_difference_until_final(::mata::ffi::Automaton const &included, ::mata::ffi::Automaton const &excluded, ::mata::ffi::Automaton &result) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
