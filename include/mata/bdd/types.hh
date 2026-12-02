/** @file
 * @brief Basic types used in the @c mata::bdd module for BDD-style automata.
 */

#ifndef MATA_BDD_TYPES_HH
#define MATA_BDD_TYPES_HH

#include <string>

#include "mata/nft/types.hh"
#include "mata/types.hh"

namespace mata::bdd {

extern const std::string TYPE_BDD;

// Types shared with the rest of Mata. Redefine any of these here to give BDD-style automata their own.
using Level = mata::Level;
using Levels = nft::Levels;
using State = mata::State;
using StateSet = mata::StateSet;
using SmallStateSet = mata::SmallStateSet;
using StateRenaming = mata::StateRenaming;
using Limits = mata::Limits;
using ProductFinalStateCondition = mata::ProductFinalStateCondition;

class Bdd; ///< A BDD-style automaton.

/// The symbols a BDD-style automaton reads: every level reads one bit.
constexpr Symbol ZERO{0};
constexpr Symbol ONE{1};

} // namespace mata::bdd.

#endif // MATA_BDD_TYPES_HH
