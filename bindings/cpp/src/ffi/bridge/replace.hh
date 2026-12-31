// Made from bindings/cpp/mata-cpp/src/replace.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../bridge.hh"
#include "mata/applications/strings.hh"
#include <cstddef>
#include <cstdint>
#include <type_traits>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
  namespace ffi {
    struct Replacement;
    struct IntervalReplacement;
  }
  namespace applications {
    namespace strings {
      namespace replace {
        using ReplaceMode = ::mata::applications::strings::replace::ReplaceMode;
      }
    }
  }
}

namespace mata {
namespace applications {
namespace strings {
namespace replace {
static_assert(::std::is_enum<ReplaceMode>::value, "expected enum");
static_assert(sizeof(ReplaceMode) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(ReplaceMode::Single) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(ReplaceMode::All) == 1, "disagrees with the value in #[cxx::bridge]");
} // namespace replace
} // namespace strings
} // namespace applications

namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Replacement
#define CXXBRIDGE1_STRUCT_mata$ffi$Replacement
// How the matches of a pattern are replaced.
struct Replacement final {
  // The symbols of the words in which something is replaced.
  ::mata::ffi::SymbolList alphabet;
  // What comes in place of a match.
  ::mata::ffi::SymbolList word;
  // Which matches are replaced.
  ::mata::applications::strings::replace::ReplaceMode mode;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Replacement

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$IntervalReplacement
#define CXXBRIDGE1_STRUCT_mata$ffi$IntervalReplacement
// How the matches of a pattern are replaced in words over intervals.
struct IntervalReplacement final {
  // The intervals of the words in which something is replaced.
  ::mata::ffi::IntervalList alphabet;
  // What comes in place of a match.
  ::mata::ffi::SymbolList word;
  // Which matches are replaced.
  ::mata::applications::strings::replace::ReplaceMode mode;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$IntervalReplacement

// Stores the transducer that replaces `symbol`. The call fails if the alphabet does not have it.
::mata::ffi::Status nft_replace_symbol(::mata::ffi::Replacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_replace_symbol(::mata::ffi::IntervalReplacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::IntervalNft &nft) noexcept;

// Stores the transducer that replaces `word`.
::mata::ffi::Status nft_replace_word(::mata::ffi::Replacement const &replacement, ::mata::ffi::SymbolList word, ::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_replace_word(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::SymbolList word, ::mata::ffi::IntervalNft &nft) noexcept;

// Stores the transducer that replaces the words of `language`, which is left empty.
::mata::ffi::Status nft_replace_language(::mata::ffi::Replacement const &replacement, ::mata::ffi::Automaton &language, ::mata::ffi::Nft &nft) noexcept;

::mata::ffi::Status nft_replace_language(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::IntervalNfa &language, ::mata::ffi::IntervalNft &nft) noexcept;

// Fails unless the items of `alphabet` are sorted disjoint intervals of ordinary symbols.
::mata::ffi::Status check_replace_alphabet(::mata::ffi::IntervalList alphabet) noexcept;

// Stores the transducer that relates each word over `symbols` to itself on all `num_levels` tapes.
::mata::ffi::Status nft_identity(::mata::ffi::SymbolList symbols, ::std::size_t num_levels, ::mata::ffi::Nft &nft) noexcept;

// Removes the transitions that leave final states.
::mata::ffi::Status stop_at_finals(::mata::ffi::Automaton &automaton) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
