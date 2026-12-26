/** @file
 * @brief Forward direct simulation of only the pairs of states that a quotient reads.
 */

#ifndef MATA_SIMULATION_PAIRS_HH
#define MATA_SIMULATION_PAIRS_HH

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <utility>
#include <vector>

#include "mata/relation.hh"
#include "mata/types.hh"

namespace mata::simulation {

/**
 * @brief The part of a simulation that a quotient reads: the classes of mutually simulating states, and the simulation
 *  between targets of the same symbol post.
 */
class PairRelation {
  public:
	/// @param[in] representatives The smallest state of the class of every state.
	/// @param[in] related Sorted pairs of representatives, the simulated one first.
	PairRelation(std::vector<size_t> representatives, const std::vector<std::pair<State, State>>& related);

	void get_symmetric_quotient_projection(std::vector<size_t>& quot_proj) const { quot_proj = representatives_; }

	/**
	 * @brief Insert the classes of those @p targets that no target from another class simulates into @p kept.
	 *
	 * @param[in] targets Targets of one symbol post.
	 * @param[in] class_of The class of every state in the quotient.
	 * @param[in,out] is_target Zero for every state, as on return.
	 */
	void keep_unsimulated(
		const SmallStateSet& targets,
		const std::vector<State>& class_of,
		std::vector<char>& is_target,
		SmallStateSet& kept
	) const;

  private:
	std::vector<size_t> representatives_;
	std::vector<size_t> begin_; ///< Where the states that simulate a representative begin in @c simulating_.
	std::vector<State> simulating_{};
};

/**
 * @brief The forward direct simulation of @p aut on the pairs that a quotient reads.
 *
 * Every state gets a fingerprint such that a state has a subset of the bits of every state that simulates it. That
 *  rules out most pairs. The simulation is then the greatest fixpoint on the remaining pairs and those they depend on,
 *  which are few unless many states are similar. The simulation engine takes seconds to split large transducers without
 *  any simulating states into single states.
 *
 * @param[in] levels Levels of the states, which are simulated only by states on the same level; empty for an NFA.
 * @return @c std::nullopt if there are too many pairs, in which case the simulation engine is expected to be faster.
 */
std::optional<PairRelation> pair_fw_direct_simulation(const Automaton& aut, std::span<const Level> levels = {});

} // namespace mata::simulation

#endif // MATA_SIMULATION_PAIRS_HH
