/** @file
 * @brief Operations on BDD-style automata.
 */

#include <algorithm>
#include <array>
#include <unordered_map>
#include <utility>
#include <vector>

#include "bdd-internal.hh"
#include "mata/bdd/bdd.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nfa/nfa.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/synchronized-iterator.hh"
#include "mata/utils/utils.hh"

using namespace mata::bdd;
using mata::Symbol;
using mata::bdd::internal::position_of;
using mata::utils::OrdVector;

namespace {

/// A missing component of a product state: no run of the component automaton reads the word read so far.
constexpr State NO_STATE{Limits::max_state};

using StatePair = std::pair<State, State>;

/// Both symbols, in their order in the symbol posts.
constexpr std::array<Symbol, 2> SYMBOLS{ZERO, ONE};

/// Trim @p aut. An automaton with the empty language keeps a single initial state (the canonical automaton for the
///  empty language), so the results of the operations on deterministic automata stay deterministic.
void trim_keeping_initial(Bdd& aut) {
	aut.trim();
	if (aut.initial.empty()) { aut.initial.insert(aut.add_state()); }
}

} // namespace

Bdd mata::bdd::product(const Bdd& lhs, const Bdd& rhs, const ProductFinalStateCondition final_condition) {
	MATA_ASSERT(lhs.num_of_levels() == rhs.num_of_levels(), "product: the automata have different numbers of levels.");
	const size_t num_of_levels{lhs.num_of_levels()};
	const bool is_union{final_condition == ProductFinalStateCondition::Or};
	Bdd result{num_of_levels};
	std::unordered_map<StatePair, State, utils::PairHash<State, State>> product_map{};
	std::vector<std::pair<StatePair, State>> worklist{};

	// The level of a pair is the lowest level its components reach in the current letter, where level 0 ends the
	//  letter. A pair of states with level 0 starts a letter.
	auto level_of = [&](const StatePair& pair) {
		size_t position{num_of_levels};
		if (pair.first != NO_STATE) {
			position = std::min(position, position_of(lhs.levels[pair.first], num_of_levels));
		}
		if (pair.second != NO_STATE) {
			position = std::min(position, position_of(rhs.levels[pair.second], num_of_levels));
		}
		return position == num_of_levels ? Level{0} : static_cast<Level>(position);
	};
	auto get_product_state = [&](const StatePair& pair) {
		const auto [product_it, inserted]{product_map.try_emplace(pair, 0)};
		if (inserted) {
			const Level level{level_of(pair)};
			product_it->second = result.add_state_with_level(level);
			if (level == 0) {
				const bool lhs_final{pair.first != NO_STATE && lhs.final.contains(pair.first)};
				const bool rhs_final{pair.second != NO_STATE && rhs.final.contains(pair.second)};
				if (is_union ? lhs_final || rhs_final : lhs_final && rhs_final) {
					result.final.insert(product_it->second);
				}
			}
			worklist.emplace_back(pair, product_it->second);
		}
		return product_it->second;
	};

	if (is_union) {
		// A union pair may miss one component, also from the start when an automaton has no initial state.
		std::vector<State> lhs_initial{lhs.initial.begin(), lhs.initial.end()};
		std::vector<State> rhs_initial{rhs.initial.begin(), rhs.initial.end()};
		if (lhs_initial.empty()) { lhs_initial.push_back(NO_STATE); }
		if (rhs_initial.empty()) { rhs_initial.push_back(NO_STATE); }
		for (const State lhs_state : lhs_initial) {
			for (const State rhs_state : rhs_initial) {
				if (lhs_state == NO_STATE && rhs_state == NO_STATE) { continue; }
				result.initial.insert(get_product_state({lhs_state, rhs_state}));
			}
		}
	} else {
		for (const State lhs_state : lhs.initial) {
			for (const State rhs_state : rhs.initial) {
				result.initial.insert(get_product_state({lhs_state, rhs_state}));
			}
		}
	}

	using Iterator = StatePost::const_iterator;
	utils::SynchronizedUniversalIterator<Iterator> universal_iterator{2};
	SynchronizedExistentialSymbolPostIterator existential_iterator{};
	while (!worklist.empty()) {
		const auto [pair, source]{worklist.back()};
		worklist.pop_back();
		const Level level{result.levels[source]};
		// The components on the level of the pair read the bit; a component in a jump (on a higher level, or on level 0
		//  of the next letter) waits.
		const bool lhs_moves{pair.first != NO_STATE && lhs.levels[pair.first] == level};
		const bool rhs_moves{pair.second != NO_STATE && rhs.levels[pair.second] == level};

		if (!is_union) {
			if (lhs_moves && rhs_moves) {
				universal_iterator.reset();
				utils::push_back(universal_iterator, lhs.delta[pair.first]);
				utils::push_back(universal_iterator, rhs.delta[pair.second]);
				while (universal_iterator.advance()) {
					const std::vector<Iterator>& symbol_posts{universal_iterator.get_current()};
					const Symbol symbol{symbol_posts[0]->symbol};
					for (const State lhs_target : symbol_posts[0]->targets) {
						for (const State rhs_target : symbol_posts[1]->targets) {
							const State target{get_product_state({lhs_target, rhs_target})};
							result.delta.add(source, symbol, target);
						}
					}
				}
			} else if (lhs_moves) {
				for (const SymbolPost& symbol_post : lhs.delta[pair.first]) {
					for (const State lhs_target : symbol_post.targets) {
						const State target{get_product_state({lhs_target, pair.second})};
						result.delta.add(source, symbol_post.symbol, target);
					}
				}
			} else {
				for (const SymbolPost& symbol_post : rhs.delta[pair.second]) {
					for (const State rhs_target : symbol_post.targets) {
						const State target{get_product_state({pair.first, rhs_target})};
						result.delta.add(source, symbol_post.symbol, target);
					}
				}
			}
			continue;
		}

		// Union: the pair moves over every bit some moving component reads; a moving component that does not read the
		//  bit is missing from then on, while a waiting component stays. The existential iterator gives the bits; the
		//  targets of each component are looked up separately, as the iterator does not keep the components apart.
		auto add_union_successors = [&](const Symbol symbol) {
			std::vector<State> lhs_targets{pair.first};
			std::vector<State> rhs_targets{pair.second};
			if (lhs_moves) {
				const StatePost& state_post{lhs.delta[pair.first]};
				const auto symbol_post_it{state_post.find(symbol)};
				lhs_targets = symbol_post_it == state_post.end()
								  ? std::vector<State>{NO_STATE}
								  : std::vector<State>{symbol_post_it->targets.begin(), symbol_post_it->targets.end()};
			}
			if (rhs_moves) {
				const StatePost& state_post{rhs.delta[pair.second]};
				const auto symbol_post_it{state_post.find(symbol)};
				rhs_targets = symbol_post_it == state_post.end()
								  ? std::vector<State>{NO_STATE}
								  : std::vector<State>{symbol_post_it->targets.begin(), symbol_post_it->targets.end()};
			}
			for (const State lhs_target : lhs_targets) {
				for (const State rhs_target : rhs_targets) {
					if (lhs_target == NO_STATE && rhs_target == NO_STATE) { continue; }
					const State target{get_product_state({lhs_target, rhs_target})};
					result.delta.add(source, symbol, target);
				}
			}
		};
		existential_iterator.reset();
		if (lhs_moves) { utils::push_back(existential_iterator, lhs.delta[pair.first]); }
		if (rhs_moves) { utils::push_back(existential_iterator, rhs.delta[pair.second]); }
		std::array<bool, 2> symbol_read{false, false};
		while (existential_iterator.advance()) {
			const Symbol symbol{existential_iterator.get_current()[0]->symbol};
			symbol_read[symbol] = true;
			add_union_successors(symbol);
		}
		const bool lhs_waits{pair.first != NO_STATE && !lhs_moves};
		const bool rhs_waits{pair.second != NO_STATE && !rhs_moves};
		if (lhs_waits || rhs_waits) {
			for (const Symbol symbol : SYMBOLS) {
				if (!symbol_read[symbol]) { add_union_successors(symbol); }
			}
		}
	}
	trim_keeping_initial(result);
	return result;
}

Bdd mata::bdd::intersection(const Bdd& lhs, const Bdd& rhs) {
	return product(lhs, rhs, ProductFinalStateCondition::And);
}

Bdd mata::bdd::union_det(const Bdd& lhs, const Bdd& rhs) { return product(lhs, rhs, ProductFinalStateCondition::Or); }

Bdd mata::bdd::union_nondet(const Bdd& lhs, const Bdd& rhs) {
	MATA_ASSERT(
		lhs.num_of_levels() == rhs.num_of_levels(), "union_nondet: the automata have different numbers of levels."
	);
	Bdd result{lhs};
	result.levels.resize(lhs.num_of_states(), Level{0});
	const State offset{static_cast<State>(lhs.num_of_states())};
	const size_t rhs_num_of_states{rhs.num_of_states()};
	for (State state{0}; state < rhs_num_of_states; ++state) {
		result.add_state_with_level(offset + state, rhs.levels[state]);
	}
	for (State source{0}; source < rhs_num_of_states; ++source) {
		for (const SymbolPost& symbol_post : rhs.delta[source]) {
			for (const State target : symbol_post.targets) {
				result.delta.add(offset + source, symbol_post.symbol, offset + target);
			}
		}
	}
	for (const State state : rhs.initial) { result.initial.insert(offset + state); }
	for (const State state : rhs.final) { result.final.insert(offset + state); }
	return result;
}

Bdd mata::bdd::complement(const Bdd& aut) {
	if (aut.is_lang_empty()) {
		// All words: a single final state reading any letter. (Completing the automaton would give the same language
		//  with the initial state and the new state equivalent.)
		Bdd result{aut.num_of_levels()};
		const State state{result.add_state()};
		result.initial.insert(state);
		result.final.insert(state);
		result.delta.add(state, ZERO, state);
		result.delta.add(state, ONE, state);
		return result;
	}
	Bdd result{aut.is_deterministic() ? aut : determinize(aut)};
	// The missing transitions lead to a state that rejects (accepts, after the swap) every word: it reads any letter,
	//  its transitions jumping over all the other levels.
	const State sink{result.add_state()};
	const size_t num_of_states{result.num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		for (const Symbol symbol : SYMBOLS) {
			const StatePost& state_post{result.delta[state]};
			if (state_post.find(symbol) == state_post.end()) { result.delta.add(state, symbol, sink); }
		}
	}
	for (State state{0}; state < num_of_states; ++state) {
		if (result.levels[state] != 0) { continue; }
		if (result.final.contains(state)) {
			result.final.erase(state);
		} else {
			result.final.insert(state);
		}
	}
	trim_keeping_initial(result);
	return result;
}

Bdd mata::bdd::determinize(const Bdd& aut) { return project_out(aut, OrdVector<Level>{}); }

Bdd mata::bdd::project_out(const Bdd& aut, const OrdVector<Level>& levels_to_project) {
	const size_t num_of_levels{aut.num_of_levels()};
	std::vector<bool> projected(num_of_levels, false);
	for (const Level level : levels_to_project) {
		MATA_ASSERT(level < num_of_levels, "project_out: level is out of range.");
		projected[level] = true;
	}
	MATA_ASSERT(levels_to_project.size() < num_of_levels, "project_out: cannot project out all levels.");
	// The kept levels keep their order. When level 0 is projected out, the first kept level becomes level 0.
	std::vector<Level> new_level(num_of_levels, 0);
	size_t first_kept_level{num_of_levels};
	{
		Level next_level{0};
		for (size_t level{0}; level < num_of_levels; ++level) {
			if (projected[level]) { continue; }
			if (first_kept_level == num_of_levels) { first_kept_level = level; }
			new_level[level] = next_level++;
		}
	}
	Bdd result{num_of_levels - levels_to_project.size()};

	// A macrostate is a set of states, each with level 0 or a kept level. If all of them have level 0, the macrostate
	//  starts a letter; otherwise, the states on its lowest level other than 0 read the next bit, and the other states
	//  (including the states with level 0, which have reached the end of the letter) wait.
	std::vector<bool> seen(aut.num_of_states(), false);
	// Replace the states on projected levels other than 0 by their targets over both bits, repeatedly.
	auto close = [&](std::vector<State> pending) {
		std::vector<State> closed{};
		std::vector<State> visited{};
		while (!pending.empty()) {
			const State state{pending.back()};
			pending.pop_back();
			if (seen[state]) { continue; }
			seen[state] = true;
			visited.push_back(state);
			const Level level{aut.levels[state]};
			if (level != 0 && projected[level]) {
				for (const SymbolPost& symbol_post : aut.delta[state]) {
					pending.insert(pending.end(), symbol_post.targets.begin(), symbol_post.targets.end());
				}
			} else {
				closed.push_back(state);
			}
		}
		for (const State state : visited) { seen[state] = false; }
		return StateSet{std::move(closed)};
	};
	auto is_letter_start = [&](const StateSet& macrostate) {
		return std::ranges::all_of(macrostate, [&](const State state) { return aut.levels[state] == 0; });
	};
	auto lowest_position = [&](const StateSet& macrostate) {
		size_t position{num_of_levels};
		for (const State state : macrostate) {
			position = std::min(position, position_of(aut.levels[state], num_of_levels));
		}
		return position;
	};

	// Macrostates are owned by the subset map; its nodes never move, so the worklist points to their keys.
	std::unordered_map<StateSet, State> subset_map{};
	std::vector<std::pair<State, const StateSet*>> worklist{};
	auto get_macrostate = [&](StateSet&& macrostate) {
		const auto [subset_it, inserted]{subset_map.try_emplace(std::move(macrostate), 0)};
		if (inserted) {
			const StateSet& states{subset_it->first};
			if (is_letter_start(states)) {
				subset_it->second = result.add_state_with_level(0);
				if (aut.final.intersects_with(states)) { result.final.insert(subset_it->second); }
			} else {
				subset_it->second = result.add_state_with_level(new_level[lowest_position(states)]);
			}
			worklist.emplace_back(subset_it->second, &subset_it->first);
		}
		return subset_it->second;
	};

	result.initial.insert(get_macrostate(StateSet{aut.initial}));
	if (aut.initial.empty()) { return result; }

	SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
	std::vector<State> moving{};
	std::vector<State> waiting{};
	while (!worklist.empty()) {
		const auto [source, macrostate_ptr]{worklist.back()};
		worklist.pop_back();
		StateSet reading{*macrostate_ptr};
		if (is_letter_start(reading) && projected[0]) {
			// The states starting the letter are on the projected level 0: the macrostate reads from the first kept
			//  level, after their targets over both bits.
			std::vector<State> targets{};
			for (const State state : reading) {
				for (const SymbolPost& symbol_post : aut.delta[state]) {
					targets.insert(targets.end(), symbol_post.targets.begin(), symbol_post.targets.end());
				}
			}
			reading = close(std::move(targets));
			if (reading.empty()) { continue; }
			if (lowest_position(reading) != first_kept_level) {
				// No state reads the first kept level: the letter starts with a jump over it to the states read.
				const State target{get_macrostate(StateSet{reading})};
				result.delta.add(source, ZERO, target);
				result.delta.add(source, ONE, target);
				continue;
			}
		}
		const size_t position{is_letter_start(reading) ? 0 : lowest_position(reading)};
		moving.clear();
		waiting.clear();
		for (const State state : reading) {
			if (static_cast<size_t>(aut.levels[state]) == position) {
				moving.push_back(state);
			} else {
				waiting.push_back(state);
			}
		}

		synchronized_iterator.reset();
		for (const State state : moving) { utils::push_back(synchronized_iterator, aut.delta[state]); }
		std::array<bool, 2> symbol_read{false, false};
		while (synchronized_iterator.advance()) {
			const Symbol symbol{synchronized_iterator.get_current()[0]->symbol};
			symbol_read[symbol] = true;
			std::vector<State> targets{waiting};
			const StateSet moved{synchronized_iterator.unify_targets()};
			targets.insert(targets.end(), moved.begin(), moved.end());
			const State target{get_macrostate(close(std::move(targets)))};
			result.delta.add(source, symbol, target);
		}
		// The waiting states stay also over the bits that no moving state reads.
		if (!waiting.empty()) {
			for (const Symbol symbol : SYMBOLS) {
				if (!symbol_read[symbol]) { result.delta.add(source, symbol, get_macrostate(StateSet{waiting})); }
			}
		}
	}
	trim_keeping_initial(result);
	return result;
}

Bdd mata::bdd::project_out(const Bdd& aut, const Level level_to_project) {
	return project_out(aut, OrdVector<Level>{level_to_project});
}

Bdd mata::bdd::minimize(const Bdd& aut) {
	MATA_ASSERT(aut.is_deterministic(), "minimize: the automaton is not deterministic.");
	const size_t num_of_levels{aut.num_of_levels()};
	Bdd trimmed{aut};
	trimmed.trim();
	if (trimmed.initial.empty()) {
		// The empty language: a single initial state.
		Bdd result{num_of_levels};
		result.initial.insert(result.add_state());
		return result;
	}
	// On the packed form, Hopcroft's algorithm would not merge all equivalent states: whether two states are
	//  equivalent can depend on whether a state in a cycle through them is redundant, which in turn depends on their
	//  equivalence (e.g., a final state reading any letter by a jump, and a final state reading any letter through a
	//  state on level 1 whose transitions lead to both of them). Without jumps, equivalence is the language equivalence
	//  of a DFA over bits.
	// TODO(bdd): Refine the packed form directly, applying the reduction rule modulo the current partition in every
	//  round of the refinement, as MONA does, to avoid unpacking.
	trimmed.unpack();

	// Hopcroft's algorithm on the transitions labelled with the bit and the level of their source, so that only states
	//  on the same level are merged: a state with a level other than 0 has a transition (it is trimmed), and the states
	//  with level 0 and no transition are all final.
	const size_t num_of_states{trimmed.num_of_states()};
	nfa::Nfa labelled{num_of_states, trimmed.initial, trimmed.final};
	for (State source{0}; source < num_of_states; ++source) {
		const Symbol level_symbol{static_cast<Symbol>(2 * trimmed.levels[source])};
		StatePost& state_post{labelled.delta.mutable_state_post(source)};
		for (const SymbolPost& symbol_post : trimmed.delta[source]) {
			state_post.emplace_back(level_symbol + symbol_post.symbol, symbol_post.targets.front());
		}
	}
	const nfa::Nfa minimal{nfa::algorithms::minimize_hopcroft(labelled)};

	const size_t minimal_num_of_states{minimal.num_of_states()};
	Bdd result{num_of_levels};
	for (State state{0}; state < minimal_num_of_states; ++state) {
		const StatePost& state_post{minimal.delta[state]};
		const Level level{state_post.empty() ? Level{0} : static_cast<Level>(state_post.begin()->symbol / 2)};
		result.add_state_with_level(level);
	}
	for (State source{0}; source < minimal_num_of_states; ++source) {
		for (const SymbolPost& symbol_post : minimal.delta[source]) {
			result.delta.add(source, symbol_post.symbol % 2, symbol_post.targets.front());
		}
	}
	for (const State state : minimal.initial) { result.initial.insert(state); }
	for (const State state : minimal.final) { result.final.insert(state); }
	return result;
}
