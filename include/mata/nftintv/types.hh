/** @file
 * @brief Basic types of NFTs whose per-level transitions are labelled by symbol intervals.
 */

#ifndef MATA_NFTINTV_TYPES_HH
#define MATA_NFTINTV_TYPES_HH

#include "mata/nfaintv/types.hh"
#include "mata/nft/types.hh"

namespace mata::nftintv {

using State = nfaintv::State;
using StateSet = nfaintv::StateSet;
using Symbol = nfaintv::Symbol;
using Word = nfaintv::Word;
using Run = mata::Run;
using Targets = nfaintv::Targets;
/**
 * @brief Every per-level edge carries an inclusive interval; its singleton form carries one ordinary symbol,
 *  @c DONT_CARE or @c EPSILON.
 *
 * An edge between states of the same level represents a @c JumpMode::RepeatSymbol jump: one symbol from its interval
 * is repeated at every level the edge crosses. These copies are correlated; an interval jump does not allow an
 * independent symbol choice at each level. @c EPSILON remains padding and @c DONT_CARE remains the NFT wildcard.
 */
using Interval = nfaintv::Interval;
using Level = nft::Level;
using Levels = nft::Levels;
using JumpMode = nft::JumpMode;
using EpsilonClosureOpt = nft::EpsilonClosureOpt;
using PostWorkspace = mata::PostWorkspace;
using BoolVector = mata::BoolVector;
using StateRenaming = nfaintv::StateRenaming;

using nfaintv::DONT_CARE;
using nfaintv::EPSILON;
using nft::DEFAULT_LEVEL;

} // namespace mata::nftintv

#endif // MATA_NFTINTV_TYPES_HH
