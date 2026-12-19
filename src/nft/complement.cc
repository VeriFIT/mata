/** @file
 * @brief Complement of NFTs.
 */

#include <unordered_map>
#include <utility>
#include <vector>

#include "../intern-table.hh"
#include "jump-subsets.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"
#include "nft-internal.hh"

using namespace mata::nft;
using namespace mata::utils;
using mata::Symbol;

namespace {

/**
 * @brief The determinization of @p aut completed over @p symbols, where a state is final when it is on level 0 and
 *  holds a final state, built over the unwound copy of @p aut.
 *
 * Jumps and DONT_CARE must be unwound before determinize(): a pending-jump completion mid-run (a side waiting at a
 *  level between the levels a jump spans) is not representable in its subset construction, and it reads DONT_CARE as
 *  one more symbol, while it stands for every symbol of @p symbols.
 */
Nft determinize_unwound(const Nft& aut, const OrdVector<Symbol>& symbols) {
	// 'unwind_jumps' requires the level vector to cover every state; the level vector may legitimately be shorter
	//  than the allocated state space (see 'validate_nft_levels'), so resize it to the state count first.
	Nft unwound{aut};
	unwound.levels.resize(aut.num_of_states());
	internal::validate_nft_levels(unwound, "complement");
	unwound.unwind_jumps_inplace(symbols, JumpMode::RepeatSymbol);
	Nft result{determinize(unwound)};
	result.make_complete(symbols);
	return result;
}

/**
 * @brief The same transducer as determinize_unwound(), up to the states it does not need, built over the subsets of
 *  @c internal::JumpSubsets instead of the unwound copy.
 *
 * A subset is identified by its level and its places, so every jump into one target over one label stays one place
 *  however long it is. The empty subset of each level is the sink of make_complete(). The result is complete and
 *  deterministic, so a jump of @p aut still costs a state per level it covers, each sending the letters that leave
 *  the jump to the sink. Only where a subset of cursors reads one letter and no symbol leaves it (at most one symbol
 *  in @p symbols), its states up to the next event have that one move each, and a single jump over the letter
 *  replaces them, which reads the same words under JumpMode::RepeatSymbol.
 */
Nft determinize_jumps(const Nft& aut, const OrdVector<Symbol>& symbols) {
	Nft result{Nft::with_levels(aut.levels.num_of_levels)};
	result.alphabets = aut.alphabets;
	if (aut.initial.empty()) { return result; }

	const auto num_of_levels{static_cast<Level>(aut.levels.num_of_levels)};
	internal::JumpSubsets subsets{aut, symbols};
	// Per level, the subsets and the states of the result they are.
	std::vector<mata::utils::InternTable<StateSet>> subset_tables(num_of_levels);
	std::vector<std::vector<State>> states_of(num_of_levels);
	std::vector<std::pair<State, uint32_t>> worklist{};
	const auto state_of = [&](const Level level, StateSet&& places) {
		const auto [id, inserted]{subset_tables[level].insert(std::move(places))};
		if (!inserted) { return states_of[level][id]; }
		const State state{result.add_state_with_level(level)};
		states_of[level].push_back(state);
		if (level == 0 && subsets.has_final(subset_tables[level][id])) { result.final.insert(state); }
		worklist.emplace_back(state, id);
		return state;
	};
	result.initial.insert(state_of(0, StateSet{aut.initial}));

	internal::JumpSubsets::Successors successors{};
	while (!worklist.empty()) {
		const auto [source, id]{worklist.back()};
		worklist.pop_back();
		const Level level{result.levels[source]};
		// Read before any insertion, which invalidates it.
		subsets.successors(subset_tables[level][id], level, false, successors);
		StatePost post{};
		post.reserve(successors.size());
		for (auto& [letter, targets] : successors) {
			Level target_level{level + 1 == num_of_levels ? 0 : level + 1};
			if (target_level != 0 && subsets.reads_only(targets, letter)) {
				const Level event_level{subsets.next_event_level(targets, target_level)};
				targets = subsets.follow(targets, event_level, letter);
				target_level = event_level == num_of_levels ? 0 : event_level;
			}
			post.emplace_back(letter, state_of(target_level, std::move(targets)));
		}
		result.delta.mutable_state_post(source) = std::move(post);
	}
	return result;
}

} // namespace

Nft algorithms::complement_classical(
	const Nft& aut, const OrdVector<Symbol>& requested_symbols, const bool minimize_during_determinization
) {
	// A DONT_CARE next to other symbols is no letter: the result is complete over the others only.
	const OrdVector<Symbol> symbols{internal::letters_of(requested_symbols)};
	Nft result;
	if (minimize_during_determinization) {
		throw std::runtime_error(
			std::string(__func__) +
			": unimplemented option 'minimize' = 'true' for the complementation algorithm on NFTs."
		);
		// TODO(nft): implement minimization for NFTs.
		// result = determinize_and_minimize(aut);
		// result = minimize_brzozowski(aut); // brzozowski minimization makes it deterministic
		// if (result.final.empty() && !result.initial.empty()) {
		//     MATA_ASSERT(result.initial.size() == 1);
		//     // if automaton does not accept anything, then there is only one (initial) state
		//     // which can be the sink state (so we do not create unnecessary one)
		//     sink_state = *result.initial.begin();
		// } else {
		//     sink_state = result.num_of_states();
		// }
	}
	// The subsets read jumps and DONT_CARE as the unwinding does; the unwound copy is left to the transducers they do
	//  not cover.
	result = internal::JumpSubsets::applies(aut, symbols) ? determinize_jumps(aut, symbols)
														  : determinize_unwound(aut, symbols);
	// An automaton with no initial states accepts the empty language: its complement is the universal language.
	//  A level ring reads one symbol of one level per transition (q_i -s-> q_{i+1 mod n}), and epsilon edges from
	//  each level to every later one and to level 0 (and so, through level 0, to every level) let the run switch
	//  levels for free, so any tuple is accepted. The edges stay layered, as the operations on the result require.
	//  A single level-0 initial state keeps membership queries on the post_by_words path, which asserts that.
	if (result.initial.empty()) {
		const size_t num_of_levels{aut.levels.num_of_levels};
		Nft universal{Nft::with_levels(num_of_levels, num_of_levels)};
		for (State level_state{0}; level_state < num_of_levels; ++level_state) {
			universal.levels[level_state] = static_cast<Level>(level_state);
			for (const Symbol symbol : symbols) {
				universal.delta.add(level_state, symbol, (level_state + 1) % static_cast<State>(num_of_levels));
			}
			for (State target{0}; target < num_of_levels; ++target) {
				if (target != level_state && (target == 0 || target > level_state)) {
					universal.delta.add(level_state, EPSILON, target);
				}
			}
		}
		universal.initial.insert(0);
		universal.final.insert(0);
		return universal;
	}
	SparseSet<State> new_final_states{};
	const size_t num_of_states{result.num_of_states()};
	for (State state{0}; state < num_of_states; ++state) {
		if (result.levels[state] == 0 && !result.final.contains(state)) { new_final_states.insert(state); }
	}
	result.final = new_final_states;
	return result;
}

Nft mata::nft::complement(const Nft& nft, const Alphabet& alphabet, const ParameterMap& params) {
	return complement(nft, alphabet.get_alphabet_symbols(), params);
}

Nft mata::nft::complement(const Nft& nft, const OrdVector<Symbol>& symbols, const ParameterMap& params) {
	// Setting the requested algorithm.
	// The pointee is a function type, which cannot be const-qualified; only the pointer can, and it is.
	// NOLINTNEXTLINE(misc-const-correctness)
	decltype(algorithms::complement_classical)* const algo = algorithms::complement_classical;
	if (!haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the 'algorithm' key in the 'params' argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	if (const std::string& str_algo = params.at("algorithm"); "classical" == str_algo) { /* default */
	} else {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the 'algorithm' key: " + str_algo
		);
	}

	bool minimize_during_determinization{false};
	if (params.contains("minimize")) {
		const std::string& minimize_arg = params.at("minimize");
		if ("true" == minimize_arg) {
			throw std::runtime_error(
				std::string{__func__} +
				" received unimplemented option 'minimize' = 'true' for the complementation algorithm on NFTs."
			);
			// TODO(nft): implement minimization for NFTs.
			// minimize_during_determinization = true;
		}
		if ("false" == minimize_arg) {
			minimize_during_determinization = false;
		} else {
			throw std::runtime_error(
				std::string{__func__} + " received an unknown value of the 'minimize' key: " + minimize_arg
			);
		}
	}
	return algo(nft, symbols, minimize_during_determinization);
}
