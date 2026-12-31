//! Labelled transition systems and their simulations.

use std::hash::Hash;
use std::ops::Range;

use mata_types::collections::slices::Buckets;
use mata_types::ids::{Raw, to_index};
use mata_types::{State, Symbol, number};

use crate::{PartitionRelation, Simulation, bit_rows, refinement};

number! {
    /// A label, by its position among the labels of the system.
    pub(crate) Label
}

/// The transitions of a state under one label.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LabelledTargets<'a> {
    pub(crate) label: Label,
    pub(crate) targets: &'a [State],
}

/// A labelled transition system, the input of a [simulation](Lts::simulation).
#[derive(Clone, Debug)]
pub struct Lts {
    /// The labels that some transition has, ascending.
    symbols: Vec<Symbol>,
    /// State `q` has the posts from `first_post[q]` to `first_post[q + 1]`, by ascending label.
    first_post: Vec<Raw>,
    /// The label of each post.
    post_labels: Vec<Label>,
    /// Post `i` has the targets from `first_target[i]` to `first_target[i + 1]`, ascending.
    first_target: Vec<Raw>,
    targets: Vec<State>,
}

impl Lts {
    /// The system with the given transitions `(source, label, target)`, in any order.
    ///
    /// Its states are those below `num_states` and those up to the largest one of a transition. A repeated
    /// transition counts once.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) different transitions.
    pub fn new(
        num_states: usize,
        transitions: impl IntoIterator<Item = (impl Into<State>, impl Into<Symbol>, impl Into<State>)>,
    ) -> Lts {
        let transitions = transitions
            .into_iter()
            .map(|(source, symbol, target)| (source.into(), symbol.into(), target.into()))
            .collect();

        Lts::from_transitions(num_states, transitions)
    }

    fn from_transitions(num_states: usize, mut transitions: Vec<(State, Symbol, State)>) -> Lts {
        transitions.sort_unstable();
        transitions.dedup();
        State::assert_transitions(transitions.len());

        let num_states = transitions
            .iter()
            .map(|&(source, _, target)| source.max(target).index() + 1)
            .fold(num_states, usize::max);

        let mut symbols: Vec<Symbol> = transitions.iter().map(|&(_, symbol, _)| symbol).collect();
        symbols.dedup();
        symbols.sort_unstable();
        symbols.dedup();

        let mut lts = Lts {
            symbols,
            first_post: Vec::with_capacity(num_states + 1),
            post_labels: Vec::new(),
            first_target: vec![0],
            targets: Vec::with_capacity(transitions.len()),
        };

        for post in transitions.chunk_by(|p, q| (p.0, p.1) == (q.0, q.1)) {
            let (source, symbol, _) = post[0];
            lts.first_post
                .resize(source.index() + 1, offset(lts.post_labels.len()));

            let label = lts
                .symbols
                .binary_search(&symbol)
                .expect("every symbol has a label");

            lts.post_labels.push(Label::from(label));
            lts.targets
                .extend(post.iter().map(|&(_, _, target)| target));

            lts.first_target.push(offset(lts.targets.len()));
        }

        lts.first_post
            .resize(num_states + 1, offset(lts.post_labels.len()));

        lts
    }

    /// The system in which the states 0, 1, 2 and so on have the given `posts`.
    ///
    /// The posts of a state are its ascending targets, by ascending label. All labels are in the ascending `symbols`.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions.
    #[doc(hidden)]
    pub fn from_posts<'a, P>(symbols: &[Symbol], posts: impl IntoIterator<Item = P>) -> Lts
    where
        P: IntoIterator<Item = (Symbol, &'a [State])>,
    {
        let mut lts = Lts {
            symbols: symbols.to_vec(),
            first_post: vec![0],
            post_labels: Vec::new(),
            first_target: vec![0],
            targets: Vec::new(),
        };

        let mut num_states = 0;

        for posts in posts {
            for (symbol, targets) in posts {
                let Some(last) = targets.last() else {
                    continue;
                };

                let label = symbols
                    .binary_search(&symbol)
                    .expect("every symbol has a label");

                num_states = num_states.max(last.index() + 1);
                lts.post_labels.push(Label::from(label));
                lts.targets.extend_from_slice(targets);
                lts.first_target.push(offset(lts.targets.len()));
            }

            lts.first_post.push(offset(lts.post_labels.len()));
        }

        lts.with_states(num_states)
    }

    /// Adds states without transitions until there are `num_states` states.
    #[must_use]
    pub fn with_states(mut self, num_states: usize) -> Lts {
        let len = self.first_post.len().max(num_states + 1);
        self.first_post.resize(len, offset(self.post_labels.len()));

        self
    }

    /// The number of states.
    #[must_use]
    pub fn num_states(&self) -> usize {
        self.first_post.len() - 1
    }

    /// The number of different labels of the transitions.
    #[must_use]
    pub fn num_labels(&self) -> usize {
        self.symbols.len()
    }

    /// The number of different transitions.
    #[must_use]
    pub fn num_transitions(&self) -> usize {
        self.targets.len()
    }

    /// Whether [`simulation`](Lts::simulation) refines a row of bits per state.
    #[doc(hidden)]
    #[must_use]
    pub fn is_for_bit_rows(&self) -> bool {
        bit_rows::is_expected_faster(self)
    }

    /// The largest simulation in which `q` simulates `p` only if `key(p) <= key(q)`.
    ///
    /// For an NFA, the key of a state is whether it is final. For a transducer, it is whether the state is final and
    /// its level, where only keys with the same level are comparable. With the key `()` for all states, any two states
    /// may be related.
    pub fn simulation<K: PartialOrd + Eq + Hash>(&self, key: impl Fn(State) -> K) -> Simulation {
        let initial = PartitionRelation::from_keys(self.states().map(key));

        if self.is_for_bit_rows() {
            Simulation::States(bit_rows::simulation(self, &initial))
        } else {
            Simulation::Blocks(refinement::simulation(self, &initial))
        }
    }

    /// The same relation as [`simulation`](Lts::simulation), always as a relation on blocks of states.
    ///
    /// Its memory is linear in the states, the transitions and the related pairs of blocks.
    pub fn block_simulation<K: PartialOrd + Eq + Hash>(
        &self,
        key: impl Fn(State) -> K,
    ) -> PartitionRelation {
        refinement::simulation(self, &PartitionRelation::from_keys(self.states().map(key)))
    }

    /// The number of states and transitions together, for bounds of the work.
    pub(crate) fn num_elements(&self) -> u64 {
        self.num_states() as u64 + self.num_transitions() as u64
    }

    pub(crate) fn states(&self) -> impl Iterator<Item = State> + Clone + use<> {
        State::first(self.num_states())
    }

    /// The labels of the transitions from `state`, ascending.
    pub(crate) fn labels(&self, state: State) -> &[Label] {
        &self.post_labels[self.posts_of(state)]
    }

    /// The posts of `state`, by ascending label.
    pub(crate) fn posts(&self, state: State) -> impl Iterator<Item = LabelledTargets<'_>> + Clone {
        self.posts_of(state).map(|post| self.post(post))
    }

    /// The number of posts of all states.
    pub(crate) fn num_posts(&self) -> usize {
        self.post_labels.len()
    }

    /// The post with number `post`. The posts are numbered by their states and then their labels.
    pub(crate) fn post(&self, post: usize) -> LabelledTargets<'_> {
        LabelledTargets {
            label: self.post_labels[post],
            targets: &self.targets[self.targets_of(post)],
        }
    }

    /// The numbers of the posts of `state`.
    pub(crate) fn posts_of(&self, state: State) -> Range<usize> {
        to_index(self.first_post[state])..to_index(self.first_post[state.index() + 1])
    }

    /// The positions of the targets of a post among those of all posts.
    pub(crate) fn targets_of(&self, post: usize) -> Range<usize> {
        to_index(self.first_target[post])..to_index(self.first_target[post + 1])
    }

    /// The sources of the transitions to each state, ascending and once per transition.
    pub(crate) fn sources(&self) -> Buckets<State> {
        let sources = self.states().flat_map(|source| {
            let targets = self.posts(source).flat_map(|post| post.targets);
            targets.map(move |target| (target.index(), source))
        });

        Buckets::from_items(self.num_states(), sources)
    }

    /// All states, each one after the targets of its transitions, except for those that lie on a cycle with it.
    pub(crate) fn targets_first(&self) -> Vec<State> {
        let mut order = Vec::with_capacity(self.num_states());
        let mut is_visited = vec![false; self.num_states()];
        let mut path = Vec::new();

        for root in self.states() {
            if is_visited[root] {
                continue;
            }

            is_visited[root] = true;
            path.push((root, self.targets_from(root).iter()));

            while let Some((state, targets)) = path.last_mut() {
                if let Some(&target) = targets.find(|target| !is_visited[**target]) {
                    is_visited[target] = true;
                    path.push((target, self.targets_from(target).iter()));
                } else {
                    order.push(*state);
                    path.pop();
                }
            }
        }

        order
    }

    /// The targets of all transitions from `state`, by ascending label.
    fn targets_from(&self, state: State) -> &[State] {
        let posts = self.posts_of(state);
        let [start, end] = [posts.start, posts.end].map(|post| to_index(self.first_target[post]));

        &self.targets[start..end]
    }

    /// The targets of all posts, in the order of the posts.
    pub(crate) fn targets(&self) -> &[State] {
        &self.targets
    }
}

/// `position` in the memory in which a system keeps positions of transitions.
pub(crate) fn offset(position: usize) -> Raw {
    Raw::try_from(position).expect("the position of a transition fits into the number of a state")
}

#[cfg(test)]
mod tests {
    use std::array;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::seq::SliceRandom;
    use rand::{RngExt, SeedableRng};

    use super::*;

    #[test]
    fn targets_first() {
        for seed in 0..200 {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
            let has_cycles = seed % 2 == 0;

            let mut states: Vec<State> = (0..rng.random_range(1..40)).map(State::from).collect();
            states.shuffle(&mut rng);

            let mut transitions = Vec::new();

            for _ in 0..2 * states.len() {
                let [from, to] = array::from_fn(|_| rng.random_range(0..states.len()));

                if has_cycles || from < to {
                    let symbol = Symbol::new(rng.random_range(0..3));
                    transitions.push((states[from], symbol, states[to]));
                }
            }

            let mut order = Lts::new(states.len(), transitions.iter().copied()).targets_first();

            if !has_cycles {
                let position = |state| order.iter().position(|&other| other == state);

                for (source, _, target) in transitions {
                    assert!(position(target) < position(source));
                }
            }

            states.sort_unstable();
            order.sort_unstable();
            assert_eq!(order, states);
        }
    }
}
