//! The levels of the states of a transducer, which say which tape each state reads next.

use std::ops::Deref;
use std::{fmt, iter, slice};

use thiserror::Error;

use crate::{LimitExceeded, Renaming, State};

/// The number of the tape that a state of a transducer reads next, counted from 0.
///
/// Functions that take a level also take its number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Level(u32);

impl Level {
    /// The level where runs start and end.
    pub const ZERO: Level = Level(0);

    /// The largest number of levels that a transducer can have, so that it fits into 32 bits like the number of a
    /// level.
    pub const MAX_LEVELS: usize = u32::MAX as usize;

    /// The level with number `index`.
    #[must_use]
    pub const fn new(index: u32) -> Level {
        Level(index)
    }

    /// The number of this level, for indexing.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Whether a transition may lead from a state on this level to one on `target`, which has to be higher or 0.
    #[inline]
    #[must_use]
    pub fn can_lead_to(self, target: impl Into<Level>) -> bool {
        let target = target.into();
        target > self || target == Level::ZERO
    }

    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn from_index(index: usize) -> Level {
        Level(u32::try_from(index).expect("a transducer has fewer levels"))
    }

    /// The level after a transition from this one that reads from `num_read` of `num_levels` levels.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn after(self, num_read: usize, num_levels: usize) -> Level {
        let next = self.index() + num_read;

        if next == num_levels {
            Level::ZERO
        } else {
            Level::from_index(next)
        }
    }

    /// The level of the same state when the tapes are in the opposite order.
    #[doc(hidden)]
    #[must_use]
    pub fn inverted(self, num_levels: usize) -> Level {
        if self == Level::ZERO {
            Level::ZERO
        } else {
            // The C++ API can have states on levels that are too high.
            Level::from_index(num_levels.saturating_sub(self.index()))
        }
    }

    /// The levels of a transducer with `num_levels` of them.
    #[doc(hidden)]
    pub fn all(num_levels: usize) -> impl Iterator<Item = Level> {
        (0..).map(Level).take(num_levels)
    }

    /// The levels after this one.
    #[doc(hidden)]
    pub fn following(self) -> impl Iterator<Item = Level> {
        (self.0 + 1..).map(Level)
    }
}

impl From<u32> for Level {
    #[inline]
    fn from(index: u32) -> Level {
        Level(index)
    }
}

/// Lets functions that take levels take borrowed ones.
impl From<&Level> for Level {
    #[inline]
    fn from(&level: &Level) -> Level {
        level
    }
}

impl From<Level> for u32 {
    fn from(level: Level) -> u32 {
        level.0
    }
}

/// Prints the number.
impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A level that does not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("there is no level {level} among {num_levels} levels")]
pub struct UnknownLevel {
    /// The level.
    pub level: Level,
    /// The number of levels.
    pub num_levels: usize,
}

/// Why levels do not fit an automaton, see `Transducer` of `mata-core` for the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum LevelError {
    /// There is no level.
    #[error("a transducer needs at least one level")]
    NoLevels,
    /// There are more than [`MAX_LEVELS`](Level::MAX_LEVELS) levels.
    #[error(
        "a transducer can have at most {} levels, not {num_levels}",
        Level::MAX_LEVELS
    )]
    TooMany {
        /// The number of levels.
        num_levels: usize,
    },
    /// A list of levels names one that there is not.
    #[error(transparent)]
    Unknown(#[from] UnknownLevel),
    /// The numbers of states and of their levels differ.
    #[error("the level vector has {num_entries} entries for {num_states} states")]
    Count {
        /// The number of states with a level.
        num_entries: usize,
        /// The number of states.
        num_states: usize,
    },
    /// A state is on a level that the transducer does not have.
    #[error("state {} has level {level} outside [0, {num_levels})", .state.index())]
    OutOfRange {
        /// The state.
        state: State,
        /// Its level.
        level: Level,
        /// The number of levels.
        num_levels: usize,
    },
    /// An initial state is not on level 0.
    #[error("initial state {} has level {level}, expected 0", .state.index())]
    Initial {
        /// The state.
        state: State,
        /// Its level.
        level: Level,
    },
    /// A final state is not on level 0.
    #[error("final state {} has level {level}, expected 0", .state.index())]
    Final {
        /// The state.
        state: State,
        /// Its level.
        level: Level,
    },
    /// A transition leads to a level that is neither higher nor 0.
    #[error(
        "the transition {} -> {} leads from level {source_level} to level {target_level}; a transition out of an \
         inner state must reach a strictly higher level or level 0",
        .source.index(),
        .target.index()
    )]
    Transition {
        /// The state that the transition leaves.
        // A raw name, as `thiserror` takes a field `source` for the cause of the error.
        r#source: State,
        /// The level of that state.
        source_level: Level,
        /// The state that the transition enters.
        target: State,
        /// The level of that state.
        target_level: Level,
    },
    /// A transition leads to a state that the automaton does not have.
    #[error(
        "a transition leads from state {} to state {}, which does not exist",
        .source.index(),
        .target.index()
    )]
    UnknownTarget {
        /// The state that the transition leaves.
        r#source: State,
        /// The missing state.
        target: State,
    },
    /// Runs that read numbers of symbols which stand for different levels lead to one state.
    #[error("state {} is reached on more than one level", .state.index())]
    Ambiguous {
        /// The state.
        state: State,
    },
    /// The transducers of an operation have different numbers of levels.
    #[error("the transducers have {left} and {right} levels")]
    Mismatch {
        /// The number of levels of the first one.
        left: usize,
        /// The number of levels of the second one.
        right: usize,
    },
    /// The result would exceed one of the [`Limits`](crate::Limits), which only an operation that takes them finds.
    #[error(transparent)]
    TooLarge(#[from] LimitExceeded),
}

/// The number of levels of a transducer and the level of every state.
///
/// It dereferences to the slice of the levels of the states 0, 1, 2 and so on.
//
// From the C++ API, the slice can be shorter or longer than the number of states, and the levels in it can be out of
// range. The number of levels is a public member there, so its place is fixed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Levels {
    items: Vec<Level>,
    num_levels: usize,
}

impl Levels {
    /// The levels of no states, out of `num_levels` levels.
    #[must_use]
    pub const fn empty(num_levels: usize) -> Levels {
        Levels {
            items: Vec::new(),
            num_levels,
        }
    }

    /// The given levels of the states 0, 1, 2 and so on, out of `num_levels` levels.
    ///
    /// They are checked when they become a part of a transducer.
    ///
    /// ```
    /// use mata_types::{Level, Levels};
    ///
    /// let levels = Levels::new(2, [0, 1, 0]);
    /// assert_eq!(levels.level(1), Level::new(1));
    /// ```
    #[must_use]
    pub fn new(num_levels: usize, levels: impl IntoIterator<Item: Into<Level>>) -> Levels {
        Levels {
            items: levels.into_iter().map(Into::into).collect(),
            num_levels,
        }
    }

    /// The levels of `num_states` states that are all on level 0.
    #[doc(hidden)]
    #[must_use]
    pub fn all_zero(num_levels: usize, num_states: usize) -> Levels {
        Levels::new(num_levels, iter::repeat_n(Level::ZERO, num_states))
    }

    /// The number of levels, which is the number of tapes.
    #[must_use]
    pub fn num_levels(&self) -> usize {
        self.num_levels
    }

    /// The level of a state, 0 for one that is not listed.
    #[inline]
    #[must_use]
    pub fn level(&self, state: impl Into<State>) -> Level {
        self.items
            .get(state.into().index())
            .copied()
            .unwrap_or_default()
    }

    /// The number of levels that a transition from the level `source` to the level `target` passes over.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn num_passed(&self, source: Level, target: Level) -> usize {
        self.end(target).saturating_sub(source.index() + 1)
    }

    /// Whether a transition from the level `source` to the level `target` reads from one level only.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn are_adjacent(&self, source: Level, target: Level) -> bool {
        self.end(target) == source.index() + 1
    }

    /// The level after `level`, which is 0 after the last one.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn after(&self, level: Level) -> Level {
        if level.index() + 1 < self.num_levels {
            Level(level.0 + 1)
        } else {
            Level::ZERO
        }
    }

    /// The level where a run is that reads `num_read` symbols from `level` on, in as many rounds as it takes.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn after_rounds(&self, level: Level, num_read: usize) -> Level {
        // The sum can need more than 32 bits.
        let num_read = u64::from(level.0) + num_read as u64;
        let level = num_read % self.num_levels as u64;

        Level::new(u32::try_from(level).expect("a transducer has fewer levels"))
    }

    /// The first level that a transition to the level `target` does not read, where level 0 comes after the last one.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn end(&self, target: Level) -> usize {
        if target == Level::ZERO {
            self.num_levels
        } else {
            target.index()
        }
    }

    /// Checks that there are at most [`MAX_LEVELS`](Level::MAX_LEVELS) levels.
    ///
    /// # Errors
    ///
    /// [`TooMany`](LevelError::TooMany) if there are more.
    #[inline]
    pub fn check_limit(&self) -> Result<(), LevelError> {
        if u32::try_from(self.num_levels).is_ok() {
            Ok(())
        } else {
            Err(LevelError::TooMany {
                num_levels: self.num_levels,
            })
        }
    }

    /// Checks that there are not too many levels and that every listed one is below the number of levels.
    ///
    /// # Errors
    ///
    /// [`TooMany`](LevelError::TooMany), or [`OutOfRange`](LevelError::OutOfRange) for the first level that is not
    /// below.
    #[doc(hidden)]
    pub fn check_range(&self) -> Result<(), LevelError> {
        self.check_limit()?;

        let is_out_of_range = |level: &Level| level.index() >= self.num_levels;

        match self.iter().position(is_out_of_range) {
            Some(index) => self.check(State::from_index(index), self[index]),
            None => Ok(()),
        }
    }

    /// Checks that `state` can be on `level`.
    #[doc(hidden)]
    #[inline]
    pub fn check(&self, state: State, level: Level) -> Result<(), LevelError> {
        if level.index() < self.num_levels {
            Ok(())
        } else {
            Err(LevelError::OutOfRange {
                state,
                level,
                num_levels: self.num_levels,
            })
        }
    }

    /// Changes the number of levels.
    #[doc(hidden)]
    pub fn set_num_levels(&mut self, num_levels: usize) {
        self.num_levels = num_levels;
    }

    /// Puts `state` on `level`, and states before it that are not listed on level 0.
    #[doc(hidden)]
    #[inline]
    pub fn set(&mut self, state: State, level: Level) {
        if state.index() == self.items.len() {
            self.items.push(level);
            return;
        }

        self.extend_to(state.index() + 1);
        self.items[state] = level;
    }

    /// Puts the first state that is not listed on `level`.
    #[doc(hidden)]
    #[inline]
    pub fn push(&mut self, level: Level) {
        self.items.push(level);
    }

    /// Lists at least `num_states` states, the new ones on level 0.
    #[doc(hidden)]
    pub fn extend_to(&mut self, num_states: usize) {
        if num_states > self.items.len() {
            self.items.resize(num_states, Level::ZERO);
        }
    }

    /// Lists `num_others` more states with the levels in `others` after the first `num_states` ones. Either list can be
    /// too short or too long.
    #[doc(hidden)]
    pub fn append(&mut self, num_states: usize, others: &Levels, num_others: usize) {
        self.items.resize(num_states, Level::ZERO);
        self.items.extend(others.iter().take(num_others));
        self.extend_to(num_states + num_others);
    }

    /// Renames the states and removes those without a new name.
    #[doc(hidden)]
    pub fn rename(&mut self, renaming: &Renaming) {
        if renaming.is_identity() {
            self.items.truncate(renaming.num_old_states());
            return;
        }

        let len = self.items.len();
        let mut num_kept = 0;

        for (old, new) in renaming.iter().take_while(|(old, _)| old.index() < len) {
            self.items[new] = self.items[old];
            num_kept = new.index() + 1;
        }

        self.items.truncate(num_kept);
    }
}

/// The levels of the states 0, 1, 2 and so on.
impl<'a> IntoIterator for &'a Levels {
    type Item = &'a Level;
    type IntoIter = slice::Iter<'a, Level>;

    fn into_iter(self) -> slice::Iter<'a, Level> {
        self.iter()
    }
}

/// Dereferences to the levels of the states 0, 1, 2 and so on.
impl Deref for Levels {
    type Target = [Level];

    #[inline]
    fn deref(&self) -> &[Level] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(num_levels: usize, levels: &[u32]) -> Levels {
        Levels::new(num_levels, levels.iter().copied())
    }

    #[test]
    fn unlisted_states() {
        let mut list = levels(3, &[0, 2]);
        assert_eq!(list.level(1), Level::new(2));
        assert_eq!(list.level(2), Level::ZERO);
        assert_eq!(list.level(100), Level::ZERO);

        list.set(State::from(4), Level::new(1));
        assert_eq!(list, levels(3, &[0, 2, 0, 0, 1]));
        list.set(State::from(1), Level::ZERO);
        assert_eq!(list, levels(3, &[0, 0, 0, 0, 1]));
    }

    #[test]
    fn appending_too_few_or_too_many_levels() {
        let append = |num_states: usize, num_others: usize| {
            let mut list = levels(4, &[1, 2]);
            list.append(num_states, &levels(4, &[3, 1]), num_others);

            list
        };

        assert_eq!(append(2, 2), levels(4, &[1, 2, 3, 1]));
        assert_eq!(append(1, 1), levels(4, &[1, 3]));
        assert_eq!(append(3, 4), levels(4, &[1, 2, 0, 3, 1, 0, 0]));
    }

    #[test]
    fn renaming_of_too_few_or_too_many_levels() {
        let rename = |list: &[u32], keep: &[bool]| {
            let mut list = levels(4, list);
            list.rename(&Renaming::keeping(keep));

            list
        };

        assert_eq!(rename(&[1, 2, 3], &[true, false, true]), levels(4, &[1, 3]));
        assert_eq!(rename(&[1], &[false, true, true]), Levels::empty(4));
        assert_eq!(rename(&[1], &[true, true]), levels(4, &[1]));
        assert_eq!(rename(&[1, 2, 3], &[true, true]), levels(4, &[1, 2]));
        assert_eq!(rename(&[1, 2, 3], &[true, false]), levels(4, &[1]));
    }

    #[test]
    fn levels_after_rounds() {
        let list = levels(3, &[]);

        for (level, num_read, expected) in [(0, 0, 0), (1, 1, 2), (1, 2, 0), (2, 5, 1), (0, 6, 0)] {
            assert_eq!(
                list.after_rounds(Level::new(level), num_read),
                Level::new(expected)
            );
        }

        let highest = u32::try_from(Level::MAX_LEVELS - 1).unwrap();
        let list = levels(Level::MAX_LEVELS, &[]);
        assert_eq!(
            list.after_rounds(Level::new(highest), 0),
            Level::new(highest)
        );
        assert_eq!(list.after_rounds(Level::new(highest), 1), Level::ZERO);

        assert_eq!(
            list.after_rounds(Level::new(highest), Level::MAX_LEVELS - 1),
            Level::new(highest - 1)
        );
    }

    #[test]
    fn passed_levels() {
        let list = levels(3, &[]);
        let [zero, one, two] = [0, 1, 2].map(Level::new);

        for (source, target, num_passed) in [
            (zero, zero, 2),
            (zero, one, 0),
            (zero, two, 1),
            (one, two, 0),
            (one, zero, 1),
            (two, zero, 0),
        ] {
            assert!(source.can_lead_to(target));
            assert_eq!(list.num_passed(source, target), num_passed);
            assert_eq!(list.are_adjacent(source, target), num_passed == 0);
        }

        for (source, target) in [(one, one), (two, one), (two, two)] {
            assert!(!source.can_lead_to(target));
            assert!(!list.are_adjacent(source, target));
        }
    }
}
