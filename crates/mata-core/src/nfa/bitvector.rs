//! The reader of NFAs whose symbols are vectors of bits.
//!
//! Each formula becomes a Boolean function, and a transition has the index of its function. When all automata are read,
//! the vectors are divided into the minterms of all these functions, and a transition becomes one for each minterm that
//! implies its function.
//!
//! A text of the most common form is read straight into numbered states. Any other text is read again as an
//! [`IntermediateAutomaton`], which covers the whole format and gives the errors.

use std::{mem, vec};

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap};

use crate::alphabet::NameToSymbol;
use crate::bdd::{Bdd, BddError};
use crate::mintermization::Mintermization;
use crate::parser::{
    AlphabetKind, AutomatonKind, FinalStates, FormulaRef, IntermediateAutomaton, Keys, Line, Lines,
    Named, NamedToken, NamingScheme, Namings, NumberedAutomaton, OperandKind, ParseError, Quotes,
    Section, SectionKey, StateNames, Token,
};
use crate::{Nfa, State, Symbol};

/// A transition under all vectors that satisfy a function, which is given by its index.
#[derive(Clone, Copy, Debug)]
struct LabelledTransition {
    source: State,
    function: usize,
    target: State,
}

/// The final states.
#[derive(Clone, Debug)]
enum Finals {
    Listed(Vec<State>),
    /// All but those with these names, also the states with names given later.
    AllBut(Vec<String>),
}

/// An NFA whose transitions have functions in place of symbols.
#[derive(Clone, Debug)]
struct LabelledNfa {
    names: StateNames,
    initial: Vec<State>,
    transitions: Vec<LabelledTransition>,
    finals: Finals,
}

impl LabelledNfa {
    fn new(
        mut names: StateNames,
        initial: Vec<State>,
        transitions: Vec<LabelledTransition>,
        final_states: &FinalStates<'_>,
    ) -> Result<LabelledNfa, ParseError> {
        let finals = match final_states {
            FinalStates::Named(_) => Finals::Listed(names.final_states(final_states)?),
            FinalStates::AllBut(names) => {
                Finals::AllBut(names.iter().copied().map(str::to_owned).collect())
            }
        };

        Ok(LabelledNfa {
            names,
            initial,
            transitions,
            finals,
        })
    }

    /// Numbers the states as if the names `given` had their states from the start.
    fn renumber(&mut self, given: &[(&str, State)]) -> Result<(), ParseError> {
        let states = self.names.renumber(given)?;
        let rename = |state: &mut State| *state = states[*state];

        self.initial.iter_mut().for_each(rename);
        for transition in &mut self.transitions {
            rename(&mut transition.source);
            rename(&mut transition.target);
        }

        if let Finals::Listed(finals) = &mut self.finals {
            finals.iter_mut().for_each(rename);
        }

        Ok(())
    }
}

/// How [`add`](BitvectorReader::add) read a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    /// Straight from the text.
    Fast,
    /// Through an [`IntermediateAutomaton`], as the formulas are not of the most common forms.
    General,
}

/// The automata of a [`BitvectorReader`] in the order in which they were read.
#[derive(Clone, Debug)]
pub struct MintermizedNfas {
    /// For each function, the minterms that imply it.
    minterms_of_function: Vec<Vec<usize>>,
    /// The symbols of the minterms that were needed so far.
    symbols: Vec<Option<Symbol>>,
    automata: vec::IntoIter<LabelledNfa>,
}

impl MintermizedNfas {
    /// The number of automata not made yet.
    #[must_use]
    pub fn len(&self) -> usize {
        self.automata.len()
    }

    /// Whether all automata are made.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Makes the next automaton, whose states have the names `given` beforehand.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the alphabet has no symbol for a name or if there are too many states.
    pub fn next_with(
        &mut self,
        given: &[(&str, State)],
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Option<Named<Nfa>>, ParseError> {
        let Some(mut automaton) = self.automata.next() else {
            return Ok(None);
        };

        if !given.is_empty() {
            automaton.renumber(given)?;
        }

        let mut transitions = Vec::with_capacity(automaton.transitions.len());

        for transition in &automaton.transitions {
            for &minterm in &self.minterms_of_function[transition.function] {
                let symbol = match self.symbols[minterm] {
                    Some(symbol) => symbol,
                    None => {
                        *self.symbols[minterm].insert(alphabet.symbol_of(&minterm.to_string())?)
                    }
                };

                transitions.push((transition.source, symbol, transition.target));
            }
        }

        let finals = match automaton.finals {
            Finals::Listed(states) => states,
            Finals::AllBut(names) => {
                let names = names.iter().map(String::as_str).collect();
                automaton.names.final_states(&FinalStates::AllBut(names))?
            }
        };

        let numbered = NumberedAutomaton {
            num_states: automaton.names.num_states(),
            transitions,
            initial: automaton.initial,
            finals,
        };

        Ok(Some(Named {
            automaton: numbered.into(),
            names: automaton.names,
        }))
    }
}

/// The text is malformed or not of the most common form.
#[derive(Debug)]
struct Uncovered;

impl From<ParseError> for Uncovered {
    fn from(_: ParseError) -> Uncovered {
        Uncovered
    }
}

impl From<BddError> for Uncovered {
    fn from(_: BddError) -> Uncovered {
        Uncovered
    }
}

/// The keys of an automaton. Their values wait for the namings, which can come after them.
#[derive(Debug, Default)]
struct Header<'a> {
    /// The key for each kind of names that has one.
    namings: FxHashMap<OperandKind, &'a str>,
    initial: Option<Vec<Token<'a>>>,
    final_states: Option<Vec<Token<'a>>>,
}

impl<'a> Header<'a> {
    fn add(
        &mut self,
        key: &'a str,
        known: SectionKey,
        values: &[Token<'a>],
    ) -> Result<(), Uncovered> {
        match known {
            SectionKey::Initial if self.initial.is_none() => self.initial = Some(values.to_vec()),
            SectionKey::Final if self.final_states.is_none() => {
                self.final_states = Some(values.to_vec());
            }
            SectionKey::Naming(kind, NamingScheme::Auto | NamingScheme::Marked) => {
                if *self.namings.entry(kind).or_insert(key) != key {
                    return Err(Uncovered);
                }
            }
            // A formula on several lines, or listed names.
            _ => return Err(Uncovered),
        }

        Ok(())
    }
}

/// Reads NFAs with vectors of bits as symbols and gives them minterms as symbols.
///
/// The automata share the minterms, so the same symbol of two of them stands for the same vectors. Formulas or minterms
/// that need more than [`DEFAULT_MAX_NODES`](crate::bdd::BddManager::DEFAULT_MAX_NODES) nodes are an error, unless
/// [`with_max_nodes`](BitvectorReader::with_max_nodes) sets another limit.
///
/// ```
/// use mata_core::Symbol;
/// use mata_core::alphabet::Numbers;
/// use mata_core::nfa::BitvectorReader;
/// use mata_core::parser::{ParseError, Quotes};
///
/// let mut reader = BitvectorReader::new();
/// reader.add("@NFA-bits\n%Initial q0\n%Final q1\nq0 a0 | a1 q1\n", Quotes::Drop)?;
/// reader.add("@NFA-bits\n%Initial q0\n%Final q1\nq0 a0 & a1 q1\n", Quotes::Drop)?;
/// let automata = reader.build(&mut Numbers)?;
///
/// // The vectors with both bits have one symbol, those with only one of them another.
/// let [both, one] = [0, 1].map(Symbol::new);
/// assert_eq!(automata[0].automaton.used_symbols(), [both, one]);
/// assert_eq!(automata[1].automaton.used_symbols(), [both]);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct BitvectorReader {
    mintermization: Mintermization,
    /// The Boolean functions of the transitions, without the one that is always false.
    functions: IndexSet<Bdd, FxBuildHasher>,
    automata: Vec<LabelledNfa>,
}

impl Default for BitvectorReader {
    fn default() -> BitvectorReader {
        BitvectorReader {
            mintermization: Mintermization::new(),
            functions: IndexSet::default(),
            automata: Vec::new(),
        }
    }
}

impl BitvectorReader {
    /// A reader without any automata.
    #[must_use]
    pub fn new() -> BitvectorReader {
        BitvectorReader::default()
    }

    /// Sets the largest number of nodes of the functions of all formulas and minterms together. An error keeps the
    /// nodes, so no automaton with new formulas can be read after it.
    #[must_use]
    pub fn with_max_nodes(mut self, max_nodes: usize) -> BitvectorReader {
        self.mintermization = self.mintermization.with_max_nodes(max_nodes);
        self
    }

    /// Reads the only automaton in `text`. Names in quotes on the body lines keep the quotes if `quotes` says so.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `text` is not a single NFA with vectors of bits as symbols or is malformed. Nothing of it is
    /// kept then.
    pub fn add(&mut self, text: impl AsRef<str>, quotes: Quotes) -> Result<Route, ParseError> {
        let text = text.as_ref();

        if self.add_fast(text) {
            return Ok(Route::Fast);
        }

        let section = Section::only(text, AutomatonKind::Nfa)?;
        let automaton = IntermediateAutomaton::from_section(&section, quotes)?;
        self.add_automaton(&automaton)?;

        Ok(Route::General)
    }

    /// Adds `automaton`.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if `automaton` is not an NFA with vectors of bits as symbols, has a malformed transition or an
    /// unsupported formula of the final states. Nothing of it is kept then.
    pub fn add_automaton(
        &mut self,
        automaton: &IntermediateAutomaton<'_>,
    ) -> Result<(), ParseError> {
        self.keep(|reader| reader.label(automaton))
    }

    /// Reads the only automaton in `text` if it is of the most common form.
    pub(super) fn add_fast(&mut self, text: &str) -> bool {
        self.keep(|reader| reader.read_fast(text)).is_ok()
    }

    /// Makes the automata read so far. The names of the minterms, which are their numbers, are translated by
    /// `alphabet`.
    ///
    /// The reader has no automata then, also after an error, but the names of the bits keep their order.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the formulas are too large or if the alphabet has no symbol for a name.
    pub fn build(
        &mut self,
        alphabet: &mut (impl NameToSymbol + ?Sized),
    ) -> Result<Vec<Named<Nfa>>, ParseError> {
        let mut automata = self.finish()?;
        let mut built = Vec::new();
        while let Some(automaton) = automata.next_with(&[], alphabet)? {
            built.push(automaton);
        }

        Ok(built)
    }

    /// The automata read so far, to be made one by one, each with names of states given beforehand.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the formulas are too large.
    #[doc(hidden)]
    pub fn finish(&mut self) -> Result<MintermizedNfas, ParseError> {
        let automata = mem::take(&mut self.automata);
        let functions = mem::take(&mut self.functions)
            .into_iter()
            .collect::<Vec<_>>();

        let partition = self.mintermization.partition(&functions)?;

        Ok(MintermizedNfas {
            symbols: vec![None; partition.minterms.len()],
            minterms_of_function: partition.minterms_of_source,
            automata: automata.into_iter(),
        })
    }

    /// Keeps the automaton that `read` gives. If it fails, the reader forgets what it learned from the automaton, as
    /// that would split the minterms further.
    fn keep<E>(&mut self, read: impl FnOnce(&mut Self) -> Result<LabelledNfa, E>) -> Result<(), E> {
        let num_functions = self.functions.len();
        let checkpoint = self.mintermization.checkpoint();

        match read(self) {
            Ok(automaton) => {
                self.automata.push(automaton);
                Ok(())
            }
            Err(error) => {
                self.functions.truncate(num_functions);
                self.mintermization.rollback(checkpoint);

                Err(error)
            }
        }
    }

    /// The index of the function of `formula`. `None` if no vector satisfies the formula.
    fn function(&mut self, formula: FormulaRef<'_, '_>) -> Result<Option<usize>, BddError> {
        let function = self.mintermization.formula(formula)?;
        Ok((!function.is_zero()).then(|| self.functions.insert_full(function).0))
    }

    fn label(&mut self, automaton: &IntermediateAutomaton<'_>) -> Result<LabelledNfa, ParseError> {
        if automaton.kind != AutomatonKind::Nfa || automaton.alphabet != AlphabetKind::Bitvector {
            return Err(ParseError::WrongKind {
                kind: automaton.section_kind(),
                required: "NFA-bits",
            });
        }

        // A transition has two states, which bounds the numbers worth indexing.
        let mut names = StateNames::with_max_number::<&str>([], 2 * automaton.transitions.len());
        let initial = automaton
            .initial_names()
            .map(|name| names.state(name))
            .collect::<Result<_, _>>()?;

        let mut transitions = Vec::with_capacity(automaton.transitions.len());

        for transition in &automaton.transitions {
            let Some((symbols, target)) = transition.symbols_and_target() else {
                return Err(ParseError::MalformedTransition {
                    state: transition.source.token().to_owned(),
                });
            };

            if let Some(function) = self.function(symbols)? {
                transitions.push(LabelledTransition {
                    source: names.state(transition.source.name())?,
                    function,
                    target: names.state(target.name())?,
                });
            }
        }

        LabelledNfa::new(names, initial, transitions, &automaton.final_states()?)
    }

    fn read_fast(&mut self, text: &str) -> Result<LabelledNfa, Uncovered> {
        let mut lines = Lines::new(text);
        if lines.next_kind()? != Some("NFA-bits") {
            return Err(Uncovered);
        }

        let mut header = Header::default();
        let mut body = None;

        while let Some(line) = lines.next_line()? {
            match line {
                Line::Key { key, values } => {
                    let Some(known) = SectionKey::parse(key, AutomatonKind::Nfa)? else {
                        continue;
                    };

                    if body.is_some() {
                        return Err(Uncovered);
                    }

                    header.add(key, known, values)?;
                }
                Line::Body(tokens) => {
                    let body = match &mut body {
                        Some(body) => body,
                        None => body.insert(Body::new(text, &header)?),
                    };

                    body.read_transition(tokens, self)?;
                }
            }
        }

        if !lines.rest().is_empty() {
            return Err(Uncovered);
        }

        let body = body.map_or_else(|| Body::new(text, &header), Ok)?;
        let automaton = LabelledNfa::new(
            body.names,
            body.initial,
            body.transitions,
            &body.final_states,
        )?;

        Ok(automaton)
    }
}

/// The states and transitions read so far and what is needed to read more of them.
#[derive(Debug)]
struct Body<'a> {
    text: &'a str,
    /// The automaton without its transitions, which reads them.
    automaton: IntermediateAutomaton<'a>,
    names: StateNames,
    initial: Vec<State>,
    final_states: FinalStates<'a>,
    transitions: Vec<LabelledTransition>,
    /// The functions of the formulas read so far, by the text of the formulas. One formula usually labels many
    /// transitions.
    functions: FxHashMap<&'a str, Option<usize>>,
    /// A buffer for the tokens of a transition.
    line: Vec<NamedToken<'a>>,
}

impl<'a> Body<'a> {
    fn new(text: &'a str, header: &Header<'a>) -> Result<Body<'a>, Uncovered> {
        let keys = header.namings.values().map(|&key| (key, Vec::new()));
        let automaton = IntermediateAutomaton::from_keys(
            AutomatonKind::Nfa,
            AlphabetKind::Bitvector,
            &keys.collect::<Keys<'_>>(),
        )?;

        let namings = &automaton.namings;
        let initial = header.initial.as_deref().unwrap_or_default();
        let final_states = header.final_states.as_deref().unwrap_or_default();

        // A name takes a few bytes of the text, which bounds the numbers worth indexing.
        let mut names = StateNames::with_max_number::<&str>([], text.len() / 4);
        let initial = initial
            .iter()
            .map(|&token| Ok(names.state(state_name(token, namings)?)?))
            .collect::<Result<_, Uncovered>>()?;

        Ok(Body {
            text,
            names,
            initial,
            final_states: read_final_states(final_states, namings)?,
            automaton,
            transitions: Vec::new(),
            functions: FxHashMap::default(),
            line: Vec::new(),
        })
    }

    /// Reads a body line, which has to be a source, a formula and a target.
    fn read_transition(
        &mut self,
        tokens: &[Token<'a>],
        reader: &mut BitvectorReader,
    ) -> Result<(), Uncovered> {
        let [source, formula @ .., target] = tokens else {
            return Err(Uncovered);
        };

        if formula.last().is_none_or(|token| token.source() == "&") {
            return Err(Uncovered);
        }

        let source = state_name(*source, &self.automaton.namings)?;
        let formula_text = source_of(self.text, formula);

        let function = if let Some(&function) = self.functions.get(formula_text) {
            function
        } else {
            let function = self.read_formula(tokens, reader)?;
            self.functions.insert(formula_text, function);

            function
        };

        let Some(function) = function else {
            // The transition is left out, so its target can also be a constant.
            return if target.is_quoted() || target.is_syntax() {
                Err(Uncovered)
            } else {
                Ok(())
            };
        };

        let target = state_name(*target, &self.automaton.namings)?;
        self.transitions.push(LabelledTransition {
            source: self.names.state(source)?,
            function,
            target: self.names.state(target)?,
        });

        Ok(())
    }

    /// The index of the function of the formula on the body line `tokens`. `None` if no vector satisfies it.
    fn read_formula(
        &mut self,
        tokens: &[Token<'a>],
        reader: &mut BitvectorReader,
    ) -> Result<Option<usize>, Uncovered> {
        if tokens.iter().any(|token| token.is_quoted()) {
            return Err(Uncovered);
        }

        self.line.clear();
        self.line
            .extend(tokens.iter().copied().map(NamedToken::from));

        let transition = self.automaton.read_transition(&self.line)?;
        let (symbols, _) = transition.symbols_and_target().ok_or(Uncovered)?;

        Ok(reader.function(symbols)?)
    }
}

/// The part of `text` from the first to the last of `tokens`, which are slices of it.
fn source_of<'a>(text: &'a str, tokens: &[Token<'a>]) -> &'a str {
    let range_of = |token: &Token<'_>| {
        text.substr_range(token.source())
            .expect("a token is a slice of the text")
    };

    match tokens {
        [] => unreachable!("a formula has a token"),
        [first, .., last] => &text[range_of(first).start..range_of(last).end],
        [token] => token.source(),
    }
}

/// The name of the state that `token` stands for. Names in quotes are for the general reader.
fn state_name<'a>(token: Token<'a>, namings: &Namings<'_>) -> Result<&'a str, Uncovered> {
    if token.is_quoted() {
        return Err(Uncovered);
    }

    namings.state_name(token.source()).ok_or(Uncovered)
}

/// Reads the final states if they are a list of states, a conjunction of negated states or a constant.
fn read_final_states<'a>(
    tokens: &[Token<'a>],
    namings: &Namings<'_>,
) -> Result<FinalStates<'a>, Uncovered> {
    let is_negation = |token: &Token<'_>| token.source() == "!";

    match tokens {
        [token] if token.source() == "\\true" => Ok(FinalStates::AllBut(Vec::new())),
        [token] if token.source() == "\\false" => Ok(FinalStates::Named(Vec::new())),
        [first, ..] if is_negation(first) => tokens
            .split(|token| token.source() == "&")
            .map(|part| match part {
                [negation, state] if is_negation(negation) => state_name(*state, namings),
                _ => Err(Uncovered),
            })
            .collect::<Result<_, _>>()
            .map(FinalStates::AllBut),
        _ => tokens
            .iter()
            .map(|&token| state_name(token, namings))
            .collect::<Result<_, _>>()
            .map(FinalStates::Named),
    }
}

impl From<BddError> for ParseError {
    fn from(error: BddError) -> ParseError {
        match error {
            BddError::TooManyNodes { max_nodes } => ParseError::TooManyNodes { max_nodes },
            BddError::TooManyMinterms { max_minterms } => {
                ParseError::TooManyMinterms { max_minterms }
            }
        }
    }
}
