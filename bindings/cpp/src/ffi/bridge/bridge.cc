// Made from bindings/cpp/mata-cpp/src/bridge.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include <type_traits>
#include <utility>

#ifdef __GNUC__
#pragma GCC diagnostic ignored "-Wmissing-declarations"
#ifdef __clang__
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__
#endif // __GNUC__

#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Weffc++"
namespace rust {
inline namespace cxxbridge1 {
// #include "rust/cxx.h"

#ifndef CXXBRIDGE1_RELOCATABLE
#define CXXBRIDGE1_RELOCATABLE
namespace detail {
template <typename... Ts>
struct make_void {
  using type = void;
};

template <typename... Ts>
using void_t = typename make_void<Ts...>::type;

template <typename Void, template <typename...> class, typename...>
struct detect : std::false_type {};
template <template <typename...> class T, typename... A>
struct detect<void_t<T<A...>>, T, A...> : std::true_type {};

template <template <typename...> class T, typename... A>
using is_detected = detect<void, T, A...>;

template <typename T>
using detect_IsRelocatable = typename T::IsRelocatable;

template <typename T>
struct get_IsRelocatable
    : std::is_same<typename T::IsRelocatable, std::true_type> {};
} // namespace detail

template <typename T>
struct IsRelocatable
    : std::conditional<
          detail::is_detected<detail::detect_IsRelocatable, T>::value,
          detail::get_IsRelocatable<T>,
          std::integral_constant<
              bool, std::is_trivially_move_constructible<T>::value &&
                        std::is_trivially_destructible<T>::value>>::type {};
#endif // CXXBRIDGE1_RELOCATABLE
} // namespace cxxbridge1
} // namespace rust

namespace mata {
  namespace ffi {
    using TextBuffer = ::mata::ffi::TextBuffer;
    using BitBuffer = ::mata::ffi::BitBuffer;
    using IntervalBuffer = ::mata::ffi::IntervalBuffer;
    using SizeBuffer = ::mata::ffi::SizeBuffer;
    using BoolVector = ::mata::ffi::BoolVector;
    using FoundWord = ::mata::ffi::FoundWord;
    using StateBuffer = ::mata::ffi::StateBuffer;
    using Word = ::mata::ffi::Word;
  }
}

static_assert(
    ::rust::IsRelocatable<::mata::ffi::BitList>::value,
    "type mata::ffi::BitList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_bits` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::BoolList>::value,
    "type mata::ffi::BoolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_marks` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_intervals` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_sizes` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_states` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `set_word`, `assign_word` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_text` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$assign_text(::mata::ffi::TextBuffer &buffer, ::mata::ffi::Text *text) noexcept {
  void (*assign_text$)(::mata::ffi::TextBuffer &, ::mata::ffi::Text) = ::mata::ffi::assign_text;
  assign_text$(buffer, ::std::move(*text));
}

void mata$ffi$cxxbridge1$206$assign_bits(::mata::ffi::BitBuffer &buffer, ::mata::ffi::BitList *words) noexcept {
  void (*assign_bits$)(::mata::ffi::BitBuffer &, ::mata::ffi::BitList) = ::mata::ffi::assign_bits;
  assign_bits$(buffer, ::std::move(*words));
}

void mata$ffi$cxxbridge1$206$assign_intervals(::mata::ffi::IntervalBuffer &buffer, ::mata::ffi::IntervalList *intervals) noexcept {
  void (*assign_intervals$)(::mata::ffi::IntervalBuffer &, ::mata::ffi::IntervalList) = ::mata::ffi::assign_intervals;
  assign_intervals$(buffer, ::std::move(*intervals));
}

void mata$ffi$cxxbridge1$206$assign_sizes(::mata::ffi::SizeBuffer &buffer, ::mata::ffi::SizeList *sizes) noexcept {
  void (*assign_sizes$)(::mata::ffi::SizeBuffer &, ::mata::ffi::SizeList) = ::mata::ffi::assign_sizes;
  assign_sizes$(buffer, ::std::move(*sizes));
}

void mata$ffi$cxxbridge1$206$assign_marks(::mata::ffi::BoolVector &marks, ::mata::ffi::BoolList *items) noexcept {
  void (*assign_marks$)(::mata::ffi::BoolVector &, ::mata::ffi::BoolList) = ::mata::ffi::assign_marks;
  assign_marks$(marks, ::std::move(*items));
}

void mata$ffi$cxxbridge1$206$set_word(::mata::ffi::FoundWord &word, ::mata::ffi::SymbolList *symbols) noexcept {
  void (*set_word$)(::mata::ffi::FoundWord &, ::mata::ffi::SymbolList) = ::mata::ffi::set_word;
  set_word$(word, ::std::move(*symbols));
}

void mata$ffi$cxxbridge1$206$assign_states(::mata::ffi::StateBuffer &buffer, ::mata::ffi::StateList *states) noexcept {
  void (*assign_states$)(::mata::ffi::StateBuffer &, ::mata::ffi::StateList) = ::mata::ffi::assign_states;
  assign_states$(buffer, ::std::move(*states));
}

void mata$ffi$cxxbridge1$206$assign_word(::mata::ffi::Word &word, ::mata::ffi::SymbolList *symbols) noexcept {
  void (*assign_word$)(::mata::ffi::Word &, ::mata::ffi::SymbolList) = ::mata::ffi::assign_word;
  assign_word$(word, ::std::move(*symbols));
}
} // extern "C"
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
