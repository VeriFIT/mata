/** @file
 * @brief The interval NFT core and conversions to and from ordinary automata.
 */

#include "mata/nftintv/nftintv.hh"

#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/assert.hh"

#include "../ffi/bridge/intervals.hh"
#include "../nft/nft-internal.hh"

#include <algorithm>

using namespace mata::nftintv;
using mata::nft::Nft;

NftIntv::NftIntv(
	Delta delta, utils::SparseSet<State> initial_states, utils::SparseSet<State> final_states, Levels levels
)
	: Base{std::move(delta), std::move(initial_states), std::move(final_states)},
	  levels{levels.empty() ? Levels{levels.num_of_levels, num_of_states(), DEFAULT_LEVEL} : std::move(levels)} {}

NftIntv::NftIntv(
	const size_t num_of_states,
	utils::SparseSet<State> initial_states,
	utils::SparseSet<State> final_states,
	Levels levels
)
	: Base{num_of_states, std::move(initial_states), std::move(final_states)},
	  levels{levels.empty() ? Levels{levels.num_of_levels, num_of_states, DEFAULT_LEVEL} : std::move(levels)} {}

NftIntv NftIntv::from_nfa(const nfa::Nfa& aut, Levels levels) {
	MATA_ASSERT(aut.num_of_states() == levels.size(), "NFA and levels must have the same number of states");
	nfaintv::NfaIntv converted{nfaintv::NfaIntv::from_nfa(aut)};
	return NftIntv{
		std::move(converted.delta), std::move(converted.initial), std::move(converted.final), std::move(levels)
	};
}

NftIntv NftIntv::from_nfa(const nfa::Nfa& aut, const size_t num_of_levels, const Level default_level) {
	return from_nfa(aut, Levels{num_of_levels, aut.num_of_states(), default_level});
}

State NftIntv::add_state() {
	const State state{Base::add_state()};
	levels.set(state);
	return state;
}

State NftIntv::add_state(const State state) {
	if (state >= levels.size()) { levels.resize(nfa::num_of_states_for(state), DEFAULT_LEVEL); }
	return Base::add_state(state);
}

State NftIntv::add_state_with_level(const Level level) {
	const State state{Base::add_state()};
	levels.set(state, level);
	return state;
}

State NftIntv::add_state_with_level(const State state, const Level level) {
	levels.set(state, level);
	return Base::add_state(state);
}

void NftIntv::add_transition(const State source, const Interval interval, const State target) {
	add_state(std::max(source, target));
	MATA_ASSERT(
		levels.can_follow_for_states(source, target),
		"an NFT transition must advance to a higher level or return to level zero"
	);
	delta.add(source, interval, target);
}

NftIntv NftIntv::from_nft(const nft::Nft& nft) {
	NftIntv result{};
	ffi::check(ffi::nft_to_intervals(nft, result));
	return result;
}

Nft NftIntv::to_nft() const {
	Nft result{};
	ffi::check(ffi::nft_to_symbols(*this, result));
	return result;
}

void NftIntv::clear() {
	Base::clear();
	levels.clear();
}

bool NftIntv::is_identical(const NftIntv& other) const {
	return levels.num_of_levels == other.levels.num_of_levels && levels == other.levels && Base::is_identical(other);
}

NftIntv& NftIntv::trim(StateRenaming* state_renaming) & { return nft::internal::trim(*this, state_renaming); }
