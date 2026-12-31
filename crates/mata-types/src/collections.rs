//! Containers, which know states only as numbers. The sets are here, and the larger ones have a module each.

pub mod bits;
pub mod pair_table;
pub mod partition;
pub mod slices;

use std::hash::Hash;
use std::iter::FusedIterator;
use std::ops::Deref;
use std::{fmt, slice};

use fixedbitset::{Block, FixedBitSet, Ones};
use rustc_hash::FxHashSet;

use crate::State;

/// A set of states that answers, adds and removes in constant time.
///
/// The initial and the final states of an automaton are such sets. A state that was removed still counts for the number
/// of states of the automaton, as the set takes memory for all states up to the largest one that was ever in it.
///
/// ```
/// use mata_types::SparseSet;
///
/// let mut finals = SparseSet::from([0, 2]);
/// assert!(finals.insert(1));
/// assert!(finals.remove(2));
/// assert_eq!(finals, [0, 1].into());
/// ```
//
// `dense` has the members in no particular order, and `positions` says where each one is. The positions of other states
// are arbitrary. All states with a position are the domain. The C++ API reads both lists.
#[derive(Clone, Default)]
#[repr(C)]
pub struct SparseSet {
    dense: Vec<State>,
    positions: Vec<State>,
}

impl SparseSet {
    /// The empty set.
    #[must_use]
    pub const fn new() -> SparseSet {
        SparseSet {
            dense: Vec::new(),
            positions: Vec::new(),
        }
    }

    /// The number of states up to the largest one that the domain covers.
    #[doc(hidden)]
    #[must_use]
    pub fn domain_size(&self) -> usize {
        self.positions.len()
    }

    /// Whether `state` is in the set.
    #[inline]
    #[must_use]
    pub fn contains(&self, state: impl Into<State>) -> bool {
        self.position(state.into()).is_some()
    }

    /// The index of `state` in the slice of the members.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn position(&self, state: State) -> Option<usize> {
        self.positions
            .get(state.index())
            .map(|position| position.index())
            .filter(|&position| self.dense.get(position) == Some(&state))
    }

    /// Adds a state and says whether it is new.
    #[inline]
    pub fn insert(&mut self, state: impl Into<State>) -> bool {
        let state = state.into();
        let is_new = !self.contains(state);

        if is_new {
            self.push(state);
        }

        is_new
    }

    /// Adds a state that is not in the set.
    fn push(&mut self, state: State) {
        self.extend_domain(state.index() + 1);
        self.positions[state] = State::from_index(self.dense.len());
        self.dense.push(state);
    }

    /// Removes a state and says whether it was there. The last member takes its place in the slice.
    #[inline]
    pub fn remove(&mut self, state: impl Into<State>) -> bool {
        let state = state.into();
        let is_member = self.contains(state);

        if is_member {
            let position = self.positions[state];
            self.dense.swap_remove(position.index());

            if let Some(&moved) = self.dense.get(position.index()) {
                self.positions[moved] = position;
            }
        }

        is_member
    }

    /// Removes all members. They still count for the number of states of an automaton.
    #[inline]
    pub fn clear(&mut self) {
        self.dense.clear();
    }

    /// Makes the domain cover at least `size` states.
    #[doc(hidden)]
    #[inline]
    pub fn extend_domain(&mut self, size: usize) {
        if size > self.domain_size() {
            self.grow(size);
        }
    }

    #[inline(never)]
    fn grow(&mut self, size: usize) {
        State::assert_states(size);
        self.positions.resize(size, State::default());
    }

    /// Shrinks the domain to the largest member.
    #[doc(hidden)]
    pub fn shrink_domain(&mut self) {
        self.positions.truncate(self.min_domain_size());
    }

    /// The number of states up to the largest member.
    fn min_domain_size(&self) -> usize {
        self.iter().max().map_or(0, |state| state.index() + 1)
    }

    /// Keeps the members that `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(State) -> bool) {
        let mut index = 0;

        while let Some(&state) = self.dense.get(index) {
            if keep(state) {
                index += 1;
            } else {
                self.remove(state);
            }
        }
    }

    /// Replaces every member by `rename` of it and drops those without one. The domain ends with the largest new state.
    /// Different members need different new states.
    #[doc(hidden)]
    pub fn filter_map(&mut self, rename: impl Fn(State) -> Option<State>) {
        let mut index = 0;

        while let Some(state) = self.dense.get_mut(index) {
            if let Some(new) = rename(*state) {
                *state = new;
                index += 1;
            } else {
                self.dense.swap_remove(index);
            }
        }

        self.positions
            .resize(self.min_domain_size(), State::default());

        for (position, state) in self.dense.iter().enumerate() {
            self.positions[*state] = State::from_index(position);
        }
    }

    /// The members in increasing order.
    #[must_use]
    pub fn to_sorted(&self) -> Vec<State> {
        let mut states = self.to_vec();
        states.sort_unstable();

        states
    }
}

/// Dereferences to the members, in no particular order.
impl Deref for SparseSet {
    type Target = [State];

    #[inline]
    fn deref(&self) -> &[State] {
        &self.dense
    }
}

/// Sets are equal if they have the same members, whatever their domains are.
impl PartialEq for SparseSet {
    fn eq(&self, other: &SparseSet) -> bool {
        self.len() == other.len() && self.iter().all(|&state| other.contains(state))
    }
}

impl Eq for SparseSet {}

impl fmt::Debug for SparseSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<S: Into<State>> Extend<S> for SparseSet {
    fn extend<I: IntoIterator<Item = S>>(&mut self, states: I) {
        for state in states {
            self.insert(state);
        }
    }
}

impl<S: Into<State>> FromIterator<S> for SparseSet {
    fn from_iter<I: IntoIterator<Item = S>>(states: I) -> SparseSet {
        let mut set = SparseSet::new();
        set.extend(states);

        set
    }
}

/// For sets written by hand, such as `[0, 2]`.
impl<S: Into<State>, const N: usize> From<[S; N]> for SparseSet {
    fn from(states: [S; N]) -> SparseSet {
        states.into_iter().collect()
    }
}

impl<'a> IntoIterator for &'a SparseSet {
    type Item = &'a State;
    type IntoIter = slice::Iter<'a, State>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.dense.iter()
    }
}

/// The states of a [`StateSet`], ascending.
#[derive(Clone)]
#[must_use = "an iterator does nothing until it is used"]
pub struct StateSetIter<'a> {
    ones: Ones<'a>,
}

impl fmt::Debug for StateSetIter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl Iterator for StateSetIter<'_> {
    type Item = State;

    #[inline]
    fn next(&mut self) -> Option<State> {
        self.ones.next().map(State::from_index)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.ones.size_hint()
    }
}

impl DoubleEndedIterator for StateSetIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<State> {
        self.ones.next_back().map(State::from_index)
    }
}

impl FusedIterator for StateSetIter<'_> {}

/// A set of states that an algorithm found, such as the useful ones of an automaton.
///
/// It takes a bit for each state up to its largest one, and [`contains`](StateSet::contains) looks at only one of them.
/// States can be added by [`extend`](Extend::extend), but not removed. A [`BTreeSet`](std::collections::BTreeSet) or the
/// initial states of an automaton can collect its states.
///
/// ```
/// use mata_types::StateSet;
///
/// let set = StateSet::from([0, 2]);
/// assert_eq!(set.len(), 2);
/// assert!(set.contains(2));
/// assert!(!set.contains(1));
/// ```
//
// The last bit is that of the largest state, so equal sets have equal lists of bits.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct StateSet {
    bits: FixedBitSet,
}

impl StateSet {
    /// The states whose item in `marks` is true.
    #[doc(hidden)]
    #[must_use]
    pub fn marked(marks: &[bool]) -> StateSet {
        let size = marks
            .iter()
            .rposition(|&is_marked| is_marked)
            .map_or(0, |last| last + 1);

        let blocks = marks[..size].chunks(Block::BITS as usize).map(|marks| {
            let bits = marks.iter().rev();
            bits.fold(0, |block, &is_marked| block << 1 | Block::from(is_marked))
        });

        StateSet {
            bits: FixedBitSet::with_capacity_and_blocks(size, blocks),
        }
    }

    /// Whether `state` is in the set.
    #[inline]
    #[must_use]
    pub fn contains(&self, state: impl Into<State>) -> bool {
        self.bits.contains(state.into().index())
    }

    /// The number of states, which are counted.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bits.count_ones(..)
    }

    /// Whether no state is in the set.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bits.is_empty()
    }

    /// The states, ascending.
    #[inline]
    pub fn iter(&self) -> StateSetIter<'_> {
        StateSetIter {
            ones: self.bits.ones(),
        }
    }
}

impl fmt::Debug for StateSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self).finish()
    }
}

impl<S: Into<State>> Extend<S> for StateSet {
    fn extend<I: IntoIterator<Item = S>>(&mut self, states: I) {
        self.bits
            .extend(states.into_iter().map(|state| state.into().index()));
    }
}

impl<S: Into<State>> FromIterator<S> for StateSet {
    fn from_iter<I: IntoIterator<Item = S>>(states: I) -> StateSet {
        let mut set = StateSet::default();
        set.extend(states);

        set
    }
}

/// For sets written by hand, such as `[0, 2]`.
impl<S: Into<State>, const N: usize> From<[S; N]> for StateSet {
    fn from(states: [S; N]) -> StateSet {
        states.into_iter().collect()
    }
}

impl<'a> IntoIterator for &'a StateSet {
    type Item = State;
    type IntoIter = StateSetIter<'a>;

    #[inline]
    fn into_iter(self) -> StateSetIter<'a> {
        self.iter()
    }
}

/// So many visits are not remembered.
const NUM_FREE_VISITS: usize = 64;

/// The places that a search has visited. It remembers them only after the first few visits, so that short searches do
/// not pay for it.
#[derive(Clone, Debug)]
pub struct Visited<T> {
    num_visits: usize,
    places: FxHashSet<T>,
}

impl<T: Eq + Hash> Visited<T> {
    #[must_use]
    pub fn new() -> Visited<T> {
        Visited {
            num_visits: 0,
            places: FxHashSet::default(),
        }
    }

    /// Visits a place and returns whether it is new, as far as this is known. It is always new to the first visits.
    #[inline]
    pub fn insert(&mut self, place: T) -> bool {
        self.num_visits += 1;
        self.num_visits <= NUM_FREE_VISITS || self.places.insert(place)
    }
}

impl<T: Eq + Hash> Default for Visited<T> {
    fn default() -> Visited<T> {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn sparse_sets() {
        for seed in 0..100 {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
            let mut set = SparseSet::new();
            let mut expected = BTreeSet::new();

            for _ in 0..200 {
                let state = State::from(rng.random_range(0..40));

                match rng.random_range(0..20) {
                    0..=9 => assert_eq!(set.insert(state), expected.insert(state)),
                    10..=15 => assert_eq!(set.remove(state), expected.remove(&state)),
                    16 => {
                        let keep = |state: State| !state.index().is_multiple_of(3);
                        set.retain(keep);
                        expected.retain(|&state| keep(state));
                    }
                    17 => {
                        set.shrink_domain();
                        let size = expected.last().map_or(0, |state| state.index() + 1);
                        assert_eq!(set.domain_size(), size);
                    }
                    18 => {
                        let rename = |state: State| {
                            let is_kept = !state.index().is_multiple_of(7);
                            is_kept.then(|| State::from_index(50 - state.index()))
                        };

                        set.filter_map(rename);
                        expected = expected.into_iter().filter_map(rename).collect();
                        let size = expected.last().map_or(0, |state| state.index() + 1);
                        assert_eq!(set.domain_size(), size);
                    }
                    _ => {
                        set.clear();
                        expected.clear();
                    }
                }

                assert!(set.to_sorted().iter().eq(&expected));
                assert_eq!(set.contains(state), expected.contains(&state));
                assert_eq!(set, expected.iter().rev().copied().collect());
            }
        }
    }

    #[test]
    fn order_after_removal() {
        let mut set = SparseSet::from([5, 1, 3, 2].map(State::from));
        assert!(set.remove(1));
        assert_eq!(*set, [5, 2, 3].map(State::from));
        assert_eq!(set.domain_size(), 6);
    }

    #[test]
    fn state_sets() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);

        // The sizes are around the borders of words.
        for size in [0, 1, 5, 63, 64, 65, 127, 128, 129, 200] {
            for one_in in [1, 2, 10, 1000] {
                let marks: Vec<bool> = (0..size).map(|_| rng.random_ratio(1, one_in)).collect();
                let expected: BTreeSet<State> =
                    State::first(size).filter(|&state| marks[state]).collect();
                let set = StateSet::marked(&marks);

                assert!(set.iter().eq(expected.iter().copied()));
                assert!(set.iter().rev().eq(expected.iter().rev().copied()));
                assert_eq!(set.len(), expected.len());
                assert_eq!(set.is_empty(), expected.is_empty());
                assert_eq!(format!("{set:?}"), format!("{expected:?}"));

                for state in State::first(size + 70) {
                    assert_eq!(set.contains(state), expected.contains(&state));
                }

                assert_eq!(set, expected.iter().copied().collect());
                assert_eq!(set, expected.iter().rev().copied().collect());

                let mut extended = StateSet::marked(&marks[..size / 2]);
                extended.extend(&expected);
                assert_eq!(extended, set);
            }
        }
    }

    #[test]
    fn different_state_sets() {
        let sets = [vec![], vec![0], vec![1], vec![0, 64], vec![0, 200]]
            .map(|states| states.into_iter().map(State::from).collect::<StateSet>());

        for (index, set) in sets.iter().enumerate() {
            assert_eq!(sets.iter().position(|other| other == set), Some(index));
        }
    }
}
