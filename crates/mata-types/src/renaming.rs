//! New numbers for the states of an automaton.

use std::iter::{Enumerate, FusedIterator};
use std::slice;

use crate::State;
use crate::collections::slices::SliceTable;
use crate::ids::OptionalState;

/// The old and the new numbers of the states of a [`Renaming`], by ascending old number.
#[derive(Clone, Debug)]
#[must_use = "an iterator does nothing until it is used"]
pub struct RenamingIter<'a> {
    new_states: Enumerate<slice::Iter<'a, OptionalState>>,
}

impl Iterator for RenamingIter<'_> {
    type Item = (State, State);

    #[inline]
    fn next(&mut self) -> Option<(State, State)> {
        self.new_states
            .find_map(|(old, new)| Some((State::from_index(old), new.get()?)))
    }
}

impl FusedIterator for RenamingIter<'_> {}

/// What became of each state when states were removed or merged.
///
/// The new states are numbered from 0 on in the order of the smallest old states that they stand for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    /// The new state of every old one that stays.
    new_states: Vec<OptionalState>,
    num_new: usize,
}

impl Renaming {
    /// The renaming that keeps the states whose item in `keep` is true.
    #[doc(hidden)]
    #[must_use]
    pub fn keeping(keep: &[bool]) -> Renaming {
        let mut num_new = 0;
        let new_states = keep
            .iter()
            .map(|&is_kept| {
                let new = is_kept.then(|| State::from_index(num_new));
                num_new += usize::from(is_kept);

                new.into()
            })
            .collect();

        Renaming {
            new_states,
            num_new,
        }
    }

    /// The renaming that merges the states with equal labels, which are below `num_labels`, and removes those without
    /// one.
    ///
    /// ```
    /// use mata_types::{Renaming, State};
    ///
    /// let renaming = Renaming::merging(3, [Some(2), None, Some(0), Some(2)]);
    /// let new_states = [0, 1, 2, 3].map(|state| renaming.get(state));
    /// assert_eq!(new_states, [Some(State::from(0)), None, Some(State::from(1)), Some(State::from(0))]);
    /// ```
    ///
    /// # Panics
    ///
    /// If a label is not below `num_labels`.
    #[doc(hidden)]
    #[must_use]
    pub fn merging(
        num_labels: usize,
        labels: impl IntoIterator<Item: Into<Option<usize>>>,
    ) -> Renaming {
        let mut state_of_label = vec![OptionalState::NONE; num_labels];
        let mut num_new = 0;

        let new_states = labels
            .into_iter()
            .map(|label| {
                let Some(label) = label.into() else {
                    return OptionalState::NONE;
                };

                let state = &mut state_of_label[label];
                if state.is_none() {
                    *state = State::from_index(num_new).into();
                    num_new += 1;
                }

                *state
            })
            .collect();

        Renaming {
            new_states,
            num_new,
        }
    }

    /// The renaming that merges only those of the merged states for which `signature_of` gives the same states.
    ///
    /// ```
    /// use mata_types::{Renaming, State};
    ///
    /// // The last state has another signature than the other two of its class.
    /// let renaming = Renaming::merging(1, [Some(0), None, Some(0), Some(0)]);
    /// let refined = renaming.refined(|state| (state == State::from(3)).then_some(state));
    /// assert!(refined.new_states().eq([Some(State::from(0)), None, Some(State::from(0)), Some(State::from(1))]));
    /// ```
    #[doc(hidden)]
    #[must_use]
    pub fn refined<I: IntoIterator<Item = State>>(
        &self,
        signature_of: impl Fn(State) -> I,
    ) -> Renaming {
        let mut signatures = SliceTable::new();
        let mut signature = Vec::new();

        let new_states = self
            .new_states()
            .enumerate()
            .map(|(state, class)| {
                signature.clear();
                signature.push(class?);
                signature.extend(signature_of(State::from_index(state)));

                let (number, _) = signatures.find_or_insert(&signature);

                Some(State::from_index(number))
            })
            .map(OptionalState::from)
            .collect();

        Renaming {
            new_states,
            num_new: signatures.num_slices(),
        }
    }

    /// The renaming that does the same as this one and `next` after it, or `None` if `next` is for another number of
    /// states than this one leaves.
    #[must_use]
    pub fn then(&self, next: &Renaming) -> Option<Renaming> {
        if next.num_old_states() != self.num_new {
            return None;
        }

        let new_states = self
            .new_states
            .iter()
            .map(|state| state.get().and_then(|state| next.get(state)).into())
            .collect();

        Some(Renaming {
            new_states,
            num_new: next.num_new,
        })
    }

    /// The new number of `state`, or `None` if it was removed or did not exist.
    #[inline]
    #[must_use]
    pub fn get(&self, state: impl Into<State>) -> Option<State> {
        self.new_states.get(state.into().index())?.get()
    }

    /// The class of a target of a state that is in a class itself.
    ///
    /// # Panics
    ///
    /// If the target is in no class.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn class_of(&self, target: State) -> State {
        self.get(target)
            .expect("a target of a state in a class is in one, too")
    }

    /// The new number of every old state, or `None` for a removed one.
    #[inline]
    pub fn new_states(&self) -> impl ExactSizeIterator<Item = Option<State>> + Clone + '_ {
        self.new_states.iter().map(|state| state.get())
    }

    /// The smallest old state of each new one.
    #[inline]
    pub fn representatives(&self) -> impl Iterator<Item = State> + '_ {
        let mut num_found = 0;

        self.iter()
            .filter(move |(_, new)| {
                let is_first = new.index() == num_found;
                num_found += usize::from(is_first);

                is_first
            })
            .map(|(old, _)| old)
    }

    /// The number of states before.
    #[must_use]
    pub fn num_old_states(&self) -> usize {
        self.new_states.len()
    }

    /// The number of states after.
    #[must_use]
    pub fn num_new_states(&self) -> usize {
        self.num_new
    }

    /// Whether every state stayed and kept its number.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.num_new == self.new_states.len()
    }

    /// The old and the new number of every state that was not removed.
    #[inline]
    pub fn iter(&self) -> RenamingIter<'_> {
        RenamingIter {
            new_states: self.new_states.iter().enumerate(),
        }
    }
}

impl<'a> IntoIterator for &'a Renaming {
    type Item = (State, State);
    type IntoIter = RenamingIter<'a>;

    #[inline]
    fn into_iter(self) -> RenamingIter<'a> {
        self.iter()
    }
}
