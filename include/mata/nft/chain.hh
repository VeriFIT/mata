/** @file
 * @brief Lazy composition and application of chains of two-tape NFTs.
 */

#ifndef MATA_NFT_CHAIN_HH
#define MATA_NFT_CHAIN_HH

#include <span>

#include "mata/nft/nft.hh"

namespace mata::nft {

/**
 * @brief Compose tape 1 of each NFT in @p chain with tape 0 of its successor.
 *
 * The result is a trimmed two-tape NFT over the first input and last output. Internal tapes match by symbol value
 * and are projected out. The chain is folded from the left, trimming after every step, and every step pairs whole
 * transducer transitions, so no intermediate result keeps the synchronized tape. Only the tape relation is
 * specified, not the placement of @c EPSILON in its interleaving.
 *
 * @throws std::invalid_argument If @p chain is empty or any operand is not a well-formed two-tape NFT, contains
 *  @c DONT_CARE, or skips a tape (including on @c EPSILON). Single-tape @c EPSILON steps are allowed on either tape.
 */
Nft compose_chain(std::span<const Nft> chain);

/**
 * @brief Return the trimmed one-tape NFT of outputs of @p chain on @p input.
 *
 * Applies the operands to the word one by one, keeping only the trimmed image after each, so no step explores
 * transitions the word cannot reach and no relation is built. @c EPSILON in the word denotes the empty word.
 *
 * @throws std::invalid_argument Under the same conditions as @c compose_chain(), or if @p input contains @c DONT_CARE.
 */
Nft apply_chain(std::span<const Nft> chain, const Word& input);

} // namespace mata::nft

#endif // MATA_NFT_CHAIN_HH
