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

} // namespace mata::internal.

#endif // MATA_CORE_GRAPH_INDEX_HH
