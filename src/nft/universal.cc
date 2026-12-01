/** @file
 * @brief NFT universality.
 */

#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/sparse-set.hh"

using namespace mata::nft;
using namespace mata::utils;

// TODO: this could be merged with inclusion, or even removed, universality could be implemented using inclusion,
//  it is not something needed in practice, so some little overhead is ok

#ifdef MATA_NFT_NOT_IMPLEMENTED
/// naive universality check (complementation + emptiness)
bool mata::nft::algorithms::is_universal_naive(const Nft& aut, const Alphabet& alphabet,
											   Run* cex) { // {{{
	Nft cmpl = complement(aut, alphabet);

	return cmpl.is_lang_empty(cex);
} // is_universal_naive }}}
#endif

/// universality check using Antichains
bool mata::nft::algorithms::is_universal_antichains(const Nft& nft, const Alphabet& alphabet,
													Run* cex) { // {{{

	using WorklistType = std::list<StateSet>;
	using ProcessedType = std::list<StateSet>;

	auto subsumes = [](const StateSet& lhs, const StateSet& rhs) {
		if (lhs.size() > rhs.size()) { // bigger set cannot be subset
			return false;
		}

		return std::ranges::includes(rhs, lhs);
	};

	// A transducer accepts only after whole rounds of its levels. Unwinding the jumps and DONT_CARE makes every
	//  transition read one symbol of the alphabet on one level, so the macrostates below lie on one level each, and
	//  only those on level 0 have to contain a final state.
	const mata::utils::OrdVector<Symbol> alph_symbols = alphabet.get_alphabet_symbols();
	Nft aut{nft};
	aut.levels.resize(nft.num_of_states());
	aut.unwind_jumps_inplace(alph_symbols, JumpMode::RepeatSymbol);

	// check the initial state
	if (are_disjoint(aut.initial, aut.final)) {
		if (nullptr != cex) { cex->word.clear(); }
		return false;
	}

	// initialize
	WorklistType worklist = {StateSet(aut.initial)};
	ProcessedType processed = {StateSet(aut.initial)};
	// Reused across every post() of the loop below; a per-call workspace would allocate on each step.
	PostWorkspace workspace{};
	// 'paths[s] == t' denotes that state 's' was accessed from state 't',
	// 'paths[s] == s' means that 's' is an initial state
	std::map<StateSet, std::pair<StateSet, Symbol>> paths = {{StateSet(aut.initial), {StateSet(aut.initial), 0}}};

	while (!worklist.empty()) {
		// get a next state
		StateSet state;

		// process parameters
		// TODO: set correctly!!!!
		constexpr bool is_dfs = true;
		if (is_dfs) {
			state = *worklist.rbegin();
			worklist.pop_back();
		} else { // BFS
			state = *worklist.begin();
			worklist.pop_front();
		}

		// process it
		for (const Symbol symb : alph_symbols) {
			const StateSet succ = aut.post(state, symb, EpsilonClosureOpt::None, workspace);
			// An empty macrostate rejects every continuation; otherwise only a round boundary must accept.
			if (succ.empty() || (aut.levels[*succ.begin()] == 0 && !aut.final.intersects_with(succ))) {
				if (nullptr != cex) {
					cex->word.clear();
					cex->word.push_back(symb);
					StateSet trav = state;
					while (paths[trav].first != trav) { // go back until initial state
						cex->word.push_back(paths[trav].second);
						trav = paths[trav].first;
					}

					std::ranges::reverse(cex->word);
					// Complete the last round, so that the counterexample is a whole word of the transducer.
					while (cex->word.size() % aut.levels.num_of_levels != 0) {
						cex->word.push_back(alph_symbols.front());
					}
				}

				return false;
			}

			bool is_subsumed = false;
			for (const auto& anti_state : processed) {
				// trying to find a smaller state in processed
				if (subsumes(anti_state, succ)) {
					is_subsumed = true;
					break;
				}
			}

			if (is_subsumed) { continue; }

			// prune data structures and insert succ inside
			for (std::list<StateSet>* ds : {&processed, &worklist}) {
				auto it = ds->begin();
				while (it != ds->end()) {
					if (subsumes(succ, *it)) {
						auto to_remove = it;
						++it;
						ds->erase(to_remove);
					} else {
						++it;
					}
				}

				// TODO: set pushing strategy
				ds->push_back(succ);
			}

			// also set that succ was accessed from state
			paths[succ] = {state, symb};
		}
	}

	return true;
} // }}}

// The dispatching method that calls the correct one based on parameters.
bool mata::nft::Nft::is_universal(const Alphabet& alphabet, Run* cex, const ParameterMap& params) const {
	// TODO(nft): Revert back to the naive algorithm when implemented for NFTs?
	if (!haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	const std::string& str_algo = params.at("algorithm");
	decltype(algorithms::is_universal_antichains)* algo;
	if ("naive" == str_algo) {
		throw std::runtime_error(std::string{__func__} + " naive algorithm is not implemented for NFTs");
	}
	if ("antichains" == str_algo) {
		algo = algorithms::is_universal_antichains;
	} else {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"algorithm\" key: " + str_algo
		);
	}
	return algo(*this, alphabet, cex);
} // is_universal()

bool mata::nft::Nft::is_universal(const Alphabet& alphabet, const ParameterMap& params) const {
	return this->is_universal(alphabet, nullptr, params);
}
