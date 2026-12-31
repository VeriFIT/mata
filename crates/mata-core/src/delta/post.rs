//! The outgoing transitions of one state.
//!
//! A [`Post`] is a sorted list of entries, and an [`Entry`] has the targets under one key. How an edit changes a post
//! depends on the type of its keys, so the edits are in the two implementations of [`Key`]. An edit under an interval
//! cuts the entries that overlap it, and joins those next to each other that have the same targets then.

use std::cmp::Ordering;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, Range};
use std::{fmt, mem, slice, vec};

use super::targets::Targets;
use super::union::{IntervalPostBuilder, PostUnion};
use super::walk::{IntervalLookup, IntervalWalk, SymbolLookup, SymbolWalk};
use super::{Change, difference};
use crate::nfa::run_on_classes;
use crate::{Interval, IntervalNfa, Key, Nfa, State, Symbol};

/// A key of a state together with the states that the transitions under it lead to.
///
/// The [targets](Targets) are sorted and each is there once.
#[derive(Clone)]
#[repr(C)]
pub struct Entry<K: Key = Symbol> {
    /// They hold the first symbol of the key too.
    targets: Targets,
    rest_of_key: K::Rest,
}

impl<K: Key> Entry<K> {
    /// An entry without targets.
    #[must_use]
    pub fn new(key: K) -> Entry<K> {
        Entry {
            targets: Targets::new(key.first_symbol()),
            rest_of_key: key.rest(),
        }
    }

    /// An entry without targets and with room for some.
    pub(super) fn with_capacity(key: K, targets: usize) -> Entry<K> {
        Entry {
            targets: Targets::with_capacity(key.first_symbol(), targets),
            rest_of_key: key.rest(),
        }
    }

    /// An entry with one target.
    #[must_use]
    pub fn with_target(key: K, target: impl Into<State>) -> Entry<K> {
        Entry {
            targets: Targets::with_target(key.first_symbol(), target.into()),
            rest_of_key: key.rest(),
        }
    }

    /// An entry with the given targets, which are sorted and each there once.
    #[doc(hidden)]
    #[must_use]
    pub fn from_sorted(key: K, targets: &[State]) -> Entry<K> {
        if let &[target] = targets {
            return Entry::with_target(key, target);
        }

        let mut entry = Entry::with_capacity(key, targets.len());
        entry.extend_sorted(targets);

        entry
    }

    /// The label of the transitions.
    #[inline]
    #[must_use]
    pub fn key(&self) -> K {
        K::from_parts(self.targets.first_symbol(), self.rest_of_key)
    }

    /// The states that the transitions lead to, sorted.
    #[inline]
    #[must_use]
    pub fn targets(&self) -> &[State] {
        &self.targets
    }

    /// The target of an entry that has only this one. An entry that had more before may give nothing.
    #[inline]
    pub(crate) fn single_target(&self) -> Option<State> {
        self.targets.single()
    }

    /// The same targets under another key.
    pub(crate) fn with_key(&self, key: K) -> Entry<K> {
        let mut entry = self.clone();
        entry.set_key(key);

        entry
    }

    #[inline]
    pub(super) fn set_key(&mut self, key: K) {
        self.targets.set_first_symbol(key.first_symbol());
        self.rest_of_key = key.rest();
    }

    /// Adds a target and says whether it is new.
    pub fn insert(&mut self, target: impl Into<State>) -> bool {
        self.targets.insert(target)
    }

    /// Adds targets, which are sorted and each there once, and returns how many of them are new.
    fn extend_sorted(&mut self, targets: &[State]) -> usize {
        self.targets.extend_sorted(targets)
    }

    /// Removes a target and says whether it was there.
    pub fn remove(&mut self, target: impl Into<State>) -> bool {
        self.targets.remove(target)
    }

    /// Replaces every target by the result of `rename` and drops those without one.
    ///
    /// The new states have to be in the same order as the old ones.
    pub(crate) fn filter_map(&mut self, rename: impl Fn(State) -> Option<State>) {
        self.targets.filter_map(rename);
    }

    /// Adds `offset` to the numbers of the targets.
    pub(super) fn shift(&mut self, offset: usize) {
        self.targets.shift(offset);
    }

    /// Appends a target. The caller keeps the order.
    #[inline]
    pub(crate) fn push(&mut self, target: State) {
        self.targets.push(target);
    }
}

impl<K: Key> PartialEq for Entry<K> {
    fn eq(&self, other: &Entry<K>) -> bool {
        self.key() == other.key() && self.targets() == other.targets()
    }
}

impl<K: Key> Eq for Entry<K> {}

impl<K: Key> Hash for Entry<K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key().hash(state);
        self.targets().hash(state);
    }
}

impl<K: Key> fmt::Debug for Entry<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Entry")
            .field("key", &self.key())
            .field("targets", &self.targets())
            .finish_non_exhaustive()
    }
}

/// The outgoing transitions of one state, an [`Entry`] per key, sorted by key.
///
/// It dereferences to the slice of its entries. Every entry has a target.
///
/// No symbol belongs to two keys. An [`Interval`] is as long as possible, so two of them without a
/// symbol in between have different targets, except that one can start at [`DONT_CARE`](Symbol::DONT_CARE), which means
/// more than itself in a transducer.
#[derive(Clone, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Post<K: Key = Symbol> {
    entries: Vec<Entry<K>>,
}

impl<K: Key> Post<K> {
    /// A state without transitions.
    #[must_use]
    pub const fn new() -> Post<K> {
        Post {
            entries: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn with_capacity(entries: usize) -> Post<K> {
        Post {
            entries: Vec::with_capacity(entries),
        }
    }

    /// The post of a state with one entry.
    pub(crate) fn from_entry(entry: Entry<K>) -> Post<K> {
        let mut post = Post::with_capacity(1);
        post.push(entry);

        post
    }

    /// The entry whose key stands for `symbol`.
    #[must_use]
    pub fn entry(&self, symbol: impl Into<Symbol>) -> Option<&Entry<K>> {
        self.position(symbol.into())
            .ok()
            .map(|index| &self.entries[index])
    }

    /// The entries, to edit. Each needs a target in the end, and intervals next to each other need different ones.
    pub(crate) fn entries_mut(&mut self) -> &mut [Entry<K>] {
        &mut self.entries
    }

    /// The states that the transitions under `symbol` lead to, none if there are no such transitions.
    #[must_use]
    pub fn targets(&self, symbol: impl Into<Symbol>) -> &[State] {
        self.entry(symbol).map_or(&[], Entry::targets)
    }

    /// Whether there is a transition under `symbol` to `target`.
    #[must_use]
    pub fn contains(&self, symbol: impl Into<Symbol>, target: impl Into<State>) -> bool {
        self.targets(symbol).binary_search(&target.into()).is_ok()
    }

    /// Every transition as its key and its target, sorted.
    pub fn moves(&self) -> impl Iterator<Item = (K, State)> + Clone + '_ {
        self.iter()
            .flat_map(|entry| entry.targets().iter().map(|&target| (entry.key(), target)))
    }

    /// The target of every transition. A state is there once per key that leads to it.
    pub fn successors(&self) -> impl Iterator<Item = State> + Clone + '_ {
        self.iter().flat_map(Entry::targets).copied()
    }

    /// Whether there is an entry of [`EPSILON`](Symbol::EPSILON), the greatest symbol.
    ///
    /// At the end of an interval it is a symbol like the others.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn has_epsilon(&self) -> bool {
        self.last().is_some_and(|last| last.key().is_epsilon())
    }

    /// The targets of the entry that [`has_epsilon`](Post::has_epsilon) asks for, none if it is not there.
    #[doc(hidden)]
    #[inline]
    #[must_use]
    pub fn epsilon_targets(&self) -> &[State] {
        match self.last() {
            Some(entry) if entry.key().first_symbol() == Symbol::EPSILON => entry.targets(),
            _ => &[],
        }
    }

    /// The targets of the entry of [`DONT_CARE`](Symbol::DONT_CARE), which only [`EPSILON`](Symbol::EPSILON) follows.
    ///
    /// At the end of an interval it is a symbol like the others.
    #[inline]
    pub(crate) fn dont_care_targets(&self) -> &[State] {
        let last_two = &self[self.len().saturating_sub(2)..];

        last_two
            .iter()
            .find(|entry| entry.key().first_symbol() == Symbol::DONT_CARE)
            .map_or(&[], Entry::targets)
    }

    /// The entries for symbols that stand for themselves in a transducer.
    #[inline]
    pub(crate) fn letters(&self) -> impl Iterator<Item = &Entry<K>> {
        self.iter()
            .take_while(|entry| entry.key().first_symbol() < Symbol::DONT_CARE)
    }

    /// The number of transitions.
    #[must_use]
    pub fn num_transitions(&self) -> usize {
        self.iter().map(|entry| entry.targets().len()).sum()
    }

    /// Adds a transition and says whether it is new.
    ///
    /// This edits a post on its own. In a `Delta`, [`insert`](crate::Delta::insert) adds a transition.
    pub fn insert(&mut self, key: impl Into<K>, target: impl Into<State>) -> bool {
        K::insert(self, key.into(), target.into()).is_some()
    }

    /// Adds the transitions under `key` to each of `targets`, which are sorted and each there once, and says whether
    /// one of them is new.
    ///
    /// This edits a post on its own. In a `Delta`, [`insert_entry`](crate::Delta::insert_entry) adds transitions.
    #[doc(hidden)]
    pub fn insert_all(&mut self, key: K, targets: &[State]) -> bool {
        self.merge(Entry::from_sorted(key, targets)).is_some()
    }

    /// Removes a transition and says whether it was there.
    ///
    /// This edits a post on its own. In a `Delta`, [`remove`](crate::Delta::remove) removes a transition.
    pub fn remove(&mut self, key: impl Into<K>, target: impl Into<State>) -> bool {
        K::remove(self, key.into(), target.into()).is_some()
    }

    /// Removes all transitions.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Makes room for just `additional` more keys.
    #[doc(hidden)]
    pub fn reserve_exact(&mut self, additional: usize) {
        self.entries.reserve_exact(additional);
    }

    /// Adds the transitions of `entry`.
    #[inline]
    pub(crate) fn merge(&mut self, entry: Entry<K>) -> Change {
        if entry.targets().is_empty() {
            return None;
        }

        K::merge(self, entry)
    }

    /// Removes the transitions under `symbol` and returns them.
    #[doc(hidden)]
    #[inline]
    pub fn take(&mut self, symbol: Symbol) -> Option<Entry<K>> {
        K::take(self, symbol)
    }

    /// Adds sorted targets to the entry at `index`.
    #[inline]
    fn add_targets(&mut self, index: usize, targets: &[State]) -> Change {
        match self.entries[index].extend_sorted(targets) {
            0 => None,
            num_new => Some(num_new.cast_signed()),
        }
    }

    /// Removes a target of the entry at `index`, and the whole entry if it has no other.
    fn remove_target(&mut self, index: usize, target: State) -> Change {
        let entry = &mut self.entries[index];

        if entry.targets() == [target] {
            self.entries.remove(index);
            return Some(-1);
        }

        let was_there = entry.remove(target);

        // The C++ API can store such an entry.
        if entry.targets().is_empty() {
            self.entries.remove(index);
        }

        was_there.then_some(-1)
    }

    /// Removes the entries at `range`.
    ///
    /// # Panics
    ///
    /// If the range goes beyond the entries.
    #[doc(hidden)]
    pub fn remove_range(&mut self, range: Range<usize>) {
        self.entries.drain(range);
    }

    /// Puts an entry at the index `index`. The caller keeps the entries sorted.
    ///
    /// # Panics
    ///
    /// If the index goes beyond the entries.
    #[doc(hidden)]
    #[inline]
    pub fn insert_at(&mut self, index: usize, entry: Entry<K>) {
        if self.len() == self.entries.capacity() {
            self.grow();
        }

        self.entries.insert(index, entry);
    }

    /// Makes room for as many entries as there are, or for one.
    ///
    /// Most posts are short, and a vector that grows by itself starts with room for four entries.
    #[inline(never)]
    fn grow(&mut self) {
        if self.entries.capacity() == 0 {
            // This takes half the work of growing.
            self.entries = Vec::with_capacity(1);
        } else {
            self.entries.reserve_exact(self.len());
        }
    }

    /// Appends an entry, whose key is above all others.
    ///
    /// It becomes a part of the last entry if one key can stand for both.
    #[inline]
    pub(crate) fn push(&mut self, entry: Entry<K>) {
        debug_assert!(
            self.last()
                .is_none_or(|last| last.key().last_symbol() < entry.key().first_symbol())
        );
        debug_assert_ne!(entry.targets(), []);

        if let Some(last) = self.entries.last_mut()
            && let Some(key) = joined_key(last, &entry)
        {
            last.set_key(key);
        } else {
            self.entries.push(entry);
        }
    }

    /// Appends at most `max_len` entries, whose keys are increasing and above all others, and returns how many entries
    /// there are more.
    #[inline]
    pub(crate) fn append(
        &mut self,
        max_len: usize,
        entries: impl IntoIterator<Item = Entry<K>>,
    ) -> usize {
        let num_added = K::append(self, max_len, entries);
        debug_assert!(self.is_sorted_by(|a, b| a.key() < b.key()));

        num_added
    }

    /// Adds the transitions of `other`, which becomes empty but keeps its memory.
    #[inline]
    pub(crate) fn append_all(&mut self, other: &mut Post<K>) {
        if self.is_empty() {
            self.entries.reserve_exact(other.len());
            self.entries.append(&mut other.entries);
        } else {
            for entry in other.entries.drain(..) {
                self.merge(entry);
            }
        }
    }

    /// Gives back the memory that the entries do not need.
    pub(crate) fn shrink_to_fit(&mut self) {
        self.entries.shrink_to_fit();
    }

    /// The post with the given moves, which are sorted and may repeat. No symbol belongs to two keys.
    #[doc(hidden)]
    pub fn from_sorted_moves(moves: &[(K, State)]) -> Post<K> {
        Post::from_sorted_moves_with(moves, &mut Vec::new())
    }

    /// The same, where `targets` is only there for its memory.
    pub(crate) fn from_sorted_moves_with(
        moves: &[(K, State)],
        targets: &mut Vec<State>,
    ) -> Post<K> {
        let runs = || moves.chunk_by(|a, b| a.0 == b.0);
        let mut post = Post::with_capacity(runs().count());

        for run in runs() {
            if let &[(key, target)] = run {
                post.push(Entry::with_target(key, target));
                continue;
            }

            targets.clear();
            targets.extend(run.iter().map(|&(_, target)| target));
            targets.dedup();
            post.push(Entry::from_sorted(run[0].0, targets));
        }

        post
    }

    /// Replaces every target by the result of `rename` and drops the transitions without one.
    ///
    /// The new states have to be in the same order as the old ones.
    pub(crate) fn filter_map_targets(&mut self, rename: impl Fn(State) -> Option<State>) {
        self.entries
            .iter_mut()
            .for_each(|entry| entry.filter_map(&rename));

        self.drop_empty_entries();
        self.join_neighbours();
    }

    /// Joins the entries that one key can stand for, after their targets have changed.
    pub(crate) fn join_neighbours(&mut self) {
        self.entries.dedup_by(|next, entry| {
            let joined = joined_key(entry, next);

            if let Some(key) = joined {
                entry.set_key(key);
            }

            joined.is_some()
        });
    }

    /// A copy with the result of `rename` in place of every target and without the transitions that have none.
    ///
    /// The new states have to be in the same order as the old ones.
    #[doc(hidden)]
    #[must_use]
    pub fn renamed(&self, rename: impl Fn(State) -> Option<State>) -> Post<K> {
        let mut post = Post::new();

        for entry in self {
            let mut renamed = Entry::new(entry.key());

            for target in entry.targets().iter().filter_map(|&target| rename(target)) {
                renamed.push(target);
            }

            if !renamed.targets().is_empty() {
                post.push(renamed);
            }
        }

        post
    }

    /// A copy of `entries` between classes of states, where `merge` gives the entry for one with several targets.
    /// Transitions to states without a class are left out.
    pub(crate) fn between_classes(
        entries: &[Entry<K>],
        class_of: impl Fn(State) -> Option<State>,
        mut merge: impl FnMut(&Entry<K>) -> Entry<K>,
    ) -> Post<K> {
        let mut post = Post::with_capacity(entries.len());

        for entry in entries {
            match *entry.targets() {
                [] => {}
                [target] => {
                    if let Some(class) = class_of(target) {
                        post.push(Entry::with_target(entry.key(), class));
                    }
                }
                _ => {
                    let merged = merge(entry);

                    if !merged.targets().is_empty() {
                        post.push(merged);
                    }
                }
            }
        }

        post
    }

    /// Removes the entries without targets.
    pub(super) fn drop_empty_entries(&mut self) {
        self.entries.retain(|entry| !entry.targets().is_empty());
    }

    /// Where the entry of `symbol` is, or where it belongs.
    #[inline]
    fn position(&self, symbol: Symbol) -> Result<usize, usize> {
        if self
            .last()
            .is_none_or(|last| last.key().last_symbol() < symbol)
        {
            return Err(self.len());
        }

        self.binary_search_by(|entry| {
            let key = entry.key();

            if key.last_symbol() < symbol {
                Ordering::Less
            } else if key.first_symbol() > symbol {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        })
    }

    /// The parts of the sorted `symbols` that have no entry.
    pub(crate) fn missing(&self, symbols: &[K]) -> impl Iterator<Item = K> {
        difference(symbols.iter().copied(), self.iter().map(Entry::key))
    }

    /// Whether all of the sorted `symbols` have an entry.
    pub(crate) fn covers(&self, symbols: &[K]) -> bool {
        // The comparison is faster, and enough for most posts of a complete automaton.
        let is_equal = |(entry, symbols): (&Entry<K>, &K)| entry.key() == *symbols;

        (self.len() == symbols.len() && self.iter().zip(symbols).all(is_equal))
            || self.missing(symbols).next().is_none()
    }

    /// Adds transitions to `target` under the parts of the sorted `symbols` that have no entry, and returns whether
    /// there were some.
    pub(crate) fn complete(&mut self, symbols: &[K], target: State) -> bool {
        if self.covers(symbols) {
            return false;
        }

        let mut completed = Post::with_capacity(symbols.len().max(self.len()));
        let mut symbols = symbols.iter().copied();
        let mut next = symbols.next();

        for entry in mem::take(self) {
            let key = entry.key();

            while let Some(symbol) = next.filter(|next| next.first_symbol() <= key.last_symbol()) {
                if symbol.first_symbol() < key.first_symbol() {
                    let missing = symbol.part_below(key.first_symbol());
                    completed.push(Entry::with_target(missing, target));
                }

                next = symbol.rest_after(key).or_else(|| symbols.next());
            }

            completed.push(entry);
        }

        for symbol in next.into_iter().chain(symbols) {
            completed.push(Entry::with_target(symbol, target));
        }

        *self = completed;

        true
    }
}

impl Post {
    /// Does the same as `merge`, but faster if the key is above all others.
    #[inline]
    pub(crate) fn push_or_merge(&mut self, entry: Entry) {
        if self.last().is_none_or(|last| last.key() < entry.key()) {
            self.push(entry);
        } else {
            self.merge(entry);
        }
    }

    /// Adds the transitions of `other`.
    pub(crate) fn unite(&mut self, other: &Post) {
        if self.is_empty() {
            self.clone_from(other);
            return;
        }

        let mut union = Vec::with_capacity(self.len() + other.len());
        let mut others = other.iter().peekable();

        for mut entry in mem::take(self) {
            while let Some(other) = others.next_if(|other| other.key() < entry.key()) {
                union.push(other.clone());
            }

            if let Some(other) = others.next_if(|other| other.key() == entry.key()) {
                entry.extend_sorted(other.targets());
            }

            union.push(entry);
        }

        union.extend(others.cloned());
        self.entries = union;
    }
}

impl Post<Interval> {
    /// Where the entries with a symbol of `interval` are.
    pub(crate) fn overlapping(&self, interval: Interval) -> Range<usize> {
        let start = self.partition_point(|entry| entry.key().end() < interval.start());
        let len = self[start..]
            .iter()
            .take_while(|entry| entry.key().start() <= interval.end())
            .count();

        start..start + len
    }

    /// Replaces the entries at `range` by `pieces`, which stand for the same symbols or fewer, or fill the gaps between
    /// the entries around them.
    fn replace(&mut self, range: Range<usize>, pieces: Post<Interval>) -> Change {
        let old = &self[range.clone()];

        if *old == *pieces {
            return None;
        }

        let num_old = old.iter().map(|entry| entry.targets().len()).sum::<usize>();
        let difference = pieces.num_transitions().cast_signed() - num_old.cast_signed();
        let (start, len) = (range.start, pieces.len());
        self.entries.splice(range, pieces);

        Some(difference - self.join_ends(start, len))
    }

    /// Joins the `len` entries from `start` on with the entries around them if one key can stand for both, and returns
    /// how many transitions there are less.
    fn join_ends(&mut self, start: usize, len: usize) -> isize {
        // The later ones come first, as the others keep their places then.
        let num_joined = [start + len, start].map(|index| self.join_at(index));

        num_joined.iter().sum()
    }

    /// Joins the entry at `index` with the one before it if one key can stand for both, and returns how many
    /// transitions there are less.
    fn join_at(&mut self, index: usize) -> isize {
        let neighbours = index
            .checked_sub(1)
            .and_then(|start| self.entries_mut().get_mut(start..=index));

        let Some([entry, next]) = neighbours else {
            return 0;
        };

        let Some(key) = joined_key(entry, next) else {
            return 0;
        };

        entry.set_key(key);

        self.entries.remove(index).targets().len().cast_signed()
    }
}

/// The key that can stand for `entry` and for `next`, which follows it.
#[inline]
fn joined_key<K: Key>(entry: &Entry<K>, next: &Entry<K>) -> Option<K> {
    entry
        .key()
        .joined_with(next.key())
        .filter(|_| entry.targets() == next.targets())
}

impl<K: Key> Deref for Post<K> {
    type Target = [Entry<K>];

    #[inline]
    fn deref(&self) -> &[Entry<K>] {
        &self.entries
    }
}

impl<K: Key> Default for Post<K> {
    fn default() -> Post<K> {
        Post::new()
    }
}

impl<'a, K: Key> IntoIterator for &'a Post<K> {
    type Item = &'a Entry<K>;
    type IntoIter = slice::Iter<'a, Entry<K>>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

impl<K: Key> IntoIterator for Post<K> {
    type Item = Entry<K>;
    type IntoIter = vec::IntoIter<Entry<K>>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

/// Entries may come in any order, and those with equal keys are merged.
impl FromIterator<Entry> for Post {
    fn from_iter<I: IntoIterator<Item = Entry>>(entries: I) -> Post {
        let mut entries = entries
            .into_iter()
            .filter(|entry| !entry.targets().is_empty())
            .collect::<Vec<_>>();

        entries.sort_by_key(Entry::key);
        entries.dedup_by(|next, entry| {
            let is_same_key = next.key() == entry.key();

            if is_same_key {
                entry.extend_sorted(next.targets());
            }

            is_same_key
        });

        Post { entries }
    }
}

/// The entries may come in any order and overlap.
impl FromIterator<Entry<Interval>> for Post<Interval> {
    fn from_iter<I: IntoIterator<Item = Entry<Interval>>>(entries: I) -> Post<Interval> {
        let mut builder = IntervalPostBuilder::new();

        for entry in entries {
            builder.insert_all(entry.key(), entry.targets());
        }

        builder.build()
    }
}

impl Key for Symbol {
    type Rest = ();
    type Builder = PostUnion;
    type Walk<'a> = SymbolWalk<'a>;
    type Lookup<'a> = SymbolLookup<'a>;

    #[inline]
    fn first_symbol(self) -> Symbol {
        self
    }

    #[inline]
    fn last_symbol(self) -> Symbol {
        self
    }

    #[inline]
    fn from_parts(symbol: Symbol, (): ()) -> Symbol {
        symbol
    }

    #[inline]
    fn rest(self) {}

    #[inline]
    fn insert(post: &mut Post, symbol: Symbol, target: State) -> Change {
        match post.position(symbol) {
            Ok(index) => post.entries[index].insert(target).then_some(1),
            Err(index) => {
                post.insert_at(index, Entry::with_target(symbol, target));
                Some(1)
            }
        }
    }

    #[inline]
    fn merge(post: &mut Post, entry: Entry) -> Change {
        match post.position(entry.key()) {
            Ok(index) => post.add_targets(index, entry.targets()),
            Err(index) => {
                let num_new = entry.targets().len();
                post.insert_at(index, entry);

                Some(num_new.cast_signed())
            }
        }
    }

    fn remove(post: &mut Post, symbol: Symbol, target: State) -> Change {
        match post.position(symbol) {
            Ok(index) => post.remove_target(index, target),
            Err(_) => None,
        }
    }

    fn take(post: &mut Post, symbol: Symbol) -> Option<Entry> {
        post.position(symbol)
            .ok()
            .map(|index| post.entries.remove(index))
    }

    #[inline]
    fn append(post: &mut Post, max_len: usize, entries: impl IntoIterator<Item = Entry>) -> usize {
        // Most posts are written at once, and then they need no more room.
        if post.is_empty() {
            post.entries.reserve_exact(max_len);
        }

        let old = post.len();
        let entries = entries.into_iter();

        // `extend` is the faster one only where it knows the number of items.
        if entries.size_hint().1 == Some(entries.size_hint().0) {
            post.entries.extend(entries);
        } else {
            entries.for_each(|entry| post.entries.push(entry));
        }

        post.len() - old
    }

    #[inline]
    fn joined_with(self, _: Symbol) -> Option<Symbol> {
        None
    }

    #[inline]
    fn shared_with(self, _: Symbol) -> Symbol {
        self
    }

    #[inline]
    fn part_below(self, _: Symbol) -> Symbol {
        self
    }

    #[inline]
    fn part_from(self, _: Symbol) -> Symbol {
        self
    }

    #[inline]
    fn rest_after(self, _: Symbol) -> Option<Symbol> {
        None
    }

    #[inline]
    fn parts_in(self, symbols: Option<&[Symbol]>) -> impl Iterator<Item = Symbol> {
        symbols
            .is_none_or(|symbols| symbols.binary_search(&self).is_ok())
            .then_some(self)
            .into_iter()
    }

    #[inline]
    fn run_on_symbols<T, E>(
        nfa: &Nfa,
        symbols: Option<&[Symbol]>,
        algorithm: impl FnOnce(&Nfa, Option<&[Symbol]>) -> Result<(Nfa, T), E>,
    ) -> Result<(Nfa, T), E> {
        algorithm(nfa, symbols)
    }

    #[inline]
    fn max_shared(num_left: usize, num_right: usize) -> usize {
        num_left.min(num_right)
    }
}

impl Key for Interval {
    type Rest = Symbol;
    type Builder = IntervalPostBuilder;
    type Walk<'a> = IntervalWalk<'a>;
    type Lookup<'a> = IntervalLookup<'a>;

    #[inline]
    fn first_symbol(self) -> Symbol {
        self.start()
    }

    #[inline]
    fn last_symbol(self) -> Symbol {
        self.end()
    }

    #[inline]
    fn from_parts(start: Symbol, end: Symbol) -> Interval {
        Interval::between(start, end)
    }

    #[inline]
    fn rest(self) -> Symbol {
        self.end()
    }

    fn insert(post: &mut Post<Interval>, interval: Interval, target: State) -> Change {
        Interval::merge(post, Entry::with_target(interval, target))
    }

    fn merge(post: &mut Post<Interval>, entry: Entry<Interval>) -> Change {
        let interval = entry.key();

        if post
            .last()
            .is_none_or(|last| last.key().end() < interval.start())
        {
            let num_new = entry.targets().len().cast_signed();
            let num_entries = post.len();
            post.push(entry);

            let is_joined = post.len() == num_entries;

            return Some(if is_joined { 0 } else { num_new });
        }

        let overlapping = post.overlapping(interval);

        if overlapping.is_empty() {
            let num_new = entry.targets().len().cast_signed();
            post.insert_at(overlapping.start, entry);

            return Some(num_new - post.join_ends(overlapping.start, 1));
        }

        if post[overlapping.start].key() == interval {
            let num_new = post.add_targets(overlapping.start, entry.targets())?;
            return Some(num_new - post.join_ends(overlapping.start, 1));
        }

        let mut pieces = Post::with_capacity(2 * overlapping.len() + 1);
        // The part of the interval that is above the entries so far.
        let mut rest = Some(interval);

        for old in &post[overlapping.clone()] {
            let key = old.key();
            let Some(new) = rest else { break };

            if let Some(part) = key.below(new.start()) {
                pieces.push(old.with_key(part));
            }

            if let Some(part) = new.below(key.start()) {
                pieces.push(entry.with_key(part));
            }

            let mut united = old.with_key(key.shared_with(new));
            united.extend_sorted(entry.targets());
            pieces.push(united);

            if let Some(part) = key.above(new.end()) {
                pieces.push(old.with_key(part));
            }

            rest = new.above(key.end());
        }

        if let Some(part) = rest {
            pieces.push(entry.with_key(part));
        }

        post.replace(overlapping, pieces)
    }

    fn remove(post: &mut Post<Interval>, interval: Interval, target: State) -> Change {
        let overlapping = post.overlapping(interval);
        let has_target = |old: &Entry<Interval>| old.targets().binary_search(&target).is_ok();

        if !post[overlapping.clone()].iter().any(has_target) {
            return None;
        }

        if let [old] = &post[overlapping.clone()]
            && old.key().intersection(interval) == Some(old.key())
        {
            let difference = post.remove_target(overlapping.start, target)?;
            return Some(difference - post.join_ends(overlapping.start, 1));
        }

        let mut pieces = Post::with_capacity(2 * overlapping.len() + 1);

        for old in &post[overlapping.clone()] {
            let key = old.key();

            if !has_target(old) {
                pieces.push(old.clone());
                continue;
            }

            if let Some(part) = key.below(interval.start()) {
                pieces.push(old.with_key(part));
            }

            let mut others = old.with_key(key.shared_with(interval));
            others.remove(target);

            if !others.targets().is_empty() {
                pieces.push(others);
            }

            if let Some(part) = key.above(interval.end()) {
                pieces.push(old.with_key(part));
            }
        }

        post.replace(overlapping, pieces)
    }

    fn take(post: &mut Post<Interval>, symbol: Symbol) -> Option<Entry<Interval>> {
        let index = post.position(symbol).ok()?;
        let mut taken = post.entries.remove(index);

        let rest = [taken.key().below(symbol), taken.key().above(symbol)]
            .into_iter()
            .flatten()
            .map(|part| taken.with_key(part));

        post.entries.splice(index..index, rest);
        taken.set_key(symbol.into());

        Some(taken)
    }

    fn append(
        post: &mut Post<Interval>,
        max_len: usize,
        entries: impl IntoIterator<Item = Entry<Interval>>,
    ) -> usize {
        let num_entries = post.len();

        if post.is_empty() {
            post.reserve_exact(max_len);
        }

        for entry in entries {
            post.push(entry);
        }

        post.len() - num_entries
    }

    /// An interval that starts at `DONT_CARE` stays apart from the one before.
    #[inline]
    fn joined_with(self, next: Interval) -> Option<Interval> {
        if next.start() == Symbol::DONT_CARE {
            None
        } else {
            self.with_next(next)
        }
    }

    #[inline]
    fn shared_with(self, other: Interval) -> Interval {
        Interval::between(self.start().max(other.start()), self.end().min(other.end()))
    }

    #[inline]
    fn part_below(self, symbol: Symbol) -> Interval {
        Interval::between(
            self.start(),
            self.end().min(Symbol::new(symbol.value() - 1)),
        )
    }

    #[inline]
    fn part_from(self, symbol: Symbol) -> Interval {
        Interval::between(self.start().max(symbol), self.end())
    }

    #[inline]
    fn rest_after(self, part: Interval) -> Option<Interval> {
        self.above(part.end())
    }

    fn parts_in(self, symbols: Option<&[Interval]>) -> impl Iterator<Item = Interval> {
        let symbols = symbols.unwrap_or(&Interval::ALL);
        let start = symbols.partition_point(|symbols| symbols.end() < self.start());

        symbols[start..]
            .iter()
            .map_while(move |&symbols| self.intersection(symbols))
    }

    fn run_on_symbols<T, E>(
        nfa: &IntervalNfa,
        symbols: Option<&[Interval]>,
        algorithm: impl FnOnce(&Nfa, Option<&[Symbol]>) -> Result<(Nfa, T), E>,
    ) -> Result<(IntervalNfa, T), E> {
        run_on_classes(nfa, symbols, algorithm)
    }

    /// Each pair but the last one has the end of one of its keys.
    #[inline]
    fn max_shared(num_left: usize, num_right: usize) -> usize {
        (num_left + num_right).saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    /// Transitions to state 0 under the symbols.
    fn post(symbols: impl IntoIterator<Item = u32>) -> Post {
        let mut post = Post::new();
        for symbol in symbols {
            post.insert(symbol, 0);
        }

        post
    }

    #[test]
    fn remove_range() {
        for (range, left) in [
            (0..1, vec![1, 2, 3]),
            (1..3, vec![0, 3]),
            (4..4, vec![0, 1, 2, 3]),
        ] {
            let mut edited = post(0..4);
            edited.remove_range(range);
            assert_eq!(edited, post(left));
        }
    }

    #[test]
    fn remove_from_an_empty_entry() {
        let mut edited = post(0..2);
        edited.entries_mut()[0].remove(0);
        assert_eq!(edited.len(), 2);

        assert!(!edited.remove(0_u32, 0));
        assert_eq!(edited, post([1]));
    }

    #[test]
    fn taken_symbols() {
        let state = State::from(0);
        let symbols = [2, 3, 6, 7].map(Symbol::new);
        let mut post = Post::new();
        post.insert(Interval::between(symbols[0], symbols[3]), state);

        assert_eq!(post.take(Symbol::new(1)), None);

        for symbol in symbols {
            assert_eq!(
                post.take(symbol),
                Some(Entry::with_target(symbol.into(), state))
            );
            assert_eq!(post.take(symbol), None);
        }

        let rest = Interval::between(Symbol::new(4), Symbol::new(5));
        assert_eq!(*post, [Entry::with_target(rest, state)]);
    }

    fn states(range: impl IntoIterator<Item = u16>) -> Vec<State> {
        range.into_iter().map(State::from).collect()
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn size() {
        assert_eq!(size_of::<Entry>(), 16);
        assert_eq!(size_of::<Entry<Interval>>(), 24);
    }

    #[test]
    fn inline_then_block() {
        let mut entry = Entry::new(Symbol::new(7));
        assert_eq!(entry.targets(), []);

        for number in (0..50).rev() {
            assert!(entry.insert(number));
            assert!(!entry.insert(number));
        }

        assert_eq!(entry.targets(), states(0..50));
        assert_eq!(entry.key(), Symbol::new(7));
        assert_eq!(entry.clone(), entry);

        entry.filter_map(|state| {
            (state.index() % 2 == 0).then(|| State::from_index(state.index() / 2))
        });
        assert_eq!(entry.targets(), states(0..25));

        for number in 0..25 {
            assert!(entry.remove(number));
            assert!(!entry.remove(number));
        }

        assert_eq!(entry.targets(), []);
        assert!(entry.insert(3));
        assert_eq!(entry.targets(), states([3]));
    }

    #[test]
    fn equality() {
        let [a, b] = [1, 2].map(Symbol::new);
        let entry = Entry::with_target(a, 3);
        let mut shrunk = Entry::from_sorted(a, &states(0..9));
        shrunk.filter_map(|state| Some(state).filter(|&state| state == State::from(3)));

        assert_eq!(shrunk, entry);
        assert_ne!(entry, Entry::with_target(b, 3));
        assert_ne!(entry, Entry::with_target(a, 4));
    }

    fn random_operations(seed: u64) {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut entry = Entry::new(Symbol::new(1));
        let mut expected = BTreeSet::new();

        for _ in 0..200 {
            let state = State::from_index(rng.random_range(0..60));

            match rng.random_range(0..4) {
                0 => assert_eq!(entry.insert(state), expected.insert(state)),
                1 => assert_eq!(entry.remove(state), expected.remove(&state)),
                2 => {
                    let new = (0..rng.random_range(0..8))
                        .map(|_| State::from_index(rng.random_range(0..60)))
                        .collect::<BTreeSet<_>>();

                    let sorted = new.iter().copied().collect::<Vec<_>>();
                    let old = expected.len();
                    expected.extend(new);
                    assert_eq!(entry.extend_sorted(&sorted), expected.len() - old);
                }
                _ => {
                    let keep = |state: &State| !state.index().is_multiple_of(7);
                    entry.filter_map(|state| Some(state).filter(keep));
                    expected.retain(keep);
                }
            }

            assert!(entry.targets().iter().eq(&expected));
        }
    }

    #[test]
    fn against_a_tree_set() {
        for seed in 0..100 {
            random_operations(seed);
        }
    }
}
