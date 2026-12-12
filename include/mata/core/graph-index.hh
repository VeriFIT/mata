/** @file
 * @brief A shared CSR (compressed sparse row) index of a transition relation, built once and reused by analyses.
 */

#ifndef MATA_CORE_GRAPH_INDEX_HH
#define MATA_CORE_GRAPH_INDEX_HH

#include <algorithm>
#include <cstddef>
#include <limits>
#include <ranges>
#include <span>
#include <vector>

#include "concepts.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::internal {

/**
 * @brief Feature flags selecting which arrays @ref GraphIndex builds.
 *
 * A one-shot caller pays only for the views it reads: each flag adds the arrays of that view and nothing else.
 *  Flags combine with bitwise or.
 */
enum class GraphFeature : unsigned {
	/// Predecessor lists: `incoming_offsets`/`incoming_sources`, grouped by target. Keys are not stored.
	Incoming = 1u << 0,
	/// Successor lists: `outgoing_offsets`/`outgoing_targets`, grouped by source. Keys are not stored.
	Outgoing = 1u << 1,
	/// The sorted, unique keys used on any transition, in `used_keys`.
	UsedKeys = 1u << 2,
};

constexpr GraphFeature operator|(const GraphFeature a, const GraphFeature b) {
	return static_cast<GraphFeature>(static_cast<unsigned>(a) | static_cast<unsigned>(b));
}
constexpr GraphFeature operator&(const GraphFeature a, const GraphFeature b) {
	return static_cast<GraphFeature>(static_cast<unsigned>(a) & static_cast<unsigned>(b));
}
constexpr bool has_feature(const GraphFeature set, const GraphFeature flag) {
	return static_cast<unsigned>(set & flag) != 0;
}

/**
 * @brief An immutable CSR index of a transition relation, holding the views selected by @ref GraphFeature.
 *
 * Analyses that need a forward or backward traversal of the same relation otherwise each rebuild their own index on
 *  every call. Building the needed views once and passing them along removes that repeated setup when a caller runs
 *  several analyses on a relation that does not change in between.
 *
 * Validity: the index is a snapshot of the relation it was built from. It is valid only while that relation is
 *  unchanged; any mutation of the source relation invalidates it. The caller owns that guarantee, exactly as with the
 *  predecessor index it generalizes. There is no internal epoch tracking.
 *
 * Edge counts can exceed what a @c State holds, so offsets are @c size_t even when states are narrower.
 *
 * @tparam State The state type of the relation.
 * @tparam Key The transition key (symbol) type; stored only when @ref GraphFeature::UsedKeys is requested.
 */
template <typename State, typename Key> struct GraphIndex {
	/// Start of the predecessor slice of each state; one element longer than the number of indexed states.
	///  Present only when @ref GraphFeature::Incoming was requested.
	std::vector<size_t> incoming_offsets{};
	/// Sources of all indexed transitions, grouped by their target state.
	std::vector<State> incoming_sources{};
	/// Start of the successor slice of each state; one element longer than the number of indexed states.
	///  Present only when @ref GraphFeature::Outgoing was requested.
	std::vector<size_t> outgoing_offsets{};
	/// Targets of all indexed transitions, grouped by their source state.
	std::vector<State> outgoing_targets{};
	/// The sorted, unique keys used on any transition. Present only when @ref GraphFeature::UsedKeys was requested.
	utils::OrdVector<Key> used_keys{};

	/// The predecessors of @p target: which states have a transition into it. Requires @ref GraphFeature::Incoming.
	std::span<const State> predecessors(const State target) const {
		return {
			incoming_sources.data() + incoming_offsets[target], incoming_offsets[target + 1] - incoming_offsets[target]
		};
	}

	/// The successors of @p source: which states it has a transition to. Requires @ref GraphFeature::Outgoing.
	std::span<const State> successors(const State source) const {
		return {
			outgoing_targets.data() + outgoing_offsets[source], outgoing_offsets[source + 1] - outgoing_offsets[source]
		};
	}
};

/**
 * @brief Build the CSR views of @p delta selected by @p features, over @p num_of_states states.
 *
 * Only transitions leaving a state selected by @p source_filter are indexed (all of them without a filter); the others
 *  are skipped both when counting and when filling, so each view costs exactly one entry per kept transition. Each
 *  requested view is built in count, prefix-sum and fill passes with exact allocation.
 *
 * @param[in] delta Transition relation to index. All its target states have to be smaller than @p num_of_states.
 * @param[in] num_of_states Number of states to index.
 * @param[in] features The views to build.
 * @param[in] source_filter Optional bool array selecting the sources whose outgoing transitions are indexed.
 */
template <DeltaLike D>
GraphIndex<typename D::State, typename D::template Key<0>> build_graph_index(
	const D& delta,
	const size_t num_of_states,
	const GraphFeature features,
	const BoolVector* const source_filter = nullptr
) {
	using State = typename D::State;
	using Key = typename D::template Key<0>;
	GraphIndex<State, Key> index{};
	const size_t num_of_delta_states{std::min(num_of_states, static_cast<size_t>(delta.num_of_states()))};
	const auto kept = [&](const State source) { return source_filter == nullptr || (*source_filter)[source]; };
	const bool want_incoming{has_feature(features, GraphFeature::Incoming)};
	const bool want_outgoing{has_feature(features, GraphFeature::Outgoing)};
	const bool want_keys{has_feature(features, GraphFeature::UsedKeys)};

	if (want_incoming) { index.incoming_offsets.assign(num_of_states + 1, 0); }
	if (want_outgoing) { index.outgoing_offsets.assign(num_of_states + 1, 0); }

	// Count the kept transitions into each offset of the following state, and collect the used keys.
	for (State source{0}; source < num_of_delta_states; ++source) {
		if (!kept(source)) { continue; }
		if (want_outgoing) {
			delta.for_each_successor(source, [&](const typename D::Target& target) {
				MATA_ASSERT(D::state_of(target) < num_of_states);
				(void) target;
				++index.outgoing_offsets[static_cast<size_t>(source) + 1];
			});
		}
		if (want_incoming) {
			delta.for_each_successor(source, [&](const typename D::Target& target) {
				++index.incoming_offsets[D::state_of(target) + 1];
			});
		}
		if (want_keys) {
			for (const auto& entry : delta[source]) { index.used_keys.insert(entry.key()); }
		}
	}
	// Prefix sums turn the counts into the start of the slice of each state.
	if (want_incoming) {
		for (size_t state{0}; state < num_of_states; ++state) {
			index.incoming_offsets[state + 1] += index.incoming_offsets[state];
		}
		index.incoming_sources.resize(index.incoming_offsets.back());
	}
	if (want_outgoing) {
		for (size_t state{0}; state < num_of_states; ++state) {
			index.outgoing_offsets[state + 1] += index.outgoing_offsets[state];
		}
		index.outgoing_targets.resize(index.outgoing_offsets.back());
	}

	// Scatter the endpoints into their slices.
	std::vector<size_t> incoming_cursors{};
	if (want_incoming) {
		incoming_cursors.assign(index.incoming_offsets.begin(), std::prev(index.incoming_offsets.end()));
	}
	std::vector<size_t> outgoing_cursors{};
	if (want_outgoing) {
		outgoing_cursors.assign(index.outgoing_offsets.begin(), std::prev(index.outgoing_offsets.end()));
	}
	for (State source{0}; source < num_of_delta_states; ++source) {
		if (!kept(source)) { continue; }
		delta.for_each_successor(source, [&](const typename D::Target& target) {
			const State target_state{D::state_of(target)};
			if (want_incoming) { index.incoming_sources[incoming_cursors[target_state]++] = source; }
			if (want_outgoing) { index.outgoing_targets[outgoing_cursors[source]++] = target_state; }
		});
	}
	// Each slice has to be filled exactly up to the start of the next one.
	if (want_incoming) {
		MATA_ASSERT(std::ranges::equal(incoming_cursors, std::span<const size_t>{index.incoming_offsets}.subspan(1)));
	}
	if (want_outgoing) {
		MATA_ASSERT(std::ranges::equal(outgoing_cursors, std::span<const size_t>{index.outgoing_offsets}.subspan(1)));
	}
	return index;
}

} // namespace mata::internal.

#endif // MATA_CORE_GRAPH_INDEX_HH
