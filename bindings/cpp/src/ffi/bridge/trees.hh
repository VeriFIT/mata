// Made from bindings/cpp/mata-cpp/src/trees.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../parser.hh"
#include "../text.hh"
#include "../trees.hh"
#include <cstddef>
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

namespace ffi {
// Checks that a tree automaton has all states of its rules and all its final states.
::mata::ffi::Status ta_validate(::mata::ffi::TreeParts const &automaton) noexcept;

// Checks that a transducer has all states of its rules and all its final states.
::mata::ffi::Status tt_validate(::mata::ffi::TreeParts const &transducer) noexcept;

// Stores the states that the root of a tree can get, sorted.
::mata::ffi::Status ta_evaluate(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeNodeList tree, ::mata::ffi::StateBuffer &states) noexcept;

// Stores whether a tree automaton accepts no tree. If it accepts one, it is stored too.
::mata::ffi::Status ta_is_lang_empty(::mata::ffi::TreeParts const &automaton, bool &is_empty, ::mata::ffi::FoundTree &accepted) noexcept;

// Stores whether no two rules differ only in their targets.
::mata::ffi::Status ta_is_deterministic(::mata::ffi::TreeParts const &automaton, bool &is_deterministic) noexcept;

// Stores a deterministic automaton for the same trees and the sets of states that its states stand for.
::mata::ffi::Status ta_determinize(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &dfa, ::mata::ffi::TreeSubsets &map) noexcept;

// Stores the part of a tree automaton that is on accepting runs, and the states that are left with their old
// numbers.
::mata::ffi::Status ta_trim(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &trimmed, ::mata::ffi::StateBuffer &kept) noexcept;

// Stores a tree automaton for the trees that both automata accept.
::mata::ffi::Status ta_intersection(::mata::ffi::TreeParts const &left, ::mata::ffi::TreeParts const &right, ::mata::ffi::TreeStore &intersection) noexcept;

// Stores whether `bigger` accepts all trees of `smaller`. If it does not, such a tree is stored too.
::mata::ffi::Status ta_is_included(::mata::ffi::TreeParts const &smaller, ::mata::ffi::TreeParts const &bigger, bool &is_included, ::mata::ffi::FoundTree &rejected) noexcept;

// Relates each state to the states that simulate it. The relation is empty and has the size of the automaton.
::mata::ffi::Status ta_simulation(::mata::ffi::TreeParts const &automaton, ::mata::ta::SimulationDirection direction, ::mata::ffi::SimulationRelation &simulation) noexcept;

// Stores a tree automaton for the same trees in which the states are merged that simulate each other downward.
::mata::ffi::Status ta_reduce_downward(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced) noexcept;

// Does the same with the composition of the downward and the upward simulation.
::mata::ffi::Status ta_reduce_composed(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreeStore &reduced) noexcept;

// Stores a tree automaton with the states merged that have trees in common with the same states of the
// predicates, or with the same whole predicates if `whole_languages`.
::mata::ffi::Status ta_collapse_by_predicates(::mata::ffi::TreeParts const &automaton, ::mata::ffi::TreePartsList predicates, bool whole_languages, ::mata::ffi::TreeStore &collapsed) noexcept;

// Stores a tree automaton with the states merged that agree on all contexts of depth at most `height`.
::mata::ffi::Status ta_collapse_by_height(::mata::ffi::TreeParts const &automaton, ::std::size_t height, ::mata::ffi::TreeStore &collapsed) noexcept;

// Stores the transducer that writes what `transducer` reads and reads what it writes.
::mata::ffi::Status tt_invert(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeStore &inverted) noexcept;

// Stores a tree automaton for the trees that a transducer writes when it reads those of `input`.
::mata::ffi::Status tt_apply(::mata::ffi::TreeParts const &transducer, ::mata::ffi::TreeParts const &input, ::mata::ffi::TreeStore &output) noexcept;

// Reads the only tree automaton in a text and hands the names of its states over.
::mata::ffi::Status ta_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton) noexcept;

// Reads the only tree transducer in a text in the same way.
::mata::ffi::Status tt_read_mata(::mata::ffi::Text text, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer) noexcept;

// Builds a tree automaton from a section and hands the names of its states over.
::mata::ffi::Status ta_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &automaton) noexcept;

// Builds a tree transducer from a section in the same way.
::mata::ffi::Status tt_build_from_section(::mata::ffi::SectionHeader const &header, ::mata::ffi::SectionBody &body, ::mata::ffi::StateNames &names, ::mata::ffi::SymbolReader &symbols, ::mata::ffi::TreeStore &transducer) noexcept;

// Writes a tree automaton in the `.mata` format. Without an alphabet, symbols are numbers and the text does not
// say that they have names.
::mata::ffi::Status ta_write_mata(::mata::ffi::TreeParts const &automaton, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept;

// Writes a tree transducer in the same way.
::mata::ffi::Status tt_write_mata(::mata::ffi::TreeParts const &transducer, ::mata::ffi::SymbolNamer &names, ::mata::ffi::Output &output) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
