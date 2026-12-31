//! Automata as text in the `.mata` format.
//!
//! A [reader](NfaReader) takes a whole text, and a [builder](NfaBuilder) the parts of an automaton one after the other.
//! Both collect a [`Draft`]. An automaton writes itself as its [`Display`](fmt::Display) form.

// Rust 1.98 does not have it in `std`.
use core::fmt::NumBuffer;
use std::borrow::Cow;
use std::collections::hash_map::Entry as Slot;
use std::fmt;
use std::str::FromStr;

use rustc_hash::FxHashMap;
use thiserror::Error;

use super::{BitvectorReader, MintermizedNfas};
use crate::alphabet::{LevelNameToSymbol, LevelSymbolToName, NameToSymbol, Numbers, SymbolToName};
use crate::bdd::BddManager;
use crate::parser::{
    AlphabetKind, AutomatonKind, ExplicitReader, FinalStates, Formula, IntermediateAutomaton,
    Lines, Named, NamedLevels, NumberedAutomaton, ParseError, Quotes, Root, Section, StateNames,
    Token, read_label, read_symbol, read_tape_label, symbol_text_on_level, write_label,
};
use crate::{
    AlphabetError, Automaton, Interval, IntervalNfa, Key, Level, Levels, Nfa, SparseSet, State,
    Symbol, Transition,
};

/// An automaton or a transducer whose states are given by names, while it is read or built.
#[derive(Clone, Debug)]
pub struct Draft<K> {
    names: StateNames,
    /// The levels of the states of a transducer, up to the last state with a level.
    levels: Levels,
    initial: SparseSet,
    finals: SparseSet,
    transitions: Vec<Transition<K>>,
}

impl<K: Key> Draft<K> {
    /// Starts with the states in `names`. An automaton that is no transducer has one level.
    #[must_use]
    pub fn new(num_levels: usize, names: StateNames) -> Draft<K> {
        Draft {
            names,
            levels: Levels::empty(num_levels),
            initial: SparseSet::new(),
            finals: SparseSet::new(),
            transitions: Vec::new(),
        }
    }

    /// Reads the keys of the automaton of kind `kind` in `section`, and makes room for its transitions.
    ///
    /// The final states are read only for a transducer, which lists them. Those of an automaton have a formula, whose
    /// states may be known only after the transitions.
    pub(crate) fn from_keys(
        section: &Section<'_>,
        kind: AutomatonKind,
        names: StateNames,
    ) -> Result<Draft<K>, ParseError> {
        let values = |key| section.keys.get(key).map_or(&[][..], Vec::as_slice);

        let levels = match kind {
            AutomatonKind::Nfa => NamedLevels {
                num_levels: 1,
                levels: Vec::new(),
            },
            AutomatonKind::Nft => {
                let num_levels = section.keys.get("LevelsNum").map(Vec::as_slice);
                NamedLevels::from_values(values("Levels"), num_levels)?
            }
        };

        let mut draft = Draft::new(levels.num_levels, names);

        for name in values("Initial") {
            draft.add_initial(name)?;
        }

        if kind == AutomatonKind::Nft {
            let finals = values("Final").iter().map(|name| &**name).collect();
            draft.add_finals(&FinalStates::Named(finals))?;
        }

        draft.add_levels(&levels.levels)?;
        draft.reserve(section.lines().len());

        Ok(draft)
    }

    /// Makes room for `num_transitions` more transitions.
    pub fn reserve(&mut self, num_transitions: usize) {
        self.transitions.reserve(num_transitions);
    }

    /// Puts the state `name` on `level`. A state is on level 0 before.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_level(&mut self, name: &str, level: Level) -> Result<(), ParseError> {
        self.levels.set(self.names.state(name)?, level);
        Ok(())
    }

    /// Puts each of the named states on its level.
    ///
    /// # Errors
    ///
    /// [`SeveralLevels`](ParseError::SeveralLevels) for a state with two different levels, or
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_levels(&mut self, levels: &[(&str, Level)]) -> Result<(), ParseError> {
        let mut states = Vec::with_capacity(levels.len());

        for &(name, level) in levels {
            let state = self.names.state(name)?;
            self.levels.set(state, level);
            states.push(state);
        }

        // Every state is on its last level now.
        for (state, &(name, level)) in states.into_iter().zip(levels) {
            let last = self.levels.level(state);

            if level != last {
                return Err(ParseError::SeveralLevels {
                    state: name.to_owned(),
                    levels: [level, last],
                });
            }
        }

        Ok(())
    }

    /// Makes the state `name` initial.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_initial(&mut self, name: &str) -> Result<(), ParseError> {
        self.initial.insert(self.names.state(name)?);
        Ok(())
    }

    /// Makes the states that `final_states` describes final.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    pub fn add_finals(&mut self, final_states: &FinalStates<'_>) -> Result<(), ParseError> {
        self.finals.extend(self.names.final_states(final_states)?);
        Ok(())
    }

    /// Adds a transition for each of the keys that `read_keys` gives for the level of `source`.
    ///
    /// # Errors
    ///
    /// An error of `read_keys`, or [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    #[inline]
    pub fn add_transitions<Keys, E>(
        &mut self,
        source: &str,
        target: &str,
        read_keys: impl FnOnce(Level) -> Result<Keys, E>,
    ) -> Result<(), ParseError>
    where
        Keys: IntoIterator<Item = K>,
        ParseError: From<E>,
    {
        let source = self.names.state(source)?;
        let keys = read_keys(self.levels.level(source))?;
        let target = self.names.state(target)?;
        let transitions = keys
            .into_iter()
            .map(|key| Transition::new(source, key, target));

        self.transitions.extend(transitions);

        Ok(())
    }

    /// The automaton with one level for each state. The levels are not checked.
    #[must_use]
    pub fn into_parts(mut self) -> (Named<Automaton<K>>, Levels) {
        let mut automaton = Automaton::with_states(self.names.num_states());
        automaton.delta.extend(self.transitions);
        automaton.initial = self.initial;
        automaton.finals = self.finals;

        // A name given beforehand can belong to a final state that nothing else uses.
        self.levels.extend_to(automaton.num_states());

        let named = Named {
            automaton,
            names: self.names,
        };

        (named, self.levels)
    }
}

/// Builds an NFA from states and symbols given by names.
///
/// The states are numbered in the order in which they come. A name can be any string.
///
/// ```
/// use mata_core::nfa::NfaBuilder;
/// use mata_core::parser::{ParseError, StateNames};
/// use mata_core::{Alphabet, State};
///
/// let mut alphabet = Alphabet::new();
/// let mut builder = NfaBuilder::new(StateNames::default(), &mut alphabet);
/// builder.add_initial("start")?;
/// builder.add_transition("start", "a", "end")?;
/// let named = builder.build();
///
/// assert_eq!(named.automaton.num_states(), 2);
/// assert_eq!(*named.automaton.initial, [State::from(0)]);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Debug)]
pub struct NfaBuilder<'a, A: ?Sized> {
    draft: Draft<Symbol>,
    alphabet: &'a mut A,
}

impl<'a, A: ?Sized> NfaBuilder<'a, A> {
    /// Starts with the states in `names`. The names of the symbols are translated by `alphabet`.
    pub fn new(names: StateNames, alphabet: &'a mut A) -> NfaBuilder<'a, A> {
        NfaBuilder {
            draft: Draft::new(1, names),
            alphabet,
        }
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

    /// The automaton.
    #[must_use]
    pub fn build(self) -> Named<Nfa> {
        let (nfa, _) = self.draft.into_parts();
        nfa
    }
}

impl<A: NameToSymbol + ?Sized> NfaBuilder<'_, A> {
    /// Adds the transition from the state `source` under the symbol `symbol` to the state `target`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the alphabet has no symbol for a name or if no number is left for a new state.
    #[inline]
    pub fn add_transition(
        &mut self,
        source: impl AsRef<str>,
        symbol: impl AsRef<str>,
        target: impl AsRef<str>,
    ) -> Result<(), ParseError> {
        let read_symbol = |_| read_symbol(symbol, self.alphabet).map(|symbol| [symbol]);

        self.draft
            .add_transitions(source.as_ref(), target.as_ref(), read_symbol)
    }
}

/// Reads an NFA from a text in the `.mata` format.
///
/// The states are numbered as their names come, first the initial states, then those of the transitions, and then the
/// final ones.
///
/// A text of the type `NFA-bits` has formulas over bits as symbols. They become [minterms](crate::mintermization),
/// whose names are their numbers. Formulas or minterms that need more than
/// [`DEFAULT_MAX_NODES`](BddManager::DEFAULT_MAX_NODES) nodes are an error, unless
/// [`with_max_nodes`](NfaReader::with_max_nodes) sets another limit. A text of the type `NFA-intervals` is for an
/// [`IntervalNfaReader`].
///
/// ```
/// use mata_core::nfa::NfaReader;
/// use mata_core::parser::ParseError;
/// use mata_core::{Alphabet, State};
///
/// let text = "@NFA-explicit\n%Initial q1\n%Final q0\nq1 a q0\n";
/// let mut alphabet = Alphabet::new();
/// let named = NfaReader::new().with_names(&[("0", State::from(3))]).read(text, &mut alphabet)?;
///
/// assert_eq!(*named.automaton.initial, [State::from(0)]);
/// assert_eq!(*named.automaton.finals, [State::from(3)]);
/// assert_eq!(alphabet.len(), 1);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct NfaReader<'n> {
    names: &'n [(&'n str, State)],
    quotes: Quotes,
    max_nodes: usize,
}

impl<'n> Default for NfaReader<'n> {
    fn default() -> NfaReader<'n> {
        NfaReader::new()
    }
}

impl<'n> NfaReader<'n> {
    /// A reader that gives all states new numbers and drops the quotes around names.
    #[must_use]
    pub fn new() -> NfaReader<'n> {
        NfaReader {
            names: &[],
            quotes: Quotes::default(),
            max_nodes: BddManager::DEFAULT_MAX_NODES,
        }
    }

    /// Sets the states that have names beforehand. A state counts as used once the text names it.
    #[must_use]
    pub const fn with_names(mut self, names: &'n [(&'n str, State)]) -> NfaReader<'n> {
        self.names = names;
        self
    }

    /// Sets whether names in quotes on the body lines keep the quotes. They do not by default.
    #[must_use]
    pub const fn with_quotes(mut self, quotes: Quotes) -> NfaReader<'n> {
        self.quotes = quotes;
        self
    }

    /// Sets the largest number of nodes of the functions of all formulas and minterms together.
    #[must_use]
    pub const fn with_max_nodes(mut self, max_nodes: usize) -> NfaReader<'n> {
        self.max_nodes = max_nodes;
        self
    }

    /// Reads the only automaton in `text`. The names of its symbols are translated by `alphabet`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single NFA over symbols or bits, is malformed, or if the alphabet has no
    /// symbol for a name.
    pub fn read(
        &self,
        text: impl AsRef<str>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Named<Nfa>, ParseError> {
        let text = text.as_ref();

        if let Some(automaton) = self.read_explicit(text, alphabet)? {
            return Ok(automaton);
        }

        let mut bitvectors = self.bitvector_reader();

        if bitvectors.add_fast(text) {
            return self.next_of(&mut bitvectors.finish()?, alphabet);
        }

        let section = Section::only(text, AutomatonKind::Nfa)?;
        refuse_intervals(&section, "NFA")?;
        let automaton = IntermediateAutomaton::from_section(&section, self.quotes)?;

        self.read_automaton(&automaton, alphabet)
    }

    /// Reads all automata in `text`, in their order.
    ///
    /// Those with formulas over bits share their [minterms](crate::mintermization), so the same symbol of two of them
    /// stands for the same vectors of bits.
    ///
    /// ```
    /// use mata_core::Alphabet;
    /// use mata_core::nfa::NfaReader;
    /// use mata_core::parser::ParseError;
    ///
    /// let text = "@NFA-bits\n%Initial q0\n%Final q1\nq0 a0 q1\n@NFA-bits\n%Initial q0\n%Final q1\nq0 a1 q1\n";
    /// let automata = NfaReader::new().read_all(text, &mut Alphabet::new())?;
    /// let [first, second] = [0, 1].map(|index| &automata[index].automaton);
    ///
    /// // One minterm has both bits.
    /// assert_eq!((first & second).delta.num_transitions(), 1);
    /// # Ok::<(), ParseError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`read`](NfaReader::read) for the automata, and one for any other section.
    pub fn read_all(
        &self,
        text: impl AsRef<str>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Vec<Named<Nfa>>, ParseError> {
        let mut bitvectors = self.bitvector_reader();
        let mut sections = Vec::new();
        let mut lines = Lines::new(text.as_ref());

        while let Some(section) = lines.next_section() {
            let has_bits = Lines::new(section).next_kind()? == Some("NFA-bits");

            if has_bits {
                bitvectors.add(section, self.quotes)?;
            }

            sections.push((section, has_bits));
        }

        let mut with_bits = bitvectors.finish()?;

        sections
            .into_iter()
            .map(|(section, has_bits)| {
                if has_bits {
                    self.next_of(&mut with_bits, alphabet)
                } else {
                    self.read(section, alphabet)
                }
            })
            .collect()
    }

    /// Does the same as [`read`](NfaReader::read) for an automaton that is already divided into its parts.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `automaton` is not an NFA over symbols or bits, if one of its transitions is malformed, or if
    /// the alphabet has no symbol for a name.
    ///
    /// ```
    /// use mata_core::nfa::NfaReader;
    /// use mata_core::parser::{IntermediateAutomaton, ParseError, Quotes};
    /// use mata_core::{Alphabet, State};
    ///
    /// let text = "@NFA-explicit\n%Initial q1\n%Final q0\nq1 a q0\n";
    /// let automaton = &IntermediateAutomaton::parse_all(text, Quotes::Drop)?[0];
    /// let nfa = NfaReader::new().read_automaton(automaton, &mut Alphabet::new())?.automaton;
    /// assert_eq!(*nfa.finals, [State::from(1)]);
    /// # Ok::<(), ParseError>(())
    /// ```
    pub fn read_automaton(
        &self,
        automaton: &IntermediateAutomaton<'_>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Named<Nfa>, ParseError> {
        match (automaton.kind, automaton.alphabet) {
            (AutomatonKind::Nfa, AlphabetKind::Explicit) => self.number(automaton, alphabet),
            (AutomatonKind::Nfa, AlphabetKind::Bitvector) => {
                let mut bitvectors = self.bitvector_reader();
                bitvectors.add_automaton(automaton)?;

                self.next_of(&mut bitvectors.finish()?, alphabet)
            }
            (kind, alphabet) => Err(ParseError::WrongKind {
                kind: match alphabet {
                    AlphabetKind::Intervals => format!("{kind}-intervals"),
                    _ => kind.to_string(),
                },
                required: "NFA",
            }),
        }
    }

    fn bitvector_reader(&self) -> BitvectorReader {
        BitvectorReader::new().with_max_nodes(self.max_nodes)
    }

    /// Makes the next one of `automata`, which has to exist.
    fn next_of(
        &self,
        automata: &mut MintermizedNfas,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Named<Nfa>, ParseError> {
        let Some(automaton) = automata.next_with(self.names, alphabet)? else {
            unreachable!("the automaton was added");
        };

        Ok(automaton)
    }

    /// Reads the only automaton in `text` with an [`ExplicitReader`]. `None` if the text leaves the part of the format
    /// that it covers.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is malformed or if the alphabet has no symbol for a name.
    #[doc(hidden)]
    pub fn read_explicit(
        &self,
        text: &str,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Option<Named<Nfa>>, ParseError> {
        let reader = ExplicitReader::new(AutomatonKind::Nfa, text, alphabet)
            .with_names(self.names_for(text.len() / 4))
            .with_quotes(self.quotes);

        Ok(read_all(reader)?.map(|(nfa, _)| nfa))
    }

    /// Numbers the states and symbols of `automaton`.
    fn number(
        &self,
        automaton: &IntermediateAutomaton<'_>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Named<Nfa>, ParseError> {
        // A transition has two states, which bounds the numbers worth indexing.
        let names = self.names_for(2 * automaton.transitions.len());
        let mut builder = NfaBuilder::new(names, alphabet);

        for name in automaton.initial_names() {
            builder.add_initial(name)?;
        }

        for transition in &automaton.transitions {
            let root = transition.formula.view().root();

            let (Root::And(symbol, target) | Root::Or(symbol, target)) = root else {
                return Err(ParseError::MalformedTransition {
                    state: transition.source.token().to_owned(),
                });
            };

            // Only vectors of bits have formulas, so elsewhere an operator is a name.
            builder.add_transition(
                transition.source.name(),
                symbol.root_name(),
                target.root_name(),
            )?;
        }

        builder.add_finals(&automaton.final_states()?)?;

        Ok(builder.build())
    }

    /// The names given beforehand, where numbers up to `max_number` are worth indexing.
    fn names_for(&self, max_number: usize) -> StateNames {
        StateNames::with_max_number(self.names.iter().copied(), max_number)
    }
}

/// The automaton with these parts.
///
/// # Panics
///
/// If there are more than [`MAX_STATES`](State::MAX_STATES) states.
impl From<NumberedAutomaton> for Nfa {
    fn from(automaton: NumberedAutomaton) -> Nfa {
        let mut nfa = Nfa::with_states(automaton.num_states);
        let transitions = automaton.transitions.into_iter();
        nfa.delta.extend(transitions.map(Transition::from));
        nfa.initial.extend(automaton.initial);
        nfa.finals.extend(automaton.finals);

        nfa
    }
}

impl Nfa {
    /// Reads the only automaton in `text`, which is in the `.mata` format. The names of its symbols are translated by
    /// `alphabet`.
    ///
    /// An [`Alphabet`](crate::Alphabet) gives a number to every new name, from 0 on. Read automata that are compared or
    /// combined with the same alphabet, since the first name is the symbol 0 in every new one. A name of digits is the
    /// symbol with this number. With [`Ascii`](crate::alphabet::Ascii), a letter is the same symbol as in a word such
    /// as `b"a"` and in a regular expression.
    ///
    /// [`NfaReader`] has more options and gives the names of the states. An [`IntervalNfa`] is read by its
    /// [`FromStr`].
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single NFA over symbols or bits, is malformed, or if the alphabet has no
    /// symbol for a name.
    ///
    /// ```
    /// use mata_core::alphabet::Ascii;
    /// use mata_core::parser::ParseError;
    /// use mata_core::{Alphabet, Nfa};
    ///
    /// let [open, close] = ["open", "close"].map(|name| format!("@NFA\n%Initial p\n%Final q\np {name} q\n"));
    /// let mut alphabet = Alphabet::new();
    /// let open = Nfa::parse(open, &mut alphabet)?;
    /// let close = Nfa::parse(close, &mut alphabet)?;
    ///
    /// assert!(open.is_disjoint_from(&close));
    /// assert!(open.accepts([alphabet.symbol("open").expect("the first text has it")]));
    ///
    /// let nfa = Nfa::parse("@NFA\n%Initial p\n%Final q\np a q\n", &mut Ascii)?;
    /// assert!(nfa.accepts(b"a"));
    /// # Ok::<(), ParseError>(())
    /// ```
    pub fn parse(
        text: impl AsRef<str>,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Nfa, ParseError> {
        NfaReader::new()
            .read(text, alphabet)
            .map(|named| named.automaton)
    }
}

/// Reads an automaton over intervals from a text in the `.mata` format.
///
/// The states are numbered as their names come, first the initial states, then the final ones, and then those of the
/// transitions. The final states are a list or a disjunction of states, a conjunction of negated ones, such as
/// `!p & !q`, or `\true` or `\false`. A transition has one label or several ones with `|` between them, in the form that
/// [`read_label`] reads.
///
/// ```
/// use mata_core::nfa::IntervalNfaReader;
/// use mata_core::parser::ParseError;
/// use mata_core::State;
///
/// let text = "@NFA-intervals\n%Initial q1\n%Final q0\nq1 [a-z] | 0 q0\n";
/// let named = IntervalNfaReader::new().with_names(&[("0", State::from(3))]).read(text)?;
///
/// assert_eq!(*named.automaton.initial, [State::from(0)]);
/// assert_eq!(named.automaton.delta[0].targets('0'), [State::from(1)]);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct IntervalNfaReader<'n> {
    names: &'n [(&'n str, State)],
    quotes: Quotes,
}

impl<'n> IntervalNfaReader<'n> {
    /// A reader that gives all states new numbers and drops the quotes around names.
    #[must_use]
    pub fn new() -> IntervalNfaReader<'n> {
        IntervalNfaReader::default()
    }

    /// Sets the states that have names beforehand. A state counts as used once the text names it.
    #[must_use]
    pub const fn with_names(mut self, names: &'n [(&'n str, State)]) -> IntervalNfaReader<'n> {
        self.names = names;
        self
    }

    /// Sets whether names of states in quotes on the body lines keep the quotes. They do not by default.
    #[must_use]
    pub const fn with_quotes(mut self, quotes: Quotes) -> IntervalNfaReader<'n> {
        self.quotes = quotes;
        self
    }

    /// Reads the only automaton in `text`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single automaton over intervals or is malformed.
    pub fn read(&self, text: impl AsRef<str>) -> Result<Named<IntervalNfa>, ParseError> {
        let text = text.as_ref();
        let (nfa, _) =
            read_intervals(text, AutomatonKind::Nfa, self.names, self.quotes)?.into_parts();

        Ok(nfa)
    }
}

/// Reads the only automaton in a text in the `.mata` format whose symbols are numbers, as [`Display`](fmt::Display)
/// writes them. [`parse`](Nfa::parse) reads names.
///
/// ```
/// use mata_core::Nfa;
///
/// let nfa = Nfa::from_word(b"ab");
/// assert!(nfa.to_string().parse::<Nfa>()?.is_equivalent_to(&nfa));
/// # Ok::<(), mata_core::parser::ParseError>(())
/// ```
impl FromStr for Nfa {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Nfa, ParseError> {
        Nfa::parse(text, &mut Numbers)
    }
}

/// Reads the only automaton in a text in the `.mata` format.
///
/// [`IntervalNfaReader`] has more options and gives the names of the states.
impl FromStr for IntervalNfa {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<IntervalNfa, ParseError> {
        IntervalNfaReader::new()
            .read(text)
            .map(|named| named.automaton)
    }
}

/// Builds an automaton over intervals from states given by names and transitions with labels.
///
/// The states are numbered in the order in which they come. A name can be any string.
///
/// ```
/// use mata_core::nfa::IntervalNfaBuilder;
/// use mata_core::parser::{ParseError, StateNames};
/// use mata_core::State;
///
/// let mut builder = IntervalNfaBuilder::new(StateNames::default());
/// builder.add_initial("start")?;
/// builder.add_transition("start", "[a-z]", "end")?;
/// let nfa = builder.build().automaton;
///
/// assert_eq!(nfa.delta[0].targets('k'), [State::from(1)]);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct IntervalNfaBuilder {
    draft: Draft<Interval>,
}

impl IntervalNfaBuilder {
    /// Starts with the states in `names`.
    #[must_use]
    pub fn new(names: StateNames) -> IntervalNfaBuilder {
        IntervalNfaBuilder {
            draft: Draft::new(1, names),
        }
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

    /// Adds the transitions from the state `source` to the state `target` under the symbols of `label`, which
    /// [`read_label`] reads.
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
        self.draft
            .add_transitions(source.as_ref(), target.as_ref(), |_| read_label(label))
    }

    /// The automaton.
    #[must_use]
    pub fn build(self) -> Named<IntervalNfa> {
        let (nfa, _) = self.draft.into_parts();
        nfa
    }
}

/// Error from printing an automaton.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum PrintError {
    /// A symbol has no name to print.
    #[error(transparent)]
    Alphabet(#[from] AlphabetError),
    /// The output takes no more text.
    #[error(transparent)]
    Output(#[from] fmt::Error),
}

/// Writes the automaton in the `.mata` format, where the state 5 is called `q5` and symbols are their numbers.
impl fmt::Display for Nfa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_mata(&Numbers, f).map_err(|_| fmt::Error)
    }
}

impl Nfa {
    /// Writes the automaton in the `.mata` format, where the state 5 is called `q5` and the names of the symbols come
    /// from `names`.
    ///
    /// An automaton does not keep the names that its states had in a text. [`NfaReader`] gives them.
    ///
    /// # Errors
    ///
    /// A [`PrintError`] if `names` has no name for a symbol or if `output` fails.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::alphabet::Numbers;
    ///
    /// let nfa = Nfa::from_word([7_u32]);
    /// let mut text = String::new();
    /// nfa.write_mata(&Numbers, &mut text)?;
    /// assert_eq!(text, nfa.to_string());
    /// assert_eq!(text, "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 7 q1\n");
    /// # Ok::<(), mata_core::nfa::PrintError>(())
    /// ```
    pub fn write_mata(
        &self,
        names: &(impl SymbolToName + ?Sized),
        output: &mut impl fmt::Write,
    ) -> Result<(), PrintError> {
        write_automaton(self, None, names, output)
    }
}

/// Writes the automaton in the `.mata` format, where the state 5 is called `q5`.
///
/// To [parse](str::parse) the text gives the same automaton with new numbers for its states. States that the text does
/// not name are lost.
///
/// ```
/// use mata_core::{Interval, IntervalNfa};
///
/// let nfa = IntervalNfa {
///     delta: [(0, Interval::try_from('a'..='~')?, 1)].into(),
///     initial: [0].into(),
///     ..IntervalNfa::new()
/// };
///
/// let text = nfa.to_string();
/// assert_eq!(text, "@NFA-intervals\n%Alphabet-utf\n%Initial q0\nq0 [a-\\u{7e}] q1\n");
/// assert!(text.parse::<IntervalNfa>()?.is_identical(&nfa));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
impl fmt::Display for IntervalNfa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("@NFA-intervals\n%Alphabet-utf\n")?;
        write_initial_and_finals(self, f)?;

        write_transitions(self, write_label, f)
    }
}

/// Reads the rest of an automaton with the levels of its states. `None` if the text leaves the part of the format that
/// `reader` covers.
pub(crate) fn read_all(
    mut reader: ExplicitReader<'_, impl LevelNameToSymbol + ?Sized>,
) -> Result<Option<(Named<Nfa>, Levels)>, ParseError> {
    let transitions = reader.by_ref().collect();
    let Some(automaton) = reader.finish()? else {
        return Ok(None);
    };

    let numbered = NumberedAutomaton {
        num_states: automaton.names.num_states(),
        transitions,
        initial: automaton.initial,
        finals: automaton.finals,
    };

    let named = Named {
        automaton: numbered.into(),
        names: automaton.names,
    };

    Ok(Some((named, automaton.levels)))
}

/// Fails if `section` has intervals as symbols, since a reader of names would read `[a-c]` as the name of one symbol.
pub(crate) fn refuse_intervals(
    section: &Section<'_>,
    required: &'static str,
) -> Result<(), ParseError> {
    if section.kind.parse() == Ok(AlphabetKind::Intervals) {
        return Err(ParseError::WrongKind {
            kind: section.kind.to_owned(),
            required,
        });
    }

    Ok(())
}

/// Reads the only automaton in `text`, which has to be one of kind `kind` over intervals.
pub(crate) fn read_intervals(
    text: &str,
    kind: AutomatonKind,
    names: &[(&str, State)],
    quotes: Quotes,
) -> Result<Draft<Interval>, ParseError> {
    let section = Section::single(text)?;
    let required = match kind {
        AutomatonKind::Nfa => "NFA-intervals",
        AutomatonKind::Nft => "NFT-intervals",
    };

    if section.kind != required {
        return Err(ParseError::WrongKind {
            kind: section.kind.to_owned(),
            required,
        });
    }

    let names = StateNames::with_max_number(names.iter().copied(), text.len() / 4);
    let mut draft = Draft::from_keys(&section, kind, names)?;

    let final_formula = match (kind, section.keys.get("Final")) {
        (AutomatonKind::Nfa, Some(names)) => Formula::of_states(names)?,
        _ => None,
    };

    let final_states = final_formula
        .as_ref()
        .map(|formula| FinalStates::try_from(formula.view()))
        .transpose()?;

    // Listed states are numbered before those of the transitions.
    if let Some(listed @ FinalStates::Named(_)) = &final_states {
        draft.add_finals(listed)?;
    }

    for line in section.lines() {
        read_line(line, kind, quotes, &mut draft)?;
    }

    if let Some(all_but @ FinalStates::AllBut(_)) = &final_states {
        draft.add_finals(all_but)?;
    }

    Ok(draft)
}

/// Reads a source, labels with `|` between them, and a target.
fn read_line(
    tokens: &[Token<'_>],
    kind: AutomatonKind,
    quotes: Quotes,
    draft: &mut Draft<Interval>,
) -> Result<(), ParseError> {
    let line = || {
        let names = tokens.iter().map(|token| token.name(quotes));
        format!("[{}]", names.collect::<Vec<_>>().join(", "))
    };

    let [source, labels @ .., target] = tokens else {
        return Err(ParseError::InvalidTransition { line: line() });
    };

    if labels.len() % 2 == 0 {
        return Err(ParseError::InvalidTransition { line: line() });
    }

    let [source, target] = [source, target].map(|token| token.name(quotes));

    // Every label but the last one is followed by a separator.
    for pair in labels.chunks(2) {
        if pair[0].is_syntax() {
            return Err(ParseError::OperatorAsLabel { line: line() });
        }

        let label = pair[0].name(quotes);

        draft.add_transitions(&source, &target, |_| match kind {
            AutomatonKind::Nfa => read_label(&label),
            AutomatonKind::Nft => read_tape_label(&label),
        })?;

        if pair.get(1).is_some_and(|token| token.source() != "|") {
            return Err(ParseError::LabelSeparator { line: line() });
        }
    }

    Ok(())
}

/// The texts of the symbols, each made once, as an alphabet may search all its symbols for a name.
#[derive(Debug, Default)]
pub(super) struct SymbolTexts<'a> {
    texts: FxHashMap<(Symbol, Level), Cow<'a, str>>,
}

impl<'a> SymbolTexts<'a> {
    /// The text of `symbol` on `level`, which `make` gives.
    pub(super) fn get(
        &mut self,
        symbol: Symbol,
        level: Level,
        make: impl FnOnce() -> Result<Cow<'a, str>, AlphabetError>,
    ) -> Result<&str, AlphabetError> {
        match self.texts.entry((symbol, level)) {
            Slot::Occupied(text) => Ok(text.into_mut()),
            Slot::Vacant(place) => Ok(place.insert(make()?)),
        }
    }
}

/// Writes `nfa` in the `.mata` format, as a transducer if it has `levels`.
pub(crate) fn write_automaton(
    nfa: &Nfa,
    levels: Option<&Levels>,
    names: &(impl LevelSymbolToName + ?Sized),
    output: &mut impl fmt::Write,
) -> Result<(), PrintError> {
    let kind = if levels.is_some() { "NFT" } else { "NFA" };
    write!(output, "@{kind}-explicit\n%Alphabet-auto\n")?;
    write_initial_and_finals(nfa, output)?;

    if let Some(levels) = levels {
        write_levels(nfa, levels, output)?;
    }

    let mut tokens = SymbolTexts::default();

    for transition in nfa.delta.transitions() {
        let symbol = transition.symbol;
        let level = levels.map_or(Level::ZERO, |levels| levels.level(transition.source));

        output.write_char('q')?;
        write_number(transition.source.index(), output)?;
        output.write_char(' ')?;
        output
            .write_str(tokens.get(symbol, level, || symbol_text_on_level(symbol, level, names))?)?;

        output.write_str(" q")?;
        write_number(transition.target.index(), output)?;
        output.write_char('\n')?;
    }

    Ok(())
}

/// Writes a line for each transition with the labels that `write_label` writes.
pub(crate) fn write_transitions(
    nfa: &IntervalNfa,
    write_label: impl Fn(Interval, &mut String) -> fmt::Result,
    output: &mut impl fmt::Write,
) -> fmt::Result {
    let mut line = String::new();

    for (source, post) in nfa.delta.posts().iter().enumerate() {
        for entry in post {
            line.clear();
            line.push('q');
            write_number(source, &mut line)?;
            line.push(' ');
            write_label(entry.key(), &mut line)?;
            line.push_str(" q");
            let start_len = line.len();

            // The lines of an entry differ only in the target.
            for target in entry.targets() {
                line.truncate(start_len);
                write_number(target.index(), &mut line)?;
                line.push('\n');
                output.write_str(&line)?;
            }
        }
    }

    Ok(())
}

/// Writes the keys with the initial and the final states.
pub(crate) fn write_initial_and_finals<K: Key>(
    automaton: &Automaton<K>,
    output: &mut impl fmt::Write,
) -> fmt::Result {
    for (key, states) in [
        ("%Initial", &automaton.initial),
        ("%Final", &automaton.finals),
    ] {
        if states.is_empty() {
            continue;
        }

        output.write_str(key)?;
        for &state in states {
            output.write_str(" q")?;
            write_number(state.index(), output)?;
        }

        output.write_char('\n')?;
    }

    Ok(())
}

/// Writes the key with the levels of `states`.
pub(crate) fn write_levels_of(
    states: impl Iterator<Item = State>,
    levels: &Levels,
    output: &mut impl fmt::Write,
) -> fmt::Result {
    output.write_str("%Levels")?;

    for state in states {
        output.write_str(" q")?;
        write_number(state.index(), output)?;
        output.write_char(':')?;
        write_number(levels.level(state).index(), output)?;
    }

    output.write_char('\n')
}

/// Writes the key with the number of the levels.
pub(crate) fn write_num_levels(levels: &Levels, output: &mut impl fmt::Write) -> fmt::Result {
    output.write_str("%LevelsNum ")?;
    write_number(levels.num_levels(), output)?;

    output.write_char('\n')
}

/// Writes `number`, faster than with a [`Formatter`](fmt::Formatter).
#[doc(hidden)]
pub fn write_number(number: usize, output: &mut impl fmt::Write) -> fmt::Result {
    output.write_str(number.format_into(&mut NumBuffer::new()))
}

/// Writes the number of the levels and the levels of the states that the text names elsewhere.
fn write_levels(nfa: &Nfa, levels: &Levels, output: &mut impl fmt::Write) -> fmt::Result {
    if !levels.is_empty() {
        let mut is_named = vec![false; nfa.num_states()];

        for state in nfa.initial.iter().chain(&nfa.finals) {
            is_named[*state] = true;
        }

        for transition in nfa.delta.transitions() {
            is_named[transition.source] = true;
            is_named[transition.target] = true;
        }

        let named = nfa.states().filter(|state| is_named[*state]);
        write_levels_of(named, levels, output)?;
    }

    write_num_levels(levels, output)
}
