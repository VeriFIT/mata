/** @file
 * @brief Complement of NFTs.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/assert.hh"

using namespace mata::nft;
using namespace mata::utils;

Nft algorithms::complement_classical(
	const Nft& aut, const OrdVector<Symbol>& symbols, const bool minimize_during_determinization
) {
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
	// Jumps and DONT_CARE must be unwound before determinization: a pending-jump completion mid-run (a side waiting at
	//  a level between the levels a jump spans) is not representable in the determinized subset construction, and
	//  determinize() reads DONT_CARE as one more symbol, while it stands for every symbol of @p symbols. Unwinding
	//  leaves an automaton with neither unchanged.
	// 'unwind_jumps' requires the level vector to cover every state; the level vector may legitimately be shorter
	//  than the allocated state space (see 'validate_nft_levels'), so resize it to the state count first.
	Nft unwound{aut};
	unwound.levels.resize(aut.num_of_states());
	unwound.unwind_jumps_inplace(symbols, JumpMode::RepeatSymbol);
	result = determinize(unwound);

	result.make_complete(symbols);
	// An automaton with no initial states accepts the empty language: its complement is the universal language.
	//  A level ring reads one symbol of one level per transition (q_i -s-> q_{i+1 mod n}), and epsilon edges
	//  between all levels (q_i --eps--> q_j, i != j) let the run switch levels for free, so any tuple is accepted.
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
				if (target != level_state) { universal.delta.add(level_state, EPSILON, target); }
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
