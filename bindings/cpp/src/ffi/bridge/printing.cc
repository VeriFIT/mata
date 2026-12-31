// Made from bindings/cpp/mata-cpp/src/printing.rs by the test `bridges` of that crate. Do not edit.
#include "../text.hh"
#include <cstddef>
#include <cstdint>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __GNUC__
#pragma GCC diagnostic ignored "-Wmissing-declarations"
#pragma GCC diagnostic ignored "-Wshadow"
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

namespace detail {
template <typename T, typename = void *>
struct operator_new {
  void *operator()(::std::size_t sz) { return ::operator new(sz); }
};

template <typename T>
struct operator_new<T, decltype(T::operator new(sizeof(T)))> {
  void *operator()(::std::size_t sz) { return T::operator new(sz); }
};
} // namespace detail

template <typename T>
union ManuallyDrop {
  T value;
  ManuallyDrop(T &&value) : value(::std::move(value)) {}
  ~ManuallyDrop() {}
};

template <typename T>
union MaybeUninit {
  T value;
  void *operator new(::std::size_t sz) { return detail::operator_new<T>{}(sz); }
  MaybeUninit() {}
  ~MaybeUninit() {}
};
} // namespace cxxbridge1
} // namespace rust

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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::Level>::value,
    "type mata::ffi::Level should be trivially move constructible and trivially destructible in C++ to be used as an argument of `find_name` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `write_mata`, `write_dot`, `nft_write_mata` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `write` or return value of `name` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$SymbolNamer$has_alphabet(::mata::ffi::SymbolNamer const &self) noexcept {
  bool (::mata::ffi::SymbolNamer::*has_alphabet$)() const = &::mata::ffi::SymbolNamer::has_alphabet;
  return (self.*has_alphabet$)();
}

bool mata$ffi$cxxbridge1$206$SymbolNamer$has_only_numbers(::mata::ffi::SymbolNamer const &self) noexcept {
  bool (::mata::ffi::SymbolNamer::*has_only_numbers$)() const = &::mata::ffi::SymbolNamer::has_only_numbers;
  return (self.*has_only_numbers$)();
}

bool mata$ffi$cxxbridge1$206$SymbolNamer$find_name(::mata::ffi::SymbolNamer &self, ::std::uint32_t symbol, ::mata::ffi::Level *level) noexcept {
  bool (::mata::ffi::SymbolNamer::*find_name$)(::std::uint32_t, ::mata::ffi::Level) = &::mata::ffi::SymbolNamer::find_name;
  return (self.*find_name$)(symbol, ::std::move(*level));
}

void mata$ffi$cxxbridge1$206$SymbolNamer$name(::mata::ffi::SymbolNamer const &self, ::mata::ffi::Text *return$) noexcept {
  ::mata::ffi::Text (::mata::ffi::SymbolNamer::*name$)() const = &::mata::ffi::SymbolNamer::name;
  new (return$) ::mata::ffi::Text((self.*name$)());
}

bool mata$ffi$cxxbridge1$206$Output$write(::mata::ffi::Output &self, ::mata::ffi::Text *text) noexcept {
  bool (::mata::ffi::Output::*write$)(::mata::ffi::Text) = &::mata::ffi::Output::write;
  return (self.*write$)(::std::move(*text));
}

void mata$ffi$cxxbridge1$206$write_mata(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$write_dot(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions *options, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_write_mata(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_write_dot(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions *options, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_write_mata(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_write_dot(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::DotOptions *options, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_write_mata(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_write_dot(::mata::ffi::IntervalNft const &nft, ::mata::ffi::DotOptions *options, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Writes an NFA in the `.mata` format.
::mata::ffi::Status write_mata(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$write_mata(automaton, names, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes an NFA as a graph in the DOT format.
::mata::ffi::Status write_dot(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::DotOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$write_dot(automaton, names, &options$.value, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes a transducer in the `.mata` format. A state without a level is written with level 0.
::mata::ffi::Status nft_write_mata(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_write_mata(nft, names, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes a transducer as a graph in the DOT format, with the level of each state that has one.
::mata::ffi::Status nft_write_dot(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolNamer &names, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::DotOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_write_dot(nft, names, &options$.value, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes an automaton over intervals in the `.mata` format.
::mata::ffi::Status write_mata(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_write_mata(automaton, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes an automaton over intervals as a graph in the DOT format.
::mata::ffi::Status write_dot(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::DotOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_write_dot(automaton, &options$.value, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes a transducer over intervals in the `.mata` format.
::mata::ffi::Status nft_write_mata(::mata::ffi::IntervalNft const &nft, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_write_mata(nft, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes a transducer over intervals as a graph in the DOT format, with the level of each state that has one.
::mata::ffi::Status nft_write_dot(::mata::ffi::IntervalNft const &nft, ::mata::ffi::DotOptions options, ::mata::ffi::Output &output) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::DotOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_write_dot(nft, &options$.value, output, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
