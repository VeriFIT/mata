/** @file
 * @brief A flat table that numbers distinct keys 0, 1, 2, ... in the order they are first inserted.
 *
 * The subset constructions number their macrostates this way (EXP-17).
 */

#ifndef MATA_INTERN_TABLE_HH
#define MATA_INTERN_TABLE_HH

#include <cstdint>
#include <functional>

#include "mata/utils/detail/flat-table.hh"

namespace mata::utils {

/// Numbers distinct keys densely in insertion order. @p Hash must mix into the low 32 bits.
template <class Key, class Hash = std::hash<Key>, class KeyEqual = std::equal_to<>>
using InternTable = detail::FlatTable<Key, std::identity, Hash, uint32_t, KeyEqual>;

} // namespace mata::utils

#endif // MATA_INTERN_TABLE_HH
