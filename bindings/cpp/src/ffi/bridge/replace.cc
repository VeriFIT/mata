// Made from bindings/cpp/mata-cpp/src/replace.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include "mata/applications/strings.hh"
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as a field of `IntervalReplacement` or argument of `check_replace_alphabet` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `nft_replace_symbol`, `interval_nft_replace_symbol`, `nft_replace_word` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as a field of `Replacement`, `IntervalReplacement` or argument of `nft_replace_word`, `interval_nft_replace_word`, `nft_identity` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$nft_replace_symbol(::mata::ffi::Replacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_replace_symbol(::mata::ffi::IntervalReplacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_replace_word(::mata::ffi::Replacement const &replacement, ::mata::ffi::SymbolList *word, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_replace_word(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::SymbolList *word, ::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_replace_language(::mata::ffi::Replacement const &replacement, ::mata::ffi::Automaton &language, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_replace_language(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::IntervalNfa &language, ::mata::ffi::IntervalNft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$check_replace_alphabet(::mata::ffi::IntervalList *alphabet, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_identity(::mata::ffi::SymbolList *symbols, ::std::size_t num_levels, ::mata::ffi::Nft &nft, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$stop_at_finals(::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores the transducer that replaces `symbol`. The call fails if the alphabet does not have it.
::mata::ffi::Status nft_replace_symbol(::mata::ffi::Replacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_replace_symbol(replacement, symbol, nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_replace_symbol(::mata::ffi::IntervalReplacement const &replacement, ::std::uint32_t symbol, ::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_replace_symbol(replacement, symbol, nft, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that replaces `word`.
::mata::ffi::Status nft_replace_word(::mata::ffi::Replacement const &replacement, ::mata::ffi::SymbolList word, ::mata::ffi::Nft &nft) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_replace_word(replacement, &word$.value, nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_replace_word(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::SymbolList word, ::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_replace_word(replacement, &word$.value, nft, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that replaces the words of `language`, which is left empty.
::mata::ffi::Status nft_replace_language(::mata::ffi::Replacement const &replacement, ::mata::ffi::Automaton &language, ::mata::ffi::Nft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_replace_language(replacement, language, nft, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_replace_language(::mata::ffi::IntervalReplacement const &replacement, ::mata::ffi::IntervalNfa &language, ::mata::ffi::IntervalNft &nft) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_replace_language(replacement, language, nft, &return$.value);
  return ::std::move(return$.value);
}

// Fails unless the items of `alphabet` are sorted disjoint intervals of ordinary symbols.
::mata::ffi::Status check_replace_alphabet(::mata::ffi::IntervalList alphabet) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> alphabet$(::std::move(alphabet));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$check_replace_alphabet(&alphabet$.value, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that relates each word over `symbols` to itself on all `num_levels` tapes.
::mata::ffi::Status nft_identity(::mata::ffi::SymbolList symbols, ::std::size_t num_levels, ::mata::ffi::Nft &nft) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_identity(&symbols$.value, num_levels, nft, &return$.value);
  return ::std::move(return$.value);
}

// Removes the transitions that leave final states.
::mata::ffi::Status stop_at_finals(::mata::ffi::Automaton &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$stop_at_finals(automaton, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
