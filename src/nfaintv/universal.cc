/** @file
 * @brief Universality of interval NFAs and words of their complements, computed on the intervals.
 *
 * The searches are mata's on the expanded automaton, which reads the symbols of the alphabet in increasing order. A
 *  piece of the post of a macrostate is read once, at its lowest symbol of the alphabet: mata finds the successor
 *  of each of its later symbols subsumed by (or equal to) that of the first one. A symbol of the alphabet in no
 *  piece has no transition, and rejects. So the answers and the counterexamples of the antichain search are mata's.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/utils.hh"

#include "../intern-table.hh"
#include "../nfa/antichain-inclusion.hh"
#include "subset-construction.hh"

#include <algorithm>
#include <stdexcept>
#include <string>

using namespace mata::nfaintv;
using mata::nfa::internal::ProcessedAntichain;
using mata::nfa::internal::Step;

namespace {

/// The alphabet of the universality checks: @p alphabet, or the intervals used by @p aut, EPSILON included.
std::vector<Interval> resolved(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (alphabet.empty()) { return aut.get_used_intervals(); }
	return internal::normalized({alphabet.begin(), alphabet.end()});
}

/**
 * @brief Reads the post of @p macrostate over @p alphabet in increasing order of symbols.
 *
 * Calls @p on_successor(symbol, targets) with the lowest symbol of @p alphabet of each piece holding one, until it
 *  returns false. @p macrostate is read before the first call only.
 * @return The lowest symbol of @p alphabet without a transition, if it comes before the stop.
 */
template <typename F> class AlphabetReader {
  public:
	AlphabetReader(
		internal::MacrostatePost& post,
		const Delta& delta,
		const StateSet& macrostate,
		const std::span<const Interval> alphabet,
		F& on_successor
	)
		: alphabet_{alphabet} {
		const bool finished{
			post.for_each_piece(delta, macrostate, [this, &on_successor](const Interval piece, StateSet& targets) {
				const std::optional<Symbol> symbol{lowest_unread()};
				if (!symbol.has_value()) { return false; } // The rest of the post is outside of the alphabet.
				if (*symbol < piece.lo) {
					missing = symbol;
					return false;
				}
				next_symbol_ = uint64_t{piece.hi} + 1;
				return *symbol > piece.hi || on_successor(*symbol, targets);
			})
		};
		if (finished) { missing = lowest_unread(); }
	}

	std::optional<Symbol> missing{};

  private:
	std::optional<Symbol> lowest_unread() {
		while (next_interval_ < alphabet_.size() && alphabet_[next_interval_].hi < next_symbol_) { ++next_interval_; }
		if (next_interval_ == alphabet_.size()) { return std::nullopt; }
		return static_cast<Symbol>(std::max<uint64_t>(alphabet_[next_interval_].lo, next_symbol_));
	}

	const std::span<const Interval> alphabet_;
	size_t next_interval_{0};
	uint64_t next_symbol_{0}; // The lowest symbol not read yet.
};

template <typename F>
std::optional<Symbol> read_post(
	internal::MacrostatePost& post,
	const Delta& delta,
	const StateSet& macrostate,
	const std::span<const Interval> alphabet,
	F&& on_successor
) {
	return AlphabetReader<F>{post, delta, macrostate, alphabet, std::forward<F>(on_successor)}.missing;
}

/// Appends to @p word the symbols from the initial node to @p node_idx and then @p symbol.
void write_word(const std::vector<Step>& steps, const size_t node_idx, const Symbol symbol, Word& word) {
	word.clear();
	word.push_back(symbol);
	for (size_t current{node_idx}; steps[current].parent != current; current = steps[current].parent) {
		word.push_back(steps[current].symbol);
	}
	std::ranges::reverse(word);
}

/// A word over @p alphabet (resolved) that @p aut rejects, by the subset construction stopped at the first one.
std::optional<Word> rejected_word(const NfaIntv& aut, const std::span<const Interval> alphabet) {
	if (are_disjoint(aut.initial, aut.final)) { return Word{}; }
	// Numbered as their steps.
	mata::utils::InternTable<StateSet> macrostates{};
	macrostates.insert(StateSet{aut.initial});
	std::vector<Step> steps{{.parent = 0, .symbol = 0}};
	std::vector<size_t> worklist{0};
	internal::MacrostatePost post{};
	while (!worklist.empty()) {
		const size_t node_idx{worklist.back()};
		worklist.pop_back();
		std::optional<Word> rejected{};
		// The macrostate is read before the first successor, so inserting new ones does not disturb the reading.
		const std::optional<Symbol> missing{
			read_post(post, aut.delta, macrostates[node_idx], alphabet, [&](const Symbol symbol, StateSet& targets) {
				const auto [target, inserted]{macrostates.insert(std::move(targets))};
				if (!inserted) { return true; }
				steps.push_back(Step{.parent = node_idx, .symbol = symbol});
				if (!aut.final.intersects_with(macrostates[target])) {
					write_word(steps, node_idx, symbol, rejected.emplace());
					return false;
				}
				worklist.push_back(target);
				return true;
			})
		};
		if (missing.has_value()) {
			Word word{};
			write_word(steps, node_idx, *missing, word);
			return word;
		}
		if (rejected.has_value()) { return rejected; }
	}
	return std::nullopt;
}

bool is_universal_naive(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	if (cex != nullptr) {
		cex->word.clear();
		cex->path.clear();
	}
	std::optional<Word> word{rejected_word(aut, alphabet)};
	if (!word.has_value()) { return true; }
	if (cex != nullptr) { cex->word = std::move(*word); }
	return false;
}

bool is_universal_antichains(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	if (cex != nullptr) {
		cex->word.clear();
		cex->path.clear();
	}
	if (are_disjoint(aut.initial, aut.final)) { return false; }

	struct Macrostate {
		StateSet bigger_set{};
		uint64_t signature{0};
	};
	StateSet initial_set{aut.initial};
	const uint64_t initial_signature{algorithms::macrostate_signature(initial_set)};
	std::vector<Macrostate> nodes{{std::move(initial_set), initial_signature}};
	std::vector<size_t> worklist{0};
	ProcessedAntichain processed{};
	processed.insert(nodes, 0);
	std::vector<Step> steps{};
	if (cex != nullptr) { steps.push_back(Step{.parent = 0, .symbol = 0}); }

	internal::MacrostatePost post{};
	while (!worklist.empty()) {
		const size_t node_idx{worklist.back()};
		worklist.pop_back();
		// Pruning empties the set of a dominated node.
		if (nodes[node_idx].bigger_set.empty()) { continue; }
		std::optional<Symbol> rejected{};
		const std::optional<Symbol> missing{read_post(
			post, aut.delta, nodes[node_idx].bigger_set, alphabet, [&](const Symbol symbol, StateSet& succ_set) {
				if (!aut.final.intersects_with(succ_set)) {
					rejected = symbol;
					return false;
				}
				const uint64_t succ_signature{algorithms::macrostate_signature(succ_set)};
				if (processed.subsumes(nodes, succ_set, succ_signature)) { return true; }
				processed.prune(nodes, succ_set, succ_signature, [](Macrostate& node) {
					node.bigger_set = StateSet{};
				});
				const size_t succ_idx{nodes.size()};
				nodes.push_back(Macrostate{.bigger_set = std::move(succ_set), .signature = succ_signature});
				if (cex != nullptr) { steps.push_back(Step{.parent = node_idx, .symbol = symbol}); }
				processed.insert(nodes, succ_idx);
				worklist.push_back(succ_idx);
				return true;
			}
		)};
		if (missing.has_value()) { rejected = missing; }
		if (rejected.has_value()) {
			if (cex != nullptr) { write_word(steps, node_idx, *rejected, cex->word); }
			return false;
		}
	}
	return true;
}

} // namespace

bool algorithms::is_universal_naive(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return ::is_universal_naive(aut, resolved(aut, alphabet), cex);
}

bool algorithms::is_universal_antichains(const NfaIntv& aut, const std::span<const Interval> alphabet, Run* const cex) {
	return ::is_universal_antichains(aut, resolved(aut, alphabet), cex);
}

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, Run* const cex, const ParameterMap& params) const {
	if (!utils::haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			utils::to_string(params)
		);
	}
	const std::string& algorithm{params.at("algorithm")};
	if (algorithm != "naive" && algorithm != "antichains") {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"algorithm\" key: " + algorithm
		);
	}
	// As in mata, epsilon is removed from the automaton and from the alphabet, which the checks read as a letter.
	std::vector<Interval> symbols{resolved(*this, alphabet)};
	if (!symbols.empty() && symbols.back().is_epsilon()) { symbols.pop_back(); }
	const auto check{algorithm == "naive" ? ::is_universal_naive : ::is_universal_antichains};
	// EPSILON is the largest symbol and never shares an entry, so it can only be the last entry of a post.
	for (State state{0}; state < delta.num_of_states(); ++state) {
		const std::span<const IntervalPost::Entry> entries{delta[state].entries()};
		if (!entries.empty() && entries.back().lo == EPSILON) {
			return check(mata::nfaintv::remove_epsilon(*this), symbols, cex);
		}
	}
	return check(*this, symbols, cex);
}

bool NfaIntv::is_universal(const std::span<const Interval> alphabet, const ParameterMap& params) const {
	return is_universal(alphabet, nullptr, params);
}

std::optional<Word> NfaIntv::get_word_from_complement(const std::span<const Interval> alphabet) const {
	return rejected_word(*this, resolved(*this, alphabet));
}
