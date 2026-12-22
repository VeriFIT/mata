#ifndef MATA_SRC_NFA_EPSILON_INTERNAL_HH_
#define MATA_SRC_NFA_EPSILON_INTERNAL_HH_

#include <optional>
#include <span>

#include "mata/nfa/delta.hh"
#include "mata/nfa/types.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::nfa::internal {

/// Eliminate epsilon in place without dropping trailing states, as required by one-level NFTs.
void remove_epsilon_preserving_states(Delta& delta, utils::SparseSet<State>& final, Symbol epsilon);

/**
 * @brief Writes to @p result the post of the epsilon closure in @p source of every state with an epsilon successor,
 *  and adds the state to @p final when its closure holds a final state.
 *
 * The epsilon moves are the graph @p successors, with @c nullptr for a state without one: see
 *  @c mata::internal::unite_epsilon_closures(). The own post of a state with an epsilon successor is taken without its
 *  symbol post over @p excluded. Symbol posts without a target are dropped from the written posts. @p source may be
 *  @p result, as a post is read before it is written.
 */
void write_epsilon_closures(
	const Delta& source,
	Delta& result,
	utils::SparseSet<State>& final,
	std::span<const SmallStateSet* const> successors,
	std::optional<Symbol> excluded
);

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_EPSILON_INTERNAL_HH_
