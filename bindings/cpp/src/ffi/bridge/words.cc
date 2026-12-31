// Made from bindings/cpp/mata-cpp/src/words.rs by the test `bridges` of that crate. Do not edit.
#include "../results.hh"
#include <cstddef>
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalList>::value,
    "type mata::ffi::IntervalList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_find_rejected_word` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::nft::JumpMode>::value,
    "type mata::nft::JumpMode should be trivially move constructible and trivially destructible in C++ to be used as an argument of `start_nft` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LengthList>::value,
    "type mata::ffi::LengthList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_words_of_lengths` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `start_shortest_from` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `find_word`, `interval_find_word`, `find_shortest_word` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `find_word`, `interval_find_word`, `find_shortest_word` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$insert_lengths(::mata::ffi::LengthSet &lengths, ::std::size_t least, ::std::size_t period) noexcept {
  void (*insert_lengths$)(::mata::ffi::LengthSet &, ::std::size_t, ::std::size_t) = ::mata::ffi::insert_lengths;
  insert_lengths$(lengths, least, period);
}

void mata$ffi$cxxbridge1$206$find_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_find_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$find_shortest_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_find_shortest_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *first_epsilon, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$find_rejected_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *symbols, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_find_rejected_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList *symbols, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;
::std::size_t mata$ffi$cxxbridge1$206$AcceptedWords$operator$sizeof() noexcept;
::std::size_t mata$ffi$cxxbridge1$206$AcceptedWords$operator$alignof() noexcept;

::mata::ffi::AcceptedWords *mata$ffi$cxxbridge1$206$no_words() noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$start_all(::mata::ffi::AcceptedWords &self, ::mata::ffi::Automaton const &automaton, ::std::size_t max_len, bool is_sorted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$start_shortest(::mata::ffi::AcceptedWords &self, ::mata::ffi::Automaton const &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$start_shortest_from(::mata::ffi::AcceptedWords &self, ::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList *states, ::mata::ffi::StateList *distances, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$start_longest(::mata::ffi::AcceptedWords &self, ::mata::ffi::Automaton const &automaton, bool &is_bounded, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$start_nft(::mata::ffi::AcceptedWords &self, ::mata::ffi::Nft const &nft, ::std::size_t max_transitions, ::mata::nft::JumpMode *mode, bool is_sorted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$AcceptedWords$next(::mata::ffi::AcceptedWords &self, ::mata::ffi::Word &word, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$accepts_only_empty_word(::mata::ffi::Automaton const &automaton, bool &accepts_only_empty_word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_accepts_only_empty_word(::mata::ffi::IntervalNfa const &automaton, bool &accepts_only_empty_word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$word_lengths(::mata::ffi::Automaton const &automaton, ::mata::ffi::LengthSet &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_word_lengths(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::LengthSet &lengths, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$accepted_symbols(::mata::ffi::Automaton const &automaton, ::mata::ffi::Word &symbols, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_accepted_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_words_of_lengths(::mata::ffi::Nft const &nft, ::mata::ffi::LengthList *lengths, ::mata::ffi::FoundWord &words, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$encode_word(::mata::ffi::SymbolList *word, ::mata::ffi::Word &encoded, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$decode_word(::mata::ffi::SymbolList *word, ::mata::ffi::Word &decoded, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores some accepted word if there is any.
::mata::ffi::Status find_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> first_epsilon$(::std::move(first_epsilon));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$find_word(automaton, &first_epsilon$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status find_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> first_epsilon$(::std::move(first_epsilon));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_find_word(automaton, &first_epsilon$.value, word, &return$.value);
  return ::std::move(return$.value);
}

// Stores an accepted word that is as short as possible if there is any. The symbols that are left out do not count
// for its length.
::mata::ffi::Status find_shortest_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> first_epsilon$(::std::move(first_epsilon));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$find_shortest_word(automaton, &first_epsilon$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status find_shortest_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList first_epsilon, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> first_epsilon$(::std::move(first_epsilon));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_find_shortest_word(automaton, &first_epsilon$.value, word, &return$.value);
  return ::std::move(return$.value);
}

// Stores some word over `symbols` that is not accepted if there is any. The symbols are sorted, but intervals can be
// in any order.
::mata::ffi::Status find_rejected_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList symbols, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$find_rejected_word(automaton, &symbols$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status find_rejected_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalList symbols, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalList> symbols$(::std::move(symbols));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_find_rejected_word(automaton, &symbols$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::std::size_t AcceptedWords::layout::size() noexcept {
  return mata$ffi$cxxbridge1$206$AcceptedWords$operator$sizeof();
}

::std::size_t AcceptedWords::layout::align() noexcept {
  return mata$ffi$cxxbridge1$206$AcceptedWords$operator$alignof();
}

// A walk over no words. The functions whose names begin with `start` make another one of it.
::rust::Box<::mata::ffi::AcceptedWords> no_words() noexcept {
  return ::rust::Box<::mata::ffi::AcceptedWords>::from_raw(mata$ffi$cxxbridge1$206$no_words());
}

::mata::ffi::Status AcceptedWords::start_all(::mata::ffi::Automaton const &automaton, ::std::size_t max_len, bool is_sorted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$start_all(*this, automaton, max_len, is_sorted, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status AcceptedWords::start_shortest(::mata::ffi::Automaton const &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$start_shortest(*this, automaton, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status AcceptedWords::start_shortest_from(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::mata::ffi::StateList distances) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::StateList> distances$(::std::move(distances));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$start_shortest_from(*this, automaton, &states$.value, &distances$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status AcceptedWords::start_longest(::mata::ffi::Automaton const &automaton, bool &is_bounded) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$start_longest(*this, automaton, is_bounded, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status AcceptedWords::start_nft(::mata::ffi::Nft const &nft, ::std::size_t max_transitions, ::mata::nft::JumpMode mode, bool is_sorted) noexcept {
  ::rust::ManuallyDrop<::mata::nft::JumpMode> mode$(::std::move(mode));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$start_nft(*this, nft, max_transitions, &mode$.value, is_sorted, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status AcceptedWords::next(::mata::ffi::Word &word, bool &is_found) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$AcceptedWords$next(*this, word, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the automaton accepts the empty word and no other one.
::mata::ffi::Status accepts_only_empty_word(::mata::ffi::Automaton const &automaton, bool &accepts_only_empty_word) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$accepts_only_empty_word(automaton, accepts_only_empty_word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status accepts_only_empty_word(::mata::ffi::IntervalNfa const &automaton, bool &accepts_only_empty_word) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_accepts_only_empty_word(automaton, accepts_only_empty_word, &return$.value);
  return ::std::move(return$.value);
}

// Adds the lengths of all accepted words.
::mata::ffi::Status word_lengths(::mata::ffi::Automaton const &automaton, ::mata::ffi::LengthSet &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$word_lengths(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status word_lengths(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::LengthSet &lengths) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_word_lengths(automaton, lengths, &return$.value);
  return ::std::move(return$.value);
}

// Stores the symbols that are accepted as a word, sorted.
::mata::ffi::Status accepted_symbols(::mata::ffi::Automaton const &automaton, ::mata::ffi::Word &symbols) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$accepted_symbols(automaton, symbols, &return$.value);
  return ::std::move(return$.value);
}

// Stores the symbols that are accepted as a word, as sorted intervals.
::mata::ffi::Status accepted_symbols(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::IntervalBuffer &symbols) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_accepted_symbols(automaton, symbols, &return$.value);
  return ::std::move(return$.value);
}

// Stores words that the transducer accepts together if there are any, one after the other. There is one for each
// level, and it has the length that `lengths` has for the level.
//
// The call fails if there is not one length for each level, if the transducer has jumps or if the lengths are too
// large.
::mata::ffi::Status nft_words_of_lengths(::mata::ffi::Nft const &nft, ::mata::ffi::LengthList lengths, ::mata::ffi::FoundWord &words) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LengthList> lengths$(::std::move(lengths));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_words_of_lengths(nft, &lengths$.value, words, &return$.value);
  return ::std::move(return$.value);
}

// Stores the bytes of the UTF-8 encoding of the code points in `word`.
::mata::ffi::Status encode_word(::mata::ffi::SymbolList word, ::mata::ffi::Word &encoded) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$encode_word(&word$.value, encoded, &return$.value);
  return ::std::move(return$.value);
}

// Stores the code points whose UTF-8 encoding is in `word`.
::mata::ffi::Status decode_word(::mata::ffi::SymbolList word, ::mata::ffi::Word &decoded) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$decode_word(&word$.value, decoded, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata

extern "C" {
::mata::ffi::AcceptedWords *cxxbridge1$box$mata$ffi$AcceptedWords$alloc() noexcept;
void cxxbridge1$box$mata$ffi$AcceptedWords$dealloc(::mata::ffi::AcceptedWords *) noexcept;
void cxxbridge1$box$mata$ffi$AcceptedWords$drop(::rust::Box<::mata::ffi::AcceptedWords> *ptr) noexcept;
} // extern "C"

namespace rust {
inline namespace cxxbridge1 {
template <>
::mata::ffi::AcceptedWords *Box<::mata::ffi::AcceptedWords>::allocation::alloc() noexcept {
  return cxxbridge1$box$mata$ffi$AcceptedWords$alloc();
}
template <>
void Box<::mata::ffi::AcceptedWords>::allocation::dealloc(::mata::ffi::AcceptedWords *ptr) noexcept {
  cxxbridge1$box$mata$ffi$AcceptedWords$dealloc(ptr);
}
template <>
void Box<::mata::ffi::AcceptedWords>::drop() noexcept {
  cxxbridge1$box$mata$ffi$AcceptedWords$drop(this);
}
} // namespace cxxbridge1
} // namespace rust
#pragma GCC diagnostic pop
