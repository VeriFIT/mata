//! The fast reader of sections whose body lines are a source state, a symbol and a target state.
//!
//! The general reader keeps the tokens of a whole text first, which takes more time and memory.

use std::iter::{self, FusedIterator};
use std::mem;

use mata_types::alphabet::{LevelNameToSymbol, parse_plain_number};
use mata_types::{Level, Levels, State, Symbol};

use super::lexer::{Line, Lines};
use super::section::{DEFAULT_NUM_LEVELS, Keys, SectionKey, add_values};
use super::{
    AutomatonKind, NamedToken, Namings, ParseError, Quotes, StateNames, Token, read_symbol_on_level,
};

/// An automaton without its transitions, from [`finish`](ExplicitReader::finish).
#[derive(Clone, Debug)]
pub struct ExplicitAutomaton {
    /// The names of the states and their number.
    pub names: StateNames,
    /// The initial states in the order of the text.
    pub initial: Vec<State>,
    /// The final states in the order of the text.
    pub finals: Vec<State>,
    /// The levels of the states of a transducer, up to the last state with a level in the text. There are two levels if
    /// the text does not give their number. An NFA has one level and no state in the list.
    pub levels: Levels,
}

/// Why an [`ExplicitReader`] ends.
#[derive(Debug)]
enum Stop {
    End,
    /// The text leaves the covered part of the format.
    Uncovered,
    Failed(ParseError),
}

impl From<ParseError> for Stop {
    fn from(error: ParseError) -> Stop {
        Stop::Failed(error)
    }
}

/// The states read so far and what is needed to read more of them.
#[derive(Debug)]
struct States<'a> {
    kind: AutomatonKind,
    /// The keys whose values are not used yet.
    keys: Keys<'a>,
    namings: Namings<'a>,
    automaton: ExplicitAutomaton,
}

impl<'a> States<'a> {
    fn add_key(
        &mut self,
        key: &'a str,
        values: &[Token<'a>],
        is_in_body: bool,
    ) -> Result<(), Stop> {
        // Misspelled keys are reported when the whole format is read, after the errors later in the text.
        let Some(known) = SectionKey::parse(key, self.kind).map_err(|_| Stop::Uncovered)? else {
            return Ok(());
        };

        let is_after_body = match self.kind {
            AutomatonKind::Nfa => known == SectionKey::Final,
            AutomatonKind::Nft => matches!(known, SectionKey::Naming(..)),
        };

        if is_in_body && !is_after_body {
            return Err(Stop::Uncovered);
        }

        add_values(&mut self.keys, key, values);

        Ok(())
    }

    /// Reads the keys that come before the body.
    fn start_body(&mut self) -> Result<(), Stop> {
        if self.kind == AutomatonKind::Nfa {
            // An error later in the text comes first when the whole format is read, so this one is not reported.
            self.namings = Namings::from_plain_keys(&self.keys).ok_or(Stop::Uncovered)?;

            self.automaton.initial = self.states_of_key("Initial")?;

            return Ok(());
        }

        self.automaton.initial = self.states_of_key("Initial")?;
        self.automaton.finals = self.states_of_key("Final")?;

        let mut has_level = Vec::new();

        for value in self.keys.remove("Levels").unwrap_or_default() {
            let (name, level) = value.split_once(':').ok_or(Stop::Uncovered)?;
            let state = self.state(&NamedToken::Plain(name))?;
            let level = parse_plain_number(level).ok_or(Stop::Uncovered)?;

            has_level.resize(self.automaton.names.num_states(), false);
            if mem::replace(&mut has_level[state], true) {
                return Err(Stop::Uncovered);
            }

            self.automaton.levels.set(state, Level::new(level));
        }

        if let Some(values) = self.keys.remove("LevelsNum") {
            let [value] = &*values else {
                return Err(Stop::Uncovered);
            };

            let num_levels = parse_plain_number(value).ok_or(Stop::Uncovered)?;
            self.automaton.levels.set_num_levels(num_levels as usize);
        }

        Ok(())
    }

    /// Reads the keys that may come after the body.
    fn end_body(&mut self) -> Result<(), Stop> {
        if self.kind == AutomatonKind::Nfa {
            self.automaton.finals = self.states_of_key("Final")?;
        }

        Ok(())
    }

    fn states_of_key(&mut self, key: &str) -> Result<Vec<State>, Stop> {
        self.keys
            .remove(key)
            .unwrap_or_default()
            .into_iter()
            .map(|name| self.state(&NamedToken::Plain(&name)))
            .collect()
    }

    /// The state that `token` stands for.
    fn state(&mut self, token: &NamedToken<'_>) -> Result<State, Stop> {
        let name = match self.kind {
            AutomatonKind::Nfa => {
                let recognized = self.namings.state(token).ok_or(Stop::Uncovered)?;
                recognized.name(token.name())
            }
            AutomatonKind::Nft => token.name(),
        };

        Ok(self.automaton.names.state(name)?)
    }
}

/// Reads the transitions of an automaton one by one, without a formula for each of them.
///
/// The iterator gives the source, the symbol and the target of every transition in the order of the text. It also ends
/// at an error and where the text leaves the part of the format that this reader covers.
/// [`finish`](ExplicitReader::finish) then tells which it was and gives the rest of the automaton.
///
/// The covered part is a single section, of type `NFA` or `NFA-explicit` for an NFA and `NFT` or `NFT-explicit` for a
/// transducer. Its keys come before the body, except for the final states of an NFA, no states are given by formulas,
/// the names of an NFA are not listed, and no state of a transducer has two levels.
/// [`Sections`](crate::parser::Sections) read the whole format.
///
/// The states are numbered as their names come, the initial states first. For an NFA, those of the transitions follow,
/// and then the final states. For a transducer, the final states come second, then those with a level, and then those of
/// the transitions.
///
/// ```
/// use mata_syntax::parser::{AutomatonKind, ExplicitReader, ParseError};
/// use mata_types::{Alphabet, State};
///
/// let text = "@NFA-explicit\n%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\nq1 b q0\n";
/// let mut alphabet = Alphabet::new();
/// let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, &mut alphabet);
/// let transitions = reader.by_ref().collect::<Vec<_>>();
/// let automaton = reader.finish()?.expect("the text is a plain list of transitions");
///
/// assert_eq!(transitions.len(), 2);
/// assert_eq!(automaton.names.num_states(), 2);
/// assert_eq!(automaton.initial, [State::from(0)]);
/// assert_eq!(automaton.finals, [State::from(1)]);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Debug)]
pub struct ExplicitReader<'a, A: ?Sized> {
    lines: Lines<'a>,
    alphabet: &'a mut A,
    quotes: Quotes,
    states: States<'a>,
    is_in_body: bool,
    /// Why the iterator ended.
    stop: Option<Stop>,
}

impl<'a, A: LevelNameToSymbol + ?Sized> ExplicitReader<'a, A> {
    /// Reads an automaton of kind `kind` from `text`. The names of its symbols are translated by `alphabet`, on the
    /// levels of the source states. An NFA has only level 0.
    #[must_use]
    pub fn new(kind: AutomatonKind, text: &'a str, alphabet: &'a mut A) -> ExplicitReader<'a, A> {
        let mut lines = Lines::new(text);

        let stop = match lines.next_kind() {
            Ok(Some(name)) if kind.is_explicit_type(name) => None,
            Ok(_) => Some(Stop::Uncovered),
            Err(error) => Some(Stop::Failed(error)),
        };

        let num_levels = match kind {
            AutomatonKind::Nfa => 1,
            AutomatonKind::Nft => DEFAULT_NUM_LEVELS,
        };

        let automaton = ExplicitAutomaton {
            // A name takes a few bytes of the text, which bounds the numbers worth indexing.
            names: StateNames::with_max_number(iter::empty::<(&str, State)>(), text.len() / 4),
            initial: Vec::new(),
            finals: Vec::new(),
            levels: Levels::empty(num_levels),
        };

        ExplicitReader {
            lines,
            alphabet,
            quotes: Quotes::default(),
            states: States {
                kind,
                keys: Keys::new(),
                namings: Namings::default(),
                automaton,
            },
            is_in_body: false,
            stop,
        }
    }

    /// Starts with the states in `names`.
    #[must_use]
    pub fn with_names(mut self, names: StateNames) -> ExplicitReader<'a, A> {
        self.states.automaton.names = names;
        self
    }

    /// Sets whether names in quotes on the body lines keep the quotes. They do not by default.
    #[must_use]
    pub fn with_quotes(mut self, quotes: Quotes) -> ExplicitReader<'a, A> {
        self.quotes = quotes;
        self
    }

    /// Skips the transitions not read yet and returns the rest of the automaton. `None` if the text leaves the covered
    /// part of the format, and may still be right or wrong. The alphabet has the names read until then.
    ///
    /// # Errors
    ///
    /// A [`ParseError`] if the text is malformed or if the alphabet has no symbol for a name.
    pub fn finish(mut self) -> Result<Option<ExplicitAutomaton>, ParseError> {
        loop {
            match self.stop {
                None => self.next(),
                Some(Stop::End) => return Ok(Some(self.states.automaton)),
                Some(Stop::Uncovered) => return Ok(None),
                Some(Stop::Failed(error)) => return Err(error),
            };
        }
    }

    /// Reads the lines up to the next transition.
    fn read_transition(&mut self) -> Result<(State, Symbol, State), Stop> {
        loop {
            let line = self.lines.next_line()?;
            if let Some(Line::Key { key, values }) = line {
                self.states.add_key(key, values, self.is_in_body)?;
                continue;
            }

            if !self.is_in_body {
                self.states.start_body()?;
                self.is_in_body = true;
            }

            let Some(Line::Body(tokens)) = line else {
                if !self.lines.rest().is_empty() {
                    return Err(Stop::Uncovered);
                }

                self.states.end_body()?;

                return Err(Stop::End);
            };

            let [source, symbol, target] = tokens else {
                return Err(Stop::Uncovered);
            };

            if self.states.kind == AutomatonKind::Nfa && symbol.is_syntax() {
                return Err(Stop::Uncovered);
            }

            let source = self.states.state(&NamedToken::new(*source, self.quotes))?;

            let level = self.states.automaton.levels.level(source);
            let symbol = read_symbol_on_level(&symbol.name(self.quotes), level, self.alphabet)
                .map_err(ParseError::from)?;

            let target = self.states.state(&NamedToken::new(*target, self.quotes))?;

            return Ok((source, symbol, target));
        }
    }
}

impl<A: LevelNameToSymbol + ?Sized> Iterator for ExplicitReader<'_, A> {
    type Item = (State, Symbol, State);

    fn next(&mut self) -> Option<(State, Symbol, State)> {
        if self.stop.is_some() {
            return None;
        }

        match self.read_transition() {
            Ok(transition) => Some(transition),
            Err(stop) => {
                self.stop = Some(stop);
                None
            }
        }
    }
}

impl<A: LevelNameToSymbol + ?Sized> FusedIterator for ExplicitReader<'_, A> {}
