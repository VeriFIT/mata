// Made from bindings/cpp/mata-cpp/src/run.rs by the test `bridges` of that crate. Do not edit.
#include "../results.hh"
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
    struct TapeWord;
    struct PostOptions;
    using PostGoal = ::mata::ffi::PostGoal;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TapeWord
#define CXXBRIDGE1_STRUCT_mata$ffi$TapeWord
// The word of one tape of a transducer.
struct TapeWord final {
  // The level of the tape.
  ::std::uint32_t level CXX_DEFAULT_VALUE(0);
  // The word.
  ::mata::ffi::SymbolList word;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TapeWord

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$PostOptions
#define CXXBRIDGE1_STRUCT_mata$ffi$PostOptions
// How a transducer reads the words of some tapes. From a tape without a word, it may read anything.
struct PostOptions final {
  // How jumps are read.
  ::mata::nft::JumpMode mode;
  // Whether it may read nothing from the words in whole rounds before them.
  bool closes_before CXX_DEFAULT_VALUE(false);
  // The same after them.
  bool closes_after CXX_DEFAULT_VALUE(false);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$PostOptions
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::nft::JumpMode>::value,
    "type mata::nft::JumpMode should be trivially move constructible and trivially destructible in C++ to be used as a field of `PostOptions` or argument of `nft_accepts`, `interval_nft_accepts` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `call`, `shortest_accepting_run`, `interval_shortest_accepting_run` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `post`, `interval_post`, `epsilon_closure` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `post`, `interval_post`, `epsilon_closure` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SymbolList>::value,
    "type mata::ffi::SymbolList should be trivially move constructible and trivially destructible in C++ to be used as a field of `TapeWord` or argument of `epsilon_closure`, `interval_epsilon_closure`, `accepts` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::TapeWordList>::value,
    "type mata::ffi::TapeWordList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_post`, `interval_nft_post`, `nft_post_until` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::WordList>::value,
    "type mata::ffi::WordList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `nft_join_words` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$PostGoal$is_set(::mata::ffi::PostGoal const &self) noexcept {
  bool (::mata::ffi::PostGoal::*is_set$)() const = &::mata::ffi::PostGoal::is_set;
  return (self.*is_set$)();
}

bool mata$ffi$cxxbridge1$206$PostGoal$call(::mata::ffi::PostGoal const &self, ::mata::ffi::State *state, ::mata::ffi::SizeList *positions) noexcept {
  bool (::mata::ffi::PostGoal::*call$)(::mata::ffi::State, ::mata::ffi::SizeList) const = &::mata::ffi::PostGoal::call;
  return (self.*call$)(::std::move(*state), ::std::move(*positions));
}

void mata$ffi$cxxbridge1$206$post(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList *states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList *states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$epsilon_closure(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList *states, ::mata::ffi::SymbolList *epsilons, ::mata::ffi::StateBuffer &closure, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_epsilon_closure(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList *states, ::mata::ffi::SymbolList *epsilons, ::mata::ffi::StateBuffer &closure, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$accepts(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_accepts(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *word, bool skips_epsilon, ::mata::ffi::StateBuffer &states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_read_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *word, bool skips_epsilon, ::mata::ffi::StateBuffer &states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$read_word_deterministic(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList *word, ::mata::ffi::State &state, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_read_word_deterministic(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList *word, ::mata::ffi::State &state, bool &is_found, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$word_for_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList *path, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_word_for_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList *path, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$shortest_accepting_run(::mata::ffi::Automaton const &automaton, ::mata::ffi::State *state, ::mata::ffi::StateList *distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_shortest_accepting_run(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::State *state, ::mata::ffi::StateList *distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_successors(::mata::ffi::Nft const &nft, ::mata::ffi::StateList *states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_successors(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList *states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_post(::mata::ffi::Nft const &nft, ::mata::ffi::StateList *states, ::mata::ffi::TapeWordList *words, ::mata::ffi::PostOptions *options, ::mata::ffi::StateBuffer &ends, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_post(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList *states, ::mata::ffi::TapeWordList *words, ::mata::ffi::PostOptions *options, ::mata::ffi::StateBuffer &ends, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_post_until(::mata::ffi::Nft const &nft, ::mata::ffi::StateList *states, ::mata::ffi::TapeWordList *words, ::mata::ffi::PostOptions *options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_post_until(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList *states, ::mata::ffi::TapeWordList *words, ::mata::ffi::PostOptions *options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_accepts(::mata::ffi::Nft const &nft, ::mata::ffi::TapeWordList *words, ::mata::nft::JumpMode *mode, bool is_prefix_enough, bool &is_accepted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_accepts(::mata::ffi::IntervalNft const &nft, ::mata::ffi::TapeWordList *words, ::mata::nft::JumpMode *mode, bool is_prefix_enough, bool &is_accepted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_word_for_path(::mata::ffi::Nft const &nft, ::mata::ffi::StateList *path, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_word_for_path(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList *path, ::mata::ffi::FoundWord &word, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_split_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList *word, ::mata::ffi::Word &words, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_nft_split_word(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList *word, ::mata::ffi::Word &words, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_join_words(::mata::ffi::Nft const &nft, ::mata::ffi::WordList *words, ::mata::ffi::Word &word, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores the states that transitions under `symbol` from the given states lead to, sorted.
//
// If `closes_before` or `closes_after` is set, transitions under `EPSILON` are followed before or after the step. A
// step under `EPSILON` itself is then such a closure.
::mata::ffi::Status post(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$post(automaton, &states$.value, symbol, closes_before, closes_after, targets, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status post(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post(automaton, &states$.value, symbol, closes_before, closes_after, targets, &return$.value);
  return ::std::move(return$.value);
}

// Stores the given states and all that transitions under `epsilons` lead to from them, sorted.
::mata::ffi::Status epsilon_closure(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::mata::ffi::SymbolList epsilons, ::mata::ffi::StateBuffer &closure) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> epsilons$(::std::move(epsilons));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$epsilon_closure(automaton, &states$.value, &epsilons$.value, closure, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status epsilon_closure(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList states, ::mata::ffi::SymbolList epsilons, ::mata::ffi::StateBuffer &closure) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> epsilons$(::std::move(epsilons));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_epsilon_closure(automaton, &states$.value, &epsilons$.value, closure, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the automaton accepts the word, or a prefix of it if `is_prefix_enough` is set.
::mata::ffi::Status accepts(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$accepts(automaton, &word$.value, skips_epsilon, is_prefix_enough, is_accepted, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status accepts(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_accepts(automaton, &word$.value, skips_epsilon, is_prefix_enough, is_accepted, &return$.value);
  return ::std::move(return$.value);
}

// Stores the states in which the automaton can be after reading the word, sorted.
::mata::ffi::Status read_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, ::mata::ffi::StateBuffer &states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_word(automaton, &word$.value, skips_epsilon, states, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status read_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, ::mata::ffi::StateBuffer &states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_read_word(automaton, &word$.value, skips_epsilon, states, &return$.value);
  return ::std::move(return$.value);
}

// Stores the state in which a deterministic automaton is after reading the word, and whether there is one.
::mata::ffi::Status read_word_deterministic(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, ::mata::ffi::State &state, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$read_word_deterministic(automaton, &word$.value, state, is_found, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status read_word_deterministic(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, ::mata::ffi::State &state, bool &is_found) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_read_word_deterministic(automaton, &word$.value, state, is_found, &return$.value);
  return ::std::move(return$.value);
}

// Stores the word that a run along the path reads if there is such a run.
::mata::ffi::Status word_for_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> path$(::std::move(path));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$word_for_path(automaton, &path$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status word_for_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> path$(::std::move(path));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_word_for_path(automaton, &path$.value, word, &return$.value);
  return ::std::move(return$.value);
}

// Stores the word and the states of a shortest accepting run from `state`.
//
// `distances` holds for every state the length of the shortest path to a final state, or the largest number if there
// is none.
::mata::ffi::Status shortest_accepting_run(::mata::ffi::Automaton const &automaton, ::mata::ffi::State state, ::mata::ffi::StateList distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::ManuallyDrop<::mata::ffi::StateList> distances$(::std::move(distances));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$shortest_accepting_run(automaton, &state$.value, &distances$.value, word, path, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status shortest_accepting_run(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::State state, ::mata::ffi::StateList distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::ManuallyDrop<::mata::ffi::StateList> distances$(::std::move(distances));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_shortest_accepting_run(automaton, &state$.value, &distances$.value, word, path, &return$.value);
  return ::std::move(return$.value);
}

// Stores the states that the transitions of the given states that can read `symbol` lead to, sorted, whatever the
// levels are.
::mata::ffi::Status nft_successors(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_successors(nft, &states$.value, symbol, targets, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_successors(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_successors(nft, &states$.value, symbol, targets, &return$.value);
  return ::std::move(return$.value);
}

// Stores the states on level 0 in which the transducer can be after it started in one of the given states and
// read the words, sorted.
::mata::ffi::Status nft_post(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::StateBuffer &ends) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::PostOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_post(nft, &states$.value, &words$.value, &options$.value, ends, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_post(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::StateBuffer &ends) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::PostOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_post(nft, &states$.value, &words$.value, &options$.value, ends, &return$.value);
  return ::std::move(return$.value);
}

// Does the same as `nft_post` until the goal is met, if there is one, and also stores the states after any
// prefixes of the words in `passed`.
::mata::ffi::Status nft_post_until(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::PostOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_post_until(nft, &states$.value, &words$.value, &options$.value, goal, ends, passed, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_post_until(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::ffi::PostOptions> options$(::std::move(options));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_post_until(nft, &states$.value, &words$.value, &options$.value, goal, ends, passed, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether the transducer accepts the words, or some prefixes of them if `is_prefix_enough` is set.
::mata::ffi::Status nft_accepts(::mata::ffi::Nft const &nft, ::mata::ffi::TapeWordList words, ::mata::nft::JumpMode mode, bool is_prefix_enough, bool &is_accepted) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::nft::JumpMode> mode$(::std::move(mode));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_accepts(nft, &words$.value, &mode$.value, is_prefix_enough, is_accepted, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_accepts(::mata::ffi::IntervalNft const &nft, ::mata::ffi::TapeWordList words, ::mata::nft::JumpMode mode, bool is_prefix_enough, bool &is_accepted) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::TapeWordList> words$(::std::move(words));
  ::rust::ManuallyDrop<::mata::nft::JumpMode> mode$(::std::move(mode));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_accepts(nft, &words$.value, &mode$.value, is_prefix_enough, is_accepted, &return$.value);
  return ::std::move(return$.value);
}

// Stores the word that a run along the path reads from all tapes in turns if there is such a run. An interval is
// read as its first symbol.
::mata::ffi::Status nft_word_for_path(::mata::ffi::Nft const &nft, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> path$(::std::move(path));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_word_for_path(nft, &path$.value, word, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_word_for_path(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> path$(::std::move(path));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_word_for_path(nft, &path$.value, word, &return$.value);
  return ::std::move(return$.value);
}

// Stores the words of all tapes, one after the other and all of the same length, for a word that has one symbol
// of every tape after the other in each round.
//
// The call fails if the last round is not complete.
::mata::ffi::Status nft_split_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList word, ::mata::ffi::Word &words) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_split_word(nft, &word$.value, words, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status nft_split_word(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList word, ::mata::ffi::Word &words) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SymbolList> word$(::std::move(word));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_nft_split_word(nft, &word$.value, words, &return$.value);
  return ::std::move(return$.value);
}

// Stores the word that has one symbol of every tape after the other in each round, where the words that are
// shorter than others go on with `EPSILON`.
//
// The call fails unless there is one word for each tape.
::mata::ffi::Status nft_join_words(::mata::ffi::Nft const &nft, ::mata::ffi::WordList words, ::mata::ffi::Word &word) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::WordList> words$(::std::move(words));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_join_words(nft, &words$.value, word, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
