/** @file
 * @brief Internal helpers of the BDD-style automata, shared by their source files.
 */

#ifndef MATA_BDD_INTERNAL_HH
#define MATA_BDD_INTERNAL_HH

#include <cstddef>

#include "mata/bdd/types.hh"

namespace mata::bdd::internal {

/**
 * @brief The position within a letter of a state with level @p level that is reached in the letter.
 *
 * A state with level 0 is reached at the end of the letter, that is, after all @p num_of_levels levels.
 */
inline size_t position_of(const Level level, const size_t num_of_levels) {
	return level == 0 ? num_of_levels : static_cast<size_t>(level);
}

} // namespace mata::bdd::internal.

#endif // MATA_BDD_INTERNAL_HH
