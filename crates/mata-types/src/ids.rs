//! The numbers of states and symbols, and the lists of them that algorithms return.

use std::char::CharTryFromError;
use std::num::TryFromIntError;
use std::{fmt, iter, slice};

use thiserror::Error;

#[cfg(all(feature = "state64", not(target_pointer_width = "64")))]
compile_error!(
    "The feature `state64` needs a target with 64 bits, as the number of a state is an index."
);

/// The number inside of a [`State`], and of other items that an automaton can have many of, such as transitions.
#[cfg(not(feature = "state64"))]
pub type Raw = u32;

/// The number inside of a [`State`], and of other items that an automaton can have many of, such as transitions. On a
/// target with 64 bits, this is the number of an index itself.
#[cfg(feature = "state64")]
pub type Raw = usize;

#[cfg(not(feature = "state64"))]
#[inline]
#[must_use]
pub const fn to_index(number: Raw) -> usize {
    number as usize
}

#[cfg(feature = "state64")]
#[inline]
#[must_use]
pub const fn to_index(number: Raw) -> usize {
    number
}

/// A number is too large for a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("too many states")]
pub struct TooManyStates;

/// Defines a number of one kind of item, which indexes lists of these items.
#[doc(hidden)]
#[macro_export]
macro_rules! number {
    ($(#[$doc:meta])* $visibility:vis $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(transparent)]
        $visibility struct $name($crate::ids::Raw);

        impl $name {
            #[inline]
            $visibility fn index(self) -> usize {
                $crate::ids::to_index(self.0)
            }
        }

        impl From<usize> for $name {
            #[inline]
            fn from(index: usize) -> $name {
                $name($crate::ids::Raw::try_from(index).expect("the number of an item fits into that of a state"))
            }
        }

        impl From<$name> for usize {
            #[inline]
            fn from(number: $name) -> usize {
                number.index()
            }
        }

        $crate::index_lists!($name);
    };
}

/// The number of a state, which has 32 bits, or 64 bits with the feature `state64`.
///
/// The states of an automaton with `n` states are numbered from 0 to `n - 1`.
///
/// Functions that take a state also take a small number, such as the literal 3 or any `u16`. All others go through
/// [`new`](State::new), which checks them.
///
/// ```
/// use mata_types::{State, StateSet};
///
/// let set = StateSet::from([0, 2]);
/// assert!(set.contains(2));
///
/// let last = State::new(set.len())?;
/// assert_eq!(last, State::from(2));
/// assert!(set.contains(last));
///
/// assert!(State::new(usize::MAX).is_err());
/// # Ok::<(), mata_types::TooManyStates>(())
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(transparent))]
#[repr(transparent)]
pub struct State(Raw);

impl State {
    /// The most states that an automaton can have.
    pub const MAX_STATES: usize = to_index(Raw::MAX);

    /// The most transitions that an automaton can have for the algorithms that number them.
    ///
    /// These are the minimization, the simulation and the bisimulation, and all that uses one of them. An automaton
    /// itself may have more transitions, but then these algorithms can panic, and `minimize_within` returns an error.
    /// In an automaton over intervals, the transitions over the classes of an `AlphabetPartition` count.
    pub const MAX_TRANSITIONS: usize = to_index(Raw::MAX);

    /// The state with number `index`.
    ///
    /// # Errors
    ///
    /// [`TooManyStates`] if `index` is not below [`MAX_STATES`](State::MAX_STATES).
    #[inline]
    pub fn new(index: usize) -> Result<State, TooManyStates> {
        State::below_limit(index).ok_or(TooManyStates)
    }

    /// The state with number `index`, where `index` is below a number of states.
    ///
    /// # Panics
    ///
    /// If an automaton cannot have so many states.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn from_index(index: usize) -> State {
        State::below_limit(index).expect("the number of states is below the limit")
    }

    /// Whether an automaton can have `num_states` states.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn can_number(num_states: usize) -> bool {
        Raw::try_from(num_states).is_ok()
    }

    /// Checks that an automaton can have `num_states` states.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_STATES`](State::MAX_STATES).
    #[doc(hidden)]
    #[inline]
    pub fn assert_states(num_states: usize) {
        assert!(State::can_number(num_states), "too many states");
    }

    /// Checks that an algorithm can number `num_transitions` transitions.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS).
    #[doc(hidden)]
    pub fn assert_transitions(num_transitions: usize) {
        assert!(
            Raw::try_from(num_transitions).is_ok(),
            "too many transitions"
        );
    }

    /// The first `num_states` states.
    ///
    /// # Panics
    ///
    /// If an automaton cannot have so many states.
    #[doc(hidden)]
    #[inline]
    pub fn first(
        num_states: usize,
    ) -> impl DoubleEndedIterator<Item = State> + ExactSizeIterator + Clone + use<> {
        let end = Raw::try_from(num_states).expect("too many states");
        (0..end).map(State)
    }

    #[inline]
    fn below_limit(index: usize) -> Option<State> {
        Raw::try_from(index)
            .ok()
            .filter(|&number| number != Raw::MAX)
            .map(State)
    }

    /// The number of this state, for indexing.
    #[inline]
    #[must_use]
    pub const fn index(self) -> usize {
        to_index(self.0)
    }
}

/// Lets numbers of one kind index lists with one item per number.
#[doc(hidden)]
#[macro_export]
macro_rules! index_lists {
    ($name:ty) => {
        /// The item with this number in a list with one item per number.
        impl<T> std::ops::Index<$name> for [T] {
            type Output = T;

            #[inline]
            fn index(&self, number: $name) -> &T {
                &self[number.index()]
            }
        }

        impl<T> std::ops::IndexMut<$name> for [T] {
            #[inline]
            fn index_mut(&mut self, number: $name) -> &mut T {
                &mut self[number.index()]
            }
        }

        /// The item with this number in a list with one item per number.
        impl<T> std::ops::Index<$name> for Vec<T> {
            type Output = T;

            #[inline]
            fn index(&self, number: $name) -> &T {
                &self[number.index()]
            }
        }

        impl<T> std::ops::IndexMut<$name> for Vec<T> {
            #[inline]
            fn index_mut(&mut self, number: $name) -> &mut T {
                &mut self[number.index()]
            }
        }
    };
}

index_lists!(State);

/// For states written by hand, `State::from(3)`.
//
// The only integer type, since a literal would fit more than one otherwise.
impl From<u16> for State {
    #[inline]
    fn from(index: u16) -> State {
        State(index.into())
    }
}

/// Lets functions that take states take borrowed ones.
impl From<&State> for State {
    #[inline]
    fn from(&state: &State) -> State {
        state
    }
}

/// A number that no state can have is an error.
#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for State {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<State, D::Error> {
        let number = Raw::deserialize(deserializer)?;
        State::new(to_index(number)).map_err(serde::de::Error::custom)
    }
}

/// Prints `q3`, as the `.mata` format does.
impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "q{}", self.0)
    }
}

impl From<State> for usize {
    #[inline]
    fn from(state: State) -> usize {
        state.index()
    }
}

/// A state or none in as much memory as a state, for tables over all states.
//
// The largest number, which is no state, stands for none. It is faster than the successor of a state in an
// `Option<NonZero>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct OptionalState(State);

impl OptionalState {
    pub const NONE: OptionalState = OptionalState(State(Raw::MAX));

    #[inline]
    #[must_use]
    pub fn get(self) -> Option<State> {
        (!self.is_none()).then_some(self.0)
    }

    #[inline]
    #[must_use]
    pub fn is_none(self) -> bool {
        self == OptionalState::NONE
    }
}

impl From<State> for OptionalState {
    #[inline]
    fn from(state: State) -> OptionalState {
        OptionalState(state)
    }
}

impl From<Option<State>> for OptionalState {
    #[inline]
    fn from(state: Option<State>) -> OptionalState {
        state.map_or(OptionalState::NONE, OptionalState::from)
    }
}

/// The name of [`EPSILON`](Symbol::EPSILON) in the `.mata` format. No alphabet has it as the name of another symbol.
pub const EPSILON_NAME: &str = "<eps>";

/// The name of [`DONT_CARE`](Symbol::DONT_CARE) in the `.mata` format. No alphabet has it as the name of another
/// symbol.
pub const DONT_CARE_NAME: &str = "<dntcr>";

/// What a transition reads, such as a letter or a byte. It is a plain number.
///
/// Functions that take a symbol also take a byte, a letter or a `u32`.
///
/// Automata from regular expressions read bytes, so the letter `a` is the symbol 97 there. [`TryFrom`] gives the
/// character of a symbol, and [`Word`] shows it for a whole word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(transparent)
)]
#[repr(transparent)]
pub struct Symbol(u32);

impl Symbol {
    /// The epsilon symbol, the largest number. A transition under it reads no input.
    pub const EPSILON: Symbol = Symbol(u32::MAX);

    /// The symbol that transducers read as any one symbol. In an NFA it is an ordinary symbol.
    pub const DONT_CARE: Symbol = Symbol(u32::MAX - 1);

    /// The symbol with number `value`.
    #[must_use]
    pub const fn new(value: u32) -> Symbol {
        Symbol(value)
    }

    /// The number of this symbol.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }

    /// Whether this is [`EPSILON`](Symbol::EPSILON).
    #[must_use]
    pub const fn is_epsilon(self) -> bool {
        self.0 == Symbol::EPSILON.0
    }

    /// Whether transitions of transducers under this symbol and under `other` can read the same.
    ///
    /// [`DONT_CARE`](Symbol::DONT_CARE) matches every symbol but [`EPSILON`](Symbol::EPSILON), and all others match
    /// only themselves.
    #[must_use]
    pub fn matches(self, other: impl Into<Symbol>) -> bool {
        let other = other.into();

        self == other
            || self == Symbol::DONT_CARE && !other.is_epsilon()
            || other == Symbol::DONT_CARE && !self.is_epsilon()
    }
}

impl From<u8> for Symbol {
    #[inline]
    fn from(byte: u8) -> Symbol {
        Symbol(u32::from(byte))
    }
}

/// The code point of a letter.
impl From<char> for Symbol {
    #[inline]
    fn from(letter: char) -> Symbol {
        Symbol(letter.into())
    }
}

impl From<u32> for Symbol {
    #[inline]
    fn from(value: u32) -> Symbol {
        Symbol(value)
    }
}

/// Lets functions that take a word or an alphabet take a borrowed one.
macro_rules! from_borrowed {
    ($($symbol:ty),*) => {
        $(
            impl From<&$symbol> for Symbol {
                #[inline]
                fn from(&symbol: &$symbol) -> Symbol {
                    symbol.into()
                }
            }
        )*
    };
}

from_borrowed!(Symbol, u8, char, u32);

impl From<Symbol> for u32 {
    fn from(symbol: Symbol) -> u32 {
        symbol.0
    }
}

/// The letter with this code point. An example at [`Word`] turns a whole word into a text.
impl TryFrom<Symbol> for char {
    type Error = CharTryFromError;

    /// Fails for a symbol that is no code point, such as [`EPSILON`](Symbol::EPSILON).
    fn try_from(symbol: Symbol) -> Result<char, CharTryFromError> {
        symbol.0.try_into()
    }
}

/// The byte with this number. A word of an automaton that reads bytes becomes a text in this way.
impl TryFrom<Symbol> for u8 {
    type Error = TryFromIntError;

    /// Fails for a symbol above 255.
    fn try_from(symbol: Symbol) -> Result<u8, TryFromIntError> {
        symbol.0.try_into()
    }
}

/// Prints the number, `<eps>` for [`EPSILON`](Symbol::EPSILON) or `<dntcr>` for [`DONT_CARE`](Symbol::DONT_CARE), as
/// the `.mata` format does.
impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Symbol::EPSILON => f.write_str(EPSILON_NAME),
            Symbol::DONT_CARE => f.write_str(DONT_CARE_NAME),
            Symbol(value) => write!(f, "{value}"),
        }
    }
}

/// A finite word.
///
/// Functions that take a word take everything that gives symbols, such as `b"ab"`, `"ab".chars()` or `&word`.
///
/// A word of code points turns into a text by [`char`]. If an automaton reads UTF-8, its symbols are bytes, and
/// [`decode_utf8`](crate::alphabet::decode_utf8) gives the code points first.
///
/// ```
/// use std::char::CharTryFromError;
///
/// use mata_types::{Symbol, Word};
///
/// let word = Word::from(b"cat".map(Symbol::from));
/// let text = word.into_iter().map(char::try_from).collect::<Result<String, _>>()?;
/// assert_eq!(text, "cat");
///
/// assert!(char::try_from(Symbol::EPSILON).is_err());
/// # Ok::<(), CharTryFromError>(())
/// ```
pub type Word = Vec<Symbol>;

/// A word with the states that an automaton visits while it reads the word.
///
/// A complete run has one state more than symbols. In a run of a transducer, `S` is an `Option<State>`, which is `None`
/// inside of a jump.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Run<S = State> {
    /// The symbols that are read.
    pub word: Word,
    /// The states in the order in which they are visited.
    pub path: Vec<S>,
}

/// The run of a transducer without jumps.
impl From<Run> for Run<Option<State>> {
    fn from(Run { word, path }: Run) -> Run<Option<State>> {
        Run {
            word,
            path: path.into_iter().map(Some).collect(),
        }
    }
}

/// The length of a path between states, or that there is no path, which is above all lengths.
//
// A path that visits no state twice has a length below the number of states. No path is the largest number, as in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Distance(Raw);

impl Distance {
    pub const NO_PATH: Distance = Distance(Raw::MAX);
    pub const ZERO: Distance = Distance(0);

    /// The distance `length`, which is below a number of states.
    #[inline]
    #[must_use]
    pub fn new(length: usize) -> Distance {
        Distance(State::from_index(length).0)
    }

    /// The length of a path with one step more than one of this length.
    #[inline]
    #[must_use]
    pub fn next(self) -> Distance {
        Distance(self.0 + 1)
    }

    /// The length, or `None` if there is no path.
    #[inline]
    #[must_use]
    pub fn get(self) -> Option<usize> {
        (self != Distance::NO_PATH).then(|| to_index(self.0))
    }
}

/// The length of a shortest path for each state, such as the one to a final state. States without a path have none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Distances {
    lengths: Vec<Distance>,
}

impl Distances {
    /// The given distances of the states 0, 1, 2 and so on.
    #[doc(hidden)]
    #[must_use]
    pub fn new(lengths: Vec<Distance>) -> Distances {
        Distances { lengths }
    }

    /// The length for a state, or `None` if there is no path.
    #[inline]
    #[must_use]
    pub fn get(&self, state: impl Into<State>) -> Option<usize> {
        self.lengths.get(state.into().index())?.get()
    }

    /// The distance for every state.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[Distance] {
        &self.lengths
    }

    /// The result of [`get`](Distances::get) for all states in order.
    #[inline]
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Option<usize>> + Clone {
        self.into_iter()
    }
}

impl<'a> IntoIterator for &'a Distances {
    type Item = Option<usize>;
    type IntoIter = iter::Map<slice::Iter<'a, Distance>, fn(&Distance) -> Option<usize>>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.lengths.iter().map(|length| length.get())
    }
}

#[doc(hidden)]
impl From<Distances> for Vec<Distance> {
    fn from(distances: Distances) -> Vec<Distance> {
        distances.lengths
    }
}

#[cfg(test)]
mod tests {
    use super::{Distance, OptionalState, Raw, State, Symbol, TooManyStates};

    #[test]
    fn number_of_states() {
        let last = State::MAX_STATES - 1;

        assert_eq!(State::new(last).map(State::index), Ok(last));
        assert_eq!(State::new(State::MAX_STATES), Err(TooManyStates));
        assert!(State::can_number(State::MAX_STATES));
        assert_eq!(
            State::first(State::MAX_STATES).next_back(),
            State::new(last).ok()
        );
    }

    // Elsewhere no list is longer than the limit.
    #[cfg(all(not(feature = "state64"), target_pointer_width = "64"))]
    #[test]
    #[should_panic(expected = "too many states")]
    fn too_many_states() {
        State::assert_states(State::MAX_STATES + 1);
    }

    #[test]
    fn most_transitions() {
        State::assert_transitions(State::MAX_TRANSITIONS);
    }

    // Elsewhere no number is above the limit.
    #[cfg(all(not(feature = "state64"), target_pointer_width = "64"))]
    #[test]
    #[should_panic(expected = "too many transitions")]
    fn too_many_transitions() {
        State::assert_transitions(State::MAX_TRANSITIONS + 1);
    }

    #[test]
    fn first_states() {
        assert_eq!(State::first(0).len(), 0);
        assert!(State::first(3).eq([0, 1, 2].map(State::from)));
    }

    #[test]
    fn indexing_by_state() {
        let mut marks = vec![0; 3];
        marks[State::from(1)] = 5;

        assert_eq!(marks, [0, 5, 0]);
        assert_eq!(marks[..2][State::from(1)], 5);
    }

    #[test]
    fn optional_states() {
        let last = State(Raw::MAX - 1);

        for state in [None, Some(State::from(0)), Some(last)] {
            assert_eq!(OptionalState::from(state).get(), state);
        }

        assert!(OptionalState::NONE.is_none());
        assert_eq!(size_of::<OptionalState>(), size_of::<State>());
    }

    #[test]
    fn distances() {
        let longest = Distance::new(State::MAX_STATES - 1);

        assert_eq!(Distance::ZERO.next().get(), Some(1));
        assert_eq!(longest.get(), Some(State::MAX_STATES - 1));
        assert_eq!(Distance::NO_PATH.get(), None);
        assert!(longest < Distance::NO_PATH);
    }

    #[test]
    fn printed_symbols() {
        for (symbol, printed) in [
            (Symbol::new(0), "0"),
            (Symbol::new(4_294_967_293), "4294967293"),
            (Symbol::DONT_CARE, "<dntcr>"),
            (Symbol::EPSILON, "<eps>"),
        ] {
            assert_eq!(symbol.to_string(), printed);
        }
    }

    #[test]
    fn letters() {
        for letter in ['\0', 'a', '\u{FF}', '\u{D7FF}', '\u{E000}', char::MAX] {
            assert_eq!(char::try_from(Symbol::from(letter)), Ok(letter));
        }

        for symbol in [0xD800, 0xDFFF, 0x11_0000]
            .map(Symbol::new)
            .into_iter()
            .chain([Symbol::DONT_CARE, Symbol::EPSILON])
        {
            assert!(char::try_from(symbol).is_err());
        }
    }

    #[test]
    fn bytes() {
        for byte in [0, b'a', u8::MAX] {
            assert_eq!(u8::try_from(Symbol::from(byte)), Ok(byte));
        }

        for symbol in [Symbol::new(256), Symbol::EPSILON] {
            assert!(u8::try_from(symbol).is_err());
        }
    }

    #[test]
    fn matching_symbols() {
        let [a, b] = [0, 1].map(Symbol::new);
        let symbols = [a, b, Symbol::DONT_CARE, Symbol::EPSILON];

        let matching = symbols.map(|symbol| symbols.map(|other| symbol.matches(other)));
        assert_eq!(
            matching,
            [
                [true, false, true, false],
                [false, true, true, false],
                [true, true, true, false],
                [false, false, false, true],
            ]
        );
    }
}
