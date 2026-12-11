/** @file
 * @brief Concrete algorithms on interval NFTs, mirroring @c mata::nft::algorithms.
 *
 * Operations widen their operands with @c NftIntv::to_nft() unless documented as native, run the existing NFT
 * algorithm and
 * merges the transitions of its result with @c NftIntv::from_nft(). Widening is exact: in particular, a RepeatSymbol
 * jump keeps its copies correlated even when an algorithm introduces intermediate states. This fallback can be large
 * for wide intervals. State relations, state maps and synchronization schedules pass through unchanged.
 */

#ifndef MATA_NFTINTV_ALGORITHMS_HH
#define MATA_NFTINTV_ALGORITHMS_HH

#include "mata/nft/algorithms.hh"
#include "mata/nftintv/nftintv.hh"
#include "mata/simlib/util/binary_relation.hh"

#include <functional>
#include <optional>
#include <span>
#include <unordered_map>

namespace mata::nftintv::algorithms {

using nft::CompositionNormalization;
using nft::algorithms::CompositionSchedule;

/// Brzozowski minimization (revert, determinize, revert, determinize), through an alphabet partition.
NftIntv minimize_brzozowski(const NftIntv& aut);

/**
 * @brief Complement by determinization and completion over @p symbols, through an alphabet partition.
 * @param[in] symbols Complement alphabet; empty means the symbols used by @p aut. DONT_CARE and EPSILON singletons
 *  retain their NFT meanings.
 * @throws std::runtime_error If @p minimize_during_determinization is true, as in the NFT algorithm.
 */
NftIntv complement_classical(
	const NftIntv& aut, std::span<const Interval> symbols, bool minimize_during_determinization = false
);

/**
 * @brief Inclusion by complementation and intersection, through an alphabet partition.
 * @param[in] alphabet Alphabet replacing DONT_CARE; empty means the concrete symbols used by the operands. Special
 *  singletons in a nonempty alphabet are passed unchanged to the NFT algorithm.
 * @param[out] cex A concrete counterexample when inclusion fails; each symbol belongs to the corresponding widened
 *  label of @p smaller. No interval is expanded merely to construct this word.
 */
bool is_included_naive(
	const NftIntv& smaller,
	const NftIntv& bigger,
	std::span<const Interval> alphabet = {},
	Run* cex = nullptr,
	JumpMode jump_mode = JumpMode::RepeatSymbol
);

/// Antichain inclusion with the same alphabet, counterexample and jump-mode conventions as @c is_included_naive().
bool is_included_antichains(
	const NftIntv& smaller,
	const NftIntv& bigger,
	std::span<const Interval> alphabet = {},
	Run* cex = nullptr,
	JumpMode jump_mode = JumpMode::RepeatSymbol
);

/// Eagerly unwound antichain inclusion, the reference of @c is_included_antichains(), through an alphabet partition.
bool is_included_antichains_unwound(
	const NftIntv& smaller,
	const NftIntv& bigger,
	std::span<const Interval> alphabet = {},
	Run* cex = nullptr,
	JumpMode jump_mode = JumpMode::RepeatSymbol
);

/**
 * @brief Universality by classical complementation and emptiness, through an alphabet partition.
 *
 * This is the semantic body of the NFT declaration, whose own definition is behind @c MATA_NFT_NOT_IMPLEMENTED.
 * @param[in] alphabet Alphabet of the check; empty means the symbols used by @p aut.
 * @param[out] cex A concrete rejected word when the automaton is not universal.
 */
bool is_universal_naive(const NftIntv& aut, std::span<const Interval> alphabet, Run* cex);

/// Universality by the antichain subset construction; empty @p alphabet means the symbols used by @p aut.
bool is_universal_antichains(const NftIntv& aut, std::span<const Interval> alphabet, Run* cex);

/// The state relation selected by @p params, computed on the alphabet-partitioned automaton.
Simlib::Util::BinaryRelation compute_relation(
	const NftIntv& aut, const ParameterMap& params = {{"relation", "simulation"}, {"direction", "forward"}}
);

/**
 * @brief Product of @p lhs and @p rhs with final states selected by @p final_condition, natively on intervals.
 *
 * The final condition sees original operand states, and @p product_map maps their reachable non-pending pairs.
 * Non-default auxiliary-state boundaries use exact widening. The result is language-equivalent to the widened product,
 * with possibly fewer states because jump regions become one interval transition. DONT_CARE does not match EPSILON.
 */
NftIntv product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	std::unordered_map<std::pair<State, State>, State, mata::utils::PairHash<State, State>>* product_map = nullptr,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	State lhs_first_aux_state = Limits::max_state,
	State rhs_first_aux_state = Limits::max_state
);

/// Product used by general composition, where DONT_CARE also matches EPSILON, through exact widening.
NftIntv composition_product(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const std::function<bool(State, State)>& final_condition,
	JumpMode jump_mode,
	State lhs_first_aux_state,
	State rhs_first_aux_state
);

/**
 * @brief Concatenate through one @p epsilon transition per level, built directly on the interval posts.
 *
 * With @p use_epsilon false, the NFT algorithm removes transitions over @p epsilon and inherits its jump restrictions.
 * The renaming maps refer to the original operand states.
 */
NftIntv concatenate_eps(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// @c concatenate_eps() consuming @p lhs, which is left valid and empty. Aliased operands are handled explicitly.
NftIntv concatenate_eps(
	NftIntv&& lhs,
	const NftIntv& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// Consuming overload leaving both operands valid and empty; aliased operands are handled explicitly.
NftIntv concatenate_eps(
	NftIntv&& lhs,
	NftIntv&& rhs,
	const Symbol& epsilon,
	bool use_epsilon = false,
	StateRenaming* lhs_state_renaming = nullptr,
	StateRenaming* rhs_state_renaming = nullptr
);

/// General composition aligned by @c CompositionSchedule, through exact widening; normalization is passed
/// unchanged.
NftIntv compose_general(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	bool project_out_sync_levels = true,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/// The insertion/product/projection reference pipeline of general composition, through exact widening.
NftIntv compose_general_reference(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	bool project_out_sync_levels = true,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/// Direct general composition, or @c std::nullopt outside the NFT algorithm's domain, through exact widening.
std::optional<NftIntv> compose_general_direct(
	const NftIntv& lhs,
	const NftIntv& rhs,
	const utils::OrdVector<Level>& lhs_sync_levels,
	const utils::OrdVector<Level>& rhs_sync_levels,
	bool project_out_sync_levels = true,
	JumpMode jump_mode = JumpMode::RepeatSymbol,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/// Fast single-synchronization-level composition natively on interval posts. Jumped operands and generated-state
/// normalization use exact widening; plain operands preserve lazy states and interval labels throughout.
NftIntv compose_fast(
	const NftIntv& lhs,
	const NftIntv& rhs,
	Level lhs_sync_level,
	Level rhs_sync_level,
	bool project_out_sync_levels,
	JumpMode jump_mode,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/// Native fast composition with @c JumpMode::NoJump and the NFT algorithm's transition-shape preconditions;
/// generated-state normalization uses exact widening.
NftIntv compose_fast_no_jump(
	const NftIntv& lhs,
	const NftIntv& rhs,
	Level lhs_sync_level = 1,
	Level rhs_sync_level = 0,
	bool project_out_sync_levels = true,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

/**
 * @brief Native single-synchronization-level @c JumpMode::RepeatSymbol composition of operands whose jumps are
 *  two-level identities, without enumerating the symbols of any interval.
 *
 * Each operand has one level, or two levels and only edges from level 0 to 1, edges from level 1 to 0, and jumps
 * from level 0 to level 0 (`[a,b]` reads one `x` on both levels; EPSILON reads EPSILON on both); no label holds
 * @c DONT_CARE. The synchronization levels are `(1, 0)`, `(0, 1)` or `(0, 0)`. The result has the tuples of
 * @c mata::nft::algorithms::compose_general() on the widened operands with their jumps unwound; a jump meeting an
 * edge synchronizes on the overlap of the labels and stays a jump over the levels that keep its symbol.
 *
 * @return @c std::nullopt outside that domain; when neither operand has a jump over ordinary symbols, which
 *  @c compose() leaves to the fast composition as @c mata::nft does; and for kept `(0, 0)` synchronization of
 *  two-level operands when the rhs has a symbol jump: its copies would sit on non-adjacent levels, around the lhs
 *  free level.
 * @throws std::invalid_argument When a synchronization level is out of range or no level would remain.
 */
std::optional<NftIntv> compose_identity_jumps(
	const NftIntv& lhs,
	const NftIntv& rhs,
	Level lhs_sync_level = 1,
	Level rhs_sync_level = 0,
	bool project_out_sync_levels = true,
	CompositionNormalization normalization = CompositionNormalization::Auto
);

} // namespace mata::nftintv::algorithms

#endif // MATA_NFTINTV_ALGORITHMS_HH
