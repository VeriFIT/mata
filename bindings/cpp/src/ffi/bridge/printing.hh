// Made from bindings/cpp/mata-cpp/src/printing.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../text.hh"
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
    struct DotOptions;
    using SymbolNamer = ::mata::ffi::SymbolNamer;
    using Output = ::mata::ffi::Output;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$DotOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$DotOptions
// How an automaton is drawn.
struct DotOptions final {
  // Whether symbols are the codes of characters, whatever the alphabet names them.
  bool decodes_ascii CXX_DEFAULT_VALUE(false);
  // Whether three or more symbols in a row are written as an interval.
  bool uses_intervals CXX_DEFAULT_VALUE(false);
  // The number of bytes that a label is cut to. There is no limit if it is negative and no labels if it is 0.
  ::std::int32_t max_label_len CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$DotOptions

// Writes an NFA in the `.mata` format.
::mata::ffi::Status write_mata(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept;

// Writes an NFA as a graph in the DOT format.
::mata::ffi::Status write_dot(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept;

// Writes a transducer in the `.mata` format. A state without a level is written with level 0.
::mata::ffi::Status nft_write_mata(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept;

// Writes a transducer as a graph in the DOT format, with the level of each state that has one.
::mata::ffi::Status nft_write_dot(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept;

// Writes an automaton over intervals in the `.mata` format.
::mata::ffi::Status write_mata(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Output &output) noexcept;

// Writes an automaton over intervals as a graph in the DOT format.
::mata::ffi::Status write_dot(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept;

// Writes a transducer over intervals in the `.mata` format.
::mata::ffi::Status nft_write_mata(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Output &output) noexcept;

// Writes a transducer over intervals as a graph in the DOT format, with the level of each state that has one.
::mata::ffi::Status nft_write_dot(::mata::ffi::IntervalNft const &nft, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
