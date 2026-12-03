/** @file
 * @brief Helpers shared between the interval NFT sources; not installed.
 */

#ifndef MATA_SRC_NFTINTV_NFTINTV_INTERNAL_HH_
#define MATA_SRC_NFTINTV_NFTINTV_INTERNAL_HH_

#include "mata/nftintv/delta.hh"
#include "mata/nftintv/types.hh"

#include <span>

namespace mata::nftintv::internal {

/// A transition `[lo, hi] -> target` out of a post being built.
struct LabelledTarget {
	Symbol lo;
	Symbol hi;
	State target;
};

/// The canonical post of the transitions @p labelled_targets, given in any order, overlapping or repeated.
IntervalPost post_of(std::span<const LabelledTarget> labelled_targets);

/// Reusable buffers for @c post_of(), so a caller building many posts allocates no event scratch per post.
struct PostBuffers {
	struct Event {
		uint64_t position;
		bool entering;
		State target;
	};
	std::vector<Event> events{};
	std::vector<State> active{};
};
IntervalPost post_of(std::span<const LabelledTarget> labelled_targets, PostBuffers& buffers);

/// The canonical post of sorted, wholly singleton @p labelled_targets. @see post_of().
IntervalPost singleton_post_of(const std::span<const LabelledTarget> labelled_targets, PostBuffers& buffers);

/// Appends the posts of @p appended, with every state shifted by @p offset, after the first @p offset posts of
///  @p delta, which has no more posts than that. @p appended must not be @p delta.
void append_shifted(Delta& delta, const Delta& appended, State offset);

} // namespace mata::nftintv::internal

#endif // MATA_SRC_NFTINTV_NFTINTV_INTERNAL_HH_
