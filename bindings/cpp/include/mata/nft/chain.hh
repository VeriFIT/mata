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
 * transducer transitions, so no intermediate result keeps the synchronized tape. Operands and intermediate results
 * are minimized as @c ChainMinimization::Auto says. Only the tape relation is specified, not the placement of
 * @c EPSILON in its interleaving. A jump of an operand (a transition skipping a tape, also on @c EPSILON) is read
 * as @c JumpMode::RepeatSymbol: its symbol on both tapes.
 *
 * @throws std::invalid_argument If @p chain is empty or any operand is not a well-formed two-tape NFT or contains
 *  @c DONT_CARE.
 */
Nft compose_chain(std::span<const Nft> chain);

/// How @c compose_chain() treats the operands and the intermediate results before composing them.
enum class ChainMinimization {
	None, ///< Compose them as they are.
	/// Replace one by its minimal automaton when that is smaller and its subset construction stays small; give up
	///  early on one whose subset construction grows, so the overhead stays bounded. Unless both operands of a
	///  composition are nondeterministic, compose them as they are first, and minimize them only once their product
	///  has more transitions than they have together.
	Auto,
	Always, ///< Replace each by its minimal automaton, which can blow up exponentially.
};

/**
 * @brief Compose the chain as @c compose_chain(std::span<const Nft>), minimizing the operands and the intermediate
 *  results (not the final result) as @p minimization says instead.
 *
 * A deterministic minimal operand keeps the composition from multiplying equivalent branches, which can make a long
 *  chain orders of magnitude faster.
 *
 * @throws std::invalid_argument Under the same conditions as @c compose_chain(std::span<const Nft>).
 */
Nft compose_chain(std::span<const Nft> chain, ChainMinimization minimization);

/**
 * @brief Whether the composition of @p chain is empty, decided by an on-the-fly search that stops at the first
 *  accepting tuple, without building the intermediate relations.
 *
 * A move starts with a pair arc of one operand; each non-EPSILON output is read by a pair arc of the next operand.
 *  A tuple whose components are all final is accepting. Only a long search looks for the useless states of the
 *  operands, to skip them. A budgeted search falls back to the eager composition, so every chain is answered.
 *
 * @throws std::invalid_argument Under the same conditions as @c compose_chain(std::span<const Nft>).
 */
bool is_compose_chain_lang_empty(std::span<const Nft> chain);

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
