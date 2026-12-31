// Made from bindings/cpp/mata-cpp/src/delta.rs by the test `bridges` of that crate. Do not edit.
#include "../bridge.hh"
#include <cstddef>
#include <cstdint>
#include <new>
#include <type_traits>
#include <utility>

#ifdef __GNUC__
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
} // namespace ffi
} // namespace mata

static_assert(
    ::rust::IsRelocatable<::mata::ffi::ByteList>::value,
    "type mata::ffi::ByteList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `delta_defragment`, `interval_delta_defragment` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Interval>::value,
    "type mata::ffi::Interval should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_delta_insert`, `interval_delta_remove`, `interval_post_insert` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::IntervalMoveList>::value,
    "type mata::ffi::IntervalMoveList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `interval_post_from_moves` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::LevelList>::value,
    "type mata::ffi::LevelList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `levels_splice` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::State>::value,
    "type mata::ffi::State should be trivially move constructible and trivially destructible in C++ to be used as an argument of `delta_post`, `interval_delta_post`, `delta_insert` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::StateList>::value,
    "type mata::ffi::StateList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `delta_defragment`, `interval_delta_defragment`, `interval_post_insert_all` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::Status>::value,
    "type mata::ffi::Status should be trivially move constructible and trivially destructible in C++ to be used as a return value of `delta_allocate`, `interval_delta_allocate`, `delta_reserve` in Rust");
static_assert(
    ::rust::IsRelocatable<::mata::ffi::TransitionList>::value,
    "type mata::ffi::TransitionList should be trivially move constructible and trivially destructible in C++ to be used as an argument of `delta_add_transitions` in Rust");

namespace mata {
namespace ffi {
extern "C" {
void mata$ffi$cxxbridge1$206$create_delta(::mata::ffi::DeltaPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_delta(::mata::ffi::Delta const &object, ::mata::ffi::DeltaPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_delta(::mata::ffi::Delta &object) noexcept;

void mata$ffi$cxxbridge1$206$create_interval_delta(::mata::ffi::IntervalDeltaPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_interval_delta(::mata::ffi::IntervalDelta const &object, ::mata::ffi::IntervalDeltaPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_interval_delta(::mata::ffi::IntervalDelta &object) noexcept;

void mata$ffi$cxxbridge1$206$create_post(::mata::ffi::StatePostPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_post(::mata::ffi::StatePost const &object, ::mata::ffi::StatePostPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_post(::mata::ffi::StatePost &object) noexcept;

void mata$ffi$cxxbridge1$206$create_interval_post(::mata::ffi::IntervalPostPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_interval_post(::mata::ffi::IntervalPost const &object, ::mata::ffi::IntervalPostPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_interval_post(::mata::ffi::IntervalPost &object) noexcept;

void mata$ffi$cxxbridge1$206$create_states(::mata::ffi::StatesPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_states(::mata::ffi::States const &object, ::mata::ffi::StatesPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_states(::mata::ffi::States &object) noexcept;

void mata$ffi$cxxbridge1$206$create_levels(::mata::ffi::LevelItemsPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$copy_levels(::mata::ffi::LevelItems const &object, ::mata::ffi::LevelItemsPlace &place) noexcept;

void mata$ffi$cxxbridge1$206$destroy_levels(::mata::ffi::LevelItems &object) noexcept;

void mata$ffi$cxxbridge1$206$destroy_targets(::mata::ffi::Targets &object) noexcept;

::mata::ffi::StatePost *mata$ffi$cxxbridge1$206$delta_post(::mata::ffi::Delta &delta, ::mata::ffi::State *source) noexcept;

::mata::ffi::IntervalPost *mata$ffi$cxxbridge1$206$interval_delta_post(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State *source) noexcept;

void mata$ffi$cxxbridge1$206$delta_used_symbols(::mata::ffi::Delta const &delta, ::mata::ffi::Word &symbols) noexcept;

::std::size_t mata$ffi$cxxbridge1$206$delta_num_transitions(::mata::ffi::Delta const &delta) noexcept;

::std::size_t mata$ffi$cxxbridge1$206$interval_delta_num_transitions(::mata::ffi::IntervalDelta const &delta) noexcept;

bool mata$ffi$cxxbridge1$206$delta_has_unique_targets(::mata::ffi::Delta const &delta) noexcept;

void mata$ffi$cxxbridge1$206$delta_allocate(::mata::ffi::Delta &delta, ::std::size_t num_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_allocate(::mata::ffi::IntervalDelta &delta, ::std::size_t num_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$delta_reserve(::mata::ffi::Delta &delta, ::std::size_t num_states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$delta_clear(::mata::ffi::Delta &delta) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_clear(::mata::ffi::IntervalDelta &delta) noexcept;

void mata$ffi$cxxbridge1$206$delta_insert(::mata::ffi::Delta &delta, ::mata::ffi::State *source, ::std::uint32_t symbol, ::mata::ffi::State *target) noexcept;

void mata$ffi$cxxbridge1$206$delta_add_entry(::mata::ffi::Delta &delta, ::mata::ffi::State *source, ::mata::ffi::SymbolPost &entry, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$delta_add_transitions(::mata::ffi::Delta &delta, ::mata::ffi::TransitionList *transitions, ::mata::ffi::Status *return$) noexcept;

bool mata$ffi$cxxbridge1$206$delta_remove(::mata::ffi::Delta &delta, ::mata::ffi::State *source, ::std::uint32_t symbol, ::mata::ffi::State *target) noexcept;

void mata$ffi$cxxbridge1$206$delta_append_shifted(::mata::ffi::Delta &delta, ::mata::ffi::Delta &other, ::mata::ffi::State *offset, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_append_shifted(::mata::ffi::IntervalDelta &delta, ::mata::ffi::IntervalDelta &other, ::mata::ffi::State *offset, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$delta_defragment(::mata::ffi::Delta &delta, ::mata::ffi::ByteList *is_staying, ::mata::ffi::StateList *renaming, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_defragment(::mata::ffi::IntervalDelta &delta, ::mata::ffi::ByteList *is_staying, ::mata::ffi::StateList *renaming, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$delta_revert(::mata::ffi::Delta const &delta, ::std::size_t num_states, ::mata::ffi::Delta &reverted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_revert(::mata::ffi::IntervalDelta const &delta, ::std::size_t num_states, ::mata::ffi::IntervalDelta &reverted, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_insert(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State *source, ::mata::ffi::Interval *interval, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_remove(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State *source, ::mata::ffi::Interval *interval, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_delta_drop_unused_states(::mata::ffi::IntervalDelta &delta, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$post_erase(::mata::ffi::StatePost &post, ::std::size_t first, ::std::size_t last, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$post_insert(::mata::ffi::StatePost &post, ::std::size_t index, ::mata::ffi::SymbolPost &entry, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$post_reserve(::mata::ffi::StatePost &post, ::std::size_t num_entries, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_reserve(::mata::ffi::IntervalPost &post, ::std::size_t num_entries, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_insert(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval *interval, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_insert_all(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval *interval, ::mata::ffi::StateList *targets, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_remove(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval *interval, ::mata::ffi::State *target, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_clear(::mata::ffi::IntervalPost &post) noexcept;

void mata$ffi$cxxbridge1$206$interval_post_from_moves(::mata::ffi::IntervalMoveList *moves, ::mata::ffi::IntervalPost &post, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$targets_block(::mata::ffi::Targets const &targets, ::mata::ffi::StateBlock *return$) noexcept;

::std::size_t mata$ffi$cxxbridge1$206$targets_capacity(::mata::ffi::Targets const &targets) noexcept;

void mata$ffi$cxxbridge1$206$targets_reserve(::mata::ffi::Targets &targets, ::std::size_t num_states, ::mata::ffi::Status *return$) noexcept;

::mata::ffi::State const *mata$ffi$cxxbridge1$206$targets_insert(::mata::ffi::Targets &targets, ::mata::ffi::State *state, bool &is_new) noexcept;

void mata$ffi$cxxbridge1$206$targets_splice(::mata::ffi::Targets &targets, ::std::size_t first, ::std::size_t last, ::mata::ffi::StateList *states, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$states_insert(::mata::ffi::States &states, ::mata::ffi::State *state, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$states_remove(::mata::ffi::States &states, ::mata::ffi::State *state) noexcept;

void mata$ffi$cxxbridge1$206$states_clear(::mata::ffi::States &states) noexcept;

void mata$ffi$cxxbridge1$206$states_extend_domain(::mata::ffi::States &states, ::std::size_t size, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$states_shrink_domain(::mata::ffi::States &states) noexcept;

void mata$ffi$cxxbridge1$206$levels_reserve(::mata::ffi::LevelItems &levels, ::std::size_t num_levels, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$levels_resize(::mata::ffi::LevelItems &levels, ::std::size_t num_levels, ::std::uint32_t level, ::mata::ffi::Status *return$) noexcept;

void mata$ffi$cxxbridge1$206$levels_shrink_to_fit(::mata::ffi::LevelItems &levels) noexcept;

void mata$ffi$cxxbridge1$206$levels_splice(::mata::ffi::LevelItems &levels, ::std::size_t first, ::std::size_t last, ::mata::ffi::LevelList *new_levels, ::mata::ffi::Status *return$) noexcept;
} // extern "C"

void create_delta(::mata::ffi::DeltaPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_delta(place);
}

void copy_delta(::mata::ffi::Delta const &object, ::mata::ffi::DeltaPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_delta(object, place);
}

void destroy_delta(::mata::ffi::Delta &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_delta(object);
}

void create_interval_delta(::mata::ffi::IntervalDeltaPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_interval_delta(place);
}

void copy_interval_delta(::mata::ffi::IntervalDelta const &object, ::mata::ffi::IntervalDeltaPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_interval_delta(object, place);
}

void destroy_interval_delta(::mata::ffi::IntervalDelta &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_interval_delta(object);
}

void create_post(::mata::ffi::StatePostPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_post(place);
}

void copy_post(::mata::ffi::StatePost const &object, ::mata::ffi::StatePostPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_post(object, place);
}

void destroy_post(::mata::ffi::StatePost &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_post(object);
}

void create_interval_post(::mata::ffi::IntervalPostPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_interval_post(place);
}

void copy_interval_post(::mata::ffi::IntervalPost const &object, ::mata::ffi::IntervalPostPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_interval_post(object, place);
}

void destroy_interval_post(::mata::ffi::IntervalPost &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_interval_post(object);
}

void create_states(::mata::ffi::StatesPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_states(place);
}

void copy_states(::mata::ffi::States const &object, ::mata::ffi::StatesPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_states(object, place);
}

void destroy_states(::mata::ffi::States &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_states(object);
}

void create_levels(::mata::ffi::LevelItemsPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$create_levels(place);
}

void copy_levels(::mata::ffi::LevelItems const &object, ::mata::ffi::LevelItemsPlace &place) noexcept {
  mata$ffi$cxxbridge1$206$copy_levels(object, place);
}

void destroy_levels(::mata::ffi::LevelItems &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_levels(object);
}

void destroy_targets(::mata::ffi::Targets &object) noexcept {
  mata$ffi$cxxbridge1$206$destroy_targets(object);
}

// The post of `source`, which stays there until states are added. A state without a post gets one.
::mata::ffi::StatePost *delta_post(::mata::ffi::Delta &delta, ::mata::ffi::State source) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  return mata$ffi$cxxbridge1$206$delta_post(delta, &source$.value);
}

::mata::ffi::IntervalPost *delta_post(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  return mata$ffi$cxxbridge1$206$interval_delta_post(delta, &source$.value);
}

// Stores the sorted symbols of all transitions.
void delta_used_symbols(::mata::ffi::Delta const &delta, ::mata::ffi::Word &symbols) noexcept {
  mata$ffi$cxxbridge1$206$delta_used_symbols(delta, symbols);
}

// The number of transitions.
::std::size_t delta_num_transitions(::mata::ffi::Delta const &delta) noexcept {
  return mata$ffi$cxxbridge1$206$delta_num_transitions(delta);
}

::std::size_t delta_num_transitions(::mata::ffi::IntervalDelta const &delta) noexcept {
  return mata$ffi$cxxbridge1$206$interval_delta_num_transitions(delta);
}

// Whether every entry has exactly one target.
bool delta_has_unique_targets(::mata::ffi::Delta const &delta) noexcept {
  return mata$ffi$cxxbridge1$206$delta_has_unique_targets(delta);
}

// Makes sure that the states below `num_states` have a post.
::mata::ffi::Status delta_allocate(::mata::ffi::Delta &delta, ::std::size_t num_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_allocate(delta, num_states, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status delta_allocate(::mata::ffi::IntervalDelta &delta, ::std::size_t num_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_allocate(delta, num_states, &return$.value);
  return ::std::move(return$.value);
}

// Makes room for the posts of `num_states` states in total.
::mata::ffi::Status delta_reserve(::mata::ffi::Delta &delta, ::std::size_t num_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_reserve(delta, num_states, &return$.value);
  return ::std::move(return$.value);
}

// Removes all states and transitions.
void delta_clear(::mata::ffi::Delta &delta) noexcept {
  mata$ffi$cxxbridge1$206$delta_clear(delta);
}

void delta_clear(::mata::ffi::IntervalDelta &delta) noexcept {
  mata$ffi$cxxbridge1$206$interval_delta_clear(delta);
}

// Adds a transition between states of the relation.
void delta_insert(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::std::uint32_t symbol, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  mata$ffi$cxxbridge1$206$delta_insert(delta, &source$.value, symbol, &target$.value);
}

// Adds the transitions of an entry, which loses its targets, to those from `source`.
::mata::ffi::Status delta_add_entry(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::mata::ffi::SymbolPost &entry) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_add_entry(delta, &source$.value, entry, &return$.value);
  return ::std::move(return$.value);
}

// Adds transitions in any order.
::mata::ffi::Status delta_add_transitions(::mata::ffi::Delta &delta, ::mata::ffi::TransitionList transitions) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::TransitionList> transitions$(::std::move(transitions));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_add_transitions(delta, &transitions$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes a transition and returns whether it was there.
bool delta_remove(::mata::ffi::Delta &delta, ::mata::ffi::State source, ::std::uint32_t symbol, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  return mata$ffi$cxxbridge1$206$delta_remove(delta, &source$.value, symbol, &target$.value);
}

// Moves the states of `other` behind those of `delta`, where the state `q` becomes `offset + q`.
::mata::ffi::Status delta_append_shifted(::mata::ffi::Delta &delta, ::mata::ffi::Delta &other, ::mata::ffi::State offset) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> offset$(::std::move(offset));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_append_shifted(delta, other, &offset$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status delta_append_shifted(::mata::ffi::IntervalDelta &delta, ::mata::ffi::IntervalDelta &other, ::mata::ffi::State offset) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> offset$(::std::move(offset));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_append_shifted(delta, other, &offset$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes the states whose item in `is_staying` is 0, with their transitions, and renames the others.
//
// The names in `renaming` are 0, 1, 2 and so on for the states that stay, and anything for the others. States
// without an item in both lists are removed.
::mata::ffi::Status delta_defragment(::mata::ffi::Delta &delta, ::mata::ffi::ByteList is_staying, ::mata::ffi::StateList renaming) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_staying$(::std::move(is_staying));
  ::rust::ManuallyDrop<::mata::ffi::StateList> renaming$(::std::move(renaming));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_defragment(delta, &is_staying$.value, &renaming$.value, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status delta_defragment(::mata::ffi::IntervalDelta &delta, ::mata::ffi::ByteList is_staying, ::mata::ffi::StateList renaming) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::ByteList> is_staying$(::std::move(is_staying));
  ::rust::ManuallyDrop<::mata::ffi::StateList> renaming$(::std::move(renaming));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_defragment(delta, &is_staying$.value, &renaming$.value, &return$.value);
  return ::std::move(return$.value);
}

// Stores the relation with every transition turned around, on at least `num_states` states.
::mata::ffi::Status delta_revert(::mata::ffi::Delta const &delta, ::std::size_t num_states, ::mata::ffi::Delta &reverted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$delta_revert(delta, num_states, reverted, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status delta_revert(::mata::ffi::IntervalDelta const &delta, ::std::size_t num_states, ::mata::ffi::IntervalDelta &reverted) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_revert(delta, num_states, reverted, &return$.value);
  return ::std::move(return$.value);
}

// Adds the transitions from `source` to `target` under the symbols of `interval`.
::mata::ffi::Status delta_insert(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::Interval> interval$(::std::move(interval));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_insert(delta, &source$.value, &interval$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes the transitions from `source` to `target` under the symbols of `interval`.
::mata::ffi::Status delta_remove(::mata::ffi::IntervalDelta &delta, ::mata::ffi::State source, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> source$(::std::move(source));
  ::rust::ManuallyDrop<::mata::ffi::Interval> interval$(::std::move(interval));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_remove(delta, &source$.value, &interval$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes the states after the last one that a transition leaves or enters.
::mata::ffi::Status delta_drop_unused_states(::mata::ffi::IntervalDelta &delta) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_delta_drop_unused_states(delta, &return$.value);
  return ::std::move(return$.value);
}

// Removes the entries from the index `first` to before the index `last`.
::mata::ffi::Status post_erase(::mata::ffi::StatePost &post, ::std::size_t first, ::std::size_t last) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$post_erase(post, first, last, &return$.value);
  return ::std::move(return$.value);
}

// Moves an entry, which loses its targets, to the index `index`.
::mata::ffi::Status post_insert(::mata::ffi::StatePost &post, ::std::size_t index, ::mata::ffi::SymbolPost &entry) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$post_insert(post, index, entry, &return$.value);
  return ::std::move(return$.value);
}

// Makes room for `num_entries` entries in total.
::mata::ffi::Status post_reserve(::mata::ffi::StatePost &post, ::std::size_t num_entries) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$post_reserve(post, num_entries, &return$.value);
  return ::std::move(return$.value);
}

::mata::ffi::Status post_reserve(::mata::ffi::IntervalPost &post, ::std::size_t num_entries) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post_reserve(post, num_entries, &return$.value);
  return ::std::move(return$.value);
}

// Adds the transitions to `target` under the symbols of `interval`.
::mata::ffi::Status post_insert(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Interval> interval$(::std::move(interval));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post_insert(post, &interval$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

// Adds the transitions under the symbols of `interval` to each of the sorted `targets`.
::mata::ffi::Status post_insert_all(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::StateList targets) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Interval> interval$(::std::move(interval));
  ::rust::ManuallyDrop<::mata::ffi::StateList> targets$(::std::move(targets));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post_insert_all(post, &interval$.value, &targets$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes the transitions to `target` under the symbols of `interval`.
::mata::ffi::Status post_remove(::mata::ffi::IntervalPost &post, ::mata::ffi::Interval interval, ::mata::ffi::State target) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::Interval> interval$(::std::move(interval));
  ::rust::ManuallyDrop<::mata::ffi::State> target$(::std::move(target));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post_remove(post, &interval$.value, &target$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes all transitions, but keeps the memory.
void post_clear(::mata::ffi::IntervalPost &post) noexcept {
  mata$ffi$cxxbridge1$206$interval_post_clear(post);
}

// Stores the post with the given moves, which can come in any order and overlap.
::mata::ffi::Status post_from_moves(::mata::ffi::IntervalMoveList moves, ::mata::ffi::IntervalPost &post) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::IntervalMoveList> moves$(::std::move(moves));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$interval_post_from_moves(&moves$.value, post, &return$.value);
  return ::std::move(return$.value);
}

// The place of the states.
::mata::ffi::StateBlock targets_block(::mata::ffi::Targets const &targets) noexcept {
  ::rust::MaybeUninit<::mata::ffi::StateBlock> return$;
  mata$ffi$cxxbridge1$206$targets_block(targets, &return$.value);
  return ::std::move(return$.value);
}

// The number of states for which there is room.
::std::size_t targets_capacity(::mata::ffi::Targets const &targets) noexcept {
  return mata$ffi$cxxbridge1$206$targets_capacity(targets);
}

// Makes room for `num_states` states in total.
::mata::ffi::Status targets_reserve(::mata::ffi::Targets &targets, ::std::size_t num_states) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$targets_reserve(targets, num_states, &return$.value);
  return ::std::move(return$.value);
}

// Adds a state and returns its address, which stays valid until the targets change. Stores whether the state is
// new.
::mata::ffi::State const *targets_insert(::mata::ffi::Targets &targets, ::mata::ffi::State state, bool &is_new) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  return mata$ffi$cxxbridge1$206$targets_insert(targets, &state$.value, is_new);
}

// Copies `states` to the place of the states from the index `first` to before the index `last`.
//
// The new states must not belong to `targets`.
::mata::ffi::Status targets_splice(::mata::ffi::Targets &targets, ::std::size_t first, ::std::size_t last, ::mata::ffi::StateList states) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::StateList> states$(::std::move(states));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$targets_splice(targets, first, last, &states$.value, &return$.value);
  return ::std::move(return$.value);
}

// Adds a state, which extends the domain if it has to.
::mata::ffi::Status states_insert(::mata::ffi::States &states, ::mata::ffi::State state) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$states_insert(states, &state$.value, &return$.value);
  return ::std::move(return$.value);
}

// Removes a state if it is there. The last member takes its place in the order.
void states_remove(::mata::ffi::States &states, ::mata::ffi::State state) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::State> state$(::std::move(state));
  mata$ffi$cxxbridge1$206$states_remove(states, &state$.value);
}

// Removes all members and keeps the domain.
void states_clear(::mata::ffi::States &states) noexcept {
  mata$ffi$cxxbridge1$206$states_clear(states);
}

// Makes the domain cover at least `size` states.
::mata::ffi::Status states_extend_domain(::mata::ffi::States &states, ::std::size_t size) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$states_extend_domain(states, size, &return$.value);
  return ::std::move(return$.value);
}

// Shrinks the domain to the largest member.
void states_shrink_domain(::mata::ffi::States &states) noexcept {
  mata$ffi$cxxbridge1$206$states_shrink_domain(states);
}

// Makes room for `num_levels` levels in total.
::mata::ffi::Status levels_reserve(::mata::ffi::LevelItems &levels, ::std::size_t num_levels) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$levels_reserve(levels, num_levels, &return$.value);
  return ::std::move(return$.value);
}

// Removes the last levels or adds more of `level`, so that there are `num_levels` in total.
::mata::ffi::Status levels_resize(::mata::ffi::LevelItems &levels, ::std::size_t num_levels, ::std::uint32_t level) noexcept {
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$levels_resize(levels, num_levels, level, &return$.value);
  return ::std::move(return$.value);
}

// Gives back the memory that the levels do not need.
void levels_shrink_to_fit(::mata::ffi::LevelItems &levels) noexcept {
  mata$ffi$cxxbridge1$206$levels_shrink_to_fit(levels);
}

// Copies `new_levels` to the place of the levels from the index `first` to before the index `last`.
//
// The new levels must not belong to `levels`.
::mata::ffi::Status levels_splice(::mata::ffi::LevelItems &levels, ::std::size_t first, ::std::size_t last, ::mata::ffi::LevelList new_levels) noexcept {
  ::rust::ManuallyDrop<::mata::ffi::LevelList> new_levels$(::std::move(new_levels));
  ::rust::MaybeUninit<::mata::ffi::Status> return$;
  mata$ffi$cxxbridge1$206$levels_splice(levels, first, last, &new_levels$.value, &return$.value);
  return ::std::move(return$.value);
}
} // namespace ffi
} // namespace mata
#pragma GCC diagnostic pop
