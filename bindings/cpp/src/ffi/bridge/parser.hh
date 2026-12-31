// Made from bindings/cpp/mata-cpp/src/parser.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../parser.hh"
#include "../text.hh"
#include <cstddef>
#include <cstdint>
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

#if __cplusplus >= 201402L
#define CXX_DEFAULT_VALUE(value) = value
#else
#define CXX_DEFAULT_VALUE(value)
#endif

namespace mata {
  namespace ffi {
    struct SectionKey;
    struct LineToken;
    struct LineBlock;
    struct NamedTransition;
    struct AutomatonParts;
    enum class BitvectorRoute : ::std::uint8_t;
    using SymbolReader = ::mata::ffi::SymbolReader;
    using StateNames = ::mata::ffi::StateNames;
    using SectionHeader = ::mata::ffi::SectionHeader;
    using SectionBody = ::mata::ffi::SectionBody;
    using NamedTransitions = ::mata::ffi::NamedTransitions;
    using SectionStore = ::mata::ffi::SectionStore;
    struct BitvectorReader;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$SectionKey
#define CXXBRIDGE1_STRUCT_mata$ffi$SectionKey
// A key of a section with its values.
struct SectionKey final {
  // The key.
  ::mata::ffi::Text key;
  // The values.
  ::mata::ffi::TextList values;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$SectionKey

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$LineToken
#define CXXBRIDGE1_STRUCT_mata$ffi$LineToken
// A token of a line.
struct LineToken final {
  // The name that the token stands for.
  ::mata::ffi::Text name;
  // Whether the token was in quotes.
  bool is_quoted CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$LineToken

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$LineBlock
#define CXXBRIDGE1_STRUCT_mata$ffi$LineBlock
// Lines of the body of a section.
struct LineBlock final {
  // The tokens of all the lines.
  ::mata::ffi::LineTokenList tokens;
  // Where the tokens of each line end.
  ::mata::ffi::SizeList ends;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$LineBlock

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$NamedTransition
#define CXXBRIDGE1_STRUCT_mata$ffi$NamedTransition
// A transition between states given by their names.
struct NamedTransition final {
  // The source.
  ::mata::ffi::Text source;
  // The name of the symbol.
  ::mata::ffi::Text symbol;
  // The target.
  ::mata::ffi::Text target;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$NamedTransition

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$AutomatonParts
#define CXXBRIDGE1_STRUCT_mata$ffi$AutomatonParts
// The parts of an automaton other than its transitions by their names, in the order in which the states get their
// numbers.
struct AutomatonParts final {
  // The initial states.
  ::mata::ffi::TextList initial;
  // Final states.
  ::mata::ffi::TextList finals;
  // The levels of the states of a transducer, such as `q0:1`.
  ::mata::ffi::TextList levels;
  // Whether `num_levels` has to give the number of levels of a transducer.
  bool counts_levels CXX_DEFAULT_VALUE(false);
  // The numbers of levels, of which there should be one.
  ::mata::ffi::TextList num_levels;
  // More final states, by a formula in postfix order. It can be empty.
  ::mata::ffi::FormulaNodeList final_formula;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$AutomatonParts

#ifndef CXXBRIDGE1_ENUM_mata$ffi$BitvectorRoute
#define CXXBRIDGE1_ENUM_mata$ffi$BitvectorRoute
// How a reader took a text.
enum class BitvectorRoute : ::std::uint8_t {
  // The text is not a single NFA with vectors of bits as symbols. Nothing of it is kept.
  Rejected = 0,
  // Straight from the text.
  Fast = 1,
  // Through the intermediate form of the automaton.
  General = 2,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$BitvectorRoute

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$BitvectorReader
#define CXXBRIDGE1_STRUCT_mata$ffi$BitvectorReader
// Reads several NFAs with vectors of bits as symbols, which share the minterms.
struct BitvectorReader final : public ::rust::Opaque {
  // Reads the only NFA in a text and stores how it was read.
  ::mata::ffi::Status add(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::BitvectorRoute &route) noexcept;

  // Splits the vectors into minterms. The automata read so far then come one by one from `next`.
  ::mata::ffi::Status finish() noexcept;

  // Stores the next automaton if there is one.
  ::mata::ffi::Status next(::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept;

  ~BitvectorReader() = delete;

private:
  friend ::rust::layout;
  struct layout {
    static ::std::size_t size() noexcept;
    static ::std::size_t align() noexcept;
  };
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$BitvectorReader

// Stores a name as a token of the `.mata` format, in quotes if it needs them.
::mata::ffi::Status quote_name(::mata::ffi::Text name, ::mata::ffi::TextBuffer &token) noexcept;

// Reads an NFA.
::mata::ffi::Status read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept;

// Reads an NFA with plain transitions. Any other text, also a malformed one, sets `is_read` to false and stores
// nothing.
::mata::ffi::Status read_explicit_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, bool &is_read) noexcept;

// Reads a transducer.
::mata::ffi::Status nft_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels) noexcept;

// Reads a transducer with plain transitions. Any other text, also a malformed one, sets `is_read` to false and
// stores nothing.
::mata::ffi::Status nft_read_explicit_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels, bool &is_read) noexcept;

// Reads an automaton over intervals.
::mata::ffi::Status read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton) noexcept;

// Reads a transducer over intervals.
::mata::ffi::Status nft_read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels) noexcept;

// Builds an NFA.
::mata::ffi::Status build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept;

// Builds a transducer.
::mata::ffi::Status nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels) noexcept;

// Builds an automaton over intervals, where the symbols are labels, and without the levels.
::mata::ffi::Status build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton) noexcept;

// Builds a transducer over intervals, where the symbols are labels.
::mata::ffi::Status nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels) noexcept;

// Makes a reader without automata.
::rust::Box<::mata::ffi::BitvectorReader> new_bitvector_reader() noexcept;

// Stores all lines with a token of a text and how much of the text was read.
//
// Unless `reads_all`, only the first section is read.
::mata::ffi::Status read_sections(::mata::ffi::Text text, bool keeps_quotes, bool reads_all, ::mata::ffi::SectionStore &sections, ::std::size_t &num_read) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
#pragma GCC diagnostic pop
