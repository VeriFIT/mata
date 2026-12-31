//! Transducers that replace parts of words.

use std::mem;

use ffi::{
	Automaton, IntervalList, IntervalReplacement, Nft, ReplaceMode, Replacement, Status, SymbolList,
};
use mata_core::{Key, Transducer};
use mata_strings::replace::{
	self, IntervalReplacer, NotInAlphabet, Pattern, Replacer, ReservedSymbol,
};
use mata_types::{Interval, Symbol};

// The bridge needs a second name for the functions that also work on intervals.
use self::{
	nft_replace_language as interval_nft_replace_language,
	nft_replace_symbol as interval_nft_replace_symbol,
	nft_replace_word as interval_nft_replace_word,
};
use crate::nft::limits;
use crate::status::{Failure, report, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// Which matches of a pattern are replaced.
	#[namespace = "mata::applications::strings::replace"]
	#[repr(u8)]
	#[derive(Debug)]
	enum ReplaceMode {
		/// Only the first one.
		Single,
		/// All of them, from left to right.
		All,
	}

	/// How the matches of a pattern are replaced.
	#[derive(Clone, Copy, Debug)]
	struct Replacement<'a> {
		/// The symbols of the words in which something is replaced.
		alphabet: SymbolList<'a>,
		/// What comes in place of a match.
		word: SymbolList<'a>,
		/// Which matches are replaced.
		mode: ReplaceMode,
	}

	/// How the matches of a pattern are replaced in words over intervals.
	#[derive(Clone, Copy, Debug)]
	struct IntervalReplacement<'a> {
		/// The intervals of the words in which something is replaced.
		alphabet: IntervalList<'a>,
		/// What comes in place of a match.
		word: SymbolList<'a>,
		/// Which matches are replaced.
		mode: ReplaceMode,
	}

	extern "C++" {
		include!("../bridge.hh");
		include!("mata/applications/strings.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalList<'a> = crate::bridge::Items<'a, crate::Interval>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		#[namespace = "mata::applications::strings::replace"]
		type ReplaceMode;
		type Status = crate::Status;
		type SymbolList<'a> = crate::bridge::Items<'a, mata_types::Symbol>;
	}

	// The second function of each pair does the same for words over intervals.
	extern "Rust" {
		/// Stores the transducer that replaces `symbol`. The call fails if the alphabet does not have it.
		fn nft_replace_symbol(replacement: &Replacement, symbol: u32, nft: &mut Nft) -> Status;
		#[cxx_name = "nft_replace_symbol"]
		fn interval_nft_replace_symbol(
			replacement: &IntervalReplacement,
			symbol: u32,
			nft: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer that replaces `word`.
		fn nft_replace_word(replacement: &Replacement, word: SymbolList, nft: &mut Nft) -> Status;
		#[cxx_name = "nft_replace_word"]
		fn interval_nft_replace_word(
			replacement: &IntervalReplacement,
			word: SymbolList,
			nft: &mut IntervalNft,
		) -> Status;

		/// Stores the transducer that replaces the words of `language`, which is left empty.
		fn nft_replace_language(
			replacement: &Replacement,
			language: &mut Automaton,
			nft: &mut Nft,
		) -> Status;
		#[cxx_name = "nft_replace_language"]
		fn interval_nft_replace_language(
			replacement: &IntervalReplacement,
			language: &mut IntervalNfa,
			nft: &mut IntervalNft,
		) -> Status;
	}

	extern "Rust" {
		/// Fails unless the items of `alphabet` are sorted disjoint intervals of ordinary symbols.
		fn check_replace_alphabet(alphabet: IntervalList) -> Status;

		/// Stores the transducer that relates each word over `symbols` to itself on all `num_levels` tapes.
		fn nft_identity(symbols: SymbolList, num_levels: usize, nft: &mut Nft) -> Status;

		/// Removes the transitions that leave final states.
		fn stop_at_finals(automaton: &mut Automaton) -> Status;
	}
}

/// Makes the transducer that replaces the matches of a pattern.
trait Replace<K: Key> {
	fn replace(&self, pattern: Pattern<'_, K>) -> Result<Transducer<K>, Failure>;
}

impl Replace<Symbol> for Replacement<'_> {
	fn replace(&self, pattern: Pattern<'_>) -> Result<crate::Nft, Failure> {
		let mode = self.mode.to_core()?;
		let replacer = Replacer::new(self.alphabet.iter().copied(), mode);

		Ok(replacer.replace(pattern, &self.word)?)
	}
}

impl Replace<Interval> for IntervalReplacement<'_> {
	fn replace(&self, pattern: Pattern<'_, Interval>) -> Result<crate::IntervalNft, Failure> {
		let mode = self.mode.to_core()?;
		let replacer = IntervalReplacer::new(checked(&self.alphabet)?, mode)?;

		Ok(replacer.replace(pattern, &self.word)?)
	}
}

impl ReplaceMode {
	/// The same mode in `mata-strings`. C++ code can pass a number that stands for none.
	fn to_core(self) -> Result<replace::ReplaceMode, Failure> {
		match self {
			ReplaceMode::Single => Ok(replace::ReplaceMode::Single),
			ReplaceMode::All => Ok(replace::ReplaceMode::All),
			_ => Err(Failure::runtime("Unhandled replace mode.")),
		}
	}
}

impl From<NotInAlphabet> for Failure {
	fn from(error: NotInAlphabet) -> Failure {
		Failure::runtime(error)
	}
}

impl From<ReservedSymbol> for Failure {
	fn from(error: ReservedSymbol) -> Failure {
		Failure::invalid(error)
	}
}

/// The intervals of an alphabet. Fails unless they are sorted and disjoint and have only ordinary symbols.
fn checked(alphabet: &[crate::Interval]) -> Result<Vec<Interval>, Failure> {
	let mut checked = Vec::<Interval>::with_capacity(alphabet.len());

	for &interval in alphabet {
		let interval = Interval::try_from(interval)
			.ok()
			.filter(|interval| interval.end() < Symbol::DONT_CARE)
			.ok_or(ReservedSymbol)?;

		if checked
			.last()
			.is_some_and(|last| last.end() >= interval.start())
		{
			return Err(Failure::invalid(
				"A replace alphabet holds sorted disjoint intervals",
			));
		}

		checked.push(interval);
	}

	Ok(checked)
}

fn nft_replace_symbol<K: Key>(
	replacement: &impl Replace<K>,
	symbol: u32,
	nft: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		*nft = replacement.replace(Pattern::Symbol(symbol.into()))?;
		Ok(())
	})
}

fn nft_replace_word<K: Key>(
	replacement: &impl Replace<K>,
	word: SymbolList,
	nft: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		*nft = replacement.replace(word.items().into())?;
		Ok(())
	})
}

fn nft_replace_language<K: Key>(
	replacement: &impl Replace<K>,
	language: &mut mata_core::Automaton<K>,
	nft: &mut Transducer<K>,
) -> Status {
	try_report(|| {
		*nft = replacement.replace(mem::take(language).into())?;
		Ok(())
	})
}

fn check_replace_alphabet(alphabet: IntervalList) -> Status {
	try_report(|| {
		checked(&alphabet)?;
		Ok(())
	})
}

fn nft_identity(symbols: SymbolList, num_levels: usize, nft: &mut Nft) -> Status {
	try_report(|| {
		**nft = crate::Nft::identity_within(&symbols, num_levels, &limits(num_levels))?;
		Ok(())
	})
}

fn stop_at_finals(automaton: &mut Automaton) -> Status {
	report(|| automaton.stop_at_finals())
}
