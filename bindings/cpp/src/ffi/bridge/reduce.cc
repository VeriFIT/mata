// Made from bindings/cpp/mata-cpp/src/reduce.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include "mata/simlib/util/binary_relation.hh"
#include "mata/simlib/util/partition_relation.hh"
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

namespace mata {
  namespace ffi {
    enum class CoverRemoval : ::std::uint8_t;
    enum class ReductionGoal : ::std::uint8_t;
    enum class BoundedWords : ::std::uint8_t;
  }
  namespace nfa {
    using ReductionDirection = ::mata::nfa::ReductionDirection;
  }
}
namespace Simlib {
  namespace Util {
    using BinaryRelation = ::Simlib::Util::BinaryRelation;
    using PartitionRelation = ::Simlib::Util::PartitionRelation;
  }
}

namespace mata {
namespace nfa {
static_assert(::std::is_enum<ReductionDirection>::value, "expected enum");
static_assert(sizeof(ReductionDirection) == sizeof(::std::uint8_t), "incorrect size");
static_assert(static_cast<::std::uint8_t>(ReductionDirection::Forward) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::uint8_t>(ReductionDirection::Backward) == 1, "disagrees with the value in #[cxx::bridge]");
} // namespace nfa

namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval
#define CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval
// When a subset construction gives up the states that others cover.
enum class CoverRemoval : ::std::uint8_t {
  // When the construction has ended.
  After = 0,
  // As soon as they are covered.
  During = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$CoverRemoval

#ifndef CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal
#define CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal
// What to look for, and with what.
enum class ReductionGoal : ::std::uint8_t {
  // A nondeterministic automaton, with a SAT solver.
  NfaBySat = 0,
  // A deterministic automaton, with a SAT solver.
  DfaBySat = 1,
  // A nondeterministic automaton, with a QBF solver.
  NfaByQbf = 2,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$ReductionGoal

#ifndef CXXBRIDGE1_ENUM_mata$ffi$BoundedWords
#define CXXBRIDGE1_ENUM_mata$ffi$BoundedWords
// Which words of bounded length are compared.
enum class BoundedWords : ::std::uint8_t {
  // The accepted ones.
  Accepted = 0,
  // All that can be read.
  Readable = 1,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$BoundedWords
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::AutomatonList>::value,
    "type mata::ffi::AutomatonList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `collapse_by_predicates` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::ByteList>::value,
    "type mata::ffi::ByteList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `quotient_by_binary_relation`, `quotient_by_partition_relation` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LevelList>::value,
    "type mata::ffi::LevelList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `identical_successor_classes`, `interval_identical_successor_classes` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `quotient_by_binary_relation`, `quotient_by_partition_relation` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `identical_successor_classes`, `interval_identical_successor_classes`, `block_simulation` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `reduce_exactly` in Rust");

namespace mata {
namespace ffi {
extern "C" {
::std::size_t mata$ffi$cxxbridge1$206$BinaryRelation$size(::Simlib::Util::BinaryRelation const &self) noexcept {
  ::std::size_t (::Simlib::Util::BinaryRelation::*size$)() const = &::Simlib::Util::BinaryRelation::size;
  return (self.*size$)();
}

bool mata$ffi$cxxbridge1$206$BinaryRelation$get(::Simlib::Util::BinaryRelation const &self, ::std::size_t row, ::std::size_t column) noexcept {
  bool (::Simlib::Util::BinaryRelation::*get$)(::std::size_t, ::std::size_t) const = &::Simlib::Util::BinaryRelation::get;
  return (self.*get$)(row, column);
}

::std::size_t mata$ffi$cxxbridge1$206$PartitionRelation$size(::Simlib::Util::PartitionRelation const &self) noexcept {
  ::std::size_t (::Simlib::Util::PartitionRelation::*size$)() const = &::Simlib::Util::PartitionRelation::size;
  return (self.*size$)();
}

bool mata$ffi$cxxbridge1$206$PartitionRelation$get(::Simlib::Util::PartitionRelation const &self, ::std::size_t row, ::std::size_t column) noexcept {
  bool (::Simlib::Util::PartitionRelation::*get$)(::std::size_t, ::std::size_t) const = &::Simlib::Util::PartitionRelation::get;
  return (self.*get$)(row, column);
}

void mata$ffi$cxxbridge1$206$identical_successor_classes(::mata::ffi::Automaton const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList *levels, ::mata::ffi::StateBuffer &class_of, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_identical_successor_classes(::mata::ffi::IntervalNfa const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList *levels, ::mata::ffi::StateBuffer &class_of, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$block_simulation(::mata::ffi::Automaton const &automaton, ::mata::ffi::SizeBuffer &block_of, ::mata::ffi::SizeBuffer &first_related, ::mata::ffi::SizeBuffer &related, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$reduce_by_simulation(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &reduced, ::mata::ffi::StateBuffer &new_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$quotient_by_binary_relation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::BinaryRelation const &relation, ::mata::ffi::SizeList *projection, ::mata::ffi::ByteList *is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$quotient_by_partition_relation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::PartitionRelation const &relation, ::mata::ffi::SizeList *projection, ::mata::ffi::ByteList *is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$residual_automaton(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$residual_subset_construction(::mata::ffi::Automaton const &automaton, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::BitBuffer &rows, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_reduce_by_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$nft_reduce_by_bisimulation(::mata::ffi::Nft const &nft, bool once, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$reduce_exactly(::mata::ffi::Automaton const &automaton, ::mata::ffi::ReductionGoal goal, ::mata::ffi::Text *solver, ::mata::ffi::Automaton &result, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$collapse_by_length(::mata::ffi::Automaton const &automaton, ::std::size_t length, ::mata::ffi::BoundedWords words, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$collapse_by_predicates(::mata::ffi::Automaton const &automaton, ::mata::ffi::AutomatonList *predicates, bool whole_languages, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Stores for every state its class among the states with the same finality, the same level and, under every
// symbol, transitions to the same classes. The classes are numbered by their smallest states.
//
// States without an item in `levels` have level 0.
::mata::ffi::Status identical_successor_classes(::mata::ffi::Automaton const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList levels, ::mata::ffi::StateBuffer &class_of) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$identical_successor_classes(automaton, num_states, &levels$.value, class_of, &return$.value);
  return ::std::move(return$.value);
}

// Does the same over intervals.
::mata::ffi::Status identical_successor_classes(::mata::ffi::IntervalNfa const &automaton, ::std::size_t num_states, ::mata::ffi::LevelList levels, ::mata::ffi::StateBuffer &class_of) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> levels$(::std::move(levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_identical_successor_classes(automaton, num_states, &levels$.value, class_of, &return$.value);
  return ::std::move(return$.value);
}

// Stores the forward simulation as blocks of states and a relation on them.
//
// Block `b` is related to the blocks at the positions from `first_related[b]` to `first_related[b + 1]` of
// `related`.
::mata::ffi::Status block_simulation(::mata::ffi::Automaton const &automaton, ::mata::ffi::SizeBuffer &block_of, ::mata::ffi::SizeBuffer &first_related, ::mata::ffi::SizeBuffer &related) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$block_simulation(automaton, block_of, first_related, related, &return$.value);
  return ::std::move(return$.value);
}

// Stores the automaton reduced by its simulation in the given direction and the new number of every state.
::mata::ffi::Status reduce_by_simulation(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &reduced, ::mata::ffi::StateBuffer &new_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$reduce_by_simulation(automaton, direction, reduced, new_states, &return$.value);
  return ::std::move(return$.value);
}

// Stores the quotient of a part of the automaton by the forward simulation `relation` and the new number of every
// state, which is the largest number for a state outside of the part.
//
// The states with the same item in `projection` are merged. The part has the states whose item in `is_kept` is not
// 0, or all states if there are no items. No transition leaves the part.
::mata::ffi::Status quotient_by_simulation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::BinaryRelation const &relation, ::mata::ffi::SizeList projection, ::mata::ffi::ByteList is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SizeList> projection$(::std::move(projection));
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_kept$(::std::move(is_kept));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$quotient_by_binary_relation(automaton, relation, &projection$.value, &is_kept$.value, quotient, new_states, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status quotient_by_simulation(::mata::ffi::Automaton const &automaton, ::Simlib::Util::PartitionRelation const &relation, ::mata::ffi::SizeList projection, ::mata::ffi::ByteList is_kept, ::mata::ffi::Automaton &quotient, ::mata::ffi::StateBuffer &new_states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::SizeList> projection$(::std::move(projection));
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_kept$(::std::move(is_kept));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$quotient_by_partition_relation(automaton, relation, &projection$.value, &is_kept$.value, quotient, new_states, &return$.value);
  return ::std::move(return$.value);
}

// Stores the residual automaton for the language of the automaton.
::mata::ffi::Status residual_automaton(::mata::ffi::Automaton const &automaton, ::mata::nfa::ReductionDirection direction, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$residual_automaton(automaton, direction, removal, residual, &return$.value);
  return ::std::move(return$.value);
}

// Stores the subset construction of the automaton without the states that others cover.
::mata::ffi::Status residual_subset_construction(::mata::ffi::Automaton const &automaton, ::mata::ffi::CoverRemoval removal, ::mata::ffi::Automaton &residual) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$residual_subset_construction(automaton, removal, residual, &return$.value);
  return ::std::move(return$.value);
}

// Stores the forward simulation as a row of bits per state, one after the other. Bit `q` of row `p` is set if `q`
// simulates `p`. Only states on the same level are related.
::mata::ffi::Status nft_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::BitBuffer &rows) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_simulation(nft, rows, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer reduced by its forward simulation and the new number of every state.
::mata::ffi::Status nft_reduce_by_simulation(::mata::ffi::Nft const &nft, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_reduce_by_simulation(nft, reduced, new_states, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer with bisimilar states merged and the new number of every state.
//
// With `once`, states are merged backward and then forward. Otherwise this goes on until no two states are
// bisimilar in either direction. The call fails if a state has no level or one that is not below their number.
::mata::ffi::Status nft_reduce_by_bisimulation(::mata::ffi::Nft const &nft, bool once, ::mata::ffi::Nft &reduced, ::mata::ffi::StateBuffer &new_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$nft_reduce_by_bisimulation(nft, once, reduced, new_states, &return$.value);
  return ::std::move(return$.value);
}

// Stores an automaton of the same language with as few states as possible. The symbol EPSILON is like the others.
//
// The text is the program of the solver with its arguments. If it is empty, the solver comes from the environment.
::mata::ffi::Status reduce_exactly(::mata::ffi::Automaton const &automaton, ::mata::ffi::ReductionGoal goal, ::mata::ffi::Text solver, ::mata::ffi::Automaton &result) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> solver$(::std::move(solver));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$reduce_exactly(automaton, goal, &solver$.value, result, &return$.value);
  return ::std::move(return$.value);
}

// Stores `automaton` with the states merged that agree on all words with at most `length` symbols.
::mata::ffi::Status collapse_by_length(::mata::ffi::Automaton const &automaton, ::std::size_t length, ::mata::ffi::BoundedWords words, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$collapse_by_length(automaton, length, words, direction, collapsed, &return$.value);
  return ::std::move(return$.value);
}

// Stores `automaton` with the states merged that have words in common with the same states of the predicates, or,
// with `whole_languages`, with the same predicates.
::mata::ffi::Status collapse_by_predicates(::mata::ffi::Automaton const &automaton, ::mata::ffi::AutomatonList predicates, bool whole_languages, ::mata::nfa::ReductionDirection direction, ::mata::ffi::Automaton &collapsed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::AutomatonList> predicates$(::std::move(predicates));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$collapse_by_predicates(automaton, &predicates$.value, whole_languages, direction, collapsed, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
