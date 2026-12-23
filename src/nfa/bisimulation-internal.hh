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

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_BISIMULATION_INTERNAL_HH_
