//! Reading automata in the `.mata` format, with the names of states and symbols that C++ code knows, and the sections
//! of a text that it has split into tokens.

use std::borrow::Cow;
use std::iter;
use std::pin::Pin;
use std::str::Utf8Error;

use ffi::{
	Automaton, AutomatonParts, BitvectorRoute, IntervalNfa, Levels, LineBlock, LineToken,
	NamedTransitions, SectionBody, SectionHeader, SectionStore, StateNames, Status, SymbolReader,
	Text, TextBuffer,
};
use mata_core::Key;
use mata_core::nfa::{self, Draft, IntervalNfaReader, MintermizedNfas, NfaReader, Route};
use mata_core::nft::{IntervalNftReader, NftReader};
use mata_syntax::parser::{
	self, AutomatonKind, FinalStates, Keys, Line, Lines, Named, NamedLevels, NamedToken,
	ParseError, Quotes, Token, quote_name,
};
use mata_types::alphabet::{LevelNameToSymbol, NameToSymbol, Numbers};
use mata_types::{AlphabetError, Level, LevelError, Symbol};

use crate::State;
use crate::bridge::{Shared, assign_text};
use crate::status::{Failure, stored, try_report};

/// The symbols of the names in the alphabets of C++ code.
pub(crate) struct Symbols<'a> {
	reader: Pin<&'a mut ffi::SymbolReader>,
	are_numbers: bool,
}

impl<'a> From<Pin<&'a mut ffi::SymbolReader>> for Symbols<'a> {
	fn from(reader: Pin<&'a mut ffi::SymbolReader>) -> Symbols<'a> {
		Symbols {
			are_numbers: reader.has_only_numbers(),
			reader,
		}
	}
}

impl Symbols<'_> {
	/// The symbol for a name on a level, which can also be a name with a fixed meaning.
	pub(crate) fn read(&mut self, name: &str, level: Level) -> Result<[Symbol; 1], AlphabetError> {
		parser::read_symbol_on_level(name, level, self).map(|symbol| [symbol])
	}
}

/// The alphabets of the levels of a transducer.
impl LevelNameToSymbol for Symbols<'_> {
	#[inline]
	fn symbol_on_level(&mut self, name: &str, level: Level) -> Result<Symbol, AlphabetError> {
		if self.are_numbers {
			return Numbers.symbol_of(name);
		}

		let mut symbol = 0;
		let reader = self.reader.as_mut();

		if reader.find_symbol(name.into(), Shared(level), &mut symbol) {
			Ok(Symbol::new(symbol))
		} else {
			Err(no_symbol(name))
		}
	}

	fn is_same_on_levels(&self) -> bool {
		self.reader.is_same_on_levels()
	}
}

/// The error for a name without a symbol. C++ code throws the exception of the alphabet in its place.
fn no_symbol(name: &str) -> AlphabetError {
	AlphabetError::Other {
		message: format!("the alphabet has no symbol for the name '{name}'"),
	}
}

/// The alphabet of an automaton without levels.
pub(crate) struct PlainSymbols<'a>(Symbols<'a>);

impl<'a> From<Pin<&'a mut ffi::SymbolReader>> for PlainSymbols<'a> {
	fn from(reader: Pin<&'a mut ffi::SymbolReader>) -> PlainSymbols<'a> {
		PlainSymbols(reader.into())
	}
}

impl NameToSymbol for PlainSymbols<'_> {
	#[inline]
	fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
		self.0.symbol_on_level(name, Level::ZERO)
	}
}

/// Reads several NFAs with vectors of bits as symbols, which share the minterms.
#[derive(Debug, Default)]
struct BitvectorReader {
	reader: nfa::BitvectorReader,
	/// The automata that the reader had when it finished.
	finished: Option<MintermizedNfas>,
}

impl BitvectorReader {
	fn add(&mut self, text: Text<'_>, keeps_quotes: bool, route: &mut BitvectorRoute) -> Status {
		try_report(|| {
			*route = match self.reader.add(text.str()?, quotes(keeps_quotes)) {
				Ok(Route::Fast) => BitvectorRoute::Fast,
				Ok(Route::General) => BitvectorRoute::General,
				Err(ParseError::SectionCount { .. } | ParseError::WrongKind { .. }) => {
					BitvectorRoute::Rejected
				}
				Err(error) => return Err(error.into()),
			};

			Ok(())
		})
	}

	fn finish(&mut self) -> Status {
		try_report(|| {
			self.finished = Some(self.reader.finish()?);
			Ok(())
		})
	}

	fn next(
		&mut self,
		names: Pin<&mut StateNames>,
		symbols: Pin<&mut SymbolReader>,
		automaton: &mut Automaton,
	) -> Status {
		try_report(|| {
			let Some(automata) = &mut self.finished else {
				return Ok(());
			};

			if let Some(nfa) =
				automata.next_with(&names.given()?, &mut PlainSymbols::from(symbols))?
			{
				store(nfa, automaton, names);
			}

			Ok(())
		})
	}
}

#[cxx::bridge(namespace = "mata::ffi")]
pub mod ffi {
	/// A key of a section with its values.
	#[derive(Clone, Copy, Debug)]
	struct SectionKey<'a> {
		/// The key.
		key: Text<'a>,
		/// The values.
		values: TextList<'a>,
	}

	/// A token of a line.
	#[derive(Clone, Copy, Debug)]
	struct LineToken<'a> {
		/// The name that the token stands for.
		name: Text<'a>,
		/// Whether the token was in quotes.
		is_quoted: bool,
	}

	/// Lines of the body of a section.
	#[derive(Clone, Copy, Debug)]
	struct LineBlock<'a> {
		/// The tokens of all the lines.
		tokens: LineTokenList<'a>,
		/// Where the tokens of each line end.
		ends: SizeList<'a>,
	}

	/// A transition between states given by their names.
	#[derive(Clone, Copy, Debug)]
	struct NamedTransition<'a> {
		/// The source.
		source: Text<'a>,
		/// The name of the symbol.
		symbol: Text<'a>,
		/// The target.
		target: Text<'a>,
	}

	/// The parts of an automaton other than its transitions by their names, in the order in which the states get their
	/// numbers.
	#[derive(Clone, Copy, Debug)]
	struct AutomatonParts<'a> {
		/// The initial states.
		initial: TextList<'a>,
		/// Final states.
		finals: TextList<'a>,
		/// The levels of the states of a transducer, such as `q0:1`.
		levels: TextList<'a>,
		/// Whether `num_levels` has to give the number of levels of a transducer.
		counts_levels: bool,
		/// The numbers of levels, of which there should be one.
		num_levels: TextList<'a>,
		/// More final states, by a formula in postfix order. It can be empty.
		final_formula: FormulaNodeList<'a>,
	}

	/// How a reader took a text.
	#[derive(Debug)]
	enum BitvectorRoute {
		/// The text is not a single NFA with vectors of bits as symbols. Nothing of it is kept.
		Rejected,
		/// Straight from the text.
		Fast,
		/// Through the intermediate form of the automaton.
		General,
	}

	extern "C++" {
		include!("../parser.hh");
		include!("../text.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type FormulaNodeList<'a> = crate::bridge::Items<'a, crate::formulas::ffi::FormulaNode<'a>>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type Level = crate::bridge::Shared<mata_types::Level>;
		type Levels = crate::bridge::Shared<mata_types::Levels>;
		type LineTokenList<'a> = crate::bridge::Items<'a, crate::parser::ffi::LineToken<'a>>;
		type NamedTransitionList<'a> =
			crate::bridge::Items<'a, crate::parser::ffi::NamedTransition<'a>>;
		type SectionKeyList<'a> = crate::bridge::Items<'a, crate::parser::ffi::SectionKey<'a>>;
		type SizeList<'a> = crate::bridge::Items<'a, usize>;
		type StateList<'a> = crate::bridge::Items<'a, crate::State>;
		type Status = crate::Status;
		type Text<'a> = crate::bridge::Text<'a>;
		type TextBuffer = crate::bridge::TextBuffer;
		type TextList<'a> = crate::bridge::Items<'a, crate::bridge::Text<'a>>;
	}

	unsafe extern "C++" {
		/// The alphabets that translate names to symbols.
		type SymbolReader;
		/// Whether every symbol is named by its number, so that nobody has to look for symbols.
		fn has_only_numbers(self: &SymbolReader) -> bool;
		/// Whether a name stands for the same symbol on all levels.
		fn is_same_on_levels(self: &SymbolReader) -> bool;
		/// Looks for the symbol with a name on a level, which is 0 in an NFA. Returns `false` if there is none.
		fn find_symbol(
			self: Pin<&mut SymbolReader>,
			name: Text,
			level: Level,
			symbol: &mut u32,
		) -> bool;

		/// The names of states that a reader takes from C++ code and gives back.
		type StateNames;
		/// The names given beforehand.
		fn given_names<'a>(self: &'a StateNames) -> TextList<'a>;
		/// The states with these names.
		fn given_states<'a>(self: &'a StateNames) -> StateList<'a>;
		/// Whether anybody wants the names of the states.
		fn are_wanted(self: &StateNames) -> bool;
		/// Takes names one after another in `text`, where each ends, and the states with them.
		fn add(self: Pin<&mut StateNames>, text: Text, ends: SizeList, states: StateList);

		/// The type and the keys of a section.
		type SectionHeader;
		/// The type.
		fn kind<'a>(self: &'a SectionHeader) -> Text<'a>;
		fn keys<'a>(self: &'a SectionHeader) -> SectionKeyList<'a>;

		/// The body of a section.
		type SectionBody;
		/// How many lines are left.
		fn num_lines(self: &SectionBody) -> usize;
		/// The next lines, of which there are none at the end.
		fn next_block<'a>(self: Pin<&'a mut SectionBody>) -> LineBlock<'a>;

		/// The transitions of an automaton by their names.
		type NamedTransitions;
		/// The number of all transitions, or of the lines with them.
		fn num_transitions(self: &NamedTransitions) -> usize;
		/// The next transitions, of which there are none at the end or if C++ code threw an exception.
		fn next_block<'a>(self: Pin<&'a mut NamedTransitions>) -> NamedTransitionList<'a>;
		/// Whether C++ code threw an exception.
		fn has_failed(self: &NamedTransitions) -> bool;

		/// Where the lines of a text go. The functions return `false` if C++ code threw an exception.
		type SectionStore;
		/// Starts a section with its type.
		fn start_section(self: Pin<&mut SectionStore>, kind: Text) -> bool;
		/// Adds values of a key to the section.
		fn add_values(self: Pin<&mut SectionStore>, key: Text, values: TextList) -> bool;
		/// Adds lines to the body of the section. The line at each index has its text from the first to the last token
		/// in `sources`, where its names lie, except for those with escapes.
		fn add_lines(self: Pin<&mut SectionStore>, sources: TextList, lines: LineBlock) -> bool;
	}

	extern "Rust" {
		/// Stores a name as a token of the `.mata` format, in quotes if it needs them.
		#[cxx_name = "quote_name"]
		fn store_quoted_name(name: Text, token: Pin<&mut TextBuffer>) -> Status;
	}

	// The functions read the only automaton in a text or build one from its parts. They hand the names of its states
	// over. Names in quotes on the body lines keep the quotes if `keeps_quotes`.
	//
	// Those for transducers check that there is a level, and those for transducers over intervals also that no state is on
	// a level that is too high.
	extern "Rust" {
		/// Reads an NFA.
		fn read_mata(
			text: Text,
			keeps_quotes: bool,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
		) -> Status;

		/// Reads an NFA with plain transitions. Any other text, also a malformed one, sets `is_read` to false and stores
		/// nothing.
		fn read_explicit_mata(
			text: Text,
			keeps_quotes: bool,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
			is_read: &mut bool,
		) -> Status;

		/// Reads a transducer.
		fn nft_read_mata(
			text: Text,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
			levels: &mut Levels,
		) -> Status;

		/// Reads a transducer with plain transitions. Any other text, also a malformed one, sets `is_read` to false and
		/// stores nothing.
		fn nft_read_explicit_mata(
			text: Text,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
			levels: &mut Levels,
			is_read: &mut bool,
		) -> Status;

		/// Reads an automaton over intervals.
		#[cxx_name = "read_mata"]
		fn interval_read_mata(
			text: Text,
			keeps_quotes: bool,
			names: Pin<&mut StateNames>,
			automaton: &mut IntervalNfa,
		) -> Status;

		/// Reads a transducer over intervals.
		#[cxx_name = "nft_read_mata"]
		fn interval_nft_read_mata(
			text: Text,
			keeps_quotes: bool,
			names: Pin<&mut StateNames>,
			automaton: &mut IntervalNfa,
			levels: &mut Levels,
		) -> Status;

		/// Builds an NFA.
		fn build_from_parts(
			parts: &AutomatonParts,
			transitions: Pin<&mut NamedTransitions>,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
		) -> Status;

		/// Builds a transducer.
		fn nft_build_from_parts(
			parts: &AutomatonParts,
			transitions: Pin<&mut NamedTransitions>,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
			levels: &mut Levels,
		) -> Status;

		/// Builds an automaton over intervals, where the symbols are labels, and without the levels.
		#[cxx_name = "build_from_parts"]
		fn interval_build_from_parts(
			parts: &AutomatonParts,
			transitions: Pin<&mut NamedTransitions>,
			names: Pin<&mut StateNames>,
			automaton: &mut IntervalNfa,
		) -> Status;

		/// Builds a transducer over intervals, where the symbols are labels.
		#[cxx_name = "nft_build_from_parts"]
		fn interval_nft_build_from_parts(
			parts: &AutomatonParts,
			transitions: Pin<&mut NamedTransitions>,
			names: Pin<&mut StateNames>,
			automaton: &mut IntervalNfa,
			levels: &mut Levels,
		) -> Status;

		/// Reads several NFAs with vectors of bits as symbols, which share the minterms.
		type BitvectorReader;
		/// Makes a reader without automata.
		fn new_bitvector_reader() -> Box<BitvectorReader>;
		/// Reads the only NFA in a text and stores how it was read.
		fn add(
			self: &mut BitvectorReader,
			text: Text,
			keeps_quotes: bool,
			route: &mut BitvectorRoute,
		) -> Status;
		/// Splits the vectors into minterms. The automata read so far then come one by one from `next`.
		fn finish(self: &mut BitvectorReader) -> Status;
		/// Stores the next automaton if there is one.
		fn next(
			self: &mut BitvectorReader,
			names: Pin<&mut StateNames>,
			symbols: Pin<&mut SymbolReader>,
			automaton: &mut Automaton,
		) -> Status;

		/// Stores all lines with a token of a text and how much of the text was read.
		///
		/// Unless `reads_all`, only the first section is read.
		fn read_sections(
			text: Text,
			keeps_quotes: bool,
			reads_all: bool,
			sections: Pin<&mut SectionStore>,
			num_read: &mut usize,
		) -> Status;
	}
}

impl StateNames {
	/// The names given beforehand with their states, without those for the number that is no state.
	pub(crate) fn given(&self) -> Result<Vec<(&str, State)>, Utf8Error> {
		let names = self.given_names();
		let states = self.given_states();
		let mut given = Vec::with_capacity(names.len());

		for (name, &state) in iter::zip(names.items(), states.items()) {
			let name = name.str()?;

			if state.index() < State::MAX_STATES {
				given.push((name, state));
			}
		}

		Ok(given)
	}

	/// Hands all names over if anybody wants them.
	pub(crate) fn store(self: Pin<&mut StateNames>, names: &parser::StateNames) {
		if !self.are_wanted() {
			return;
		}

		let mut text = String::new();
		let mut ends = Vec::new();
		let mut states = Vec::new();

		for (name, state) in names.iter() {
			text.push_str(&name);
			ends.push(text.len());
			states.push(state);
		}

		self.add(
			text.as_str().into(),
			ends.as_slice().into(),
			states.as_slice().into(),
		);
	}
}

fn store_quoted_name(name: Text<'_>, token: Pin<&mut TextBuffer>) -> Status {
	try_report(|| {
		assign_text(token, (&*quote_name(name.str()?)).into());
		Ok(())
	})
}

impl SectionHeader {
	/// The keys with their values.
	pub(crate) fn to_keys(&self) -> Result<Keys<'_>, Utf8Error> {
		self.keys()
			.items()
			.iter()
			.map(|section_key| {
				let values = section_key.values.strs()?;

				Ok((
					section_key.key.str()?,
					values.into_iter().map(Cow::from).collect(),
				))
			})
			.collect()
	}
}

impl<'a> LineToken<'a> {
	fn read(&self) -> Result<NamedToken<'a>, Utf8Error> {
		let name = self.name.str()?;

		Ok(if self.is_quoted {
			NamedToken::Quoted(name.into())
		} else {
			NamedToken::Plain(name)
		})
	}
}

impl<'a> LineBlock<'a> {
	/// Calls `on_line` with the tokens of each line.
	pub(crate) fn for_each_line(
		&self,
		mut on_line: impl FnMut(&[NamedToken<'a>]) -> Result<(), Failure>,
	) -> Result<(), Failure> {
		let mut rest = self.tokens.items().iter();
		let mut tokens = Vec::new();
		let mut start = 0;

		for &end in self.ends.items() {
			tokens.clear();

			for token in rest.by_ref().take(end - start) {
				tokens.push(token.read()?);
			}

			on_line(&tokens)?;
			start = end;
		}

		Ok(())
	}
}

impl SectionBody {
	/// Calls `on_block` with all lines, block by block.
	pub(crate) fn for_each_block(
		mut self: Pin<&mut SectionBody>,
		mut on_block: impl FnMut(LineBlock<'_>) -> Result<(), Failure>,
	) -> Result<(), Failure> {
		while self.num_lines() > 0 {
			on_block(self.as_mut().next_block())?;
		}

		Ok(())
	}
}

/// How many lines are handed over at once.
const LINES_PER_BLOCK: usize = 1024;

/// Lines of the body of a section on their way to C++ code.
#[derive(Debug, Default)]
struct BodyLines<'a> {
	sources: Vec<Text<'a>>,
	/// The names of the tokens of all lines, and whether each was in quotes.
	names: Vec<(Cow<'a, str>, bool)>,
	/// Where the names of each line end.
	ends: Vec<usize>,
}

impl<'a> BodyLines<'a> {
	/// Adds a line of `text`.
	fn push(&mut self, text: &'a str, tokens: &[Token<'a>], quotes: Quotes) {
		let offset = |token: &Token<'_>| token.source().as_ptr().addr() - text.as_ptr().addr();
		let last = &tokens[tokens.len() - 1];
		let end = offset(last) + last.source().len();

		self.sources.push(text[offset(&tokens[0])..end].into());
		self.names.extend(
			tokens
				.iter()
				.map(|token| (token.name(quotes), token.is_quoted())),
		);
		self.ends.push(self.names.len());
	}

	/// Hands the lines over.
	fn store(&mut self, sections: Pin<&mut SectionStore>) -> Result<(), Failure> {
		let tokens = self
			.names
			.iter()
			.map(|(name, is_quoted)| LineToken {
				name: (&**name).into(),
				is_quoted: *is_quoted,
			})
			.collect::<Vec<_>>();

		let lines = LineBlock {
			tokens: tokens.as_slice().into(),
			ends: self.ends.as_slice().into(),
		};

		stored(sections.add_lines(self.sources.as_slice().into(), lines))?;

		self.sources.clear();
		self.names.clear();
		self.ends.clear();

		Ok(())
	}
}

impl AutomatonParts<'_> {
	/// The automaton of kind `kind` and the levels of its states, which only a transducer has.
	///
	/// `read_keys` gives the symbols or the intervals for the name of a symbol on a level.
	fn build<K: Key, Keys: IntoIterator<Item = K>, E>(
		&self,
		kind: AutomatonKind,
		transitions: Pin<&mut NamedTransitions>,
		names: &StateNames,
		mut read_keys: impl FnMut(&str, Level) -> Result<Keys, E>,
	) -> Result<(Named<mata_core::Automaton<K>>, mata_types::Levels), Failure>
	where
		ParseError: From<E>,
	{
		let level_names;

		let levels = match kind {
			AutomatonKind::Nfa => NamedLevels {
				num_levels: 1,
				levels: Vec::new(),
			},
			AutomatonKind::Nft => {
				level_names = self.levels.strs()?;
				let num_levels = self.counts_levels.then(|| self.num_levels.strs());

				NamedLevels::from_values(&level_names, num_levels.transpose()?.as_deref())?
			}
		};

		// A transition has two states, which bounds the numbers worth indexing.
		let num_transitions = transitions.num_transitions();
		let names = parser::StateNames::with_max_number(names.given()?, 2 * num_transitions);
		let mut draft = Draft::new(levels.num_levels, names);

		for name in self.initial.strs()? {
			draft.add_initial(name)?;
		}

		draft.add_finals(&FinalStates::Named(self.finals.strs()?))?;

		draft.add_levels(&levels.levels)?;
		draft.reserve(num_transitions);
		transitions.for_each(|source, symbol, target| {
			draft.add_transitions(source, target, |level| read_keys(symbol, level))
		})?;

		if let Some(formula) = self.final_formula.formula()? {
			draft.add_finals(&formula.view().try_into()?)?;
		}

		Ok(draft.into_parts())
	}
}

impl NamedTransitions {
	/// Calls `add` with the source, the symbol and the target of every transition.
	fn for_each(
		mut self: Pin<&mut NamedTransitions>,
		mut add: impl FnMut(&str, &str, &str) -> Result<(), ParseError>,
	) -> Result<(), Failure> {
		loop {
			let block = self.as_mut().next_block();

			if block.is_empty() {
				break;
			}

			for transition in block.items() {
				add(
					transition.source.str()?,
					transition.symbol.str()?,
					transition.target.str()?,
				)?;
			}
		}

		if self.has_failed() {
			return Err(Failure::runtime("the transitions cannot be read"));
		}

		Ok(())
	}
}

fn quotes(are_kept: bool) -> Quotes {
	if are_kept { Quotes::Keep } else { Quotes::Drop }
}

fn read_mata(
	text: Text<'_>,
	keeps_quotes: bool,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
) -> Status {
	try_report(|| {
		let nfa = NfaReader::new()
			.with_names(&names.given()?)
			.with_quotes(quotes(keeps_quotes))
			.read(text.str()?, &mut PlainSymbols::from(symbols))?;

		store(nfa, automaton, names);

		Ok(())
	})
}

fn read_explicit_mata(
	text: Text<'_>,
	keeps_quotes: bool,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
	is_read: &mut bool,
) -> Status {
	try_report(|| {
		let given = names.given()?;
		let reader = NfaReader::new()
			.with_names(&given)
			.with_quotes(quotes(keeps_quotes));

		let nfa = text.str().map_or(Ok(None), |text| {
			reader.read_explicit(text, &mut PlainSymbols::from(symbols))
		});

		let nfa = if_read(nfa)?;
		*is_read = nfa.is_some();

		if let Some(nfa) = nfa {
			store(nfa, automaton, names);
		}

		Ok(())
	})
}

fn nft_read_mata(
	text: Text<'_>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
	levels: &mut Levels,
) -> Status {
	try_report(|| {
		let parts = NftReader::new()
			.with_names(&names.given()?)
			.read_parts(text.str()?, &mut Symbols::from(symbols))?;

		store_nft(parts, automaton, levels, names)
	})
}

fn nft_read_explicit_mata(
	text: Text<'_>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
	levels: &mut Levels,
	is_read: &mut bool,
) -> Status {
	try_report(|| {
		let given = names.given()?;
		let reader = NftReader::new().with_names(&given);

		let parts = text.str().map_or(Ok(None), |text| {
			reader.read_explicit_parts(text, &mut Symbols::from(symbols))
		});

		let parts = if_read(parts)?;
		*is_read = parts.is_some();

		match parts {
			Some(parts) => store_nft(parts, automaton, levels, names),
			None => Ok(()),
		}
	})
}

/// Takes a malformed text for one that was not read. The other errors do not depend on the reader.
fn if_read<T>(read: Result<Option<T>, ParseError>) -> Result<Option<T>, ParseError> {
	match read {
		Err(ParseError::Alphabet(_) | ParseError::TooManyStates) | Ok(_) => read,
		Err(_) => Ok(None),
	}
}

fn interval_read_mata(
	text: Text<'_>,
	keeps_quotes: bool,
	names: Pin<&mut StateNames>,
	automaton: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		let nfa = IntervalNfaReader::new()
			.with_names(&names.given()?)
			.with_quotes(quotes(keeps_quotes))
			.read(text.str()?)?;

		store(nfa, automaton, names);

		Ok(())
	})
}

fn interval_nft_read_mata(
	text: Text<'_>,
	keeps_quotes: bool,
	names: Pin<&mut StateNames>,
	automaton: &mut IntervalNfa,
	levels: &mut Levels,
) -> Status {
	try_report(|| {
		let parts = IntervalNftReader::new()
			.with_names(&names.given()?)
			.with_quotes(quotes(keeps_quotes))
			.read_parts(text.str()?)?;

		store_interval_nft(parts, automaton, levels, names)
	})
}

fn build_from_parts(
	parts: &AutomatonParts<'_>,
	transitions: Pin<&mut NamedTransitions>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
) -> Status {
	try_report(|| {
		let mut symbols = Symbols::from(symbols);
		let read_symbol = |name: &str, level| symbols.read(name, level);
		let (nfa, _) = parts.build(AutomatonKind::Nfa, transitions, &names, read_symbol)?;
		store(nfa, automaton, names);

		Ok(())
	})
}

fn nft_build_from_parts(
	parts: &AutomatonParts<'_>,
	transitions: Pin<&mut NamedTransitions>,
	names: Pin<&mut StateNames>,
	symbols: Pin<&mut SymbolReader>,
	automaton: &mut Automaton,
	levels: &mut Levels,
) -> Status {
	try_report(|| {
		let mut symbols = Symbols::from(symbols);
		let read_symbol = |name: &str, level| symbols.read(name, level);
		let nft = parts.build(AutomatonKind::Nft, transitions, &names, read_symbol)?;

		store_nft(nft, automaton, levels, names)
	})
}

fn interval_build_from_parts(
	parts: &AutomatonParts<'_>,
	transitions: Pin<&mut NamedTransitions>,
	names: Pin<&mut StateNames>,
	automaton: &mut IntervalNfa,
) -> Status {
	try_report(|| {
		let read_label = |label: &str, _| parser::read_label(label);
		let (nfa, _) = parts.build(AutomatonKind::Nfa, transitions, &names, read_label)?;
		store(nfa, automaton, names);

		Ok(())
	})
}

fn interval_nft_build_from_parts(
	parts: &AutomatonParts<'_>,
	transitions: Pin<&mut NamedTransitions>,
	names: Pin<&mut StateNames>,
	automaton: &mut IntervalNfa,
	levels: &mut Levels,
) -> Status {
	try_report(|| {
		let read_label = |label: &str, _| parser::read_tape_label(label);
		let nft = parts.build(AutomatonKind::Nft, transitions, &names, read_label)?;

		store_interval_nft(nft, automaton, levels, names)
	})
}

fn new_bitvector_reader() -> Box<BitvectorReader> {
	Box::default()
}

fn read_sections(
	text: Text<'_>,
	keeps_quotes: bool,
	reads_all: bool,
	mut sections: Pin<&mut SectionStore>,
	num_read: &mut usize,
) -> Status {
	try_report(|| {
		let text = text.str()?;
		let mut lines = Lines::new(text);
		let mut body = BodyLines::default();

		while let Some(kind) = lines.next_kind()? {
			stored(sections.as_mut().start_section(kind.into()))?;

			while let Some(line) = lines.next_line()? {
				match line {
					Line::Key { key, values } => {
						let values = values
							.iter()
							.map(|value| value.name(Quotes::Drop))
							.collect::<Vec<_>>();

						let values = values
							.iter()
							.map(|value| Text::from(&**value))
							.collect::<Vec<_>>();

						stored(
							sections
								.as_mut()
								.add_values(key.into(), values.as_slice().into()),
						)?;
					}
					Line::Body(tokens) => {
						body.push(text, tokens, quotes(keeps_quotes));

						if body.ends.len() == LINES_PER_BLOCK {
							body.store(sections.as_mut())?;
						}
					}
				}
			}

			body.store(sections.as_mut())?;

			if !reads_all {
				break;
			}
		}

		*num_read = text.len() - lines.rest().len();

		Ok(())
	})
}

fn store<K: Key>(
	read: Named<mata_core::Automaton<K>>,
	automaton: &mut Shared<mata_core::Automaton<K>>,
	names: Pin<&mut StateNames>,
) {
	**automaton = read.automaton;
	names.store(&read.names);
}

fn store_nft<K: Key>(
	(read, read_levels): (Named<mata_core::Automaton<K>>, mata_types::Levels),
	automaton: &mut Shared<mata_core::Automaton<K>>,
	levels: &mut Levels,
	names: Pin<&mut StateNames>,
) -> Result<(), Failure> {
	// A level that is too high stays, as C++ code can also set the number of levels later.
	if read_levels.num_levels() == 0 {
		return Err(ParseError::from(LevelError::NoLevels).into());
	}

	store(read, automaton, names);
	**levels = read_levels;

	Ok(())
}

fn store_interval_nft(
	read: (Named<mata_core::IntervalNfa>, mata_types::Levels),
	automaton: &mut IntervalNfa,
	levels: &mut Levels,
	names: Pin<&mut StateNames>,
) -> Result<(), Failure> {
	let (_, read_levels) = &read;

	if read_levels.num_levels() > 0 {
		read_levels.check_range().map_err(ParseError::from)?;
	}

	store_nft(read, automaton, levels, names)
}
