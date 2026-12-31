// Made from bindings/cpp/mata-cpp/src/compose.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include "mata/nft/chain.hh"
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
    enum class CompositionWay : ::std::uint8_t;
    struct SyncLevels;
    struct Composition;
    using LevelOwner = ::mata::ffi::LevelOwner;
    using CompositionSchedule = ::mata::ffi::CompositionSchedule;
  }
  namespace nft {
    using CompositionNormalization = ::mata::nft::CompositionNormalization;
    using ChainMinimization = ::mata::nft::ChainMinimization;
  }
}

namespace mata {
namespace nft {
static_assert(::std::is_enum<CompositionNormalization>::value, "expected enum");
static_assert(sizeof(CompositionNormalization) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::None) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::GeneratedOnly) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Full) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Auto) == 3, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(CompositionNormalization::Trim) == 4, "disagrees with the value in #[cxx::bridge]");
} // namespace nft

namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$CompositionWay
#define CXXBRIDGE1_ENUM_mata$ffi$CompositionWay
// Which composition is built.
enum class CompositionWay : ::std::uint8_t {
  // `OnLevel` for one common level, if the mode is `NoJump` or the relation is that of `General`. Otherwise
  // `General`, or `Identities` over intervals if it is possible.
  Auto = 0,
  // The one on one level of each transducer, where `DONT_CARE` does not match `EPSILON`.
  OnLevel = 1,
  // The one for any levels.
  General = 2,
  // The same, but there is no result if the levels break a rule or if both transducers have only one level.
  Direct = 3,
  // The same relation, as a product of copies of the two transducers that have all levels of both.
  Padded = 4,
  // The one of transducers over intervals with jumps that copy symbols in the mode `RepeatSymbol`, if it is
  // possible.
  Identities = 5,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$CompositionWay

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels
#define CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels
// The levels that two transducers of a composition read together.
struct SyncLevels final {
  // Levels of the left transducer, in a strictly increasing order.
  ::mata::ffi::LevelList left;
  // The levels of the right transducer that are read with those at the same places in `left`.
  ::mata::ffi::LevelList right;
  // Whether the result has them too.
  bool are_kept CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$SyncLevels

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Composition
#define CXXBRIDGE1_STRUCT_mata$ffi$Composition
// How two transducers are composed.
struct Composition final {
  // The common levels.
  ::mata::ffi::SyncLevels levels;
  // How jumps are read.
  ::mata::nft::JumpMode jumps;
  // What happens to the result.
  ::mata::nft::CompositionNormalization normalization;
  // Which composition is built.
  ::mata::ffi::CompositionWay way;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Composition

static_assert(::std::is_enum<LevelOwner>::value, "expected enum");
static_assert(sizeof(LevelOwner) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Lhs) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Rhs) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(LevelOwner::Sync) == 2, "disagrees with the value in #[cxx::bridge]");
} // namespace ffi

namespace nft {
static_assert(::std::is_enum<ChainMinimization>::value, "expected enum");
static_assert(sizeof(ChainMinimization) == sizeof(::std::int32_t), "incorrect size");
static_assert(static_cast<::std::int32_t>(ChainMinimization::None) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::int32_t>(ChainMinimization::Auto) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::int32_t>(ChainMinimization::Always) == 2, "disagrees with the value in #[cxx::bridge]");
} // namespace nft

namespace ffi {
// Fails unless two transducers can be composed on the given levels.
::mata::ffi::Status nft_check_composition(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::SyncLevels levels, ::mata::ffi::Text operation) noexcept;

::mata::ffi::Status nft_check_composition(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::SyncLevels levels, ::mata::ffi::Text operation) noexcept;

// Composes two transducers and stores whether there is a result, which only `Direct` and `Identities` can lack.
//
// The call fails if they cannot be composed on the given levels. `OnLevel`, and `Auto` on one level of each, also
// fail if they have jumps in a mode without them.
::mata::ffi::Status nft_compose(::mata::ffi::Nft const &left, ::mata::ffi::Nft const &right, ::mata::ffi::Composition composition, ::mata::ffi::Text operation, ::mata::ffi::Nft &result, bool &is_composed) noexcept;

::mata::ffi::Status nft_compose(::mata::ffi::IntervalNft const &left, ::mata::ffi::IntervalNft const &right, ::mata::ffi::Composition composition, ::mata::ffi::Text operation, ::mata::ffi::IntervalNft &result, bool &is_composed) noexcept;

// Adds the steps of a round of a composition of transducers with `num_left` and `num_right` levels, which read
// `left_levels` and `right_levels` together.
//
// The call fails unless both lists are strictly increasing, equally long and not empty and the transducers have
// these levels.
::mata::ffi::Status nft_align_levels(::std::size_t num_left, ::std::size_t num_right, ::mata::ffi::LevelList left_levels, ::mata::ffi::LevelList right_levels, ::mata::ffi::CompositionSchedule &schedule) noexcept;

// Stores the composition of transducers with two tapes, where each one reads what the one before it writes.
//
// Every state of the result is on an accepting run. The call fails if there is no transducer, or if one of them
// does not have two levels, has a transition under `DONT_CARE` or fails `nft_check_levels`.
::mata::ffi::Status nft_compose_chain(::mata::ffi::NftList transducers, ::mata::nft::ChainMinimization minimization, ::mata::ffi::Nft &result) noexcept;

// Stores whether the composition of the transducers relates no words. The call fails like `nft_compose_chain`.
::mata::ffi::Status nft_is_chain_empty(::mata::ffi::NftList transducers, bool &is_empty) noexcept;

// Stores a transducer with one tape for the words to which the composition of the transducers relates `word`.
//
// `EPSILON` in the word stands for no letter. The call fails like `nft_compose_chain` and if the word has a
// `DONT_CARE`.
::mata::ffi::Status nft_apply_chain(::mata::ffi::NftList transducers, ::mata::ffi::SymbolList word, ::mata::ffi::Nft &result) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
