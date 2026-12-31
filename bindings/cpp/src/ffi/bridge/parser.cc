// Made from bindings/cpp/mata-cpp/src/parser.rs by the test `bridges` of that crate. Do not edit.
#include "../parser.hh"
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatableOrArray<::mata::ffi::FormulaNodeList>::value,
    "type mata::ffi::FormulaNodeList should be trivially move constructible and trivially destructible in C++ to be used as a field of `AutomatonParts` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Level>::value,
    "type mata::ffi::Level should be trivially move constructible and trivially destructible in C++ to be used as an argument of `find_symbol` in Rust");
static_assert(
    ::rust::IsRelocatableOrArray<::mata::ffi::LineTokenList>::value,
    "type mata::ffi::LineTokenList should be trivially move constructible and trivially destructible in C++ to be used as a field of `LineBlock` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::NamedTransitionList>::value,
    "type mata::ffi::NamedTransitionList should be trivially move constructible and trivially destructible in C++ to be used as a return value of `next_block` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SectionKeyList>::value,
    "type mata::ffi::SectionKeyList should be trivially move constructible and trivially destructible in C++ to be used as a return value of `keys` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as a field of `LineBlock` or argument of `add` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `add` or return value of `given_states` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `store_quoted_name`, `read_mata`, `read_explicit_mata` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as a field of `SectionKey`, `LineToken`, `NamedTransition`, argument of `find_symbol`, `add`, `start_section` or return value of `kind` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::TextList>::value,
    "type mata::ffi::TextList should be trivially move constructible and trivially destructible in C++ to be used as a field of `SectionKey`, `AutomatonParts`, argument of `add_values`, `add_lines` or return value of `given_names` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$SymbolReader$has_only_numbers(::mata::ffi::SymbolReader const &self) noexcept {
  bool (::mata::ffi::SymbolReader::*has_only_numbers$)() const = &::mata::ffi::SymbolReader::has_only_numbers;
  return (self.*has_only_numbers$)();
}

bool mata$ffi$cxxbridge1$206$SymbolReader$is_same_on_levels(::mata::ffi::SymbolReader const &self) noexcept {
  bool (::mata::ffi::SymbolReader::*is_same_on_levels$)() const = &::mata::ffi::SymbolReader::is_same_on_levels;
  return (self.*is_same_on_levels$)();
}

bool mata$ffi$cxxbridge1$206$SymbolReader$find_symbol(::mata::ffi::SymbolReader &self, ::mata::ffi::Text *name, ::mata::ffi::Level *level, ::std::uint32_t &symbol) noexcept {
  bool (::mata::ffi::SymbolReader::*find_symbol$)(::mata::ffi::Text, ::mata::ffi::Level, ::std::uint32_t &) = &::mata::ffi::SymbolReader::find_symbol;
  return (self.*find_symbol$)(::std::move(*name), ::std::move(*level), symbol);
}

void mata$ffi$cxxbridge1$206$StateNames$given_names(::mata::ffi::StateNames const &self, ::mata::ffi::TextList *return$) noexcept {
  ::mata::ffi::TextList (::mata::ffi::StateNames::*given_names$)() const = &::mata::ffi::StateNames::given_names;
  new (return$) ::mata::ffi::TextList((self.*given_names$)());
}

void mata$ffi$cxxbridge1$206$StateNames$given_states(::mata::ffi::StateNames const &self, ::mata::ffi::StateList *return$) noexcept {
  ::mata::ffi::StateList (::mata::ffi::StateNames::*given_states$)() const = &::mata::ffi::StateNames::given_states;
  new (return$) ::mata::ffi::StateList((self.*given_states$)());
}

bool mata$ffi$cxxbridge1$206$StateNames$are_wanted(::mata::ffi::StateNames const &self) noexcept {
  bool (::mata::ffi::StateNames::*are_wanted$)() const = &::mata::ffi::StateNames::are_wanted;
  return (self.*are_wanted$)();
}

void mata$ffi$cxxbridge1$206$StateNames$add(::mata::ffi::StateNames &self, ::mata::ffi::Text *text, ::mata::ffi::SizeList *ends, ::mata::ffi::StateList *states) noexcept {
  void (::mata::ffi::StateNames::*add$)(::mata::ffi::Text, ::mata::ffi::SizeList, ::mata::ffi::StateList) = &::mata::ffi::StateNames::add;
  (self.*add$)(::std::move(*text), ::std::move(*ends), ::std::move(*states));
}

void mata$ffi$cxxbridge1$206$SectionHeader$kind(::mata::ffi::SectionHeader const &self, ::mata::ffi::Text *return$) noexcept {
  ::mata::ffi::Text (::mata::ffi::SectionHeader::*kind$)() const = &::mata::ffi::SectionHeader::kind;
  new (return$) ::mata::ffi::Text((self.*kind$)());
}

void mata$ffi$cxxbridge1$206$SectionHeader$keys(::mata::ffi::SectionHeader const &self, ::mata::ffi::SectionKeyList *return$) noexcept {
  ::mata::ffi::SectionKeyList (::mata::ffi::SectionHeader::*keys$)() const = &::mata::ffi::SectionHeader::keys;
  new (return$) ::mata::ffi::SectionKeyList((self.*keys$)());
}

::std::size_t mata$ffi$cxxbridge1$206$SectionBody$num_lines(::mata::ffi::SectionBody const &self) noexcept {
  ::std::size_t (::mata::ffi::SectionBody::*num_lines$)() const = &::mata::ffi::SectionBody::num_lines;
  return (self.*num_lines$)();
}

void mata$ffi$cxxbridge1$206$SectionBody$next_block(::mata::ffi::SectionBody &self, ::mata::ffi::LineBlock *return$) noexcept {
  ::mata::ffi::LineBlock (::mata::ffi::SectionBody::*next_block$)() = &::mata::ffi::SectionBody::next_block;
  new (return$) ::mata::ffi::LineBlock((self.*next_block$)());
}

::std::size_t mata$ffi$cxxbridge1$206$NamedTransitions$num_transitions(::mata::ffi::NamedTransitions const &self) noexcept {
  ::std::size_t (::mata::ffi::NamedTransitions::*num_transitions$)() const = &::mata::ffi::NamedTransitions::num_transitions;
  return (self.*num_transitions$)();
}

void mata$ffi$cxxbridge1$206$NamedTransitions$next_block(::mata::ffi::NamedTransitions &self, ::mata::ffi::NamedTransitionList *return$) noexcept {
  ::mata::ffi::NamedTransitionList (::mata::ffi::NamedTransitions::*next_block$)() = &::mata::ffi::NamedTransitions::next_block;
  new (return$) ::mata::ffi::NamedTransitionList((self.*next_block$)());
}

bool mata$ffi$cxxbridge1$206$NamedTransitions$has_failed(::mata::ffi::NamedTransitions const &self) noexcept {
  bool (::mata::ffi::NamedTransitions::*has_failed$)() const = &::mata::ffi::NamedTransitions::has_failed;
  return (self.*has_failed$)();
}

bool mata$ffi$cxxbridge1$206$SectionStore$start_section(::mata::ffi::SectionStore &self, ::mata::ffi::Text *kind) noexcept {
  bool (::mata::ffi::SectionStore::*start_section$)(::mata::ffi::Text) = &::mata::ffi::SectionStore::start_section;
  return (self.*start_section$)(::std::move(*kind));
}

bool mata$ffi$cxxbridge1$206$SectionStore$add_values(::mata::ffi::SectionStore &self, ::mata::ffi::Text *key, ::mata::ffi::TextList *values) noexcept {
  bool (::mata::ffi::SectionStore::*add_values$)(::mata::ffi::Text, ::mata::ffi::TextList) = &::mata::ffi::SectionStore::add_values;
  return (self.*add_values$)(::std::move(*key), ::std::move(*values));
}

bool mata$ffi$cxxbridge1$206$SectionStore$add_lines(::mata::ffi::SectionStore &self, ::mata::ffi::TextList *sources, ::mata::ffi::LineBlock *lines) noexcept {
  bool (::mata::ffi::SectionStore::*add_lines$)(::mata::ffi::TextList, ::mata::ffi::LineBlock) = &::mata::ffi::SectionStore::add_lines;
  return (self.*add_lines$)(::std::move(*sources), ::std::move(*lines));
}

void mata$ffi$cxxbridge1$206$store_quoted_name(::mata::ffi::Text *name, ::mata::ffi::TextBuffer &token, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_mata(::mata::ffi::Text *text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_explicit_mata(::mata::ffi::Text *text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, bool &is_read, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_read_mata(::mata::ffi::Text *text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_read_explicit_mata(::mata::ffi::Text *text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels, bool &is_read, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_read_mata(::mata::ffi::Text *text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_read_mata(::mata::ffi::Text *text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels, ::mata::ffi::Status *return$) noexcept;
::std::size_t mata$ffi$cxxbridge1$206$BitvectorReader$operator$sizeof() noexcept;
::std::size_t mata$ffi$cxxbridge1$206$BitvectorReader$operator$alignof() noexcept;

::mata::ffi::BitvectorReader *mata$ffi$cxxbridge1$206$new_bitvector_reader() noexcept;

void mata$ffi$cxxbridge1$206$BitvectorReader$add(::mata::ffi::BitvectorReader &self, ::mata::ffi::Text *text, bool keeps_quotes, ::mata::ffi::BitvectorRoute &route, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$BitvectorReader$finish(::mata::ffi::BitvectorReader &self, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$BitvectorReader$next(::mata::ffi::BitvectorReader &self, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_sections(::mata::ffi::Text *text, bool keeps_quotes, bool reads_all, ::mata::ffi::SectionStore &sections, ::std::size_t &num_read, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores a name as a token of the `.mata` format, in quotes if it needs them.
::mata::ffi::Status quote_name(::mata::ffi::Text name, ::mata::ffi::TextBuffer &token) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> name$(::std::move(name));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$store_quoted_name(&name$.value, token, &return$.value);
  return ::std::move(return$.value);
}

// Reads an NFA.
::mata::ffi::Status read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_mata(&text$.value, keeps_quotes, names, symbols, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Reads an NFA with plain transitions. Any other text, also a malformed one, sets `is_read` to false and stores
// nothing.
::mata::ffi::Status read_explicit_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, bool &is_read) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_explicit_mata(&text$.value, keeps_quotes, names, symbols, automaton, is_read, &return$.value);
  return ::std::move(return$.value);
}

// Reads a transducer.
::mata::ffi::Status nft_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_read_mata(&text$.value, names, symbols, automaton, levels, &return$.value);
  return ::std::move(return$.value);
}

// Reads a transducer with plain transitions. Any other text, also a malformed one, sets `is_read` to false and
// stores nothing.
::mata::ffi::Status nft_read_explicit_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels, bool &is_read) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_read_explicit_mata(&text$.value, names, symbols, automaton, levels, is_read, &return$.value);
  return ::std::move(return$.value);
}

// Reads an automaton over intervals.
::mata::ffi::Status read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_read_mata(&text$.value, keeps_quotes, names, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Reads a transducer over intervals.
::mata::ffi::Status nft_read_mata(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_read_mata(&text$.value, keeps_quotes, names, automaton, levels, &return$.value);
  return ::std::move(return$.value);
}

// Builds an NFA.
::mata::ffi::Status build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$build_from_parts(parts, transitions, names, symbols, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Builds a transducer.
::mata::ffi::Status nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton, ::mata::ffi::Levels &levels) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_build_from_parts(parts, transitions, names, symbols, automaton, levels, &return$.value);
  return ::std::move(return$.value);
}

// Builds an automaton over intervals, where the symbols are labels, and without the levels.
::mata::ffi::Status build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_build_from_parts(parts, transitions, names, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Builds a transducer over intervals, where the symbols are labels.
::mata::ffi::Status nft_build_from_parts(::mata::ffi::AutomatonParts const &parts, ::mata::ffi::NamedTransitions &transitions, ::mata::ffi::StateNames &names, ::mata::ffi::IntervalNfa &automaton, ::mata::ffi::Levels &levels) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_build_from_parts(parts, transitions, names, automaton, levels, &return$.value);
  return ::std::move(return$.value);
}

::std::size_t BitvectorReader::layout::size() noexcept {
  return mata$ffi$cxxbridge1$206$BitvectorReader$operator$sizeof();
}

::std::size_t BitvectorReader::layout::align() noexcept {
  return mata$ffi$cxxbridge1$206$BitvectorReader$operator$alignof();
}

// Makes a reader without automata.
::rust::Box<::mata::ffi::BitvectorReader> new_bitvector_reader() noexcept {
  return ::rust::Box<::mata::ffi::BitvectorReader>::from_raw(mata$ffi$cxxbridge1$206$new_bitvector_reader());
}

::mata::ffi::Status BitvectorReader::add(::mata::ffi::Text text, bool keeps_quotes, ::mata::ffi::BitvectorRoute &route) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$BitvectorReader$add(*this, &text$.value, keeps_quotes, route, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status BitvectorReader::finish() noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$BitvectorReader$finish(*this, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status BitvectorReader::next(::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::Automaton &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$BitvectorReader$next(*this, names, symbols, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Stores all lines with a token of a text and how much of the text was read.
//
// Unless `reads_all`, only the first section is read.
::mata::ffi::Status read_sections(::mata::ffi::Text text, bool keeps_quotes, bool reads_all, ::mata::ffi::SectionStore &sections, ::std::size_t &num_read) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_sections(&text$.value, keeps_quotes, reads_all, sections, num_read, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata

extern "C" {
::mata::ffi::BitvectorReader *cxxbridge1$box$mata$ffi$BitvectorReader$alloc() noexcept;
void cxxbridge1$box$mata$ffi$BitvectorReader$dealloc(::mata::ffi::BitvectorReader *) noexcept;
void cxxbridge1$box$mata$ffi$BitvectorReader$drop(::rust::Box<::mata::ffi::BitvectorReader> *ptr) noexcept;
} // extern "C"

namespace rust {
inline namespace cxxbridge1 {
template <>
::mata::ffi::BitvectorReader *Box<::mata::ffi::BitvectorReader>::allocation::alloc() noexcept {
  return cxxbridge1$box$mata$ffi$BitvectorReader$alloc();
}
template <>
void Box<::mata::ffi::BitvectorReader>::allocation::dealloc(::mata::ffi::BitvectorReader *ptr) noexcept {
  cxxbridge1$box$mata$ffi$BitvectorReader$dealloc(ptr);
}
template <>
void Box<::mata::ffi::BitvectorReader>::drop() noexcept {
  cxxbridge1$box$mata$ffi$BitvectorReader$drop(this);
}
} // namespace cxxbridge1
} // namespace rust
#pragma GCC diagnostic pop
