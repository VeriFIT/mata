// Made from bindings/cpp/mata-cpp/src/trees.rs by the test `bridges` of that crate. Do not edit.
#include "../parser.hh"
#include "../text.hh"
#include "../trees.hh"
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
    struct TreeRule;
    struct TreeParts;
    struct TreeNode;
    using TreeStore = ::mata::ffi::TreeStore;
    using TreeSubsets = ::mata::ffi::TreeSubsets;
    using FoundTree = ::mata::ffi::FoundTree;
    using SimulationRelation = ::mata::ffi::SimulationRelation;
  }
  namespace ta {
    using SimulationDirection = ::mata::ta::SimulationDirection;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TreeRule
#define CXXBRIDGE1_STRUCT_mata$ffi$TreeRule
// A rule of a tree automaton or a transducer.
struct TreeRule final {
  // The symbol that it reads.
  ::std::uint32_t input CXX_DEFAULT_VALUE(0);
  // The symbol that a transducer writes. An automaton has `input` here.
  ::std::uint32_t output CXX_DEFAULT_VALUE(0);
  // The state that the node gets.
  ::mata::ffi::State target;
  // The states of the children.
  ::mata::ffi::StateList children;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TreeRule

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TreeParts
#define CXXBRIDGE1_STRUCT_mata$ffi$TreeParts
// A tree automaton or a transducer.
struct TreeParts final {
  ::std::size_t num_states CXX_DEFAULT_VALUE(0);
  // The final states, sorted.
  ::mata::ffi::StateList finals;
  // The rules, all of them different.
  ::mata::ffi::TreeRuleList rules;

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TreeParts

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$TreeNode
#define CXXBRIDGE1_STRUCT_mata$ffi$TreeNode
// A node of a tree, which is a list of its nodes in postorder.
struct TreeNode final {
  // The symbol.
  ::std::uint32_t symbol CXX_DEFAULT_VALUE(0);
  // The number of children.
  ::std::size_t rank CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$TreeNode
} // namespace ffi

namespace ta {
static_assert(::std::is_enum<SimulationDirection>::value, "expected enum");
static_assert(sizeof(SimulationDirection) == sizeof(::std::int32_t), "incorrect size");
static_assert(static_cast<::std::int32_t>(SimulationDirection::Downward) == 0, "disagrees with the value in #[cxx::bridge]");
static_assert(static_cast<::std::int32_t>(SimulationDirection::Upward) == 1, "disagrees with the value in #[cxx::bridge]");
} // namespace ta
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::SizeList>::value,
    "type mata::ffi::SizeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `assign` in Rust");
static_assert(
    ::rust::IsRelocatableOrArray<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as a field of `TreeRule` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as a field of `TreeRule`, `TreeParts` or argument of `assign` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `ta_validate`, `tt_validate`, `ta_evaluate` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Text>::value,
    "type mata::ffi::Text should be trivially move constructible and trivially destructible in C++ to be used as an argument of `ta_read_mata`, `tt_read_mata` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::TreeNodeList>::value,
    "type mata::ffi::TreeNodeList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `ta_evaluate` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::TreePartsList>::value,
    "type mata::ffi::TreePartsList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `ta_collapse_by_predicates` in Rust");
static_assert(
    ::rust::IsRelocatableOrArray<::mata::ffi::TreeRuleList>::value,
    "type mata::ffi::TreeRuleList should be trivially move constructible and trivially destructible in C++ to be used as a field of `TreeParts` in Rust");

namespace mata {
namespace ffi {
extern "C" {
bool mata$ffi$cxxbridge1$206$TreeStore$store(::mata::ffi::TreeStore &self, ::mata::ffi::TreeParts const &automaton) noexcept {
  bool (::mata::ffi::TreeStore::*store$)(::mata::ffi::TreeParts const &) = &::mata::ffi::TreeStore::store;
  return (self.*store$)(automaton);
}

void mata$ffi$cxxbridge1$206$TreeSubsets$assign(::mata::ffi::TreeSubsets &self, ::mata::ffi::StateList *states, ::mata::ffi::SizeList *ends) noexcept {
  void (::mata::ffi::TreeSubsets::*assign$)(::mata::ffi::StateList, ::mata::ffi::SizeList) = &::mata::ffi::TreeSubsets::assign;
  (self.*assign$)(::std::move(*states), ::std::move(*ends));
}

bool mata$ffi$cxxbridge1$206$FoundTree$is_wanted(::mata::ffi::FoundTree const &self) noexcept {
  bool (::mata::ffi::FoundTree::*is_wanted$)() const = &::mata::ffi::FoundTree::is_wanted;
  return (self.*is_wanted$)();
}

void mata$ffi$cxxbridge1$206$FoundTree$push(::mata::ffi::FoundTree &self, ::std::uint32_t symbol, ::std::size_t rank) noexcept {
  void (::mata::ffi::FoundTree::*push$)(::std::uint32_t, ::std::size_t) = &::mata::ffi::FoundTree::push;
  (self.*push$)(symbol, rank);
}

void mata$ffi$cxxbridge1$206$FoundTree$store(::mata::ffi::FoundTree &self) noexcept {
  void (::mata::ffi::FoundTree::*store$)() = &::mata::ffi::FoundTree::store;
  (self.*store$)();
}

void mata$ffi$cxxbridge1$206$relate(::mata::ffi::SimulationRelation &relation, ::std::size_t row, ::std::size_t column) noexcept {
  void (*relate$)(::mata::ffi::SimulationRelation &, ::std::size_t, ::std::size_t) = ::mata::ffi::relate;
  relate$(relation, row, column);
}

void mata$ffi$cxxbridge1$206$ta_validate(::mata::ffi::TreeParts const &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_validate(::mata::ffi::TreeParts const &transducer, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_evaluate(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeNodeList *tree, ::mata::ffi::StateBuffer &states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_is_lang_empty(::mata::ffi::TreeParts const &automaton, bool &is_empty, ::mata::ffi::FoundTree &accepted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_is_deterministic(::mata::ffi::TreeParts const &automaton, bool &is_deterministic, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_determinize(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &dfa, ::mata::ffi::TreeSubsets &map, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_trim(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &trimmed, ::mata::ffi::StateBuffer &kept, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_intersection(::mata::ffi::TreeParts const &left, ::mata::ffi::TreeParts const &right, ::mata::ffi::TreeStore &intersection, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_is_included(::mata::ffi::TreeParts const &smaller, ::mata::ffi::TreeParts const &bigger, bool &is_included, ::mata::ffi::FoundTree &rejected, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_simulation(::mata::ffi::TreeParts const &automaton, ::mata::ta::SimulationDirection direction, ::mata::ffi::SimulationRelation &simulation, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_reduce_downward(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_reduce_composed(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_collapse_by_predicates(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreePartsList *predicates, bool whole_languages, ::mata::ffi::TreeStore &collapsed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_collapse_by_height(::mata::ffi::TreeParts const &automaton, ::std::size_t height, ::mata::ffi::TreeStore &collapsed, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_invert(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeStore &inverted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_apply(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeParts const &input, ::mata::ffi::TreeStore &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_read_mata(::mata::ffi::Text *text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_read_mata(::mata::ffi::Text *text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$ta_write_mata(::mata::ffi::TreeParts const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$tt_write_mata(::mata::ffi::TreeParts const &transducer, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

// Checks that a tree automaton has all states of its rules and all its final states.
::mata::ffi::Status ta_validate(::mata::ffi::TreeParts const &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_validate(automaton, &return$.value);
  return ::std::move(return$.value);
}

// Checks that a transducer has all states of its rules and all its final states.
::mata::ffi::Status tt_validate(::mata::ffi::TreeParts const &transducer) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_validate(transducer, &return$.value);
  return ::std::move(return$.value);
}

// Stores the states that the root of a tree can get, sorted.
::mata::ffi::Status ta_evaluate(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeNodeList tree, ::mata::ffi::StateBuffer &states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::TreeNodeList> tree$(::std::move(tree));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_evaluate(automaton, &tree$.value, states, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether a tree automaton accepts no tree. If it accepts one, it is stored too.
::mata::ffi::Status ta_is_lang_empty(::mata::ffi::TreeParts const &automaton, bool &is_empty, ::mata::ffi::FoundTree &accepted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_is_lang_empty(automaton, is_empty, accepted, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether no two rules differ only in their targets.
::mata::ffi::Status ta_is_deterministic(::mata::ffi::TreeParts const &automaton, bool &is_deterministic) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_is_deterministic(automaton, is_deterministic, &return$.value);
  return ::std::move(return$.value);
}

// Stores a deterministic automaton for the same trees and the sets of states that its states stand for.
::mata::ffi::Status ta_determinize(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &dfa, ::mata::ffi::TreeSubsets &map) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_determinize(automaton, dfa, map, &return$.value);
  return ::std::move(return$.value);
}

// Stores the part of a tree automaton that is on accepting runs, and the states that are left with their old
// numbers.
::mata::ffi::Status ta_trim(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &trimmed, ::mata::ffi::StateBuffer &kept) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_trim(automaton, trimmed, kept, &return$.value);
  return ::std::move(return$.value);
}

// Stores a tree automaton for the trees that both automata accept.
::mata::ffi::Status ta_intersection(::mata::ffi::TreeParts const &left, ::mata::ffi::TreeParts const &right, ::mata::ffi::TreeStore &intersection) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_intersection(left, right, intersection, &return$.value);
  return ::std::move(return$.value);
}

// Stores whether `bigger` accepts all trees of `smaller`. If it does not, such a tree is stored too.
::mata::ffi::Status ta_is_included(::mata::ffi::TreeParts const &smaller, ::mata::ffi::TreeParts const &bigger, bool &is_included, ::mata::ffi::FoundTree &rejected) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_is_included(smaller, bigger, is_included, rejected, &return$.value);
  return ::std::move(return$.value);
}

// Relates each state to the states that simulate it. The relation is empty and has the size of the automaton.
::mata::ffi::Status ta_simulation(::mata::ffi::TreeParts const &automaton, ::mata::ta::SimulationDirection direction, ::mata::ffi::SimulationRelation &simulation) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_simulation(automaton, direction, simulation, &return$.value);
  return ::std::move(return$.value);
}

// Stores a tree automaton for the same trees in which the states are merged that simulate each other downward.
::mata::ffi::Status ta_reduce_downward(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_reduce_downward(automaton, reduced, &return$.value);
  return ::std::move(return$.value);
}

// Does the same with the composition of the downward and the upward simulation.
::mata::ffi::Status ta_reduce_composed(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_reduce_composed(automaton, reduced, &return$.value);
  return ::std::move(return$.value);
}

// Stores a tree automaton with the states merged that have trees in common with the same states of the
// predicates, or with the same whole predicates if `whole_languages`.
::mata::ffi::Status ta_collapse_by_predicates(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreePartsList predicates, bool whole_languages, ::mata::ffi::TreeStore &collapsed) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::TreePartsList> predicates$(::std::move(predicates));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_collapse_by_predicates(automaton, &predicates$.value, whole_languages, collapsed, &return$.value);
  return ::std::move(return$.value);
}

// Stores a tree automaton with the states merged that agree on all contexts of depth at most `height`.
::mata::ffi::Status ta_collapse_by_height(::mata::ffi::TreeParts const &automaton, ::std::size_t height, ::mata::ffi::TreeStore &collapsed) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_collapse_by_height(automaton, height, collapsed, &return$.value);
  return ::std::move(return$.value);
}

// Stores the transducer that writes what `transducer` reads and reads what it writes.
::mata::ffi::Status tt_invert(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeStore &inverted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_invert(transducer, inverted, &return$.value);
  return ::std::move(return$.value);
}

// Stores a tree automaton for the trees that a transducer writes when it reads those of `input`.
::mata::ffi::Status tt_apply(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeParts const &input, ::mata::ffi::TreeStore &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_apply(transducer, input, output, &return$.value);
  return ::std::move(return$.value);
}

// Reads the only tree automaton in a text and hands the names of its states over.
::mata::ffi::Status ta_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_read_mata(&text$.value, names, symbols, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Reads the only tree transducer in a text in the same way.
::mata::ffi::Status tt_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Text> text$(::std::move(text));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_read_mata(&text$.value, names, symbols, transducer, &return$.value);
  return ::std::move(return$.value);
}

// Builds a tree automaton from a section and hands the names of its states over.
::mata::ffi::Status ta_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_build_from_section(header, body, names, symbols, automaton, &return$.value);
  return ::std::move(return$.value);
}

// Builds a tree transducer from a section in the same way.
::mata::ffi::Status tt_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_build_from_section(header, body, names, symbols, transducer, &return$.value);
  return ::std::move(return$.value);
}

// Writes a tree automaton in the `.mata` format. Without an alphabet, symbols are numbers and the text does not
// say that they have names.
::mata::ffi::Status ta_write_mata(::mata::ffi::TreeParts const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$ta_write_mata(automaton, names, output, &return$.value);
  return ::std::move(return$.value);
}

// Writes a tree transducer in the same way.
::mata::ffi::Status tt_write_mata(::mata::ffi::TreeParts const &transducer, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$tt_write_mata(transducer, names, output, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
