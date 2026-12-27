//! Determinization, minimization and simulation reduction of interval NFTs.

use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::{nft_determinize, nft_reduce};
use crate::{JumpMode, State};

use super::partition::{AlphabetPartition, JumpClasses};

pub use crate::ops::nft_determinize::{MinimizeAlgorithm, MinimizeError};

/// Forward simulation reduction. Jump labels are coarse classes because reduction never unwinds a jump.
#[must_use]
pub fn reduce(aut: &NftIntv) -> NftIntv {
	reduce_with_renaming(aut).0
}

/// [`reduce`] with each input state's reduced state, or [`State::MAX`] when the state disappeared.
#[must_use]
pub fn reduce_with_renaming(aut: &NftIntv) -> (NftIntv, Vec<State>) {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Labels);
	let (result, renaming) = nft_reduce::reduce_with_renaming(&partition.to_nft(aut));
	let renaming = (0..aut.num_states() as State)
		.map(|state| renaming.get(state).unwrap_or(State::MAX))
		.collect();
	(partition.from_nft(&result), renaming)
}

/// Forward direct simulation within each level on the partitioned automaton.
#[must_use]
pub fn compute_relation(aut: &NftIntv) -> crate::ops::simulation::BinaryRelation {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Labels);
	nft_reduce::compute_relation(&partition.to_nft(aut))
}

/// Subset construction through singleton-respecting alphabet classes.
#[must_use]
pub fn determinize(aut: &NftIntv) -> NftIntv {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Singletons);
	partition.from_nft(&nft_determinize::determinize(&partition.to_nft(aut)))
}

/// Determinizes and returns the input subset of every result state.
#[must_use]
pub fn determinize_with_subset_map(aut: &NftIntv) -> (NftIntv, Vec<Vec<State>>) {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Singletons);
	let (result, subsets) = nft_determinize::determinize_with_subset_map(&partition.to_nft(aut));
	(partition.from_nft(&result), subsets)
}

/// Reversal/determinization minimization through an alphabet partition.
#[must_use]
pub fn minimize_brzozowski(aut: &NftIntv) -> NftIntv {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Singletons);
	partition.from_nft(&nft_determinize::minimize_brzozowski(
		&partition.to_nft(aut),
	))
}

/// Default flattened NFT minimization.
///
/// # Errors
/// When the operand has invalid levels.
pub fn minimize(aut: &NftIntv) -> Result<NftIntv, InvalidLevels> {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Singletons);
	Ok(partition.from_nft(&nft_determinize::minimize(&partition.to_nft(aut))?))
}

/// Minimizes with the selected jump mode and algorithm.
///
/// # Errors
/// When levels are invalid, or Hopcroft receives nondeterministic input.
pub fn minimize_with(
	aut: &NftIntv,
	jump_mode: JumpMode,
	algorithm: MinimizeAlgorithm,
) -> Result<NftIntv, MinimizeError> {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Singletons);
	Ok(partition.from_nft(&nft_determinize::minimize_with(
		&partition.to_nft(aut),
		jump_mode,
		algorithm,
	)?))
}
