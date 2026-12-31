//! The numbering of the states by their names.

use std::borrow::Cow;
use std::iter::Peekable;
use std::vec;

use mata_types::ids::OptionalState;
use mata_types::{State, Symbol};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{FinalStates, ParseError};

/// The largest number of digits with which every number fits `u64`.
const MAX_DIGITS: usize = 19;

/// The states with the names given to them.
///
/// A new name gets the lowest number above those of the states in use. Names that the caller gives to states beforehand
/// keep them, and no new name gets the number of such a state.
///
/// ```
/// use mata_types::State;
/// use mata_syntax::parser::{ParseError, StateNames};
///
/// let mut names = StateNames::new([("sink", 1)]);
/// assert_eq!(names.state("q7")?, State::from(0));
/// assert_eq!(names.state("q3")?, State::from(2));
/// assert_eq!(names.state("sink")?, State::from(1));
/// assert_eq!(names.state("q7")?, State::from(0));
/// assert_eq!(names.num_states(), 3);
/// # Ok::<(), ParseError>(())
/// ```
#[derive(Clone, Debug)]
pub struct StateNames {
    /// The prefix of the numbered names, fixed by the first name that ends with a number.
    prefix: Option<String>,
    /// The states of the names with the prefix and a number, by the number.
    numbered: Vec<OptionalState>,
    /// The largest number in `numbered`, which bounds its size.
    max_number: usize,
    others: FxHashMap<String, State>,
    /// The states of the names given beforehand that no new state has passed yet, in ascending order.
    reserved: Peekable<vec::IntoIter<State>>,
    num_states: usize,
    /// The lowest number that a new state can have, if new states may be below those in use.
    next_free: Option<usize>,
}

impl StateNames {
    /// Starts with the given names. A state counts as used once its name is asked for.
    ///
    /// An automaton has all states below the largest one in use, so a state with a large number takes much memory.
    pub fn new(names: impl IntoIterator<Item = (impl AsRef<str>, impl Into<State>)>) -> StateNames {
        let names = names.into_iter().map(|(name, state)| (name, state.into()));
        StateNames::with_max_number(names, 0)
    }

    /// Starts with the given names like [`new`](StateNames::new), but looks up numbered names without hashing.
    ///
    /// Names that end with a number larger than `max_number` are still hashed, so that they take little memory. A
    /// quarter of the length of the text is a good bound.
    #[doc(hidden)]
    pub fn with_max_number<N: AsRef<str>>(
        names: impl IntoIterator<Item = (N, State)>,
        max_number: usize,
    ) -> StateNames {
        let mut state_names = StateNames {
            prefix: None,
            numbered: Vec::new(),
            max_number,
            others: FxHashMap::default(),
            reserved: Vec::new().into_iter().peekable(),
            num_states: 0,
            next_free: None,
        };

        let mut reserved = Vec::new();
        for (name, state) in names {
            state_names.insert(name.as_ref(), state);
            reserved.push(state);
        }

        reserved.sort_unstable();
        state_names.reserved = reserved.into_iter().peekable();

        state_names
    }

    /// Gives every new name the lowest number of no other state, even below the states in use.
    ///
    /// ```
    /// use mata_types::State;
    /// use mata_syntax::parser::{ParseError, StateNames};
    ///
    /// let mut names = StateNames::new([("sink", 1)]).with_lowest_numbers();
    /// assert_eq!(names.state("sink")?, State::from(1));
    /// assert_eq!(names.state("p")?, State::from(0));
    /// assert_eq!(names.state("q")?, State::from(2));
    /// # Ok::<(), ParseError>(())
    /// ```
    #[must_use]
    pub fn with_lowest_numbers(mut self) -> StateNames {
        self.next_free = Some(0);
        self
    }

    /// The number of states of the smallest automaton with all the states in use.
    #[must_use]
    pub const fn num_states(&self) -> usize {
        self.num_states
    }

    /// The state named `name`, a new one if the name is new.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    #[inline]
    pub fn state(&mut self, name: impl AsRef<str>) -> Result<State, ParseError> {
        self.state_of(name.as_ref())
    }

    fn state_of(&mut self, name: &str) -> Result<State, ParseError> {
        let number = self.number_of(name);
        let known = match number {
            Some(number) => self.numbered.get(number).and_then(|state| state.get()),
            None => self.others.get(name).copied(),
        };

        if let Some(state) = known {
            self.num_states = self.num_states.max(state.index() + 1);
            return Ok(state);
        }

        let state = self.new_state()?;
        self.insert(name, state);

        Ok(state)
    }

    /// The states that `final_states` describes. Listed names can be new.
    #[doc(hidden)]
    pub fn final_states(
        &mut self,
        final_states: &FinalStates<'_>,
    ) -> Result<Vec<State>, ParseError> {
        match final_states {
            FinalStates::Named(names) => names.iter().map(|name| self.state(name)).collect(),
            FinalStates::AllBut(names) => {
                let names = names.iter().copied().collect::<FxHashSet<_>>();
                let states = self
                    .iter()
                    .filter(|(name, _)| !names.contains(&**name))
                    .map(|(_, state)| state)
                    .collect();

                Ok(states)
            }
        }
    }

    /// Asks for the same names in the same order again, but with the names `given` beforehand. Returns the new states
    /// by the old ones, each of which has one name.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`](ParseError::TooManyStates) if no number is left for a new state.
    #[doc(hidden)]
    pub fn renumber(&mut self, given: &[(&str, State)]) -> Result<Vec<State>, ParseError> {
        let mut renumbered = StateNames::with_max_number(given.iter().copied(), self.max_number);
        let mut names = self.iter().collect::<Vec<_>>();
        names.sort_unstable_by_key(|&(_, state)| state);

        let states = names
            .iter()
            .map(|(name, _)| renumbered.state(name))
            .collect::<Result<_, _>>()?;

        *self = renumbered;

        Ok(states)
    }

    /// The names with their states, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (Cow<'_, str>, State)> {
        let prefix = self.prefix.as_deref().unwrap_or_default();
        let numbered = self
            .numbered
            .iter()
            .enumerate()
            .filter_map(|(number, state)| Some((number, state.get()?)))
            .map(move |(number, state)| (format!("{prefix}{number}").into(), state));

        let others = self
            .others
            .iter()
            .map(|(name, &state)| (name.into(), state));

        numbered.chain(others)
    }

    /// The lowest number that is not reserved, above the states in use unless new states may be below them.
    fn new_state(&mut self) -> Result<State, ParseError> {
        let mut index = self.next_free.unwrap_or(self.num_states);

        while let Some(reserved) = self.reserved.next_if(|state| state.index() <= index) {
            // Several names can have the same state.
            if reserved.index() == index {
                index += 1;
            }
        }

        let state = State::new(index).map_err(|_| ParseError::TooManyStates)?;
        self.num_states = self.num_states.max(index + 1);
        self.next_free = self.next_free.map(|_| index + 1);

        Ok(state)
    }

    fn insert(&mut self, name: &str, state: State) {
        if let Some(number) = self.number_of(name) {
            if number >= self.numbered.len() {
                self.numbered.resize(number + 1, OptionalState::NONE);
            }

            self.numbered[number] = state.into();
        } else {
            self.others.insert(name.to_owned(), state);
        }
    }

    /// The number in `name` if its state is in `numbered`. The first name with a number fixes the prefix.
    fn number_of(&mut self, name: &str) -> Option<usize> {
        let digits = if let Some(prefix) = &self.prefix {
            // The prefix is short or empty, so a loop is faster than a call that compares memory.
            let is_prefixed = name.len() > prefix.len()
                && name
                    .bytes()
                    .zip(prefix.bytes())
                    .all(|(byte, expected)| byte == expected);

            if !is_prefixed {
                return None;
            }

            &name[prefix.len()..]
        } else {
            let prefix = name.trim_end_matches(|character: char| character.is_ascii_digit());
            &name[prefix.len()..]
        };

        // With leading zeros, two names would have the same number.
        let is_canonical = digits.len() == 1 || !digits.starts_with('0');
        if digits.is_empty() || digits.len() > MAX_DIGITS || !is_canonical {
            return None;
        }

        let number = digits.bytes().try_fold(0_u64, |number, byte| {
            byte.is_ascii_digit()
                .then(|| number * 10 + u64::from(byte - b'0'))
        })?;

        if self.prefix.is_none() {
            let prefix_len = name.len() - digits.len();
            self.prefix = Some(name[..prefix_len].to_owned());
        }

        usize::try_from(number)
            .ok()
            .filter(|&number| number <= self.max_number)
    }
}

/// No names.
impl Default for StateNames {
    fn default() -> StateNames {
        StateNames::with_max_number::<&str>([], 0)
    }
}

/// An automaton or a transducer with the names of its states.
#[derive(Clone, Debug)]
pub struct Named<A> {
    /// The automaton itself.
    pub automaton: A,
    /// The names of its states.
    pub names: StateNames,
}

/// The parts of an automaton whose states and symbols have their numbers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NumberedAutomaton {
    /// The number of states, which are below it.
    pub num_states: usize,
    /// The source, the symbol and the target of every transition, in the order of the text.
    pub transitions: Vec<(State, Symbol, State)>,
    /// The initial states.
    pub initial: Vec<State>,
    /// The final states.
    pub finals: Vec<State>,
}
