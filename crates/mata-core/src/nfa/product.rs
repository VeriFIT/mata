//! Products of two automata, and the search for a word that both accept.
//!
//! A state of a product stands for a pair of states. Both searches start with the pairs of initial states and go
//! depth-first. Entries with a common key lead to all pairs of their targets. A transition that reads nothing moves one
//! automaton while the other one stays. [`ProductBuilder`] keeps all pairs that it reaches. [`CommonWordSearch`] builds
//! no automaton and stops at the first pair of final states.

use std::ops::ControlFlow;

use fixedbitset::FixedBitSet;
use mata_types::collections::pair_table::PairTable;
use rustc_hash::FxHashSet;

use super::Epsilon;
use super::search::{Step, word_to};
use crate::delta::{Common, Entry, Post};
use crate::{
    Automaton, Delta, Key, LimitExceeded, Limits, Nfa, Run, SparseSet, State, Symbol, Word,
};

/// An automaton or a transducer whose states stand for pairs of states of two other ones.
#[derive(Clone, Debug)]
pub struct Product<A> {
    /// The automaton itself.
    pub automaton: A,
    /// The pair of states that each state stands for.
    pub pairs: Vec<(State, State)>,
}

/// The product while it is built.
struct ProductBuilder<'a, K: Key, F> {
    left: &'a Automaton<K>,
    right: &'a Automaton<K>,
    first_epsilon: Option<Symbol>,
    is_final: F,
    most_states: usize,
    states: PairTable,
    pairs: Vec<(State, State)>,
    /// The posts of all states, empty for a state on the stack.
    posts: Vec<Post<K>>,
    finals: SparseSet,
    stack: Vec<State>,
    targets: Vec<State>,
}

impl<'a, K: Key, F: Fn(State, State) -> bool> ProductBuilder<'a, K, F> {
    fn new(
        left: &'a Automaton<K>,
        right: &'a Automaton<K>,
        epsilon: Epsilon,
        most_states: usize,
        is_final: F,
    ) -> ProductBuilder<'a, K, F> {
        ProductBuilder {
            left,
            right,
            first_epsilon: epsilon.first(),
            is_final,
            most_states,
            states: PairTable::new(left.num_states(), right.num_states()),
            pairs: Vec::new(),
            posts: Vec::new(),
            finals: SparseSet::new(),
            stack: Vec::new(),
            targets: Vec::new(),
        }
    }

    /// The product, or a part of it with more states than `most_states`.
    fn build(mut self) -> Product<Automaton<K>> {
        let mut initial = SparseSet::new();

        for &left in &self.left.initial {
            if self.is_too_large() {
                break;
            }

            for &right in &self.right.initial {
                initial.insert(self.state_of(left, right));
            }
        }

        while !self.is_too_large()
            && let Some(state) = self.stack.pop()
        {
            self.posts[state] = self.post_of(state);
        }

        Product {
            automaton: Automaton {
                delta: Delta::from_posts(self.posts),
                initial,
                finals: self.finals,
            },
            pairs: self.pairs,
        }
    }

    /// The transitions of a state. Pairs that were not reached before become new states.
    fn post_of(&mut self, state: State) -> Post<K> {
        let first_epsilon = self.first_epsilon;
        let (left, right) = self.pairs[state];

        let [left_letters, left_epsilons] = split_epsilons(&self.left.delta[left], first_epsilon);
        let [right_letters, right_epsilons] =
            split_epsilons(&self.right.delta[right], first_epsilon);

        let max_entries = K::max_shared(left_letters.len(), right_letters.len())
            + left_epsilons.len()
            + right_epsilons.len();
        let mut post = Post::with_capacity(max_entries);

        for (left, right) in Common::new(left_letters, right_letters) {
            let key = letters(left.key().shared_with(right.key()), first_epsilon);

            if let (Some(left), Some(right)) = (left.single_target(), right.single_target()) {
                let target = self.state_of(left, right);
                post.push(Entry::with_target(key, target));
            } else {
                let entry = self.entry(key, left.targets(), right.targets());

                // Both posts can have an entry without targets.
                if !entry.targets().is_empty() {
                    post.push(entry);
                }
            }
        }

        for left in left_epsilons {
            let key = epsilons(left.key(), first_epsilon);
            post.merge(self.entry(key, left.targets(), &[right]));
        }

        // Both automata can have transitions under the same symbol here.
        for right in right_epsilons {
            let key = epsilons(right.key(), first_epsilon);
            post.merge(self.entry(key, &[left], right.targets()));
        }

        if post.len() < max_entries / 2 {
            post.shrink_to_fit();
        }

        post
    }

    /// The transitions under `key` to all pairs of a left and a right state.
    fn entry(&mut self, key: K, left: &[State], right: &[State]) -> Entry<K> {
        self.targets.clear();

        for &left in left {
            if self.is_too_large() {
                break;
            }

            for &right in right {
                let target = self.state_of(left, right);
                self.targets.push(target);
            }
        }

        self.targets.sort_unstable();

        Entry::from_sorted(key, &self.targets)
    }

    /// Whether there are too many states already, so that nobody needs the rest.
    #[inline]
    fn is_too_large(&self) -> bool {
        self.pairs.len() > self.most_states
    }

    /// The state for a pair, a new one if the pair has none.
    #[inline]
    fn state_of(&mut self, left: State, right: State) -> State {
        self.states
            .get(left, right)
            .unwrap_or_else(|| self.add_state(left, right))
    }

    #[inline]
    fn add_state(&mut self, left: State, right: State) -> State {
        let state = State::from_index(self.pairs.len());
        self.states.insert(left, right, state);
        self.pairs.push((left, right));
        self.posts.push(Post::new());
        self.stack.push(state);

        if (self.is_final)(left, right) {
            self.finals.insert(state);
        }

        state
    }
}

impl<K: Key> Automaton<K> {
    /// The product of the two automata, with the pairs of states that they can reach together.
    ///
    /// A pair is final if `is_final` holds for it. The two automata read every symbol together. A transition that reads
    /// nothing moves only one of them, and the product has it too.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // All words over a, and those of even length.
    /// let all = Nfa::universal(b"a");
    /// let even = Nfa {
    ///     delta: [(0, b'a', 1), (1, b'a', 0)].into(),
    ///     initial: [0].into(),
    ///     finals: [0].into(),
    /// };
    ///
    /// let odd = all.product(&even, |_, right| !even.finals.contains(right));
    /// assert!(odd.automaton.accepts(b"a"));
    /// assert!(!odd.automaton.accepts(b"aa"));
    /// assert_eq!(odd.pairs.len(), odd.automaton.num_states());
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn product(
        &self,
        other: &Automaton<K>,
        is_final: impl Fn(State, State) -> bool,
    ) -> Product<Automaton<K>> {
        self.product_with(other, Epsilon::default(), is_final)
    }

    /// Does the same as [`product`](Automaton::product), where `epsilon` says which transitions read nothing.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn product_with(
        &self,
        other: &Automaton<K>,
        epsilon: Epsilon,
        is_final: impl Fn(State, State) -> bool,
    ) -> Product<Automaton<K>> {
        Limits::unlimited(|limits| self.product_limited(other, epsilon, limits, is_final))
    }

    /// Does the same as [`product`](Automaton::product), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn product_within(
        &self,
        other: &Automaton<K>,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Automaton<K>>, LimitExceeded> {
        self.product_limited(other, Epsilon::default(), limits, is_final)
    }

    fn product_limited(
        &self,
        other: &Automaton<K>,
        epsilon: Epsilon,
        limits: &Limits,
        is_final: impl Fn(State, State) -> bool,
    ) -> Result<Product<Automaton<K>>, LimitExceeded> {
        let num_initial = self.initial.len().saturating_mul(other.initial.len());
        let most_states = limits.most_states(num_initial);
        let product = ProductBuilder::new(self, other, epsilon, most_states, is_final).build();
        product.automaton.check_limits(limits)?;

        Ok(product)
    }

    /// An automaton for the words that both automata accept, as a [`product`](Automaton::product) whose final states
    /// are pairs of final states.
    ///
    /// If one automaton has no initial or no final states, the result has no states.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let [a, b, c] = [b"a", b"b", b"c"].map(|word| Nfa::from_word(word));
    /// let [left, right] = [&a | &b, &b | &c];
    ///
    /// let product = left.intersection(&right);
    /// assert!(product.automaton.is_equivalent_to(&b));
    ///
    /// // The operator gives the automaton alone.
    /// assert!((&left & &right).is_identical(&product.automaton));
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn intersection(&self, other: &Automaton<K>) -> Product<Automaton<K>> {
        self.intersection_with(other, Epsilon::default())
    }

    /// Does the same as [`intersection`](Automaton::intersection), where `epsilon` says which transitions read nothing.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn intersection_with(
        &self,
        other: &Automaton<K>,
        epsilon: Epsilon,
    ) -> Product<Automaton<K>> {
        Limits::unlimited(|limits| self.intersection_limited(other, epsilon, limits))
    }

    /// Does the same as [`intersection`](Automaton::intersection), but gives up if the result exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn intersection_within(
        &self,
        other: &Automaton<K>,
        limits: &Limits,
    ) -> Result<Product<Automaton<K>>, LimitExceeded> {
        self.intersection_limited(other, Epsilon::default(), limits)
    }

    fn intersection_limited(
        &self,
        other: &Automaton<K>,
        epsilon: Epsilon,
        limits: &Limits,
    ) -> Result<Product<Automaton<K>>, LimitExceeded> {
        let has_no_word =
            |automaton: &Automaton<K>| automaton.initial.is_empty() || automaton.finals.is_empty();

        if has_no_word(self) || has_no_word(other) {
            return Ok(Product {
                automaton: Automaton::new(),
                pairs: Vec::new(),
            });
        }

        self.product_limited(other, epsilon, limits, |left, right| {
            self.finals.contains(left) && other.finals.contains(right)
        })
    }
}

/// A set of pairs of states.
enum VisitedPairs {
    /// A bit per pair, which is faster but takes memory for all pairs.
    Bits {
        pairs: FixedBitSet,
        num_rows: usize,
        num_columns: usize,
    },
    Hashed(FxHashSet<(State, State)>),
}

impl VisitedPairs {
    /// The most bits, which take 64 KiB.
    const MAX_BITS: usize = 1 << 19;

    fn new(num_rows: usize, num_columns: usize) -> VisitedPairs {
        num_rows
            .checked_mul(num_columns)
            .filter(|&num_pairs| num_pairs <= Self::MAX_BITS)
            .map_or_else(
                || VisitedPairs::Hashed(FxHashSet::default()),
                |num_pairs| VisitedPairs::Bits {
                    pairs: FixedBitSet::with_capacity(num_pairs),
                    num_rows,
                    num_columns,
                },
            )
    }

    /// Adds a pair and says whether it is new and may lead to others.
    #[inline]
    fn insert(&mut self, left: State, right: State) -> bool {
        match self {
            VisitedPairs::Bits {
                pairs,
                num_rows,
                num_columns,
            } => {
                // The C++ API can add targets past the last state, which have no bit and no transitions.
                left.index() < *num_rows
                    && right.index() < *num_columns
                    && !pairs.put(left.index() * *num_columns + right.index())
            }
            VisitedPairs::Hashed(pairs) => pairs.insert((left, right)),
        }
    }
}

/// The number of a visited pair in the order of the visits.
type PairNumber = State;

/// A depth-first search for a pair of final states that two automata can reach together.
struct CommonWordSearch<'a, K: Key> {
    left: &'a Automaton<K>,
    right: &'a Automaton<K>,
    first_epsilon: Option<Symbol>,
    visited: VisitedPairs,
    /// The step to each visited pair, if a word is asked for.
    steps: Option<Vec<Step<PairNumber>>>,
    /// The visited pairs whose successors have not been visited yet.
    stack: Vec<(State, State, PairNumber)>,
}

impl<'a, K: Key> CommonWordSearch<'a, K> {
    fn new(
        left: &'a Automaton<K>,
        right: &'a Automaton<K>,
        first_epsilon: Option<Symbol>,
        steps: Option<Vec<Step<PairNumber>>>,
    ) -> CommonWordSearch<'a, K> {
        CommonWordSearch {
            left,
            right,
            first_epsilon,
            visited: VisitedPairs::new(left.num_states(), right.num_states()),
            steps,
            stack: Vec::new(),
        }
    }

    /// Breaks at the first pair of final states.
    fn run(&mut self) -> ControlFlow<PairNumber> {
        for &left in &self.left.initial {
            for &right in &self.right.initial {
                self.visit(left, right, Step::root(self.next_number()))?;
            }
        }

        while let Some((left, right, number)) = self.stack.pop() {
            self.expand(left, right, number)?;
        }

        ControlFlow::Continue(())
    }

    /// Visits the pairs after the one with the given number.
    fn expand(&mut self, left: State, right: State, number: PairNumber) -> ControlFlow<PairNumber> {
        let first_epsilon = self.first_epsilon;

        let [left_letters, left_epsilons] = split_epsilons(&self.left.delta[left], first_epsilon);
        let [right_letters, right_epsilons] =
            split_epsilons(&self.right.delta[right], first_epsilon);

        for (left, right) in Common::new(left_letters, right_letters) {
            let key = left.key().shared_with(right.key());
            self.visit_all(left.targets(), right.targets(), number, key)?;
        }

        for left in left_epsilons {
            let key = epsilons(left.key(), first_epsilon);
            self.visit_all(left.targets(), &[right], number, key)?;
        }

        for right in right_epsilons {
            let key = epsilons(right.key(), first_epsilon);
            self.visit_all(&[left], right.targets(), number, key)?;
        }

        ControlFlow::Continue(())
    }

    /// Visits all pairs of a left and a right state, to which transitions under `key` lead.
    fn visit_all(
        &mut self,
        left: &[State],
        right: &[State],
        parent: PairNumber,
        key: K,
    ) -> ControlFlow<PairNumber> {
        let symbol = key.first_symbol();

        for &left in left {
            for &right in right {
                self.visit(left, right, Step { parent, symbol })?;
            }
        }

        ControlFlow::Continue(())
    }

    /// Adds a pair to the search if it is new, and breaks with its number if it is a pair of final states.
    fn visit(
        &mut self,
        left: State,
        right: State,
        step: Step<PairNumber>,
    ) -> ControlFlow<PairNumber> {
        if !self.visited.insert(left, right) {
            return ControlFlow::Continue(());
        }

        let number = self.next_number();
        self.stack.push((left, right, number));

        if let Some(steps) = &mut self.steps {
            steps.push(step);
        }

        if self.left.finals.contains(left) && self.right.finals.contains(right) {
            ControlFlow::Break(number)
        } else {
            ControlFlow::Continue(())
        }
    }

    /// The number of the next new pair. Without steps, the pairs have none.
    fn next_number(&self) -> PairNumber {
        self.steps.as_ref().map_or(PairNumber::default(), |steps| {
            PairNumber::from_index(steps.len())
        })
    }
}

impl<K: Key> Automaton<K> {
    /// Whether no word is accepted by both automata.
    #[must_use]
    pub fn is_disjoint_from(&self, other: &Automaton<K>) -> bool {
        self.is_disjoint_from_with(other, Epsilon::default())
    }

    /// Does the same as [`is_disjoint_from`](Automaton::is_disjoint_from), where `epsilon` says which transitions read
    /// nothing.
    #[must_use]
    pub fn is_disjoint_from_with(&self, other: &Automaton<K>, epsilon: Epsilon) -> bool {
        CommonWordSearch::new(self, other, epsilon.first(), None)
            .run()
            .is_continue()
    }

    /// A word that both automata accept, or `None` if there is no such word. It need not be a shortest one.
    ///
    /// It has no symbols that stand for nothing. Of the symbols that two intervals have in common, it has the first
    /// one.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let mut left = Nfa::new();
    /// left.delta.insert(0, 'a', 0);
    /// left.delta.insert(0, 'b', 1);
    /// left.initial.insert(0);
    /// left.finals.insert(1);
    ///
    /// let mut right = left.clone();
    /// right.delta.remove(0, 'a', 0);
    ///
    /// assert_eq!(left.find_common_word(&right), Some(vec![Symbol::from('b')]));
    /// right.delta.remove(0, 'b', 1);
    /// assert!(left.is_disjoint_from(&right));
    /// ```
    ///
    /// # Panics
    ///
    /// If the search visits more than [`MAX_STATES`](State::MAX_STATES) pairs of states.
    #[must_use]
    pub fn find_common_word(&self, other: &Automaton<K>) -> Option<Word> {
        self.find_common_word_with(other, Epsilon::default())
    }

    /// Does the same as [`find_common_word`](Automaton::find_common_word), where `epsilon` says which transitions read
    /// nothing.
    ///
    /// # Panics
    ///
    /// If the search visits more than [`MAX_STATES`](State::MAX_STATES) pairs of states.
    #[must_use]
    pub fn find_common_word_with(&self, other: &Automaton<K>, epsilon: Epsilon) -> Option<Word> {
        let mut search = CommonWordSearch::new(self, other, epsilon.first(), Some(Vec::new()));
        let last = search.run().break_value()?;
        let steps = search.steps?;
        let mut word = word_to(last, |pair| steps[pair]);
        epsilon.remove_from(&mut word);

        Some(word)
    }
}

impl Nfa {
    /// An accepting run of this automaton over a word that `other` accepts too, or `None` if there is no such word.
    ///
    /// Of all such words with their runs in the two automata, it takes one with the fewest steps, where a step under
    /// [`EPSILON`](Symbol::EPSILON) counts too.
    #[must_use]
    pub fn find_shortest_common_run(&self, other: &Nfa) -> Option<Run> {
        self.find_shortest_common_run_with(other, Epsilon::default())
    }

    /// Does the same as [`find_shortest_common_run`](Nfa::find_shortest_common_run), where `epsilon` says which
    /// transitions read nothing.
    #[must_use]
    pub fn find_shortest_common_run_with(&self, other: &Nfa, epsilon: Epsilon) -> Option<Run> {
        let product = self.intersection_with(other, epsilon);
        let Run { word, path } = product.automaton.find_accepting_run()?;
        let mut states = path.into_iter().map(|state| product.pairs[state].0);

        let mut run = Run {
            word: Word::new(),
            path: vec![states.next()?],
        };

        for (symbol, state) in word.into_iter().zip(states) {
            let is_silent = epsilon.first().is_some_and(|first| symbol >= first);

            // The other automaton moves alone.
            if is_silent && run.path.last() == Some(&state) {
                continue;
            }

            run.word.push(symbol);
            run.path.push(state);
        }

        Some(run)
    }
}

/// The entries of `post` with symbols below `first_epsilon`, and those with other ones. One interval can have both.
#[inline]
fn split_epsilons<K: Key>(post: &Post<K>, first_epsilon: Option<Symbol>) -> [&[Entry<K>]; 2] {
    let is_letter = |symbol| first_epsilon.is_none_or(|first_epsilon| symbol < first_epsilon);
    let has_only_letters = |entry: &Entry<K>| is_letter(entry.key().last_symbol());

    if post.last().is_none_or(has_only_letters) {
        return [post, &[]];
    }

    let (letters, epsilons) = post.split_at(post.partition_point(has_only_letters));

    match epsilons.first().map(Entry::key) {
        Some(key) if is_letter(key.first_symbol()) && !is_letter(key.last_symbol()) => {
            [&post[..=letters.len()], epsilons]
        }
        _ => [letters, epsilons],
    }
}

/// The symbols of `key` that both automata read together.
#[inline]
fn letters<K: Key>(key: K, first_epsilon: Option<Symbol>) -> K {
    first_epsilon.map_or(key, |first_epsilon| key.part_below(first_epsilon))
}

/// The symbols of `key` that one automaton reads alone.
#[inline]
fn epsilons<K: Key>(key: K, first_epsilon: Option<Symbol>) -> K {
    first_epsilon.map_or(key, |first_epsilon| key.part_from(first_epsilon))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn entries_without_targets() {
        let [p, q] = [0, 1].map(State::from);
        let mut full = Nfa::new();
        full.initial.insert(p);
        full.delta.insert(p, 0_u32, q);

        let mut empty = full.clone();
        empty.delta.posts_mut()[p].entries_mut()[0].remove(q);

        for (left, right) in [(&full, &empty), (&empty, &full), (&empty, &empty)] {
            let product = left.product(right, |_, _| true);
            assert_eq!(product.pairs, [(p, p)]);
            assert_eq!(product.automaton.delta[p].len(), 0);
        }
    }

    #[test]
    fn visited_pairs_against_a_tree_set() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for (num_rows, num_columns, has_bits) in [(10, 20, true), (10_000, 10_000, false)] {
            let mut visited = VisitedPairs::new(num_rows, num_columns);
            let mut expected = BTreeSet::new();
            assert_eq!(matches!(visited, VisitedPairs::Bits { .. }), has_bits);

            for _ in 0..500 {
                let left = State::from_index(rng.random_range(0..num_rows.min(40)));
                let right = State::from_index(rng.random_range(0..num_columns.min(30)));
                assert_eq!(visited.insert(left, right), expected.insert((left, right)));
            }
        }
    }

    #[test]
    fn target_past_the_last_state() {
        let [p, q, missing] = [0, 1, 5].map(State::from);
        let [a, b] = b"ab".map(Symbol::from);
        let mut left = Nfa::new();
        left.initial.insert(p);
        left.finals.insert(q);
        left.delta.insert(p, b, q);

        let mut right = left.clone();
        right.delta.insert(p, a, p);
        left.delta.posts_mut()[p].insert(a, missing);

        assert_eq!(left.num_states(), 2);
        assert_eq!(left.find_common_word(&right), Some(vec![b]));
        assert_eq!(right.find_common_word(&left), Some(vec![b]));
    }

    /// The product of the first state and the number of columns can be too large for an index.
    #[test]
    fn pairs_past_the_last_state() {
        let mut visited = VisitedPairs::new(10, 8);
        let missing = State::from_index(State::MAX_STATES / 8 + 2);
        let [p, q] = [1, 2].map(State::from);
        assert!(!visited.insert(missing, p));
        assert!(!visited.insert(p, missing));
        assert!(visited.insert(p, p));
        assert!(visited.insert(q, p));
        assert!(!visited.insert(p, p));
    }
}
