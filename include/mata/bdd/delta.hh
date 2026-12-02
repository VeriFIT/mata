/** @file
 * @brief Transition relation of a BDD-style automaton.
 */

#ifndef MATA_BDD_DELTA_HH
#define MATA_BDD_DELTA_HH

#include "mata/bdd/types.hh"
#include "mata/relation.hh"
#include "mata/synchronized-symbol-post-iterator.hh"

namespace mata::bdd {

using Transition = mata::Transition;
using Move = mata::Move;
using SymbolPost = mata::SymbolPost;
using StatePost = mata::StatePost;
using SynchronizedExistentialSymbolPostIterator = mata::SynchronizedExistentialSymbolPostIterator;
using Delta = mata::Delta;

using Automaton = mata::Automaton; ///< The base every BDD-style automaton derives from.

} // namespace mata::bdd.

#endif // MATA_BDD_DELTA_HH
