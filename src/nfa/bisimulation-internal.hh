#ifndef MATA_SRC_NFA_BISIMULATION_INTERNAL_HH_
#define MATA_SRC_NFA_BISIMULATION_INTERNAL_HH_

#include <cstddef>
#include <limits>
#include <vector>

#include "mata/nfa/nfa.hh"

namespace mata::nfa::internal {

/// Partition of the states into blocks, numbered by their smallest states.
struct Blocks {
	std::vector<State> block_of;
	std::vector<State> first_state; ///< The smallest state of every block.
};

/**
 * @brief Coarsest forward bisimulation of @p aut, by refining signatures; each round recomputes only the states whose
 *  successors moved.
 *
 * @return The blocks, or no blocks (an empty @c Blocks::block_of) once the signatures have read more than @p max_work
 *  transitions.
 */
Blocks bisimulation(const Nfa& aut, size_t max_work = std::numeric_limits<size_t>::max());

/**
 * @brief Quotient of @p aut by its coarsest forward bisimulation, after merging the states with identical successors.
 *
 * Bisimilar states are simulation equivalent, so the result has at least the states of reduce(), but it keeps every
 *  transition to a target simulated by another target of the same symbol post. It costs O(m) per refinement round
 *  instead of the O(n m) of the simulation.
 */
Nfa reduce_bisimulation(Nfa aut);

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_BISIMULATION_INTERNAL_HH_
