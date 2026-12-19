/** @file
 * @brief Free operations on interval NFTs.
 */

#ifndef MATA_NFTINTV_OPERATIONS_HH
#define MATA_NFTINTV_OPERATIONS_HH

#include "mata/nftintv/nftintv.hh"
#include "mata/subset-map.hh"

#include <optional>
#include <ostream>
#include <span>
#include <unordered_map>
#include <vector>

namespace mata::nftintv {

using nft::CompositionMode;
using nft::CompositionNormalization;

/**
 * @name Operations
 *
 * Except where noted otherwise, these operations exactly widen their operands with @c NftIntv::to_nft(), run the
 * corresponding @c mata::nft operation, and merge the result with @c NftIntv::from_nft(). Widening keeps jumps as
 * jumps, so operations which introduce states inside a jump preserve the correlated-copy semantics of an interval
 * jump. An empty alphabet span means the ordinary symbols used by the operands. Counterexample runs returned by the
 * underlying operation already contain concrete symbols and are passed through unchanged.
 */
///@{

/// Nondeterministic union, without adding epsilon transitions. See @c mata::nft::union_nondet(). Symbol-blind: the
///  relations are shifted and appended without widening.
NftIntv union_nondet(const NftIntv& lhs, const NftIntv& rhs);
/// Union consuming @p lhs, which is left valid and empty. Aliased operands are copied before either is cleared.
NftIntv union_nondet(NftIntv&& lhs, const NftIntv& rhs);
/// Union consuming both operands, which are left valid and empty. Aliased operands are copied before being cleared.
NftIntv union_nondet(NftIntv&& lhs, NftIntv&& rhs);

/**
 * @brief Product intersection. See @c mata::nft::intersection().
 *
 * The operands must have the same number of levels. The interval product avoids mata's pending-symbol states where
 * possible and is language-equivalent to the widened product, not necessarily structurally identical. @p prod_map maps
 * reachable non-pending pairs of original states. Non-default auxiliary-state boundaries use exact widening.
 */
NftIntv intersection(
	const NftIntv& lhs,
	const NftIntv& rhs,
	std::unordered_map<std::pair<State, State>, State, utils::PairHash<State, State>>* prod_map = nullptr,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	State lhs_first_aux_state = Limits::max_state,
	State rhs_first_aux_state = Limits::max_state
);

/**
 * @brief Compose @p lhs and @p rhs on the supplied synchronization levels. See @c mata::nft::compose().
 *
 * The synchronization-level vectors must be nonempty, equally long and strictly increasing, every level must be in
 * range, and at least one level must remain. Other mode-specific restrictions are those of @c mata::nft::compose().
 * Under @c CompositionMode::Auto and @c JumpMode::RepeatSymbol, operands with two-level identity jumps compose
 * without widening when @c algorithms::compose_identity_jumps() accepts them.
 */
NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	bool project_out_sync_levels = true,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	CompositionMode composition_mode = CompositionMode::Auto,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/// Single-synchronization-level convenience overload of @c compose().
inline NftIntv compose(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Level lhs_sync_level = 1,
	const Level rhs_sync_level = 0,
	const bool project_out_sync_levels = true,
	const JumpMode jump_mode = JumpMode::RepeatSymbol,
	const CompositionMode composition_mode = CompositionMode::Auto,
	const CompositionNormalization normalization = CompositionNormalization::Auto
) {
	return compose(
		lhs, rhs, utils::OrdVector<Level>{lhs_sync_level}, utils::OrdVector<Level>{rhs_sync_level},
		project_out_sync_levels, jump_mode, composition_mode, normalization
	);
}

/**
 * @brief Concatenate two NFTs, optionally retaining the connecting EPSILON run.
 *
 * The operands must have the same number of levels. With @c use_epsilon false this inherits @c mata::nft's
 * @c remove_epsilon() restriction to inputs without jump transitions.
 */
NftIntv concatenate(
	const NftIntv& lhs,
	const NftIntv& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);
/// Concatenation consuming @p lhs, which is left valid and empty; aliased operands are handled explicitly.
NftIntv concatenate(
	NftIntv&& lhs,
	const NftIntv& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);
/// Concatenation consuming both operands, which are left valid and empty.
NftIntv concatenate(
	NftIntv&& lhs,
	NftIntv&& rhs,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// The @p power-fold concatenation of @p nft_to_concatenate. It inherits concatenation's jump restriction.
NftIntv concatenate_nth_power(NftIntv nft_to_concatenate, unsigned power);

/**
 * @brief Complement over @p alphabet, or over the ordinary used symbols when it is empty.
 *
 * Every supplied interval is widened into the alphabet. As in @c mata::nft::complement(), the input must be a
 * length-preserving NFT without epsilon transitions.
 */
NftIntv complement(
	const NftIntv& aut,
	std::span<const Interval> alphabet = {},
	const ParameterMap& params = {{"algorithm", "classical"}, {"minimize", "false"}}
);

/// Subset construction; @p subset_map refers to the unchanged input state numbering. See @c mata::nft::determinize().
NftIntv determinize(const NftIntv& aut, SubsetMap* subset_map = nullptr);

/// Simulation-based reduction with the same parameters and state renaming as @c mata::nft::reduce().
NftIntv reduce(
	const NftIntv& aut,
	StateRenaming* state_renaming = nullptr,
	const ParameterMap& params = {{"algorithm", "simulation"}}
);

/// Language inclusion. A returned counterexample is a concrete run of @p smaller rejected by @p bigger.
bool is_included(
	const NftIntv& smaller,
	const NftIntv& bigger,
	Run* cex,
	std::span<const Interval> alphabet = {},
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	const ParameterMap& params = {{"algorithm", "antichains"}}
);
/// Language inclusion without requesting a counterexample.
inline bool is_included(
	const NftIntv& smaller,
	const NftIntv& bigger,
	const std::span<const Interval> alphabet = {},
	const JumpMode jump_mode = JumpMode::RepeatSymbol,
	const ParameterMap& params = {{"algorithm", "antichains"}}
) {
	return is_included(smaller, bigger, nullptr, alphabet, jump_mode, params);
}

/// Language equivalence over @p alphabet, or over the used symbols when it is empty.
bool are_equivalent(
	const NftIntv& lhs,
	const NftIntv& rhs,
	std::span<const Interval> alphabet,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	const ParameterMap& params = {{"algorithm", "antichains"}}
);
/// Language equivalence over the symbols used by the operands.
bool are_equivalent(
	const NftIntv& lhs,
	const NftIntv& rhs,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	const ParameterMap& params = {{"algorithm", "antichains"}}
);

/// Reverse every transition and swap initial and final states, preserving the NFT level mapping of @c mata::nft.
NftIntv revert(const NftIntv& aut);

/// Invert the tape order. The layeredness preconditions and exceptions are those of @c mata::nft::invert_levels().
NftIntv invert_levels(const NftIntv& aut, JumpMode jump_mode = JumpMode::RepeatSymbol);

/**
 * @brief Remove simple transitions over @p epsilon.
 * @pre @p aut has no jump transitions, as required by @c mata::nft::remove_epsilon().
 */
NftIntv remove_epsilon(const NftIntv& aut, Symbol epsilon = EPSILON);

/// Project out @p levels_to_project. See @c mata::nft::project_out().
NftIntv project_out(
	const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, JumpMode jump_mode = JumpMode::RepeatSymbol
);
/// Project out @p level_to_project. See @c mata::nft::project_out().
NftIntv project_out(const NftIntv& aut, Level level_to_project, JumpMode jump_mode = JumpMode::RepeatSymbol);
/// Retain only @p levels_to_project. See @c mata::nft::project_to().
NftIntv project_to(
	const NftIntv& aut, const utils::OrdVector<Level>& levels_to_project, JumpMode jump_mode = JumpMode::RepeatSymbol
);
/// Retain only @p level_to_project. See @c mata::nft::project_to().
NftIntv project_to(const NftIntv& aut, Level level_to_project, JumpMode jump_mode = JumpMode::RepeatSymbol);

/**
 * @brief Insert the levels marked true in @p new_levels_mask.
 *
 * Each entry of @p new_level_alphabets is an interval list for one inserted level, in mask order. It replaces the
 * ordinary-Alphabet argument of @c mata::nft::insert_levels(); an empty outer span supplies no alphabet metadata.
 * Interval NFTs do not retain that metadata, but the arguments are accepted to mirror the level-layout API.
 */
NftIntv insert_levels(
	const NftIntv& aut,
	const BoolVector& new_levels_mask,
	std::span<const std::vector<Interval>> new_level_alphabets = {},
	JumpMode jump_mode = JumpMode::RepeatSymbol
);
/// Insert @p new_level, using the intervals of @p new_level_alphabet as its temporary ordinary alphabet description.
NftIntv insert_level(
	const NftIntv& aut,
	Level new_level,
	std::span<const Interval> new_level_alphabet = {},
	JumpMode jump_mode = JumpMode::RepeatSymbol
);

/**
 * @brief Maximal sorted intervals used by the transitions, optionally only on states of @p level.
 *
 * This direct, non-widening query replaces @c create_alphabet() and @c get_symbols_to_work_with(). Explicit DONT_CARE
 * and EPSILON singletons are included and are never merged into neighbouring ordinary intervals.
 */
std::vector<Interval> get_used_intervals(const NftIntv& aut, std::optional<Level> level = std::nullopt);

/// Does the relation contain a cycle consisting solely of explicit EPSILON transitions? Computed directly on intervals.
bool has_epsilon_cycle(const NftIntv& aut);

/// Print @p aut with @c mata::nftintv::print_to_mata().
std::ostream& operator<<(std::ostream& os, const NftIntv& aut);

///@}

} // namespace mata::nftintv

#endif // MATA_NFTINTV_OPERATIONS_HH
