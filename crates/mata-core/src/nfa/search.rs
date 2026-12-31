//! What the searches over pairs and sets of states share.
//!
//! - [`Step`] says how a search came to a node, from which the word that leads there is read back.
//! - [`Antichain`] keeps only the least sets of those that a search has visited.
//! - [`PairStore`] has the pairs that a search in two automata at the same time has visited.

use std::collections::VecDeque;
use std::iter;

use mata_types::collections::bits::{self, BitMatrix, WORD_BITS};
use rustc_hash::FxHashSet;

use crate::{Run, State, Symbol, Word};

/// How a node of a search was reached. `N` is the type of the numbers of the nodes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step<N = usize> {
    /// The number of the node before, or of the node itself if the search starts in it.
    pub(crate) parent: N,
    /// The symbol read in between.
    pub(crate) symbol: Symbol,
}

impl<N> Step<N> {
    /// The step of a node in which the search starts.
    pub(crate) fn root(node: N) -> Step<N> {
        Step {
            parent: node,
            symbol: Symbol::EPSILON,
        }
    }
}

/// The steps that lead to `node`, the last one first.
pub(super) fn steps_back<N: Copy + Eq>(
    node: N,
    step_to: impl Fn(N) -> Step<N>,
) -> impl Iterator<Item = Step<N>> {
    let step_before = move |node| Some(step_to(node)).filter(|step| step.parent != node);
    iter::successors(step_before(node), move |step| step_before(step.parent))
}

/// The word that is read on the way to `node`.
pub(super) fn word_to<N: Copy + Eq>(node: N, step_to: impl Fn(N) -> Step<N>) -> Word {
    let mut word = steps_back(node, step_to)
        .map(|step| step.symbol)
        .collect::<Word>();

    word.reverse();

    word
}

/// The run that leads to `node`, where `state_at` gives the state of a node.
pub(crate) fn run_to<N: Copy + Eq, S: Default>(
    node: N,
    step_to: impl Fn(N) -> Step<N>,
    state_at: impl Fn(N) -> S,
) -> Run<S> {
    let mut run = Run::default();
    run.path.push(state_at(node));

    for step in steps_back(node, step_to) {
        run.word.push(step.symbol);
        run.path.push(state_at(step.parent));
    }

    run.word.reverse();
    run.path.reverse();

    run
}

/// A sorted set of states with a word that has bit `q % 64` set for each state `q`.
///
/// A set can be a subset of another one only if its signature has no bit that the other one lacks.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Macrostate<'a> {
    states: &'a [State],
    signature: u64,
}

impl<'a> Macrostate<'a> {
    #[must_use]
    pub fn new(states: &'a [State]) -> Macrostate<'a> {
        Macrostate {
            states,
            signature: states
                .iter()
                .fold(0, |signature, state| signature | 1 << (state.index() % 64)),
        }
    }

    #[must_use]
    pub(super) fn states(self) -> &'a [State] {
        self.states
    }
}

/// A node of a search, which stands for a set of states among other things.
#[doc(hidden)]
pub trait SearchNode {
    /// The set of a node that is in an antichain.
    fn states(&self) -> &[State];

    /// Notes that an antichain dropped this node, because it has got a subset of its set.
    fn leave_antichain(&mut self);
}

/// A node with `data` about it, which has a set as long as it is in an antichain.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct SetNode<D> {
    pub data: D,
    set: Option<Box<[State]>>,
}

impl<D> SetNode<D> {
    pub fn new(macrostate: Macrostate, data: D) -> SetNode<D> {
        SetNode {
            data,
            set: Some(macrostate.states.into()),
        }
    }

    /// A node that never is in an antichain.
    pub(crate) fn without_set(data: D) -> SetNode<D> {
        SetNode { data, set: None }
    }

    /// The set, or nothing once the search has got a node like this one with a subset.
    #[inline]
    pub fn set(&self) -> Option<&[State]> {
        self.set.as_deref()
    }
}

impl<D> SearchNode for SetNode<D> {
    fn states(&self) -> &[State] {
        self.set().expect("a node in an antichain has a set")
    }

    fn leave_antichain(&mut self) {
        self.set = None;
    }
}

#[derive(Clone, Copy, Debug)]
struct Member {
    signature: u64,
    node: usize,
}

#[derive(Clone, Debug)]
struct Bucket {
    size: usize,
    members: Vec<Member>,
}

/// Nodes of a search whose sets are not subsets of each other.
///
/// The nodes are in buckets by the sizes of their sets. Only a smaller set can be a proper subset, and only an equal
/// one of the same size, so most of the buckets are out of question for a set.
#[doc(hidden)]
#[derive(Clone, Debug, Default)]
pub struct Antichain {
    /// The buckets that are not empty, sorted by size.
    buckets: Vec<Bucket>,
}

impl Antichain {
    /// Whether the antichain has a subset of `macrostate`.
    // A search spends most of its time in these loops, which lose registers to the code of the search around them.
    #[inline(never)]
    pub fn covers(&self, nodes: &[impl SearchNode], macrostate: Macrostate) -> bool {
        let Macrostate { states, signature } = macrostate;

        self.buckets
            .iter()
            .take_while(|bucket| bucket.size <= states.len())
            .any(|bucket| {
                if bucket.size == states.len() {
                    bucket.members.iter().any(|member| {
                        member.signature == signature && nodes[member.node].states() == states
                    })
                } else {
                    bucket.members.iter().any(|member| {
                        member.signature & !signature == 0
                            && is_subset(nodes[member.node].states(), states)
                    })
                }
            })
    }

    /// Adds `node` with the set `macrostate`, which the antichain does not cover, and drops the supersets of it.
    pub fn insert(&mut self, nodes: &mut [impl SearchNode], macrostate: Macrostate, node: usize) {
        let Macrostate { states, signature } = macrostate;
        let mut index = self
            .buckets
            .partition_point(|bucket| bucket.size < states.len());

        let member = Member { signature, node };

        match self.buckets.get_mut(index) {
            Some(bucket) if bucket.size == states.len() => bucket.members.push(member),
            _ => {
                // Most antichains stay small, so the first items get no room for more.
                if self.buckets.is_empty() {
                    self.buckets.reserve_exact(1);
                }

                self.buckets.insert(
                    index,
                    Bucket {
                        size: states.len(),
                        members: vec![member],
                    },
                );
            }
        }

        index += 1;

        while let Some(bucket) = self.buckets.get_mut(index) {
            bucket.members.retain(|member| {
                if signature & !member.signature != 0 {
                    return true;
                }

                let node = &mut nodes[member.node];
                let is_superset = is_subset(states, node.states());

                if is_superset {
                    node.leave_antichain();
                }

                !is_superset
            });

            if bucket.members.is_empty() {
                self.buckets.remove(index);
            } else {
                index += 1;
            }
        }
    }
}

/// Whether the sorted slice `subset` has only items of the sorted slice `superset`.
fn is_subset(subset: &[State], superset: &[State]) -> bool {
    let mut rest = superset.iter();

    subset
        .iter()
        .all(|state| rest.find(|&other| other >= state) == Some(state))
}

/// Pairs as bits. The rows wait in a queue, so that their batches grow in the meantime.
///
/// A hash table is slower and larger if most pairs are visited.
#[derive(Clone, Debug)]
pub(super) struct PairMatrix {
    /// The visited pairs of the row `q` in the row `2 * q`, and those that wait in the one after it.
    bits: BitMatrix,
    queue: VecDeque<State>,
    is_queued: Vec<bool>,
}

impl PairMatrix {
    fn new(num_rows: usize, num_columns: usize) -> PairMatrix {
        PairMatrix {
            bits: BitMatrix::new(2 * num_rows, num_columns),
            queue: VecDeque::new(),
            is_queued: vec![false; num_rows],
        }
    }

    #[inline]
    fn insert(&mut self, row: State, column: State) -> bool {
        if !self.bits.insert(2 * row.index(), column.index()) {
            return false;
        }

        self.bits.insert(2 * row.index() + 1, column.index());

        if !self.is_queued[row] {
            self.is_queued[row] = true;
            self.queue.push_back(row);
        }

        true
    }

    fn take_batch(&mut self, columns: &mut Vec<State>) -> Option<State> {
        let row = self.queue.pop_front()?;
        self.is_queued[row] = false;
        bits::drain(self.bits.row_mut(2 * row.index() + 1), |column| {
            columns.push(State::from_index(column));
        });

        Some(row)
    }
}

/// Pairs in a hash table, for automata that are too large for a matrix.
#[derive(Clone, Debug)]
pub(super) struct SparsePairs {
    visited: FxHashSet<(State, State)>,
    stack: Vec<(State, State)>,
}

impl SparsePairs {
    fn new() -> SparsePairs {
        SparsePairs {
            visited: FxHashSet::default(),
            stack: Vec::new(),
        }
    }

    fn insert(&mut self, row: State, column: State) -> bool {
        let is_new = self.visited.insert((row, column));

        if is_new {
            self.stack.push((row, column));
        }

        is_new
    }

    fn take_batch(&mut self, columns: &mut Vec<State>) -> Option<State> {
        let &(row, _) = self.stack.last()?;

        while let Some((_, column)) = self.stack.pop_if(|pair| pair.0 == row) {
            columns.push(column);
        }

        Some(row)
    }
}

/// Pairs of a row and a column, which are states of two automata, each of them visited once.
///
/// The pairs that wait to be expanded come back in batches of one row, so the transitions of the row are read once for
/// all of them.
#[derive(Clone, Debug)]
pub(super) enum PairStore {
    Matrix(PairMatrix),
    Table(SparsePairs),
}

impl PairStore {
    /// The size up to which the pairs are bits of a matrix.
    const MAX_MATRIX_BYTES: usize = 200_000_000;

    pub(super) fn new(num_rows: usize, num_columns: usize) -> PairStore {
        let num_bytes = (2 * size_of::<u64>())
            .saturating_mul(num_columns.div_ceil(WORD_BITS))
            .saturating_mul(num_rows);

        if num_bytes <= PairStore::MAX_MATRIX_BYTES {
            PairStore::Matrix(PairMatrix::new(num_rows, num_columns))
        } else {
            PairStore::Table(SparsePairs::new())
        }
    }

    /// Adds a pair to those that wait, unless it was visited before, and says whether it is new.
    #[inline]
    pub(super) fn insert(&mut self, row: State, column: State) -> bool {
        match self {
            PairStore::Matrix(pairs) => pairs.insert(row, column),
            PairStore::Table(pairs) => pairs.insert(row, column),
        }
    }

    /// Replaces `columns` by those of waiting pairs with the same row, which is the result.
    pub(super) fn take_batch(&mut self, columns: &mut Vec<State>) -> Option<State> {
        columns.clear();

        match self {
            PairStore::Matrix(pairs) => pairs.take_batch(columns),
            PairStore::Table(pairs) => pairs.take_batch(columns),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;

    struct Node {
        states: Vec<State>,
        is_kept: bool,
    }

    impl SearchNode for Node {
        fn states(&self) -> &[State] {
            &self.states
        }

        fn leave_antichain(&mut self) {
            self.is_kept = false;
        }
    }

    #[test]
    fn against_a_list_of_sets() {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

        for _ in 0..100 {
            let mut antichain = Antichain::default();
            let mut nodes = Vec::<Node>::new();
            let mut least = Vec::<BTreeSet<State>>::new();

            for _ in 0..20 {
                // Some of the states have the same bit in a signature.
                let set = [0, 1, 2, 63, 64, 65, 66, 128]
                    .map(State::from)
                    .into_iter()
                    .filter(|_| rng.random_bool(0.6))
                    .collect::<BTreeSet<_>>();

                let states = set.iter().copied().collect::<Vec<_>>();
                let macrostate = Macrostate::new(&states);
                let is_covered = least.iter().any(|other| other.is_subset(&set));
                assert_eq!(antichain.covers(&nodes, macrostate), is_covered);

                if !is_covered {
                    let node = nodes.len();
                    antichain.insert(&mut nodes, macrostate, node);
                    nodes.push(Node {
                        states,
                        is_kept: true,
                    });

                    least.retain(|other| !set.is_subset(other));
                    least.push(set);
                }

                let kept = nodes
                    .iter()
                    .filter(|node| node.is_kept)
                    .map(|node| node.states.iter().copied().collect::<BTreeSet<_>>())
                    .collect::<Vec<_>>();

                assert_eq!(kept, least);
            }
        }
    }

    /// Visits random pairs and takes batches in between.
    fn insert_and_take(mut pairs: PairStore, num_rows: usize, num_columns: usize) {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);
        let mut visited = BTreeSet::new();
        let mut waiting = BTreeSet::new();
        let mut columns = Vec::new();

        for _ in 0..2000 {
            let row = State::from_index(rng.random_range(0..num_rows));
            let column = State::from_index(rng.random_range(0..num_columns));
            let is_new = visited.insert((row, column));
            assert_eq!(pairs.insert(row, column), is_new);

            if is_new {
                waiting.insert((row, column));
            }

            if rng.random_ratio(1, 10) {
                let row = pairs.take_batch(&mut columns);
                assert_eq!(row.is_none(), waiting.is_empty());
                assert_eq!(row.is_none(), columns.is_empty());

                if let Some(row) = row {
                    assert!(columns.iter().all(|&column| waiting.remove(&(row, column))));
                }
            }
        }

        while let Some(row) = pairs.take_batch(&mut columns) {
            assert!(columns.iter().all(|&column| waiting.remove(&(row, column))));
        }

        assert!(waiting.is_empty());
    }

    #[test]
    fn matrix() {
        insert_and_take(PairStore::Matrix(PairMatrix::new(7, 130)), 7, 130);
    }

    #[test]
    fn table() {
        insert_and_take(PairStore::Table(SparsePairs::new()), 7, 130);
    }

    #[test]
    fn choice_by_size() {
        let is_matrix =
            |rows, columns| matches!(PairStore::new(rows, columns), PairStore::Matrix(_));

        assert!(is_matrix(100_000, 8_000));
        assert!(!is_matrix(100_001, 8_000));
        assert!(!is_matrix(usize::MAX, usize::MAX));
        assert!(is_matrix(0, 0));
    }
}
