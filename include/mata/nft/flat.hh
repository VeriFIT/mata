/**
 * @file flat.hh
 * @brief PROTOTYPE (proto/nft-compose-flat): a flat pair-arc representation of two-level NFTs and a composition that
 *  reads and writes it.
 *
 * A two-level @c Nft spells a transition a:b as two transitions through an intermediate level-1 state. A
 *  @c FlatNft keeps only the level-0 states and gives every state its pair arcs (input, output, target) in one
 *  contiguous range of three parallel arrays, indexed by an offset table (CSR, compressed sparse rows). This is the
 *  representation OpenFst composes on, without its per-state vectors.
 *
 * The composition @c compose() reads the operands as flat ranges sorted by the symbol they synchronize on, uses the
 *  sequence epsilon filter (left-only moves before right-only moves between two synchronized moves), creates result
 *  states in expansion order so that the result arcs are appended in source order with no sorting, and trims the
 *  result.
 */

#ifndef MATA_NFT_FLAT_HH
#define MATA_NFT_FLAT_HH

#include <cstdint>
#include <optional>
#include <vector>

#include "mata/nfa/nfa.hh"
#include "mata/nft/nft.hh"

namespace mata::nft::flat {

/// How the arcs of every state are ordered, so that a composition can merge them on one tape.
enum class ArcOrder : std::uint8_t {
	None, ///< In no particular order.
	ByInput, ///< By (input, output, target).
	ByOutput, ///< By (output, input, target).
	Both, ///< Input and output are equal on every arc (an identity), so the arcs are ordered by either tape.
};

/**
 * @brief A two-level NFT as pair arcs in CSR form.
 *
 * The arcs of state @c s are the positions @c offsets[s] to @c offsets[s+1]-1 of @c input, @c output and @c target.
 *  EPSILON is mata's @c EPSILON on either tape; an arc EPSILON:EPSILON is a move on no tape.
 */
class FlatNft {
  public:
	std::vector<std::uint32_t> offsets{0}; ///< Size num_of_states() + 1.
	std::vector<Symbol> input{};
	std::vector<Symbol> output{};
	std::vector<State> target{};
	std::vector<State> initial{}; ///< Sorted, duplicate-free.
	std::vector<std::uint8_t> final{}; ///< One flag per state.
	ArcOrder order{ArcOrder::None};

	size_t num_of_states() const { return offsets.size() - 1; }
	size_t num_of_arcs() const { return target.size(); }

	/**
	 * @brief Read a two-level @c Nft whose every level-0 state reaches level 0 again in one round: through a level-1
	 *  state, or by an EPSILON transition from level 0 to level 0.
	 *
	 * The flat states are the level-0 states of @p nft, renumbered densely in increasing order. The arcs come out
	 *  ordered @c ArcOrder::ByInput.
	 *
	 * @return @c std::nullopt for any other NFT: another number of levels, a jump, @c DONT_CARE, or a level-1
	 *  state that is initial or final.
	 */
	static std::optional<FlatNft> from_nft(const Nft& nft);

	/// Order the arcs of every state as @p order says (a stable counting-free per-state sort).
	void sort_arcs(ArcOrder order);

	/**
	 * @brief Write the two-level @c Nft: one level-1 state per state and input symbol, and an EPSILON:EPSILON arc as
	 *  an EPSILON transition from level 0 to level 0. Duplicate arcs are dropped.
	 */
	Nft to_nft() const;
};

/// Statistics of the last @c compose() call of this thread, for the prototype's measurements.
struct ComposeStats {
	size_t pairs_created{0}; ///< Result states created before trimming.
	size_t arcs_created{0}; ///< Result arcs created before trimming.
	size_t pairs_kept{0}; ///< Result states after trimming.
};
ComposeStats& last_compose_stats();

/// Options of @c compose().
struct ComposeOptions {
	/// Remove the states that cannot reach a final state. Without it, the result holds every product state reachable
	///  from the initial ones (all of them are reachable by construction).
	bool trim{true};
};

/**
 * @brief Compose @p lhs with @p rhs: the output tape of @p lhs synchronizes with the input tape of @p rhs, the result
 *  relates the inputs of @p lhs with the outputs of @p rhs. Trimmed unless @p options say otherwise.
 *
 * Sorts copies of the operands if they are not in the needed order (@p lhs by output, @p rhs by input). Apart from
 *  that, the work is proportional to the part of the operands that the product reaches.
 */
FlatNft compose(const FlatNft& lhs, const FlatNft& rhs, ComposeOptions options = {});

/// @c compose() of a sequence, left to right.
FlatNft compose(const std::vector<FlatNft>& sequence, ComposeOptions options = {});

/**
 * @brief Convenience: @c FlatNft::from_nft() of both operands, @c compose(), @c FlatNft::to_nft().
 *
 * @return @c std::nullopt if an operand is not supported by @c FlatNft::from_nft().
 */
std::optional<Nft> compose(const Nft& lhs, const Nft& rhs);

/// The identity relation of @p nfa: an arc a:a per transition over a, EPSILON:EPSILON per EPSILON transition.
FlatNft identity(const nfa::Nfa& nfa);

/// The output tape of @p nft as an NFA (EPSILON for EPSILON outputs), duplicate transitions dropped.
nfa::Nfa project_output(const FlatNft& nft);

/// The image of @p language under @p nft: @c project_output() of @c compose() of @c identity(language) with @p nft.
nfa::Nfa apply(const nfa::Nfa& language, const FlatNft& nft);

} // namespace mata::nft::flat

#endif // MATA_NFT_FLAT_HH
