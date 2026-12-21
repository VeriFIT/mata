/** @file
 * @brief NFT universality.
 */

#include <algorithm>
#include <bitset>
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

/// Exact subset tests for dense universality macrostates. Small and widely numbered sets retain sorted merges.
class UniversalAntichain {
	struct Entry {
		StateSet states;
		uint64_t signature;
	};

  public:
	static uint64_t signature(const StateSet& states) {
		uint64_t result{0};
		for (const State state : states) { result |= uint64_t{1} << (state & 63); }
		return result;
	}

	bool subsumes(const StateSet& succ) const {
		const uint64_t succ_signature{signature(succ)};
		DenseQuery query{};
		for (const Entry& entry : entries_) {
			const StateSet& stored{entry.states};
			if (stored.size() > succ.size()) { continue; }
			if (stored.size() == succ.size()) {
				if (entry.signature == succ_signature && stored == succ) { return true; }
				continue;
			}
			if ((entry.signature & ~succ_signature) == 0 && is_subset<true>(stored, succ, entry, query)) {
				return true;
			}
		}
		return false;
	}

	/// Insert @p succ unless subsumed; return whether it was inserted.
	bool insert(StateSet succ) {
		if (subsumes(succ)) { return false; }
		const uint64_t succ_signature{signature(succ)};
		DenseQuery query{};
		std::erase_if(entries_, [&](const Entry& entry) {
			return entry.states.size() > succ.size() && (succ_signature & ~entry.signature) == 0 &&
				   is_subset<false>(succ, entry.states, entry, query);
		});
		entries_.push_back(Entry{std::move(succ), succ_signature});
		++generation_;
		return true;
	}

	template <class Remove> void prune(const StateSet& succ, Remove remove) {
		const uint64_t succ_signature{signature(succ)};
		DenseQuery query{};
		const size_t old_size{entries_.size()};
		std::erase_if(entries_, [&](const Entry& entry) {
			if (entry.states.size() > succ.size() && (succ_signature & ~entry.signature) == 0 &&
				is_subset<false>(succ, entry.states, entry, query)) {
				remove(entry.states);
				return true;
			}
			return false;
		});
		if (entries_.size() != old_size) { ++generation_; }
	}

	void untrack(const StateSet& states) {
		const size_t old_size{entries_.size()};
		std::erase_if(entries_, [&](const Entry& entry) { return entry.states == states; });
		if (entries_.size() != old_size) { ++generation_; }
	}

	/// Add a macrostate to the pruning index without discarding entries needed to prune the worklist later.
	void track(StateSet states) {
		const uint64_t state_signature{signature(states)};
		entries_.push_back(Entry{std::move(states), state_signature});
		++generation_;
	}

  private:
	static constexpr size_t min_dense_cardinality{24};
	static constexpr size_t dense_state_limit{256};
	using ExactMask = std::bitset<dense_state_limit>;
	struct DenseQuery {
		std::optional<ExactMask> mask{};
		size_t eligible_checks{0};
	};
	struct CachedMask {
		const Entry* entry{nullptr};
		size_t generation{0};
		ExactMask mask{};
	};
	using DenseCache = std::array<CachedMask, 32>;

	static ExactMask encode(const StateSet& states) {
		ExactMask mask{};
		for (const State state : states) { mask[state] = true; }
		return mask;
	}

	template <bool StoredIsSubset>
	bool is_subset(const StateSet& subset, const StateSet& superset, const Entry& entry, DenseQuery& query) const {
		if (subset.size() < min_dense_cardinality) { return subset.is_subset_of(superset); }
		if (subset.front() < superset.front() || subset.back() > superset.back()) { return false; }
		if (superset.back() < 64) { return true; }
		if (superset.back() >= dense_state_limit) { return subset.is_subset_of(superset); }
		const StateSet& candidate{StoredIsSubset ? superset : subset};
		const StateSet& stored{StoredIsSubset ? subset : superset};
		if (!query.mask.has_value()) {
			if (++query.eligible_checks < 3) { return subset.is_subset_of(superset); }
			query.mask.emplace(encode(candidate));
		}
		CachedMask& cached{cache_[reinterpret_cast<uintptr_t>(&entry) / sizeof(Entry) % cache_.size()]};
		if (cached.entry != &entry || cached.generation != generation_) {
			cached.mask = encode(stored);
			cached.entry = &entry;
			cached.generation = generation_;
		}
		if constexpr (StoredIsSubset) { return (cached.mask & ~*query.mask).none(); }
		return (*query.mask & ~cached.mask).none();
	}

	std::vector<Entry> entries_{};
	mutable DenseCache cache_{};
	size_t generation_{0};
};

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

	if (are_disjoint(nft.initial, nft.final)) {
		if (nullptr != cex) { cex->word.clear(); }
		return false;
	}

	const auto num_of_levels{static_cast<Level>(nft.levels.num_of_levels)};
	internal::JumpSubsets subsets{nft, symbols};
	const Node initial{0, StateSet{nft.initial}};
	std::list<Node> worklist{initial};
	std::map<Level, UniversalAntichain> processed{};
	std::map<Level, UniversalAntichain> pending{};
	processed[0].insert(initial.second);
	pending[0].track(initial.second);
	// 'paths[n] == {m, w}' denotes that the node 'n' was reached from the node 'm' over the word 'w',
	//  'paths[n].first == n' means that 'n' is the initial node.
	std::map<Node, std::pair<Node, Segment>> paths{{initial, {initial, Segment{}}}};
	internal::JumpSubsets::Successors successors{};
	std::vector<std::pair<Segment, Node>> steps{};
	while (!worklist.empty()) {
		const Node node{std::move(worklist.back())};
		worklist.pop_back();
		const auto& [level, places]{node};
		pending[level].untrack(places);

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

			UniversalAntichain& antichain{processed[succ.first]};
			if (antichain.subsumes(succ.second)) { continue; }
			antichain.insert(succ.second);
			pending[succ.first].prune(succ.second, [&](const StateSet& states) {
				worklist.remove(Node{succ.first, states});
			});
			pending[succ.first].track(succ.second);
			worklist.push_back(succ);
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
	UniversalAntichain antichain{};
	antichain.insert(StateSet(aut.initial));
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

			antichain.prune(succ, [&](const StateSet& states) { worklist.remove(states); });
			if (!antichain.insert(succ)) { continue; }
			worklist.push_back(succ);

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
