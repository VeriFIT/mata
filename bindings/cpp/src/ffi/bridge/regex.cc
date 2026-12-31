// Made from bindings/cpp/mata-cpp/src/regex.rs by the test `bridges` of that crate. Do not edit.
#include "../text.hh"
#include <cstddef>
#include <cstdint>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __GNUC__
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `regex_to_nfa`, `write_regex`, `interval_write_regex` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `regex_to_nfa` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$regex_to_nfa(::mata::ffi::Text *pattern, ::mata::ffi::RegexOptions *options, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$write_regex(::mata::ffi::Automaton const &automaton, bool is_short, ::mata::ffi::RegexSyntax syntax, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_write_regex(::mata::ffi::IntervalNfa const &automaton, bool is_short, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores an automaton over the bytes of the words that a regular expression matches.
::mata::ffi::Status regex_to_nfa(::mata::ffi::Text pattern, ::mata::ffi::RegexOptions options, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> pattern$(::std::move(pattern));
  ::rust::ManuallyDrop<::mata::ffi::RegexOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$regex_to_nfa(&pattern$.value, &options$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Writes a regular expression of an automaton to `output`, which takes longer if it should be a short one.
//
// The symbols are the characters that `names` names, or code points without an alphabet.
::mata::ffi::Status write_regex(::mata::ffi::Automaton const &automaton, bool is_short, ::mata::ffi::RegexSyntax syntax, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$write_regex(automaton, is_short, syntax, names, output, &return$.value);
  return ::std::move(return$.value);
}

// Does the same for an automaton over intervals of code points in the syntax of RE2.
::mata::ffi::Status write_regex(::mata::ffi::IntervalNfa const &automaton, bool is_short, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_write_regex(automaton, is_short, output, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
