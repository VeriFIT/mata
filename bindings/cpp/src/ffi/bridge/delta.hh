// Made from bindings/cpp/mata-cpp/src/delta.rs by the test `bridges` of that crate. Do not edit.
#pragma once
#include "../bridge.hh"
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
    enum class Sizes : ::std::uint8_t;
    struct StateBlock;
  }
}

namespace mata {
namespace ffi {
#ifndef CXXBRIDGE1_ENUM_mata$ffi$Sizes
#define CXXBRIDGE1_ENUM_mata$ffi$Sizes
// The sizes of objects in words of the machine. The assertions for both languages compare with them.
enum class Sizes : ::std::uint8_t {
  // A relation.
  Delta = 9,
  // A list of entries or levels.
  List = 3,
};
#endif // CXXBRIDGE1_ENUM_mata$ffi$Sizes

#ifndef CXXBRIDGE1_STRUCT_mata$ffi$StateBlock
#define CXXBRIDGE1_STRUCT_mata$ffi$StateBlock
// Where the sorted states of a set are. They stay there until the set changes.
struct StateBlock final {
  ::mata::ffi::State const *start CXX_DEFAULT_VALUE(nullptr);
  ::std::size_t size CXX_DEFAULT_VALUE(0);

  using IsRelocatable = ::std::true_type;
};
#endif // CXXBRIDGE1_STRUCT_mata$ffi$StateBlock

void create_delta(::mata::ffi::DeltaPlace &place) noexcept;

void copy_delta(::mata::ffi::Delta const &object, ::mata::ffi::DeltaPlace &place) noexcept;

void destroy_delta(::mata::ffi::Delta &object) noexcept;

void create_interval_delta(::mata::ffi::IntervalDeltaPlace &place) noexcept;

void copy_interval_delta(::mata::ffi::IntervalDelta const &object, ::mata::ffi::IntervalDeltaPlace &place) noexcept;

void destroy_interval_delta(::mata::ffi::IntervalDelta &object) noexcept;

void create_post(::mata::ffi::StatePostPlace &place) noexcept;

void copy_post(::mata::ffi::StatePost const &object, ::mata::ffi::StatePostPlace &place) noexcept;

void destroy_post(::mata::ffi::StatePost &object) noexcept;

void create_interval_post(::mata::ffi::IntervalPostPlace &place) noexcept;

void copy_interval_post(::mata::ffi::IntervalPost const &object, ::mata::ffi::IntervalPostPlace &place) noexcept;

void destroy_interval_post(::mata::ffi::IntervalPost &object) noexcept;

void create_states(::mata::ffi::StatesPlace &place) noexcept;

void copy_states(::mata::ffi::States const &object, ::mata::ffi::StatesPlace &place) noexcept;

void destroy_states(::mata::ffi::States &object) noexcept;

void create_levels(::mata::ffi::LevelItemsPlace &place) noexcept;

void copy_levels(::mata::ffi::LevelItems const &object, ::mata::ffi::LevelItemsPlace &place) noexcept;

void destroy_levels(::mata::ffi::LevelItems &object) noexcept;

void destroy_targets(::mata::ffi::Targets &object) noexcept;

// The post of `source`, which stays there until states are added. A state without a post gets one.
::mata::ffi::StatePost *delta_post(::mata::ffi::Delta &delta, ::mata::ffi::State source) noexcept;

::mata::ffi::IntervalPost *delta_post(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source) noexcept;

// Stores the sorted symbols of all transitions.
void delta_used_symbols(::mata::ffi::Delta const &delta, ::mata::ffi::Word &symbols) noexcept;

// The number of transitions.
::std::size_t delta_num_transitions(::mata::ffi::Delta const &delta) noexcept;

::std::size_t delta_num_transitions(::mata::ffi::IntervalDelta const &delta) noexcept;

// Whether every entry has exactly one target.
bool delta_has_unique_targets(::mata::ffi::Delta const &delta) noexcept;

// Makes sure that the states below `num_states` have a post.
::mata::ffi::Status delta_allocate(::mata::ffi::Delta &delta, ::std::size_t num_states) noexcept;

::mata::ffi::Status delta_allocate(::mata::ffi::IntervalDelta &delta, ::std::size_t num_states) noexcept;

// Makes room for the posts of `num_states` states in total.
::mata::ffi::Status delta_reserve(::mata::ffi::Delta &delta, ::std::size_t num_states) noexcept;

// Removes all states and transitions.
void delta_clear(::mata::ffi::Delta &delta) noexcept;

void delta_clear(::mata::ffi::IntervalDelta &delta) noexcept;

// Adds a transition between states of the relation.
void delta_insert(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::std::uint32_t symbol, ::mata::ffi::State target) noexcept;

// Adds the transitions of an entry, which loses its targets, to those from `source`.
::mata::ffi::Status delta_add_entry(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::mata::ffi::SymbolPost &entry) noexcept;

// Adds transitions in any order.
::mata::ffi::Status delta_add_transitions(::mata::ffi::Delta &delta, ::mata::ffi::TransitionList transitions) noexcept;

// Removes a transition and returns whether it was there.
bool delta_remove(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::std::uint32_t symbol, ::mata::ffi::State target) noexcept;

// Moves the states of `other` behind those of `delta`, where the state `q` becomes `offset + q`.
::mata::ffi::Status delta_append_shifted(::mata::ffi::Delta &delta, ::mata::ffi::Delta &other, ::mata::ffi::State offset) noexcept;

::mata::ffi::Status delta_append_shifted(::mata::ffi::IntervalDelta &delta, ::mata::ffi::IntervalDelta &other, ::mata::ffi::State offset) noexcept;

// Removes the states whose item in `is_staying` is 0, with their transitions, and renames the others.
//
// The names in `renaming` are 0, 1, 2 and so on for the states that stay, and anything for the others. States
// without an item in both lists are removed.
::mata::ffi::Status delta_defragment(::mata::ffi::Delta &delta, ::mata::ffi::ByteList is_staying, ::mata::ffi::StateList renaming) noexcept;

::mata::ffi::Status delta_defragment(::mata::ffi::IntervalDelta &delta, ::mata::ffi::ByteList is_staying, ::mata::ffi::StateList renaming) noexcept;

// Stores the relation with every transition turned around, on at least `num_states` states.
::mata::ffi::Status delta_revert(::mata::ffi::Delta const &delta, ::std::size_t num_states, ::mata::ffi::Delta &reverted) noexcept;

::mata::ffi::Status delta_revert(::mata::ffi::IntervalDelta const &delta, ::std::size_t num_states, ::mata::ffi::IntervalDelta &reverted) noexcept;

// Adds the transitions from `source` to `target` under the symbols of `interval`.
::mata::ffi::Status delta_insert(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept;

// Removes the transitions from `source` to `target` under the symbols of `interval`.
::mata::ffi::Status delta_remove(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept;

// Removes the states after the last one that a transition leaves or enters.
::mata::ffi::Status delta_drop_unused_states(::mata::ffi::IntervalDelta &delta) noexcept;

// Removes the entries from the index `first` to before the index `last`.
::mata::ffi::Status post_erase(::mata::ffi::StatePost &post, ::std::size_t first, ::std::size_t last) noexcept;

// Moves an entry, which loses its targets, to the index `index`.
::mata::ffi::Status post_insert(::mata::ffi::StatePost &post, ::std::size_t index, ::mata::ffi::SymbolPost &entry) noexcept;

// Makes room for `num_entries` entries in total.
::mata::ffi::Status post_reserve(::mata::ffi::StatePost &post, ::std::size_t num_entries) noexcept;

::mata::ffi::Status post_reserve(::mata::ffi::IntervalPost &post, ::std::size_t num_entries) noexcept;

// Adds the transitions to `target` under the symbols of `interval`.
::mata::ffi::Status post_insert(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept;

// Adds the transitions under the symbols of `interval` to each of the sorted `targets`.
::mata::ffi::Status post_insert_all(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::StateList targets) noexcept;

// Removes the transitions to `target` under the symbols of `interval`.
::mata::ffi::Status post_remove(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept;

// Removes all transitions, but keeps the memory.
void post_clear(::mata::ffi::IntervalPost &post) noexcept;

// Stores the post with the given moves, which can come in any order and overlap.
::mata::ffi::Status post_from_moves(::mata::ffi::IntervalMoveList moves, ::mata::ffi::IntervalPost &post) noexcept;

// The place of the states.
::mata::ffi::StateBlock targets_block(::mata::ffi::Targets const &targets) noexcept;

// The number of states for which there is room.
::std::size_t targets_capacity(::mata::ffi::Targets const &targets) noexcept;

// Makes room for `num_states` states in total.
::mata::ffi::Status targets_reserve(::mata::ffi::Targets &targets, ::std::size_t num_states) noexcept;

// Adds a state and returns its address, which stays valid until the targets change. Stores whether the state is
// new.
::mata::ffi::State const *targets_insert(::mata::ffi::Targets &targets, ::mata::ffi::State state, bool &is_new) noexcept;

// Copies `states` to the place of the states from the index `first` to before the index `last`.
//
// The new states must not belong to `targets`.
::mata::ffi::Status targets_splice(::mata::ffi::Targets &targets, ::std::size_t first, ::std::size_t last, ::mata::ffi::StateList states) noexcept;

// Adds a state, which extends the domain if it has to.
::mata::ffi::Status states_insert(::mata::ffi::States &states, ::mata::ffi::State state) noexcept;

// Removes a state if it is there. The last member takes its place in the order.
void states_remove(::mata::ffi::States &states, ::mata::ffi::State state) noexcept;

// Removes all members and keeps the domain.
void states_clear(::mata::ffi::States &states) noexcept;

// Makes the domain cover at least `size` states.
::mata::ffi::Status states_extend_domain(::mata::ffi::States &states, ::std::size_t size) noexcept;

// Shrinks the domain to the largest member.
void states_shrink_domain(::mata::ffi::States &states) noexcept;

// Makes room for `num_levels` levels in total.
::mata::ffi::Status levels_reserve(::mata::ffi::LevelItems &levels, ::std::size_t num_levels) noexcept;

// Removes the last levels or adds more of `level`, so that there are `num_levels` in total.
::mata::ffi::Status levels_resize(::mata::ffi::LevelItems &levels, ::std::size_t num_levels, ::std::uint32_t level) noexcept;

// Gives back the memory that the levels do not need.
void levels_shrink_to_fit(::mata::ffi::LevelItems &levels) noexcept;

// Copies `new_levels` to the place of the levels from the index `first` to before the index `last`.
//
// The new levels must not belong to `levels`.
::mata::ffi::Status levels_splice(::mata::ffi::LevelItems &levels, ::std::size_t first, ::std::size_t last, ::mata::ffi::LevelList new_levels) noexcept;
} // namespace ffi
} // namespace mata

#ifdef __clang__
#pragma clang diagnostic pop
#endif // __clang__
