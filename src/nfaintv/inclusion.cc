/** @file
 * @brief Antichain inclusion and equivalence of interval NFAs, computed on the intervals.
 *
 * The search is that of @c mata::nfa::algorithms::is_included_antichains(), with a symbol post of the smaller state
 *  replaced by the pieces of one of its entries on which the successors of the bigger macrostate do not change. Each
 *  piece stands for its symbols, whose nodes mata would find subsumed by those of the first one, so the answers and
 *  counterexamples are mata's on the expanded automata.
 */

#include "mata/nfaintv/algorithms.hh"
#include "mata/nfaintv/nfaintv.hh"
#include "mata/utils/utils.hh"

#include "../nfa/antichain-inclusion.hh"

#include <algorithm>
#include <bit>
#include <cstdint>
#include <iterator>
#include <limits>
#include <optional>
#include <span>
#include <utility>
#include <vector>

using namespace mata::nfaintv;
using mata::nfa::internal::Node;
using mata::nfa::internal::ProcessedAntichain;
using mata::nfa::internal::Step;

namespace {

using Entry = IntervalPost::Entry;

constexpr State unreachable{std::numeric_limits<State>::max()};

/**
 * @brief The successors of a macrostate of the bigger automaton on the entries of one post of the smaller automaton.
 *
 * An entry is cut into pieces on which the targets of the macrostate, restricted to the states that reach a final
 *  state, do not change. Neighbouring pieces with equal successors are one piece. The posts of the macrostate are read
 *  forward once over the entries of the smaller post, as by mata's synchronized iterator.
 */
class MacrostateSuccessors {
  public:
	struct Piece {
		Symbol lo;
		StateSet bigger_succ;
	};

	MacrostateSuccessors(const NfaIntv& bigger, const std::vector<State>& distances_bigger)
		: bigger_{bigger},
		  distances_bigger_{distances_bigger} {}

	/// Starts reading the posts of @p macrostate. The entries then passed to @c pieces() must ascend.
	void reset(const StateSet& macrostate) {
		posts_.clear();
		for (const State state : macrostate) {
			const std::span<const Entry> entries{bigger_.delta[state].entries()};
			if (!entries.empty()) { posts_.push_back(entries); }
		}
		cursors_.assign(posts_.size(), 0);
	}

	/// The pieces of @p entry, in increasing order and covering it; valid until the next call.
	std::span<Piece> pieces(const Entry& entry) {
		pieces_.clear();
		overlaps_.clear();
		bool whole{true}; // Does every overlap cover the whole entry, which is then a single piece?
		for (size_t post{0}; post < posts_.size(); ++post) {
			const std::span<const Entry> entries{posts_[post]};
			size_t& cursor{cursors_[post]};
			while (cursor < entries.size() && entries[cursor].hi < entry.lo) { ++cursor; }
			// The cursor stays at an entry reaching past this one: it may overlap the next one too.
			for (size_t i{cursor}; i < entries.size() && entries[i].lo <= entry.hi; ++i) {
				const Entry& overlapping{entries[i]};
				overlaps_.push_back(
					Overlap{
						std::max(overlapping.lo, entry.lo), std::min(overlapping.hi, entry.hi), &overlapping.targets
					}
				);
				whole = whole && overlapping.lo <= entry.lo && entry.hi <= overlapping.hi;
			}
		}
		if (whole) {
			active_.clear();
			for (const Overlap& overlap : overlaps_) { active_.push_back(overlap.targets); }
			add_piece(entry.lo);
			return pieces_;
		}

		// A piece starts at the entry and wherever an overlap starts or has just ended.
		starts_.assign(1, entry.lo);
		for (const Overlap& overlap : overlaps_) {
			starts_.push_back(overlap.lo);
			if (overlap.hi < entry.hi) { starts_.push_back(overlap.hi + 1); }
		}
		std::ranges::sort(starts_);
		starts_.erase(std::ranges::unique(starts_).begin(), starts_.end());
		std::ranges::sort(overlaps_, {}, &Overlap::lo);
		active_overlaps_.clear();
		size_t next{0};
		for (const Symbol start : starts_) {
			std::erase_if(active_overlaps_, [&](const Overlap* const overlap) { return overlap->hi < start; });
			for (; next < overlaps_.size() && overlaps_[next].lo <= start; ++next) {
				active_overlaps_.push_back(&overlaps_[next]);
			}
			active_.clear();
			for (const Overlap* const overlap : active_overlaps_) { active_.push_back(overlap->targets); }
			add_piece(start);
		}
		return pieces_;
	}

  private:
	/// The part of an entry of the macrostate inside the smaller entry.
	struct Overlap {
		Symbol lo;
		Symbol hi;
		const Targets* targets;
	};

	/// Starts a piece at @p lo with the useful targets of @c active_, unless they equal those of the previous piece.
	void add_piece(const Symbol lo) {
		unite_useful_targets();
		if (!pieces_.empty() && std::ranges::equal(pieces_.back().bigger_succ, succ_)) { return; }
		StateSet bigger_succ{StateSet::with_reserved(succ_.size())};
		for (const State state : succ_) { bigger_succ.push_back(state); }
		pieces_.push_back(Piece{.lo = lo, .bigger_succ = std::move(bigger_succ)});
	}

	/// Writes the union of @c active_ without the states reaching no final state to @c succ_, in increasing order.
	///  As in mata's @c SynchronizedExistentialSymbolPostIterator::unify_targets(): one set is copied, two are merged,
	///  more are gathered in a bitset if dense and sorted otherwise.
	void unite_useful_targets() {
		succ_.clear();
		if (active_.size() == 1) {
			succ_.assign(active_[0]->begin(), active_[0]->end());
		} else if (active_.size() == 2) {
			std::ranges::set_union(*active_[0], *active_[1], std::back_inserter(succ_));
		} else if (active_.size() > 2) {
			size_t num_of_targets{0};
			State min_target{unreachable};
			State max_target{0};
			for (const Targets* const targets : active_) {
				num_of_targets += targets->size();
				min_target = std::min(min_target, targets->front());
				max_target = std::max(max_target, targets->back());
			}
			const size_t first_word{min_target / 64};
			const size_t num_of_words{(max_target / 64) - first_word + 1};
			if (num_of_words <= num_of_targets) {
				words_.assign(num_of_words, 0);
				for (const Targets* const targets : active_) {
					for (const State target : *targets) {
						words_[(target / 64) - first_word] |= uint64_t{1} << (target % 64);
					}
				}
				for (size_t word_idx{0}; word_idx < num_of_words; ++word_idx) {
					const auto word_base{static_cast<State>((first_word + word_idx) * 64)};
					for (uint64_t word{words_[word_idx]}; word != 0; word &= word - 1) {
						succ_.push_back(word_base + static_cast<State>(std::countr_zero(word)));
					}
				}
			} else {
				for (const Targets* const targets : active_) {
					succ_.insert(succ_.end(), targets->begin(), targets->end());
				}
				std::ranges::sort(succ_);
				succ_.erase(std::ranges::unique(succ_).begin(), succ_.end());
			}
		}
		std::erase_if(succ_, [&](const State state) { return distances_bigger_[state] == unreachable; });
	}

	const NfaIntv& bigger_;
	const std::vector<State>& distances_bigger_;
	std::vector<std::span<const Entry>> posts_{}; ///< The non-empty posts of the macrostate.
	std::vector<size_t> cursors_{}; ///< The first entry of each post that may overlap the next smaller entry.
	std::vector<Overlap> overlaps_{};
	std::vector<Symbol> starts_{};
	std::vector<const Overlap*> active_overlaps_{};
	std::vector<const Targets*> active_{};
	std::vector<uint64_t> words_{};
	std::vector<State> succ_{};
	std::vector<Piece> pieces_{};
};

bool is_included_by_antichains(
	const NfaIntv& smaller,
	const NfaIntv& bigger,
	const std::vector<State>& distances_smaller,
	const std::vector<State>& distances_bigger,
	Run* const cex
) {
	if (cex != nullptr) {
		cex->word.clear();
		cex->path.clear();
	}
	std::vector<Node> nodes{};
	std::vector<Step> steps{}; // Indexed like nodes; empty unless cex is requested.
	std::vector<size_t> worklist{};
	std::vector<ProcessedAntichain> processed(smaller.num_of_states());

	// As in mata: states reaching no final state contribute no word, so the smaller ones are not explored and the
	//  bigger ones are dropped from the macrostates.
	const auto min_dst{[&](const StateSet& set) {
		State min{unreachable};
		for (const State state : set) { min = std::min(min, distances_bigger[state]); }
		return min;
	}};

	for (const State state : smaller.initial) {
		if (smaller.final[state] && are_disjoint(bigger.initial, bigger.final)) {
			if (cex != nullptr) { cex->path = {state}; }
			return false;
		}
		if (distances_smaller[state] == unreachable) { continue; }
		StateSet bigger_set{bigger.initial};
		bigger_set.erase_if([&](const State bigger_state) { return distances_bigger[bigger_state] == unreachable; });
		const uint64_t signature{algorithms::macrostate_signature(bigger_set)};
		const size_t node_idx{nodes.size()};
		nodes.push_back(
			Node{
				.smaller_state = state, .bigger_set = std::move(bigger_set), .signature = signature, .dominated = false
			}
		);
		if (cex != nullptr) { steps.push_back(Step{.parent = node_idx, .symbol = 0}); }
		worklist.push_back(node_idx);
		processed[state].insert(nodes, node_idx);
	}

	MacrostateSuccessors successors{bigger, distances_bigger};
	while (!worklist.empty()) {
		const size_t node_idx{worklist.back()};
		worklist.pop_back();
		if (nodes[node_idx].dominated) { continue; }
		// Read by value: new nodes are appended below and may move the node.
		const State smaller_state{nodes[node_idx].smaller_state};
		const IntervalPost& smaller_post{smaller.delta[smaller_state]};
		successors.reset(nodes[node_idx].bigger_set);

		for (const Entry& smaller_entry : smaller_post) {
			const Targets& smaller_targets{smaller_entry.targets};
			for (MacrostateSuccessors::Piece& piece : successors.pieces(smaller_entry)) {
				StateSet& bigger_succ{piece.bigger_succ};
				const State bigger_succ_min_dst{min_dst(bigger_succ)};
				const uint64_t bigger_succ_signature{algorithms::macrostate_signature(bigger_succ)};
				for (auto target_it{smaller_targets.begin()}; target_it != smaller_targets.end(); ++target_it) {
					const State smaller_succ{*target_it};
					const State smaller_succ_dst{distances_smaller[smaller_succ]};
					if (smaller_succ_dst == unreachable) { continue; }
					// Exactly the final states have distance 0, so this also catches a final smaller_succ whose
					//  bigger_succ holds no final state.
					if (smaller_succ_dst < bigger_succ_min_dst) {
						if (cex != nullptr) {
							cex->word.push_back(piece.lo);
							cex->path.push_back(smaller_state);
							mata::nfa::internal::trace_back(nodes, steps, node_idx, *cex);
							// The successor may only be too far from a final state: complete by a shortest run.
							auto [word, path]{
								smaller.get_shortest_accepting_run_from_state(smaller_succ, distances_smaller)
							};
							cex->word.insert(cex->word.end(), word.begin(), word.end());
							cex->path.insert(cex->path.end(), path.begin(), path.end());
						}
						return false;
					}
					// bigger_succ is moved from only for the last target, after which the loop ends.
					// NOLINTNEXTLINE(bugprone-use-after-move)
					if (processed[smaller_succ].subsumes(nodes, bigger_succ, bigger_succ_signature)) { continue; }
					processed[smaller_succ].prune(nodes, bigger_succ, bigger_succ_signature);
					const size_t succ_idx{nodes.size()};
					const bool last_target{target_it + 1 == smaller_targets.end()};
					nodes.push_back(
						Node{
							.smaller_state = smaller_succ,
							.bigger_set = last_target ? std::move(bigger_succ) : bigger_succ,
							.signature = bigger_succ_signature,
							.dominated = false,
						}
					);
					if (cex != nullptr) { steps.push_back(Step{.parent = node_idx, .symbol = piece.lo}); }
					processed[smaller_succ].insert(nodes, succ_idx);
					worklist.push_back(succ_idx);
				}
			}
		}
	}
	return true;
}

} // namespace

bool algorithms::is_included_antichains(
	const NfaIntv& smaller, const NfaIntv& bigger, const std::span<const Interval> /*alphabet*/, Run* const cex
) {
	return is_included_by_antichains(smaller, bigger, smaller.distances_to_final(), bigger.distances_to_final(), cex);
}

bool algorithms::are_equivalent_epsilon_as_symbol(
	const NfaIntv& lhs,
	const NfaIntv& rhs,
	const std::span<const Interval> alphabet,
	const ParameterMap& params,
	Run* const cex
) {
	if (utils::haskey(params, "algorithm") && params.at("algorithm") == "antichains") {
		// Both directions need the distances of both automata; computed once, as in mata.
		const std::vector<State> distances_lhs{lhs.distances_to_final()};
		const std::vector<State> distances_rhs{rhs.distances_to_final()};
		return is_included_by_antichains(lhs, rhs, distances_lhs, distances_rhs, cex) &&
			   is_included_by_antichains(rhs, lhs, distances_rhs, distances_lhs, cex);
	}
	const AlphabetPartition partition{{lhs, rhs}, alphabet};
	std::optional<EnumAlphabet> numbered_alphabet{};
	if (!alphabet.empty()) { numbered_alphabet.emplace(partition.to_symbols(alphabet)); }
	const bool equivalent{nfa::algorithms::are_equivalent_epsilon_as_symbol(
		partition.to_nfa(lhs), partition.to_nfa(rhs), numbered_alphabet.has_value() ? &*numbered_alphabet : nullptr,
		params, cex
	)};
	if (cex != nullptr) { cex->word = partition.to_word(cex->word); }
	return equivalent;
}
