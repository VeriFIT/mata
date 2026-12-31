//! Unions of sorted sets of states and of posts.
//!
//! A [`PostBuilder`] unites posts and makes them from single moves. For symbols this is [`PostUnion`], and for
//! intervals [`IntervalPostBuilder`], which cuts those that overlap.

use mata_types::collections::bits::{self, WORD_BITS};

use super::walk::KeyGroups;
use super::{Entry, Post};
use crate::{Interval, Key, State, Symbol};

/// States as bits, from the word of the least one on.
struct Marks<'a> {
    words: &'a mut [u64],
    /// The state of the first bit.
    first_state: usize,
}

impl Marks<'_> {
    /// Room in `words`, which are zeros, for the states from `least` to `greatest`, but none if it takes more words
    /// than there are states.
    fn new(
        words: &mut Vec<u64>,
        least: usize,
        greatest: usize,
        num_states: usize,
    ) -> Option<Marks<'_>> {
        let first_word = least / WORD_BITS;
        let num_words = greatest / WORD_BITS + 1 - first_word;

        if num_words > num_states {
            return None;
        }

        if words.len() < num_words {
            words.resize(num_words, 0);
        }

        Some(Marks {
            words: &mut words[..num_words],
            first_state: first_word * WORD_BITS,
        })
    }

    #[inline]
    fn insert(&mut self, states: &[State]) {
        for state in states {
            bits::insert(self.words, state.index() - self.first_state);
        }
    }

    /// Moves the states, sorted, to the end of `states`.
    fn drain_into(self, states: &mut Vec<State>) {
        bits::drain(self.words, |bit| {
            states.push(State::from_index(self.first_state + bit));
        });
    }
}

/// Unites sets of states and keeps its memory from one union to the next.
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct StateUnion {
    states: Vec<State>,
    /// Bits of states, zeros between two calls.
    words: Vec<u64>,
}

impl StateUnion {
    /// Fewer collected states are sorted without a look at their range.
    const MIN_RANGED: usize = 32;

    #[must_use]
    pub const fn new() -> StateUnion {
        StateUnion {
            states: Vec::new(),
            words: Vec::new(),
        }
    }

    /// The states of all `sets`, sorted and each of them once, as they have to be in every set.
    #[inline]
    pub fn unite<'a>(
        &'a mut self,
        mut sets: impl ExactSizeIterator<Item = &'a [State]> + Clone,
    ) -> &'a [State] {
        if sets.len() <= 1 {
            sets.next().unwrap_or_default()
        } else {
            self.unite_mut(sets)
        }
    }

    /// The same as [`unite`](StateUnion::unite), but the caller may change the states. The next call replaces them.
    #[inline]
    pub(crate) fn unite_mut<'a>(
        &mut self,
        mut sets: impl ExactSizeIterator<Item = &'a [State]> + Clone,
    ) -> &mut Vec<State> {
        self.states.clear();

        if sets.len() > 2 {
            self.gather(sets);
        } else if let Some(first) = sets.next() {
            match sets.next() {
                Some(second) => self.merge(first, second),
                None => self.states.extend_from_slice(first),
            }
        }

        &mut self.states
    }

    /// The given states, sorted and each of them once.
    pub fn collect(&mut self, states: impl Iterator<Item = State>) -> &[State] {
        self.states.clear();
        self.states.extend(states);

        if self.states.len() < StateUnion::MIN_RANGED {
            self.sort();
            return &self.states;
        }

        let (least, greatest) = self
            .states
            .iter()
            .fold((usize::MAX, 0), |(least, greatest), state| {
                (least.min(state.index()), greatest.max(state.index()))
            });

        if let Some(mut marks) = Marks::new(&mut self.words, least, greatest, self.states.len()) {
            marks.insert(&self.states);
            self.states.clear();
            marks.drain_into(&mut self.states);
        } else {
            self.sort();
        }

        &self.states
    }

    fn merge(&mut self, mut left: &[State], mut right: &[State]) {
        while let (Some((&first, after_first)), Some((&second, after_second))) =
            (left.split_first(), right.split_first())
        {
            self.states.push(first.min(second));

            if first <= second {
                left = after_first;
            }

            if second <= first {
                right = after_second;
            }
        }

        self.states.extend_from_slice(left);
        self.states.extend_from_slice(right);
    }

    /// This stays out of the loops over keys, which are inlined only while they are short.
    #[inline(never)]
    fn gather<'a>(&mut self, sets: impl Iterator<Item = &'a [State]> + Clone) {
        let mut num_states = 0;
        let mut least = usize::MAX;
        let mut greatest = 0;

        for set in sets.clone() {
            if let (Some(first), Some(last)) = (set.first(), set.last()) {
                num_states += set.len();
                least = least.min(first.index());
                greatest = greatest.max(last.index());
            }
        }

        if num_states == 0 {
            return;
        }

        if let Some(mut marks) = Marks::new(&mut self.words, least, greatest, num_states) {
            for set in sets {
                marks.insert(set);
            }

            marks.drain_into(&mut self.states);
        } else {
            self.states.extend(sets.flatten());
            self.sort();
        }
    }

    fn sort(&mut self) {
        self.states.sort_unstable();
        self.states.dedup();
    }
}

/// Builds posts and keeps its memory from one to the next.
pub trait PostBuilder<K: Key>: Default {
    /// The post with the given moves, which are sorted and may repeat.
    fn build_sorted(&mut self, moves: &[(K, State)]) -> Post<K>;

    /// Adds the transitions of all `others` to `post`.
    fn extend<'a>(&mut self, post: &mut Post<K>, others: impl Iterator<Item = &'a Post<K>> + Clone);
}

/// Unites posts and keeps its memory from one union to the next.
#[derive(Clone, Debug, Default)]
pub struct PostUnion {
    targets: StateUnion,
}

impl PostUnion {
    /// The transitions of all `posts` as one post.
    fn unite<'a>(&mut self, posts: impl Iterator<Item = &'a Post>) -> Post {
        let mut union = Post::new();
        let mut groups = KeyGroups::new();
        groups.start(posts);

        while let Some((key, entries)) = groups.next_group() {
            let targets = self
                .targets
                .unite(entries.iter().map(|entry| entry.targets()));

            if !targets.is_empty() {
                union.push(Entry::from_sorted(key, targets));
            }
        }

        union
    }
}

impl PostBuilder<Symbol> for PostUnion {
    #[inline]
    fn build_sorted(&mut self, moves: &[(Symbol, State)]) -> Post {
        Post::from_sorted_moves_with(moves, &mut self.targets.states)
    }

    fn extend<'a>(&mut self, post: &mut Post, others: impl Iterator<Item = &'a Post> + Clone) {
        let mut rest = others.clone().filter(|other| !other.is_empty());

        let Some(first) = rest.next() else {
            return;
        };

        if rest.next().is_none() {
            post.unite(first);
            return;
        }

        let union = self.unite(others);

        if post.is_empty() {
            *post = union;
        } else {
            post.unite(&union);
        }
    }
}

/// The targets of the moves whose intervals have the current symbol.
#[derive(Clone, Debug, Default)]
struct OpenTargets {
    /// The targets, sorted.
    targets: Vec<State>,
    /// The number of open moves to every state.
    num_moves: Vec<usize>,
}

impl OpenTargets {
    /// Makes room for targets up to `greatest`.
    fn reserve(&mut self, greatest: State) {
        if self.num_moves.len() <= greatest.index() {
            self.num_moves.resize(greatest.index() + 1, 0);
        }
    }

    #[inline]
    fn insert(&mut self, target: State) {
        let num_moves = &mut self.num_moves[target];
        *num_moves += 1;

        if *num_moves == 1 {
            let index = self.targets.partition_point(|&other| other < target);
            self.targets.insert(index, target);
        }
    }

    /// Removes one move to `target`, of which there is one.
    #[inline]
    fn remove(&mut self, target: State) {
        let num_moves = &mut self.num_moves[target];
        *num_moves -= 1;

        if *num_moves == 0 {
            let index = self.targets.partition_point(|&other| other < target);
            self.targets.remove(index);
        }
    }
}

/// Goes through moves from the first symbol of their intervals to the last one.
#[derive(Clone, Debug, Default)]
struct Sweep {
    /// The end and the target of every move, in the order of the ends.
    ends: Vec<(Symbol, State)>,
    open: OpenTargets,
    /// The targets of one entry.
    targets: Vec<State>,
}

impl Sweep {
    /// The post with the given moves, which are sorted and may repeat.
    fn post(&mut self, moves: &[(Interval, State)]) -> Post<Interval> {
        let has_overlap = moves
            .array_windows()
            .any(|&[(interval, _), (next, _)]| interval != next && next.start() <= interval.end());

        if has_overlap {
            self.cut(moves)
        } else {
            Post::from_sorted_moves_with(moves, &mut self.targets)
        }
    }

    /// Cuts the intervals of sorted moves wherever one of them starts or ends.
    fn cut(&mut self, moves: &[(Interval, State)]) -> Post<Interval> {
        self.ends.clear();
        self.ends.extend(
            moves
                .iter()
                .map(|&(interval, target)| (interval.end(), target)),
        );
        self.ends.sort_by_key(|&(end, _)| end);

        let greatest = moves.iter().map(|&(_, target)| target).max();
        self.open
            .reserve(greatest.expect("there are moves that overlap"));

        let mut post = Post::new();
        let mut starting = moves.iter().peekable();
        let mut ending = self.ends.iter().peekable();
        let mut start = Symbol::default();

        while let Some(&&(next_end, _)) = ending.peek() {
            if self.open.targets.is_empty()
                && let Some((interval, _)) = starting.peek()
            {
                start = interval.start();
            }

            while let Some(&(_, target)) =
                starting.next_if(|(interval, _)| interval.start() == start)
            {
                self.open.insert(target);
            }

            let mut end = next_end;

            if let Some((interval, _)) = starting.peek() {
                end = end.min(Symbol::new(interval.start().value() - 1));
            }

            post.push_targets(Interval::between(start, end), &self.open.targets);

            while let Some(&(_, target)) = ending.next_if(|&&(last, _)| last == end) {
                self.open.remove(target);
            }

            start = Symbol::new(end.value().saturating_add(1));
        }

        post
    }
}

/// Builds posts from intervals and targets in any order.
///
/// It keeps its memory from one post to the next, so one builder serves all states of an automaton. That includes a
/// number for every state up to the greatest target, once intervals overlap.
///
/// ```
/// use mata_core::delta::IntervalPostBuilder;
/// use mata_core::{Interval, State};
///
/// let mut builder = IntervalPostBuilder::new();
/// builder.insert(Interval::new('a', 'm')?, 0);
/// builder.insert(Interval::new('k', 'z')?, 1);
///
/// let post = builder.build();
/// let intervals = post.iter().map(|entry| entry.key()).collect::<Vec<_>>();
/// assert_eq!(intervals, [Interval::new('a', 'j')?, Interval::new('k', 'm')?, Interval::new('n', 'z')?]);
/// assert_eq!(post.targets('l'), [0, 1].map(State::from));
/// # Ok::<(), mata_core::IntervalError>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct IntervalPostBuilder {
    moves: Vec<(Interval, State)>,
    sweep: Sweep,
}

impl IntervalPostBuilder {
    /// A builder without transitions.
    #[must_use]
    pub fn new() -> IntervalPostBuilder {
        IntervalPostBuilder::default()
    }

    /// Adds the transitions under the symbols of `interval` to `target`.
    #[inline]
    pub fn insert(&mut self, interval: impl Into<Interval>, target: impl Into<State>) {
        self.moves.push((interval.into(), target.into()));
    }

    /// Adds the transitions under the symbols of `interval` to each of `targets`.
    pub fn insert_all(
        &mut self,
        interval: impl Into<Interval>,
        targets: impl IntoIterator<Item: Into<State>>,
    ) {
        let interval = interval.into();
        self.moves
            .extend(targets.into_iter().map(|target| (interval, target.into())));
    }

    /// Adds the transitions of `post`.
    pub fn insert_post(&mut self, post: &Post<Interval>) {
        for entry in post {
            self.insert_all(entry.key(), entry.targets());
        }
    }

    /// Whether there are no transitions.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }

    /// The post with the transitions added since the last one was built.
    pub fn build(&mut self) -> Post<Interval> {
        if let &[(interval, target)] = self.moves.as_slice() {
            self.moves.clear();
            return Post::from_entry(Entry::with_target(interval, target));
        }

        // The moves of every post in here are sorted, and this sort merges such runs.
        self.moves.sort_by_key(|&(interval, target)| {
            u128::from(interval.bounds()) << 64 | target.index() as u128
        });
        self.moves.dedup();
        let post = self.sweep.post(&self.moves);
        self.moves.clear();

        post
    }
}

impl PostBuilder<Interval> for IntervalPostBuilder {
    fn build_sorted(&mut self, moves: &[(Interval, State)]) -> Post<Interval> {
        self.sweep.post(moves)
    }

    fn extend<'a>(
        &mut self,
        post: &mut Post<Interval>,
        others: impl Iterator<Item = &'a Post<Interval>> + Clone,
    ) {
        let mut rest = others.filter(|other| !other.is_empty()).peekable();

        let Some(first) = rest.next() else {
            return;
        };

        if post.is_empty() && rest.peek().is_none() {
            post.clone_from(first);
            return;
        }

        self.insert_post(post);
        self.insert_post(first);
        rest.for_each(|other| self.insert_post(other));
        *post = self.build();
    }
}

impl Post<Interval> {
    /// Appends an entry with the given targets, see [`push`](Post::push).
    fn push_targets(&mut self, interval: Interval, targets: &[State]) {
        if let Some(last) = self.entries_mut().last_mut()
            && let Some(key) = last.key().joined_with(interval)
            && last.targets() == targets
        {
            last.set_key(key);
        } else {
            self.insert_at(self.len(), Entry::from_sorted(interval, targets));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    fn random_set(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> BTreeSet<State> {
        (0..rng.random_range(0..12))
            .map(|_| State::from_index(rng.random_range(0..num_states)))
            .collect()
    }

    #[test]
    fn states() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
        let mut union = StateUnion::new();

        // The states are close to each other or far apart.
        for num_states in [40, 1000, 1_000_000] {
            for _ in 0..200 {
                let sets = (0..rng.random_range(0..6))
                    .map(|_| random_set(&mut rng, num_states))
                    .collect::<Vec<_>>();

                let sorted = sets
                    .iter()
                    .map(|set| set.iter().copied().collect::<Vec<_>>())
                    .collect::<Vec<_>>();

                let expected = sets.iter().flatten().copied().collect::<BTreeSet<_>>();
                let sorted_sets = sorted.iter().map(Vec::as_slice);
                assert!(union.unite(sorted_sets.clone()).iter().eq(&expected));
                assert!(union.unite_mut(sorted_sets).iter().eq(&expected));

                let states = sorted.iter().rev().flatten().copied();
                assert!(union.collect(states).iter().eq(&expected));
                assert!(union.words.iter().all(|&word| word == 0));
            }
        }

        assert_eq!(union.unite([&[][..]; 3].into_iter()), []);
    }

    #[test]
    fn posts() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);
        let mut union = PostUnion::default();

        for _ in 0..500 {
            let moves = (0..rng.random_range(0..5))
                .map(|_| {
                    (0..rng.random_range(0..10))
                        .map(|_| {
                            let symbol = Symbol::new(rng.random_range(0..4));
                            (symbol, State::from(rng.random_range(0..200)))
                        })
                        .collect::<BTreeSet<_>>()
                })
                .collect::<Vec<_>>();

            let posts = moves
                .iter()
                .map(|moves| Post::from_sorted_moves(&moves.iter().copied().collect::<Vec<_>>()))
                .collect::<Vec<_>>();

            let expected = moves.iter().flatten().copied().collect::<BTreeSet<_>>();
            let mut united = posts.first().cloned().unwrap_or_default();
            union.extend(&mut united, posts.iter().skip(1));
            assert!(united.moves().eq(expected));
        }

        let mut without_targets = Post::new();
        without_targets.insert_at(0, Entry::new(Symbol::new(0)));
        assert!(union.unite([&without_targets; 2].into_iter()).is_empty());
    }
}
