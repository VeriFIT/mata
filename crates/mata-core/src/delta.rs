//! The transitions of an automaton.
//!
//! A [`Delta`] has a [`Post`] for each state, which is a sorted list of entries. An [`Entry`] is a symbol, or an
//! interval of them, with the [`Targets`] of the transitions under it. So the transitions of a state under one symbol
//! are found by their place, and those of a whole automaton are read in order.
//!
//! ```
//! use mata_core::{Delta, State};
//!
//! let mut delta: Delta = [(0, b'a', 1), (0, b'a', 2), (0, b'b', 0)].into();
//! assert!(delta.contains(0, b'a', 2));
//! assert_eq!(*delta[0][0].targets(), [1, 2].map(State::from));
//!
//! delta.remove(0, b'b', 0);
//! delta.insert(2, b'b', 2);
//! assert_eq!(delta, [(0, b'a', 1), (0, b'a', 2), (2, b'b', 2)].into());
//! ```

mod post;
mod targets;
mod union;
mod walk;

pub use post::{Entry, Post};
pub use targets::Targets;
pub(crate) use union::PostBuilder;
#[doc(hidden)]
pub use union::{IntervalPostBuilder, StateUnion};
pub use walk::Common;
#[doc(hidden)]
pub use walk::SetLookup;
pub(crate) use walk::{
    KeyGroups, SuccessorLookup, SuccessorWalk, near_partition_point, skip_below,
};

use std::collections::TryReserveError;
use std::hash::Hash;
use std::ops::Index;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fmt, iter};

use mata_types::collections::slices::{BucketSizes, Buckets};
use rustc_hash::FxHashSet;

use crate::{Automaton, Nfa, State, Symbol};

/// The transition `source --symbol--> target`.
///
/// In an automaton over intervals of symbols, `symbol` is an [`Interval`](crate::Interval).
//
// The C++ API reads the same bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(C)]
pub struct Transition<K = Symbol> {
    /// The state the transition leaves.
    pub source: State,
    /// The symbol it reads.
    pub symbol: K,
    /// The state it enters.
    pub target: State,
}

impl<K> Transition<K> {
    /// The transition `source --symbol--> target`.
    #[inline]
    #[must_use]
    pub fn new(source: impl Into<State>, symbol: K, target: impl Into<State>) -> Transition<K> {
        Transition {
            source: source.into(),
            symbol,
            target: target.into(),
        }
    }
}

/// For transitions written by hand, such as `(0, b'a', 1)`.
impl<K, P: Into<State>, S: Into<K>, Q: Into<State>> From<(P, S, Q)> for Transition<K> {
    #[inline]
    fn from((source, symbol, target): (P, S, Q)) -> Transition<K> {
        Transition::new(source, symbol.into(), target)
    }
}

/// Prints `q0 97 q1`, a transition line of the `.mata` format.
impl<K: fmt::Display> fmt::Display for Transition<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.source, self.symbol, self.target)
    }
}

/// How many transitions an edit of a post adds, or nothing if none came or went.
///
/// The number can be 0 after an edit, if a key stands for more or fewer symbols then.
type Change = Option<isize>;

/// What a transition is labelled with, a [`Symbol`] or an [`Interval`](crate::Interval) of symbols.
///
/// A key stands for all symbols from one to another. There are no other types of keys, as this trait cannot be
/// implemented outside of this crate.
//
// The hidden items are for the posts with this type of keys. Their types cannot be named outside.
pub trait Key:
    From<Symbol> + for<'a> From<&'a Self> + Copy + Ord + Hash + fmt::Debug + Send + Sync + 'static
{
    /// The first symbol that the key stands for.
    #[must_use]
    fn first_symbol(self) -> Symbol;

    /// The last symbol that the key stands for.
    #[must_use]
    fn last_symbol(self) -> Symbol;

    /// Whether the key stands for [`EPSILON`](Symbol::EPSILON), which is never in an interval with other symbols.
    #[inline]
    #[must_use]
    fn is_epsilon(self) -> bool {
        self.last_symbol().is_epsilon()
    }

    /// What a key consists of besides the first symbol.
    #[doc(hidden)]
    type Rest: Copy + Send + Sync + 'static;

    /// Builds posts.
    #[doc(hidden)]
    type Builder: PostBuilder<Self>;

    /// Goes through the transitions of sets of states.
    #[doc(hidden)]
    type Walk<'a>: SuccessorWalk<'a, Self>;

    /// Looks up the successors of sets of states.
    #[doc(hidden)]
    type Lookup<'a>: SuccessorLookup<'a, Self>;

    /// The key with this first symbol.
    #[doc(hidden)]
    fn from_parts(first_symbol: Symbol, rest: Self::Rest) -> Self;

    /// The key without the first symbol.
    #[doc(hidden)]
    fn rest(self) -> Self::Rest;

    /// The code of [`insert`](Post::insert) for this kind of keys.
    #[doc(hidden)]
    fn insert(post: &mut Post<Self>, key: Self, target: State) -> Change;

    /// The code of [`merge`](Post::merge) for this kind of keys. The entry has a target.
    #[doc(hidden)]
    fn merge(post: &mut Post<Self>, entry: Entry<Self>) -> Change;

    /// The code of [`remove`](Post::remove) for this kind of keys.
    #[doc(hidden)]
    fn remove(post: &mut Post<Self>, key: Self, target: State) -> Change;

    /// The code of [`take`](Post::take) for this kind of keys.
    #[doc(hidden)]
    fn take(post: &mut Post<Self>, symbol: Symbol) -> Option<Entry<Self>>;

    /// The code of [`append`](Post::append) for this kind of keys.
    #[doc(hidden)]
    fn append(
        post: &mut Post<Self>,
        max_len: usize,
        entries: impl IntoIterator<Item = Entry<Self>>,
    ) -> usize;

    /// The key for the symbols of this key and of `next`, which is above it, if there is one.
    #[doc(hidden)]
    fn joined_with(self, next: Self) -> Option<Self>;

    /// The symbols that are in this key and in `other`. There is one.
    #[doc(hidden)]
    #[must_use]
    fn shared_with(self, other: Self) -> Self;

    /// The symbols of this key below `symbol`. There is one.
    #[doc(hidden)]
    #[must_use]
    fn part_below(self, symbol: Symbol) -> Self;

    /// The symbols of this key from `symbol` on. There is one.
    #[doc(hidden)]
    #[must_use]
    fn part_from(self, symbol: Symbol) -> Self;

    /// The symbols of this key after its first `part`, if there are any.
    #[doc(hidden)]
    fn rest_after(self, part: Self) -> Option<Self>;

    /// The parts of this key that are in one of the sorted `symbols`, or the whole key if there are none.
    #[doc(hidden)]
    fn parts_in(self, symbols: Option<&[Self]>) -> impl Iterator<Item = Self>;

    /// Runs `algorithm`, which works on symbols, for the words of `automaton` over the sorted `symbols`.
    ///
    /// Over intervals, one symbol stands for a class of them there. The automaton in the result has the keys again.
    #[doc(hidden)]
    fn run_on_symbols<T, E>(
        automaton: &Automaton<Self>,
        symbols: Option<&[Self]>,
        algorithm: impl FnOnce(&Nfa, Option<&[Symbol]>) -> Result<(Nfa, T), E>,
    ) -> Result<(Automaton<Self>, T), E>;

    /// The most pairs of keys that share a symbol, with one of `num_left` keys and one of `num_right` others.
    #[doc(hidden)]
    fn max_shared(num_left: usize, num_right: usize) -> usize;
}

/// A number that is found when it is asked for and then kept until an edit forgets it.
#[derive(Debug)]
struct Cached(AtomicUsize);

impl Cached {
    /// Stands for a number that has to be found.
    const UNKNOWN: usize = usize::MAX;

    const fn new(number: usize) -> Cached {
        Cached(AtomicUsize::new(number))
    }

    const fn unknown() -> Cached {
        Cached::new(Cached::UNKNOWN)
    }

    fn get(&self) -> Option<usize> {
        let number = self.0.load(Ordering::Relaxed);
        (number != Cached::UNKNOWN).then_some(number)
    }

    fn get_or_init(&self, find: impl FnOnce() -> usize) -> usize {
        self.get().unwrap_or_else(|| {
            let number = find();
            // Threads that find it at the same time store the same number.
            self.0.store(number, Ordering::Relaxed);

            number
        })
    }

    /// The number if it is known, for an edit that says how it changes.
    #[inline]
    fn get_mut(&mut self) -> Option<&mut usize> {
        Some(self.0.get_mut()).filter(|number| **number != Cached::UNKNOWN)
    }

    #[inline]
    fn forget(&mut self) {
        *self = Cached::unknown();
    }
}

impl Clone for Cached {
    fn clone(&self) -> Cached {
        Cached::new(self.0.load(Ordering::Relaxed))
    }
}

/// The transitions of an automaton, a [`Post`] per state.
///
/// `delta[q]` is the post of the state `q`, empty for a state without one. A state gets a post when a transition from
/// it or to it is added, or by [`add_state`](crate::Automaton::add_state). All smaller states get one then too, 24
/// bytes each, so a number from outside needs a check before it becomes a state.
//
// The C++ API reads the posts.
#[repr(C)]
pub struct Delta<K: Key = Symbol> {
    posts: Vec<Post<K>>,
    num_transitions: Cached,
    /// 1 if every entry has one target, otherwise 0.
    has_unique_targets: Cached,
    used_keys: OnceLock<Vec<K>>,
}

impl Delta {
    /// No states and no transitions, with symbols as keys. [`Default`] gives the same for all keys.
    #[must_use]
    pub const fn new() -> Delta {
        Delta::empty()
    }
}

impl<K: Key> Delta<K> {
    const EMPTY_POST: &'static Post<K> = &Post::new();

    /// No states and no transitions.
    pub(crate) const fn empty() -> Delta<K> {
        Delta {
            posts: Vec::new(),
            num_transitions: Cached::new(0),
            has_unique_targets: Cached::unknown(),
            used_keys: OnceLock::new(),
        }
    }

    /// The states `0..num_states` and no transitions.
    ///
    /// # Panics
    ///
    /// If `num_states` is above [`MAX_STATES`](State::MAX_STATES).
    #[must_use]
    pub fn with_states(num_states: usize) -> Delta<K> {
        let mut delta = Delta::empty();
        delta.allocate(num_states);

        delta
    }

    /// The number of states with a post.
    #[inline]
    #[must_use]
    pub fn num_states(&self) -> usize {
        self.posts.len()
    }

    /// The number of transitions.
    #[must_use]
    pub fn num_transitions(&self) -> usize {
        self.num_transitions
            .get_or_init(|| self.posts.iter().map(Post::num_transitions).sum())
    }

    /// Whether there are no transitions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.num_transitions() == 0
    }

    /// Whether every state has at most one transition under each key.
    #[must_use]
    pub fn has_unique_targets(&self) -> bool {
        let is_unique = |post: &Post<K>| post.iter().all(|entry| entry.targets().len() == 1);
        let find = || self.posts.iter().all(is_unique);

        // C++ code may edit a post in place until it asks for the number of transitions, so no answer is kept before
        // that.
        if self.num_transitions.get().is_none() {
            return find();
        }

        self.has_unique_targets.get_or_init(|| usize::from(find())) != 0
    }

    /// The posts of the states `0..num_states`.
    #[inline]
    #[must_use]
    pub fn posts(&self) -> &[Post<K>] {
        &self.posts
    }

    /// The posts for edits, after which the transitions are counted anew.
    #[doc(hidden)]
    #[inline]
    pub fn posts_mut(&mut self) -> &mut [Post<K>] {
        self.forget_answers();
        self.num_transitions.forget();

        &mut self.posts
    }

    /// The post of `source` for edits, after which the transitions are counted anew.
    ///
    /// New targets get no post by such an edit, so the caller has to [`allocate`](Delta::allocate) those above all
    /// states.
    #[doc(hidden)]
    pub fn post_mut(&mut self, source: State) -> &mut Post<K> {
        self.allocate(source.index() + 1);
        &mut self.posts_mut()[source]
    }

    /// Every transition, sorted.
    pub fn transitions(&self) -> impl Iterator<Item = Transition<K>> + Clone + '_ {
        self.posts.iter().enumerate().flat_map(|(source, post)| {
            let source = State::from_index(source);

            post.moves()
                .map(move |(symbol, target)| Transition::new(source, symbol, target))
        })
    }

    /// Every transition that enters `target`, sorted.
    pub fn transitions_to(
        &self,
        target: impl Into<State>,
    ) -> impl Iterator<Item = Transition<K>> + '_ {
        let target = target.into();

        self.posts
            .iter()
            .enumerate()
            .flat_map(move |(source, post)| {
                post.iter()
                    .filter(move |entry| entry.targets().binary_search(&target).is_ok())
                    .map(move |entry| {
                        Transition::new(State::from_index(source), entry.key(), target)
                    })
            })
    }

    /// The keys of all transitions, sorted and each of them once.
    ///
    /// They are collected at the first call after a change.
    #[must_use]
    pub fn used_keys(&self) -> &[K] {
        self.used_keys.get_or_init(|| self.collect_used_keys())
    }

    /// Whether there is a transition from `source` under `symbol` to `target`.
    #[must_use]
    pub fn contains(
        &self,
        source: impl Into<State>,
        symbol: impl Into<Symbol>,
        target: impl Into<State>,
    ) -> bool {
        self[source].contains(symbol, target)
    }

    /// Adds a transition and the states it needs, and says whether it is new.
    #[inline]
    pub fn insert(
        &mut self,
        source: impl Into<State>,
        key: impl Into<K>,
        target: impl Into<State>,
    ) -> bool {
        let source = source.into();
        let target = target.into();
        self.allocate(source.max(target).index() + 1);
        let change = K::insert(&mut self.posts[source], key.into(), target);

        self.record(change)
    }

    /// Adds the transitions from `source` under the key of `entry` to its targets.
    pub fn insert_entry(&mut self, source: impl Into<State>, entry: Entry<K>) {
        let source = source.into();
        let Some(&last) = entry.targets().last() else {
            return;
        };

        self.allocate(source.max(last).index() + 1);
        let change = self.posts[source].merge(entry);
        self.record(change);
    }

    /// Removes a transition and says whether it was there. The states stay.
    pub fn remove(
        &mut self,
        source: impl Into<State>,
        key: impl Into<K>,
        target: impl Into<State>,
    ) -> bool {
        let Some(post) = self.posts.get_mut(source.into().index()) else {
            return false;
        };

        let change = K::remove(post, key.into(), target.into());

        self.record(change)
    }

    /// Follows an edit of a post, and says whether transitions came or went.
    #[inline]
    fn record(&mut self, change: Change) -> bool {
        self.forget_answers();

        if let Some(difference) = change
            && let Some(num_transitions) = self.num_transitions.get_mut()
        {
            *num_transitions = num_transitions.strict_add_signed(difference);
        }

        change.is_some()
    }

    /// Forgets what was asked before an edit, but for the number of transitions.
    #[inline]
    fn forget_answers(&mut self) {
        self.used_keys.take();
        self.has_unique_targets.forget();
    }

    /// Follows an edit that adds transitions.
    #[inline]
    fn record_added(&mut self, num_added: usize) {
        self.record(Some(num_added.cast_signed()));
    }

    /// Makes sure that the states `0..num_states` have a post.
    ///
    /// # Panics
    ///
    /// If `num_states` is above [`MAX_STATES`](State::MAX_STATES).
    #[doc(hidden)]
    #[inline]
    pub fn allocate(&mut self, num_states: usize) {
        if num_states > self.posts.len() {
            self.grow(num_states);
        }
    }

    fn grow(&mut self, num_states: usize) {
        State::assert_states(num_states);
        self.posts.resize_with(num_states, Post::new);
    }

    /// Makes room for the posts of `additional` more states.
    pub fn reserve(&mut self, additional: usize) {
        self.posts.reserve(additional);
    }

    /// Does the same as [`reserve`](Delta::reserve), but gives an error if the memory has no room for so many.
    ///
    /// # Errors
    ///
    /// The error of [`Vec::try_reserve`].
    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.posts.try_reserve(additional)
    }

    /// Removes all states and transitions.
    pub fn clear(&mut self) {
        self.posts.clear();
        self.forget_answers();
        self.num_transitions = Cached::new(0);
    }

    /// The transitions with the given posts, which have a post for each of their targets.
    pub(crate) fn from_posts(posts: Vec<Post<K>>) -> Delta<K> {
        State::assert_states(posts.len());

        Delta {
            posts,
            num_transitions: Cached::unknown(),
            has_unique_targets: Cached::unknown(),
            used_keys: OnceLock::new(),
        }
    }

    /// Adds transitions, each under a key of its own, to the end of the post of `source`, which has one already.
    ///
    /// There are at most `max_moves`, sorted and with keys above those in the post. The new targets need no post yet,
    /// but the caller adds one for each of them later.
    #[inline]
    pub(crate) fn append_moves(
        &mut self,
        source: State,
        max_moves: usize,
        moves: impl IntoIterator<Item = (K, State)>,
    ) {
        let entries = moves
            .into_iter()
            .map(|(key, target)| Entry::with_target(key, target));

        let num_added = self.posts[source].append(max_moves, entries);
        self.record_added(num_added);
    }

    /// Moves all of `moves` to the end of the post of `source`, which gets one if it has none.
    ///
    /// Apart from that, it is the same as [`append_moves`](Delta::append_moves).
    #[inline]
    pub(crate) fn append_all_moves(&mut self, source: State, moves: &mut Vec<(K, State)>) {
        self.allocate(source.index() + 1);

        if !moves.is_empty() {
            self.append_moves(source, moves.len(), moves.drain(..));
        }
    }

    /// Appends the post of a new state.
    ///
    /// Its targets need no post yet, but the caller adds one for each of them later.
    #[doc(hidden)]
    pub fn push(&mut self, post: Post<K>) {
        State::assert_states(self.posts.len() + 1);
        self.record_added(post.num_transitions());
        self.posts.push(post);
    }

    /// Does the same as [`push`](Delta::push) for each of `posts`, but checks the number of states only once, which is
    /// faster for long paths.
    pub(crate) fn push_all(&mut self, posts: impl ExactSizeIterator<Item = Post<K>>) {
        State::assert_states(self.posts.len() + posts.len());

        for post in posts {
            self.record_added(post.num_transitions());
            self.posts.push(post);
        }
    }

    /// Appends the states of `other`, whose state `q` becomes the state `offset + q`.
    ///
    /// # Panics
    ///
    /// If there are more than `offset` states before, or more than [`MAX_STATES`](State::MAX_STATES) afterwards.
    #[doc(hidden)]
    pub fn append_shifted(&mut self, mut other: Delta<K>, offset: usize) {
        assert!(
            self.num_states() <= offset,
            "the added states overlap those before them"
        );
        let num_states = offset.checked_add(other.num_states());
        assert!(num_states.is_some_and(State::can_number), "too many states");
        self.allocate(offset);
        self.record_added(other.num_transitions());

        for post in &mut other.posts {
            for entry in post.entries_mut() {
                entry.shift(offset);
            }
        }

        self.posts.append(&mut other.posts);
    }

    /// Removes the states for which `rename` returns nothing, with their transitions, and renames the others.
    ///
    /// The posts that stay move together in their old order, so `rename` has to return 0, 1, 2 and so on for them.
    #[doc(hidden)]
    pub fn rename(&mut self, rename: impl Fn(State) -> Option<State>) {
        self.forget_answers();
        self.num_transitions.forget();
        let mut kept = 0;

        for source in 0..self.posts.len() {
            if rename(State::from_index(source)).is_some() {
                self.posts[source].filter_map_targets(&rename);
                self.posts.swap(kept, source);
                kept += 1;
            }
        }

        self.posts.truncate(kept);
    }

    /// Removes the keys without targets, which only the C++ API can store.
    #[doc(hidden)]
    pub fn drop_empty_entries(&mut self) {
        self.posts_mut()
            .iter_mut()
            .for_each(Post::drop_empty_entries);
    }

    /// Removes the states after the last one that a transition leaves or enters.
    #[doc(hidden)]
    pub fn drop_unused_states(&mut self) {
        if self.posts.last().is_none_or(|post| !post.is_empty()) {
            return;
        }

        let num_sources = self
            .posts
            .iter()
            .rposition(|post| !post.is_empty())
            .map_or(0, |source| source + 1);

        let num_used = num_sources.max(self.num_states_with_targets());
        self.posts.resize_with(num_used, Post::new);
    }

    /// The number of states up to the largest one that a transition enters.
    //
    // The C++ API can add transitions to states without a post.
    fn num_states_with_targets(&self) -> usize {
        self.posts
            .iter()
            .flat_map(|post| post.iter())
            .filter_map(|entry| entry.targets().last())
            .max()
            .map_or(0, |target| target.index() + 1)
    }

    /// Every transition turned around, on at least `num_states` states.
    #[doc(hidden)]
    #[must_use]
    pub fn reverted(&self, num_states: usize) -> Delta<K> {
        let num_states = num_states
            .max(self.num_states())
            .max(self.num_states_with_targets());

        let mut moves = self.incoming(num_states);
        let mut reverted = Delta::empty();
        reverted.reserve(num_states);
        let mut builder = K::Builder::default();

        for state in 0..moves.num_buckets() {
            let moves = moves.get_mut(state);
            // The sources of a symbol are in order already, and a stable sort keeps them so.
            moves.sort_by_key(|&(symbol, _)| symbol);
            reverted.push(builder.build_sorted(moves));
        }

        reverted
    }

    /// The key and the source of the transitions into each of `num_states` states, in the order of the sources.
    pub(crate) fn incoming(&self, num_states: usize) -> Buckets<(K, State)> {
        let mut sizes = BucketSizes::new(num_states);
        self.transitions()
            .for_each(|t| sizes.count(t.target.index()));

        let mut moves = sizes.into_buckets((Symbol::EPSILON.into(), State::default()));
        self.transitions()
            .for_each(|t| moves.push(t.target.index(), (t.symbol, t.source)));

        moves
    }

    /// All keys of the entries, sorted.
    fn collect_used_keys(&self) -> Vec<K> {
        let keys = self
            .posts
            .iter()
            .flat_map(|post| post.iter())
            .map(Entry::key)
            .collect::<FxHashSet<_>>();

        let mut keys = keys.into_iter().collect::<Vec<_>>();
        keys.sort_unstable();

        keys
    }

    fn insert_all(&mut self, mut transitions: Vec<Transition<K>>) {
        if self.is_empty() {
            self.build(&transitions);
            return;
        }

        transitions.sort_unstable();
        transitions.dedup();

        for run in transitions.chunk_by(|a, b| a.source == b.source && a.symbol == b.symbol) {
            let mut entry = Entry::with_capacity(run[0].symbol, run.len());

            for transition in run {
                entry.push(transition.target);
            }

            self.insert_entry(run[0].source, entry);
        }
    }

    /// Adds many transitions to none, and keeps the states.
    ///
    /// The transitions are put into buckets by source, so only the few of each source have to be sorted.
    fn build(&mut self, transitions: &[Transition<K>]) {
        let Some(num_sources) = transitions.iter().map(|t| t.source.index() + 1).max() else {
            return;
        };

        let num_states = transitions
            .iter()
            .map(|t| t.target.index() + 1)
            .fold(self.num_states().max(num_sources), usize::max);

        State::assert_states(num_states);
        self.clear();
        self.reserve(num_states);

        let moves = transitions
            .iter()
            .map(|t| (t.source.index(), (t.symbol, t.target)));

        let mut moves = Buckets::from_items(num_sources, moves);
        let mut builder = K::Builder::default();

        for source in 0..moves.num_buckets() {
            let moves = moves.get_mut(source);
            moves.sort_unstable();
            self.push(builder.build_sorted(moves));
        }

        self.allocate(num_states);
    }
}

impl<K: Key, S: Into<State>> Index<S> for Delta<K> {
    type Output = Post<K>;

    #[inline]
    fn index(&self, state: S) -> &Post<K> {
        self.posts
            .get(state.into().index())
            .unwrap_or(Self::EMPTY_POST)
    }
}

impl<K: Key> Default for Delta<K> {
    fn default() -> Delta<K> {
        Delta::empty()
    }
}

impl<K: Key> Clone for Delta<K> {
    fn clone(&self) -> Delta<K> {
        Delta {
            posts: self.posts.clone(),
            num_transitions: self.num_transitions.clone(),
            has_unique_targets: self.has_unique_targets.clone(),
            used_keys: OnceLock::new(),
        }
    }
}

/// Two of them are equal if they have the same transitions, whatever their numbers of states are.
impl<K: Key> PartialEq for Delta<K> {
    fn eq(&self, other: &Delta<K>) -> bool {
        let shared = self.num_states().min(other.num_states());

        self.posts[..shared] == other.posts[..shared]
            && self.posts[shared..].iter().all(|post| post.is_empty())
            && other.posts[shared..].iter().all(|post| post.is_empty())
    }
}

impl<K: Key> Eq for Delta<K> {}

impl<K: Key> fmt::Debug for Delta<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Delta")
            .field("num_states", &self.num_states())
            .field("posts", &self.posts)
            .finish_non_exhaustive()
    }
}

/// The transitions may come in any order and more than once.
impl<K: Key, T: Into<Transition<K>>> Extend<T> for Delta<K> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, transitions: I) {
        self.insert_all(transitions.into_iter().map(Into::into).collect());
    }
}

impl<K: Key, T: Into<Transition<K>>> FromIterator<T> for Delta<K> {
    fn from_iter<I: IntoIterator<Item = T>>(transitions: I) -> Delta<K> {
        let mut delta = Delta::empty();
        delta.extend(transitions);

        delta
    }
}

/// For transitions written by hand, such as `[(0, b'a', 1), (1, b'b', 0)]`.
impl<K: Key, T: Into<Transition<K>>, const N: usize> From<[T; N]> for Delta<K> {
    fn from(transitions: [T; N]) -> Delta<K> {
        transitions.into_iter().collect()
    }
}

/// The symbols of `keys` in increasing order and each of them once.
pub(crate) fn in_order<K: Key>(keys: impl IntoIterator<Item: Into<K>>) -> Vec<K> {
    let mut keys = keys.into_iter().map(Into::into).collect::<Vec<K>>();

    if keys.is_sorted_by(|a, b| a.last_symbol() < b.first_symbol()) {
        return keys;
    }

    keys.sort_unstable();
    let mut ordered = Vec::<K>::with_capacity(keys.len());

    for key in keys {
        let new = match ordered.last() {
            Some(&last) if last.last_symbol() >= key.first_symbol() => key.rest_after(last),
            _ => Some(key),
        };

        ordered.extend(new);
    }

    ordered
}

/// The parts of `keys` that share no symbol with `others`. Both are in increasing order, and no two of them share a
/// symbol.
pub(crate) fn difference<K: Key>(
    keys: impl IntoIterator<Item = K>,
    others: impl IntoIterator<Item = K>,
) -> impl Iterator<Item = K> {
    let mut keys = keys.into_iter();
    let mut others = others.into_iter().peekable();
    let mut rest = None;

    iter::from_fn(move || {
        loop {
            let key = rest.take().or_else(|| keys.next())?;
            while others
                .next_if(|other| other.last_symbol() < key.first_symbol())
                .is_some()
            {}

            let Some(other) = others
                .peek()
                .filter(|other| other.first_symbol() <= key.last_symbol())
            else {
                return Some(key);
            };

            rest = key.rest_after(*other);

            if key.first_symbol() < other.first_symbol() {
                return Some(key.part_below(other.first_symbol()));
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_posts() {
        let mut delta = Delta::new();
        let [p, q] = [0, 1].map(State::from);
        let [a, b] = [0, 1].map(Symbol::new);
        delta.insert(p, a, q);
        delta.insert(q, b, q);
        assert_eq!(delta.used_keys(), [a, b]);
        assert_eq!(delta.num_transitions(), 2);

        delta.posts_mut()[p] = Post::new();
        assert_eq!(delta.used_keys(), [b]);
        assert_eq!(delta.num_transitions(), 1);
    }

    /// Are the stored counts and keys those of the posts?
    fn is_up_to_date(delta: &Delta) -> bool {
        let fresh = Delta::from_posts(delta.posts.clone());

        delta.used_keys() == fresh.used_keys()
            && delta.num_transitions() == fresh.num_transitions()
            && delta.has_unique_targets() == fresh.has_unique_targets()
    }

    #[test]
    fn caches_after_edits() {
        let [p, q] = [0, 1].map(State::from);
        let keys = [0, 1, 2, 3].map(Symbol::new);
        let post = |key, target| Post::from_entry(Entry::with_target(key, target));

        let mut delta = Delta::new();
        assert!(is_up_to_date(&delta));
        delta.push(post(keys[1], q));
        assert!(is_up_to_date(&delta));

        // A second target under the same key comes and goes.
        delta.insert(p, keys[1], p);
        assert!(is_up_to_date(&delta));
        delta.remove(p, keys[1], p);
        assert!(is_up_to_date(&delta));

        delta.push_all([post(keys[2], p)].into_iter());
        assert!(is_up_to_date(&delta));
        delta.append_moves(q, 1, [(keys[3], q)]);
        assert!(is_up_to_date(&delta));
        delta.append_shifted(Delta::from_posts(vec![post(keys[0], p)]), 2);
        assert!(is_up_to_date(&delta));
        assert_eq!(delta.used_keys(), keys);

        delta.rename(|state| state.index().checked_sub(1).map(State::from_index));
        assert!(is_up_to_date(&delta));
        assert_eq!(delta.used_keys(), [keys[0], keys[3]]);
        delta.clear();
        assert!(is_up_to_date(&delta));
    }

    /// Only edits of a single post can leave an entry without targets.
    #[test]
    fn removal_from_empty_entry() {
        let state = State::from(0);
        let symbol = Symbol::new(0);

        let mut delta = Delta::new();
        delta.post_mut(state).insert_at(0, Entry::new(symbol));
        assert_eq!(delta.used_keys(), [symbol]);

        assert!(!delta.remove(state, symbol, state));
        assert!(is_up_to_date(&delta));
        assert_eq!(delta.used_keys(), []);
    }
}
