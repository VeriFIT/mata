/** @file
 * @brief Methods for BDD-style automata.
 */

#include <algorithm>
#include <functional>
#include <iterator>
#include <ostream>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include "bdd-internal.hh"
#include "mata/bdd/bdd.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/utils.hh"

using namespace mata::bdd;
using mata::BoolVector;
using mata::Symbol;
using mata::bdd::internal::position_of;

const std::string mata::bdd::TYPE_BDD = "BDD";

mata::nft::Nft Bdd::to_nft() const& { return nft::Nft::with_levels(levels, delta, initial, final); }

mata::nft::Nft Bdd::to_nft() && {
	return nft::Nft::with_levels(std::move(levels), std::move(delta), std::move(initial), std::move(final));
}

State Bdd::add_state() {
	const State state{Automaton::add_state()};
	levels.set(state);
	return state;
}

State Bdd::add_state_with_level(const Level level) {
	MATA_ASSERT(level < levels.num_of_levels, "Bdd::add_state_with_level: level is out of range.");
	const State state{Automaton::add_state()};
	levels.set(state, level);
	return state;
}

State Bdd::add_state_with_level(const State state, const Level level) {
	MATA_ASSERT(level < levels.num_of_levels, "Bdd::add_state_with_level: level is out of range.");
	levels.set(state, level);
	return Automaton::add_state(state);
}

bool Bdd::is_valid() const {
	const size_t num_of_states{this->num_of_states()};
	const size_t num_of_levels{levels.num_of_levels};
	if (num_of_levels == 0 || levels.size() < num_of_states) { return false; }
	for (State state{0}; state < num_of_states; ++state) {
		if (levels[state] >= num_of_levels) { return false; }
	}
	for (const State state : initial) {
		if (levels[state] != 0) { return false; }
	}
	for (const State state : final) {
		if (levels[state] != 0) { return false; }
	}
	for (State source{0}; source < num_of_states; ++source) {
		const Level source_level{levels[source]};
		for (const SymbolPost& symbol_post : delta[source]) {
			if (symbol_post.symbol != ZERO && symbol_post.symbol != ONE) { return false; }
			for (const State target : symbol_post.targets) {
				// Within a letter, the levels strictly increase; level 0 ends the letter.
				if (position_of(levels[target], num_of_levels) <= source_level) { return false; }
			}
		}
	}
	return true;
}

bool Bdd::is_deterministic() const {
	if (initial.size() != 1) { return false; }
	const size_t num_of_states{this->num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		for (const SymbolPost& symbol_post : delta[state]) {
			if (symbol_post.num_of_targets() != 1) { return false; }
		}
	}
	return true;
}

bool Bdd::contains_jump_transitions() const {
	const size_t num_of_levels{levels.num_of_levels};
	if (num_of_levels == 1) { return false; }
	const size_t num_of_states{this->num_of_states()};
	for (State source{0}; source < num_of_states; ++source) {
		const size_t next_position{static_cast<size_t>(levels[source]) + 1};
		for (const SymbolPost& symbol_post : delta[source]) {
			for (const State target : symbol_post.targets) {
				if (position_of(levels[target], num_of_levels) != next_position) { return true; }
			}
		}
	}
	return false;
}

bool Bdd::is_packed() const {
	const size_t num_of_states{this->num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		if (levels[state] == 0) { continue; }
		const StatePost& state_post{delta[state]};
		if (state_post.size() != 2) { continue; }
		const auto symbol_post_it{state_post.begin()};
		if (symbol_post_it->targets == std::next(symbol_post_it)->targets) { return false; }
	}
	return true;
}

Bdd& Bdd::trim(StateRenaming* state_renaming) & {
	const BoolVector useful_states{get_useful_states()};
	// Drop the levels of the states that are about to be removed; the structural renaming below does not touch
	//  `levels`. `levels` may hold more entries than `useful_states` has states, so the bounds check is load-bearing.
	auto is_state_useful = [&](const State state) { return state < useful_states.size() && useful_states[state]; };
	State state{0};
	levels.erase(
		std::ranges::remove_if(
			levels,
			[&](Level&) -> bool {
				const State current{state};
				++state;
				return !is_state_useful(current);
			}
		).begin(),
		levels.end()
	);
	return trim_impl(useful_states, state_renaming);
}

Bdd& Bdd::unpack() & {
	const size_t num_of_levels{levels.num_of_levels};
	if (num_of_levels == 1 || !contains_jump_transitions()) { return *this; }

	const size_t num_of_states{this->num_of_states()};
	levels.resize(num_of_states, Level{0}); // The chain states are numbered after the states.
	Delta unpacked(num_of_states);
	// chains[(target, level)] is the state with `level` from which any bits on the levels `level`, `level` + 1, ...
	//  lead to `target`, which ends the chain.
	std::unordered_map<std::pair<State, Level>, State, utils::PairHash<State, Level>> chains{};
	std::function<State(State, size_t)> chain_to = [&](const State target, const size_t position) -> State {
		if (position == position_of(levels[target], num_of_levels)) { return target; }
		const Level level{static_cast<Level>(position)};
		if (const auto chain_it{chains.find({target, level})}; chain_it != chains.end()) { return chain_it->second; }
		const State next{chain_to(target, position + 1)};
		const State chain{static_cast<State>(levels.size())};
		levels.push_back(level);
		chains.emplace(std::pair{target, level}, chain);
		unpacked.add(chain, ZERO, next);
		unpacked.add(chain, ONE, next);
		return chain;
	};

	for (State source{0}; source < num_of_states; ++source) {
		const size_t next_position{static_cast<size_t>(levels[source]) + 1};
		for (const SymbolPost& symbol_post : delta[source]) {
			for (const State target : symbol_post.targets) {
				unpacked.add(source, symbol_post.symbol, chain_to(target, next_position));
			}
		}
	}
	delta = std::move(unpacked);
	return *this;
}

bool Bdd::remove_redundant_states_() {
	const size_t num_of_levels{levels.num_of_levels};
	const size_t num_of_states{this->num_of_states()};
	if (num_of_levels == 1 || num_of_states == 0) { return false; }

	// The states with levels other than 0, from the highest level down: the targets of a state (on higher levels, or
	//  on level 0, which is never redundant) are resolved before the state.
	std::vector<State> candidates{};
	for (State state{0}; state < num_of_states; ++state) {
		if (levels[state] != 0) { candidates.push_back(state); }
	}
	std::ranges::stable_sort(candidates, std::greater{}, [&](const State state) { return levels[state]; });

	// A redundant state is bypassed: the transitions to it lead to the targets in `bypass` instead.
	BoolVector redundant(num_of_states, false);
	std::vector<StateSet> bypass(num_of_states);
	auto resolve = [&](const SmallStateSet& targets) {
		std::vector<State> resolved{};
		for (const State target : targets) {
			if (redundant[target]) {
				resolved.insert(resolved.end(), bypass[target].begin(), bypass[target].end());
			} else {
				resolved.push_back(target);
			}
		}
		return StateSet{std::move(resolved)};
	};

	bool found_redundant{false};
	for (const State state : candidates) {
		const StatePost& state_post{delta[state]};
		if (state_post.size() != 2) { continue; }
		const auto symbol_post_it{state_post.begin()};
		StateSet zero_targets{resolve(symbol_post_it->targets)};
		if (zero_targets.empty() || zero_targets != resolve(std::next(symbol_post_it)->targets)) { continue; }
		redundant[state] = true;
		bypass[state] = std::move(zero_targets);
		found_redundant = true;
	}
	if (!found_redundant) { return false; }

	Delta reduced(num_of_states);
	for (State source{0}; source < num_of_states; ++source) {
		if (redundant[source]) { continue; } // Unreachable once the transitions to it are redirected.
		for (const SymbolPost& symbol_post : delta[source]) {
			for (const State target : resolve(symbol_post.targets)) { reduced.add(source, symbol_post.symbol, target); }
		}
	}
	delta = std::move(reduced);
	trim();
	return true;
}

Bdd& Bdd::pack() & {
	trim();
	if (initial.empty()) {
		// The empty language: a single initial state.
		initial.insert(add_state());
		return *this;
	}
	if (is_deterministic()) {
		// The minimal automaton with no jumps has a single state for each language, so removing its redundant states
		//  (which keeps the languages of the other states) gives a canonical automaton, like reducing a quasi-reduced
		//  BDD.
		*this = minimize(*this);
	}
	remove_redundant_states_();
	return *this;
}

std::string Bdd::print_to_dot() const { return to_nft().print_to_dot(); }

void Bdd::print_to_dot(std::ostream& output) const { to_nft().print_to_dot(output); }

void Bdd::clear() {
	Automaton::clear();
	levels.clear();
}
