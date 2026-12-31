// Made from bindings/cpp/mata-cpp/src/words.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include <cstddef>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Weffc++"
namespace rust {
inline namespace cxxbridge1 {
// #include "rust/cxx.h"

#ifndef CXXBRIDGE1_RUST_BOX
#define CXXBRIDGE1_RUST_BOX
template <typename T>
class Box final {
public:
  using element_type = T;
  using const_pointer =
      typename std::add_pointer<typename std::add_const<T>::type>::type;
  using pointer = typename std::add_pointer<T>::type;

  Box() = delete;
  Box(Box &&) noexcept;
  ~Box() noexcept;

  explicit Box(const T &);
  explicit Box(T &&);

  Box &operator=(Box &&) & noexcept;

  const T *operator->() const noexcept;
  const T &operator*() const noexcept;
  T *operator->() noexcept;
  T &operator*() noexcept;

  template <typename... Fields>
  static Box in_place(Fields &&...);

  void swap(Box &) noexcept;

  static Box from_raw(T *) noexcept;

  T *into_raw() noexcept;

  /* Deprecated */ using value_type = element_type;

private:
  class uninit;
  class allocation;
  Box(uninit) noexcept;
  void drop() noexcept;

  friend void swap(Box &lhs, Box &rhs) noexcept { lhs.swap(rhs); }

  T *ptr;
};

template <typename T>
class Box<T>::uninit {};

template <typename T>
class Box<T>::allocation {
  static T *alloc() noexcept;
  static void dealloc(T *) noexcept;

public:
  allocation() noexcept : ptr(alloc()) {}
  ~allocation() noexcept {
    if (this->ptr) {
      dealloc(this->ptr);
    }
  }
  T *ptr;
};

template <typename T>
Box<T>::Box(Box &&other) noexcept : ptr(other.ptr) {
  other.ptr = nullptr;
}

template <typename T>
Box<T>::Box(const T &val) {
  allocation alloc;
  ::new (alloc.ptr) T(val);
  this->ptr = alloc.ptr;
  alloc.ptr = nullptr;
}

template <typename T>
Box<T>::Box(T &&val) {
  allocation alloc;
  ::new (alloc.ptr) T(std::move(val));
  this->ptr = alloc.ptr;
  alloc.ptr = nullptr;
}

template <typename T>
Box<T>::~Box() noexcept {
  if (this->ptr) {
    this->drop();
  }
}

template <typename T>
Box<T> &Box<T>::operator=(Box &&other) & noexcept {
  if (this->ptr) {
    this->drop();
  }
  this->ptr = other.ptr;
  other.ptr = nullptr;
  return *this;
}

template <typename T>
const T *Box<T>::operator->() const noexcept {
  return this->ptr;
}

template <typename T>
const T &Box<T>::operator*() const noexcept {
  return *this->ptr;
}

template <typename T>
T *Box<T>::operator->() noexcept {
  return this->ptr;
}

template <typename T>
T &Box<T>::operator*() noexcept {
  return *this->ptr;
}

template <typename T>
template <typename... Fields>
Box<T> Box<T>::in_place(Fields &&...fields) {
  allocation alloc;
  auto ptr = alloc.ptr;
  ::new (ptr) T{std::forward<Fields>(fields)...};
  alloc.ptr = nullptr;
  return from_raw(ptr);
}

template <typename T>
void Box<T>::swap(Box &rhs) noexcept {
  using std::swap;
  swap(this->ptr, rhs.ptr);
}

template <typename T>
Box<T> Box<T>::from_raw(T *raw) noexcept {
  Box box = uninit{};
  box.ptr = raw;
  return box;
}

template <typename T>
T *Box<T>::into_raw() noexcept {
  T *raw = this->ptr;
  this->ptr = nullptr;
  return raw;
}

template <typename T>
Box<T>::Box(uninit) noexcept {}
#endif // CXXBRIDGE1_RUST_BOX

#ifndef CXXBRIDGE1_RUST_OPAQUE
#define CXXBRIDGE1_RUST_OPAQUE
class Opaque {
public:
  Opaque() = delete;
  Opaque(const Opaque &) = delete;
  ~Opaque() = delete;
};
#endif // CXXBRIDGE1_RUST_OPAQUE

#ifndef CXXBRIDGE1_IS_COMPLETE
#define CXXBRIDGE1_IS_COMPLETE
namespace detail {
namespace {
template <typename T, typename = std::size_t>
struct is_complete : std::false_type {};
template <typename T>
struct is_complete<T, decltype(sizeof(T))> : std::true_type {};
} // namespace
} // namespace detail
#endif // CXXBRIDGE1_IS_COMPLETE

#ifndef CXXBRIDGE1_LAYOUT
#define CXXBRIDGE1_LAYOUT
class layout {
  template <typename T>
  friend std::size_t size_of();
  template <typename T>
  friend std::size_t align_of();
  template <typename T>
  static typename std::enable_if<std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_size_of() {
    return T::layout::size();
  }
  template <typename T>
  static typename std::enable_if<!std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_size_of() {
    return sizeof(T);
  }
  template <typename T>
  static
      typename std::enable_if<detail::is_complete<T>::value, std::size_t>::type
      size_of() {
    return do_size_of<T>();
  }
  template <typename T>
  static typename std::enable_if<std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_align_of() {
    return T::layout::align();
  }
  template <typename T>
  static typename std::enable_if<!std::is_base_of<Opaque, T>::value,
                                 std::size_t>::type
  do_align_of() {
    return alignof(T);
  }
  template <typename T>
  static
      typename std::enable_if<detail::is_complete<T>::value, std::size_t>::type
      align_of() {
    return do_align_of<T>();
  }
};

template <typename T>
std::size_t size_of() {
  return layout::size_of<T>();
}

template <typename T>
std::size_t align_of() {
  return layout::align_of<T>();
}
#endif // CXXBRIDGE1_LAYOUT
} // namespace cxxbridge1
} // namespace rust

namespace mata {
  namespace ffi {
    using LengthSet = ::mata::ffi::LengthSet;
    struct AcceptedWords;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$AcceptedWords
#define CXXBRIDGE1_STRUCT_mata$ffi$AcceptedWords
// A walk over words that an automaton or a transducer accepts.
struct AcceptedWords final : public ::rust::Opaque {
  // Starts a walk over the accepted words of at most `max_len` symbols.
  //
  // If `is_sorted` is set, the words come in the order of a dictionary, otherwise the shorter ones come first.
  ::mata::ffi::Status start_all(::mata::ffi::Automaton const &automaton, ::std::size_t max_len, bool is_sorted) noexcept;

  // Starts a walk over the shortest accepted words, which come in the order of a dictionary.
  ::mata::ffi::Status start_shortest(::mata::ffi::Automaton const &automaton) noexcept;

  // Starts a walk over the shortest words that lead from one of `states` to a final state.
  //
  // `distances` has the length of a shortest word for each state of the automaton. States without an entry are
  // left out.
  ::mata::ffi::Status start_shortest_from(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::mata::ffi::StateList distances) noexcept;

  // Starts a walk over the longest accepted words, which come in the order of a dictionary, or over none if there
  // are words of any length. The last argument says which it is.
  ::mata::ffi::Status start_longest(::mata::ffi::Automaton const &automaton, bool &is_bounded) noexcept;

  // Starts a walk over the words of the accepting runs with at most `max_transitions` transitions, in the same
  // orders as `start_all`.
  ::mata::ffi::Status start_nft(::mata::ffi::Nft const &nft, ::std::size_t max_transitions, ::mata::nft::JumpMode mode, bool is_sorted) noexcept;

  // Stores the next word, and whether there is any.
  //
  // The call fails once a walk over the words of a transducer comes to a jump in the mode `NoJump`, and at the end
  // if a word was left out because it has too many symbols.
  ::mata::ffi::Status next(::mata::ffi::Word &word, bool &is_found) noexcept;

  ~AcceptedWords() = delete;

private:
  friend ::rust::layout;
  struct layout {
    static ::std::size_t size() noexcept;
    static ::std::size_t align() noexcept;
  };
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$AcceptedWords

// Stores some accepted word if there is any.
::mata::ffi::Status find_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status find_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

// Stores an accepted word that is as short as possible if there is any. The symbols that are left out do not count
// for its length.
::mata::ffi::Status find_shortest_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status find_shortest_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept;

// Stores some word over `symbols` that is not accepted if there is any. The symbols are sorted, but intervals can be
// in any order.
::mata::ffi::Status find_rejected_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status find_rejected_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::FoundWord &word) noexcept;

// A walk over no words. The functions whose names begin with `start` make another one of it.
::rust::Box<::mata::ffi::AcceptedWords> no_words() noexcept;

// Stores whether the automaton accepts the empty word and no other one.
::mata::ffi::Status accepts_only_empty_word(::mata::ffi::Automaton const &automaton, bool &accepts_only_empty_word) noexcept;

::mata::ffi::Status accepts_only_empty_word(::mata::ffi::IntervalNfa const &automaton, bool &accepts_only_empty_word) noexcept;

// Adds the lengths of all accepted words.
::mata::ffi::Status word_lengths(::mata::ffi::Automaton const &automaton, ::mata::ffi::LengthSet &lengths) noexcept;

::mata::ffi::Status word_lengths(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::LengthSet &lengths) noexcept;

// Stores the symbols that are accepted as a word, sorted.
::mata::ffi::Status accepted_symbols(::mata::ffi::Automaton const &automaton, ::mata::ffi::Word &symbols) noexcept;

// Stores the symbols that are accepted as a word, as sorted intervals.
::mata::ffi::Status accepted_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols) noexcept;

// Stores words that the transducer accepts together if there are any, one after the other. There is one for each
// level, and it has the length that `lengths` has for the level.
//
// The call fails if there is not one length for each level, if the transducer has jumps or if the lengths are too
// large.
::mata::ffi::Status nft_words_of_lengths(::mata::ffi::Nft const &nft, ::mata::ffi::LengthList lengths, ::mata::ffi::FoundWord &words) noexcept;

// Stores the bytes of the UTF-8 encoding of the code points in `word`.
::mata::ffi::Status encode_word(::mata::ffi::SymbolList word, ::mata::ffi::Word &encoded) noexcept;

// Stores the code points whose UTF-8 encoding is in `word`.
::mata::ffi::Status decode_word(::mata::ffi::SymbolList word, ::mata::ffi::Word &decoded) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
#pragma GCC diagnostic pop
