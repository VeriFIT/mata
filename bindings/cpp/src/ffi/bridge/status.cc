// Made from bindings/cpp/mata-cpp/src/status.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include <cstdint>

#ifdef __clang__
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

namespace mata {
  namespace ffi {
    enum class Status : ::std::uint8_t;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$Status
#define CXXBRIDGE1_ENUM_mata$ffi$Status
// What became of a call.
//
// Each value but the first stands for the C++ exception that the caller throws.
enum class Status : ::std::uint8_t {
  // The call succeeded.
  Ok = 0,
  // The exception `std::invalid_argument`.
  InvalidArgument = 1,
  // The exception `std::runtime_error`.
  RuntimeError = 2,
  // The exception `std::out_of_range`.
  OutOfRange = 3,
  // The exception `std::length_error`.
  LengthError = 4,
  // The exception `std::overflow_error`.
  OverflowError = 5,
  // The exception `std::logic_error`.
  LogicError = 6,
  // The exception `ExternalSolverNotFound`.
  ExternalSolverNotFound = 7,
  // A bug in this library.
  Panic = 8,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$Status

extern "C" {
void mata$ffi$cxxbridge1$206$last_message(::mata::ffi::TextBuffer &message) noexcept;

void mata$ffi$cxxbridge1$206$crate_version(::mata::ffi::TextBuffer &version) noexcept;
} // extern "C"

// Stores what was wrong in the last failed call of this thread.
void last_message(::mata::ffi::TextBuffer &message) noexcept {
  mata$ffi$cxxbridge1$206$last_message(message);
}

// Stores the version of this crate.
void crate_version(::mata::ffi::TextBuffer &version) noexcept {
  mata$ffi$cxxbridge1$206$crate_version(version);
}
} // namespace ffi
} // namespace mata
