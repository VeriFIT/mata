// Made from bindings/cpp/mata-cpp/src/formulas.rs by the test `bridges` of that crate. Do not edit.
#include "../formulas.hh"
#include "../parser.hh"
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

namespace {
template <typename T>
struct IsRelocatableOrArray : IsRelocatable<T> {};
template <typename T, ::std::size_t N>
struct IsRelocatableOrArray<T[N]> : IsRelocatableOrArray<T> {};
} // namespace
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::Bdd>::value,
    "type mata::ffi::Bdd should be trivially move constructible and trivially destructible in C++ to be used as an argument of `conjunction`, `is_subset`, `num_nodes` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::BddList>::value,
    "type mata::ffi::BddList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign_bdds`, `set_minterms`, `partition` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::BoolList>::value,
    "type mata::ffi::BoolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `is_satisfied` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::FormulaNodeList>::value,
    "type mata::ffi::FormulaNodeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `set_initial`, `set_final`, `add_transitions` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `add_transitions`, `add_source`, `formulas` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `read_automaton_header`, `read_transitions`, `new_var` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as a field of `FormulaNode` or argument of `add_level`, `symbol` in Rust");
static_assert(
    ::rust::IsRelocatableOrArray<::mata::ffi::TextList>::value,
    "type mata::ffi::TextList should be trivially move constructible and trivially destructible in C++ to be used as a field of `ListedNames` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$IntermediateStore$set_header(::mata::ffi::IntermediateStore &self, ::mata::ffi::AutomatonHeader header) noexcept {
  void (::mata::ffi::IntermediateStore::*set_header$)(::mata::ffi::AutomatonHeader) = &::mata::ffi::IntermediateStore::set_header;
  (self.*set_header$)(header);
}

bool mata$ffi$cxxbridge1$206$IntermediateStore$set_initial(::mata::ffi::IntermediateStore &self, ::mata::ffi::FormulaNodeList *formula) noexcept {
  bool (::mata::ffi::IntermediateStore::*set_initial$)(::mata::ffi::FormulaNodeList) = &::mata::ffi::IntermediateStore::set_initial;
  return (self.*set_initial$)(::std::move(*formula));
}

bool mata$ffi$cxxbridge1$206$IntermediateStore$set_final(::mata::ffi::IntermediateStore &self, ::mata::ffi::FormulaNodeList *formula) noexcept {
  bool (::mata::ffi::IntermediateStore::*set_final$)(::mata::ffi::FormulaNodeList) = &::mata::ffi::IntermediateStore::set_final;
  return (self.*set_final$)(::std::move(*formula));
}

bool mata$ffi$cxxbridge1$206$IntermediateStore$add_level(::mata::ffi::IntermediateStore &self, ::mata::ffi::Text *level) noexcept {
  bool (::mata::ffi::IntermediateStore::*add_level$)(::mata::ffi::Text) = &::mata::ffi::IntermediateStore::add_level;
  return (self.*add_level$)(::std::move(*level));
}

bool mata$ffi$cxxbridge1$206$IntermediateStore$add_transitions(::mata::ffi::IntermediateStore &self, ::mata::ffi::FormulaNodeList *nodes, ::mata::ffi::SizeList *ends) noexcept {
  bool (::mata::ffi::IntermediateStore::*add_transitions$)(::mata::ffi::FormulaNodeList, ::mata::ffi::SizeList) = &::mata::ffi::IntermediateStore::add_transitions;
  return (self.*add_transitions$)(::std::move(*nodes), ::std::move(*ends));
}

void mata$ffi$cxxbridge1$206$assign_bdds(::mata::ffi::BddBuffer &buffer, ::mata::ffi::BddList *bdds) noexcept {
  void (*assign_bdds$)(::mata::ffi::BddBuffer &, ::mata::ffi::BddList) = ::mata::ffi::assign_bdds;
  assign_bdds$(buffer, ::std::move(*bdds));
}

void mata$ffi$cxxbridge1$206$MintermPartition$set_minterms(::mata::ffi::MintermPartition &self, ::mata::ffi::BddList *minterms) noexcept {
  void (::mata::ffi::MintermPartition::*set_minterms$)(::mata::ffi::BddList) = &::mata::ffi::MintermPartition::set_minterms;
  (self.*set_minterms$)(::std::move(*minterms));
}

void mata$ffi$cxxbridge1$206$MintermPartition$add_source(::mata::ffi::MintermPartition &self, ::mata::ffi::SizeList *minterms) noexcept {
  void (::mata::ffi::MintermPartition::*add_source$)(::mata::ffi::SizeList) = &::mata::ffi::MintermPartition::add_source;
  (self.*add_source$)(::std::move(*minterms));
}

void mata$ffi$cxxbridge1$206$read_automaton_header(::mata::ffi::SectionHeader const &section, ::mata::ffi::IntermediateStore &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_transitions(::mata::ffi::AutomatonHeader header, ::mata::ffi::ListedNames *listed, ::mata::ffi::SectionBody &lines, ::mata::ffi::IntermediateStore &automaton, ::mata::ffi::Status *return$) noexcept;
::std::size_t mata$ffi$cxxbridge1$206$Bdds$operator$sizeof() noexcept;
::std::size_t mata$ffi$cxxbridge1$206$Bdds$operator$alignof() noexcept;

::mata::ffi::Bdds *mata$ffi$cxxbridge1$206$new_bdds() noexcept;

void mata$ffi$cxxbridge1$206$Bdds$new_var(::mata::ffi::Bdds &self, ::mata::ffi::Bdd &variable, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$conjunction(::mata::ffi::Bdds &self, ::mata::ffi::Bdd *lhs, ::mata::ffi::Bdd *rhs, ::mata::ffi::Bdd &conjunction, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$is_subset(::mata::ffi::Bdds &self, ::mata::ffi::Bdd *lhs, ::mata::ffi::Bdd *rhs, bool &is_subset, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$num_nodes(::mata::ffi::Bdds &self, ::mata::ffi::Bdd *bdd, ::std::size_t &num_nodes, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$is_satisfied(::mata::ffi::Bdds &self, ::mata::ffi::Bdd *bdd, ::mata::ffi::BoolList *assignment, bool &is_satisfied, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$partition(::mata::ffi::Bdds &self, ::mata::ffi::BddList *sources, ::mata::ffi::MintermPartition &partition, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$symbol(::mata::ffi::Bdds &self, ::mata::ffi::Text *name, ::mata::ffi::Bdd &variable, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$formulas(::mata::ffi::Bdds &self, ::mata::ffi::FormulaNodeList *nodes, ::mata::ffi::SizeList *ends, ::mata::ffi::BddBuffer &functions, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$checkpoint(::mata::ffi::Bdds const &self, ::std::size_t &num_symbols, ::std::size_t &num_formulas) noexcept;

void mata$ffi$cxxbridge1$206$Bdds$rollback(::mata::ffi::Bdds &self, ::std::size_t num_symbols, ::std::size_t num_formulas) noexcept;
} // extern "C"

// Reads what is in the type and the keys of a section into an automaton.
::mata::ffi::Status read_automaton_header(::mata::ffi::SectionHeader const &section, ::mata::ffi::IntermediateStore &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_automaton_header(section, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Reads the transitions on the lines of a section into an automaton.
::mata::ffi::Status read_transitions(::mata::ffi::AutomatonHeader header, ::mata::ffi::ListedNames listed, ::mata::ffi::SectionBody &lines, ::mata::ffi::IntermediateStore &automaton) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ListedNames> listed$(::std::move(listed));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_transitions(header, &listed$.value, lines, automaton, &return$.value);
  return ::std::move(return$.value);
}

::std::size_t Bdds::layout::size() noexcept {
  return mata$ffi$cxxbridge1$206$Bdds$operator$sizeof();
}

::std::size_t Bdds::layout::align() noexcept {
  return mata$ffi$cxxbridge1$206$Bdds$operator$alignof();
}

// Makes a manager without variables.
::rust::Box<::mata::ffi::Bdds> new_bdds() noexcept {
  return ::rust::Box<::mata::ffi::Bdds>::from_raw(mata$ffi$cxxbridge1$206$new_bdds());
}

::mata::ffi::Status Bdds::new_var(::mata::ffi::Bdd &variable) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$new_var(*this, variable, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::conjunction(::mata::ffi::Bdd lhs, ::mata::ffi::Bdd rhs, ::mata::ffi::Bdd &conjunction) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Bdd> lhs$(::std::move(lhs));
  ::rust::ManuallyDrop<::mata::ffi::Bdd> rhs$(::std::move(rhs));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$conjunction(*this, &lhs$.value, &rhs$.value, conjunction, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::is_subset(::mata::ffi::Bdd lhs, ::mata::ffi::Bdd rhs, bool &is_subset) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Bdd> lhs$(::std::move(lhs));
  ::rust::ManuallyDrop<::mata::ffi::Bdd> rhs$(::std::move(rhs));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$is_subset(*this, &lhs$.value, &rhs$.value, is_subset, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::num_nodes(::mata::ffi::Bdd bdd, ::std::size_t &num_nodes) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Bdd> bdd$(::std::move(bdd));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$num_nodes(*this, &bdd$.value, num_nodes, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::is_satisfied(::mata::ffi::Bdd bdd, ::mata::ffi::BoolList assignment, bool &is_satisfied) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Bdd> bdd$(::std::move(bdd));
  ::rust::ManuallyDrop<::mata::ffi::BoolList> assignment$(::std::move(assignment));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$is_satisfied(*this, &bdd$.value, &assignment$.value, is_satisfied, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::partition(::mata::ffi::BddList sources, ::mata::ffi::MintermPartition &partition) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::BddList> sources$(::std::move(sources));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$partition(*this, &sources$.value, partition, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::symbol(::mata::ffi::Text name, ::mata::ffi::Bdd &variable) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> name$(::std::move(name));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$symbol(*this, &name$.value, variable, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status Bdds::formulas(::mata::ffi::FormulaNodeList nodes, ::mata::ffi::SizeList ends, ::mata::ffi::BddBuffer &functions) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::FormulaNodeList> nodes$(::std::move(nodes));
  ::rust::ManuallyDrop<::mata::ffi::SizeList> ends$(::std::move(ends));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$Bdds$formulas(*this, &nodes$.value, &ends$.value, functions, &return$.value);
  return ::std::move(return$.value);
}

void Bdds::checkpoint(::std::size_t &num_symbols, ::std::size_t &num_formulas) const noexcept {
  mata$ffi$cxxbridge1$206$Bdds$checkpoint(*this, num_symbols, num_formulas);
}

void Bdds::rollback(::std::size_t num_symbols, ::std::size_t num_formulas) noexcept {
  mata$ffi$cxxbridge1$206$Bdds$rollback(*this, num_symbols, num_formulas);
}
} // namespace ffi
} // namespace mata

extern "C" {
::mata::ffi::Bdds *cxxbridge1$box$mata$ffi$Bdds$alloc() noexcept;
void cxxbridge1$box$mata$ffi$Bdds$dealloc(::mata::ffi::Bdds *) noexcept;
void cxxbridge1$box$mata$ffi$Bdds$drop(::rust::Box<::mata::ffi::Bdds> *ptr) noexcept;
} // extern "C"

namespace rust {
inline namespace cxxbridge1 {
template <>
::mata::ffi::Bdds *Box<::mata::ffi::Bdds>::allocation::alloc() noexcept {
  return cxxbridge1$box$mata$ffi$Bdds$alloc();
}
template <>
void Box<::mata::ffi::Bdds>::allocation::dealloc(::mata::ffi::Bdds *ptr) noexcept {
  cxxbridge1$box$mata$ffi$Bdds$dealloc(ptr);
}
template <>
void Box<::mata::ffi::Bdds>::drop() noexcept {
  cxxbridge1$box$mata$ffi$Bdds$drop(this);
}
} // namespace cxxbridge1
} // namespace rust
#pragma GCC diagnostic pop
