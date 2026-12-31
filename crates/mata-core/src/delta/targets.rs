//! The targets of an entry.

use std::ops::{Deref, Range};
use std::{fmt, slice};

use thin_vec::ThinVec;

use crate::{State, Symbol};

/// As many states lie in the object itself as fit into the place of an address.
const MAX_INLINE: usize = size_of::<usize>() / size_of::<State>();

#[derive(Clone)]
#[repr(u8)]
enum Storage {
    Inline {
        len: u8,
        first_symbol: Symbol,
        states: [State; MAX_INLINE],
    },
    /// It stays when the targets get few again.
    Block {
        first_symbol: Symbol,
        states: ThinVec<State>,
    },
}

/// The states that the transitions of an [`Entry`](crate::delta::Entry) lead to.
///
/// They are sorted and each is there once. As many as fit into the place of an address lie in the object itself, more
/// of them in a block.
//
// The first symbol of the key of the entry lies in the bytes that are free here, so that an entry is as small as two
// pointers. The C++ API reads the states that lie in the object itself.
#[derive(Clone)]
#[repr(transparent)]
pub struct Targets(Storage);

impl Targets {
    /// No targets.
    pub(super) fn new(first_symbol: Symbol) -> Targets {
        Targets(Storage::Inline {
            len: 0,
            first_symbol,
            states: [State::default(); MAX_INLINE],
        })
    }

    /// No targets, but room for some.
    pub(super) fn with_capacity(first_symbol: Symbol, targets: usize) -> Targets {
        if targets <= MAX_INLINE {
            Targets::new(first_symbol)
        } else {
            Targets(Storage::Block {
                first_symbol,
                states: ThinVec::with_capacity(targets),
            })
        }
    }

    /// One target.
    pub(super) fn with_target(first_symbol: Symbol, target: State) -> Targets {
        let mut states = [State::default(); MAX_INLINE];
        // There is always room for one state in the object itself.
        states[0] = target;

        Targets(Storage::Inline {
            len: 1,
            first_symbol,
            states,
        })
    }

    #[inline]
    pub(super) const fn first_symbol(&self) -> Symbol {
        match self.0 {
            Storage::Inline { first_symbol, .. } | Storage::Block { first_symbol, .. } => {
                first_symbol
            }
        }
    }

    #[inline]
    pub(super) fn set_first_symbol(&mut self, symbol: Symbol) {
        match &mut self.0 {
            Storage::Inline { first_symbol, .. } | Storage::Block { first_symbol, .. } => {
                *first_symbol = symbol;
            }
        }
    }

    #[inline]
    fn states_mut(&mut self) -> &mut [State] {
        match &mut self.0 {
            Storage::Inline { len, states, .. } => &mut states[..*len as usize],
            Storage::Block { states, .. } => states,
        }
    }

    /// The target of most entries, which is the only one and lies in the object itself.
    #[inline]
    pub(super) fn single(&self) -> Option<State> {
        match &self.0 {
            Storage::Inline { len: 1, states, .. } => states.first().copied(),
            _ => None,
        }
    }

    /// Adds a target and says whether it is new.
    #[inline]
    pub fn insert(&mut self, target: impl Into<State>) -> bool {
        self.insert_full(target.into()).1
    }

    /// Adds a target and returns its index and whether it is new.
    #[doc(hidden)]
    pub fn insert_full(&mut self, target: State) -> (usize, bool) {
        let len = self.len();

        if self.last().is_none_or(|&last| last < target) {
            self.push(target);
            return (len, true);
        }

        match self.binary_search(&target) {
            Ok(index) => (index, false),
            Err(index) => {
                self.push(target);
                let targets = self.states_mut();
                targets.copy_within(index..len, index + 1);
                targets[index] = target;

                (index, true)
            }
        }
    }

    /// Adds targets, which are sorted and each there once, and returns how many of them are new.
    pub(super) fn extend_sorted(&mut self, targets: &[State]) -> usize {
        debug_assert!(targets.is_sorted_by(|a, b| a < b));

        if self.last() < targets.first() {
            self.append(targets);
            return targets.len();
        }

        let added = count_missing(self, targets);

        if added > 0 {
            let old = self.len();
            self.append(&targets[..added]);
            merge_back(self.states_mut(), old, targets);
        }

        added
    }

    /// Removes a target and says whether it was there.
    pub fn remove(&mut self, target: impl Into<State>) -> bool {
        let Ok(index) = self.binary_search(&target.into()) else {
            return false;
        };

        let targets = self.states_mut();
        targets.copy_within(index + 1.., index);
        let len = targets.len() - 1;
        self.truncate(len);

        true
    }

    /// Puts `targets` in the place of those at `range`.
    ///
    /// The caller keeps the targets sorted and each of them there once.
    ///
    /// # Panics
    ///
    /// If the range goes beyond the targets.
    #[doc(hidden)]
    pub fn splice(&mut self, range: Range<usize>, targets: &[State]) {
        let old = self.len();
        let new = old - range.len() + targets.len();

        // Any states make the room.
        self.append(&targets[..new.saturating_sub(old)]);
        let states = self.states_mut();
        states.copy_within(range.end..old, range.start + targets.len());
        states[range.start..range.start + targets.len()].copy_from_slice(targets);
        self.truncate(new);
    }

    /// The number of targets for which there is room.
    #[doc(hidden)]
    #[must_use]
    pub fn capacity(&self) -> usize {
        match &self.0 {
            Storage::Inline { states, .. } => states.len(),
            Storage::Block { states, .. } => states.capacity(),
        }
    }

    /// Makes room for `additional` more targets.
    #[doc(hidden)]
    pub fn reserve(&mut self, additional: usize) {
        let len = self.len();

        if len + additional <= self.capacity() {
            return;
        }

        if let Storage::Block { states, .. } = &mut self.0 {
            states.reserve_exact(additional);
        } else {
            let mut targets = Targets::with_capacity(self.first_symbol(), len + additional);
            targets.append(self);
            *self = targets;
        }
    }

    /// Replaces every target by the result of `rename` and drops those without one.
    ///
    /// The new states have to be in the same order as the old ones.
    pub(super) fn filter_map(&mut self, rename: impl Fn(State) -> Option<State>) {
        let targets = self.states_mut();
        let mut kept = 0;

        for index in 0..targets.len() {
            if let Some(target) = rename(targets[index]) {
                targets[kept] = target;
                kept += 1;
            }
        }

        self.truncate(kept);
        debug_assert!(self.is_sorted_by(|a, b| a < b));
    }

    /// Adds `offset` to the numbers of the targets.
    pub(super) fn shift(&mut self, offset: usize) {
        for target in self.states_mut() {
            *target = State::from_index(offset + target.index());
        }
    }

    /// Appends a target. The caller keeps the order.
    #[inline]
    pub(super) fn push(&mut self, target: State) {
        match &mut self.0 {
            Storage::Block { states, .. } => states.push(target),
            Storage::Inline { len, states, .. } if (*len as usize) < MAX_INLINE => {
                states[*len as usize] = target;
                *len += 1;
            }
            Storage::Inline { .. } => self.append(&[target]),
        }
    }

    /// Appends targets. The caller keeps the order.
    #[inline]
    fn append(&mut self, targets: &[State]) {
        match &mut self.0 {
            Storage::Inline {
                len,
                first_symbol,
                states,
            } => {
                let old = *len as usize;

                if let Some(free) = states.get_mut(old..old + targets.len()) {
                    free.copy_from_slice(targets);
                    *len = few(old + targets.len());
                } else {
                    let mut block = ThinVec::with_capacity(old + targets.len().max(old));
                    block.extend_from_slice(&states[..old]);
                    block.extend_from_slice(targets);

                    self.0 = Storage::Block {
                        first_symbol: *first_symbol,
                        states: block,
                    };
                }
            }
            Storage::Block { states, .. } => states.extend_from_slice(targets),
        }
    }

    /// Keeps the first `kept` targets.
    #[inline]
    fn truncate(&mut self, kept: usize) {
        match &mut self.0 {
            Storage::Inline { len, .. } => {
                *len = few(kept);
            }
            Storage::Block { states, .. } => states.truncate(kept),
        }
    }
}

impl Default for Targets {
    fn default() -> Targets {
        Targets::new(Symbol::new(0))
    }
}

/// Dereferences to the states.
impl Deref for Targets {
    type Target = [State];

    #[inline]
    fn deref(&self) -> &[State] {
        match &self.0 {
            Storage::Inline { len, states, .. } => &states[..*len as usize],
            Storage::Block { states, .. } => states,
        }
    }
}

impl<'a> IntoIterator for &'a Targets {
    type Item = &'a State;
    type IntoIter = slice::Iter<'a, State>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl fmt::Debug for Targets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// The number of targets that lie in the object itself.
fn few(len: usize) -> u8 {
    u8::try_from(len).expect("there are only a few bytes for states")
}

/// The number of states in `new` that are not in `old`, both sorted.
fn count_missing(old: &[State], new: &[State]) -> usize {
    let mut rest = old;

    new.iter()
        .filter(|&&state| {
            rest = &rest[rest.partition_point(|&other| other < state)..];
            rest.first() != Some(&state)
        })
        .count()
}

/// Merges `new` into the first `old` states of `states`, which is as long as the union.
fn merge_back(states: &mut [State], old: usize, new: &[State]) {
    let mut read = old;
    let mut write = states.len();

    for &state in new.iter().rev() {
        while read > 0 && states[read - 1] > state {
            read -= 1;
            write -= 1;
            states[write] = states[read];
        }

        if read > 0 && states[read - 1] == state {
            read -= 1;
        }

        write -= 1;
        states[write] = state;
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    fn states(range: impl IntoIterator<Item = u16>) -> Vec<State> {
        range.into_iter().map(State::from).collect()
    }

    fn of(states: &[State]) -> Targets {
        let mut targets = Targets::new(Symbol::new(1));
        targets.append(states);

        targets
    }

    #[test]
    fn splice() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);

        for _ in 0..2000 {
            let old = states(0..rng.random_range(0..7));
            let new = states(10..10 + rng.random_range(0..5));
            let end = rng.random_range(0..=old.len());
            let range = rng.random_range(0..=end)..end;

            let mut targets = of(&old);
            targets.splice(range.clone(), &new);
            let mut expected = old;
            expected.splice(range, new);
            assert_eq!(*targets, *expected);
        }
    }

    #[test]
    fn insert_full() {
        for len in 0..5 {
            let old = states((0..len).map(|i| 2 * i + 1));

            for target in states(0..11) {
                let mut targets = of(&old);
                let (index, is_new) = targets.insert_full(target);

                assert_eq!(targets[index], target);
                assert_eq!(is_new, !old.contains(&target));
                assert_eq!(targets.len(), old.len() + usize::from(is_new));
                assert!(targets.is_sorted());
            }
        }
    }

    #[test]
    fn reserve() {
        for len in 0..5 {
            let mut targets = of(&states(0..len));
            let before = targets.clone();
            targets.reserve(0);
            assert_eq!(targets.capacity(), before.capacity());

            targets.reserve(targets.capacity() - targets.len() + 1);
            assert!(targets.capacity() > before.capacity());

            targets.reserve(20);
            let capacity = targets.capacity();
            assert!(capacity >= len as usize + 20);
            assert_eq!(*targets, *before);

            targets.splice(0..0, &states(100..120));
            assert_eq!(targets.capacity(), capacity);
        }
    }
}
