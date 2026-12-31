/** @file
 * @brief Helpers shared between the NFT sources; not installed.
 */

#ifndef MATA_SRC_NFT_NFT_INTERNAL_HH_
#define MATA_SRC_NFT_NFT_INTERNAL_HH_

#include "../ffi/bridge/compose.hh"
#include "../ffi/bridge/nft.hh"
#include "../ffi/check.hh"
#include "../ffi/results.hh"
#include "mata/nft/nft.hh"
#include "mata/nft/types.hh"

#include <cstddef>
#include <optional>
#include <string_view>
#include <vector>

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

/// Removes the states that are on no accepting run.
/// @param state_renaming Gets the new numbers of the others unless it is null.
template <typename Transducer> Transducer& trim(Transducer& nft, StateRenaming* const state_renaming) {
	if (state_renaming == nullptr) {
		ffi::check(ffi::nft_trim(nft));
	} else {
		std::vector<State> old_states{};
		ffi::check(ffi::nft_trim_renaming(nft, old_states));
		mata::internal::rename_from(old_states, *state_renaming);
	}
	return nft;
}

/// Composes two transducers in one way, without their alphabets. Errors name @p caller.
/// @return Nothing if @p way does not cover the transducers, which can be only for @c Direct and @c Identities.
template <typename Transducer>
std::optional<Transducer> compose_in_way(
	const ffi::CompositionWay way,
	const std::string_view caller,
	const Transducer& lhs,
	const Transducer& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	const bool project_out_sync_levels,
	const JumpMode jump_mode,
	const CompositionNormalization normalization
) {
	const ffi::Composition composition{
		.levels = {lhs_sync_levels, rhs_sync_levels, !project_out_sync_levels},
		.jumps = jump_mode,
		.normalization = normalization,
		.way = way
	};

	std::optional<Transducer> composed{Transducer{}};
	bool is_composed{false};
	ffi::check(ffi::nft_compose(lhs, rhs, composition, caller, *composed, is_composed));
	if (!is_composed) { composed.reset(); }
	return composed;
}

/// The way that @p composition_mode chooses for transducers with @p num_of_sync_levels common levels.
ffi::CompositionWay way_of(CompositionMode composition_mode, JumpMode jump_mode, size_t num_of_sync_levels);

} // namespace mata::nft::internal

#endif // MATA_SRC_NFT_NFT_INTERNAL_HH_
