// Made from bindings/cpp/mata-cpp/src/run.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../results.hh"
#include <cstdint>
#include <type_traits>

#ifdef __clang__
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdollar-in-identifier-extension"
#endif // __clang__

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

// Stores the states that transitions under `symbol` from the given states lead to, sorted.
//
// If `closes_before` or `closes_after` is set, transitions under `EPSILON` are followed before or after the step. A
// step under `EPSILON` itself is then such a closure.
::mata::ffi::Status post(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets) noexcept;

::mata::ffi::Status post(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList states, ::std::uint32_t symbol, bool closes_before, bool closes_after, ::mata::ffi::StateBuffer &targets) noexcept;

// Stores the given states and all that transitions under `epsilons` lead to from them, sorted.
::mata::ffi::Status epsilon_closure(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList states, ::mata::ffi::SymbolList epsilons, ::mata::ffi::StateBuffer &closure) noexcept;

::mata::ffi::Status epsilon_closure(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList states, ::mata::ffi::SymbolList epsilons, ::mata::ffi::StateBuffer &closure) noexcept;

// Stores whether the automaton accepts the word, or a prefix of it if `is_prefix_enough` is set.
::mata::ffi::Status accepts(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted) noexcept;

::mata::ffi::Status accepts(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, bool is_prefix_enough, bool &is_accepted) noexcept;

// Stores the states in which the automaton can be after reading the word, sorted.
::mata::ffi::Status read_word(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, ::mata::ffi::StateBuffer &states) noexcept;

::mata::ffi::Status read_word(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, bool skips_epsilon, ::mata::ffi::StateBuffer &states) noexcept;

// Stores the state in which a deterministic automaton is after reading the word, and whether there is one.
::mata::ffi::Status read_word_deterministic(::mata::ffi::Automaton const &automaton, ::mata::ffi::SymbolList word, ::mata::ffi::State &state, bool &is_found) noexcept;

::mata::ffi::Status read_word_deterministic(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::SymbolList word, ::mata::ffi::State &state, bool &is_found) noexcept;

// Stores the word that a run along the path reads if there is such a run.
::mata::ffi::Status word_for_path(::mata::ffi::Automaton const &automaton, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status word_for_path(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept;

// Stores the word and the states of a shortest accepting run from `state`.
//
// `distances` holds for every state the length of the shortest path to a final state, or the largest number if there
// is none.
::mata::ffi::Status shortest_accepting_run(::mata::ffi::Automaton const &automaton, ::mata::ffi::State state, ::mata::ffi::StateList distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path) noexcept;

::mata::ffi::Status shortest_accepting_run(::mata::ffi::IntervalNfa const &automaton, ::mata::ffi::State state, ::mata::ffi::StateList distances, ::mata::ffi::Word &word, ::mata::ffi::StateBuffer &path) noexcept;

// Stores the states that the transitions of the given states that can read `symbol` lead to, sorted, whatever the
// levels are.
::mata::ffi::Status nft_successors(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets) noexcept;

::mata::ffi::Status nft_successors(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::std::uint32_t symbol, ::mata::ffi::StateBuffer &targets) noexcept;

// Stores the states on level 0 in which the transducer can be after it started in one of the given states and
// read the words, sorted.
::mata::ffi::Status nft_post(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::StateBuffer &ends) noexcept;

::mata::ffi::Status nft_post(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::StateBuffer &ends) noexcept;

// Does the same as `nft_post` until the goal is met, if there is one, and also stores the states after any
// prefixes of the words in `passed`.
::mata::ffi::Status nft_post_until(::mata::ffi::Nft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed) noexcept;

::mata::ffi::Status nft_post_until(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList states, ::mata::ffi::TapeWordList words, ::mata::ffi::PostOptions options, ::mata::ffi::PostGoal const &goal, ::mata::ffi::StateBuffer &ends, ::mata::ffi::StateBuffer &passed) noexcept;

// Stores whether the transducer accepts the words, or some prefixes of them if `is_prefix_enough` is set.
::mata::ffi::Status nft_accepts(::mata::ffi::Nft const &nft, ::mata::ffi::TapeWordList words, ::mata::nft::JumpMode mode, bool is_prefix_enough, bool &is_accepted) noexcept;

::mata::ffi::Status nft_accepts(::mata::ffi::IntervalNft const &nft, ::mata::ffi::TapeWordList words, ::mata::nft::JumpMode mode, bool is_prefix_enough, bool &is_accepted) noexcept;

// Stores the word that a run along the path reads from all tapes in turns if there is such a run. An interval is
// read as its first symbol.
::mata::ffi::Status nft_word_for_path(::mata::ffi::Nft const &nft, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept;

::mata::ffi::Status nft_word_for_path(::mata::ffi::IntervalNft const &nft, ::mata::ffi::StateList path, ::mata::ffi::FoundWord &word) noexcept;

// Stores the words of all tapes, one after the other and all of the same length, for a word that has one symbol
// of every tape after the other in each round.
//
// The call fails if the last round is not complete.
::mata::ffi::Status nft_split_word(::mata::ffi::Nft const &nft, ::mata::ffi::SymbolList word, ::mata::ffi::Word &words) noexcept;

::mata::ffi::Status nft_split_word(::mata::ffi::IntervalNft const &nft, ::mata::ffi::SymbolList word, ::mata::ffi::Word &words) noexcept;

// Stores the word that has one symbol of every tape after the other in each round, where the words that are
// shorter than others go on with `EPSILON`.
//
// The call fails unless there is one word for each tape.
::mata::ffi::Status nft_join_words(::mata::ffi::Nft const &nft, ::mata::ffi::WordList words, ::mata::ffi::Word &word) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
