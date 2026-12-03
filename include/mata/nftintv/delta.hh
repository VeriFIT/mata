/** @file
 * @brief Transition relation of an interval NFT.
 */

#ifndef MATA_NFTINTV_DELTA_HH
#define MATA_NFTINTV_DELTA_HH

#include "mata/nfaintv/delta.hh"
#include "mata/nftintv/types.hh"

namespace mata::nftintv {

/// The per-level transition relation; levels on its source and target states give each edge its NFT meaning.
using Delta = nfaintv::Delta;

using IntervalPost = nfaintv::IntervalPost;
using IntervalTransition = nfaintv::IntervalTransition;

} // namespace mata::nftintv

#endif // MATA_NFTINTV_DELTA_HH
