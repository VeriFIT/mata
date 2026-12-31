//! Walks over the transitions of several states at once, key by key.
//!
//! - [`Common`] pairs the entries of two posts.
//! - [`KeyGroups`] gives the entries of any number of posts, one key after the other, and [`SetLookup`] those under the
//!   keys that the caller names.
//! - [`SuccessorWalk`] and [`SuccessorLookup`] do the same for both kinds of keys and unite the targets.
//!
//! The values keep their memory, so one of them serves all sets of states of a subset construction.

use std::cmp::Reverse;
use std::{mem, slice};

use fixedbitset::FixedBitSet;
use rustc_hash::FxHashMap;

use super::union::StateUnion;
use super::{Delta, Entry, Post};
use crate::{Interval, Key, State, Symbol};

/// The pairs of entries of two posts whose keys have a symbol in common, see [`common`](Post::common).
#[derive(Clone, Debug)]
pub struct Common<'a, K: Key = Symbol> {
    left: &'a [Entry<K>],
    right: &'a [Entry<K>],
}

impl<'a, K: Key> Common<'a, K> {
    /// The pairs of entries of two parts of posts.
    #[inline]
    pub(crate) fn new(left: &'a [Entry<K>], right: &'a [Entry<K>]) -> Common<'a, K> {
        Common { left, right }
    }
}

impl<'a, K: Key> Iterator for Common<'a, K> {
    type Item = (&'a Entry<K>, &'a Entry<K>);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let (left, rest_of_left) = self.left.split_first()?;
            let (right, rest_of_right) = self.right.split_first()?;

            let (left_key, right_key) = (left.key(), right.key());

            if left_key.last_symbol() < right_key.first_symbol() {
                self.left = skip_below(rest_of_left, right_key.first_symbol());
            } else if right_key.last_symbol() < left_key.first_symbol() {
                self.right = skip_below(rest_of_right, left_key.first_symbol());
            } else {
                // The other entry can have symbols in common with the one after the entry that ends first.
                if left_key.last_symbol() <= right_key.last_symbol() {
                    self.left = rest_of_left;
                }

                if right_key.last_symbol() <= left_key.last_symbol() {
                    self.right = rest_of_right;
                }

                return Some((left, right));
            }
        }
    }
}

impl<K: Key> Post<K> {
    /// The pairs of an entry of this post and one of `other` whose keys have a symbol in common, in the order of the
    /// symbols.
    ///
    /// Two entries over symbols have the same key then. An entry over intervals can be in several pairs.
    ///
    /// ```
    /// use mata_core::{Delta, State, Symbol};
    ///
    /// let [p, q] = [0, 1].map(State::from);
    /// let delta: Delta = [(p, 'a', p), (p, 'b', q), (q, 'b', p), (q, 'c', p)].into();
    ///
    /// let (left, right) = delta[p].common(&delta[q]).next().unwrap();
    /// assert_eq!(left.key(), Symbol::from('b'));
    /// assert_eq!((left.targets(), right.targets()), ([q].as_slice(), [p].as_slice()));
    /// ```
    #[must_use]
    pub fn common<'a>(&'a self, other: &'a Post<K>) -> Common<'a, K> {
        Common::new(self, other)
    }
}

/// The entries from the first one that is not below `symbol`.
#[inline]
pub(crate) fn skip_below<K: Key>(entries: &[Entry<K>], symbol: Symbol) -> &[Entry<K>] {
    match entries {
        [entry, ..] if entry.key().last_symbol() < symbol => skip_run_below(entries, symbol),
        _ => entries,
    }
}

/// The same for entries that start with one below `symbol`.
///
/// A narrow post skips over most of a wide one, and two posts with alternating keys still take one step at a time.
// As a part of the walk, it would make the walk too long to be inlined.
#[inline(never)]
fn skip_run_below<K: Key>(entries: &[Entry<K>], symbol: Symbol) -> &[Entry<K>] {
    &entries[near_partition_point(entries, |entry| entry.key().last_symbol() < symbol)..]
}

/// Does the same as `items.partition_point(is_below)`, but faster if the result is small, as the steps of the search
/// double from the start on.
#[inline]
pub(crate) fn near_partition_point<T>(items: &[T], is_below: impl Fn(&T) -> bool) -> usize {
    let mut below = 0;
    let mut step = 1;

    while let Some(item) = items.get(below + step - 1) {
        if !is_below(item) {
            break;
        }

        below += step;
        step *= 2;
    }

    let end = items.len().min(below + step - 1);

    below + items[below..end].partition_point(is_below)
}

/// Walks several posts at the same time and gives the entries of one key after the other.
///
/// It keeps its memory from one walk to the next, so one value serves all sets of states of a subset construction.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyGroups<'a> {
    /// What is left of every post that is not finished.
    rests: Vec<&'a [Entry]>,
    /// The least key in `rests`.
    next_key: Option<Symbol>,
    group: Vec<&'a Entry>,
}

impl<'a> KeyGroups<'a> {
    /// A walk over no posts.
    pub(crate) const fn new() -> KeyGroups<'a> {
        KeyGroups {
            rests: Vec::new(),
            next_key: None,
            group: Vec::new(),
        }
    }

    /// Starts a walk over `posts` and forgets the last one.
    pub(crate) fn start(&mut self, posts: impl IntoIterator<Item = &'a Post>) {
        let entries = posts
            .into_iter()
            .map(|post| &**post)
            .filter(|entries| !entries.is_empty());

        self.rests.clear();
        self.rests.extend(entries);
        self.next_key = self.rests.iter().map(|rest| rest[0].key()).min();
    }

    /// The next key and the entries that the posts have under it, in no particular order.
    #[inline]
    pub(crate) fn next_group(&mut self) -> Option<(Symbol, &[&'a Entry])> {
        let key = self.next_key.take()?;
        self.group.clear();
        let mut index = 0;

        while let Some(rest) = self.rests.get_mut(index) {
            if rest[0].key() == key {
                self.group.push(&rest[0]);
                *rest = &rest[1..];
            }

            if let Some(entry) = rest.first() {
                let next = self
                    .next_key
                    .map_or(entry.key(), |next| next.min(entry.key()));

                self.next_key = Some(next);
                index += 1;
            } else {
                self.rests.swap_remove(index);
            }
        }

        Some((key, &self.group))
    }
}

/// Looks keys up in several posts at the same time, from the least key to the greatest.
///
/// It keeps its memory from one set of posts to the next.
#[derive(Clone, Debug, Default)]
struct KeyLookup<'a> {
    /// What is left of every post that is not finished.
    rests: Vec<&'a [Entry]>,
    found: Vec<&'a Entry>,
}

impl<'a> KeyLookup<'a> {
    /// A lookup in no posts.
    const fn new() -> KeyLookup<'a> {
        KeyLookup {
            rests: Vec::new(),
            found: Vec::new(),
        }
    }

    /// Starts to look keys up in `posts` instead of the last ones.
    fn start(&mut self, posts: impl IntoIterator<Item = &'a Post>) {
        self.rests.clear();
        self.rests.extend(posts.into_iter().map(|post| &**post));
    }

    /// The entries that the posts have under `key`, which is above the keys of all calls since the start.
    fn entries(&mut self, key: Symbol) -> &[&'a Entry] {
        self.found.clear();
        self.rests.retain_mut(|rest| {
            if rest.first().is_some_and(|entry| entry.key() < key) {
                *rest = skip_below(&rest[1..], key);
            }

            if let Some((entry, after)) = rest.split_first()
                && entry.key() == key
            {
                self.found.push(entry);
                *rest = after;
            }

            !rest.is_empty()
        });

        &self.found
    }
}

/// How the entries of a set of states are looked up.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// The set is small, and every state is passed for every symbol.
    Small,
    /// The same for a large set of this many states, as long as there are no rows.
    Large(usize),
    Rows,
}

/// Looks up the entries that the states of a set have under single symbols.
///
/// A `KeyLookup` passes every state of the set for every symbol. In a large set, the few states that have transitions
/// under a symbol are found faster by a row of bits per symbol. The rows are built once the lookups in large sets have
/// passed more states than that takes.
#[derive(Clone, Debug)]
pub struct SetLookup<'a> {
    delta: &'a Delta,
    lookup: KeyLookup<'a>,
    way: Way,
    /// The number of states of large sets that may still be passed before the rows are built.
    remaining: usize,
    rows: Option<FxHashMap<Symbol, FixedBitSet>>,
    set: FixedBitSet,
    /// Memory for the states of the set in a row.
    in_row: FixedBitSet,
    found: Vec<&'a Entry>,
}

impl<'a> SetLookup<'a> {
    /// The least number of states of a set for which rows of bits are used.
    const MIN_STATES: usize = 32;

    /// The most bits of all rows, which take 8 MiB.
    const MAX_BITS: usize = 1 << 26;

    /// A lookup in `delta` with no set yet.
    #[must_use]
    pub fn new(delta: &'a Delta) -> SetLookup<'a> {
        SetLookup {
            delta,
            lookup: KeyLookup::new(),
            way: Way::Small,
            remaining: 4 * (delta.num_states() + delta.num_transitions()),
            rows: None,
            set: FixedBitSet::new(),
            in_row: FixedBitSet::new(),
            found: Vec::new(),
        }
    }

    /// Starts to look symbols up for the sorted `states` instead of the last ones.
    pub fn start(&mut self, states: &[State]) {
        self.way = if states.len() < SetLookup::MIN_STATES {
            Way::Small
        } else if self.has_rows() {
            Way::Rows
        } else {
            Way::Large(states.len())
        };

        if matches!(self.way, Way::Rows) {
            // States past the last one have no transitions, and their bits could take a lot of memory.
            let num_states = self.delta.num_states();
            let states = states.iter().map(|state| state.index());
            self.set.clear();
            self.set
                .extend(states.take_while(|&state| state < num_states));
        } else {
            self.lookup
                .start(states.iter().map(|&state| &self.delta[state]));
        }
    }

    /// Whether there are rows, which are built if it is time.
    fn has_rows(&mut self) -> bool {
        if self.rows.is_none() && self.remaining == 0 {
            self.rows = symbol_rows(self.delta);
            // Without rows, they are not tried again.
            self.remaining = usize::MAX;
        }

        self.rows.is_some()
    }

    /// The entries that the states have under `symbol`, which is above the symbols of all calls since the start.
    #[inline]
    pub fn entries(&mut self, symbol: Symbol) -> &[&'a Entry] {
        if matches!(self.way, Way::Small) {
            self.lookup.entries(symbol)
        } else {
            self.entries_of_large_set(symbol)
        }
    }

    fn entries_of_large_set(&mut self, symbol: Symbol) -> &[&'a Entry] {
        if let Way::Large(num_states) = self.way {
            self.remaining = self.remaining.saturating_sub(num_states);
            return self.lookup.entries(symbol);
        }

        self.found.clear();

        if let Some(row) = self.rows.as_ref().and_then(|rows| rows.get(&symbol)) {
            self.in_row.clone_from(&self.set);
            self.in_row.intersect_with(row);

            let entries = self
                .in_row
                .ones()
                .filter_map(|state| self.delta[State::from_index(state)].entry(symbol));

            self.found.extend(entries);
        }

        &self.found
    }
}

/// The states that have transitions under each symbol, unless the bits would take too much memory.
fn symbol_rows(delta: &Delta) -> Option<FxHashMap<Symbol, FixedBitSet>> {
    let num_states = delta.num_states();

    if delta.used_keys().len().saturating_mul(num_states) > SetLookup::MAX_BITS {
        return None;
    }

    let mut rows = FxHashMap::default();

    for (state, post) in delta.posts().iter().enumerate() {
        for entry in post {
            rows.entry(entry.key())
                .or_insert_with(|| FixedBitSet::with_capacity(num_states))
                .insert(state);
        }
    }

    Some(rows)
}

/// Goes through the keys under which the states of a set have transitions.
//
// This trait and the next one are public only because `Key` is, which refers to them.
pub trait SuccessorWalk<'a, K: Key> {
    /// A walk over no states. With `symbols`, which are sorted and different, only the parts of the keys among them
    /// count.
    fn new(delta: &'a Delta<K>, symbols: Option<&'a [K]>) -> Self;

    /// Starts a walk over the transitions of `states` and forgets the last one.
    fn start(&mut self, states: &[State]);

    /// The next key with the targets that the states have under it, of which there can be none.
    ///
    /// Two keys in a row that one key can stand for have different targets.
    fn next_key(&mut self) -> Option<(K, &[State])>;
}

/// Looks up the successors of a set of states under given keys.
pub trait SuccessorLookup<'a, K: Key> {
    /// A lookup for no states.
    fn new(delta: &'a Delta<K>) -> Self;

    /// Starts to look keys up for the sorted `states` instead of the last ones.
    fn start(&mut self, states: &[State]);

    /// The first part of `key` such that the states have the same targets under all of its symbols, and these targets,
    /// of which there can be none.
    ///
    /// `key` is above the parts of all calls since the start. It is the rest of the last key after its part, if there
    /// is one.
    fn first_part(&mut self, key: K) -> (K, &[State]);
}

#[derive(Clone, Debug)]
pub struct SymbolWalk<'a> {
    delta: &'a Delta,
    symbols: Option<&'a [Symbol]>,
    groups: KeyGroups<'a>,
    union: StateUnion,
}

impl<'a> SuccessorWalk<'a, Symbol> for SymbolWalk<'a> {
    fn new(delta: &'a Delta, symbols: Option<&'a [Symbol]>) -> SymbolWalk<'a> {
        SymbolWalk {
            delta,
            symbols,
            groups: KeyGroups::new(),
            union: StateUnion::new(),
        }
    }

    #[inline]
    fn start(&mut self, states: &[State]) {
        self.groups
            .start(states.iter().map(|&state| &self.delta[state]));
    }

    #[inline]
    fn next_key(&mut self) -> Option<(Symbol, &[State])> {
        let is_kept = |symbol: Symbol| {
            self.symbols
                .is_none_or(|symbols| symbols.binary_search(&symbol).is_ok())
        };

        let (symbol, entries) = loop {
            let group = self.groups.next_group()?;

            if is_kept(group.0) {
                break group;
            }
        };

        Some((
            symbol,
            self.union
                .unite(entries.iter().map(|entry| entry.targets())),
        ))
    }
}

#[derive(Clone, Debug)]
pub struct SymbolLookup<'a> {
    lookup: SetLookup<'a>,
    union: StateUnion,
}

impl<'a> SuccessorLookup<'a, Symbol> for SymbolLookup<'a> {
    fn new(delta: &'a Delta) -> SymbolLookup<'a> {
        SymbolLookup {
            lookup: SetLookup::new(delta),
            union: StateUnion::new(),
        }
    }

    #[inline]
    fn start(&mut self, states: &[State]) {
        self.lookup.start(states);
    }

    #[inline]
    fn first_part(&mut self, symbol: Symbol) -> (Symbol, &[State]) {
        let entries = self.lookup.entries(symbol).iter();

        (
            symbol,
            self.union.unite(entries.map(|entry| entry.targets())),
        )
    }
}

/// Goes through the entries of several posts from the first symbol to the last one.
#[derive(Clone, Debug)]
struct Sweep<'a> {
    /// The entries that start above the last part, the first one at the end.
    waiting: Vec<&'a Entry<Interval>>,
    /// The other entries, except for some that end before the last part.
    open: Vec<&'a Entry<Interval>>,
    union: StateUnion,
}

impl<'a> Sweep<'a> {
    fn start(&mut self, delta: &'a Delta<Interval>, states: &[State]) {
        self.open.clear();
        self.waiting.clear();
        self.waiting.extend(
            states
                .iter()
                .rev()
                .flat_map(|&state| delta[state].iter().rev()),
        );
        self.waiting
            .sort_by_key(|entry| Reverse(entry.key().start()));
    }

    /// The first part of `interval` that every entry has as a whole or not at all, and the targets of the entries that
    /// have it.
    fn cut(&mut self, interval: Interval) -> (Interval, &[State]) {
        let start = interval.start();
        self.open.retain(|entry| entry.key().end() >= start);

        while let Some(entry) = self.waiting.pop_if(|entry| entry.key().start() <= start) {
            if entry.key().end() >= start {
                self.open.push(entry);
            }
        }

        let ends = self.open.iter().map(|entry| entry.key().end());
        let mut end = ends.fold(interval.end(), Symbol::min);

        if let Some(entry) = self.waiting.last() {
            end = end.min(Symbol::new(entry.key().start().value() - 1));
        }

        let targets = self
            .union
            .unite(self.open.iter().map(|entry| entry.targets()));

        (Interval::between(start, end), targets)
    }
}

#[derive(Clone, Debug)]
pub struct IntervalLookup<'a> {
    delta: &'a Delta<Interval>,
    sweep: Sweep<'a>,
    targets: Vec<State>,
    /// The part after the last one, if its key has one, and its targets.
    next: Option<Interval>,
    next_targets: Vec<State>,
}

impl<'a> SuccessorLookup<'a, Interval> for IntervalLookup<'a> {
    fn new(delta: &'a Delta<Interval>) -> IntervalLookup<'a> {
        IntervalLookup {
            delta,
            sweep: Sweep {
                waiting: Vec::new(),
                open: Vec::new(),
                union: StateUnion::new(),
            },
            targets: Vec::new(),
            next: None,
            next_targets: Vec::new(),
        }
    }

    fn start(&mut self, states: &[State]) {
        self.sweep.start(self.delta, states);
        self.next = None;
    }

    /// Two parts in a row that one interval can stand for have different targets.
    fn first_part(&mut self, interval: Interval) -> (Interval, &[State]) {
        let mut part = if let Some(part) = self.next.take() {
            mem::swap(&mut self.targets, &mut self.next_targets);

            part
        } else {
            let (part, targets) = self.sweep.cut(interval);
            self.targets.clear();
            self.targets.extend_from_slice(targets);

            part
        };

        while let Some(rest) = interval.rest_after(part) {
            let (next, targets) = self.sweep.cut(rest);

            if *targets == *self.targets
                && let Some(joined) = part.joined_with(next)
            {
                part = joined;
            } else {
                self.next = Some(next);
                self.next_targets.clear();
                self.next_targets.extend_from_slice(targets);

                break;
            }
        }

        (part, &self.targets)
    }
}

#[derive(Clone, Debug)]
pub struct IntervalWalk<'a> {
    lookup: IntervalLookup<'a>,
    symbols: &'a [Interval],
    /// The intervals of `symbols` that are left.
    ranges: slice::Iter<'a, Interval>,
    /// What is left of the one before them.
    rest: Option<Interval>,
}

impl<'a> SuccessorWalk<'a, Interval> for IntervalWalk<'a> {
    fn new(delta: &'a Delta<Interval>, symbols: Option<&'a [Interval]>) -> IntervalWalk<'a> {
        IntervalWalk {
            lookup: IntervalLookup::new(delta),
            symbols: symbols.unwrap_or(&Interval::ALL),
            ranges: [].iter(),
            rest: None,
        }
    }

    fn start(&mut self, states: &[State]) {
        self.lookup.start(states);
        self.ranges = self.symbols.iter();
        self.rest = None;
    }

    fn next_key(&mut self) -> Option<(Interval, &[State])> {
        let range = self.rest.or_else(|| self.ranges.next().copied())?;
        let (part, targets) = self.lookup.first_part(range);
        self.rest = range.rest_after(part);

        Some((part, targets))
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::{BTreeMap, BTreeSet};

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// Random transitions, where each state has at most `max_symbols` symbols.
    fn random_delta(rng: &mut Xoshiro256PlusPlus, num_states: u16, max_symbols: u32) -> Delta {
        (0..num_states)
            .flat_map(|source| {
                let symbols = rng.random_range(0..=max_symbols);

                (0..symbols)
                    .map(|_| {
                        let symbol = Symbol::new(rng.random_range(0..max_symbols * 2));
                        (source, symbol, rng.random_range(0..num_states))
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    #[test]
    fn common() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for max_symbols in [1, 4, 60] {
            for _ in 0..200 {
                let left = random_delta(&mut rng, 1, max_symbols);
                let right = random_delta(&mut rng, 1, 5);
                let state = State::from(0);

                for (left, right) in [
                    (&left[state], &right[state]),
                    (&right[state], &left[state]),
                    (&left[state], &left[state]),
                ] {
                    let expected = left
                        .iter()
                        .filter_map(|entry| right.entry(entry.key()).map(|other| (entry, other)))
                        .collect::<Vec<_>>();

                    assert_eq!(left.common(right).collect::<Vec<_>>(), expected);
                }
            }
        }
    }

    #[test]
    fn key_groups() {
        const NUM_STATES: u16 = 8;

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);
        let deltas = (0..100)
            .map(|_| random_delta(&mut rng, NUM_STATES, 6))
            .collect::<Vec<_>>();

        // One value for all walks, some of which stop early.
        let mut groups = KeyGroups::new();

        for delta in &deltas {
            let states = (0..NUM_STATES)
                .map(State::from)
                .filter(|_| rng.random_bool(0.6))
                .collect::<Vec<_>>();

            let mut expected = BTreeMap::<Symbol, Vec<&[State]>>::new();

            for entry in states.iter().flat_map(|&state| &delta[state]) {
                expected
                    .entry(entry.key())
                    .or_default()
                    .push(entry.targets());
            }

            groups.start(states.iter().map(|&state| &delta[state]));
            let limit = rng.random_range(0..20);

            for (symbol, mut targets) in expected.iter().map(|(&s, t)| (s, t.clone())).take(limit) {
                let (key, entries) = groups.next_group().expect("a group is left");
                let mut found = entries
                    .iter()
                    .map(|entry| entry.targets())
                    .collect::<Vec<_>>();

                targets.sort_unstable();
                found.sort_unstable();
                assert_eq!((key, found), (symbol, targets));
            }

            if limit >= expected.len() {
                assert!(groups.next_group().is_none());
                assert!(groups.next_group().is_none());
            }
        }
    }

    #[test]
    fn no_posts() {
        let mut groups = KeyGroups::new();
        assert!(groups.next_group().is_none());

        let delta = Delta::with_states(2);
        let states = BTreeSet::from([0, 1].map(State::from));
        groups.start(states.iter().map(|&state| &delta[state]));
        assert!(groups.next_group().is_none());
    }

    #[test]
    fn key_lookup() {
        const NUM_STATES: u16 = 8;

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
        let deltas = (0..200)
            .map(|_| random_delta(&mut rng, NUM_STATES, 40))
            .collect::<Vec<_>>();

        // One value for all walks.
        let mut lookup = KeyLookup::new();

        for delta in &deltas {
            let states = (0..NUM_STATES)
                .filter(|_| rng.random_bool(0.5))
                .map(State::from)
                .collect::<Vec<_>>();

            lookup.start(states.iter().map(|&state| &delta[state]));

            for key in (0..90).map(Symbol::new) {
                // Some keys are skipped.
                if rng.random_bool(0.5) {
                    continue;
                }

                let expected = states
                    .iter()
                    .filter_map(|&state| delta[state].entry(key))
                    .map(|entry| entry.targets().as_ptr())
                    .collect::<BTreeSet<_>>();

                let found = lookup.entries(key);
                assert_eq!(found.len(), expected.len());
                assert!(
                    found
                        .iter()
                        .all(|entry| expected.contains(&entry.targets().as_ptr()))
                );
            }
        }
    }

    /// Where the entries lie, sorted.
    fn addresses<'a>(entries: impl Iterator<Item = &'a Entry>) -> Vec<*const State> {
        let mut addresses = entries
            .map(|entry| entry.targets().as_ptr())
            .collect::<Vec<_>>();

        addresses.sort_unstable();

        addresses
    }

    #[test]
    fn small_and_large_sets() {
        const NUM_STATES: u16 = 200;
        const NUM_SYMBOLS: u32 = 20;

        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        let mut delta = Delta::default();

        for _ in 0..800 {
            let source = State::from(rng.random_range(0..NUM_STATES));
            let symbol = Symbol::new(rng.random_range(0..NUM_SYMBOLS) * 2);
            delta.insert(source, symbol, rng.random_range(0..NUM_STATES));
        }

        let mut lookup = SetLookup::new(&delta);

        for _ in 0..300 {
            // Some states have no post.
            let limit = rng.random_range(1..NUM_STATES + 100);
            let density = rng.random_range(0.0..1.0);
            let states = (0..limit)
                .filter(|_| rng.random_bool(density))
                .map(State::from)
                .collect::<Vec<_>>();

            lookup.start(&states);

            for symbol in (0..2 * NUM_SYMBOLS).map(Symbol::new) {
                let expected = states
                    .iter()
                    .filter_map(|&state| delta[state].entry(symbol));

                let found = lookup.entries(symbol).iter().copied();
                assert_eq!(addresses(found), addresses(expected));
            }
        }

        assert!(lookup.rows.is_some());
    }

    /// Every state has a symbol of its own and one that all share, so rows would take too much memory.
    #[test]
    fn many_states_and_symbols() {
        const NUM_STATES: u16 = 10_000;

        let first = State::from(0);
        let shared = Symbol::new(NUM_STATES.into());
        let mut delta = Delta::default();

        for number in 0..NUM_STATES {
            let state = State::from(number);
            delta.insert(state, Symbol::new(number.into()), state);
            delta.insert(state, shared, first);
        }

        let states = (0..NUM_STATES)
            .step_by(2)
            .map(State::from)
            .collect::<Vec<_>>();

        let mut lookup = SetLookup::new(&delta);

        for _ in 0..10 {
            lookup.start(&states);

            for symbol in [4, 5].map(Symbol::new) {
                let expected = states
                    .iter()
                    .filter_map(|&state| delta[state].entry(symbol));

                let found = lookup.entries(symbol).iter().copied();
                assert_eq!(addresses(found), addresses(expected));
            }

            assert_eq!(lookup.entries(shared).len(), states.len());
        }

        assert!(lookup.rows.is_none());
    }

    #[test]
    fn one_state_with_transitions() {
        let (state, symbol) = (State::from(0), Symbol::new(0));
        let mut delta = Delta::default();
        delta.insert(state, symbol, state);

        let mut lookup = SetLookup::new(&delta);
        let missing = State::from_index(State::MAX_STATES - 1);
        let states = (0..40)
            .map(State::from)
            .chain([missing])
            .collect::<Vec<_>>();

        for _ in 0..3 {
            lookup.start(&states);
            assert_eq!(lookup.entries(symbol).len(), 1);
        }

        assert_matches!(lookup.way, Way::Rows);
    }

    #[test]
    fn start_in_the_middle_of_a_key() {
        let interval = |start, end| Interval::between(Symbol::new(start), Symbol::new(end));
        let [p, q] = [0, 1].map(State::from);
        let mut delta = Delta::default();
        delta.insert(p, interval(0, 4), p);
        delta.insert(q, interval(0, 9), q);

        let mut lookup = IntervalLookup::new(&delta);
        lookup.start(&[p]);
        assert_eq!(
            lookup.first_part(interval(0, 9)),
            (interval(0, 4), [p].as_slice())
        );

        lookup.start(&[q]);
        assert_eq!(
            lookup.first_part(interval(0, 9)),
            (interval(0, 9), [q].as_slice())
        );
    }
}
