// Made from bindings/cpp/mata-cpp/src/product.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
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
    struct ProductOptions;
    using PairCondition = ::mata::ffi::PairCondition;
    using ProductPairs = ::mata::ffi::ProductPairs;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions
// What a product of two transducers pairs.
struct ProductOptions final {
  // How jumps are read.
  ::mata::nft::JumpMode mode;
  // Whether `DONT_CARE` matches `EPSILON`. Otherwise, one transducer can also stay where it is while the other one
  // takes a transition under `EPSILON`.
  bool dont_care_matches_epsilon CXX_DEFAULT_VALUE(false);
  // The first state of the first transducer that is not paired with states of the second one from
  // `second_auxiliary` on.
  ::mata::ffi::State first_auxiliary;
  // The same for the second transducer.
  ::mata::ffi::State second_auxiliary;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$ProductOptions

// Stores a product, whose state is final if `is_final` holds for its pair of states.
::mata::ffi::Status product(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs) noexcept;

::mata::ffi::Status product(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::mata::ffi::PairCondition const &is_final, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs) noexcept;

// Stores a product whose final states are the pairs of final states, or an automaton without states if one of
// the two has no initial or no final state.
::mata::ffi::Status intersection(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::Automaton &result, ::mata::ffi::ProductPairs &pairs) noexcept;

::mata::ffi::Status intersection(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::IntervalNfa &result, ::mata::ffi::ProductPairs &pairs) noexcept;

// Stores whether no word is accepted by both automata.
::mata::ffi::Status is_disjoint(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, bool &is_empty) noexcept;

::mata::ffi::Status is_disjoint(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, bool &is_empty) noexcept;

// Stores a word that both automata accept if there is any. It has the first symbol of the intervals, and none of
// those that move only one automaton.
::mata::ffi::Status find_common_word(::mata::ffi::Automaton const &first, ::mata::ffi::Automaton const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status find_common_word(::mata::ffi::IntervalNfa const &first, ::mata::ffi::IntervalNfa const &second, ::std::uint32_t first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

// Stores a product, whose state is final if `is_final` holds for its pair of states.
//
// The call fails if the numbers of levels differ.
::mata::ffi::Status nft_product(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs) noexcept;

::mata::ffi::Status nft_product(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::PairCondition const &is_final, ::mata::ffi::ProductOptions options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs) noexcept;

// Stores a product whose final states are the pairs of final states, or a transducer without states if one of
// the two has no initial or no final state.
//
// The call fails if the numbers of levels differ.
::mata::ffi::Status nft_intersection(::mata::ffi::Nft const &first, ::mata::ffi::Nft const &second, ::mata::ffi::ProductOptions options, ::mata::ffi::Nft &result, ::mata::ffi::ProductPairs &pairs) noexcept;

::mata::ffi::Status nft_intersection(::mata::ffi::IntervalNft const &first, ::mata::ffi::IntervalNft const &second, ::mata::ffi::ProductOptions options, ::mata::ffi::IntervalNft &result, ::mata::ffi::ProductPairs &pairs) noexcept;

// Stores a transducer with one tape for the words that a transducer with two tapes relates to the word on the
// tape `level`, and whether it was made.
//
// It is not made if a composition with an automaton for the word is the better way.
::mata::ffi::Status nft_apply_long_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList word, ::std::uint32_t level, ::mata::ffi::Nft &result, bool &is_made) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
