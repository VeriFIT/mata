/** @file
 * @brief The objects of the Rust code that C++ objects hold: their sizes, starts and ends, and the sets of states.
 */

#include "mata/utils/detail/owned.hh"

#include "bridge/delta.hh"
#include "check.hh"
#include "mata/nft/nft.hh"
#include "mata/nftintv/nftintv.hh"

#include <cstddef>
#include <span>
#include <type_traits>

using mata::Delta;
using mata::SmallStateSet;
using mata::State;
using mata::StatePost;
using mata::SymbolPost;
using mata::ffi::Sizes;
using mata::nfaintv::IntervalPost;
using mata::nfaintv::IntervalPostEntry;
using mata::nft::Levels;
using mata::nft::Nft;
using mata::nft::internal::LevelItems;
using mata::utils::SparseSet;

namespace {
constexpr size_t size_of(const Sizes size) { return static_cast<size_t>(size) * sizeof(size_t); }
} // namespace

// Rust code compares its sizes with the same numbers.
static_assert(sizeof(Delta) == size_of(Sizes::Delta));
static_assert(sizeof(mata::nfaintv::Delta) == size_of(Sizes::Delta));
static_assert(sizeof(mata::utils::detail::List<State>) == size_of(Sizes::List));
static_assert(sizeof(SparseSet<State>) == 2 * size_of(Sizes::List));
static_assert(sizeof(StatePost) == size_of(Sizes::List));
static_assert(sizeof(IntervalPost) == size_of(Sizes::List));
static_assert(sizeof(LevelItems) == size_of(Sizes::List));
static_assert(sizeof(Levels) == sizeof(LevelItems) + sizeof(size_t));
static_assert(sizeof(SmallStateSet) == 8 + sizeof(void*));
static_assert(sizeof(SymbolPost) == sizeof(SmallStateSet));
static_assert(sizeof(IntervalPostEntry) == sizeof(SmallStateSet) + sizeof(size_t));
static_assert(std::is_standard_layout_v<SmallStateSet> && alignof(SmallStateSet) == alignof(void*));

// Rust code reads and writes the members of automata in place. Those of a transducer up to the levels stand first.
static_assert(sizeof(mata::ffi::Automaton) == sizeof(Delta) + 2 * sizeof(SparseSet<State>));
static_assert(sizeof(mata::ffi::IntervalNfa) == sizeof(mata::ffi::Automaton));
static_assert(sizeof(Nft) == sizeof(mata::ffi::Automaton) + sizeof(Levels) + sizeof(Nft::alphabets));
static_assert(sizeof(mata::ffi::IntervalNft) == sizeof(mata::ffi::IntervalNfa) + sizeof(Levels));

namespace mata::utils::detail {

void create(Delta* const delta) noexcept { ffi::create_delta(*delta); }
void create(StatePost* const state_post) noexcept { ffi::create_post(*state_post); }
void create(nfaintv::Delta* const delta) noexcept { ffi::create_interval_delta(*delta); }
void create(IntervalPost* const post) noexcept { ffi::create_interval_post(*post); }
void create(LevelItems* const levels) noexcept { ffi::create_levels(*levels); }
void create(SparseSet<State>* const states) noexcept { ffi::create_states(*states); }

void copy(const Delta& delta, Delta* const copied) noexcept { ffi::copy_delta(delta, *copied); }
void copy(const StatePost& state_post, StatePost* const copied) noexcept { ffi::copy_post(state_post, *copied); }
void copy(const nfaintv::Delta& delta, nfaintv::Delta* const copied) noexcept {
	ffi::copy_interval_delta(delta, *copied);
}
void copy(const IntervalPost& post, IntervalPost* const copied) noexcept { ffi::copy_interval_post(post, *copied); }
void copy(const LevelItems& levels, LevelItems* const copied) noexcept { ffi::copy_levels(levels, *copied); }
void copy(const SparseSet<State>& states, SparseSet<State>* const copied) noexcept {
	ffi::copy_states(states, *copied);
}

void destroy(Delta* const delta) noexcept { ffi::destroy_delta(*delta); }
void destroy(StatePost* const state_post) noexcept { ffi::destroy_post(*state_post); }
void destroy(nfaintv::Delta* const delta) noexcept { ffi::destroy_interval_delta(*delta); }
void destroy(IntervalPost* const post) noexcept { ffi::destroy_interval_post(*post); }
void destroy(LevelItems* const levels) noexcept { ffi::destroy_levels(*levels); }
void destroy(SparseSet<State>* const states) noexcept { ffi::destroy_states(*states); }

void insert_state(SparseSet<State>& states, const State state) { ffi::check(ffi::states_insert(states, state)); }

void erase_state(SparseSet<State>& states, const State state) noexcept { ffi::states_remove(states, state); }

void clear_states(SparseSet<State>& states) noexcept { ffi::states_clear(states); }

void extend_domain(SparseSet<State>& states, const size_t size) { ffi::check(ffi::states_extend_domain(states, size)); }

void shrink_domain(SparseSet<State>& states) noexcept { ffi::states_shrink_domain(states); }

} // namespace mata::utils::detail

void LevelItems::reserve(const size_type capacity) { mata::ffi::check(mata::ffi::levels_reserve(*this, capacity)); }

void LevelItems::resize(const size_type count, const Level level) {
	mata::ffi::check(mata::ffi::levels_resize(*this, count, level));
}

void LevelItems::shrink_to_fit() noexcept { mata::ffi::levels_shrink_to_fit(*this); }

LevelItems::iterator
	LevelItems::splice_(const size_type first, const size_type last, const std::span<const Level> levels) {
	mata::ffi::check(mata::ffi::levels_splice(*this, first, last, levels));
	return begin() + first;
}
