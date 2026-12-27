//! Composition of interval NFTs through their common singleton-respecting alphabet partition.

use crate::nftintv::NftIntv;
use crate::ops::{nft_compose, nft_compose_general, nft_composition};
use crate::{JumpMode, Level};

use super::identity_composition;
use super::partition::{AlphabetPartition, JumpClasses};

pub use crate::ops::nft_compose::CompositionMode;
pub use crate::ops::nft_composition::{
	CompositionNormalization, CompositionSchedule, InvalidComposition, Owner, Position,
};

fn numbered_with<'a>(
	lhs: &'a NftIntv,
	rhs: &'a NftIntv,
	jump_classes: JumpClasses,
) -> (AlphabetPartition, crate::Nft, crate::Nft) {
	let partition = AlphabetPartition::new(&[lhs, rhs], &[], jump_classes);
	let lhs_nft = partition.to_nft(lhs);
	let rhs_nft = partition.to_nft(rhs);
	(partition, lhs_nft, rhs_nft)
}

fn numbered<'a>(lhs: &'a NftIntv, rhs: &'a NftIntv) -> (AlphabetPartition, crate::Nft, crate::Nft) {
	numbered_with(lhs, rhs, JumpClasses::Singletons)
}

/// Mode-selecting composition on the supplied synchronization levels.
///
/// # Errors
/// When the request or an operand is invalid for the selected engine.
#[allow(clippy::too_many_arguments)]
pub fn compose(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	composition_mode: CompositionMode,
	normalization: CompositionNormalization,
) -> Result<NftIntv, InvalidComposition> {
	compose_with_classes(
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		composition_mode,
		normalization,
		JumpClasses::Singletons,
	)
}

#[allow(clippy::too_many_arguments)]
fn compose_with_classes(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	composition_mode: CompositionMode,
	normalization: CompositionNormalization,
	jump_classes: JumpClasses,
) -> Result<NftIntv, InvalidComposition> {
	let (partition, lhs, rhs) = numbered_with(lhs, rhs, jump_classes);
	Ok(partition.from_nft(&nft_compose::compose(
		&lhs,
		&rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		composition_mode,
		normalization,
	)?))
}

/// Insertion/product/projection reference composition pipeline.
///
/// # Errors
/// When the synchronization request or an operand is invalid.
pub fn compose_general_reference(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<NftIntv, InvalidComposition> {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	Ok(
		partition.from_nft(&nft_composition::compose_general_reference(
			&lhs,
			&rhs,
			lhs_sync_levels,
			rhs_sync_levels,
			project_out_sync_levels,
			jump_mode,
			normalization,
		)?),
	)
}

/// General composition with direct and reference engines.
///
/// # Errors
/// When the synchronization request or an operand is invalid.
pub fn compose_general(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<NftIntv, InvalidComposition> {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	Ok(partition.from_nft(&nft_compose_general::compose_general(
		&lhs,
		&rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		normalization,
	)?))
}

/// Direct general composition, or `None` outside its domain.
///
/// # Errors
/// When the synchronization request is invalid.
pub fn compose_general_direct(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<Option<NftIntv>, InvalidComposition> {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	Ok(nft_compose_general::compose_general_direct(
		&lhs,
		&rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		normalization,
	)?
	.map(|result| partition.from_nft(&result)))
}

/// Fast single-level composition with the selected jump mode.
///
/// # Errors
/// When a level is out of range, no level remains, or an operand is invalid.
pub fn compose_fast(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<NftIntv, InvalidComposition> {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	Ok(partition.from_nft(&nft_compose::compose_fast(
		&lhs,
		&rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out_sync_levels,
		jump_mode,
		normalization,
	)?))
}

/// Fast single-level composition restricted to no-jump operands.
///
/// # Errors
/// When a level is out of range, no level remains, or an operand has a jump.
pub fn compose_fast_no_jump(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	normalization: CompositionNormalization,
) -> Result<NftIntv, InvalidComposition> {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	Ok(partition.from_nft(&nft_compose::compose_fast_no_jump(
		&lhs,
		&rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out_sync_levels,
		normalization,
	)?))
}

/// Composes the two-level identity-jump domain without widening intervals, preserving each symbol and its copy.
///
/// # Errors
/// When a synchronization level is out of range or no level would remain.
pub fn compose_identity_jumps(
	lhs: &NftIntv,
	rhs: &NftIntv,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out_sync_levels: bool,
	normalization: CompositionNormalization,
) -> Result<Option<NftIntv>, InvalidComposition> {
	identity_composition::compose_identity_jumps(
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out_sync_levels,
		normalization,
	)
}
