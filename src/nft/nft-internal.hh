/** @file
 * @brief Helpers shared between the NFT sources; not installed.
 */

#ifndef MATA_SRC_NFT_NFT_INTERNAL_HH_
#define MATA_SRC_NFT_NFT_INTERNAL_HH_

#include "mata/nft/nft.hh"

namespace mata::nft::internal {

/**
 * @brief Throw @c std::invalid_argument when the level metadata of @p nft is incomplete or out of range, or when
 *  @p nft is not layered: a transition out of a state with a nonzero level must reach a strictly higher level or
 *  level 0.
 *
 * Operations that interpret transitions through the level vector (jump unwinding, inclusion, equivalence, complement,
 *  universality, level inversion) must not silently treat a transducer with missing or malformed levels as a flat
 *  NFA; that produced wrong answers without any error (#791). A transition to the same or a lower nonzero level has
 *  no reading these operations agree on, and unwinding one from the last level created a state on a level that does
 *  not exist.
 *
 * @param operation Name of the operation, used in the exception message.
 */
void validate_nft_levels(const Nft& nft, const char* operation);

/**
 * @brief Whether unwinding @p nft with @p dont_care_symbol_replacements changes it: a transition does not advance
 *  exactly one level, or a DONT_CARE is spelled out (it is kept only when it is its own sole replacement).
 */
bool unwinding_changes(const Nft& nft, const utils::OrdVector<Symbol>& dont_care_symbol_replacements);

/**
 * @brief The letters of @p symbols: a DONT_CARE next to other symbols stands for any of them and is no letter of its
 *  own, so it is dropped; alone, it is the only letter.
 */
utils::OrdVector<Symbol> letters_of(utils::OrdVector<Symbol> symbols);

/**
 * @brief Lay the levels of @p appended_num_of_states states, taken from @p appended, after the levels of the first
 *  @p num_of_states states in @p levels, as the states of an operand shifted by @p num_of_states.
 *
 * A level vector may miss states past the delta (they are on @c DEFAULT_LEVEL) or hold surplus entries, so both
 *  vectors are cut or padded to their state counts first; appending them as they are misplaces the shifted levels.
 *  @p appended may be @p levels itself.
 */
void append_shifted_levels(Levels& levels, size_t num_of_states, const Levels& appended, size_t appended_num_of_states);

/**
 * @brief The NFT over the transitions of @p flat, a trimmed flattened NFT (one symbol per level), with each state on
 *  the level given by its distance from the initial states modulo @p num_of_levels.
 */
Nft from_flat_by_distance(nfa::Nfa&& flat, size_t num_of_levels);

/// Remove simple epsilon transitions from owned storage, leaving @p aut valid but unspecified.
Nft remove_epsilon_consuming(Nft&& aut, Symbol epsilon);

} // namespace mata::nft::internal

#endif // MATA_SRC_NFT_NFT_INTERNAL_HH_
