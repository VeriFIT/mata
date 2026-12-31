//! Compositions of two transducers, and of chains of them.

use std::pin::Pin;

use ffi::{
	ChainMinimization, Composition, CompositionNormalization, CompositionSchedule, CompositionWay,
	JumpMode, LevelList, LevelOwner, NftList, Status, SymbolList, SyncLevels, Text, push_position,
};
use mata_core::nft::{Chain, ChainError, Composition as Options, Operands, Rounds, aligned_levels};
use mata_core::{Key, Transducer};
use mata_types::Limits;

// The bridge needs a second name for the functions that also work on intervals.
use self::nft_check_composition as interval_nft_check_composition;
use crate::bridge::store_if_found;
use crate::nft::{failure, limits};
use crate::status::{Failure, try_report};
use crate::{IntervalNft, Nft};

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// What happens to the result of a composition after its construction.
	#[namespace = "mata::nft"]
	#[repr(u8)]
	#[derive(Debug)]
	enum CompositionNormalization {
		/// Nothing. Only if the result does not have the common levels, the states that are on no accepting run are removed.
		None,
		/// The same, and the states that stand for no pair of states are merged or removed.
		GeneratedOnly,
		/// The states that are on no accepting run are removed, and then bisimilar states are merged.
		Full,
		/// The same as `None`.
		Auto,
		/// All states that are on no accepting run are removed.
		Trim,
	}

	/// Which composition is built.
	#[repr(u8)]
	#[derive(Debug)]
	enum CompositionWay {
		/// `OnLevel` for one common level, if the mode is `NoJump` or the relation is that of `General`. Otherwise
		/// `General`, or `Identities` over intervals if it is possible.
		Auto,
		/// The one on one level of each transducer, where `DONT_CARE` does not match `EPSILON`.
		OnLevel,
		/// The one for any levels.
		General,
		/// The same, but there is no result if the levels break a rule or if both transducers have only one level.
		Direct,
		/// The same relation, as a product of copies of the two transducers that have all levels of both.
		Padded,
		/// The one of transducers over intervals with jumps that copy symbols in the mode `RepeatSymbol`, if it is
		/// possible.
		Identities,
	}

	/// The levels that two transducers of a composition read together.
	#[derive(Clone, Copy, Debug)]
	struct SyncLevels<'a> {
		/// Levels of the left transducer, in a strictly increasing order.
		left: LevelList<'a>,
		/// The levels of the right transducer that are read with those at the same places in `left`.
		right: LevelList<'a>,
		/// Whether the result has them too.
		are_kept: bool,
	}

	/// How two transducers are composed.
	#[derive(Clone, Copy, Debug)]
	struct Composition<'a> {
		/// The common levels.
		levels: SyncLevels<'a>,
		/// How jumps are read.
		jumps: JumpMode,
		/// What happens to the result.
		normalization: CompositionNormalization,
		/// Which composition is built.
		way: CompositionWay,
	}

	/// The transducers of a composition that read a level.
	#[repr(u8)]
	enum LevelOwner {
		/// Only the left one reads it.
		Lhs,
		/// Only the right one reads it.
		Rhs,
		/// Both read it together.
		Sync,
	}

	/// Which transducers of a chain and which compositions of its first ones are minimized.
	#[namespace = "mata::nft"]
	#[repr(i32)]
	#[derive(Debug)]
	enum ChainMinimization {
		/// None.
		None,
		/// The small ones for which it seems to pay off.
		Auto,
		/// All of them.
		Always,
	}

	extern "C++" {
		include!("../results.hh");
		include!("mata/nft/chain.hh");

		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		#[namespace = "mata::nft"]
		type JumpMode = crate::nft::ffi::JumpMode;
		type LevelList<'a> = crate::bridge::Items<'a, mata_types::Level>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type NftList<'a> = crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::Nft>>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type Text<'a> = crate::bridge::Text<'a>;
	}

	unsafe extern "C++" {
		type LevelOwner;

		/// The C++ class `mata::nft::algorithms::CompositionSchedule`.
		type CompositionSchedule;

		/// Adds a step of the round in which a composition reads all levels of both transducers.
		///
		/// Each transducer is at the next level that it reads, or at 0 after its last one.
		fn push_position(
			schedule: Pin<&mut CompositionSchedule>,
			owner: LevelOwner,
			left: u32,
			right: u32,
		);
		#[namespace = "mata::nft"]
		type CompositionNormalization;

		#[namespace = "mata::nft"]
		type ChainMinimization;
	}

	// The second function of each pair does the same for transducers over intervals. The messages of all failures start
	// with the name of the operation.
	extern "Rust" {
		/// Fails unless two transducers can be composed on the given levels.
		fn nft_check_composition(
			left: &Nft,
			right: &Nft,
			levels: SyncLevels,
			operation: Text,
		) -> Status;
		#[cxx_name = "nft_check_composition"]
		fn interval_nft_check_composition(
			left: &IntervalNft,
			right: &IntervalNft,
			levels: SyncLevels,
			operation: Text,
		) -> Status;

		/// Composes two transducers and stores whether there is a result, which only `Direct` and `Identities` can lack.
		///
		/// The call fails if they cannot be composed on the given levels. `OnLevel`, and `Auto` on one level of each, also
		/// fail if they have jumps in a mode without them.
		fn nft_compose(
			left: &Nft,
			right: &Nft,
			composition: Composition,
			operation: Text,
			result: &mut Nft,
			is_composed: &mut bool,
		) -> Status;
		#[cxx_name = "nft_compose"]
		fn interval_nft_compose(
			left: &IntervalNft,
			right: &IntervalNft,
			composition: Composition,
			operation: Text,
			result: &mut IntervalNft,
			is_composed: &mut bool,
		) -> Status;

		/// Adds the steps of a round of a composition of transducers with `num_left` and `num_right` levels, which read
		/// `left_levels` and `right_levels` together.
		///
		/// The call fails unless both lists are strictly increasing, equally long and not empty and the transducers have
		/// these levels.
		fn nft_align_levels(
			num_left: usize,
			num_right: usize,
			left_levels: LevelList,
			right_levels: LevelList,
			schedule: Pin<&mut CompositionSchedule>,
		) -> Status;
	}

	extern "Rust" {
		/// Stores the composition of transducers with two tapes, where each one reads what the one before it writes.
		///
		/// Every state of the result is on an accepting run. The call fails if there is no transducer, or if one of them
		/// does not have two levels, has a transition under `DONT_CARE` or fails `nft_check_levels`.
		fn nft_compose_chain(
			transducers: NftList,
			minimization: ChainMinimization,
			result: &mut Nft,
		) -> Status;

		/// Stores whether the composition of the transducers relates no words. The call fails like `nft_compose_chain`.
		fn nft_is_chain_empty(transducers: NftList, is_empty: &mut bool) -> Status;

		/// Stores a transducer with one tape for the words to which the composition of the transducers relates `word`.
		///
		/// `EPSILON` in the word stands for no letter. The call fails like `nft_compose_chain` and if the word has a
		/// `DONT_CARE`.
		fn nft_apply_chain(transducers: NftList, word: SymbolList, result: &mut Nft) -> Status;
	}
}

impl SyncLevels<'_> {
	/// The composition on these levels, with the default options.
	fn options(&self) -> Options<'_> {
		Options {
			keeps_levels: self.are_kept,
			..Options::new(&self.left, &self.right)
		}
	}
}

impl Composition<'_> {
	fn options<K: Key>(&self, left: &Transducer<K>, right: &Transducer<K>) -> Options<'_> {
		use mata_core::nft::CompositionNormalization as Normalization;

		let normalization = match self.normalization {
			CompositionNormalization::GeneratedOnly => Normalization::Generated,
			CompositionNormalization::Full if are_small(left, right) => Normalization::Generated,
			CompositionNormalization::Full | CompositionNormalization::Trim => Normalization::Trim,
			_ => Normalization::None,
		};

		Options {
			normalization,
			..self.levels.options()
		}
	}
}

/// The limits for a composition of two transducers.
fn limits_of<K: Key>(left: &Transducer<K>, right: &Transducer<K>) -> Limits {
	let [left, right] = [left, right].map(|nft| nft.levels().num_levels());
	limits(left.saturating_add(right))
}

fn are_small<K: Key>(left: &Transducer<K>, right: &Transducer<K>) -> bool {
	// Transducers with at most this many states are small.
	const MAX_SMALL_STATES: usize = 8;

	left.num_states() <= MAX_SMALL_STATES && right.num_states() <= MAX_SMALL_STATES
}

fn nft_check_composition<K: Key>(
	left: &Transducer<K>,
	right: &Transducer<K>,
	levels: SyncLevels,
	operation: Text,
) -> Status {
	try_report(|| {
		left.check_composition(right, levels.options())
			.map_err(|error| failure(&operation, error))
	})
}

fn nft_compose(
	left: &Nft,
	right: &Nft,
	composition: Composition,
	operation: Text,
	result: &mut Nft,
	is_composed: &mut bool,
) -> Status {
	try_report(|| {
		let composed =
			compose(left, right, &composition).map_err(|error| failure(&operation, error))?;

		store_if_found(composed, result, is_composed);

		Ok(())
	})
}

fn interval_nft_compose(
	left: &IntervalNft,
	right: &IntervalNft,
	composition: Composition,
	operation: Text,
	result: &mut IntervalNft,
	is_composed: &mut bool,
) -> Status {
	try_report(|| {
		let composed = compose_intervals(left, right, &composition)
			.map_err(|error| failure(&operation, error))?;

		store_if_found(composed, result, is_composed);

		Ok(())
	})
}

fn compose(left: &Nft, right: &Nft, composition: &Composition) -> Result<Option<Nft>, Failure> {
	let options = composition.options(left, right);
	let limits = limits_of(left, right);
	let left_in_mode = left.read_as(composition.jumps.into());

	let mut composed = match composition.way {
		CompositionWay::OnLevel => Some(left_in_mode.compose_on_level(right, options, &limits)?),
		CompositionWay::Auto => left_in_mode.compose_alike(right, options, &limits)?,
		_ => None,
	};

	if composed.is_none() {
		composed = compose_general(left, right, composition)?;
	}

	if composition.normalization == CompositionNormalization::Full
		&& let Some(composed) = &mut composed
	{
		composed.trim();
		(*composed, _) = composed.reduce_by_bisimulation_with(Rounds::Both);
	}

	Ok(composed)
}

/// The composition on any levels, whose operands can also break the rules for levels, as C++ code sets them freely.
fn compose_general(
	left: &Nft,
	right: &Nft,
	composition: &Composition,
) -> Result<Option<Nft>, Failure> {
	let options = composition.options(left, right);
	let limits = limits_of(left, right);
	let left_in_mode = left.read_as(composition.jumps.into());

	let nfts = [left, right];
	let follow_rules = nfts.iter().all(|nft| nft.check_levels().is_ok());
	let have_one_level = nfts.iter().all(|nft| nft.levels().num_levels() == 1);

	let is_covered = match composition.way {
		CompositionWay::Identities => false,
		CompositionWay::Direct => follow_rules && !have_one_level,
		_ => true,
	};

	if !is_covered {
		return Ok(None);
	}

	if follow_rules && composition.way != CompositionWay::Padded {
		return Ok(Some(left_in_mode.compose_general(right, options, &limits)?));
	}

	for nft in nfts {
		if composition.jumps == JumpMode::AppendDontCares {
			nft.check_levels()?;
		}

		nft.levels().check_range()?;
	}

	Ok(Some(left_in_mode.compose_padded(right, options, &limits)?))
}

fn compose_intervals(
	left: &IntervalNft,
	right: &IntervalNft,
	composition: &Composition,
) -> Result<Option<IntervalNft>, Failure> {
	let options = composition.options(left, right);
	let limits = limits_of(left, right);
	let left_in_mode = left.read_as(composition.jumps.into());

	let mut composed = match composition.way {
		CompositionWay::OnLevel => Some(left_in_mode.compose_on_level(right, options, &limits)?),
		CompositionWay::Identities => left.compose_identities(right, options, &limits)?,
		CompositionWay::Auto => match left_in_mode.compose_alike(right, options, &limits)? {
			None if composition.jumps == JumpMode::RepeatSymbol => {
				left.compose_identities(right, options, &limits)?
			}
			composed => composed,
		},
		_ => None,
	};

	if composed.is_none() && composition.way != CompositionWay::Identities {
		let [left, right] = [left.to_nft_within(&limits)?, right.to_nft_within(&limits)?];
		let composed = compose(&left, &right, composition)?;

		return Ok(composed.map(|composed| (&composed).into()));
	}

	if composition.normalization == CompositionNormalization::Full
		&& let Some(composed) = &mut composed
	{
		composed.trim();
		(*composed, _) = composed.reduce_by_bisimulation_with(Rounds::Both);
	}

	Ok(composed)
}

fn nft_align_levels(
	num_left: usize,
	num_right: usize,
	left_levels: LevelList,
	right_levels: LevelList,
	mut schedule: Pin<&mut CompositionSchedule>,
) -> Status {
	try_report(|| {
		let steps = aligned_levels([num_left, num_right], &left_levels, &right_levels)
			.map_err(|error| Failure::invalid(format_args!("CompositionSchedule: {error}")))?;

		for step in steps {
			let owner = match step.readers {
				Operands::Both => LevelOwner::Sync,
				Operands::Left => LevelOwner::Lhs,
				Operands::Right => LevelOwner::Rhs,
			};

			push_position(
				schedule.as_mut(),
				owner,
				step.left.into(),
				step.right.into(),
			);
		}

		Ok(())
	})
}

impl From<ChainMinimization> for mata_core::nft::ChainMinimization {
	fn from(minimization: ChainMinimization) -> mata_core::nft::ChainMinimization {
		match minimization {
			ChainMinimization::None => mata_core::nft::ChainMinimization::Never,
			ChainMinimization::Always => mata_core::nft::ChainMinimization::Always,
			_ => mata_core::nft::ChainMinimization::Automatic,
		}
	}
}

fn chain<'a>(transducers: &NftList<'a>) -> Result<Chain<'a>, Failure> {
	Chain::new(transducers.objects())
		.map_err(|error| Failure::invalid(format_args!("NFT chain: {error}")))
}

fn nft_compose_chain(
	transducers: NftList,
	minimization: ChainMinimization,
	result: &mut Nft,
) -> Status {
	try_report(|| {
		*result = chain(&transducers)?.compose(minimization.into());
		Ok(())
	})
}

fn nft_is_chain_empty(transducers: NftList, is_empty: &mut bool) -> Status {
	try_report(|| {
		*is_empty = chain(&transducers)?.is_lang_empty();
		Ok(())
	})
}

fn nft_apply_chain(transducers: NftList, word: SymbolList, result: &mut Nft) -> Status {
	try_report(|| {
		let image = chain(&transducers)?
			.apply(&word)
			.map_err(|error: ChainError| Failure::invalid(format_args!("apply_chain: {error}")))?;

		*result = image.into();

		Ok(())
	})
}
