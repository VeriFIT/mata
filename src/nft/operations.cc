/** @file
 * @brief Operations on Nondeterministic Finite Transducers (NFTs).
 */

#include <algorithm>
#include <bit>
#include <cstdint>
#include <deque>
#include <format>
#include <iterator>
#include <limits>
#include <map>
#include <numeric>
#include <optional>
#include <queue>
#include <ranges>
#include <span>
#include <stdexcept>
#include <type_traits>
#include <unordered_map>
#include <utility>

#include "../intern-table.hh"
#include "../nfa/epsilon-internal.hh"
#include "../simulation-bit-row.hh"
#include "../simulation-class-rows.hh"
#include "../simulation-pairs.hh"
#include "../unite-target-sets.hh"
#include "mata/core/graph-index.hh"
#include "mata/nfa/algorithms.hh"
#include "mata/nft/algorithms.hh"
#include "mata/nft/delta.hh"
#include "mata/nft/nft.hh"
#include "mata/simlib/explicit_lts.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/detail/bitmap.hh"
#include "mata/utils/sparse-set.hh"
#include "nft-internal.hh"

using namespace mata::utils;
using namespace mata::nft;
using namespace mata::nfa;
using namespace mata;
using mata::Symbol;

using StateBoolArray = std::vector<bool>; ///< Bool array for states in the automaton.

namespace {
/**
 * @brief Forward direct simulation: @c get(p, q) is true iff @c q simulates @c p.
 *
 * A final state may only be simulated by a final state, and states on different levels may not be
 *  related at all. Both used to be encoded as self-loops over fresh symbols derived from the largest
 *  used symbol: `max + 1` for the finals and `max + 2 + level` for every state. That added
 *  `|Q| + |F|` transitions and `num_of_levels + 1` labels, and the arithmetic wrapped onto real
 *  symbols whenever @c EPSILON or @c DONT_CARE was present (#727), which silently related states that
 *  must not be related. The same constraints are the initial partition of the states by
 *  `(level, final)` with the block relation `level(B) == level(B') && (final(B) -> final(B'))`.
 *
 * @tparam Relation @c Simlib::Util::BinaryRelation, or @c Simlib::Util::PartitionRelation, which keeps the
 *  partition-relation pair of the engine instead of expanding it to a bit for every pair of states.
 */
template <class Relation> Relation compute_fw_direct_simulation(const Nft& aut) {
	const size_t state_num{aut.num_of_states()};
	Simlib::ExplicitLTS lts_for_simulation(state_num);

	for (const Transition& transition : aut.delta.transitions()) {
		lts_for_simulation.add_transition(transition.source, transition.symbol, transition.target);
	}
	lts_for_simulation.init();

	// One block per occupied (level, final) pair; the engine rejects empty blocks.
	std::map<std::pair<Level, bool>, size_t> block_of{};
	std::vector<std::vector<size_t>> partition{};
	std::vector<std::pair<Level, bool>> block_key{};
	for (State state{0}; state < state_num; ++state) {
		const std::pair<Level, bool> key{aut.levels[state], aut.final[state]};
		const auto [it, inserted]{block_of.try_emplace(key, partition.size())};
		if (inserted) {
			partition.emplace_back();
			block_key.push_back(key);
		}
		partition[it->second].push_back(state);
	}

	Simlib::Util::BinaryRelation relation{partition.size(), false};
	for (size_t simulated{0}; simulated < partition.size(); ++simulated) {
		for (size_t simulating{0}; simulating < partition.size(); ++simulating) {
			const auto& [simulated_level, simulated_final]{block_key[simulated]};
			const auto& [simulating_level, simulating_final]{block_key[simulating]};
			if (simulated_level == simulating_level && (!simulated_final || simulating_final)) {
				relation.set(simulated, simulating, true);
			}
		}
	}

	if constexpr (std::is_same_v<Relation, Simlib::Util::PartitionRelation>) {
		return lts_for_simulation.compute_block_simulation(partition, relation, state_num);
	} else {
		return lts_for_simulation.compute_simulation(partition, relation, state_num);
	}
}

/// Drops the targets of a symbol post that another target from another class of the simulation simulates.
template <class Relation> class UnsimulatedTargets {
  public:
	/// @param[in] quot_proj The representative of the class of every state.
	/// @param[in] reduced The class of every state.
	/// @param[in] representative_of_class The representative of every class.
	UnsimulatedTargets(
		const Nft& aut,
		const Relation& sim_relation,
		const std::vector<size_t>& quot_proj,
		const std::vector<State>& reduced,
		const std::vector<State>& representative_of_class
	)
		: sim_relation_{sim_relation},
		  quot_proj_{quot_proj},
		  reduced_{reduced},
		  class_rows_{aut, sim_relation, representative_of_class, [&](const State s) { return reduced[s]; }},
		  class_mask_(class_rows_.num_of_words(), 0) {}

	/// The classes of @p targets that are left.
	SmallStateSet operator()(const SmallStateSet& targets) {
		SmallStateSet kept;
		if (class_rows_.applies_to(targets.size())) {
			class_rows_.keep_unsimulated(targets, reduced_, class_mask_, kept);
			return kept;
		}
		// Small sets, as the targets they come from: singletons stay inline and the result moves into the post.
		SmallStateSet representatives;
		for (const State s : targets) { representatives.insert(static_cast<State>(quot_proj_[s])); }
		for (const State s : representatives) {
			if (std::ranges::none_of(representatives, [&](const State p) {
					return s != p && sim_relation_.get(s, p);
				})) {
				kept.insert(reduced_[s]);
			}
		}
		return kept;
	}

  private:
	const Relation& sim_relation_;
	const std::vector<size_t>& quot_proj_;
	const std::vector<State>& reduced_;
	simulation::ClassSimulationRows class_rows_;
	std::vector<uint64_t> class_mask_;
};

template <> class UnsimulatedTargets<simulation::PairRelation> {
  public:
	UnsimulatedTargets(
		const Nft& aut,
		const simulation::PairRelation& sim_relation,
		const std::vector<size_t>& /*quot_proj*/,
		const std::vector<State>& reduced,
		const std::vector<State>& /*representative_of_class*/
	)
		: sim_relation_{sim_relation},
		  reduced_{reduced},
		  is_target_(aut.num_of_states(), 0) {}

	SmallStateSet operator()(const SmallStateSet& targets) {
		SmallStateSet kept;
		sim_relation_.keep_unsimulated(targets, reduced_, is_target_, kept);
		return kept;
	}

  private:
	const simulation::PairRelation& sim_relation_;
	const std::vector<State>& reduced_;
	std::vector<char> is_target_;
};

template <class Relation>
Nft quotient_by_simulation(const Nft& aut, const Relation& sim_relation, StateRenaming& state_renaming) {
	Nft result;
	result.levels.num_of_levels = aut.levels.num_of_levels;

	// for State q, quot_proj[q] should be the representative state representing the symmetric class of states in
	// simulation
	std::vector<size_t> quot_proj;
	sim_relation.get_symmetric_quotient_projection(quot_proj);

	const size_t num_of_states = aut.num_of_states();

	// map each state q of aut to the state of the reduced automaton representing the simulation class of q
	constexpr State no_state{std::numeric_limits<State>::max()};
	std::vector<State> reduced(num_of_states, no_state);
	// The representative of each class, by class.
	std::vector<State> representative_of_class{};
	for (State q = 0; q < num_of_states; ++q) {
		const State q_repr_state{static_cast<State>(quot_proj[q])};
		if (reduced[q_repr_state] == no_state) {
			MATA_ASSERT(aut.levels[q] == aut.levels[q_repr_state]);
			reduced[q_repr_state] = result.add_state_with_level(aut.levels[q_repr_state]);
			representative_of_class.push_back(q_repr_state);
		}
		reduced[q] = reduced[q_repr_state];
	}
	UnsimulatedTargets<Relation> unsimulated_targets{aut, sim_relation, quot_proj, reduced, representative_of_class};

	for (State q = 0; q < num_of_states; ++q) {
		const State q_class_state = reduced[q];

		if (aut.initial[q]) { // if a symmetric class contains initial state, then the whole class should be initial
			result.initial.insert(q_class_state);
		}

		if (quot_proj[q] == q) {
			// we process only transitions starting from the representative state, this is enough for simulation
			const StatePost& q_post{aut.delta.state_post(q)};
			// Sized exactly: every symbol post of q gives one symbol post of its class.
			StatePost& q_class_post{result.delta.mutable_state_post(q_class_state)};
			q_class_post.reserve(q_post.size());
			for (const auto& q_trans : q_post) {
				if (q_trans.targets.size() == 1) {
					q_class_post.push_back(
						SymbolPost{q_trans.symbol, SmallStateSet{reduced[quot_proj[q_trans.targets.front()]]}}
					);
					continue;
				}
				// q_trans.symbol is larger than the symbols added so far, as the state post of q is ordered.
				MATA_ASSERT(q_class_post.empty() || q_class_post.back().symbol < q_trans.symbol);
				q_class_post.push_back(SymbolPost(q_trans.symbol, unsimulated_targets(q_trans.targets)));
			}

			if (aut.final[q]) { // if q is final, then all states in its class are final => we make q_class_state final
				result.final.insert(q_class_state);
			}
		}
	}

	state_renaming.clear();
	state_renaming.reserve(num_of_states);
	for (State q = 0; q < num_of_states; ++q) { state_renaming.emplace(q, reduced[q]); }
	return result;
}

Nft reduce_size_by_simulation(const Nft& aut, StateRenaming& state_renaming) {
	const std::span<const Level> levels{aut.levels.data(), aut.levels.size()};
	if (simulation::computes_bit_row_simulation(aut)) {
		return quotient_by_simulation(aut, simulation::bit_row_fw_direct_simulation(aut, levels), state_renaming);
	}
	if (const auto relation{simulation::pair_fw_direct_simulation(aut, levels)}; relation.has_value()) {
		return quotient_by_simulation(aut, *relation, state_renaming);
	}
	return quotient_by_simulation(
		aut, compute_fw_direct_simulation<Simlib::Util::PartitionRelation>(aut), state_renaming
	);
}

/**
 * @brief Reduce @p aut by simulation after merging the states with identical successors.
 *
 * The simulation costs the product of the numbers of states and transitions. States with the same level, finality
 *  and successors are simulation equivalent and numbered by their smallest states, so the quotient by the
 *  simulation of the merged transducer is the quotient of @p aut itself.
 */
/// Deduplicate mapped targets in class order, clearing the zero-filled @p class_bitmap.
[[gnu::noinline]] void map_targets_with_class_bitmap(
	const SymbolPost& symbol_post,
	const std::vector<State>& class_of,
	const size_t num_bitmap_words,
	std::vector<uint64_t>& class_bitmap,
	std::vector<State>& targets
) {
	if (class_bitmap.empty()) { class_bitmap.assign(num_bitmap_words, 0); }
	const detail::BitSpan class_bits{class_bitmap};
	for (const State target : symbol_post.targets) { class_bits.set(class_of[target]); }
	class_bits.drain([&](const size_t target_class) { targets.push_back(static_cast<State>(target_class)); });
}

Nft reduce_by_merge_and_simulation(const Nft& aut, StateRenaming& state_renaming) {
	const size_t num_of_states{aut.num_of_states()};
	const std::vector<State> class_of{nfa::algorithms::identical_successor_classes(
		aut, num_of_states, std::span<const Level>{aut.levels.data(), aut.levels.size()}
	)};
	const size_t num_of_classes{num_of_states == 0 ? 0 : static_cast<size_t>(std::ranges::max(class_of)) + 1};
	if (num_of_classes == num_of_states) { return reduce_size_by_simulation(aut, state_renaming); }

	Nft merged{Nft::with_levels(aut.levels.num_of_levels)};
	std::vector<State> targets;
	constexpr size_t min_bitmap_targets{32};
	constexpr size_t max_bitmap_words{1'024};
	const size_t num_bitmap_words{detail::bitmap_words(num_of_classes)};
	std::vector<uint64_t> class_bitmap;
	State num_of_built{0};
	for (State q{0}; q < num_of_states; ++q) {
		const State merged_q{class_of[q]};
		if (aut.initial[q]) { merged.initial.insert(merged_q); }
		// The classes are numbered in the order of their smallest states, so a new class is the next state.
		if (merged_q < num_of_built) { continue; }
		MATA_ASSERT(merged_q == num_of_built);
		++num_of_built;
		merged.add_state_with_level(merged_q, aut.levels[q]);
		if (aut.final[q]) { merged.final.insert(merged_q); }
		StatePost& merged_post{merged.delta.mutable_state_post(merged_q)};
		for (const SymbolPost& symbol_post : aut.delta[q]) {
			targets.clear();
			// Dense class IDs are deduplicated in a bounded bitmap instead of sorted; sparse posts keep the old path.
			if (symbol_post.targets.size() >= min_bitmap_targets && num_bitmap_words <= max_bitmap_words &&
				num_bitmap_words <= symbol_post.targets.size()) {
				map_targets_with_class_bitmap(symbol_post, class_of, num_bitmap_words, class_bitmap, targets);
			} else {
				for (const State target : symbol_post.targets) { targets.push_back(class_of[target]); }
				std::ranges::sort(targets);
				targets.erase(std::ranges::unique(targets).begin(), targets.end());
			}
			merged_post.push_back(SymbolPost{symbol_post.symbol, std::span<const State>{targets}});
		}
	}

	StateRenaming merged_renaming;
	Nft result{reduce_size_by_simulation(merged, merged_renaming)};
	state_renaming.clear();
	state_renaming.reserve(num_of_states);
	for (State q{0}; q < num_of_states; ++q) { state_renaming[q] = merged_renaming.at(class_of[q]); }
	return result;
}

/// Which neighbours a bisimulation compares: successors and finality, or predecessors and initiality.
enum class BisimulationDirection : uint8_t { Forward, Backward };

/// A partition of the states: the block of every state, blocks numbered by their smallest states.
struct Blocks {
	std::vector<State> block_of{};
	size_t num_of_blocks{0};
};

/**
 * @brief Coarsest bisimulation of @p aut in @p direction that keeps states on different levels apart.
 *
 * Signature refinement from the partition by level and by the distance to the final states (forward) or from the
 * initial states (backward). The signature of a state is the set of its (symbol, block of the neighbour) pairs. Every
 * round recomputes only the states one of whose neighbours moved to another block; a block keeps the states with its
 * old signature.
 */
Blocks coarsest_bisimulation(const Nft& aut, const BisimulationDirection direction) {
	using Pair = std::pair<Symbol, State>;
	const size_t num_of_states{aut.num_of_states()};
	const bool forward{direction == BisimulationDirection::Forward};
	// The (symbol, neighbour) pairs a state's signature reads, and the states whose signatures read a state.
	std::vector<size_t> edge_offsets(num_of_states + 1, 0);
	std::vector<size_t> reader_offsets(num_of_states + 1, 0);
	for (const Transition& transition : aut.delta.transitions()) {
		++edge_offsets[(forward ? transition.source : transition.target) + 1];
		++reader_offsets[(forward ? transition.target : transition.source) + 1];
	}
	std::vector<Pair> edges(mata::internal::prepare_cursors(edge_offsets));
	std::vector<State> readers(mata::internal::prepare_cursors(reader_offsets));
	for (const Transition& transition : aut.delta.transitions()) {
		const State owner{forward ? transition.source : transition.target};
		const State neighbour{forward ? transition.target : transition.source};
		edges[edge_offsets[owner + 1]++] = {transition.symbol, neighbour};
		readers[reader_offsets[neighbour + 1]++] = owner;
	}

	// Bisimilar states have equal distances: a shortest path of one is matched by a path of the other. The refinement
	//  would find the distances itself, but at the cost of a round per step.
	const auto& flagged_states{forward ? aut.final : aut.initial};
	std::vector<State> block_of(num_of_states, Limits::max_state);
	std::vector<size_t> block_size{};
	// The declared number of levels can be far above the number of states, so only levels below the latter get a table
	//  entry. The rare higher levels go through a map.
	const size_t direct_levels{std::min<size_t>(aut.levels.num_of_levels, num_of_states)};
	std::vector<State> block_of_level(direct_levels, Limits::max_state); // Of the current distance.
	std::unordered_map<Level, State> block_of_high_level{};
	std::vector<Level> levels_at_distance{};
	const auto start_distance = [&]() {
		for (const Level level : levels_at_distance) {
			if (level < direct_levels) {
				block_of_level[level] = Limits::max_state;
			} else {
				block_of_high_level.at(level) = Limits::max_state;
			}
		}
		levels_at_distance.clear();
	};
	const auto block_for_level = [&](const Level level) -> State& {
		if (level < direct_levels) { return block_of_level[level]; }
		return block_of_high_level.try_emplace(level, Limits::max_state).first->second;
	};
	const auto add_to_block = [&](const State state) {
		if (state >= aut.levels.size()) {
			throw std::invalid_argument("bisimulation: state " + std::to_string(state) + " has no level");
		}
		const Level level{aut.levels[state]};
		if (level >= aut.levels.num_of_levels) {
			throw std::invalid_argument(
				"bisimulation: state " + std::to_string(state) + " has level " + std::to_string(level) +
				" outside the declared range"
			);
		}
		State& block{block_for_level(level)};
		if (block == Limits::max_state) {
			levels_at_distance.push_back(level);
			block = static_cast<State>(block_size.size());
			block_size.push_back(0);
		}
		block_of[state] = block;
		++block_size[block];
	};
	std::vector<State> frontier(flagged_states.begin(), flagged_states.end());
	std::vector<State> next_frontier{};
	start_distance();
	for (const State state : frontier) { add_to_block(state); }
	while (!frontier.empty()) {
		start_distance();
		next_frontier.clear();
		for (const State state : frontier) {
			for (size_t reader{reader_offsets[state]}; reader < reader_offsets[state + 1]; ++reader) {
				const State next{readers[reader]};
				if (block_of[next] != Limits::max_state) { continue; }
				add_to_block(next);
				next_frontier.push_back(next);
			}
		}
		std::swap(frontier, next_frontier);
	}
	// The states with no path share the infinite distance.
	for (State state{0}; state < num_of_states; ++state) {
		if (block_of[state] == Limits::max_state) { add_to_block(state); }
	}

	// The signatures of one round's dirty states, back to back; a dirty state knows its [begin, end).
	struct Dirty {
		State block; // Of the state; blocks only change after the round's records are sorted.
		size_t hash;
		State state;
		size_t begin;
		size_t end;
	};
	std::vector<Pair> signatures{};
	const auto signature_of = [&](const Dirty& entry) {
		return std::span<const Pair>{signatures}.subspan(entry.begin, entry.end - entry.begin);
	};
	// Invariant: the states not being recomputed have the signature of their block, kept in an append-only arena.
	std::vector<Pair> block_signature_arena{};
	std::vector<std::pair<size_t, size_t>> block_signature(block_size.size(), {0, 0});
	const auto block_signature_of = [&](const State block) {
		const auto [begin, end]{block_signature[block]};
		return std::span<const Pair>{block_signature_arena}.subspan(begin, end - begin);
	};
	const auto set_block_signature = [&](const State block, const std::span<const Pair> signature) {
		block_signature[block] = {block_signature_arena.size(), block_signature_arena.size() + signature.size()};
		block_signature_arena.insert(block_signature_arena.end(), signature.begin(), signature.end());
	};

	std::vector<State> dirty(num_of_states);
	std::iota(dirty.begin(), dirty.end(), State{0});
	std::vector<char> is_dirty(num_of_states, 1);
	std::vector<State> next_dirty{};
	std::vector<Dirty> hashed{};
	std::vector<std::pair<size_t, size_t>> groups{}; // Equal signatures in a block: (first index in the run, size).
	std::vector<size_t> group_of{};
	std::vector<State> new_block{};

	// Split the block of the dirty states in @p run by their signatures.
	const auto split_block = [&](const std::span<const Dirty> run) {
		const State block{run[0].block};
		groups.clear();
		group_of.resize(run.size());
		for (size_t i{0}; i < run.size(); ++i) {
			size_t group{groups.size()};
			// Equal hashes are adjacent: search back over the groups of the same hash only.
			for (size_t candidate{groups.size()};
				 candidate-- > 0 && run[groups[candidate].first].hash == run[i].hash;) {
				if (std::ranges::equal(signature_of(run[groups[candidate].first]), signature_of(run[i]))) {
					group = candidate;
					break;
				}
			}
			if (group == groups.size()) { groups.emplace_back(i, 0); }
			++groups[group].second;
			group_of[i] = group;
		}
		// The group with the signature of the clean states keeps the block; without clean states, the largest one.
		size_t keeper{groups.size()};
		if (run.size() < block_size[block]) {
			for (size_t candidate{0}; candidate < groups.size(); ++candidate) {
				if (std::ranges::equal(signature_of(run[groups[candidate].first]), block_signature_of(block))) {
					keeper = candidate;
				}
			}
		} else {
			keeper = 0;
			for (size_t candidate{1}; candidate < groups.size(); ++candidate) {
				if (groups[candidate].second > groups[keeper].second) { keeper = candidate; }
			}
			set_block_signature(block, signature_of(run[groups[keeper].first]));
		}
		new_block.assign(groups.size(), block);
		for (size_t candidate{0}; candidate < groups.size(); ++candidate) {
			if (candidate == keeper) { continue; }
			new_block[candidate] = static_cast<State>(block_size.size());
			block_size.push_back(0);
			block_signature.emplace_back(0, 0);
			set_block_signature(new_block[candidate], signature_of(run[groups[candidate].first]));
		}
		for (size_t i{0}; i < run.size(); ++i) {
			const State target_block{new_block[group_of[i]]};
			if (target_block == block) { continue; }
			const State state{run[i].state};
			--block_size[block];
			++block_size[target_block];
			block_of[state] = target_block;
			for (size_t reader{reader_offsets[state]}; reader < reader_offsets[state + 1]; ++reader) {
				next_dirty.push_back(readers[reader]);
			}
		}
	};

	while (!dirty.empty()) {
		signatures.clear();
		hashed.clear();
		for (const State state : dirty) {
			// A singleton block cannot split, and only its own split reads its signature.
			if (block_size[block_of[state]] == 1) { continue; }
			const size_t begin{signatures.size()};
			for (size_t edge{edge_offsets[state]}; edge < edge_offsets[state + 1]; ++edge) {
				signatures.emplace_back(edges[edge].first, block_of[edges[edge].second]);
			}
			const auto signature{signatures.begin() + static_cast<std::ptrdiff_t>(begin)};
			std::sort(signature, signatures.end());
			signatures.erase(std::unique(signature, signatures.end()), signatures.end());
			size_t hash{signatures.size() - begin};
			for (size_t i{begin}; i < signatures.size(); ++i) {
				if constexpr (sizeof(Symbol) == 4 && sizeof(State) == 4) {
					const uint64_t packed{(uint64_t{signatures[i].first} << 32) | signatures[i].second};
					hash = hash_combine(hash, packed);
				} else {
					hash = hash_combine(hash_combine(hash, signatures[i].first), signatures[i].second);
				}
			}
			hashed.push_back(
				Dirty{.block = block_of[state], .hash = hash, .state = state, .begin = begin, .end = signatures.size()}
			);
		}
		// The dirty states of a block become adjacent, sorted by hash.
		std::ranges::sort(hashed, {}, [](const Dirty& entry) { return std::pair{entry.block, entry.hash}; });
		next_dirty.clear();
		const auto same_block = [](const Dirty& lhs, const Dirty& rhs) { return lhs.block == rhs.block; };
		for (const auto run : hashed | std::views::chunk_by(same_block)) { split_block(run); }
		for (const State state : dirty) { is_dirty[state] = 0; }
		dirty.clear();
		for (const State state : next_dirty) {
			if (!is_dirty[state]) {
				is_dirty[state] = 1;
				dirty.push_back(state);
			}
		}
	}

	Blocks blocks{.block_of = std::move(block_of), .num_of_blocks = 0};
	std::vector<State> renumbered(block_size.size(), Limits::max_state);
	for (State& block : blocks.block_of) {
		State& renumbered_block{renumbered[block]};
		if (renumbered_block == Limits::max_state) { renumbered_block = static_cast<State>(blocks.num_of_blocks++); }
		block = renumbered_block;
	}
	return blocks;
}

/**
 * @brief Quotient of @p aut by its coarsest bisimulation @p blocks in @p direction.
 *
 * A block has the transitions of all its members. Forward bisimilar states have the same (symbol, target block)
 *  pairs, so the first member of a block has them all; backward bisimilar ones need the union.
 */
Nft quotient_by_bisimulation(const Nft& aut, const Blocks& blocks, const BisimulationDirection direction) {
	const size_t num_of_states{aut.num_of_states()};
	Nft result{Nft::with_levels(aut.levels.num_of_levels)};
	// Blocks are numbered by their smallest states, so the first member of each block comes in block order.
	std::vector<size_t> member_offsets(blocks.num_of_blocks + 1, 0);
	for (State state{0}; state < num_of_states; ++state) {
		const State block{blocks.block_of[state]};
		if (block == result.num_of_states()) { result.add_state_with_level(aut.levels[state]); }
		++member_offsets[block + 1];
	}
	std::vector<State> members(mata::internal::prepare_cursors(member_offsets));
	for (State state{0}; state < num_of_states; ++state) {
		members[member_offsets[blocks.block_of[state] + 1]++] = state;
	}

	std::vector<std::pair<Symbol, State>> moves{};
	std::vector<State> targets{};
	for (State block{0}; block < blocks.num_of_blocks; ++block) {
		StatePost& post{result.delta.mutable_state_post(block)};
		if (direction == BisimulationDirection::Forward) {
			// The representative's posts are already sorted by symbol; only mapped targets need deduplication.
			for (const SymbolPost& symbol_post : aut.delta[members[member_offsets[block]]]) {
				targets.clear();
				for (const State target : symbol_post.targets) { targets.push_back(blocks.block_of[target]); }
				std::ranges::sort(targets);
				targets.erase(std::ranges::unique(targets).begin(), targets.end());
				post.push_back(SymbolPost{symbol_post.symbol, std::span<const State>{targets}});
			}
			continue;
		}
		moves.clear();
		for (size_t member{member_offsets[block]}; member < member_offsets[block + 1]; ++member) {
			for (const SymbolPost& symbol_post : aut.delta[members[member]]) {
				for (const State target : symbol_post.targets) {
					moves.emplace_back(symbol_post.symbol, blocks.block_of[target]);
				}
			}
		}
		std::ranges::sort(moves);
		moves.erase(std::ranges::unique(moves).begin(), moves.end());
		for (auto move{moves.begin()}; move != moves.end();) {
			const Symbol symbol{move->first};
			targets.clear();
			for (; move != moves.end() && move->first == symbol; ++move) { targets.push_back(move->second); }
			post.push_back(SymbolPost{symbol, std::span<const State>{targets}});
		}
	}
	for (const State state : aut.initial) { result.initial.insert(blocks.block_of[state]); }
	for (const State state : aut.final) { result.final.insert(blocks.block_of[state]); }
	result.alphabets = aut.alphabets;
	return result;
}

/**
 * @brief Reduce @p aut by alternating forward and backward bisimulation quotients until neither merges states.
 *
 * A quotient by the coarsest bisimulation in one direction is minimal in that direction, so the reduction stops once
 *  the other direction merges nothing either.
 * @param[out] renaming The state of the result of every state of @p aut.
 */
Nft reduce_by_bisimulation(
	const Nft& aut, std::vector<State>& renaming, const size_t max_directions = std::numeric_limits<size_t>::max()
) {
	renaming.resize(aut.num_of_states());
	std::iota(renaming.begin(), renaming.end(), State{0});
	Nft reduced{};
	const Nft* current{&aut};
	BisimulationDirection direction{
		max_directions == 2 ? BisimulationDirection::Backward : BisimulationDirection::Forward
	};
	for (size_t num_of_stable_directions{0}, directions{0}; num_of_stable_directions < 2 && directions < max_directions;
		 ++directions) {
		const Blocks blocks{coarsest_bisimulation(*current, direction)};
		if (blocks.num_of_blocks == current->num_of_states()) {
			++num_of_stable_directions;
		} else {
			reduced = quotient_by_bisimulation(*current, blocks, direction);
			current = &reduced;
			for (State& state : renaming) { state = blocks.block_of[state]; }
			num_of_stable_directions = 1;
		}
		direction = direction == BisimulationDirection::Forward ? BisimulationDirection::Backward
																: BisimulationDirection::Forward;
	}
	if (current == &aut) { return aut; }
	return reduced;
}

/// Get targets of the epsilon transitions of @p state.
[[maybe_unused]] const SmallStateSet* epsilon_targets(const Nft& aut, const State state) {
	static_assert(nft::EPSILON == Limits::max_symbol, "epsilon is expected to sort last in a state post");
	const StatePost& state_post{aut.delta[state]};
	if (state_post.empty() || state_post.back().symbol != nft::EPSILON) { return nullptr; }
	return &state_post.back().targets;
}

/// Dedicated worklist algorithm equivalent to Nft::is_in_lang_by_levels() under JumpMode::RepeatSymbol (a jump
/// transition reads the same symbol on every level it spans). This is the production path for that jump mode:
/// Nft::is_in_lang_by_levels() delegates here for JumpMode::RepeatSymbol and uses the general post()-based algorithm
/// for the other jump modes. It has no reason to be called any other way, so it lives here as an internal helper
/// rather than a public API function: the dispatcher (Nft::is_in_lang_by_levels()) is what validates level_words
/// against aut.levels.num_of_levels, and the general post()-based path's edge-case handling (e.g. an empty delta)
/// likewise lives at that shared level rather than being duplicated here.
/// @warning Correct only under JumpMode::RepeatSymbol or JumpMode::NoJump, and only on an automaton without epsilon
/// cycles. This search keeps no visited set. It returns nullopt once it has expanded more configurations than can be
/// distinct; the caller must then use the general search, which deduplicates them.
std::optional<bool>
	is_in_lang_by_levels_repeat_symbol(const Nft& aut, const std::vector<Word>& level_words, const bool match_prefix) {
	// The exact configuration space has (num_of_states + 1) times one position past each word symbol configurations.
	// Once it is exceeded, repeated expansion is certain. Saturation only postpones the conservative fallback when the
	// space is too large to count anyway; it does not change the answer.
	uint64_t max_num_configurations{aut.num_of_states() + 1};
	for (const Word& level_word : level_words) {
		const uint64_t radix{level_word.size() + 1};
		if (max_num_configurations > std::numeric_limits<uint64_t>::max() / radix) {
			max_num_configurations = std::numeric_limits<uint64_t>::max();
			break;
		}
		max_num_configurations *= radix;
	}
	std::vector<Word::const_iterator> track_words_begins(aut.levels.num_of_levels);
	for (size_t track{0}; track < aut.levels.num_of_levels; ++track) {
		track_words_begins[track] = level_words[track].begin();
	}

	const std::vector track_words_ends{[&] {
		std::vector<Word::const_iterator> val(aut.levels.num_of_levels);
		for (size_t track{0}; track < aut.levels.num_of_levels; ++track) { val[track] = level_words[track].end(); }
		return val;
	}()};

	auto are_all_track_words_read = [&](const std::vector<Word::const_iterator>& word_begins) {
		for (Level i{0}; i < aut.levels.num_of_levels; ++i) {
			if (word_begins[i] != track_words_ends[i]) { return false; }
		}
		return true;
	};

	auto words_match = [&](const std::vector<Word::const_iterator>& word_its) {
		return match_prefix || are_all_track_words_read(word_its);
	};

	if (aut.final.intersects_with(aut.initial) && words_match(track_words_begins)) { return true; }

	using StateWordBeginsPair = std::pair<State, std::vector<Word::const_iterator>>;
	std::deque<StateWordBeginsPair> worklist{};
	for (const State state : aut.initial) { worklist.emplace_back(state, track_words_begins); }
	uint64_t num_expanded_configurations{0};
	while (!worklist.empty()) {
		if (num_expanded_configurations == max_num_configurations) { return std::nullopt; }
		++num_expanded_configurations;
		const auto [state, words_its]{std::move(worklist.front())};
		worklist.pop_front();
		const Level level = aut.levels[state];
		const StatePost& state_post{aut.delta[state]};
		const auto state_post_end{state_post.end()};
		const auto word_symbol_it{words_its[level]};

		// Try epsilon transitions without reading input words.
		// Allows moving between states even when no input symbols are left to read.
		// This works for both jumps and single-level transitions.
		// If all levels contain epsilon, we eventually achieve a simple change of state.
		auto symbol_post_it{state_post.find(nft::EPSILON)};
		if (symbol_post_it != state_post_end) {
			for (const State target : symbol_post_it->targets) {
				if (aut.levels[target] == 0 && aut.final.contains(target) && words_match(words_its)) { return true; }
				worklist.emplace_back(target, words_its);
			}
		}

		// No input words left to read at this level, and no epsilon transitions available.
		// Thus, cannot proceed further from this state.
		if (word_symbol_it == track_words_ends[level]) { continue; }

		auto handle_symbol_it{[&] {
			for (const State target : symbol_post_it->targets) {
				bool jump_failed{false};
				const Level level_target{aut.levels[target]};
				auto next_words_its{words_its};
				if (level == 0 && level_target == 0) {
					for (Level level_loop{level}; level_loop < aut.levels.num_of_levels; ++level_loop) {
						if (next_words_its[level_loop] == track_words_ends[level_loop] ||
							not symbols_match(symbol_post_it->symbol, *next_words_its[level_loop])) {
							jump_failed = true;
							break;
						}
						++next_words_its[level_loop];
					}
				} else {
					for (Level level_loop{level}; level_loop != level_target;
						 level_loop = aut.levels.next_level_after(level_loop)) {
						if (next_words_its[level_loop] == track_words_ends[level_loop] ||
							not symbols_match(symbol_post_it->symbol, *next_words_its[level_loop])) {
							jump_failed = true;
							break;
						}
						++next_words_its[level_loop];
					}
				}
				if (jump_failed) { continue; }
				if (aut.levels[target] == 0 && aut.final.contains(target) && words_match(next_words_its)) {
					return true;
				}
				worklist.emplace_back(target, next_words_its);
			}
			return false;
		}};

		// Try all normal symbol transitions when the current input symbol is DONT_CARE.
		// They allow proceeding without exactly matching the current input symbol, otherwise behaving like normal
		//  non-epsilon transitions.
		if (*word_symbol_it == DONT_CARE) {
			symbol_post_it = state_post.begin();
			for (; symbol_post_it != state_post_end; ++symbol_post_it) {
				if (symbol_post_it->symbol == nft::EPSILON) { continue; }
				if (handle_symbol_it()) { return true; }
			}
		}

		// Try DONT_CARE transitions.
		// They allow proceeding without matching the current input symbol, otherwise behaving like normal non-epsilon
		//  transitions.
		// Read the current input symbol on all levels involved in the transition (multiple if it is a jump).
		symbol_post_it = state_post.find(DONT_CARE);
		if (*word_symbol_it != nft::EPSILON && symbol_post_it != state_post_end && handle_symbol_it()) { return true; }

		// Try normal transitions with the current input symbol.
		// They allow proceeding only after matching the current input symbol.
		// Read the current input symbol on all levels involved in the transition (multiple if it is a jump).
		// Note: EPSILON symbols behave like normal symbols here, but do not match with DONT_CARE.
		symbol_post_it = state_post.find(*word_symbol_it);
		if (symbol_post_it != state_post_end && handle_symbol_it()) { return true; }
	}
	return false;
}

/// Fast path for @c Nft::read_word_by_levels(): whenever every transition it actually visits turns out to be a
/// single level step (never a jump longer than 1) and never epsilon-labeled, every state active at a given point of
/// the read has consumed exactly the same number of input symbols on every level. That collapses the search from
/// the general post()'s per-(state, per-level-position) worklist down to tracking one plain @c StateSet per step (
/// exactly like @c Nfa::read_word() ) with no position bookkeeping.
///
/// The assumption is verified lazily as the search visits states, not upfront over the whole automaton: an
/// epsilon-labeled transition out of a visited state, or a traversed transition landing more than one level away,
/// aborts the fast path by returning @c std::nullopt, and the caller falls back to the general post()-based
/// algorithm for a guaranteed-correct answer. This makes the fast path self-verifying -- it never trusts an
/// unchecked assumption about the automaton's structure that could otherwise silently produce a wrong result -- and
/// its cost stays proportional to what it actually visits (bounded by @c num_of_states() per step regardless, since
/// targets are merged into a set), not to the whole automaton or to the number of distinct paths through it.
/// @warning Correct only when it succeeds (returns a value). A @c std::nullopt result carries no information about
/// whether @p level_words is readable. The caller must fall back to the general algorithm to find out.
std::optional<StateSet> read_word_by_levels_single_step(const Nft& nft, const std::vector<Word>& level_words) {
	MATA_ASSERT(std::ranges::all_of(nft.initial, [&](const State s) { return nft.levels[s] == 0; }));
	const size_t num_of_levels{level_words.size()};
	std::vector<size_t> position(num_of_levels, 0);
	StateSet current{nft.initial.begin(), nft.initial.end()};
	std::vector<State> next{};
	std::vector<uint64_t> bitmap_words{};
	Level level{0};

	while (true) {
		if (level == 0) {
			bool all_consumed{true};
			for (size_t i{0}; i < num_of_levels; ++i) {
				if (position[i] != level_words[i].size()) {
					all_consumed = false;
					break;
				}
			}
			if (all_consumed) {
				// The general algorithm additionally epsilon-closes past a fully-consumed zero-level state (its
				// epsilon_closure_after default). This fast path has no epsilon-closure step of its own, so it must
				// abort here -- rather than return an answer that is silently missing what an epsilon-closure would
				// have added -- whenever a reached state could still take an epsilon transition.
				for (const State state : current) {
					const StatePost& state_post{nft.delta[state]};
					if (!state_post.empty() && state_post.back().symbol == nft::EPSILON) { return std::nullopt; }
				}
				return current;
			}
		}
		if (current.empty()) { return StateSet{}; }

		// A word exhausted on this level (while the overall read is not yet finished), or a literal EPSILON symbol
		// in the word, can never be matched by a real transition (EPSILON only matches an EPSILON-labeled
		// transition, per the symbols_match() rule used by the general post()) -- the fast path only applies once
		// no EPSILON-labeled transition exists (checked below), so both are dead ends for it.
		const bool level_has_symbol{position[level] < level_words[level].size()};
		const Symbol symbol{level_has_symbol ? level_words[level][position[level]] : nft::EPSILON};

		next.clear();
		for (const State state : current) {
			const StatePost& state_post{nft.delta[state]};
			// EPSILON sorts last in a StatePost (see epsilon_targets() above), so this is an O(1) check.
			if (!state_post.empty() && state_post.back().symbol == nft::EPSILON) { return std::nullopt; }
			if (symbol == nft::EPSILON) { continue; } // No transition can match; nothing to add.

			const auto state_post_end{state_post.end()};
			const auto add_targets{[&](const SymbolPost& symbol_post) -> bool {
				for (const State target : symbol_post.targets) {
					// 'next_level_after()' only reads 'Levels::num_of_levels'; the analyzer loses track of the
					//  'nft' reference captured by the lambda and reports its member access as a null dereference.
					// NOLINTNEXTLINE(clang-analyzer-core.NullDereference)
					if (nft.levels[target] != nft.levels.next_level_after(level)) { return false; }
					mata::internal::insert_frontier_target(next, target);
				}
				return true;
			}};
			if (symbol == DONT_CARE) {
				// DONT_CARE in the word matches every non-epsilon transition symbol.
				for (const SymbolPost& symbol_post : state_post) {
					if (!add_targets(symbol_post)) { return std::nullopt; }
				}
			} else {
				if (const auto it = state_post.find(symbol); it != state_post_end) {
					if (!add_targets(*it)) { return std::nullopt; }
				}
				if (const auto it = state_post.find(DONT_CARE); it != state_post_end) {
					if (!add_targets(*it)) { return std::nullopt; }
				}
			}
		}

		mata::internal::sort_and_deduplicate_frontier(next, bitmap_words);
		current = StateSet{utils::sorted_unique, std::move(next)};
		++position[level];
		level = nft.levels.next_level_after(level);
	}
}

/// Map state levels onto the reversed automaton. Reversing the direction of every transition also reverses the
///  order of the tapes: tape i becomes tape N-1-i, so a state on level l moves to level (N - l) mod N. States
///  without a level entry keep the default level.
Levels revert_levels(const Levels& forward_levels, const size_t num_of_states) {
	std::vector<Level> mapped(num_of_states, DEFAULT_LEVEL);
	const size_t num_of_levels{forward_levels.num_of_levels};
	if (num_of_levels == 0) { return Levels{num_of_levels, std::move(mapped)}; }
	for (State state{0}; state < forward_levels.size() && state < num_of_states; ++state) {
		mapped[state] = static_cast<Level>((num_of_levels - forward_levels[state]) % num_of_levels);
	}
	return Levels{num_of_levels, std::move(mapped)};
}
} // Anonymous namespace.

bool mata::nft::has_epsilon_cycle(const Nft& nft) {
	const size_t num_of_states{nft.num_of_states()};
	std::vector<State> epsilon_sources{};
	std::vector<size_t> num_of_epsilon_predecessors{};
	for (State source{0}; source < num_of_states; ++source) {
		const SmallStateSet* const targets{epsilon_targets(nft, source)};
		if (targets == nullptr) { continue; }
		if (num_of_epsilon_predecessors.empty()) { num_of_epsilon_predecessors.assign(num_of_states, 0); }
		epsilon_sources.push_back(source);
		for (const State target : *targets) { ++num_of_epsilon_predecessors[target]; }
	}
	if (epsilon_sources.empty()) {
		// No epsilon transitions, hence no epsilon cycle.
		return false;
	}

	// A cycle lies entirely within the states an epsilon transition starts from or leads to.
	// Peeling starts from those of them that have nothing to peel away first.
	size_t num_of_states_on_epsilon_transitions{0};
	for (State state{0}; state < num_of_states; ++state) {
		if (num_of_epsilon_predecessors[state] != 0) { ++num_of_states_on_epsilon_transitions; }
	}
	std::vector<State> peelable{};
	for (const State source : epsilon_sources) {
		if (num_of_epsilon_predecessors[source] == 0) {
			++num_of_states_on_epsilon_transitions;
			peelable.push_back(source);
		}
	}

	size_t num_of_peeled_states{0};
	while (!peelable.empty()) {
		const State state{peelable.back()};
		peelable.pop_back();
		++num_of_peeled_states;
		if (const SmallStateSet* const targets{epsilon_targets(nft, state)}; targets != nullptr) {
			for (const State target : *targets) {
				if (--num_of_epsilon_predecessors[target] == 0) { peelable.push_back(target); }
			}
		}
	}
	return num_of_peeled_states != num_of_states_on_epsilon_transitions;
}

Nft mata::nft::internal::remove_epsilon_consuming(Nft&& aut, Symbol epsilon) {
	const size_t num_of_states{aut.num_of_states()};
	if (aut.levels.num_of_levels == 1) {
		// Every epsilon edge is a complete run. Merge posts by SCC instead of materializing all reachable pairs.
		aut.delta.allocate(num_of_states);
		nfa::internal::remove_epsilon_preserving_states(aut.delta, aut.final, epsilon);
		return std::move(aut);
	}

	// How many transitions lead to each state. This used to be read off a reverted copy of the automaton, whose state
	// post holds one entry per incoming symbol: a state with several epsilon predecessors looked like it had a single
	// one, so its only outgoing epsilon transition was deleted from under the other predecessors.
	std::vector<size_t> in_degree(num_of_states, 0);
	for (const StatePost& post : aut.delta) {
		for (const SymbolPost& symbol_post : post) {
			for (const State target : symbol_post.targets) { ++in_degree[target]; }
		}
	}

	// These nodes represent epsilon runs from level 0 states to level 0 states. All intermediate states have only one
	// incoming and one outgoing transition, both epsilon. Runs share their prefix nodes, and node 0 terminates
	// reconstruction.
	struct EpsilonRun {
		size_t predecessor;
		State target;
		bool removed{false}; ///< Whether the transition into @c target has been removed.
	};
	std::vector<EpsilonRun> epsilon_runs{{0, 0}}; // Node 0 marks the end of epsilon-run reconstruction.
	std::vector<size_t> safe_epsilon_runs;

	// The level-0 states each safe run leads to, kept only for the states with a safe run; the indices retain
	//  constant-time state lookup.
	constexpr State no_index{std::numeric_limits<State>::max()};
	std::vector<SmallStateSet> eps_delta;
	std::vector<State> eps_delta_index(num_of_states, no_index);
	auto entry_for = [&](const State state) -> SmallStateSet& {
		State& index{eps_delta_index[state]};
		if (index == no_index) {
			MATA_ASSERT(eps_delta.size() < no_index);
			index = static_cast<State>(eps_delta.size());
			eps_delta.emplace_back();
		}
		return eps_delta[index];
	};

	std::vector<size_t> state_safe_epsilon_runs;
	std::vector<size_t> new_state_safe_epsilon_runs;
	for (State state = 0; state != num_of_states; ++state) {
		if (aut.levels[state] == DEFAULT_LEVEL) {
			epsilon_runs.push_back({0, state});
			state_safe_epsilon_runs.assign(1, epsilon_runs.size() - 1);
			for (Level cur_level = 0; cur_level < aut.levels.num_of_levels; ++cur_level) {
				new_state_safe_epsilon_runs.clear();
				for (const size_t safe_epsilon_run_index : state_safe_epsilon_runs) {
					const State state_s = epsilon_runs[safe_epsilon_run_index].target;
					const StatePost& post_s{aut.delta[state_s]};
					if (const auto eps_move_it_s{post_s.find(epsilon)}; eps_move_it_s != post_s.end()) {
						if (cur_level != DEFAULT_LEVEL && (aut.delta[state_s].size() != 1)) {
							// for levels > DEFAULT_LEVEL we do not want to have transitions that are not with empty
							// symbol
							continue;
						}
						if (cur_level != aut.levels.num_of_levels - 1 && eps_move_it_s->targets.size() > 1) {
							// if we are not at the last level (next level will be 0), we do not allow multiple epsilon
							// transitions from state_s, as one could be on the path of fully epsilon run, while the
							// other would not be, so we would mark something as safe epsilon run, which would not be
							// safe
							continue;
						}
						for (const State target : eps_move_it_s->targets) {
							if (cur_level == aut.levels.num_of_levels - 1) {
								// we are at the last level, next level will be 0
								MATA_ASSERT(aut.levels[target] == DEFAULT_LEVEL);
								epsilon_runs.push_back({safe_epsilon_run_index, target});
								// we finish with generating this safe epsilon run and push it to safe_epsilon_runs
								// directly
								safe_epsilon_runs.push_back(epsilon_runs.size() - 1);
								entry_for(state).insert(target);
							} else if (aut.levels[target] == cur_level + 1 && in_degree[target] == 1) {
								// A jump is not a link of a safe all-levels epsilon run.
								epsilon_runs.push_back({safe_epsilon_run_index, target});
								// this safe epsilon run is not finished yet, we save new_state_safe_epsilon_runs to
								// return to it
								new_state_safe_epsilon_runs.push_back(epsilon_runs.size() - 1);
							}
						}
					}
				}
				if (new_state_safe_epsilon_runs.empty()) { break; }
				std::swap(state_safe_epsilon_runs, new_state_safe_epsilon_runs);
			}
		}
	}

	// Construct the automaton without epsilon transitions.
	Nft result{std::move(aut)};
	result.delta.allocate(num_of_states); // just to be safe

	// Remove the transitions of the safe runs. Runs share their prefixes, which are removed once. A run starts at a
	//  node whose predecessor is node 0, and holds no transition.
	for (const size_t safe_epsilon_run_index : safe_epsilon_runs) {
		for (size_t node_index = safe_epsilon_run_index; epsilon_runs[node_index].predecessor != 0;) {
			EpsilonRun& node{epsilon_runs[node_index]};
			if (node.removed) { break; }
			node.removed = true;
			node_index = node.predecessor;
			result.delta.remove(epsilon_runs[node_index].target, epsilon, node.target);
		}
	}

	// Every state with a safe run takes the transitions of the states its runs reach, which may be reached in turn.
	std::vector<const SmallStateSet*> successors;
	if (!eps_delta.empty()) {
		successors.resize(num_of_states, nullptr);
		for (State state{0}; state < num_of_states; ++state) {
			if (eps_delta_index[state] != no_index) { successors[state] = &eps_delta[eps_delta_index[state]]; }
		}
	}
	nfa::internal::write_epsilon_closures(result.delta, result.delta, result.final, successors, std::nullopt);
	return result;
}

Nft mata::nft::remove_epsilon(const Nft& aut, Symbol epsilon) {
	return internal::remove_epsilon_consuming(Nft{aut}, epsilon);
}

Nft mata::nft::project_out(const Nft& nft, const utils::OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	MATA_ASSERT(!levels_to_project.empty());
	MATA_ASSERT(*std::ranges::max_element(levels_to_project) < nft.levels.num_of_levels);

	BoolVector is_level_projected(nft.levels.num_of_levels, false);
	for (const Level level : levels_to_project) { is_level_projected[level] = true; }

	// Checks if a given state is being projected out based on the levels_to_project vector.
	auto is_projected_out = [&](const State state) -> bool { return is_level_projected[nft.levels[state]] != 0; };

	// The first unprojected level at or after each level answers range queries in constant time.
	std::vector<Level> next_unprojected(nft.levels.num_of_levels + 1, static_cast<Level>(nft.levels.num_of_levels));
	for (Level level{static_cast<Level>(nft.levels.num_of_levels)}; level != 0;) {
		--level;
		next_unprojected[level] = is_level_projected[level] ? next_unprojected[level + 1] : level;
	}

	// Checks if each level between given states is being projected out.
	auto is_projected_along_path = [&](const State src, const State tgt) {
		const Level stop_lvl = (nft.levels[tgt] == 0) ? static_cast<Level>(nft.levels.num_of_levels) : nft.levels[tgt];
		return next_unprojected[nft.levels[src]] >= stop_lvl;
	};

	// Determines the transition length between two states based on their levels.
	auto get_trans_len = [&](const State src, const State tgt) {
		return (nft.levels[src] == 0) ? (nft.levels.num_of_levels - nft.levels[src])
									  : (nft.levels[tgt] - nft.levels[src]);
	};

	if (nft.levels.num_of_levels == levels_to_project.size()) {
		throw std::invalid_argument("Cannot project out all levels of the NFT.");
		// TODO: Returning an empty NFT with 0 levels as a boolean automaton, equivalent to a bool flag?
		//  - no accepted words = empty set = false
		//  - { epsilon } = true
		// if (nft.is_lang_empty()) { return Nft{ Nft::with_levels(0)}; }
		// return Nft(1, {0}, {0}, Levels{ 0 }, nullptr);
	}

	// Only states that are useful in the input can survive projection and the final trim. The construction below
	//  visits only states reachable from the initial ones, so of usefulness it needs only to reach a final state.
	const BoolVector original_useful_states{mata::internal::backward_reachable(
		mata::internal::build_predecessor_index(nft.delta, nft.num_of_states()), nft.final
	)};
	const auto is_original_useful = [&](const State state) {
		return state < original_useful_states.size() && original_useful_states[state];
	};

	// Calculates the smallest level 0 < k < levels.num_of_levels that starts a consecutive ascending sequence
	//  of levels k, k+1, k+2, ..., levels.num_of_levels-1 in the ordered-vector levels_to_project.
	// If there is no such sequence, then k == levels.num_of_levels.
	size_t seq_start_idx = nft.levels.num_of_levels;
	const std::vector<Level>& levels_to_proj_v = levels_to_project.to_vector();
	for (auto levels_to_proj_v_revit = levels_to_proj_v.rbegin();
		 levels_to_proj_v_revit != levels_to_proj_v.rend() && *levels_to_proj_v_revit == seq_start_idx - 1;
		 ++levels_to_proj_v_revit, --seq_start_idx) {}

	// Only states whose level is part of the sequence (will have level 0) can additionally be marked as final.
	auto can_be_final = [&](const State s) { return seq_start_idx <= nft.levels[s]; };

	// Builds a vector of size levels.num_of_levels. Each index k contains a new level for level k.
	// Sets levels to 0 starting from seq_start_idx.
	// Example:
	// old levels    0 1 2 3 4 5 6
	// project out     x   x   x x
	// new levels    0 0 1 2 2 0 0
	std::vector<Level> new_levels(nft.levels.num_of_levels, 0);
	Level lvl_sub{0};
	for (Level lvl_old{0}; lvl_old < seq_start_idx; lvl_old++) {
		new_levels[lvl_old] = lvl_old - lvl_sub;
		if (levels_to_project.contains(lvl_old)) { lvl_sub++; }
	}

	// A projected state's closure follows projected transitions through states that can reach a final state.
	// Each reachable source is planned once, so reuse the storage after consuming its closure.
	const size_t num_of_states_in_delta{nft.delta.num_of_states()};
	constexpr size_t NO_INDEX{std::numeric_limits<size_t>::max()};
	std::vector<State> closure_states{};
	std::vector<size_t> visited_in(num_of_states_in_delta, 0);
	std::vector<State> closure_stack{};
	size_t closure_mark{0};
	auto get_projected_closure = [&](const State source) -> std::span<const State> {
		closure_states.clear();
		const size_t mark{++closure_mark};
		visited_in[source] = mark;
		closure_states.push_back(source);
		closure_stack.push_back(source);
		while (!closure_stack.empty()) {
			const State state{closure_stack.back()};
			closure_stack.pop_back();
			if (!is_projected_out(state)) { continue; }
			for (const SymbolPost& move : nft.delta[state]) {
				for (const State target : move.targets) {
					if (visited_in[target] != mark && is_original_useful(target) &&
						is_projected_along_path(state, target)) {
						visited_in[target] = mark;
						closure_states.push_back(target);
						closure_stack.push_back(target);
					}
				}
			}
		}
		return closure_states;
	};

	// Plan and build only the states reachable in the output. Their moves are collected, sorted and deduplicated
	//  before construction, so that it visits exactly these states in ascending old-state order.
	const size_t num_of_old_states{nft.num_of_states()};
	std::vector<State> copied_from(num_of_old_states, Limits::max_state);
	// A projected state merged into the one retained state of its closure, which has the same moves and finality.
	std::vector<State> merged_into(num_of_old_states, Limits::max_state);
	bool any_merged{false};
	// Once a state is merged: how many states are merged into each state, and the states reached only by merges.
	std::vector<size_t> num_of_merged_into{};
	BoolVector reached_only_by_merges{};
	std::vector<size_t> moves_begin(num_of_old_states, NO_INDEX);
	std::vector<size_t> moves_end(num_of_old_states, NO_INDEX);
	std::vector<std::pair<Symbol, State>> stored_moves{};
	BoolVector source_final(num_of_old_states, false);
	BoolVector reachable(num_of_old_states, false);
	std::vector<State> worklist{};
	auto mark_reachable = [&](const State state) {
		if (state < num_of_old_states && is_original_useful(state)) {
			if (!reachable[state]) {
				reachable[state] = true;
				worklist.push_back(state);
			} else if (any_merged) {
				reached_only_by_merges[state] = false;
			}
		}
	};
	for (const State initial_state : nft.initial) { mark_reachable(initial_state); }

	const bool projected_moves_are_discarded{seq_start_idx == 1};
	// Sorts and deduplicates the moves planned for src_state from moves_start on, and marks their targets reachable.
	auto finish_planned_moves = [&](const State src_state, const size_t moves_start) {
		const auto moves_start_it{stored_moves.begin() + static_cast<std::ptrdiff_t>(moves_start)};
		std::ranges::sort(moves_start_it, stored_moves.end());
		const auto [duplicates_begin, duplicates_end]{std::ranges::unique(moves_start_it, stored_moves.end())};
		stored_moves.erase(duplicates_begin, duplicates_end);
		moves_begin[src_state] = moves_start;
		moves_end[src_state] = stored_moves.size();
		for (size_t move_idx{moves_start}; move_idx < stored_moves.size(); ++move_idx) {
			mark_reachable(stored_moves[move_idx].second);
		}
	};
	// Projecting the input of a two-level NFT: q -a-> r -b-> p becomes q -b-> p. Gather these arcs directly instead
	//  of computing the closure of q and then visiting r separately. Gathers nothing and returns false on a jump.
	bool direct_two_level_range{nft.levels.num_of_levels == 2 && is_level_projected[0]};
	auto gather_two_level_range_moves = [&](const State src_state) -> bool {
		const size_t moves_start{stored_moves.size()};
		const size_t mark{++closure_mark};
		for (const SymbolPost& first_move : nft.delta[src_state]) {
			for (const State middle : first_move.targets) {
				if (visited_in[middle] == mark || !is_original_useful(middle)) { continue; }
				visited_in[middle] = mark;
				if (nft.levels[middle] != 1) {
					stored_moves.resize(moves_start);
					return false;
				}
				for (const SymbolPost& second_move : nft.delta[middle]) {
					for (const State target : second_move.targets) {
						if (nft.levels[target] != 0) {
							stored_moves.resize(moves_start);
							return false;
						}
						stored_moves.emplace_back(second_move.symbol, target);
					}
				}
			}
		}
		return true;
	};
	for (size_t worklist_idx{0}; worklist_idx < worklist.size(); ++worklist_idx) {
		const State src_state{worklist[worklist_idx]};
		source_final[src_state] = nft.final[src_state];

		if (src_state >= num_of_states_in_delta) {
			moves_begin[src_state] = stored_moves.size();
			moves_end[src_state] = stored_moves.size();
			continue;
		}

		if (direct_two_level_range && is_projected_out(src_state)) {
			const size_t moves_start{stored_moves.size()};
			if (gather_two_level_range_moves(src_state)) {
				finish_planned_moves(src_state, moves_start);
				continue;
			}
			// The first jump switches this and the remaining sources back to the general closure.
			direct_two_level_range = false;
		}

		const Level src_level{nft.levels[src_state]};
		if (!is_projected_out(src_state) && std::ranges::none_of(nft.delta[src_state], [&](const SymbolPost& move) {
				return std::ranges::any_of(move.targets, [&](const State target) {
					return nft.levels[target] != 0 && nft.levels[target] <= src_level;
				});
			})) {
			// Its closure is itself, and a state that is not projected keeps every move to a later level or level 0.
			copied_from[src_state] = src_state;
			for (const SymbolPost& move : nft.delta[src_state]) {
				for (const State target : move.targets) { mark_reachable(target); }
			}
			continue;
		}

		const std::span<const State> closure_of_src{
			is_projected_out(src_state) ? get_projected_closure(src_state) : std::span<const State>{&src_state, 1}
		};
		if (projected_moves_are_discarded && is_projected_out(src_state)) {
			// Projected states contribute no moves when every nonzero level is projected.
			State retained_state{};
			size_t retained_states{};
			for (const State cls_state : closure_of_src) {
				if (!is_projected_out(cls_state)) {
					retained_state = cls_state;
					if (++retained_states > 1) { break; }
				}
			}
			if (retained_states == 1) {
				for (const State cls_state : closure_of_src) {
					if (nft.final[cls_state] && can_be_final(src_state)) { source_final[src_state] = true; }
				}
				// It has the retained state's moves and, unless a state off level 0 is final, its finality, and
				//  both are on level 0 in the output, so it accepts what the retained state accepts. Merging it
				//  instead of copying the post keeps the output linear: a state with n moves to projected states
				//  that all lead back to it would get n copies of its n moves. A copy of an empty post costs
				//  nothing, unlike the replanning of the posts naming a merged state.
				if (source_final[src_state] == nft.final[retained_state] && !nft.delta[retained_state].empty()) {
					if (!any_merged) {
						any_merged = true;
						num_of_merged_into.assign(num_of_old_states, 0);
						reached_only_by_merges = BoolVector(num_of_old_states, false);
					}
					merged_into[src_state] = retained_state;
					++num_of_merged_into[retained_state];
					if (!reachable[retained_state]) {
						reachable[retained_state] = true;
						reached_only_by_merges[retained_state] = true;
						worklist.push_back(retained_state);
					}
					continue;
				}
				// Its post is sorted and deduplicated, so rebuilding it is unnecessary.
				copied_from[src_state] = retained_state;
				for (const SymbolPost& move : nft.delta[retained_state]) {
					for (const State target : move.targets) { mark_reachable(target); }
				}
				continue;
			}
		}

		const size_t moves_start{stored_moves.size()};
		for (const State cls_state : closure_of_src) { // For every state in its epsilon closure.
			const bool cls_projected{is_projected_out(cls_state)};
			if (nft.final[cls_state] && can_be_final(src_state)) { source_final[src_state] = true; }
			for (const SymbolPost& move : nft.delta[cls_state]) {
				for (const State tgt_state : move.targets) {
					const bool is_loop_on_target = cls_state == tgt_state;
					if (is_projected_along_path(cls_state, tgt_state)) { continue; }
					if (cls_projected && get_trans_len(cls_state, tgt_state) == 1 && !is_loop_on_target) { continue; }

					if (cls_projected) {
						// If there are remaining levels between cls_state and tgt_state
						// on a transition with a length greater than 1, then these levels must be preserved.
						// EPSILON reads EPSILON on every level in both jump modes.
						stored_moves.emplace_back(
							jump_mode != JumpMode::AppendDontCares || move.symbol == EPSILON ? move.symbol : DONT_CARE,
							tgt_state
						);
					} else {
						stored_moves.emplace_back(move.symbol, tgt_state);
					}
				}
			}
		}
		finish_planned_moves(src_state, moves_start);
	}

	if (any_merged) {
		// A state merged into a state that nothing else reaches or merges into is a copy of it, as before: merging
		//  it would save no state and no move, and only cost the replanning below.
		any_merged = false;
		for (State state{0}; state < num_of_old_states; ++state) {
			const State retained_state{merged_into[state]};
			if (retained_state == Limits::max_state) { continue; }
			if (num_of_merged_into[retained_state] == 1 && reached_only_by_merges[retained_state]) {
				merged_into[state] = Limits::max_state;
				copied_from[state] = retained_state;
				reachable[retained_state] = false;
			} else {
				any_merged = true;
			}
		}
	}

	if (any_merged) {
		// Plan every post anew that names a merged state, with the state it is merged into instead, so that the
		//  construction below meets no merged state. A merged state itself is not built.
		auto is_merged = [&](const State state) { return merged_into[state] != Limits::max_state; };
		// Replaces the merged targets of planned moves, grouped by symbol with sorted targets, and restores the order
		//  of the groups it changed. Returns the end of the moves without the repeated ones.
		auto replan = [&](const auto first, const auto last) {
			for (auto group{first}; group != last;) {
				auto group_end{group};
				bool replaced{false};
				for (; group_end != last && group_end->first == group->first; ++group_end) {
					if (is_merged(group_end->second)) {
						group_end->second = merged_into[group_end->second];
						replaced = true;
					}
				}
				if (replaced) { std::ranges::sort(group, group_end); }
				group = group_end;
			}
			return std::ranges::unique(first, last).begin();
		};
		for (State src_state{0}; src_state < num_of_old_states; ++src_state) {
			if (!reachable[src_state] || is_merged(src_state)) { continue; }
			if (copied_from[src_state] != Limits::max_state) {
				const StatePost& copied_post{nft.delta[copied_from[src_state]]};
				if (std::ranges::none_of(copied_post, [&](const SymbolPost& move) {
						return std::ranges::any_of(move.targets, is_merged);
					})) {
					continue;
				}
				moves_begin[src_state] = stored_moves.size();
				for (const SymbolPost& move : copied_post) {
					for (const State target : move.targets) { stored_moves.emplace_back(move.symbol, target); }
				}
				moves_end[src_state] = stored_moves.size();
				copied_from[src_state] = Limits::max_state;
			}
			const auto first{stored_moves.begin() + static_cast<std::ptrdiff_t>(moves_begin[src_state])};
			const auto last{stored_moves.begin() + static_cast<std::ptrdiff_t>(moves_end[src_state])};
			moves_end[src_state] = moves_begin[src_state] + static_cast<size_t>(replan(first, last) - first);
		}
		for (State state{0}; state < num_of_old_states; ++state) {
			if (is_merged(state)) { reachable[state] = false; }
		}
	}

	// Number the output states densely in ascending old-state order, which keeps every post and target list sorted.
	std::vector<State> old_to_new(num_of_old_states, Limits::max_state);
	size_t num_of_new_states{0};
	for (State state{0}; state < num_of_old_states; ++state) {
		if (reachable[state]) { old_to_new[state] = static_cast<State>(num_of_new_states++); }
	}

	Levels result_levels{nft.levels.num_of_levels, num_of_new_states};
	SparseSet<State> result_initial{};
	SparseSet<State> result_final{};
	for (State state{0}; state < num_of_old_states; ++state) {
		if (!reachable[state]) {
			// A merged initial state makes the state it is merged into initial.
			if (any_merged && merged_into[state] != Limits::max_state && nft.initial.contains(state)) {
				result_initial.insert(old_to_new[merged_into[state]]);
			}
			continue;
		}
		const State new_state{old_to_new[state]};
		result_levels[new_state] = new_levels[nft.levels[state]];
		if (nft.initial.contains(state)) { result_initial.insert(new_state); }
		if (source_final[state]) { result_final.insert(new_state); }
	}

	DeltaBuilder delta_builder{num_of_new_states};
	for (State src_state{0}; src_state < num_of_old_states; ++src_state) {
		if (!reachable[src_state]) { continue; }
		delta_builder.begin_state(old_to_new[src_state]);
		if (copied_from[src_state] != Limits::max_state) {
			const State copied_state{copied_from[src_state]};
			for (const SymbolPost& move : nft.delta[copied_state]) {
				delta_builder.begin_key(move.symbol);
				for (const State target : move.targets) {
					const State new_target{old_to_new[target]};
					if (new_target != Limits::max_state) { delta_builder.push_sorted_target(new_target); }
				}
				delta_builder.finish_key();
			}
		} else {
			const size_t moves_stop{moves_end[src_state]};
			for (size_t move_idx{moves_begin[src_state]}; move_idx < moves_stop;) {
				const Symbol symbol{stored_moves[move_idx].first};
				delta_builder.begin_key(symbol);
				while (move_idx < moves_stop && stored_moves[move_idx].first == symbol) {
					const State new_target{old_to_new[stored_moves[move_idx].second]};
					if (new_target != Limits::max_state) { delta_builder.push_sorted_target(new_target); }
					++move_idx;
				}
				delta_builder.finish_key();
			}
		}
		delta_builder.finish_state();
	}

	Nft result{Nft::with_levels(
		std::move(result_levels), delta_builder.finish(), std::move(result_initial), std::move(result_final),
		nft.alphabets
	)};
	// The construction keeps only the states that are reachable in the output and useful in the input, which are
	//  useful in the output too: a path of the input to a final state is kept in the output, through the retained
	//  states that the projected ones are merged into or copied from.
	MATA_ASSERT(
		std::ranges::all_of(result.get_useful_states(), [](const auto useful) { return useful != 0; }),
		"project_out(): every state of the result must be useful"
	);

	result.levels.num_of_levels = static_cast<Level>(result.levels.num_of_levels - levels_to_project.size());

	// Repare per-level alphabets: drop the entries of the projected-out levels, keeping the rest indexed by their
	//  new level numbers. In Global mode result.alphabets (== nft.alphabets) is already correct as-is.
	if (nft.alphabets != nullptr && nft.alphabets->mode() == AlphabetLevels::Mode::MultiLevel) {
		auto new_alphabets = std::make_shared<AlphabetLevels>(*nft.alphabets);
		for (const auto level : std::views::reverse(levels_to_proj_v)) {
			new_alphabets->erase(new_alphabets->begin() + level);
		}
		result.alphabets = std::move(new_alphabets);
	}

	return result;
}

Nft mata::nft::project_out(const Nft& nft, const Level level_to_project, const JumpMode jump_mode) {
	return project_out(nft, utils::OrdVector{level_to_project}, jump_mode);
}

Nft mata::nft::project_to(const Nft& nft, const OrdVector<Level>& levels_to_project, const JumpMode jump_mode) {
	OrdVector<Level> all_levels{OrdVector<Level>::with_reserved(nft.levels.num_of_levels)};
	for (Level level{0}; level < nft.levels.num_of_levels; ++level) { all_levels.push_back(level); }
	OrdVector<Level> levels_to_project_out{OrdVector<Level>::with_reserved(nft.levels.num_of_levels)};
	std::ranges::set_difference(all_levels, levels_to_project, std::back_inserter(levels_to_project_out));
	// Keeping every level projects nothing out, which project_out() does not accept.
	if (levels_to_project_out.empty()) { return nft; }
	return project_out(nft, levels_to_project_out, jump_mode);
}

Nft mata::nft::project_to(const Nft& nft, const Level level_to_project, const JumpMode jump_mode) {
	return project_to(nft, OrdVector<Level>{level_to_project}, jump_mode);
}

Nft mata::nft::insert_levels(
	const Nft& nft,
	const BoolVector& new_levels_mask,
	const std::vector<std::shared_ptr<Alphabet>>& new_level_alphabets,
	const JumpMode jump_mode
) {
	MATA_ASSERT(0 < nft.levels.num_of_levels);
	MATA_ASSERT(nft.levels.num_of_levels <= new_levels_mask.size());
	MATA_ASSERT(std::cmp_equal(std::ranges::count(new_levels_mask, false), nft.levels.num_of_levels));

	if (const auto num_of_new_levels = static_cast<size_t>(std::ranges::count(new_levels_mask, true));
		!new_level_alphabets.empty() && new_level_alphabets.size() != num_of_new_levels) {
		throw std::invalid_argument(
			"insert_levels(): new_level_alphabets must either be empty or have exactly one alphabet per "
			"newly-inserted level (expected " +
			std::to_string(num_of_new_levels) + ", got " + std::to_string(new_level_alphabets.size()) + ")"
		);
	}

	if (nft.levels.num_of_levels == new_levels_mask.size()) { return {nft}; }

	// Construct a vector of size equal to levels.num_of_levels. Each index k in this vector represents a new level for
	// the original level k. Note: The 0th index always remains zero. Here are a couple of examples to illustrate this:
	// Example 1:
	//   Input (levels)      : 0 1 2
	//   Mask                : 0 0 1 1 0 1
	//   Output (new levels) : 0 1 4
	// Example 2:
	//   Input (levels)      : 0 1 2
	//   Mask                : 1 1 0 1 1 0 0
	//   Output (new levels) : 0 3 6
	std::vector<Level> updated_levels(nft.levels.num_of_levels, 0);
	Level old_lvl = 0;
	Level new_lvl = 0;
	auto mask_it = std::ranges::find(new_levels_mask, false);
	if (new_levels_mask[0]) {
		old_lvl = 1;
		new_lvl = static_cast<Level>(std::distance(new_levels_mask.begin(), mask_it) + 1);
		++mask_it;
	}
	for (; mask_it != new_levels_mask.end(); ++mask_it, ++new_lvl) {
		if (!*mask_it) { updated_levels[old_lvl++] = new_lvl; }
	}
	// Repare state levels
	std::vector<Level> new_state_levels(nft.levels.size());
	for (State s{0}; s < nft.levels.size(); s++) { new_state_levels[s] = updated_levels[nft.levels[s]]; }

	// Construct vector of next inner levels for usable inner states.
	// This allows us to create only the important inner states, rather than all of them.
	// Example:
	//  Input (new_levels_mask):               0 1 1 0 1 0 1 1  0  1  1  1
	//  Output (JumpMode::RepeatSymbol):       1 3 3 4 5 6 8 8  9 12 12 12
	//  Output (JumpMode::NoJump):             1 3 3 4 5 6 8 8  9 12 12 12
	//  Output (JumpMode::AppendDontCares):    3 3 3 5 5 8 8 8 12 12 12 12
	const size_t mask_size = new_levels_mask.size();
	std::vector<Level> next_inner_levels(mask_size);
	auto next_level = static_cast<Level>(mask_size);
	size_t i = mask_size - 1;
	for (auto it = new_levels_mask.rbegin(); it != new_levels_mask.rend(); ++it, --i) {
		next_inner_levels[i] = next_level;
		if (!*it) {
			if (jump_mode != JumpMode::AppendDontCares) { next_inner_levels[i] = static_cast<Level>(i + 1); }
			next_level = static_cast<Level>(i);
		}
	}

	// Construct an empty automaton with updated levels.
	Nft result(
		Nft::with_levels(
			Levels{new_levels_mask.size(), new_state_levels}, nft.num_of_states(), nft.initial, nft.final, nft.alphabets
		)
	);

	// Repare per-level alphabets: insert a slot for each newly-inserted level (filled from new_level_alphabets, or
	//  null if none were given), keeping existing entries at their shifted indices (matching updated_levels above).
	//  In Global mode result.alphabets (== nft.alphabets) is already correct as-is.
	if (nft.alphabets != nullptr && nft.alphabets->mode() == AlphabetLevels::Mode::MultiLevel) {
		auto new_alphabets = std::make_shared<AlphabetLevels>(*nft.alphabets);
		size_t next_new_level_alphabet{0};
		for (size_t i{0}; i < new_levels_mask.size(); i++) {
			if (new_levels_mask[i]) {
				std::shared_ptr<Alphabet> alphabet_for_new_level{
					new_level_alphabets.empty() ? nullptr : new_level_alphabets[next_new_level_alphabet++]
				};
				new_alphabets->insert(
					new_alphabets->begin() + static_cast<std::ptrdiff_t>(i), std::move(alphabet_for_new_level)
				);
			}
		}
		result.alphabets = std::move(new_alphabets);
	}

	// The transitions below are produced in an arbitrary order and for states that are created on the way, so they
	//  are gathered and imported in one batch instead of being inserted one by one.
	std::vector<nfa::Transition> new_transitions;
	new_transitions.reserve(nft.delta.num_of_transitions());
	// Function to create a transition between source and target states.
	// The transition symbol is determined based on the parameters:
	// it could be a specific symb, DONT_CARE, or a default symbol.
	auto create_transition = [&](const State src, const Symbol symb, const State tgt, const bool is_inserted_level,
								 const bool is_old_level_processed) {
		// Inserted alignment positions keep DONT_CARE for waiting rounds. On a jump's own levels, EPSILON
		//  reads EPSILON in both modes.
		if (symb == EPSILON
				? !is_inserted_level
				: (!is_inserted_level && (jump_mode != JumpMode::AppendDontCares || !is_old_level_processed))) {
			new_transitions.emplace_back(src, symb, tgt);
		} else {
			new_transitions.emplace_back(src, DONT_CARE, tgt);
		}
	};

	std::vector<std::vector<State>> state_level_matrix(nft.num_of_states(), std::vector<State>());
	// Creates an inner state for a given source state and inner level.
	// If the inner state already exists, then it is reused.
	auto get_inner_state = [&](const State src, const Level inner_level, const bool is_inserted_level,
							   const bool is_old_level_processed) {
		if (!is_old_level_processed && is_inserted_level) {
			const size_t inner_state_idx = inner_level - result.levels[src] - 1;

			if (state_level_matrix[src].size() <= inner_state_idx) {
				state_level_matrix[src].resize((inner_state_idx + 1) * 2, Limits::max_state);
			}

			if (state_level_matrix[src][inner_state_idx] != Limits::max_state) {
				return state_level_matrix[src][inner_state_idx];
			}

			const State inner_state = result.add_state_with_level(inner_level);
			state_level_matrix[src][inner_state_idx] = inner_state;
			return inner_state;
		}
		return result.add_state_with_level(inner_level);
	};

	// Construct delta with inserted levels and auxiliary states.
	for (const auto& trans : nft.delta.transitions()) {
		State src = trans.source;
		Level src_lvl = result.levels[trans.source];
		const auto stop_level = static_cast<Level>(
			(result.levels[trans.target] == 0) ? (new_levels_mask.size() - 1) : (result.levels[trans.target] - 1)
		);

		// Construct the first n-1 parts of the original transition.
		bool is_old_level_processed = false;
		const bool split_epsilon{jump_mode == JumpMode::AppendDontCares && trans.symbol == EPSILON};
		while (src_lvl < stop_level) {
			// An EPSILON jump cannot stand for an old level's EPSILON followed by inserted DONT_CARE padding.
			const Level next{
				split_epsilon && !new_levels_mask[src_lvl] ? static_cast<Level>(src_lvl + 1)
														   : next_inner_levels[src_lvl]
			};
			if (next > stop_level) { break; }
			const State inner = get_inner_state(trans.source, next, new_levels_mask[src_lvl], is_old_level_processed);
			create_transition(src, trans.symbol, inner, new_levels_mask[src_lvl], is_old_level_processed);
			if (!new_levels_mask[src_lvl]) { is_old_level_processed = true; }
			src = inner;
			src_lvl = next;
		}
		// Construct the n-th part of the transition.
		create_transition(src, trans.symbol, trans.target, new_levels_mask[src_lvl], is_old_level_processed);
	}

	result.delta.add(std::move(new_transitions));

	return result;
}

Nft mata::nft::insert_level(
	const Nft& nft, const Level new_level, std::shared_ptr<Alphabet> new_level_alphabet, const JumpMode jump_mode
) {
	// TODO(nft): Optimize the insertion of just one level by using move.
	BoolVector new_levels_mask(nft.levels.num_of_levels + 1, false);
	if (new_level < new_levels_mask.size()) {
		new_levels_mask[new_level] = true;
		return insert_levels(nft, new_levels_mask, {std::move(new_level_alphabet)}, jump_mode);
	}
	// new_level is beyond the current number of levels: pad with levels up to new_level, all of which are new.
	// Only the last of them (new_level itself) gets new_level_alphabet; the padding levels are left without one.
	new_levels_mask[nft.levels.num_of_levels] = true;
	new_levels_mask.resize(new_level + 1, true);
	std::vector<std::shared_ptr<Alphabet>> new_level_alphabets(
		static_cast<size_t>(std::ranges::count(new_levels_mask, true))
	);
	new_level_alphabets.back() = std::move(new_level_alphabet);
	return insert_levels(nft, new_levels_mask, new_level_alphabets, jump_mode);
}

Nft nft::revert(const Nft& aut) {
	// The counting sort of Delta::reverted needs no symbol-indexed arrays and no per-transition insertion.
	const size_t num_of_states{aut.num_of_states()};
	Nft result{};
	result.delta = aut.delta.reverted(num_of_states);
	result.initial = aut.final;
	result.final = aut.initial;
	result.levels = revert_levels(aut.levels, num_of_states);
	return result;
}

Nft mata::nft::fragile_revert(const Nft& aut) { return revert(aut); }

Nft mata::nft::simple_revert(const Nft& aut) { return revert(aut); }

Nft mata::nft::somewhat_simple_revert(const Nft& aut) { return revert(aut); }

namespace {
/// Key of an auxiliary @c JumpMode::AppendDontCares state: the mapped endpoints of the jump and its level.
struct InvertedAuxKey {
	State source;
	State target;
	Level level;
	bool operator==(const InvertedAuxKey& other) const = default;
};

struct InvertedAuxKeyHash {
	size_t operator()(const InvertedAuxKey& key) const {
		return hash_combine(hash_combine(hash_combine(utils::HASH_SEED, key.source), key.target), key.level);
	}
};

/// @c invert_levels() of a layered NFT of two levels with jumps read by symbol (not @c JumpMode::AppendDontCares),
///  in which a segment is a head, at most one inner state and a tail. It builds the result of the general
///  construction, state for state: an inverted inner state per (head, inner state, tail) context, numbered in the
///  order (head, tail, inner state), with the posts built in order instead of sorting every transition.
Nft invert_two_levels(const Nft& aut) {
	const size_t num_of_states{aut.num_of_states()};
	std::vector<State> zero_renaming(num_of_states, Limits::max_state);
	size_t num_of_zero_states{0};
	for (State s{0}; s < num_of_states; ++s) {
		if (aut.levels[s] == 0) { zero_renaming[s] = static_cast<State>(num_of_zero_states++); }
	}
	SparseSet<State> new_initial;
	for (const State s : aut.initial) { new_initial.insert(zero_renaming[s]); }
	SparseSet<State> new_final;
	for (const State s : aut.final) { new_final.insert(zero_renaming[s]); }

	// The moves (tail, symbol) of every inner state s, sorted, in tail_moves[tail_moves_begin[s] ..
	//  tail_moves_begin[s + 1]).
	std::vector<std::pair<State, Symbol>> tail_moves;
	tail_moves.reserve(aut.delta.num_of_transitions());
	std::vector<size_t> tail_moves_begin(num_of_states + 1, 0);
	for (State s{0}; s < num_of_states; ++s) {
		tail_moves_begin[s] = tail_moves.size();
		if (aut.levels[s] == 0) { continue; }
		for (const SymbolPost& symbol_post : aut.delta[s]) {
			for (const State target : symbol_post.targets) { tail_moves.emplace_back(target, symbol_post.symbol); }
		}
		const auto own_moves{std::ranges::subrange(
			tail_moves.begin() + static_cast<std::ptrdiff_t>(tail_moves_begin[s]), tail_moves.end()
		)};
		if (own_moves.size() > 1) { std::ranges::sort(own_moves); }
	}
	tail_moves_begin[num_of_states] = tail_moves.size();

	/// An inverted inner state: the symbols of its moves, head_symbols[symbols_begin .. symbols_end), all to tail.
	struct Context {
		size_t symbols_begin;
		size_t symbols_end;
		State tail;
	};
	std::vector<Context> contexts;
	// The symbols of the moves of every head to an inner state, grouped by the inner state.
	std::vector<Symbol> head_symbols;
	std::vector<std::pair<State, Symbol>> head_inner_moves; ///< (inner state, symbol) of the current head.
	std::vector<std::pair<State, State>> head_contexts; ///< (tail, inner state) of the current head.
	std::vector<std::pair<Symbol, State>> head_post; ///< (symbol, target) of the current head in the result.
	std::vector<size_t> inner_symbols_begin(num_of_states, 0);
	std::vector<size_t> inner_symbols_end(num_of_states, 0);
	DeltaBuilder delta_builder{num_of_states};
	const auto build_post = [&](const State source, const auto& post) {
		delta_builder.begin_state(source);
		for (size_t index{0}; index < post.size();) {
			const Symbol symbol{post[index].first};
			delta_builder.begin_key(symbol);
			for (; index < post.size() && post[index].first == symbol; ++index) {
				delta_builder.push_sorted_target(post[index].second);
			}
			delta_builder.finish_key();
		}
		delta_builder.finish_state();
	};

	// The posts of the heads, which number the contexts in the order of the general construction.
	for (State head{0}; head < num_of_states; ++head) {
		if (aut.levels[head] != 0 || aut.delta[head].empty()) { continue; }
		head_post.clear();
		head_inner_moves.clear();
		head_contexts.clear();
		for (const SymbolPost& symbol_post : aut.delta[head]) {
			for (const State target : symbol_post.targets) {
				if (aut.levels[target] == 0) {
					// A jump over the inner level keeps its symbol.
					head_post.emplace_back(symbol_post.symbol, zero_renaming[target]);
				} else {
					head_inner_moves.emplace_back(target, symbol_post.symbol);
				}
			}
		}
		// Most heads have one move to an inner state, one context and one move in the result: sorting such a list
		//  is a call for nothing.
		if (head_inner_moves.size() > 1) { std::ranges::sort(head_inner_moves); }
		for (size_t index{0}; index < head_inner_moves.size();) {
			const State inner{head_inner_moves[index].first};
			inner_symbols_begin[inner] = head_symbols.size();
			for (; index < head_inner_moves.size() && head_inner_moves[index].first == inner; ++index) {
				head_symbols.push_back(head_inner_moves[index].second);
			}
			inner_symbols_end[inner] = head_symbols.size();
			for (size_t move{tail_moves_begin[inner]}; move < tail_moves_begin[inner + 1]; ++move) {
				if (move == tail_moves_begin[inner] || tail_moves[move - 1].first != tail_moves[move].first) {
					head_contexts.emplace_back(tail_moves[move].first, inner);
				}
			}
		}
		if (head_contexts.size() > 1) { std::ranges::sort(head_contexts); }
		for (const auto& [tail, inner] : head_contexts) {
			// head -a-> inner -b-> tail becomes head -b-> inner' -a-> tail.
			const auto inverted_inner{static_cast<State>(num_of_zero_states + contexts.size())};
			contexts.push_back({inner_symbols_begin[inner], inner_symbols_end[inner], zero_renaming[tail]});
			const auto [moves_begin, moves_end] = std::ranges::equal_range(
				tail_moves.begin() + static_cast<std::ptrdiff_t>(tail_moves_begin[inner]),
				tail_moves.begin() + static_cast<std::ptrdiff_t>(tail_moves_begin[inner + 1]), tail, std::less{},
				&std::pair<State, Symbol>::first
			);
			for (auto move{moves_begin}; move != moves_end; ++move) {
				head_post.emplace_back(move->second, inverted_inner);
			}
		}
		if (head_post.size() > 1) { std::ranges::sort(head_post); }
		build_post(zero_renaming[head], head_post);
	}
	// The posts of the inverted inner states, numbered after the level-zero ones.
	for (size_t index{0}; index < contexts.size(); ++index) {
		const Context& context{contexts[index]};
		delta_builder.begin_state(static_cast<State>(num_of_zero_states + index));
		for (size_t symbol{context.symbols_begin}; symbol < context.symbols_end; ++symbol) {
			delta_builder.begin_key(head_symbols[symbol]);
			delta_builder.push_sorted_target(context.tail);
			delta_builder.finish_key();
		}
		delta_builder.finish_state();
	}

	const size_t num_of_new_states{num_of_zero_states + contexts.size()};
	Delta new_delta{delta_builder.finish()};
	if (new_delta.num_of_states() < num_of_new_states) { new_delta.allocate(num_of_new_states); }
	std::vector<Level> new_levels(num_of_new_states, 1);
	std::fill_n(new_levels.begin(), num_of_zero_states, 0);
	return Nft::with_levels(
		Levels{2, std::move(new_levels)}, std::move(new_delta), std::move(new_initial), std::move(new_final),
		aut.alphabets
	);
}
} // Anonymous namespace.

Nft nft::invert_levels(const Nft& aut, const JumpMode jump_mode) {
	// A transition that does not increase the level closes a cycle through inner states, on which the path enumerator
	//  this construction replaced grew its stack until the allocation failed (#809).
	internal::validate_nft_levels(aut, "invert_levels");
	const size_t num_of_states{aut.num_of_states()};
	const size_t num_of_levels{aut.levels.num_of_levels};
	if (num_of_levels == 2 && jump_mode != JumpMode::AppendDontCares) { return invert_two_levels(aut); }

	// The level-zero states are the boundaries of the segments and keep their identity in the result.
	std::vector<State> zero_renaming(num_of_states, Limits::max_state);
	size_t num_of_zero_states{0};
	for (State s{0}; s < num_of_states; ++s) {
		if (aut.levels[s] == 0) { zero_renaming[s] = static_cast<State>(num_of_zero_states++); }
	}

	SparseSet<State> new_initial;
	for (const State s : aut.initial) { new_initial.insert(zero_renaming[s]); }
	SparseSet<State> new_final;
	for (const State s : aut.final) { new_final.insert(zero_renaming[s]); }

	std::vector<Level> new_levels(num_of_zero_states, 0);
	new_levels.reserve(num_of_states);
	std::vector<Transition> new_transitions;
	new_transitions.reserve(aut.delta.num_of_transitions());
	auto add_inverted_state = [&](const Level level) {
		new_levels.push_back(level);
		return static_cast<State>(new_levels.size() - 1);
	};

	// JumpMode::AppendDontCares puts the DONT_CAREs of a jump in front of its symbol once the segment is read
	//  backwards, which needs one auxiliary state carrying the symbol on the level before the mapped target.
	//  The map is kept for the whole call: the mapped endpoints are already context specific, so an equal key
	//  always means equal outgoing behaviour and the auxiliary can be shared instead of recreated.
	std::unordered_map<InvertedAuxKey, State, InvertedAuxKeyHash> auxiliary_states;
	auto add_inverted_transition = [&](const State source, const Symbol symbol, const State target,
									   const bool original_jump_is_long) {
		// EPSILON reads EPSILON on every level in both jump modes.
		if (symbol == EPSILON || jump_mode != JumpMode::AppendDontCares || !original_jump_is_long) {
			new_transitions.emplace_back(source, symbol, target);
			return;
		}
		const Level aux_level{static_cast<Level>((new_levels[target] + num_of_levels - 1) % num_of_levels)};
		const auto [entry, is_new] =
			auxiliary_states.try_emplace(InvertedAuxKey{.source = source, .target = target, .level = aux_level});
		if (is_new) {
			entry->second = add_inverted_state(aux_level);
			new_transitions.emplace_back(source, DONT_CARE, entry->second);
		}
		new_transitions.emplace_back(entry->second, symbol, target);
	};

	// The moves (target, symbol) of every inner state s, in moves[moves_begin[s] .. moves_begin[s + 1]): first those
	//  to inner states, then those to tails sorted by the tail, from tails_begin[s] on. A context then visits only
	//  the moves to its own tail, not those of every context an inner state is shared by.
	std::vector<std::pair<State, Symbol>> moves;
	moves.reserve(aut.delta.num_of_transitions());
	std::vector<size_t> moves_begin(num_of_states + 1, 0);
	std::vector<size_t> tails_begin(num_of_states, 0);
	std::vector<std::pair<State, Symbol>> tail_moves;
	for (State s{0}; s < num_of_states; ++s) {
		moves_begin[s] = moves.size();
		tails_begin[s] = moves.size();
		if (aut.levels[s] == 0) { continue; }
		tail_moves.clear();
		for (const SymbolPost& symbol_post : aut.delta[s]) {
			for (const State target : symbol_post.targets) {
				if (aut.levels[target] == 0) {
					tail_moves.emplace_back(target, symbol_post.symbol);
				} else {
					moves.emplace_back(target, symbol_post.symbol);
				}
			}
		}
		tails_begin[s] = moves.size();
		std::ranges::sort(tail_moves);
		moves.insert(moves.end(), tail_moves.begin(), tail_moves.end());
	}
	moves_begin[num_of_states] = moves.size();
	const auto inner_moves_of = [&](const State s) {
		return std::span{moves.data() + moves_begin[s], moves.data() + tails_begin[s]};
	};
	const auto tail_moves_of = [&](const State s, const State tail) {
		const std::span all{moves.data() + tails_begin[s], moves.data() + moves_begin[s + 1]};
		return std::ranges::equal_range(all, tail, std::less{}, &std::pair<State, Symbol>::first);
	};
	// Reverse adjacency among the inner states, walked backwards from a tail to cut a context down to the states
	//  that lie on a path to that tail: the inner predecessors of s are predecessors[predecessors_begin[s] ..
	//  predecessors_begin[s + 1]).
	std::vector<size_t> predecessors_begin(num_of_states + 1, 0);
	for (State s{0}; s < num_of_states; ++s) {
		for (const auto& [target, symbol] : inner_moves_of(s)) { ++predecessors_begin[target + 1]; }
	}
	for (State s{0}; s < num_of_states; ++s) { predecessors_begin[s + 1] += predecessors_begin[s]; }
	std::vector<State> predecessors(predecessors_begin[num_of_states]);
	{
		std::vector<size_t> next_predecessor(predecessors_begin.begin(), predecessors_begin.end() - 1);
		for (State s{0}; s < num_of_states; ++s) {
			for (const auto& [target, symbol] : inner_moves_of(s)) { predecessors[next_predecessor[target]++] = s; }
		}
	}
	// The moves (target, symbol) of the current head to inner states, sorted by the target; a direct successor s of
	//  the head (head_stamp[s] == forward_mark) has its moves from head_moves_begin[s] on.
	std::vector<std::pair<State, Symbol>> head_moves;
	std::vector<size_t> head_moves_begin(num_of_states, 0);
	std::vector<size_t> head_stamp(num_of_states, 0);

	// Stamped visited arrays, reset by bumping the mark instead of clearing.
	std::vector<size_t> forward_stamp(num_of_states, 0);
	std::vector<size_t> context_stamp(num_of_states, 0);
	std::vector<State> context_state(num_of_states, Limits::max_state);
	size_t forward_mark{0};
	size_t context_mark{0};
	std::vector<State> worklist;
	std::vector<State> context_inner; ///< Inner states on some head -> tail path, i.e. the current context.
	std::vector<std::pair<State, State>> tail_entries; ///< (tail, its inner predecessor) for the current head.
	// new_transitions[first .. second) are the transitions of a source, sorted.
	std::vector<std::pair<size_t, size_t>> source_transitions;

	for (State head{0}; head < num_of_states; ++head) {
		if (aut.levels[head] != 0) { continue; }
		const size_t head_transitions_begin{new_transitions.size()};

		// A level-zero successor of the head closes a segment on its own, so the transition belongs to no
		//  context and is copied once.
		for (const SymbolPost& symbol_post : aut.delta[head]) {
			for (const State target : symbol_post.targets) {
				if (aut.levels[target] == 0) {
					add_inverted_transition(
						zero_renaming[head], symbol_post.symbol, zero_renaming[target], num_of_levels > 1
					);
				}
			}
		}

		// Forward pass: the inner states reachable from the head and the tails they reach.
		++forward_mark;
		tail_entries.clear();
		worklist.clear();
		head_moves.clear();
		for (const SymbolPost& symbol_post : aut.delta[head]) {
			for (const State target : symbol_post.targets) {
				if (aut.levels[target] == 0) { continue; }
				head_moves.emplace_back(target, symbol_post.symbol);
				if (forward_stamp[target] != forward_mark) {
					forward_stamp[target] = forward_mark;
					worklist.push_back(target);
				}
			}
		}
		std::ranges::sort(head_moves);
		for (size_t move_index{0}; move_index < head_moves.size(); ++move_index) {
			const State target{head_moves[move_index].first};
			if (head_stamp[target] != forward_mark) {
				head_stamp[target] = forward_mark;
				head_moves_begin[target] = move_index;
			}
		}
		while (!worklist.empty()) {
			const State s{worklist.back()};
			worklist.pop_back();
			for (const auto& [target, symbol] : inner_moves_of(s)) {
				if (forward_stamp[target] != forward_mark) {
					forward_stamp[target] = forward_mark;
					worklist.push_back(target);
				}
			}
			for (size_t move_index{tails_begin[s]}; move_index < moves_begin[s + 1]; ++move_index) {
				const State tail{moves[move_index].first};
				if (move_index == tails_begin[s] || moves[move_index - 1].first != tail) {
					tail_entries.emplace_back(tail, s);
				}
			}
		}
		std::ranges::sort(tail_entries);

		// One context per (head, tail) pair, holding the inner states on some head -> tail path. Mapping every
		//  inner state to a single inverted state instead would be compact but wrong: for h -a-> p, p -b-> q1,
		//  p -b-> q2, q1 -c-> t1, q2 -d-> t2 a shared p' also accepts h -c-> q1' -b-> p' -a-> t2, a tuple that
		//  the original reaches only at t1. Inside one (head, tail) pair sharing is safe, since every inverted
		//  path through s' joins a prefix head -> s with a suffix s -> tail, which is an original path read
		//  backwards.
		for (size_t entry_index{0}; entry_index < tail_entries.size();) {
			const State tail{tail_entries[entry_index].first};
			++context_mark;
			context_inner.clear();
			worklist.clear();
			for (; entry_index < tail_entries.size() && tail_entries[entry_index].first == tail; ++entry_index) {
				const State s{tail_entries[entry_index].second};
				context_stamp[s] = context_mark;
				context_inner.push_back(s);
				worklist.push_back(s);
			}
			while (!worklist.empty()) {
				const State s{worklist.back()};
				worklist.pop_back();
				for (const State predecessor : std::span{
						 predecessors.data() + predecessors_begin[s], predecessors.data() + predecessors_begin[s + 1]
					 }) {
					if (forward_stamp[predecessor] == forward_mark && context_stamp[predecessor] != context_mark) {
						context_stamp[predecessor] = context_mark;
						context_inner.push_back(predecessor);
						worklist.push_back(predecessor);
					}
				}
			}

			// One inverted state per (inner state, head, tail) context.
			for (const State s : context_inner) {
				context_state[s] = add_inverted_state(static_cast<Level>(num_of_levels - aut.levels[s]));
			}
			// Every original transition of the context is emitted once, carrying its own symbol.
			for (const State s : context_inner) {
				for (const auto& [target, symbol] : tail_moves_of(s, tail)) {
					// s -a-> tail becomes head -a-> s'.
					add_inverted_transition(
						zero_renaming[head], symbol, context_state[s], num_of_levels - aut.levels[s] > 1
					);
				}
				for (const auto& [target, symbol] : inner_moves_of(s)) {
					if (context_stamp[target] != context_mark) { continue; }
					// u -a-> v between inner states becomes v' -a-> u'.
					add_inverted_transition(
						context_state[target], symbol, context_state[s], aut.levels[target] - aut.levels[s] > 1
					);
				}
				if (head_stamp[s] != forward_mark) { continue; }
				for (size_t move_index{head_moves_begin[s]};
					 move_index < head_moves.size() && head_moves[move_index].first == s; ++move_index) {
					// head -a-> s becomes s' -a-> tail.
					add_inverted_transition(
						context_state[s], head_moves[move_index].second, zero_renaming[tail], aut.levels[s] > 1
					);
				}
			}
		}

		// Every transition of a source is emitted while its head is read (the source is the head or a state, an
		//  auxiliary one too, created for it), so sorting the transitions of one head orders those of each source.
		std::ranges::sort(
			new_transitions.begin() + static_cast<std::ptrdiff_t>(head_transitions_begin), new_transitions.end()
		);
		source_transitions.resize(new_levels.size());
		for (size_t index{head_transitions_begin}; index < new_transitions.size();) {
			const State source{new_transitions[index].source};
			const size_t source_begin{index};
			while (index < new_transitions.size() && new_transitions[index].source == source) { ++index; }
			source_transitions[source] = {source_begin, index};
		}
	}

	// A shared auxiliary state repeats its DONT_CARE move, so the sorted transitions skip repeats.
	DeltaBuilder delta_builder{new_levels.size()};
	for (State source{0}; source < source_transitions.size(); ++source) {
		const auto [source_begin, source_end] = source_transitions[source];
		if (source_begin == source_end) { continue; }
		delta_builder.begin_state(source);
		for (size_t index{source_begin}; index < source_end;) {
			const Symbol symbol{new_transitions[index].symbol};
			delta_builder.begin_key(symbol);
			for (; index < source_end && new_transitions[index].symbol == symbol; ++index) {
				if (index == source_begin || new_transitions[index - 1] != new_transitions[index]) {
					delta_builder.push_sorted_target(new_transitions[index].target);
				}
			}
			delta_builder.finish_key();
		}
		delta_builder.finish_state();
	}
	Delta new_delta{delta_builder.finish()};
	if (new_delta.num_of_states() < new_levels.size()) { new_delta.allocate(new_levels.size()); }
	return Nft::with_levels(
		Levels{num_of_levels, std::move(new_levels)}, std::move(new_delta), std::move(new_initial),
		std::move(new_final), aut.alphabets
	);
}

bool Nft::is_in_lang(
	const Run& run, const bool match_prefix, const JumpMode jump_mode, const bool has_epsilon_cycles
) const {
	return is_in_lang_by_levels(mk_level_word_from_word(run.word), match_prefix, jump_mode, has_epsilon_cycles);
}

bool Nft::is_in_lang_by_levels(
	const std::vector<Word>& level_words,
	const bool match_prefix,
	const JumpMode jump_mode,
	const bool has_epsilon_cycles
) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("Invalid number of tracks. Expected " + std::to_string(levels.num_of_levels) + ".");
	}

	// JumpMode::RepeatSymbol (the common mode) is handled by the dedicated hand-rolled worklist: it is a constant
	// factor faster than the general post()-based path on this mode. What buys that speed is keeping no visited set.
	// Once duplicate expansion is certain, deduplication costs less than revisiting an exponential configuration tree.
	// The caller is trusted on the absence of epsilon cycles; it would be too expensive to check for them every time.
	if ((jump_mode == JumpMode::RepeatSymbol || jump_mode == JumpMode::NoJump) && !has_epsilon_cycles) {
		MATA_ASSERT(!has_epsilon_cycle(*this));
		// The dedicated worklist treats an EPSILON jump either wholly silently or wholly consuming. A multi-level
		// one can instead consume a literal EPSILON on an arbitrary subset of its levels, like the unwound chain;
		// defer to the general search in exactly that situation.
		const bool has_literal_epsilon{std::ranges::any_of(level_words, [](const Word& word) {
			return std::ranges::find(word, EPSILON) != word.end();
		})};
		if (!has_literal_epsilon || !contains_jump_transitions()) {
			if (const std::optional<bool> accepted{
					is_in_lang_by_levels_repeat_symbol(*this, level_words, match_prefix)
				};
				accepted.has_value()) {
				return *accepted;
			}
		}
	}

	// Every other jump mode, and a duplicate-heavy membership search, goes through the general post()-based algorithm
	// (post() interprets jump_mode itself, including the DONT_CARE-padded jumps of JumpMode::AppendDontCares).
	// Membership is a thin consumer of the reachability primitive post(): the level words are in the language iff a
	// final state is reachable after consuming all of them; for a prefix query it suffices to reach a final zero-level
	// state after consuming any prefix.
	//
	// post() has no notion of final states, so on its own it would explore the whole reachable configuration space.
	// We give it a stop condition that fires the moment a final zero-level state is reached (with all input
	// consumed, unless this is a prefix query) and records the hit in `accepted`; post() then stops at the first
	// accepting configuration. A non-accepting query still has to exhaust the space (and dedup full
	// (head-positions, state) configurations to stay terminating on cycles).
	// The stop condition is the internal one of the multiword post(): it compares position ids instead of decoding
	// every discovered configuration for the public early-exit predicate.
	return reaches_final_by_levels_(level_words, match_prefix, jump_mode);
}

StateSet Nft::read_word(const Run& run, const JumpMode jump_mode) const {
	return read_word_by_levels(mk_level_word_from_word(run.word), jump_mode);
}

StateSet Nft::read_word_by_levels(const std::vector<Word>& level_words, const JumpMode jump_mode) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument("Invalid number of tracks. Expected " + std::to_string(levels.num_of_levels) + ".");
	}
	// The fast path is correct for any jump_mode when it succeeds: it only ever returns a value once it has
	// confirmed (lazily, while exploring) that no transition it traversed was a jump at all, at which point
	// jump_mode makes no difference to the general algorithm's behaviour either.
	if (const std::optional<StateSet> fast_result{read_word_by_levels_single_step(*this, level_words)};
		fast_result.has_value()) {
		return *fast_result;
	}
	return post(StateSet{initial.begin(), initial.end()}, level_words, nullptr, true, jump_mode);
}

std::pair<Run, bool> Nft::get_word_for_path(const Run& run) const {
	if (run.path.empty()) { return {{}, true}; }

	Run word;
	State state_curr{run.path[0]};
	Level level_curr{levels[state_curr]};
	for (size_t i = 1; i < run.path.size(); ++i) {
		const State state_next = run.path[i];
		bool found = false;
		// `delta[state_curr]` already yields nothing for an empty or unallocated state post.
		for (const auto& symbol_map : delta[state_curr]) {
			for (const State target : symbol_map.targets) {
				const Level level_next{levels[target]};
				if (target == state_next) {
					if (level_curr == 0 && level_next == 0) {
						for (Level level_loop{0}; level_loop < levels.num_of_levels; ++level_loop) {
							word.word.push_back(symbol_map.symbol);
						}
						found = true;
						break;
					}
					for (Level level_loop = level_curr; level_loop != level_next;
						 level_loop = levels.next_level_after(level_loop)) {
						word.word.push_back(symbol_map.symbol);
					}
					found = true;
					break;
				}
			}
			if (found) { break; }
		}
		if (!found) { return {{}, false}; }

		state_curr = state_next;
		level_curr = levels[state_curr];
	}
	return {word, true};
}

std::vector<Word> Nft::mk_level_word_from_word(const Word& word) const {
	if (word.size() % levels.num_of_levels != 0) {
		throw std::invalid_argument(
			std::string{__func__} +
			": received a word whose length does not correspond to the number of levels (not a multiple of number of "
			"levels); "
			"word length: " +
			std::to_string(word.size()) + ", number of levels: " + std::to_string(levels.num_of_levels)
		);
	}

	std::vector<Word> level_words(levels.num_of_levels);
	Level level{0};
	for (const auto symbol : word) {
		level_words[level].push_back(symbol);
		level = levels.next_level_after(level);
	}
	return level_words;
}

Word Nft::mk_word_from_level_word(const std::vector<Word>& level_words) const {
	if (level_words.size() != levels.num_of_levels) {
		throw std::invalid_argument(
			std::string{__func__} +
			": received level_words whose number of levels does not correspond to the number of levels in the NFT; "
			"number of levels in level_words: " +
			std::to_string(level_words.size()) +
			", number of levels in the NFT: " + std::to_string(levels.num_of_levels)
		);
	}

	size_t word_length{0};
	for (const auto& level_word : level_words) { word_length += level_word.size(); }
	Word word;
	word.reserve(word_length);

	for (const auto& level_word : level_words) {
		for (const auto symbol : level_word) { word.push_back(symbol); }
	}
	return word;
}

Nft mata::nft::algorithms::minimize_brzozowski(const Nft& aut) {
	// compute the minimal deterministic automaton, Brzozovski algorithm
	return determinize(revert(determinize(revert(aut))));
}

Nft mata::nft::internal::from_flat_by_distance(nfa::Nfa&& flat, const size_t num_of_levels) {
	// Every path from an initial state of a trimmed flattened NFT to a state has the same length modulo the number of
	//  levels: extended to an accepted word, which spans whole rounds, it would otherwise give two lengths that differ.
	const auto unset{static_cast<Level>(num_of_levels)};
	std::vector<Level> levels(flat.num_of_states(), unset);
	std::vector<State> worklist{};
	for (const State state : flat.initial) {
		levels[state] = 0;
		worklist.push_back(state);
	}
	while (!worklist.empty()) {
		const State source{worklist.back()};
		worklist.pop_back();
		const auto next{static_cast<Level>((levels[source] + 1) % num_of_levels)};
		for (const SymbolPost& symbol_post : flat.delta[source]) {
			for (const State target : symbol_post.targets) {
				if (levels[target] == unset) {
					levels[target] = next;
					worklist.push_back(target);
				}
				MATA_ASSERT(
					levels[target] == next, "state {} is reached on levels {} and {}", target, levels[target], next
				);
			}
		}
	}
	return Nft::from_nfa(std::move(flat), Levels{num_of_levels, std::move(levels)});
}

Nft mata::nft::minimize(const Nft& aut, const JumpMode jump_mode, const ParameterMap& params) {
	// Trimmed first: the "hopcroft" algorithm requires it, and the levels by distance are only consistent on a trimmed
	//  automaton.
	Nft result{internal::from_flat_by_distance(
		nfa::minimize(aut.to_nfa_update_copy({DONT_CARE}, jump_mode).trim(), params), aut.levels.num_of_levels
	)};
	result.alphabets = aut.alphabets;
	return result;
}

OrdVector<Symbol> mata::nft::get_symbols_to_work_with(
	const Nft& nft, const Alphabet* const shared_alphabet, const std::optional<Level> level
) {
	return nft.resolve_alphabet(shared_alphabet, level)->get_alphabet_symbols();
}

Nft mata::nft::union_nondet(const Nft& lhs, const Nft& rhs) {
	Nft union_nft{lhs};
	union_nft.unite_nondet_with(rhs);
	return union_nft;
}

Nft mata::nft::union_nondet(Nft&& lhs, const Nft& rhs) {
	// Aliased operands: snapshot `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), Nft{rhs}); }
	Nft union_nft{std::move(lhs)};
	union_nft.unite_nondet_with(rhs);
	return union_nft;
}

Nft mata::nft::union_nondet(Nft&& lhs, Nft&& rhs) {
	// Aliased operands: snapshot `rhs` before `lhs` is consumed.
	if (&lhs == &rhs) { return union_nondet(std::move(lhs), Nft{rhs}); }
	Nft union_nft{std::move(lhs)};
	union_nft.unite_nondet_with(std::move(rhs));
	return union_nft;
}

// Reads 'this' only through the assertion, which release builds compile out.
// NOLINTNEXTLINE(readability-convert-member-functions-to-static)
void Nft::assert_num_of_levels_match_(const Nft& nft) const {
	MATA_ASSERT(
		this->levels.num_of_levels == nft.levels.num_of_levels,
		"Cannot perform this operation on two NFTs with different number of levels: this={} and nft={}.",
		this->levels.num_of_levels, nft.levels.num_of_levels
	);
	(void) nft; // Suppress unused parameter warning in release builds.
}

Nft& Nft::unite_nondet_with(const Nft& nft) & {
	assert_num_of_levels_match_(nft);
	if (this == &nft) { return *this; }
	if (final.empty() || initial.empty()) {
		*this = nft;
		return *this;
	}
	if (nft.final.empty() || nft.initial.empty()) { return *this; }

	// The structural union. Duplicated from mata::nfa::Nfa::unite_nondet_with(): the two automaton classes are
	// siblings, so there is no inherited version to call any more.
	const size_t num_of_states_this{this->num_of_states()};
	const size_t num_of_states_nft{nft.num_of_states()};
	const size_t num_of_states_result{num_of_states_this + num_of_states_nft};
	nfa::check_num_of_states(num_of_states_result);

	this->delta.reserve(num_of_states_result);
	// Allocate space for initial and final states from 'this' which might be missing in Delta.
	// This ensures that the next state appended to Delta will have the correct index for the first state of 'nft'.
	this->delta.allocate(num_of_states_this);

	auto renumber_states{[&](const State state) { return static_cast<State>(num_of_states_this + state); }};
	this->delta.append_shifted(nft.delta, static_cast<State>(num_of_states_this));

	// Set accepting states.
	this->final.reserve(num_of_states_result);
	for (const State& nft_final : nft.final) { this->final.insert(renumber_states(nft_final)); }
	// Set initial states.
	this->initial.reserve(num_of_states_result);
	for (const State& nft_initial : nft.initial) { this->initial.insert(renumber_states(nft_initial)); }

	// Combine the levels of both NFTs.
	this->levels.num_of_levels = std::max(this->levels.num_of_levels, nft.levels.num_of_levels);
	internal::append_shifted_levels(this->levels, num_of_states_this, nft.levels, num_of_states_nft);

	return *this;
}

Nft& Nft::unite_nondet_with(Nft&& nft) & {
	assert_num_of_levels_match_(nft);
	if (this == &nft) {
		// Self-union: one controlled snapshot of the operand; `this` keeps its own content.
		// NOLINTNEXTLINE(performance-unnecessary-copy-initialization)
		const Nft snapshot{nft};
		return unite_nondet_with(snapshot);
	}

	// The consumed operand is left valid and empty, with its number of levels.
	const size_t nft_num_of_levels{nft.levels.num_of_levels};
	if (final.empty() || initial.empty()) {
		*this = std::move(nft);
		nft = Nft::with_levels(nft_num_of_levels);
		return *this;
	}
	if (nft.final.empty() || nft.initial.empty()) {
		nft = Nft::with_levels(nft_num_of_levels);
		return *this;
	}

	const size_t num_of_states_this{this->num_of_states()};
	const size_t num_of_states_nft{nft.num_of_states()};
	const size_t num_of_states_result{num_of_states_this + num_of_states_nft};
	nfa::check_num_of_states(num_of_states_result);
	const auto renumber_states{[&](const State state) { return static_cast<State>(num_of_states_this + state); }};

	this->delta.reserve(num_of_states_result);
	this->delta.allocate(num_of_states_this);
	this->delta.append_shifted(std::move(nft.delta), static_cast<State>(num_of_states_this));

	// Set accepting states.
	this->final.reserve(num_of_states_result);
	for (const State& nft_final : nft.final) { this->final.insert(renumber_states(nft_final)); }
	// Set initial states.
	this->initial.reserve(num_of_states_result);
	for (const State& nft_initial : nft.initial) { this->initial.insert(renumber_states(nft_initial)); }

	// Combine the levels of both NFTs.
	this->levels.num_of_levels = std::max(this->levels.num_of_levels, nft_num_of_levels);
	internal::append_shifted_levels(this->levels, num_of_states_this, nft.levels, num_of_states_nft);

	nft = Nft::with_levels(nft_num_of_levels);
	return *this;
}

Simlib::Util::BinaryRelation mata::nft::algorithms::compute_relation(const Nft& aut, const ParameterMap& params) {
	if (!haskey(params, "relation")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"relation\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}
	if (!haskey(params, "direction")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"direction\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	const std::string& relation = params.at("relation");
	if (const std::string& direction = params.at("direction"); "simulation" == relation && direction == "forward") {
		return compute_fw_direct_simulation<Simlib::Util::BinaryRelation>(aut);
	}
	throw std::runtime_error(std::string{__func__} + " received an unknown value of the \"relation\" key: " + relation);
}

Nft mata::nft::reduce(const Nft& aut, StateRenaming* state_renaming, const ParameterMap& params) {
	if (!haskey(params, "algorithm")) {
		throw std::runtime_error(
			std::string{__func__} +
			" requires setting the \"algorithm\" key in the \"params\" argument; "
			"received: " +
			mata::utils::to_string(params)
		);
	}

	Nft result;
	std::unordered_map<State, State> reduced_state_map;
	if (const std::string& algorithm = params.at("algorithm"); "simulation" == algorithm) {
		result = reduce_by_merge_and_simulation(aut, reduced_state_map);
	} else if ("bisimulation" == algorithm || "bisimulation-once" == algorithm) {
		std::vector<State> renaming{};
		result = reduce_by_bisimulation(
			aut, renaming, algorithm == "bisimulation-once" ? 2 : std::numeric_limits<size_t>::max()
		);
		if (state_renaming) {
			reduced_state_map.reserve(renaming.size());
			for (State state{0}; state < renaming.size(); ++state) { reduced_state_map[state] = renaming[state]; }
		}
	} else {
		throw std::runtime_error(
			std::string{__func__} + " received an unknown value of the \"algorithm\" key: " + algorithm
		);
	}

	if (state_renaming) {
		state_renaming->clear();
		*state_renaming = std::move(reduced_state_map);
	}
	return result;
}

Nft nft::determinize(const Nft& nft, SubsetMap* subset_map) {
	Nft result{Nft::with_levels(nft.levels.num_of_levels)};
	result.alphabets = nft.alphabets;
	if (nft.initial.empty()) { return result; }

	// Assuming all sets targets are non-empty.
	// A state of the result to expand: its macrostate is entry `set` of `subsets`, or of `mixed_sets` for a mixed one.
	struct Pending {
		State state;
		uint32_t set;
		bool mixed;
	};
	std::vector<Pending> worklist{};
	// The single-level sets of targets, and the states of the result they are.
	mata::utils::InternTable<StateSet> subsets{};
	std::vector<State> states_of{};
	// The targets on the nearest level of the mixed states, which only their own expansion reads.
	std::vector<StateSet> mixed_sets{};

	StateSet sources_init{nft.initial};
	const State source_init_res{result.add_state()};
	result.initial.insert(source_init_res);

	if (nft.final.intersects_with(sources_init)) { result.final.insert(source_init_res); }
	if (nft.delta.empty()) { return result; }

	if (subset_map != nullptr) { (*subset_map)[sources_init] = source_init_res; }
	worklist.push_back({source_init_res, subsets.insert(std::move(sources_init)).first, false});
	states_of.push_back(source_init_res);

	using Iterator = StatePost::const_iterator;
	SynchronizedExistentialSymbolPostIterator synchronized_iterator{};
	// A map of jumps from a `result` source state to a set of targets in the `nft` that is yet to be added to the
	//  `result`.
	std::unordered_map<State, StatePost> wip_jumps{};
	// States whose targets lie on several levels: only the targets on the nearest level are resolved now, the rest
	//  stay in `wip_jumps` and repeat the current symbol. Such a state therefore stands for the whole target set
	//  together with the symbol that reached it, and must not be reused for an unrelated macrostate with the same
	//  resolved part, which would inherit the pending jump. `*subset_map` holds only single-level sets.
	std::map<std::pair<StateSet, Symbol>, State> mixed_map{};
	while (!worklist.empty()) {
		const Pending pending{worklist.back()};
		const State source_res{pending.state};
		worklist.pop_back();
		synchronized_iterator.reset();
		{
			// Only until the expansion below adds macrostates, which may move it.
			const StateSet& sources{pending.mixed ? mixed_sets[pending.set] : subsets[pending.set]};
			if (sources.empty()) { break; } // This should not happen assuming all sets targets are non-empty.
			// Add moves of `sources` to the synchronized existential iterator.
			for (const State source_orig : sources) { push_back(synchronized_iterator, nft.delta[source_orig]); }
		}
		if (pending.mixed) { mixed_sets[pending.set] = {}; }

		// Add partially processed jumps from `source_res` to the synchronized iterator.
		// ReSharper disable once CppTooWideScope
		StatePost wip_jumps_state_post;
		if (auto wip_jumps_state_post_it{wip_jumps.find(source_res)}; wip_jumps_state_post_it != wip_jumps.end()) {
			wip_jumps_state_post = std::move(wip_jumps_state_post_it->second);
			wip_jumps.erase(wip_jumps_state_post_it);
			push_back(synchronized_iterator, wip_jumps_state_post);
		}

		while (synchronized_iterator.advance()) {
			const std::vector<Iterator>& moves = synchronized_iterator.get_current();
			const Symbol current_symbol{(*moves.begin())->symbol};
			StateSet targets{synchronized_iterator.unify_targets()};
			// The created target has the minimal level between all the original targets, in the order
			//  1 < 2 < ... < 0. It is mixed when another target lies on a different level.
			Level next_level{nft.levels[targets.front()]};
			bool one_level{true};
			for (const State state : targets) {
				const Level level{nft.levels[state]};
				if (level == next_level) { continue; }
				one_level = false;
				if (level != 0 && (next_level == 0 || level < next_level)) { next_level = level; }
			}
			const bool is_mixed{next_level != 0 && !one_level};

			State target_res;
			if (is_mixed) {
				const auto [existing, fresh]{mixed_map.try_emplace(std::pair{std::move(targets), current_symbol})};
				if (fresh) {
					// Targets that need further processing because they were not reached yet at this step.
					StateSet targets_partial{};
					StateSet targets_resolved{};
					for (const State state : existing->first.first) {
						(nft.levels[state] == next_level ? targets_resolved : targets_partial).push_back(state);
					}
					existing->second = result.add_state_with_level(next_level);
					// Some targets were not resolved at this step, so we need to store them for further processing.
					wip_jumps.emplace(existing->second, StatePost{{current_symbol, targets_partial}});
					worklist.push_back({existing->second, static_cast<uint32_t>(mixed_sets.size()), true});
					mixed_sets.push_back(std::move(targets_resolved));
				}
				target_res = existing->second;
			} else {
				// Hashed once: the set is moved in only when it is new.
				const auto [found, fresh]{subsets.insert(std::move(targets))};
				if (fresh) {
					target_res = result.add_state_with_level(next_level);
					states_of.push_back(target_res);
					const StateSet& targets_resolved{subsets[found]};
					if (subset_map != nullptr) { subset_map->insert_or_assign(targets_resolved, target_res); }
					// `Nft` transition cannot jump beyond level 0, so we stop unwinding the targets_resolved by
					//   level here.
					if (next_level == 0 && nft.final.intersects_with(targets_resolved)) {
						result.final.insert(target_res);
					}
					worklist.push_back({target_res, found, false});
				} else {
					target_res = states_of[found];
				}
			}

			// Each state is expanded once, and the synchronized iterator gives each symbol once, in increasing order.
			StatePost& post{result.delta.mutable_state_post(source_res)};
			MATA_ASSERT(post.empty() || post.back().symbol < current_symbol);
			post.emplace_back(current_symbol, target_res);
		}
	}

	return result;
}

std::ostream& mata::nft::operator<<(std::ostream& os, const Nft& nft) {
	nft.print_to_mata(os);
	return os;
}

Run mata::nft::encode_word(const Alphabet* alphabet, const std::vector<std::string>& input) {
	return mata::nfa::encode_word(alphabet, input);
}

bool nft::symbols_match(const Symbol a, const Symbol b) {
	return (a == EPSILON || b == EPSILON) ? (a == EPSILON && b == EPSILON)
										  : (a == b || a == DONT_CARE || b == DONT_CARE);
}

namespace {
/// Distance of a state from which no final state is reachable.
constexpr size_t NO_FINAL_REACHABLE{std::numeric_limits<size_t>::max()};

/// How far every state is from acceptance, which lets the word search skip branches that cannot be accepted.
struct FinalDistances {
	/// The length of a shortest word leading from each state to a final state, or @c NO_FINAL_REACHABLE.
	std::vector<size_t> distances;
	/// Whether each state has a transition to a state from which a final state is reachable.
	std::vector<bool> extendable;
};

FinalDistances get_final_distances(const Nft& nft) {
	const size_t num_of_states{nft.num_of_states()};
	const auto predecessors{mata::internal::build_predecessor_index(nft.delta, num_of_states)};

	FinalDistances result{
		.distances = std::vector<size_t>(num_of_states, NO_FINAL_REACHABLE),
		.extendable = std::vector<bool>(num_of_states, false)
	};
	using Entry = std::pair<size_t, State>;
	std::priority_queue<Entry, std::vector<Entry>, std::greater<>> queue;
	for (const State final_state : nft.final) {
		result.distances[final_state] = 0;
		queue.emplace(0, final_state);
	}
	while (!queue.empty()) {
		const auto [distance, state]{queue.top()};
		queue.pop();
		if (distance > result.distances[state]) { continue; }
		for (const State predecessor : predecessors.predecessors(state)) {
			// Every state reaching a final state is settled once, so this marks every extendable state.
			result.extendable[predecessor] = true;
			// A jump spells the positive cyclic distance between its levels, including a full round for 0 -> 0.
			const Level from{nft.levels[predecessor]};
			const Level to{nft.levels[state]};
			const size_t num_of_symbols{to > from ? to - from : nft.levels.num_of_levels - from + to};
			if (distance + num_of_symbols < result.distances[predecessor]) {
				result.distances[predecessor] = distance + num_of_symbols;
				queue.emplace(distance + num_of_symbols, predecessor);
			}
		}
	}
	return result;
}

/// The runs spelling one word: the number of transitions spelling it, mapped to the states those runs reach. Runs
///  of one word that differ only in the number of transitions are kept apart, because a jump spells more than one
///  symbol per transition and the same word can be spelled in different numbers of transitions (and accepted by
///  only some of them).
using WordRuns = std::map<size_t, std::vector<State>>;

/// The pending words below one prefix, keyed by their suffix after that prefix.
using PendingWords = std::map<Word, WordRuns>;

/// The search behind @c Nft::get_words() and @c Nft::get_words_lazy(). It goes over words in lexicographic order,
///  depth-first over one shared word, and keeps all runs spelling the same word together, however jumps split it
///  between transitions; states from which no final state is reachable are dropped. A frame holds the pending
///  words below one prefix on the current descent. A run of a word extends a run of a proper prefix of that word,
///  and proper prefixes are lexicographically smaller, so a word popped from the top frame already has all of its
///  runs merged in: it is expanded once, however many paths spell it. Pending words of the top frame that extend
///  the popped word move down into the frame of the popped word.
/// With a @p length_bound, the search visits only the words that can still be completed to an accepted word of at
///  most that length and reports only the accepted words of exactly that length, recording whether it cut off any
///  longer word: a caller raising the bound one by one gets every word in shortlex order and knows when to stop.
class WordSearch {
  public:
	WordSearch(
		const Nft& nft,
		const FinalDistances& final_distances,
		const std::optional<size_t> max_length,
		const JumpMode jump_mode,
		const std::optional<size_t> length_bound
	)
		: nft_{nft},
		  final_distances_{final_distances},
		  max_length_{max_length},
		  jump_mode_{jump_mode},
		  length_bound_{length_bound},
		  targets_by_level_(nft.levels.num_of_levels) {
		std::vector<State> initial_states;
		for (const State state : nft.initial) {
			if (is_live(state, 0, 0)) { initial_states.push_back(state); }
		}
		if (!initial_states.empty()) {
			frames_.push_back(Frame{.prefix_length = 0, .pending = {{Word{}, {{0, std::move(initial_states)}}}}});
		}
	}

	/// The next accepted word, or @c nullptr once the search is exhausted. Valid until the next call.
	const Word* next() {
		while (!frames_.empty()) {
			Frame& frame{frames_.back()};
			if (frame.pending.empty()) {
				frames_.pop_back();
				continue;
			}
			auto node{frame.pending.extract(frame.pending.begin())};
			const Word& suffix{node.key()};
			word_.resize(frame.prefix_length);
			word_.insert(word_.end(), suffix.begin(), suffix.end());

			// The extensions of the popped word queued below shorter prefixes directly follow it in the order.
			//  (`std::ranges::mismatch()` stands in for `std::ranges::starts_with()`, missing from libstdc++ 14.)
			PendingWords pending_below;
			while (!frame.pending.empty() &&
				   std::ranges::mismatch(suffix, frame.pending.begin()->first).in1 == suffix.end()) {
				auto extension{frame.pending.extract(frame.pending.begin())};
				extension.key().erase(extension.key().begin(), extension.key().begin() + std::ssize(suffix));
				pending_below.insert(std::move(extension));
			}

			WordRuns& runs{node.mapped()};
			bool accepted{false};
			for (std::vector<State>& states : runs | std::views::values) {
				// Targets are collected per word and sorted once here, not by a set union per transition.
				sort_and_rmdupl(states);
				accepted = accepted || nft_.final.intersects_with(states);
			}
			accepted = accepted && (!length_bound_.has_value() || word_.size() == length_bound_.value());

			push_successors(runs, pending_below);
			// Invalidates @c frame.
			if (!pending_below.empty()) {
				frames_.push_back(Frame{.prefix_length = word_.size(), .pending = std::move(pending_below)});
			}
			if (accepted) { return &word_; }
		}
		return nullptr;
	}

	/// Whether a word longer than the length bound was cut off, so a larger bound can find more words.
	bool cut_off() const { return cut_off_; }

  private:
	struct Frame {
		size_t prefix_length;
		PendingWords pending;
	};

	/// Whether @p state, reached by @p num_of_transitions transitions, can still lead to an accepted word within the
	///  length bound after a word of @p length.
	bool is_live(const State state, const size_t length, const size_t num_of_transitions) {
		const size_t distance{final_distances_.distances[state]};
		if (distance == NO_FINAL_REACHABLE) { return false; }
		// A run with no transition left is accepted here or nowhere; it must not keep the deepening going.
		if (distance != 0 && max_length_.has_value() && num_of_transitions >= max_length_.value()) { return false; }
		if (length_bound_.has_value() &&
			(length > length_bound_.value() || distance > length_bound_.value() - length)) {
			cut_off_ = true;
			return false;
		}
		return true;
	}

	/// Extend @c word_, spelled by @p runs, by one transition of every run with room for it under the maximum
	///  length, and merge the resulting runs into @p pending, keyed by the symbols they append to @c word_.
	void push_successors(const WordRuns& runs, PendingWords& pending) {
		const size_t length{word_.size()};
		for (const auto& [num_of_transitions, states] : runs) {
			if (max_length_.has_value() && num_of_transitions >= max_length_.value()) { continue; }
			if (length_bound_.has_value() && length == length_bound_.value()) {
				// Every successor is longer than the bound; just record whether there is one.
				for (const State state : states) {
					if (final_distances_.extendable[state]) { cut_off_ = true; }
				}
				continue;
			}
			for (const State state : states) {
				const Level level_next{nft_.levels.next_level_after(nft_.levels[state])};
				for (const SymbolPost& symbol_post : nft_.delta[state]) {
					for (const State target : symbol_post.targets) {
						targets_by_level_[nft_.levels[target]].push_back(target);
					}
					for (size_t target_level{0}; target_level < targets_by_level_.size(); ++target_level) {
						std::vector<State>& targets_for_level{targets_by_level_[target_level]};
						if (targets_for_level.empty()) { continue; }

						suffix_.clear();
						suffix_.push_back(symbol_post.symbol);
						for (Level level{level_next}; level != target_level;
							 level = nft_.levels.next_level_after(level)) {
							switch (jump_mode_) {
								case JumpMode::AppendDontCares:
									// EPSILON reads EPSILON on every level.
									suffix_.push_back(symbol_post.symbol == EPSILON ? EPSILON : DONT_CARE);
									break;
								case JumpMode::RepeatSymbol:
									suffix_.push_back(symbol_post.symbol);
									break;
								default:
									throw std::runtime_error("Nft::get_words: Unsupported jump mode.");
							}
						}
						std::vector<State>* targets{nullptr};
						for (const State target : targets_for_level) {
							if (!is_live(target, length + suffix_.size(), num_of_transitions + 1)) { continue; }
							if (targets == nullptr) { targets = &pending[suffix_][num_of_transitions + 1]; }
							targets->push_back(target);
						}
						targets_for_level.clear();
					}
				}
			}
		}
	}

	const Nft& nft_;
	const FinalDistances& final_distances_;
	const std::optional<size_t> max_length_;
	const JumpMode jump_mode_;
	const std::optional<size_t> length_bound_;
	/// The word of the current search node, shared by all frames.
	Word word_{};
	/// Scratch space for the symbols appended by one transition.
	Word suffix_{};
	std::vector<Frame> frames_{};
	/// Scratch buckets of the targets of one symbol post by their level, kept empty between uses.
	std::vector<std::vector<State>> targets_by_level_;
	bool cut_off_{false};
};
} // namespace

std::set<Word> Nft::get_words(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	std::set<Word> result;
	const FinalDistances final_distances{get_final_distances(*this)};
	WordSearch search{*this, final_distances, max_length, jump_mode, std::nullopt};
	while (const Word* word{search.next()}) { result.insert(*word); }
	return result;
}

#if MATA_HAS_GENERATOR_SUPPORT
MATA_GENERATOR_COROUTINE_BEGIN
std::generator<Word> Nft::get_words_lazy(const std::optional<size_t> max_length, const JumpMode jump_mode) const {
	// A plain depth-first search could descend into an infinite branch forever and never yield the words beside it,
	//  so the words are searched by increasing length (iterative deepening), each length in its own bounded search.
	const FinalDistances final_distances{get_final_distances(*this)};
	for (size_t length{0};; ++length) {
		WordSearch search{*this, final_distances, max_length, jump_mode, length};
		while (const Word* word{search.next()}) { co_yield *word; }
		if (!search.cut_off()) { co_return; }
	}
}
MATA_GENERATOR_COROUTINE_END
#endif // MATA_HAS_GENERATOR_SUPPORT
