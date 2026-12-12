/** @file
 * @brief A shared CSR (compressed sparse row) index of a transition relation, built once and reused by analyses.
 */

#ifndef MATA_CORE_GRAPH_INDEX_HH
#define MATA_CORE_GRAPH_INDEX_HH

#include <algorithm>
#include <cstddef>
#include <limits>
#include <span>
#include <stdexcept>
#include <utility>
#include <vector>

#include "mata/core/concepts.hh"
#include "mata/utils/assert.hh"
#include "mata/utils/ord-vector.hh"
#include "mata/utils/utils.hh"

namespace mata::internal {

/// Label-free incoming CSR, also usable on unkeyed relations.
template <typename State> struct PredecessorIndex {
	std::vector<size_t> offsets{};
	std::vector<State> sources{};

	std::span<const State> predecessors(const size_t target) const {
		return std::span<const State>{sources}.subspan(offsets[target], offsets[target + 1] - offsets[target]);
	}
};

/// Turn degrees in slots 1..n into write cursors. Filling advances each cursor to the end of its row,
///  leaving the CSR offsets in place without a second O(n) array.
inline size_t prepare_cursors(std::vector<size_t>& offsets) {
	size_t total{0};
	for (size_t i{1}; i < offsets.size(); ++i) {
		const size_t degree{std::exchange(offsets[i], total)};
		if (degree > std::numeric_limits<size_t>::max() - total) [[unlikely]] {
			throw std::length_error("mata: graph index too large");
		}
		total += degree;
	}
	return total;
}

/// Count and scatter in source order. Trim can skip unreachable sources in both passes.
template <DeltaLike D, typename Filter = std::nullptr_t>
PredecessorIndex<typename D::State>
	build_predecessor_index(const D& delta, const size_t num_of_states, const Filter source_filter = nullptr) {
	using State = typename D::State;
	PredecessorIndex<State> index;
	if (num_of_states >= index.offsets.max_size()) { throw std::length_error("mata: too many states"); }
	index.offsets.resize(num_of_states + 1);
	const size_t n{std::min(num_of_states, static_cast<size_t>(delta.num_of_states()))};
	const auto visit = [&](auto&& fn) {
		for (State source{0}; source < n; ++source) {
			// Keep the unfiltered instantiation branch-free even when the builder is not inlined.
			if constexpr (!std::same_as<Filter, std::nullptr_t>) {
				if (source_filter && !(*source_filter)[source]) { continue; }
			}
			delta.for_each_successor(source, [&](const typename D::Target& target) {
				fn(source, static_cast<size_t>(D::state_of(target)));
			});
		}
	};
	visit([&](State, const size_t target) {
		if (target >= num_of_states) [[unlikely]] { throw std::out_of_range("mata: target outside graph index"); }
		++index.offsets[target + 1];
	});
	index.sources.resize(prepare_cursors(index.offsets));
	visit([&](const State source, const size_t target) { index.sources[index.offsets[target + 1]++] = source; });
	MATA_ASSERT(index.offsets.back() == index.sources.size());
	return index;
}

enum class GraphFeature : unsigned {
	Incoming = 1u << 0,
	Outgoing = 1u << 1,
	UsedKeys = 1u << 2,
};

constexpr GraphFeature operator|(const GraphFeature a, const GraphFeature b) {
	return static_cast<GraphFeature>(static_cast<unsigned>(a) | static_cast<unsigned>(b));
}

constexpr bool has_feature(const GraphFeature set, const GraphFeature flag) {
	return (static_cast<unsigned>(set) & static_cast<unsigned>(flag)) != 0;
}

/// A snapshot of a single-key delta. Outgoing positions are transition IDs in delta iteration order.
///  Only AnalysisContext may extend an existing snapshot, after checking the source epoch.
template <typename D> class GraphIndex {
	using State = typename D::State;
	using Key = typename D::template Key<0>;
	static_assert(D::key_arity == 1);

	GraphFeature features_{};
	PredecessorIndex<State> incoming_{};
	std::vector<size_t> outgoing_offsets_{};
	std::vector<State> outgoing_targets_{};
	std::vector<Key> outgoing_keys_{};
	utils::OrdVector<Key> used_keys_{};

	template <typename> friend class AnalysisContext;

	void extend(const D& delta, const size_t n, const GraphFeature features, const BoolVector* const filter) {
		if (has_feature(features, GraphFeature::Incoming) && !has(GraphFeature::Incoming)) {
			incoming_ = filter ? build_predecessor_index(delta, n, filter) : build_predecessor_index(delta, n);
		}
		const bool outgoing{has_feature(features, GraphFeature::Outgoing) && !has(GraphFeature::Outgoing)};
		const bool need_keys{has_feature(features, GraphFeature::UsedKeys) && !has(GraphFeature::UsedKeys)};
		const bool keys{need_keys && (filter || n < delta.num_of_states())};
		// The uncached collector is also safe during edits through mutable_state_post().
		if (need_keys && !keys) { used_keys_ = delta.get_used_keys_vec(); }
		if (outgoing || keys) {
			std::vector<Key> symbols;
			if (outgoing) {
				if (n >= outgoing_offsets_.max_size()) { throw std::length_error("mata: too many states"); }
				outgoing_offsets_.assign(n + 1, 0);
			}
			const size_t limit{std::min(n, static_cast<size_t>(delta.num_of_states()))};
			for (State source{0}; source < limit; ++source) {
				if (filter && !(*filter)[source]) { continue; }
				for (const auto& entry : delta[source]) {
					if (keys) { symbols.push_back(entry.key()); }
					if (outgoing) { outgoing_offsets_[static_cast<size_t>(source) + 1] += entry.targets.size(); }
				}
			}
			if (keys) {
				utils::sort_and_rmdupl(symbols);
				symbols.shrink_to_fit();
				used_keys_ = utils::OrdVector<Key>(utils::sorted_unique, std::move(symbols));
			}
			if (outgoing) {
				const size_t count{prepare_cursors(outgoing_offsets_)};
				outgoing_targets_.resize(count);
				outgoing_keys_.resize(count);
				for (State source{0}; source < limit; ++source) {
					if (filter && !(*filter)[source]) { continue; }
					size_t& cursor{outgoing_offsets_[static_cast<size_t>(source) + 1]};
					delta.for_each_move(source, [&](const Key key, const typename D::Target& target) {
						const State state{D::state_of(target)};
						if (state >= n) [[unlikely]] { throw std::out_of_range("mata: target outside graph index"); }
						outgoing_targets_[cursor] = state;
						outgoing_keys_[cursor++] = key;
					});
				}
			}
		}
		features_ = features_ | features;
	}

  public:
	GraphIndex(const D& delta, const size_t n, const GraphFeature features, const BoolVector* filter = nullptr) {
		extend(delta, n, features, filter);
	}

	bool has(const GraphFeature feature) const { return (features_ | feature) == features_; }
	const PredecessorIndex<State>& incoming() const { return incoming_; }
	const utils::OrdVector<Key>& used_keys() const { return used_keys_; }

	std::span<const State> successors(const size_t source) const {
		return std::span<const State>{outgoing_targets_}.subspan(
			outgoing_offsets_[source], outgoing_offsets_[source + 1] - outgoing_offsets_[source]
		);
	}
	std::span<const Key> outgoing_keys(const size_t source) const {
		return std::span<const Key>{outgoing_keys_}.subspan(
			outgoing_offsets_[source], outgoing_offsets_[source + 1] - outgoing_offsets_[source]
		);
	}

	size_t retained_bytes() const {
		return (incoming_.offsets.capacity() + outgoing_offsets_.capacity()) * sizeof(size_t) +
			   (incoming_.sources.capacity() + outgoing_targets_.capacity()) * sizeof(State) +
			   (outgoing_keys_.capacity() + used_keys_.to_vector().capacity()) * sizeof(Key);
	}
};

} // namespace mata::internal.

#endif // MATA_CORE_GRAPH_INDEX_HH
