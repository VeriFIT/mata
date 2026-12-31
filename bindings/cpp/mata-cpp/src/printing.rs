//! Printing automata.

use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt::{self, Write};
use std::pin::Pin;

use ffi::{Automaton, DotOptions, IntervalNfa, IntervalNft, Nft, Status};
use mata_types::alphabet::{Ascii, LevelSymbolToName, Numbers, SymbolToName};
use mata_types::{AlphabetError, Level, Symbol};

use crate::bridge::Shared;
use crate::status::{Failure, try_report};

/// The length of the text that is collected before the output gets it.
const CHUNK_LEN: usize = 1 << 16;

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// How an automaton is drawn.
	#[derive(Clone, Copy, Debug)]
	struct DotOptions {
		/// Whether symbols are the codes of characters, whatever the alphabet names them.
		decodes_ascii: bool,
		/// Whether three or more symbols in a row are written as an interval.
		uses_intervals: bool,
		/// The number of bytes that a label is cut to. There is no limit if it is negative and no labels if it is 0.
		max_label_len: i32,
	}

	unsafe extern "C++" {
		include!("../text.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type IntervalNft = crate::bridge::Shared<crate::IntervalNft>;
		type Level = crate::bridge::Shared<mata_types::Level>;
		type Nft = crate::bridge::Shared<crate::Nft>;
		type Status = crate::Status;
		type Text<'a> = crate::bridge::Text<'a>;

		/// An alphabet that names symbols, or the alphabets of the levels of a transducer.
		type SymbolNamer;
		fn has_alphabet(self: &SymbolNamer) -> bool;
		/// Whether every symbol is named by its number, so that nobody has to look for names.
		fn has_only_numbers(self: &SymbolNamer) -> bool;
		/// Looks for the name of a symbol on a level, which is 0 in an NFA. Returns `false` if there is none.
		fn find_name(self: Pin<&mut SymbolNamer>, symbol: u32, level: Level) -> bool;
		/// The name that was found last.
		fn name<'a>(self: &'a SymbolNamer) -> Text<'a>;

		/// Where a text goes, piece by piece.
		type Output;
		/// Takes a piece of the text. Returns `false` if it takes no more.
		fn write(self: Pin<&mut Output>, text: Text) -> bool;
	}

	extern "Rust" {
		/// Writes an NFA in the `.mata` format.
		fn write_mata(
			automaton: &Automaton,
			names: Pin<&mut SymbolNamer>,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes an NFA as a graph in the DOT format.
		fn write_dot(
			automaton: &Automaton,
			names: Pin<&mut SymbolNamer>,
			options: DotOptions,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes a transducer in the `.mata` format. A state without a level is written with level 0.
		fn nft_write_mata(
			nft: &Nft,
			names: Pin<&mut SymbolNamer>,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes a transducer as a graph in the DOT format, with the level of each state that has one.
		fn nft_write_dot(
			nft: &Nft,
			names: Pin<&mut SymbolNamer>,
			options: DotOptions,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes an automaton over intervals in the `.mata` format.
		#[cxx_name = "write_mata"]
		fn interval_write_mata(automaton: &IntervalNfa, output: Pin<&mut Output>) -> Status;

		/// Writes an automaton over intervals as a graph in the DOT format.
		#[cxx_name = "write_dot"]
		fn interval_write_dot(
			automaton: &IntervalNfa,
			options: DotOptions,
			output: Pin<&mut Output>,
		) -> Status;

		/// Writes a transducer over intervals in the `.mata` format.
		#[cxx_name = "nft_write_mata"]
		fn interval_nft_write_mata(nft: &IntervalNft, output: Pin<&mut Output>) -> Status;

		/// Writes a transducer over intervals as a graph in the DOT format, with the level of each state that has one.
		#[cxx_name = "nft_write_dot"]
		fn interval_nft_write_dot(
			nft: &IntervalNft,
			options: DotOptions,
			output: Pin<&mut Output>,
		) -> Status;
	}
}

pub use ffi::{Output, SymbolNamer};

/// The names of the symbols of an NFA.
pub(crate) struct SymbolNames<'a> {
	namer: RefCell<Pin<&'a mut SymbolNamer>>,
	are_numbers: bool,
}

impl<'a> From<Pin<&'a mut SymbolNamer>> for SymbolNames<'a> {
	fn from(namer: Pin<&'a mut SymbolNamer>) -> SymbolNames<'a> {
		SymbolNames {
			are_numbers: namer.has_only_numbers(),
			namer: RefCell::new(namer),
		}
	}
}

impl SymbolNames<'_> {
	fn name(&self, symbol: Symbol, level: Level) -> Result<Cow<'_, str>, AlphabetError> {
		if self.are_numbers {
			return Numbers.name_of(symbol);
		}

		let mut namer = self.namer.borrow_mut();

		if !namer.as_mut().find_name(symbol.value(), Shared(level)) {
			return Err(AlphabetError::Other {
				message: format!("the alphabet has no name for the symbol {symbol}"),
			});
		}

		String::from_utf8(namer.name().to_vec())
			.map(Cow::from)
			.map_err(|error| AlphabetError::Other {
				message: format!("the name of the symbol {symbol} is not a text in UTF-8, {error}"),
			})
	}
}

impl SymbolToName for SymbolNames<'_> {
	fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError> {
		self.name(symbol, Level::ZERO)
	}
}

/// The names of the symbols on the levels of a transducer.
struct LevelNames<'a>(SymbolNames<'a>);

impl LevelSymbolToName for LevelNames<'_> {
	fn name_on_level(&self, symbol: Symbol, level: Level) -> Result<Cow<'_, str>, AlphabetError> {
		self.0.name(symbol, level)
	}
}

/// Collects short pieces of a text for an [`Output`].
pub(crate) struct Chunks<'a> {
	output: Pin<&'a mut Output>,
	text: String,
}

impl Chunks<'_> {
	fn flush(&mut self) -> fmt::Result {
		let is_written = self.output.as_mut().write(self.text.as_bytes().into());
		self.text.clear();

		if is_written { Ok(()) } else { Err(fmt::Error) }
	}
}

impl fmt::Write for Chunks<'_> {
	#[inline]
	fn write_str(&mut self, text: &str) -> fmt::Result {
		if self.text.len() + text.len() > CHUNK_LEN {
			self.flush()?;
		}

		self.text.push_str(text);

		Ok(())
	}
}

impl From<DotOptions> for mata_core::nfa::DotOptions {
	fn from(options: DotOptions) -> mata_core::nfa::DotOptions {
		mata_core::nfa::DotOptions {
			uses_intervals: options.uses_intervals,
			max_label_len: options.max_label_len.try_into().ok(),
		}
	}
}

/// Lets `print` write a text to `output`.
pub(crate) fn write<E>(
	output: Pin<&mut Output>,
	print: impl FnOnce(&mut Chunks<'_>) -> Result<(), E>,
) -> Status
where
	Failure: From<E>,
{
	try_report(|| {
		let mut chunks = Chunks {
			output,
			text: String::with_capacity(CHUNK_LEN),
		};
		print(&mut chunks)?;
		chunks.flush()?;

		Ok(())
	})
}

fn write_mata(
	automaton: &Automaton,
	names: Pin<&mut SymbolNamer>,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		automaton.write_mata(&SymbolNames::from(names), chunks)
	})
}

fn write_dot(
	automaton: &Automaton,
	names: Pin<&mut SymbolNamer>,
	options: DotOptions,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		if options.decodes_ascii {
			automaton.write_dot(&Ascii, options.into(), chunks)
		} else {
			automaton.write_dot(&SymbolNames::from(names), options.into(), chunks)
		}
	})
}

fn nft_write_mata(nft: &Nft, names: Pin<&mut SymbolNamer>, output: Pin<&mut Output>) -> Status {
	write(output, |chunks| {
		nft.write_mata(&LevelNames(names.into()), chunks)
	})
}

fn nft_write_dot(
	nft: &Nft,
	names: Pin<&mut SymbolNamer>,
	options: DotOptions,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		if options.decodes_ascii {
			nft.write_dot(&Ascii, options.into(), chunks)
		} else {
			nft.write_dot(&LevelNames(names.into()), options.into(), chunks)
		}
	})
}

fn interval_write_mata(automaton: &IntervalNfa, output: Pin<&mut Output>) -> Status {
	write(output, |chunks| write!(chunks, "{}", **automaton))
}

fn interval_write_dot(
	automaton: &IntervalNfa,
	options: DotOptions,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		if options.decodes_ascii {
			automaton.write_dot(&Ascii, options.into(), chunks)
		} else {
			automaton.write_dot(&Numbers, options.into(), chunks)
		}
	})
}

fn interval_nft_write_mata(nft: &IntervalNft, output: Pin<&mut Output>) -> Status {
	write(output, |chunks| nft.write_mata(chunks))
}

fn interval_nft_write_dot(
	nft: &IntervalNft,
	options: DotOptions,
	output: Pin<&mut Output>,
) -> Status {
	write(output, |chunks| {
		if options.decodes_ascii {
			nft.write_dot(&Ascii, options.into(), chunks)
		} else {
			nft.write_dot(&Numbers, options.into(), chunks)
		}
	})
}
