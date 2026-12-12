#ifndef MATA_SRC_NFA_EPSILON_INTERNAL_HH_
#define MATA_SRC_NFA_EPSILON_INTERNAL_HH_

#include "mata/nfa/delta.hh"
#include "mata/nfa/types.hh"
#include "mata/utils/sparse-set.hh"

namespace mata::nfa::internal {

/// Eliminate epsilon in place without dropping trailing states, as required by one-level NFTs.
void remove_epsilon_preserving_states(Delta& delta, utils::SparseSet<State>& final, Symbol epsilon);

} // namespace mata::nfa::internal

#endif // MATA_SRC_NFA_EPSILON_INTERNAL_HH_
