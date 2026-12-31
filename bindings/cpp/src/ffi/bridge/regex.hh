// Made from bindings/cpp/mata-cpp/src/regex.rs by the test `bridges` of that crate. Do not edit.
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
    struct RegexOptions;
    enum class RegexSyntax : ::std::uint8_t;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$RegexOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$RegexOptions
// How to turn a regular expression into an automaton.
struct RegexOptions final {
  // Whether the pattern and the words are UTF-8 and not Latin-1.
  bool is_utf8 CXX_DEFAULT_VALUE(false);
  // Whether to keep the epsilon transitions of the construction.
  bool keep_epsilon CXX_DEFAULT_VALUE(false);
  // The symbol of the epsilon transitions.
  ::std::uint32_t epsilon CXX_DEFAULT_VALUE(0);
  // The approximate number of bytes that the construction may take, or a default if it is not positive.
  ::std::int64_t max_mem CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$RegexOptions

#ifndef CXXBRIDGE1_ENUM_mata$ffi$RegexSyntax
#define CXXBRIDGE1_ENUM_mata$ffi$RegexSyntax
// How a regular expression is written.
enum class RegexSyntax : ::std::uint8_t {
  // The syntax of RE2.
  Re2 = 0,
  // A term of the SMT-LIB theory of strings.
  SmtLib = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$RegexSyntax

// Stores an automaton over the bytes of the words that a regular expression matches.
::mata::ffi::Status regex_to_nfa(::mata::ffi::Text pattern, ::mata::ffi::RegexOptions options, ::mata::ffi::Automaton &result) noexcept;

// Writes a regular expression of an automaton to `output`, which takes longer if it should be a short one.
//
// The symbols are the characters that `names` names, or code points without an alphabet.
::mata::ffi::Status write_regex(::mata::ffi::Automaton const &automaton, bool is_short, ::mata::ffi::RegexSyntax syntax, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept;

// Does the same for an automaton over intervals of code points in the syntax of RE2.
::mata::ffi::Status write_regex(::mata::ffi::IntervalNfa const &automaton, bool is_short, ::mata::ffi::Output &output) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
