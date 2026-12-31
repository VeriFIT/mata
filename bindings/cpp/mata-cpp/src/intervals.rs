//! Intervals of symbols, the types that have them in place of symbols, conversions between the two, and partitions.

use std::borrow::Cow;
use std::pin::Pin;

use ffi::{
	IntervalBuffer, IntervalList, IntervalNfaList, IntervalNftList, LevelList, Status, SymbolList,
	Word,
};
use mata_core::nfa::AlphabetPartition;
use mata_core::nft::NftPartition;
use mata_types::{IntervalError, Symbol};

use crate::bridge::{Items, assign_word, store_intervals};
use crate::status::{Failure, report, try_report};
use crate::{Automaton, Nft, State};

/// The C++ class `mata::AutomatonBase` over `mata::nfaintv::Delta`.
pub type IntervalNfa = mata_core::IntervalNfa;
/// The C++ class `mata::nftintv::NftIntv`.
pub type IntervalNft = mata_core::IntervalNft;
/// The C++ class `mata::nfaintv::Delta`.
pub type IntervalDelta = mata_core::Delta<mata_types::Interval>;
/// The C++ class `mata::nfaintv::IntervalPost`.
pub type IntervalPost = mata_core::delta::Post<mata_types::Interval>;
/// The C++ struct `mata::nfaintv::IntervalPostEntry`.
pub type IntervalEntry = mata_core::delta::Entry<mata_types::Interval>;

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	extern "C++" {
		include!("../bridge.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalBuffer = crate::bridge::IntervalBuffer;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNfaList<'a> =
			crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::IntervalNfa>>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type IntervalNftList<'a> =
			crate::bridge::Items<'a, &'a crate::bridge::Shared<crate::IntervalNft>>;
		type LevelList<'a> = crate::bridge::Items<'a, mata_types::Level>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
		type Word = crate::bridge::Word;
	}

	extern "Rust" {
		/// Stores the automaton with intervals in place of symbols in a row that have the same targets.
		fn to_intervals(automaton: &Automaton, result: &mut IntervalNfa) -> Status;
		/// Does the same for a transducer.
		fn nft_to_intervals(nft: &Nft, result: &mut IntervalNft) -> Status;

		/// Stores the automaton with a transition under every symbol of each interval.
		fn to_symbols(automaton: &IntervalNfa, result: &mut Automaton) -> Status;
		/// Does the same for a transducer.
		fn nft_to_symbols(nft: &IntervalNft, result: &mut Nft) -> Status;

		/// Stores the symbols of all transitions as sorted intervals with a gap between any two of them.
		fn used_symbols(automaton: &IntervalNfa, symbols: Pin<&mut IntervalBuffer>) -> Status;
		/// Does the same for a transducer, or only for the states on the level in `level` if there is one. `DONT_CARE` is
		/// always an interval of its own.
		fn nft_used_symbols(
			nft: &IntervalNft,
			level: LevelList,
			symbols: Pin<&mut IntervalBuffer>,
		) -> Status;
	}

	// The functions after the first one take the partition that it stored.
	extern "Rust" {
		/// Stores the first symbols of the classes of the partition for the intervals of all automata and for `intervals`.
		fn partition(
			automata: IntervalNfaList,
			intervals: IntervalList,
			starts: Pin<&mut Word>,
		) -> Status;

		/// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
		fn partition_to_nfa(
			starts: SymbolList,
			automaton: &IntervalNfa,
			result: &mut Automaton,
		) -> Status;

		/// Stores the automaton that reads the symbols of a class where `nfa` reads the number of the class.
		fn partition_from_nfa(
			starts: SymbolList,
			nfa: &Automaton,
			result: &mut IntervalNfa,
		) -> Status;
	}

	// The same for transducers, whose partition has a class of its own for `DONT_CARE`.
	extern "Rust" {
		/// Stores the first symbols of the classes of the partition for the intervals of all transducers and for
		/// `intervals`. With `has_single_jumps`, every symbol of a jump is a class of its own.
		fn nft_partition(
			nfts: IntervalNftList,
			intervals: IntervalList,
			has_single_jumps: bool,
			starts: Pin<&mut Word>,
		) -> Status;

		/// Stores the numbers of all classes with a symbol of one of `intervals`, sorted.
		fn nft_partition_numbers(
			starts: SymbolList,
			intervals: IntervalList,
			numbers: Pin<&mut Word>,
		) -> Status;

		/// Stores the transducer that reads the number of a class where `nft` reads the symbols of the class.
		fn nft_partition_to_nft(starts: SymbolList, nft: &IntervalNft, result: &mut Nft) -> Status;

		/// Stores the transducer that reads the symbols of a class where `nft` reads the number of the class.
		fn nft_partition_from_nft(
			starts: SymbolList,
			nft: &Nft,
			result: &mut IntervalNft,
		) -> Status;

		/// Stores the automaton that reads the number of a class where `automaton` reads the symbols of the class.
		fn nft_partition_to_nfa(
			starts: SymbolList,
			automaton: &IntervalNfa,
			result: &mut Automaton,
		) -> Status;

		/// Stores the automaton with a transition under every symbol of a class where `nfa` reads the number of the class.
		fn nft_partition_expand(
			starts: SymbolList,
			nfa: &Automaton,
			result: &mut Automaton,
		) -> Status;
	}
}

/// The C++ struct `mata::nfaintv::Interval`, whose bounds can be anything.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Interval {
	/// The first symbol.
	pub lo: Symbol,
	/// The last symbol.
	pub hi: Symbol,
}

impl From<mata_types::Interval> for Interval {
	fn from(interval: mata_types::Interval) -> Interval {
		Interval {
			lo: interval.start(),
			hi: interval.end(),
		}
	}
}

impl TryFrom<Interval> for mata_types::Interval {
	type Error = IntervalError;

	fn try_from(interval: Interval) -> Result<mata_types::Interval, IntervalError> {
		mata_types::Interval::new(interval.lo, interval.hi)
	}
}

/// Transitions under an interval to a target, for a post.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct IntervalMove {
	/// The symbols.
	pub interval: Interval,
	/// The target.
	pub target: State,
}

impl From<IntervalError> for Failure {
	fn from(error: IntervalError) -> Failure {
		Failure::invalid(error)
	}
}

impl Items<'_, Symbol> {
	/// The partition whose classes start with these symbols, the last of which is [`EPSILON`](Symbol::EPSILON).
	pub(crate) fn partition<P>(&self) -> P
	where
		P: FromIterator<mata_types::Interval>,
	{
		self.array_windows()
			.filter_map(|&[start, next]| {
				let last = Symbol::new(next.value().checked_sub(1)?);
				mata_types::Interval::new(start, last).ok()
			})
			.collect()
	}
}

impl Items<'_, Interval> {
	/// The intervals, unless one of them is not valid.
	pub(crate) fn intervals<C>(&self) -> Result<C, IntervalError>
	where
		C: FromIterator<mata_types::Interval>,
	{
		self.iter().map(|&interval| interval.try_into()).collect()
	}
}

impl<'a> TryFrom<IntervalList<'a>> for Cow<'a, [mata_types::Interval]> {
	type Error = IntervalError;

	fn try_from(
		intervals: IntervalList<'a>,
	) -> Result<Cow<'a, [mata_types::Interval]>, IntervalError> {
		intervals.intervals().map(Cow::Owned)
	}
}

/// The failure of a function of the C++ classes `AlphabetPartition`.
fn partition_failure(error: impl Into<Failure>) -> Failure {
	error.into().within("AlphabetPartition")
}

/// The failure of an operation of the C++ class `NfaIntv` that got no valid symbols.
pub(crate) fn invalid_symbols(error: IntervalError) -> Failure {
	Failure::from(error).within("NfaIntv")
}

fn to_intervals(automaton: &Automaton, result: &mut IntervalNfa) -> Status {
	report(|| *result = automaton.into())
}

fn nft_to_intervals(nft: &Nft, result: &mut IntervalNft) -> Status {
	report(|| *result = nft.into())
}

fn to_symbols(automaton: &IntervalNfa, result: &mut Automaton) -> Status {
	report(|| *result = automaton.to_nfa())
}

fn nft_to_symbols(nft: &IntervalNft, result: &mut Nft) -> Status {
	report(|| *result = nft.to_nft())
}

fn used_symbols(automaton: &IntervalNfa, symbols: Pin<&mut IntervalBuffer>) -> Status {
	report(|| store_intervals(symbols, automaton.used_symbols().iter().copied()))
}

fn nft_used_symbols(
	nft: &IntervalNft,
	level: LevelList,
	symbols: Pin<&mut IntervalBuffer>,
) -> Status {
	report(|| {
		let used = nft.used_symbols(level.first().copied());

		let parts = used
			.iter()
			.flat_map(|interval| interval.split_before(Symbol::DONT_CARE));

		store_intervals(symbols, parts);
	})
}

fn partition(automata: IntervalNfaList, intervals: IntervalList, starts: Pin<&mut Word>) -> Status {
	try_report(|| {
		let mut all = intervals.intervals::<Vec<_>>().map_err(partition_failure)?;

		for automaton in &automata {
			all.extend(automaton.delta.used_keys());
		}

		let partition = all.into_iter().collect::<AlphabetPartition>();
		assign_word(starts, partition.starts().into());

		Ok(())
	})
}

fn partition_to_nfa(starts: SymbolList, automaton: &IntervalNfa, result: &mut Automaton) -> Status {
	report(|| *result = starts.partition::<AlphabetPartition>().to_nfa(automaton))
}

fn partition_from_nfa(starts: SymbolList, nfa: &Automaton, result: &mut IntervalNfa) -> Status {
	try_report(|| {
		let partition = starts.partition::<AlphabetPartition>();
		*result = partition.from_nfa(nfa).ok_or_else(|| {
			Failure::new(
				Status::OutOfRange,
				"AlphabetPartition: no elementary interval with this number",
			)
		})?;

		Ok(())
	})
}

fn nft_partition(
	nfts: IntervalNftList,
	intervals: IntervalList,
	has_single_jumps: bool,
	starts: Pin<&mut Word>,
) -> Status {
	try_report(|| {
		let mut all = intervals.intervals::<Vec<_>>().map_err(partition_failure)?;

		for nft in &nfts {
			if has_single_jumps {
				all.extend(nft.separated_intervals());
			} else {
				all.extend(nft.automaton().delta.used_keys());
			}
		}

		let partition = all.into_iter().collect::<NftPartition>();
		assign_word(starts, partition.starts().into());

		Ok(())
	})
}

fn nft_partition_numbers(
	starts: SymbolList,
	intervals: IntervalList,
	numbers: Pin<&mut Word>,
) -> Status {
	try_report(|| {
		let intervals = intervals.intervals::<Vec<_>>().map_err(partition_failure)?;
		let symbols = starts.partition::<NftPartition>().to_symbols(&intervals);
		let symbols = symbols.into_iter().collect::<mata_types::Word>();
		assign_word(numbers, symbols.as_slice().into());

		Ok(())
	})
}

fn nft_partition_to_nft(starts: SymbolList, nft: &IntervalNft, result: &mut Nft) -> Status {
	report(|| *result = starts.partition::<NftPartition>().to_nft(nft))
}

fn nft_partition_from_nft(starts: SymbolList, nft: &Nft, result: &mut IntervalNft) -> Status {
	try_report(|| {
		*result = starts
			.partition::<NftPartition>()
			.from_nft(nft)
			.ok_or_else(unknown_class)?;

		Ok(())
	})
}

fn nft_partition_to_nfa(
	starts: SymbolList,
	automaton: &IntervalNfa,
	result: &mut Automaton,
) -> Status {
	report(|| *result = starts.partition::<NftPartition>().to_nfa(automaton))
}

fn nft_partition_expand(starts: SymbolList, nfa: &Automaton, result: &mut Automaton) -> Status {
	try_report(|| {
		*result = starts
			.partition::<NftPartition>()
			.from_nfa(nfa)
			.ok_or_else(unknown_class)?
			.to_nfa();

		Ok(())
	})
}

fn unknown_class() -> Failure {
	Failure::new(
		Status::OutOfRange,
		"AlphabetPartition: no class with this number",
	)
}
