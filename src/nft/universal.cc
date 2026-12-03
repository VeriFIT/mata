/** @file
 * @brief NFT universality.
 */

#include <algorithm>
#include <list>
#include <map>
#include <ranges>
#include <utility>
#include <vector>

#include "jump-subsets.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/nft.hh"
#include "mata/utils/sparse-set.hh"
#include "nft-internal.hh"

using namespace mata::nft;
using namespace mata::utils;
using mata::Symbol;

namespace {

/// A word read from one subset to the next: @c first, then @c rest on each of the other @c length - 1 levels.
struct Segment {
	Symbol first;
	Symbol rest;
	size_t length;
};

/**
 * @brief The antichain universality check over the subsets of @c internal::JumpSubsets, which read jumps and DONT_CARE
 *  as the unwinding of @p nft over @p symbols does, without building it.
 *
 * A subset of cursors only is moved to its next event at once. Up to there, a word repeating one letter keeps the
 *  cursors reading it; any other word, which exists for two symbols and two levels, keeps only the wildcard cursors,
 *  a subset of what every word keeps, so that subset alone decides universality from there (an empty one refutes
 *  it). No level before the event ends a round, so finality is checked at the event only.
 */
bool is_universal_jumps(const Nft& nft, const OrdVector<Symbol>& symbols, Run* const cex) {
	// A subset of places together with the level they all lie on.
	using Node = std::pair<Level, StateSet>;
	const auto subsumes = [](const Node& lhs, const Node& rhs) {
		return lhs.first == rhs.first && lhs.second.size() <= rhs.second.size() &&
			   std::ranges::includes(rhs.second, lhs.second);
	};

	if (are_disjoint(nft.initial, nft.final)) {
		if (nullptr != cex) { cex->word.clear(); }
		return false;
	}

	const auto num_of_levels{static_cast<Level>(nft.levels.num_of_levels)};
	internal::JumpSubsets subsets{nft, symbols};
	const Node initial{0, StateSet{nft.initial}};
	std::list<Node> worklist{initial};
	std::list<Node> processed{initial};
	// 'paths[n] == {m, w}' denotes that the node 'n' was reached from the node 'm' over the word 'w',
	//  'paths[n].first == n' means that 'n' is the initial node.
	std::map<Node, std::pair<Node, Segment>> paths{{initial, {initial, Segment{}}}};
	internal::JumpSubsets::Successors successors{};
	std::vector<std::pair<Segment, Node>> steps{};
	while (!worklist.empty()) {
		const Node node{std::move(worklist.back())};
		worklist.pop_back();
		const auto& [level, places]{node};

		steps.clear();
		const Level event_level{subsets.next_event_level(places, level)};
		const size_t length{event_level - level};
		const Level reached_level{event_level == num_of_levels ? 0 : event_level};
		if (length > 1 && symbols.size() > 1) {
			steps.emplace_back(
				Segment{symbols.at(1), symbols.front(), length},
				Node{reached_level, subsets.follow_wildcards(places, event_level)}
			);
		} else if (length > 1) {
			for (const Symbol symbol : symbols) {
				steps.emplace_back(
					Segment{symbol, symbol, length}, Node{reached_level, subsets.follow(places, event_level, symbol)}
				);
			}
		} else {
			subsets.successors(places, level, true, successors);
			for (auto& [symbol, targets] : successors) {
				steps.emplace_back(Segment{symbol, symbol, 1}, Node{reached_level, std::move(targets)});
			}
		}

		for (auto& [segment, succ] : steps) {
			// An empty subset rejects every continuation; otherwise only a round boundary must accept.
			if (succ.second.empty() || (succ.first == 0 && !subsets.has_final(succ.second))) {
				if (nullptr != cex) {
					std::vector<Segment> segments{segment};
					for (const Node* trav{&node}; paths.at(*trav).first != *trav; trav = &paths.at(*trav).first) {
						segments.push_back(paths.at(*trav).second);
					}
					cex->word.clear();
					for (const Segment& read : std::ranges::reverse_view(segments)) {
						cex->word.push_back(read.first);
						cex->word.insert(cex->word.end(), read.length - 1, read.rest);
					}
					// Complete the last round, so that the counterexample is a whole word of the transducer.
					while (cex->word.size() % num_of_levels != 0) { cex->word.push_back(symbols.front()); }
				}
				return false;
			}

			if (std::ranges::any_of(processed, [&](const Node& anti_node) { return subsumes(anti_node, succ); })) {
				continue;
			}
			// Prune the data structures and insert succ inside.
			for (std::list<Node>* nodes : {&processed, &worklist}) {
				nodes->remove_if([&](const Node& other) { return subsumes(succ, other); });
				nodes->push_back(succ);
			}
			paths.insert_or_assign(succ, std::pair{node, segment});
		}
	}
	return true;
}

} // namespace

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

	// A DONT_CARE next to other symbols is no letter.
	const mata::utils::OrdVector<Symbol> alph_symbols{internal::letters_of(alphabet.get_alphabet_symbols())};
	// The subsets read jumps and DONT_CARE as the unwinding does; the unwound copy is left to the transducers they do
	//  not cover, and to the alphabet {DONT_CARE}, whose letter post() below reads as any symbol, not as itself.
	if (alph_symbols != OrdVector<Symbol>{DONT_CARE} && internal::JumpSubsets::applies(nft, alph_symbols)) {
		return is_universal_jumps(nft, alph_symbols, cex);
	}

	// A transducer accepts only after whole rounds of its levels. Unwinding the jumps and DONT_CARE makes every
	//  transition read one symbol of the alphabet on one level, so the macrostates below lie on one level each, and
	//  only those on level 0 have to contain a final state.
	Nft aut{nft};
	aut.levels.resize(nft.num_of_states());
	internal::validate_nft_levels(aut, "is_universal");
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
