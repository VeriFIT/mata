//! Adding transitions and paths to a transducer.
//!
//! Every public operation checks the states, the levels and the limits first, so an error leaves the transducer as it
//! was. Then [`insert_path`](Transducer::insert_path) adds the transitions and the states between them.

use std::iter;

use super::{JumpMode, LevelError, Transducer};
use crate::alphabet::LevelNameToSymbol;
use crate::delta::{Entry, Post};
use crate::nfa::EmptyWord;
use crate::{AlphabetError, Key, Level, LimitExceeded, Limits, State, Symbol};

/// Error of adding transitions or paths to a transducer, which stays as it was.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum InsertError {
    /// There is no symbol to read.
    #[error(transparent)]
    EmptyWord(#[from] EmptyWord),
    /// The transducer does not have a state.
    #[error("there is no state {}", .state.index())]
    UnknownState {
        /// The state.
        state: State,
    },
    /// There is no state to lead to.
    #[error("a transition needs a target")]
    NoTarget,
    /// There is not one word for each level.
    #[error("there are {num_words} words for {num_levels} levels")]
    WordCount {
        /// The number of words.
        num_words: usize,
        /// The number of levels.
        num_levels: usize,
    },
    /// The states that have to be on one level are not.
    #[error("Inserting word between source and target states with different levels.")]
    DifferentLevels,
    /// A word would not end on the level where it starts, as its last transition would lead down or stay on a level.
    #[error("a word of length {length} does not lead back to level {level}")]
    WordLength {
        /// The number of symbols.
        length: usize,
        /// The level.
        level: Level,
    },
    /// A transition passes over the last level.
    #[error(
        "a transition of length {length} from level {level} passes over the last of {num_levels} levels"
    )]
    TooLong {
        /// The number of levels that the transition reads.
        length: usize,
        /// The first of them.
        level: Level,
        /// The number of levels of the transducer.
        num_levels: usize,
    },
    /// A transition has no symbols or more than one for each level that it reads.
    #[error("there are {num_symbols} symbols for a transition that reads {num_levels} levels")]
    SymbolCount {
        /// The number of symbols.
        num_symbols: usize,
        /// The number of levels that the transition reads.
        num_levels: usize,
    },
    /// The levels break a rule.
    #[error(transparent)]
    Level(#[from] LevelError),
    /// An alphabet has no symbol for a name.
    #[error(transparent)]
    Alphabet(#[from] AlphabetError),
    /// The transducer would exceed one of the [`Limits`], which only an operation that takes them finds.
    #[error(transparent)]
    TooLarge(#[from] LimitExceeded),
}

impl<K: Key> Transducer<K> {
    /// Adds a transition from `source` to `target`. The first key is read from the tape of `source`, the second one
    /// from the next tape, and so on.
    ///
    /// With several keys, it is a path over new states. The last key is also read from all tapes that are left before
    /// the level of `target`. Alternatives need one call each.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Levels, Nfa, Nft};
    ///
    /// // Reads a and writes b, or copies c.
    /// let mut nft = Nft::new(Nfa::new(), Levels::empty(2))?;
    /// let start = nft.add_state(0)?;
    /// nft.insert_initial(start)?;
    /// nft.insert_final(start)?;
    ///
    /// nft.insert_transition(start, b"ab", start)?;
    /// assert_eq!(nft.num_states(), 2);
    /// nft.insert_transition(start, b"c", start)?;
    /// assert_eq!(nft.automaton().delta[start].targets(b'c'), [start]);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if a state is unknown, if the level of `target` is neither 0 nor above that of `source`, or
    /// if there are no keys or more of them than levels to read.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_transition(
        &mut self,
        source: impl Into<State>,
        keys: impl IntoIterator<Item: Into<K>>,
        target: impl Into<State>,
    ) -> Result<(), InsertError> {
        self.insert_keys(source.into(), to_keys(keys), target.into())
    }

    fn insert_keys(
        &mut self,
        source: State,
        keys: Vec<K>,
        target: State,
    ) -> Result<(), InsertError> {
        self.check_states(&[source, target])?;
        let num_levels = self.num_read(source, target)?;

        if keys.is_empty() || keys.len() > num_levels {
            return Err(InsertError::SymbolCount {
                num_symbols: keys.len(),
                num_levels,
            });
        }

        self.insert_path(source, keys, &[target]);

        Ok(())
    }

    /// Adds a path to `target` that reads `word` from the level of `source` and the levels after it in turns, over new
    /// states.
    ///
    /// The two states have to be on the same level. The last transition of the path passes over the levels that are
    /// left.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if `word` is empty, if a state is unknown, if the states are on different levels, or if they
    /// are not on level 0 and the last transition would not lead to a higher level.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_word(
        &mut self,
        source: impl Into<State>,
        word: impl IntoIterator<Item: Into<K>>,
        target: impl Into<State>,
    ) -> Result<(), InsertError> {
        self.insert_loop(source.into(), to_keys(word), Some(target.into()))?;
        Ok(())
    }

    /// Adds a path like [`insert_word`](Transducer::insert_word), but to a new state on the level of `source`, and
    /// returns this state.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Level, Nft};
    ///
    /// let mut nft = Nft::empty_word(2)?;
    /// let end = nft.add_word(0, b"abc")?;
    ///
    /// // The first tape reads a and c, the second one b and c, which the last transition repeats.
    /// assert_eq!(**nft.levels(), [0, 0, 1, 0].map(Level::new));
    /// assert_eq!(nft.automaton().delta[3].targets(b'c'), [end]);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if `word` is empty, if `source` is unknown, or if it is not on level 0 and the last
    /// transition would not lead to a higher level.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_word(
        &mut self,
        source: impl Into<State>,
        word: impl IntoIterator<Item: Into<K>>,
    ) -> Result<State, InsertError> {
        self.insert_loop(source.into(), to_keys(word), None)
    }

    /// Adds a path to `target` that reads one of `words` from each level, in the order of the levels, over new states.
    ///
    /// The two states have to be on the same level. The path reads [`EPSILON`](Symbol::EPSILON) after the end of a
    /// shorter word and where all words are empty.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Nft, Symbol};
    ///
    /// let mut nft = Nft::empty_word(2)?;
    /// nft.insert_words(0, ["ab".chars(), "c".chars()], 0)?;
    ///
    /// let delta = &nft.automaton().delta;
    /// let symbols = delta.transitions().map(|transition| transition.symbol);
    /// let [a, b, c] = b"abc".map(Symbol::from);
    /// assert!(symbols.eq([a, c, b, Symbol::EPSILON]));
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is not one word for each level, if a state is unknown, or if the states are on
    /// different levels. With a single level, the word may not be empty.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_words(
        &mut self,
        source: impl Into<State>,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<K>>>,
        target: impl Into<State>,
    ) -> Result<(), InsertError> {
        self.insert_words_within(source, words, target, &Limits::NONE)
    }

    /// Does the same as [`insert_words`](Transducer::insert_words), but changes nothing if the transducer would exceed
    /// one of `limits`.
    ///
    /// The path has a state for every level and every symbol of the longest word.
    ///
    /// # Errors
    ///
    /// The errors of `insert_words`, and [`TooLarge`](InsertError::TooLarge) if there would be more states or
    /// transitions than `limits` allow.
    pub fn insert_words_within(
        &mut self,
        source: impl Into<State>,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<K>>>,
        target: impl Into<State>,
        limits: &Limits,
    ) -> Result<(), InsertError> {
        self.insert_loop_of_words(source.into(), &to_words(words), Some(target.into()), limits)?;
        Ok(())
    }

    /// Adds a path like [`insert_words`](Transducer::insert_words), but to a new state on the level of `source`, and
    /// returns this state.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is not one word for each level or if `source` is unknown. With a single level, the
    /// word may not be empty.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_words(
        &mut self,
        source: impl Into<State>,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<K>>>,
    ) -> Result<State, InsertError> {
        self.insert_loop_of_words(source.into(), &to_words(words), None, &Limits::NONE)
    }

    /// Adds a loop from `state` for each of `keys`, which reads the symbol from every level.
    ///
    /// The loop of a state on level 0 is a jump. For another state, it is a path over new states.
    ///
    /// ```
    /// use mata_core::nft::InsertError;
    /// use mata_core::{Nft, State};
    ///
    /// let mut nft = Nft::empty_word(3)?;
    /// nft.insert_identity(0, b"a")?;
    /// assert_eq!(nft.automaton().delta[0].targets(b'a'), [State::from(0)]);
    ///
    /// let inner = nft.add_state(1)?;
    /// nft.insert_identity(inner, b"a")?;
    /// assert_eq!(nft.num_states(), 4);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is no such state.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_identity(
        &mut self,
        state: impl Into<State>,
        keys: impl IntoIterator<Item: Into<K>>,
    ) -> Result<(), InsertError> {
        self.insert_identity_within(state, keys, &Limits::NONE)
    }

    /// Does the same as [`insert_identity`](Transducer::insert_identity), but changes nothing if the transducer would
    /// exceed one of `limits`.
    ///
    /// Every one of `keys` counts, even if there is such a loop already.
    ///
    /// # Errors
    ///
    /// The errors of `insert_identity`, and [`TooLarge`](InsertError::TooLarge) if there would be more states or
    /// transitions than `limits` allow.
    pub fn insert_identity_within(
        &mut self,
        state: impl Into<State>,
        keys: impl IntoIterator<Item: Into<K>>,
        limits: &Limits,
    ) -> Result<(), InsertError> {
        self.insert_identity_as(state.into(), &to_keys(keys), JumpMode::default(), limits)
    }

    /// Does the same as [`insert_identity_within`](Transducer::insert_identity_within), but only in the mode
    /// [`RepeatSymbol`](JumpMode::RepeatSymbol) with jumps.
    ///
    /// # Errors
    ///
    /// The errors of `insert_identity_within`.
    #[doc(hidden)]
    pub fn insert_identity_as(
        &mut self,
        state: State,
        keys: &[K],
        mode: JumpMode,
        limits: &Limits,
    ) -> Result<(), InsertError> {
        self.check_states(&[state])?;

        let num_levels = self.levels.num_levels();

        let length = if self.levels.level(state) == Level::ZERO {
            length_of_path(num_levels, mode)
        } else {
            num_levels
        };

        // The C++ API does not enforce that there is a level.
        self.automaton.check_growth(
            limits,
            keys.len().saturating_mul(length.saturating_sub(1)),
            keys.len().saturating_mul(length),
        )?;

        for &key in keys {
            self.insert_path(state, iter::repeat_n(key, length), &[state]);
        }

        Ok(())
    }

    /// Adds a transition from `source` to a new state that reads `key` from `length` levels. Returns the new state,
    /// or `source` if `length` is 0.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is no such state or if there are not so many levels from its level on.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_transition_of_length(
        &mut self,
        source: impl Into<State>,
        key: impl Into<K>,
        length: usize,
    ) -> Result<State, InsertError> {
        self.add_transition_of_length_as(
            source.into(),
            key.into(),
            length,
            JumpMode::default(),
            &Limits::NONE,
        )
    }

    /// Does the same as [`add_transition_of_length`](Transducer::add_transition_of_length), but changes nothing if the
    /// transducer would exceed one of `limits`.
    ///
    /// Only in the mode [`RepeatSymbol`](JumpMode::RepeatSymbol), it is one transition. Otherwise, it is a path over
    /// new states.
    ///
    /// # Errors
    ///
    /// The errors of `add_transition_of_length`, and [`TooLarge`](InsertError::TooLarge) if there would be more states
    /// or transitions than `limits` allow.
    #[doc(hidden)]
    pub fn add_transition_of_length_as(
        &mut self,
        source: State,
        key: K,
        length: usize,
        mode: JumpMode,
        limits: &Limits,
    ) -> Result<State, InsertError> {
        self.check_states(&[source])?;

        if length == 0 {
            return Ok(source);
        }

        let num_levels = self.levels.num_levels();
        let level = self.levels.level(source);

        if length > num_levels - level.index() {
            return Err(InsertError::TooLong {
                length,
                level,
                num_levels,
            });
        }

        let num_transitions = length_of_path(length, mode);
        self.automaton
            .check_growth(limits, num_transitions, num_transitions)?;

        let target = self.push_state(level.after(length, num_levels));
        self.insert_path(source, iter::repeat_n(key, num_transitions), &[target]);

        Ok(target)
    }

    /// Adds transitions from `source` to all `targets`, which are on one level, that read `key` from each level
    /// before it.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is no target, if a state is unknown, if the targets are on different levels, or if
    /// their level is neither 0 nor above that of `source`.
    pub fn insert_transitions(
        &mut self,
        source: impl Into<State>,
        key: impl Into<K>,
        targets: impl IntoIterator<Item: Into<State>>,
    ) -> Result<(), InsertError> {
        self.insert_transitions_as(
            source.into(),
            key.into(),
            targets,
            JumpMode::default(),
            &Limits::NONE,
        )
    }

    /// Does the same as [`insert_transitions`](Transducer::insert_transitions), but changes nothing if the transducer
    /// would exceed one of `limits`.
    ///
    /// Only in the mode [`RepeatSymbol`](JumpMode::RepeatSymbol), there are no new states. Otherwise, the transitions
    /// share a path over new states up to the last level that they read. Every one of `targets` counts, even if there
    /// is such a transition already.
    ///
    /// # Errors
    ///
    /// The errors of `insert_transitions`, and [`TooLarge`](InsertError::TooLarge) if there would be more states or
    /// transitions than `limits` allow.
    #[doc(hidden)]
    pub fn insert_transitions_as(
        &mut self,
        source: State,
        key: K,
        targets: impl IntoIterator<Item: Into<State>>,
        mode: JumpMode,
        limits: &Limits,
    ) -> Result<(), InsertError> {
        let mut targets = targets.into_iter().map(Into::into).collect::<Vec<State>>();
        targets.sort_unstable();
        targets.dedup();

        self.check_states(&[source])?;
        self.check_states(&targets)?;

        let &target = targets.first().ok_or(InsertError::NoTarget)?;
        let level = self.levels.level(target);
        let is_elsewhere = |&other: &State| self.levels.level(other) != level;

        if targets.iter().any(is_elsewhere) {
            return Err(InsertError::DifferentLevels);
        }

        let length = length_of_path(self.num_read(source, target)?, mode);
        self.automaton
            .check_growth(limits, length - 1, length - 1 + targets.len())?;

        self.insert_path(source, iter::repeat_n(key, length), &targets);

        Ok(())
    }

    /// Adds a transition from `source` to `target` that reads the symbol called `name` from every level before that of
    /// `target`.
    ///
    /// The name is translated by `alphabet` on each of these levels. If it stands for different symbols, the transition
    /// becomes a path over new states.
    ///
    /// ```
    /// use mata_core::{Alphabet, Nft};
    ///
    /// let mut nft = Nft::empty_word(2)?;
    /// let mut alphabets = [Alphabet::from_names(["a"])?, Alphabet::from_names(["b", "a"])?];
    ///
    /// nft.insert_named_transition(0, "a", 0, &mut alphabets[0])?;
    /// assert_eq!(nft.num_states(), 1);
    /// nft.insert_named_transition(0, "a", 0, &mut alphabets[..])?;
    /// assert_eq!(nft.num_states(), 2);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if a state is unknown, if the level of `target` is neither 0 nor above that of `source`, or
    /// if an alphabet has no symbol for the name.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn insert_named_transition(
        &mut self,
        source: impl Into<State>,
        name: impl AsRef<str>,
        target: impl Into<State>,
        alphabet: &mut (impl LevelNameToSymbol + ?Sized),
    ) -> Result<(), InsertError> {
        let source = source.into();
        let target = target.into();
        self.check_states(&[source, target])?;

        let num_read = self.num_read(source, target)?;

        let num_asked = if alphabet.is_same_on_levels() {
            1
        } else {
            num_read
        };

        let level = self.levels.level(source);
        let mut symbols = iter::once(level)
            .chain(level.following())
            .take(num_asked)
            .map(|level| alphabet.symbol_on_level(name.as_ref(), level))
            .collect::<Result<Vec<_>, _>>()?;

        if symbols.iter().all(|&symbol| symbol == symbols[0]) {
            symbols.truncate(1);
        }

        self.insert_path(source, symbols.into_iter().map(K::from), &[target]);

        Ok(())
    }

    /// Adds a path from `source` that reads the word `words[i]` from the level `i` to a state on the same level, a new
    /// one if there is no `target`. Returns the state at the end. Changes nothing if the transducer would exceed one of
    /// `limits`.
    #[doc(hidden)]
    pub fn insert_loop_of_words(
        &mut self,
        source: State,
        words: &[impl AsRef<[K]>],
        target: Option<State>,
        limits: &Limits,
    ) -> Result<State, InsertError> {
        let length = self.length_of_loop(source, words)?;
        let num_new_states = length.saturating_sub(1) + usize::from(target.is_none());
        self.automaton
            .check_growth(limits, num_new_states, length)?;

        let num_levels = self.levels.num_levels();
        let level = self.levels.level(source);

        let symbols = (0..length).map(|index| {
            let word = words[(level.index() + index) % num_levels].as_ref();

            word.get(index / num_levels)
                .copied()
                .unwrap_or_else(|| Symbol::EPSILON.into())
        });

        self.insert_loop(source, symbols, target)
    }

    /// The number of transitions on a path that reads one of `words` from each level and ends on the level of `source`.
    fn length_of_loop(
        &self,
        source: State,
        words: &[impl AsRef<[K]>],
    ) -> Result<usize, InsertError> {
        self.check_states(&[source])?;

        let num_levels = self.levels.num_levels();

        if words.len() != num_levels {
            return Err(InsertError::WordCount {
                num_words: words.len(),
                num_levels,
            });
        }

        let max_len = words.iter().map(|word| word.as_ref().len()).max();

        // Without symbols, a transition from level 1 passes over the other levels.
        let min_len = match (num_levels, self.levels.level(source)) {
            (1, _) => 0,
            (_, Level::ZERO) => 2,
            _ => num_levels,
        };

        Ok(min_len.max(num_levels.saturating_mul(max_len.unwrap_or(0))))
    }

    /// Adds a path from `source` that reads `keys` to a state on the same level, a new one if there is no `target`.
    /// Returns the state at the end.
    ///
    /// # Errors
    ///
    /// Those of [`insert_word`](Transducer::insert_word).
    #[doc(hidden)]
    pub fn insert_loop(
        &mut self,
        source: State,
        keys: impl IntoIterator<Item = K, IntoIter: ExactSizeIterator>,
        target: Option<State>,
    ) -> Result<State, InsertError> {
        let keys = keys.into_iter();
        let length = keys.len();
        if length == 0 {
            return Err(EmptyWord.into());
        }

        self.check_states(&[source])?;
        self.check_states(target.as_slice())?;

        let level = self.levels.level(source);
        if target.is_some_and(|target| self.levels.level(target) != level) {
            return Err(InsertError::DifferentLevels);
        }

        let last_level = self.levels.after_rounds(level, length - 1);
        if !last_level.can_lead_to(level) {
            return Err(InsertError::WordLength { length, level });
        }

        let target = target.unwrap_or_else(|| self.push_state(level));
        self.insert_path(source, keys, &[target]);

        Ok(target)
    }

    /// Adds a loop to every state on level 0 that reads `key` from all levels.
    ///
    /// Only in the mode [`RepeatSymbol`](JumpMode::RepeatSymbol), it is a jump.
    #[doc(hidden)]
    pub fn insert_rounds(&mut self, key: K, mode: JumpMode) {
        for state in self.round_starts().collect::<Vec<_>>() {
            self.insert_identity_as(state, &[key], mode, &Limits::NONE)
                .expect("the state exists");
        }
    }

    /// Adds a path over new states from `source` that reads `keys`, each from the level after the previous one. Its
    /// last transitions lead to all `targets`, which are sorted. There has to be one.
    #[doc(hidden)]
    pub fn insert_path(
        &mut self,
        source: State,
        keys: impl IntoIterator<Item = K, IntoIter: ExactSizeIterator>,
        targets: &[State],
    ) {
        let mut keys = keys.into_iter();
        let Some(first) = keys.next() else {
            return;
        };

        // One target finds its place among many old ones without a look at all of them.
        if let &[target] = targets
            && keys.len() == 0
        {
            self.automaton.delta.insert(source, first, target);
            return;
        }

        let entry = self.start_path(self.levels.level(source), first, keys, targets);
        self.automaton.delta.insert_entry(source, entry);
    }

    /// Adds the new states of a path that starts on `level` and reads `first` and then `next_keys`, each from the level
    /// after the previous one. Its last transitions lead to all `targets`, which are sorted.
    ///
    /// Returns its first transitions, which the caller adds to the state where it starts.
    pub(super) fn start_path(
        &mut self,
        mut level: Level,
        first: K,
        next_keys: impl ExactSizeIterator<Item = K>,
        targets: &[State],
    ) -> Entry<K> {
        let start = self.num_states();
        let end = start + next_keys.len();

        for state in start..end {
            level = self.levels.after(level);
            self.levels.set(State::from_index(state), level);
        }

        let entry_to = |next: usize, key: K| {
            if next < end {
                Entry::with_target(key, State::from_index(next))
            } else {
                Entry::from_sorted(key, targets)
            }
        };

        let posts = (start..end)
            .zip(next_keys)
            .map(|(state, key)| Post::from_entry(entry_to(state + 1, key)));

        self.automaton.delta.allocate(start);
        self.automaton.delta.push_all(posts);

        entry_to(start, first)
    }

    /// The number of levels that a transition from `source` to `target` reads from, if the levels allow it.
    fn num_read(&self, source: State, target: State) -> Result<usize, LevelError> {
        let [source_level, target_level] = [source, target].map(|state| self.levels.level(state));

        if source_level.can_lead_to(target_level) {
            Ok(self.levels.num_passed(source_level, target_level) + 1)
        } else {
            Err(LevelError::Transition {
                source,
                source_level,
                target,
                target_level,
            })
        }
    }

    /// Checks that the transducer has the `states`, on levels in range. None is in range if there are no levels.
    pub(super) fn check_states(&self, states: &[State]) -> Result<(), InsertError> {
        for &state in states {
            if state.index() >= self.num_states() {
                return Err(InsertError::UnknownState { state });
            }

            self.levels.check(state, self.levels.level(state))?;
        }

        Ok(())
    }
}

/// The keys as a list.
pub(super) fn to_keys<K>(keys: impl IntoIterator<Item: Into<K>>) -> Vec<K> {
    keys.into_iter().map(Into::into).collect()
}

/// The words as lists of keys.
pub(super) fn to_words<K>(
    words: impl IntoIterator<Item: IntoIterator<Item: Into<K>>>,
) -> Vec<Vec<K>> {
    words.into_iter().map(to_keys).collect()
}

/// The number of transitions on a path that reads one key from `num_levels` levels.
fn length_of_path(num_levels: usize, mode: JumpMode) -> usize {
    if mode == JumpMode::RepeatSymbol {
        1
    } else {
        num_levels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Levels, Nfa, Nft, Transition};

    #[test]
    fn rounds_from_level_zero() {
        let [start, inner, new] = [0, 1, 2].map(State::from);
        let [a, b] = [0, 1].map(Symbol::new);
        let mut nfa = Nfa::with_states(2);
        nfa.initial.insert(start);
        nfa.finals.insert(start);
        nfa.delta.insert(start, a, inner);
        nfa.delta.insert(inner, a, start);

        let levels = Levels::new(2, [0, 1]);
        let mut nft = Nft::new(nfa, levels).unwrap();
        nft.insert_rounds(b, JumpMode::NoJump);
        assert_eq!(nft.num_states(), 3);

        let transitions = nft.automaton().delta.transitions();
        let expected = [
            (start, a, inner),
            (start, b, new),
            (inner, a, start),
            (new, b, start),
        ];
        assert!(transitions.eq(expected.map(Transition::from)));
    }
}
