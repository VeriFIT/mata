//! Transducers as text in the `.mata` format.
//!
//! A [reader](NftReader) takes a whole text, and a [builder](NftBuilder) the parts of a transducer one after the other.
//! A transducer writes itself as its [`Display`](fmt::Display) form.

use std::str::FromStr;
use std::{fmt, iter};

use super::{IntervalNft, Levels, Nft, Transducer};
use crate::alphabet::{LevelNameToSymbol, LevelSymbolToName, Numbers};
use crate::nfa::{
    DotOptions, Draft, PrintError, read_all, read_intervals, refuse_intervals, write_automaton,
    write_graph, write_initial_and_finals, write_interval_graph, write_levels_of, write_num_levels,
    write_transitions,
};
use crate::parser::{
    AutomatonKind, ExplicitReader, FinalStates, Lines, Named, ParseError, Quotes, Section,
    StateNames, Token, read_symbol_on_level, read_tape_label, symbol_name, write_tape_label,
};
use crate::{Automaton, Interval, IntervalNfa, Key, Level, LevelError, Nfa, State, Symbol};

/// Builds a transducer from states and symbols given by names.
///
/// The states are numbered in the order in which they come. Nothing is read into the names, which can be any strings.
///
/// ```
/// use mata_core::nft::NftBuilder;
/// use mata_core::parser::StateNames;
/// use mata_core::Alphabet;
///
/// let mut alphabets = [Alphabet::from_names(["a"])?, Alphabet::from_names(["b", "a"])?];
/// let mut builder = NftBuilder::new(2, StateNames::default(), &mut alphabets[..]);
/// builder.add_initial("start")?;
/// builder.add_level("inner", 1)?;
/// builder.add_transition("start", "a", "inner")?;
/// builder.add_transition("inner", "a", "start")?;
/// let nft = builder.build()?.automaton;
///
/// // The two levels have different symbols with the name a.
/// assert!(nft.automaton().delta.contains(0, 0_u32, 1));
/// assert!(nft.automaton().delta.contains(1, 1_u32, 0));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct NftBuilder<'a, A: ?Sized> {
    draft: Draft<Symbol>,
    alphabet: &'a mut A,
}

impl<'a, A: LevelNameToSymbol + ?Sized> NftBuilder<'a, A> {
    /// Starts a transducer with `num_levels` levels with the states in `names`. The names of the symbols are translated
    /// by `alphabet`.
    pub fn new(num_levels: usize, names: StateNames, alphabet: &'a mut A) -> NftBuilder<'a, A> {
        NftBuilder {
            draft: Draft::new(num_levels, names),
            alphabet,
        }
    }

    /// Puts the state `name` on `level`. A state is on level 0 before.
    ///
    /// The levels of the states with transitions are given first, as they decide what the names of the symbols mean.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_level(
        &mut self,
        name: impl AsRef<str>,
        level: impl Into<Level>,
    ) -> Result<(), ParseError> {
        self.draft.add_level(name.as_ref(), level.into())
    }

    /// Makes the state `name` initial.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_initial(&mut self, name: impl AsRef<str>) -> Result<(), ParseError> {
        self.draft.add_initial(name.as_ref())
    }

    /// Makes the states that `final_states` describes final. If it excludes some, the others are those that have names
    /// already.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_finals(&mut self, final_states: &FinalStates<'_>) -> Result<(), ParseError> {
        self.draft.add_finals(final_states)
    }

    /// Adds the transition from the state `source` under the symbol `symbol` to the state `target`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the alphabet has no symbol for a name on the level of the source or if no number is left for
    /// a new state.
    pub fn add_transition(
        &mut self,
        source: impl AsRef<str>,
        symbol: impl AsRef<str>,
        target: impl AsRef<str>,
    ) -> Result<(), ParseError> {
        let read_symbol = |level| {
            read_symbol_on_level(symbol.as_ref(), level, self.alphabet).map(|symbol| [symbol])
        };

        self.draft
            .add_transitions(source.as_ref(), target.as_ref(), read_symbol)
    }

    /// The transducer.
    ///
    /// # Errors
    ///
    /// A [`LevelError`] if the levels break a rule.
    pub fn build(self) -> Result<Named<Nft>, LevelError> {
        let (automaton, levels) = self.draft.into_parts();
        on_levels(automaton, levels)
    }
}

/// Reads a transducer from a text in the `.mata` format.
///
/// The states are numbered as their names come, first the initial states, then the final ones, those with a level, and
/// those of the transitions. A name can be any string. A text of the type `NFT-intervals` is for an
/// [`IntervalNftReader`].
///
/// ```
/// use mata_core::nft::NftReader;
/// use mata_core::{Alphabet, Level, State};
///
/// let text = "@NFT-explicit\n%Initial p\n%Final p\n%Levels q:1\n%LevelsNum 2\np a q\nq b p\n";
/// let mut alphabet = Alphabet::new();
/// let named = NftReader::new().with_names(&[("q", State::from(3))]).read(text, &mut alphabet)?;
///
/// assert_eq!(*named.automaton.automaton().initial, [State::from(0)]);
/// assert_eq!(named.automaton.levels().level(3), Level::new(1));
/// assert_eq!(alphabet.len(), 2);
/// # Ok::<(), mata_core::parser::ParseError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct NftReader<'n> {
    names: &'n [(&'n str, State)],
}

impl<'n> NftReader<'n> {
    /// A reader that gives all states new numbers.
    #[must_use]
    pub const fn new() -> NftReader<'n> {
        NftReader { names: &[] }
    }

    /// Sets the states that have names beforehand. A state counts as used once the text names it.
    #[must_use]
    pub const fn with_names(mut self, names: &'n [(&'n str, State)]) -> NftReader<'n> {
        self.names = names;
        self
    }

    /// Reads the only transducer in `text`. The names of its symbols are translated by `alphabet`, on the levels of the
    /// source states.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single transducer over symbols, is malformed, if its levels break a rule, or
    /// if the alphabet has no symbol for a name.
    pub fn read(
        &self,
        text: impl AsRef<str>,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<Named<Nft>, ParseError> {
        let (automaton, levels) = self.read_parts(text.as_ref(), alphabet)?;
        on_levels(automaton, levels).map_err(ParseError::from)
    }

    /// Reads all transducers in `text`, in their order.
    ///
    /// # Errors
    ///
    /// The errors of [`read`](NftReader::read) for the transducers, and one for any other section.
    pub fn read_all(
        &self,
        text: impl AsRef<str>,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<Vec<Named<Nft>>, ParseError> {
        let mut lines = Lines::new(text.as_ref());

        iter::from_fn(|| lines.next_section())
            .map(|section| self.read(section, alphabet))
            .collect()
    }

    /// Does the same as [`read`](NftReader::read), but gives the parts of the transducer without checking the levels.
    ///
    /// There is one level for each state.
    ///
    /// # Errors
    ///
    /// The errors of `read`, but not those of the levels.
    #[doc(hidden)]
    pub fn read_parts(
        &self,
        text: &str,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<(Named<Nfa>, Levels), ParseError> {
        if let Some(parts) = self.read_explicit_parts(text, alphabet)? {
            return Ok(parts);
        }

        let section = Section::only(text, AutomatonKind::Nft)?;
        refuse_intervals(&section, "NFT")?;

        if !AutomatonKind::Nft.is_explicit_type(section.kind) {
            return Err(ParseError::UnsupportedNft);
        }

        section.check_keys(AutomatonKind::Nft)?;

        self.number(&section, alphabet)
    }

    /// Reads the parts of the only transducer in `text` with an [`ExplicitReader`]. `None` if the text leaves the part
    /// of the format that it covers.
    ///
    /// There is one level for each state, but the levels are not checked.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is malformed or if the alphabet has no symbol for a name.
    #[doc(hidden)]
    pub fn read_explicit_parts(
        &self,
        text: &str,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<Option<(Named<Nfa>, Levels)>, ParseError> {
        let reader = ExplicitReader::new(AutomatonKind::Nft, text, alphabet)
            .with_names(self.names_for(text.len() / 4));

        let mut parts = read_all(reader)?;

        if let Some((automaton, levels)) = &mut parts {
            levels.extend_to(automaton.automaton.num_states());
        }

        Ok(parts)
    }

    /// Numbers the states and symbols of the transducer in `section`.
    fn number(
        &self,
        section: &Section<'_>,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<(Named<Nfa>, Levels), ParseError> {
        // A transition has two states, which bounds the numbers worth indexing.
        let names = self.names_for(2 * section.lines().len());
        let draft = Draft::from_keys(section, AutomatonKind::Nft, names)?;
        let mut builder = NftBuilder { draft, alphabet };

        for line in section.lines() {
            let [source, symbol, target] = line else {
                return Err(malformed(line));
            };

            let [source, symbol, target] =
                [source, symbol, target].map(|token| token.name(Quotes::Drop));

            builder.add_transition(&source, &symbol, &target)?;
        }

        Ok(builder.draft.into_parts())
    }

    /// The names given beforehand, where numbers up to `max_number` are worth indexing.
    fn names_for(&self, max_number: usize) -> StateNames {
        StateNames::with_max_number(self.names.iter().copied(), max_number)
    }
}

impl Nft {
    /// Reads the only transducer in `text`, which is in the `.mata` format. The names of its symbols are translated by
    /// `alphabet`, on the levels of the source states.
    ///
    /// Read transducers that are compared or combined with the same alphabet, for the reason given at
    /// [`parse`](Nfa::parse) of an [`Nfa`].
    ///
    /// [`NftReader`] has more options and gives the names of the states. An [`IntervalNft`] is read by its [`FromStr`].
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single transducer over symbols, is malformed, if its levels break a rule, or
    /// if the alphabet has no symbol for a name.
    ///
    /// ```
    /// use mata_core::parser::ParseError;
    /// use mata_core::{Alphabet, Nft, State};
    ///
    /// let text = "@NFT\n%Initial q0\n%Final q0\n%LevelsNum 3\nq0 a q0\n";
    /// let nft = Nft::parse(text, &mut Alphabet::new())?;
    /// assert_eq!(nft.levels().num_levels(), 3);
    /// assert!(nft.has_jumps());
    /// # Ok::<(), ParseError>(())
    /// ```
    pub fn parse(
        text: impl AsRef<str>,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<Nft, ParseError> {
        NftReader::new()
            .read(text, alphabet)
            .map(|named| named.automaton)
    }
}

/// Reads a transducer over intervals from a text in the `.mata` format.
///
/// The states are numbered as their names come, first the initial states, then the final ones, those with a level, and
/// those of the transitions. A transition has one label or several ones with `|` between them, in the form that
/// [`read_label`](crate::parser::read_label) reads, or `<dntcr>` for [`DONT_CARE`](Symbol::DONT_CARE).
///
/// ```
/// use mata_core::nft::IntervalNftReader;
/// use mata_core::{Level, State};
///
/// let text = "@NFT-intervals\n%Initial p\n%Final p\n%Levels q:1\n%LevelsNum 2\np [a-z] | 0 q\nq <dntcr> p\n";
/// let named = IntervalNftReader::new().with_names(&[("q", State::from(3))]).read(text)?;
/// let nft = named.automaton;
///
/// assert_eq!(nft.levels().level(3), Level::new(1));
/// assert_eq!(nft.automaton().delta[0].targets('0'), [State::from(3)]);
/// # Ok::<(), mata_core::parser::ParseError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct IntervalNftReader<'n> {
    names: &'n [(&'n str, State)],
    quotes: Quotes,
}

impl<'n> IntervalNftReader<'n> {
    /// A reader that gives all states new numbers and drops the quotes around names.
    #[must_use]
    pub fn new() -> IntervalNftReader<'n> {
        IntervalNftReader {
            names: &[],
            quotes: Quotes::default(),
        }
    }

    /// Sets the states that have names beforehand. A state counts as used once the text names it.
    #[must_use]
    pub const fn with_names(mut self, names: &'n [(&'n str, State)]) -> IntervalNftReader<'n> {
        self.names = names;
        self
    }

    /// Sets whether names of states in quotes on the body lines keep the quotes. They do not by default.
    #[must_use]
    pub const fn with_quotes(mut self, quotes: Quotes) -> IntervalNftReader<'n> {
        self.quotes = quotes;
        self
    }

    /// Reads the only transducer in `text`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single transducer over intervals, is malformed or if its levels break a
    /// rule.
    pub fn read(&self, text: impl AsRef<str>) -> Result<Named<IntervalNft>, ParseError> {
        let (automaton, levels) = self.read_parts(text.as_ref())?;
        on_levels(automaton, levels).map_err(ParseError::from)
    }

    /// Does the same as [`read`](IntervalNftReader::read), but gives the parts of the transducer without checking the
    /// levels.
    ///
    /// There is one level for each state.
    ///
    /// # Errors
    ///
    /// The errors of `read`, but not those of the levels.
    #[doc(hidden)]
    pub fn read_parts(&self, text: &str) -> Result<(Named<IntervalNfa>, Levels), ParseError> {
        let draft = read_intervals(text, AutomatonKind::Nft, self.names, self.quotes)?;
        Ok(draft.into_parts())
    }
}

/// Reads the only transducer in a text in the `.mata` format whose symbols are numbers, as [`Display`](fmt::Display)
/// writes them. [`parse`](Nft::parse) reads names.
impl FromStr for Nft {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Nft, ParseError> {
        Nft::parse(text, &mut Numbers)
    }
}

/// Reads the only transducer in a text in the `.mata` format.
///
/// [`IntervalNftReader`] has more options and gives the names of the states.
impl FromStr for IntervalNft {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<IntervalNft, ParseError> {
        IntervalNftReader::new()
            .read(text)
            .map(|named| named.automaton)
    }
}

/// Builds a transducer over intervals from states given by names and transitions with labels.
///
/// The states are numbered in the order in which they come. Nothing is read into the names, which can be any strings.
///
/// ```
/// use mata_core::nft::IntervalNftBuilder;
/// use mata_core::parser::StateNames;
/// use mata_core::{State, Symbol};
///
/// let mut builder = IntervalNftBuilder::new(2, StateNames::default());
/// builder.add_initial("start")?;
/// builder.add_level("inner", 1)?;
/// builder.add_transition("start", "[a-z]", "inner")?;
/// builder.add_transition("inner", "<dntcr>", "start")?;
/// let nft = builder.build()?.automaton;
///
/// let [start, inner] = [0, 1].map(State::from);
/// assert_eq!(nft.automaton().delta[start].targets('k'), [inner]);
/// assert_eq!(nft.automaton().delta[inner].targets(Symbol::DONT_CARE), [start]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct IntervalNftBuilder {
    draft: Draft<Interval>,
}

impl IntervalNftBuilder {
    /// Starts a transducer with `num_levels` levels with the states in `names`.
    #[must_use]
    pub fn new(num_levels: usize, names: StateNames) -> IntervalNftBuilder {
        IntervalNftBuilder {
            draft: Draft::new(num_levels, names),
        }
    }

    /// Puts the state `name` on `level`. A state is on level 0 before.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_level(
        &mut self,
        name: impl AsRef<str>,
        level: impl Into<Level>,
    ) -> Result<(), ParseError> {
        self.draft.add_level(name.as_ref(), level.into())
    }

    /// Makes the state `name` initial.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_initial(&mut self, name: impl AsRef<str>) -> Result<(), ParseError> {
        self.draft.add_initial(name.as_ref())
    }

    /// Makes the states that `final_states` describes final. If it excludes some, the others are those that have names
    /// already.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_finals(&mut self, final_states: &FinalStates<'_>) -> Result<(), ParseError> {
        self.draft.add_finals(final_states)
    }

    /// Adds the transitions from the state `source` to the state `target` under the symbols of `label`, which is
    /// `<dntcr>` for [`DONT_CARE`](Symbol::DONT_CARE) or a label that [`read_label`](crate::parser::read_label)
    /// reads.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the label is malformed or if no number is left for a new state.
    pub fn add_transition(
        &mut self,
        source: impl AsRef<str>,
        label: impl AsRef<str>,
        target: impl AsRef<str>,
    ) -> Result<(), ParseError> {
        let read_label = |_| read_tape_label(label.as_ref());

        self.draft
            .add_transitions(source.as_ref(), target.as_ref(), read_label)
    }

    /// The transducer.
    ///
    /// # Errors
    ///
    /// A [`LevelError`] if the levels break a rule.
    pub fn build(self) -> Result<Named<IntervalNft>, LevelError> {
        let (automaton, levels) = self.draft.into_parts();
        on_levels(automaton, levels)
    }
}

/// Writes the transducer in the `.mata` format, where the state 5 is called `q5` and symbols are their numbers.
impl fmt::Display for Nft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_mata(&Numbers, f).map_err(|_| fmt::Error)
    }
}

impl Nft {
    /// Writes the transducer in the `.mata` format, where the state 5 is called `q5` and the names of the symbols come
    /// from `names`.
    ///
    /// A transducer does not keep the names that its states had in a text. [`NftReader`] gives them. To
    /// [`parse`](Nft::parse) the text with the same names gives a transducer for the same words.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    ///
    /// ```
    /// use mata_core::Nft;
    /// use mata_core::alphabet::Numbers;
    ///
    /// let nft = Nft::identity([7_u32], 2)?;
    /// let mut text = String::new();
    /// nft.write_mata(&Numbers, &mut text)?;
    /// assert_eq!(text, nft.to_string());
    ///
    /// let lines = text.lines().skip(4).collect::<Vec<_>>();
    /// assert_eq!(lines, ["%Levels q0:0 q1:1", "%LevelsNum 2", "q0 7 q1", "q1 7 q0"]);
    /// assert!(Nft::parse(&text, &mut Numbers)?.is_identical(&nft));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn write_mata(
        &self,
        names: &(impl LevelSymbolToName + ?Sized),
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        write_automaton(&self.automaton, Some(&self.levels), names, output)
    }

    /// Writes the transducer as a graph in the DOT format. The names of the symbols come from `names`.
    ///
    /// All transitions between two states are one edge, and every state has a label with its number and its level.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    ///
    /// ```
    /// use mata_core::Nft;
    /// use mata_core::alphabet::Ascii;
    /// use mata_core::nfa::DotOptions;
    ///
    /// let nft = Nft::identity(b"a", 2)?;
    /// let mut dot = String::new();
    /// nft.write_dot(&Ascii, DotOptions::default(), &mut dot)?;
    /// assert!(dot.contains("0 -> 1 [label=\"a\"];"));
    /// assert!(dot.contains("1 [label=\"1:1\"];"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn write_dot(
        &self,
        names: &(impl LevelSymbolToName + ?Sized),
        options: DotOptions,
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        write_graph(&self.automaton, Some(&self.levels), names, options, output)
    }
}

/// Writes the transducer in the `.mata` format, where the state 5 is called `q5`.
///
/// To [parse](str::parse) the text gives the same transducer with new numbers for its states. States that the text does
/// not name are lost.
///
/// ```
/// use mata_core::{Interval, IntervalNft, Symbol};
///
/// let letters = Interval::new('a', 'z')?;
/// let mut nft = IntervalNft::empty_word(2)?;
/// nft.insert_identity(0, [letters])?;
/// nft.insert_word(0, [letters, Symbol::DONT_CARE.into()], 0)?;
///
/// let text = nft.to_string();
/// let lines = text.lines().skip(4).collect::<Vec<_>>();
/// assert_eq!(lines, ["%Levels q0:0 q1:1", "%LevelsNum 2", "q0 [a-z] q0", "q0 [a-z] q1", "q1 <dntcr> q0"]);
/// assert!(text.parse::<IntervalNft>()?.is_identical(&nft));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
impl fmt::Display for IntervalNft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_mata(f)
    }
}

impl IntervalNft {
    /// Writes the text of [`Display`](fmt::Display) without a formatter in between.
    #[doc(hidden)]
    pub fn write_mata(&self, output: &mut impl fmt::Write) -> fmt::Result {
        output.write_str("@NFT-intervals\n%Alphabet-utf\n")?;
        write_initial_and_finals(self.automaton(), output)?;

        if !self.levels().is_empty() {
            write_levels_of(self.automaton().states(), self.levels(), output)?;
        }

        write_num_levels(self.levels(), output)?;

        write_transitions(self.automaton(), write_tape_label, output)
    }

    /// Writes the transducer as a graph in the DOT format. The names of the symbols come from `names`.
    ///
    /// All transitions between two states are one edge, and every state has a label with its number and its level. The
    /// label of an edge has the longest possible intervals, but a transition under
    /// [`DONT_CARE`](Symbol::DONT_CARE) stays apart. Two symbols in a row are written as `a,b` if the options
    /// say to use intervals, and as `[a-b]` otherwise.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    pub fn write_dot(
        &self,
        names: &(impl LevelSymbolToName + ?Sized),
        options: DotOptions,
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        write_interval_graph(
            self.automaton(),
            Some(self.levels()),
            Interval::joined_with,
            |symbol, level| symbol_name(symbol, level, names),
            options,
            output,
        )
    }
}

/// The transducer with the states of `automaton` on `levels`.
fn on_levels<K: Key>(
    automaton: Named<Automaton<K>>,
    levels: Levels,
) -> Result<Named<Transducer<K>>, LevelError> {
    Ok(Named {
        automaton: Transducer::new(automaton.automaton, levels)?,
        names: automaton.names,
    })
}

/// The error for a transition that does not have three tokens.
fn malformed(tokens: &[Token<'_>]) -> ParseError {
    let names = tokens.iter().map(Token::to_string).collect::<Vec<_>>();
    let line = format!("[{}]", names.join(", "));

    if tokens.len() == 2 {
        ParseError::MissingSymbol { line }
    } else {
        ParseError::InvalidTransition { line }
    }
}
