// Made from bindings/cpp/mata-cpp/src/formulas.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../formulas.hh"
#include "../parser.hh"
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
    enum class FormulaNodeKind : ::std::uint8_t;
    struct FormulaNode;
    struct AutomatonHeader;
    struct ListedNames;
    using AlphabetType = ::mata::ffi::AlphabetType;
    using AutomatonType = ::mata::ffi::AutomatonType;
    using Naming = ::mata::ffi::Naming;
    using IntermediateStore = ::mata::ffi::IntermediateStore;
    using BddBuffer = ::mata::ffi::BddBuffer;
    using MintermPartition = ::mata::ffi::MintermPartition;
    struct Bdds;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$FormulaNodeKind
#define CXXBRIDGE1_ENUM_mata$ffi$FormulaNodeKind
// What a node of a formula in postfix order is.
enum class FormulaNodeKind : ::std::uint8_t {
  // A state.
  State = 0,
  // A node of an alternating automaton.
  Node = 1,
  // A symbol.
  Symbol = 2,
  // The constant that is always true.
  True = 3,
  // The constant that is always false.
  False = 4,
  // The negation of the formula before the node.
  Not = 5,
  // The conjunction of the two formulas before the node.
  And = 6,
  // The disjunction of the two formulas before the node.
  Or = 7,
  // An opening parenthesis. It is a part of no formula, but it can stand where the source of a transition should
  // be.
  Opening = 8,
  // A closing parenthesis, which can stand there too.
  Closing = 9,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$FormulaNodeKind

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$FormulaNode
#define CXXBRIDGE1_STRUCT_mata$ffi$FormulaNode
// A node of a formula.
struct FormulaNode final {
  // The name of a state, a node or a symbol with its marker, otherwise anything.
  ::mata::ffi::Text name;
  // What the node is.
  ::mata::ffi::FormulaNodeKind kind;
  // Whether the name has a marker, which is its first character.
  bool is_marked CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$FormulaNode

static_assert(::std::is_enum<AutomatonType>::value, "expected enum");
static_assert(sizeof(AutomatonType) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(AutomatonType::Nfa) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(AutomatonType::Nft) == 1, "disagrees with the value in #[cxx::bridge]");

static_assert(::std::is_enum<AlphabetType>::value, "expected enum");
static_assert(sizeof(AlphabetType) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(AlphabetType::Explicit) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(AlphabetType::Bitvector) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(AlphabetType::Class) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(AlphabetType::Intervals) == 3, "disagrees with the value in #[cxx::bridge]");

static_assert(::std::is_enum<Naming>::value, "expected enum");
static_assert(sizeof(Naming) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(Naming::Auto) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(Naming::Marked) == 1, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(Naming::Enum) == 2, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(Naming::Chars) == 3, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(Naming::Utf) == 4, "disagrees with the value in #[cxx::bridge]");

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$AutomatonHeader
#define CXXBRIDGE1_STRUCT_mata$ffi$AutomatonHeader
// What an automaton is and how its names are recognized.
struct AutomatonHeader final {
  // The kind of the automaton.
  ::mata::ffi::AutomatonType kind;
  // What the symbols are.
  ::mata::ffi::AlphabetType alphabet;
  // How the names of states are recognized.
  ::mata::ffi::Naming states;
  // How the names of symbols are recognized.
  ::mata::ffi::Naming symbols;
  // How the names of nodes are recognized.
  ::mata::ffi::Naming nodes;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$AutomatonHeader

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$ListedNames
#define CXXBRIDGE1_STRUCT_mata$ffi$ListedNames
// The names that are listed as those of states, symbols and nodes.
struct ListedNames final {
  // The states.
  ::mata::ffi::TextList states;
  // The symbols.
  ::mata::ffi::TextList symbols;
  // The nodes.
  ::mata::ffi::TextList nodes;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$ListedNames

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$Bdds
#define CXXBRIDGE1_STRUCT_mata$ffi$Bdds
// Owns the nodes of diagrams, creates their variables and knows the variables of symbols.
struct Bdds final : public ::rust::Opaque {
  // Stores a new variable, ordered below all others.
  ::mata::ffi::Status new_var(::mata::ffi::Bdd &variable) noexcept;

  // Stores the conjunction of two functions.
  ::mata::ffi::Status conjunction(::mata::ffi::Bdd lhs, ::mata::ffi::Bdd rhs, ::mata::ffi::Bdd &conjunction) noexcept;

  // Stores whether the function `lhs` implies `rhs`.
  ::mata::ffi::Status is_subset(::mata::ffi::Bdd lhs, ::mata::ffi::Bdd rhs, bool &is_subset) noexcept;

  // Stores the number of nodes of a diagram, the constant one included.
  ::mata::ffi::Status num_nodes(::mata::ffi::Bdd bdd, ::std::size_t &num_nodes) noexcept;

  // Stores the value of a function for the values of the variables in `assignment`.
  ::mata::ffi::Status is_satisfied(::mata::ffi::Bdd bdd, ::mata::ffi::BoolList assignment, bool &is_satisfied) noexcept;

  // Splits all vectors into the minterms of the functions `sources`.
  ::mata::ffi::Status partition(::mata::ffi::BddList sources, ::mata::ffi::MintermPartition &partition) noexcept;

  // Stores the variable of the symbol `name`, a new one if the name is new.
  ::mata::ffi::Status symbol(::mata::ffi::Text name, ::mata::ffi::Bdd &variable) noexcept;

  // Stores the functions of formulas, whose nodes in postfix order stand one after another in `nodes` up to their
  // `ends`. Their names are those of symbols, and new ones get variables from left to right.
  ::mata::ffi::Status formulas(::mata::ffi::FormulaNodeList nodes, ::mata::ffi::SizeList ends, ::mata::ffi::BddBuffer &functions) noexcept;

  // Stores how many symbols and formulas are known.
  void checkpoint(::std::size_t &num_symbols, ::std::size_t &num_formulas) const noexcept;

  // Forgets all symbols and formulas but the first ones. The names of these symbols get new variables later.
  void rollback(::std::size_t num_symbols, ::std::size_t num_formulas) noexcept;

  ~Bdds() = delete;

private:
  friend ::rust::layout;
  struct layout {
    static ::std::size_t size() noexcept;
    static ::std::size_t align() noexcept;
  };
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$Bdds

// Reads what is in the type and the keys of a section into an automaton.
::mata::ffi::Status read_automaton_header(::mata::ffi::SectionHeader const &section, ::mata::ffi::IntermediateStore &automaton) noexcept;

// Reads the transitions on the lines of a section into an automaton.
::mata::ffi::Status read_transitions(::mata::ffi::AutomatonHeader header, ::mata::ffi::ListedNames listed, ::mata::ffi::SectionBody &lines, ::mata::ffi::IntermediateStore &automaton) noexcept;

// Makes a manager without variables.
::rust::Box<::mata::ffi::Bdds> new_bdds() noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
#pragma GCC diagnostic pop
