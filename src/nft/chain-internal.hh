/** @file
 * @brief Two-operand entry to the chain composer; not installed.
 */

#ifndef MATA_SRC_NFT_CHAIN_INTERNAL_HH_
#define MATA_SRC_NFT_CHAIN_INTERNAL_HH_

#include "mata/nft/nft.hh"

namespace mata::nft::detail {

/// Trimmed composition projecting out levels (1, 0). Both operands must be valid two-tape NFTs with no DONT_CARE
/// and every transition, including EPSILON, must change levels.
Nft compose_pair(const Nft& lhs, const Nft& rhs);

} // namespace mata::nft::detail

#endif // MATA_SRC_NFT_CHAIN_INTERNAL_HH_
