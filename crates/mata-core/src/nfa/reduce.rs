//! Reductions, which merge states without a change of the language.
//!
//! - [`reduce_by_simulation`](Nfa::reduce_by_simulation) merges states that simulate each other and drops the
//!   transitions that are not needed then.
//! - [`bisimulation`](Nfa::bisimulation) starts with large classes of states and splits them, by
//!   [`BisimulationRefinement`].
//! - [`identical_successor_classes`](Automaton::identical_successor_classes) starts with single states and merges those
//!   with the same transitions, by [`Merging`]. It merges fewer states, but takes less time.
//!
//! States with different keys are never merged. The key is whether the state is final, or more than that for a
//! [`Keyed`] automaton.

use std::borrow::Cow;
use std::convert::Infallible;
use std::hash::{BuildHasher, Hash};
use std::{iter, mem};

use hashbrown::HashTable;
use hashbrown::hash_table::Entry as Slot;
use indexmap::{IndexMap, IndexSet};
use mata_types::collections::partition::{Block, Partition};
use mata_types::collections::slices::{BucketSizes, Buckets};
use rustc_hash::FxBuildHasher;

use super::minimize::hopcroft;
use super::reachability::Predecessors;
use crate::delta::{Entry, Post, StateUnion};
use crate::simulation::{ClassRows, Lts, PartitionRelation, Relation, Simulation};
use crate::{
    Automaton, Delta, Interval, IntervalNfa, Key, Nfa, Renaming, SparseSet, State, Symbol,
};

/// Which part of a run through a state is compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    /// The words from the state to a final one. This is the default.
    #[default]
    Forward,
    /// The words from an initial state to the state.
    Backward,
}

/// How many states a block has.
#[derive(Clone, Debug)]
struct Members {
    count: usize,
    /// The number of dirty states in the current round, and the largest part of them with one signature.
    num_dirty: usize,
    largest_part: usize,
}

impl Members {
    fn new(count: usize) -> Members {
        Members {
            count,
            num_dirty: 0,
            largest_part: 0,
        }
    }
}

/// A symbol in the upper half and the block of a target in the lower one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Move(u64);

impl Move {
    #[inline]
    fn new(symbol: Symbol, target: Block) -> Move {
        let target = u32::try_from(target.index()).expect("there are at most 2^32 blocks");
        Move(u64::from(symbol.value()) << 32 | u64::from(target))
    }
}

/// The coarsest forward bisimulation.
///
/// The signature of a state is the set of its moves, each a symbol with the block of the target. The states of a block
/// are split by their signatures, and a round computes only the signatures of the states with a successor that has
/// changed its block. Of the parts of a block, the largest one keeps the number of the block, so that the predecessors
/// of its states need no new signature.
///
/// Where no state has several transitions under one symbol, Hopcroft's algorithm finds the same blocks.
struct BisimulationRefinement<'a> {
    nfa: &'a Nfa,
    predecessors: Predecessors,
    block_of: Vec<Block>,
    blocks: Vec<Members>,
    /// The states with a successor that changed its block since they got their signature, each once.
    dirty: Vec<State>,
    is_dirty: Vec<bool>,
    /// The number of the last entry that led to each block.
    last_entry: Vec<u64>,
    num_entries: u64,
}

impl<'a> BisimulationRefinement<'a> {
    /// Starts with the states apart that have different keys or distances to the final states.
    ///
    /// Bisimilar states have equal distances. Without them, a round would get only one step further from the final
    /// states.
    fn new<K: Eq + Hash>(
        nfa: &'a Nfa,
        keys: impl IntoIterator<Item = K>,
    ) -> BisimulationRefinement<'a> {
        let predecessors = nfa.predecessors();
        let distances = predecessors.distances_to(&nfa.finals);
        let start = Partition::<State>::from_keys(keys.into_iter().zip(distances.as_slice()));

        let blocks = start
            .blocks()
            .map(|block| Members::new(start.items(block).len()));

        let dirty = nfa
            .states()
            .filter(|&state| !start.has_one_item(start.block_of(state)))
            .collect();

        BisimulationRefinement {
            nfa,
            predecessors,
            blocks: blocks.collect(),
            block_of: start.into_block_of(),
            dirty,
            is_dirty: vec![true; nfa.num_states()],
            last_entry: vec![0; nfa.num_states()],
            num_entries: 0,
        }
    }

    fn into_classes(self) -> Renaming {
        let blocks = self.block_of.iter().map(|block| block.index());
        Renaming::merging(self.blocks.len(), blocks)
    }

    /// Splits the blocks of the dirty states by the signatures and finds the states that are dirty after that.
    fn round(&mut self) {
        let dirty = mem::take(&mut self.dirty);
        let mut moves = Vec::with_capacity(dirty.len());
        let mut ends = Vec::with_capacity(dirty.len());

        for &state in &dirty {
            self.sign(state, &mut moves);
            ends.push(moves.len());
            self.is_dirty[state] = false;
        }

        // The number of dirty states in each block with each signature.
        let mut parts: IndexMap<(Block, &[Move]), usize, FxBuildHasher> =
            IndexMap::with_capacity_and_hasher(dirty.len(), FxBuildHasher);
        let mut part_of = Vec::with_capacity(dirty.len());
        let mut start = 0;

        for (state, end) in dirty.iter().zip(ends) {
            let part = parts.entry((self.block_of[*state], &moves[start..end]));
            start = end;

            part_of.push(part.index());
            *part.or_default() += 1;
        }

        for (part, (&(block, _), &count)) in parts.iter().enumerate() {
            let members = &mut self.blocks[block];

            if members.num_dirty == 0 || count > parts[members.largest_part] {
                members.largest_part = part;
            }

            members.num_dirty += count;
        }

        // A dirty state has a successor in a block that the last round made, where the states that are not dirty have
        // none. So those stay in their block, and all parts leave it. Without such states, the largest part stays.
        let new_blocks: Vec<Block> = parts
            .iter()
            .enumerate()
            .map(|(part, (&(block, _), &count))| {
                let members = &self.blocks[block];

                if members.num_dirty == members.count && part == members.largest_part {
                    block
                } else {
                    self.blocks.push(Members::new(count));
                    Block::from(self.blocks.len() - 1)
                }
            })
            .collect();

        for (state, part) in dirty.into_iter().zip(part_of) {
            let new = new_blocks[part];
            let old = mem::replace(&mut self.block_of[state], new);
            self.blocks[old].num_dirty = 0;

            if new == old {
                continue;
            }

            self.blocks[old].count -= 1;

            for &predecessor in self.predecessors.of(state) {
                if !mem::replace(&mut self.is_dirty[predecessor], true) {
                    self.dirty.push(predecessor);
                }
            }
        }

        // A state alone in its block cannot be split from others. It stays marked, so it does not get dirty again.
        self.dirty
            .retain(|state| self.blocks[self.block_of[*state]].count > 1);
    }

    /// Appends the signature of `state`, which is sorted.
    #[inline]
    fn sign(&mut self, state: State, moves: &mut Vec<Move>) {
        for entry in &self.nfa.delta[state] {
            if let [target] = entry.targets() {
                moves.push(Move::new(entry.key(), self.block_of[*target]));
                continue;
            }

            let first = moves.len();
            self.num_entries += 1;

            for target in entry.targets() {
                let block = self.block_of[*target];

                if self.last_entry[block] != self.num_entries {
                    self.last_entry[block] = self.num_entries;
                    moves.push(Move::new(entry.key(), block));
                }
            }

            moves[first..].sort_unstable();
        }
    }
}

/// An automaton with a key for every state. Only states with equal keys are merged, and a state simulates another one
/// only if its key is not less.
///
/// The key of a state of an NFA is whether the state is final. Any other keys have to tell this, too.
#[derive(Debug)]
pub(crate) struct Keyed<'a, K> {
    nfa: &'a Nfa,
    keys: Vec<K>,
}

impl<K: Copy + Eq + Hash> Keyed<'_, K> {
    /// The classes of states with equal keys and equal transitions.
    fn equal_successors(&self) -> Renaming {
        self.nfa.identical_successor_classes(self.keys.iter())
    }

    /// The result of `reduce` for the [quotient](Nfa::merged) by `classes` with their keys, and the new number of
    /// every state.
    fn reduce_merged(
        &self,
        classes: &Renaming,
        reduce: impl Fn(&Keyed<'_, K>) -> (Nfa, Renaming),
    ) -> (Nfa, Renaming) {
        if classes.is_identity() {
            return reduce(self);
        }

        let merged = self.nfa.merged(classes);
        let keys = classes.representatives().map(|state| self.keys[state]);

        let (reduced, renaming) = reduce(&Keyed {
            nfa: &merged,
            keys: keys.collect(),
        });

        let renaming = classes
            .then(&renaming)
            .expect("both are for the merged automaton");

        (reduced, renaming)
    }
}

impl<K: Copy + PartialOrd + Eq + Hash> Keyed<'_, K> {
    /// The forward [`reduce_by_simulation`](Nfa::reduce_by_simulation) that merges only states with equal keys.
    pub(crate) fn reduce_by_simulation(&self) -> (Nfa, Renaming) {
        // The simulation costs about the product of the numbers of states and transitions, so whatever is easy to merge
        // is merged before.
        self.reduce_merged(&self.equal_successors(), |merged: &Keyed<_>| {
            merged.reduce_distinct()
        })
    }

    /// The reduction by the forward simulation when no two states have equal keys and the same successors.
    fn reduce_distinct(&self) -> (Nfa, Renaming) {
        // States that simulate each other are bisimilar then, and there are no superfluous transitions.
        if self.nfa.delta.has_unique_targets() {
            let classes = self.bisimulation();
            return (self.nfa.merged(&classes), classes);
        }

        match self.cheap_bisimulation() {
            Some(classes) => {
                self.reduce_merged(&classes, |merged: &Keyed<_>| merged.simulation_quotient())
            }
            None => self.simulation_quotient(),
        }
    }

    /// The bisimulation, if it is expected to merge states and takes far less time than the simulation.
    fn cheap_bisimulation(&self) -> Option<Renaming> {
        /// The simulation of automata for which this product is smaller is fast enough.
        const MIN_STATES_TIMES_TRANSITIONS: usize = 1 << 20;
        /// With more nondeterminism, few states are bisimilar that do not have equal successors.
        const MIN_ENTRIES_PER_NONDETERMINISTIC_ONE: usize = 20;
        const MAX_READS_PER_TRANSITION_AND_STATE: usize = 8;

        let num_states = self.nfa.num_states();
        let num_transitions = self.nfa.delta.num_transitions();

        if num_states.saturating_mul(num_transitions) < MIN_STATES_TIMES_TRANSITIONS {
            return None;
        }

        let mut num_entries = 0;
        let mut num_nondeterministic = 0;

        for post in self.nfa.delta.posts() {
            for entry in post {
                num_entries += 1;
                num_nondeterministic += usize::from(entry.targets().len() > 1);
            }
        }

        if num_nondeterministic * MIN_ENTRIES_PER_NONDETERMINISTIC_ONE >= num_entries {
            return None;
        }

        self.bisimulation_within(
            MAX_READS_PER_TRANSITION_AND_STATE * (num_states + num_transitions),
        )
    }

    /// The forward simulation that relates two states only if the key of the first is not greater.
    pub(crate) fn simulation(&self) -> Simulation {
        self.nfa.to_lts().simulation(|state| self.keys[state])
    }

    fn simulation_quotient(&self) -> (Nfa, Renaming) {
        let lts = self.nfa.to_lts();

        // The rows of bits are fast enough for all states.
        if !lts.is_for_bit_rows()
            && let Some(quotient) = self.quotient_by_pairs(&lts)
        {
            return quotient;
        }

        // One loop for each kind of relation is faster than one that asks for the kind at every pair.
        match lts.simulation(|state| self.keys[state]) {
            Simulation::States(relation) => self.nfa.quotient_by_all_classes(&relation),
            Simulation::Blocks(relation) => self.nfa.quotient_by_all_classes(&relation),
        }
    }

    /// The same quotient by a simulation of only the pairs of states that it reads, or nothing if this is expected to
    /// take longer than a simulation of all of them.
    fn quotient_by_pairs(&self, lts: &Lts) -> Option<(Nfa, Renaming)> {
        let lengths = self.nfa.distances_to_final();
        let relation = lts.pair_simulation(&self.keys, &self.nfa.finals, &lengths)?;

        let classes = relation.classes();
        let mut union = StateUnion::new();
        let mut is_target = vec![false; classes.num_new_states()];

        let reduced = self.nfa.quotient(classes, |entry| {
            let targets = entry.targets().iter();
            let classes = union.collect(targets.map(|target| classes.class_of(*target)));

            for class in classes {
                is_target[*class] = true;
            }

            let mut merged = Entry::new(entry.key());

            for &class in classes {
                let mut simulators = relation.simulators(class).iter();

                if !simulators.any(|other| is_target[*other]) {
                    merged.push(class);
                }
            }

            for class in classes {
                is_target[*class] = false;
            }

            merged
        });

        Some((reduced, relation.into_classes()))
    }
}

impl<K: Eq + Hash> Keyed<'_, K> {
    /// The [`bisimulation`](Nfa::bisimulation) that merges only states with equal keys.
    pub(crate) fn bisimulation(&self) -> Renaming {
        // The algorithm of Hopcroft finds this out too, but only after more work.
        if self.nfa.delta.has_unique_targets() {
            let start = Partition::from_keys(&self.keys);
            let groups = start.blocks().skip(1).map(|block| start.items(block));

            return hopcroft(self.nfa, groups).expect("every entry has one target");
        }

        let mut refinement = BisimulationRefinement::new(self.nfa, &self.keys);

        while !refinement.dirty.is_empty() {
            refinement.round();
        }

        refinement.into_classes()
    }

    /// The same, or nothing if it takes more than the given number of steps, each of which reads one transition.
    ///
    /// It always refines in rounds. The first one reads every transition at most once, and the others only those of the
    /// states with a successor that got into another block.
    fn bisimulation_within(&self, max_steps: usize) -> Option<Renaming> {
        let mut refinement = BisimulationRefinement::new(self.nfa, &self.keys);
        let mut steps_left = max_steps;

        while !refinement.dirty.is_empty() {
            let steps = refinement
                .dirty
                .iter()
                .map(|&state| self.nfa.delta[state].num_transitions())
                .sum();

            steps_left = steps_left.checked_sub(steps)?;
            refinement.round();
        }

        Some(refinement.into_classes())
    }
}

impl Nfa {
    /// The automaton with the states merged that simulate each other and without the transitions that another one makes
    /// superfluous, and the new number of every state.
    ///
    /// A transition is superfluous if another target under the same symbol simulates its target. The language stays the
    /// same. Backward, the same is done with the reversed automaton.
    ///
    /// Every state has a new number, even if no accepting run needs it any more. [`trim`](Nfa::trim) removes such
    /// states, and [`then`](Renaming::then) joins the two renamings.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::nfa::Direction;
    ///
    /// // The state 2 can do all that the state 1 can, so the transition to 1 is superfluous.
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'a', 2), (1, b'b', 3), (2, b'b', 3), (2, b'c', 3)].into(),
    ///     initial: [0].into(),
    ///     finals: [3].into(),
    /// };
    ///
    /// let (mut reduced, merged) = nfa.reduce_by_simulation(Direction::Forward);
    /// let kept = reduced.trim();
    /// assert_eq!(reduced.num_states(), 3);
    /// assert!(reduced.is_equivalent_to(&nfa));
    ///
    /// // The new numbers of the states after both steps.
    /// let renaming = merged.then(&kept).expect("the automaton did not change in between");
    /// assert_eq!(renaming.get(1), None);
    /// assert_eq!(renaming.get(0), Some(reduced.initial[0]));
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_simulation(&self, direction: Direction) -> (Nfa, Renaming) {
        match direction {
            Direction::Forward => self.with_finality().reduce_by_simulation(),
            Direction::Backward => {
                let (reduced, renaming) = self.reverted().reduce_by_simulation(Direction::Forward);
                (reduced.reverted(), renaming)
            }
        }
    }

    /// The automaton with bisimilar states merged, and the new number of every state.
    ///
    /// The language stays the same. This takes less time than the [simulation](Nfa::reduce_by_simulation), which
    /// merges at least as many states and also removes transitions.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_bisimulation(&self) -> (Nfa, Renaming) {
        let first = self.with_finality().equal_successors();

        let reduced = if first.is_identity() {
            Cow::Borrowed(self)
        } else {
            Cow::Owned(self.merged(&first))
        };

        let second = reduced.bisimulation();

        if second.is_identity() {
            (reduced.into_owned(), first)
        } else {
            let renaming = first.then(&second);
            let renaming = renaming.expect("both are for the automaton after the first step");

            (reduced.merged(&second), renaming)
        }
    }

    /// The greatest forward simulation of the states.
    ///
    /// A state `q` simulates `p` if `q` is final or `p` is not, and for every transition from `p` to `r` there is one
    /// under the same symbol from `q` to a state that simulates `r`. The language of `q` then includes that of `p`.
    ///
    /// ```
    /// use mata_core::Nfa;
    /// use mata_core::simulation::Relation;
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 2), (1, b'a', 2), (1, b'b', 2)].into(),
    ///     initial: [0, 1].into(),
    ///     finals: [2].into(),
    /// };
    ///
    /// // The state 1 simulates the state 0, but not the other way round.
    /// let simulation = nfa.simulation();
    /// assert!(simulation.get(0, 1));
    /// assert!(!simulation.get(1, 0));
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](crate::State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn simulation(&self) -> Simulation {
        self.to_lts()
            .simulation(|state| self.finals.contains(state))
    }

    /// The relation of [`simulation`](Nfa::simulation), always as a relation on blocks of states.
    ///
    /// Its memory does not grow with the square of the number of states.
    #[doc(hidden)]
    #[must_use]
    pub fn block_simulation(&self) -> PartitionRelation {
        self.to_lts()
            .block_simulation(|state| self.finals.contains(state))
    }

    /// The renaming that merges bisimilar states.
    ///
    /// Either all states of a class are final or none is, and under every symbol they have transitions to the same
    /// classes. So the states of a class accept the same words, and the [quotient](Nfa::merged) accepts the
    /// language of this automaton. No other partition with these properties has fewer classes.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'a', 2), (1, b'b', 3), (2, b'b', 3)].into(),
    ///     initial: [0].into(),
    ///     finals: [3].into(),
    /// };
    ///
    /// // The states 1 and 2 are bisimilar.
    /// let classes = nfa.bisimulation();
    /// assert_eq!(classes.get(1), classes.get(2));
    /// assert_eq!(nfa.merged(&classes).num_states(), 3);
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn bisimulation(&self) -> Renaming {
        self.with_finality().bisimulation()
    }

    /// The automaton with the states of each class merged into one.
    ///
    /// A class has the transitions and the finality of its smallest state and is initial if one of its states is. The
    /// language stays the same if the states of a class are bisimilar, as those of a [bisimulation](Nfa::bisimulation)
    /// and of [`identical_successor_classes`](Nfa::identical_successor_classes) are. A state without a class is left
    /// out, with the transitions to it.
    #[must_use]
    pub fn merged(&self, classes: &Renaming) -> Nfa {
        let mut union = StateUnion::new();

        self.quotient(classes, |entry| {
            let targets = entry.targets().iter();
            let targets = union.collect(targets.filter_map(|&target| classes.get(target)));

            Entry::from_sorted(entry.key(), targets)
        })
    }

    /// The automaton of the classes of states that a forward simulation relates in both directions.
    ///
    /// A class has the transitions of its smallest state, but for those to a state that another target under the same
    /// symbol simulates. It is initial if one of its states is.
    ///
    /// The simulation does not depend on the initial states, so one relation serves all parts of an automaton. The
    /// quotient of a part comes from classes without the other states, and no transition may leave the part.
    ///
    /// # Panics
    ///
    /// If a state in a class has a transition to a state without one, or if the relation is on fewer states.
    #[doc(hidden)]
    #[must_use]
    pub fn quotient_by_simulation(&self, relation: &impl Relation, classes: &Renaming) -> Nfa {
        let representatives = classes.representatives().collect::<Vec<_>>();
        let posts = representatives
            .iter()
            .flat_map(|&state| &self.delta[state])
            .map(Entry::targets);

        let mut rows = ClassRows::new(relation, classes, posts);
        let mut union = StateUnion::new();
        let mut targets = Vec::new();

        self.quotient(classes, |entry| {
            let mut merged = Entry::new(entry.key());

            if let Some(rows) = &mut rows
                && ClassRows::is_for(entry.targets().len())
            {
                for class in rows.unsimulated(entry.targets()) {
                    merged.push(class);
                }

                return merged;
            }

            let entry_targets = entry.targets().iter();
            let classes = union.collect(entry_targets.map(|&target| classes.class_of(target)));

            targets.clear();
            targets.extend(classes.iter().map(|class| representatives[*class]));

            for (&class, &target) in classes.iter().zip(&targets) {
                let is_simulated_by = relation.is_related_to(target.index());

                let is_simulated = targets
                    .iter()
                    .any(|&other| other != target && is_simulated_by(other.index()));

                if !is_simulated {
                    merged.push(class);
                }
            }

            merged
        })
    }

    fn quotient_by_all_classes(&self, relation: &impl Relation) -> (Nfa, Renaming) {
        let least_equivalent = relation.symmetric_quotient_projection();
        let classes = Renaming::merging(relation.num_elements(), least_equivalent);

        (self.quotient_by_simulation(relation, &classes), classes)
    }

    /// The automaton with a state for each class, which has the transitions and the finality of its representative. It
    /// is initial if a state of the class is.
    ///
    /// `merge` gives the entry of a class for one of its representative that has several targets.
    pub(super) fn quotient(
        &self,
        classes: &Renaming,
        mut merge: impl FnMut(&Entry) -> Entry,
    ) -> Nfa {
        let mut posts = Vec::with_capacity(classes.num_new_states());
        let mut finals = SparseSet::new();

        for (class, state) in classes.representatives().enumerate() {
            if self.finals.contains(state) {
                finals.insert(State::from_index(class));
            }

            posts.push(Post::between_classes(
                &self.delta[state],
                |target| classes.get(target),
                &mut merge,
            ));
        }

        let initial = self
            .initial
            .to_sorted()
            .iter()
            .filter_map(|&state| classes.get(state))
            .collect();

        Nfa {
            delta: Delta::from_posts(posts),
            initial,
            finals,
        }
    }

    fn to_lts(&self) -> Lts {
        Lts::from(&self.delta).with_states(self.num_states())
    }

    /// This automaton with `key` of each state.
    pub(crate) fn with_keys<K>(&self, key: impl FnMut(State) -> K) -> Keyed<'_, K> {
        Keyed {
            nfa: self,
            keys: self.states().map(key).collect(),
        }
    }

    fn with_finality(&self) -> Keyed<'_, bool> {
        self.with_keys(|state| self.finals.contains(state))
    }
}

impl IntervalNfa {
    /// The automaton with the states merged that simulate each other and without superfluous transitions, and the new
    /// number of every state.
    ///
    /// It works like [`reduce_by_simulation`](Nfa::reduce_by_simulation) of an automaton over symbols. An interval
    /// stays whole only if no other one divides it.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_simulation(&self, direction: Direction) -> (IntervalNfa, Renaming) {
        let Ok(reduced) = Interval::run_on_symbols(self, None, |nfa, _| {
            Ok::<_, Infallible>(nfa.reduce_by_simulation(direction))
        });

        reduced
    }

    /// The automaton with bisimilar states merged, and the new number of every state.
    ///
    /// It works like [`reduce_by_bisimulation`](Nfa::reduce_by_bisimulation) of an automaton over symbols.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions or 2^32 classes of states.
    #[must_use]
    pub fn reduce_by_bisimulation(&self) -> (IntervalNfa, Renaming) {
        let Ok(reduced) = Interval::run_on_symbols(self, None, |nfa, _| {
            Ok::<_, Infallible>(nfa.reduce_by_bisimulation())
        });

        reduced
    }
}

/// What all states of a class of the first round have.
#[derive(PartialEq, Eq, Hash)]
struct FirstClass<'a, K: Key, T> {
    key: T,
    entries: &'a [Entry<K>],
}

type FirstClasses<'a, K, T> = IndexSet<FirstClass<'a, K, T>, FxBuildHasher>;

/// The transitions of a class to other classes.
struct Signature<K: Key> {
    hash: u64,
    post: Post<K>,
}

/// The merging of the classes of the first round. A class that takes in others keeps its number.
///
/// The first round compares the posts themselves, and most automata have nothing to merge and need no other round. The
/// later ones work on the classes of the first round. When two classes merge, only the classes with a transition to the
/// smaller one are compared again, so a class changes its number a logarithmic number of times.
struct Merging<'a, K: Key, T> {
    classes: &'a FirstClasses<'a, K, T>,
    /// The class of the first round of every state.
    class_of: &'a [State],
    /// The class that each class is in by now.
    merged: Vec<State>,
    /// The classes that are merged form a cycle.
    next_merged: Vec<State>,
    /// The number of classes in each class, 0 for one that is in another class.
    sizes: Vec<usize>,
    /// The classes with a transition to each class.
    sources: Buckets<State>,
    /// The transitions of the classes in `table`, as they were when the class was put there.
    signatures: Vec<Option<Signature<K>>>,
    /// Classes with different keys or signatures.
    ///
    /// A signature is out of date only while its class waits to be compared again. Then it has the number of a class
    /// that is in another one now, so no new signature equals it.
    table: HashTable<State>,
}

impl<'a, K: Key, T: Eq + Hash> Merging<'a, K, T> {
    fn new(classes: &'a FirstClasses<'a, K, T>, class_of: &'a [State]) -> Merging<'a, K, T> {
        let mut sizes = BucketSizes::new(classes.len());

        for class in classes {
            for entry in class.entries {
                for target in entry.targets() {
                    sizes.count(class_of[*target].index());
                }
            }
        }

        let mut sources = sizes.into_buckets(State::default());

        for (source, class) in classes.iter().enumerate() {
            for entry in class.entries {
                for target in entry.targets() {
                    sources.push(class_of[*target].index(), State::from_index(source));
                }
            }
        }

        let merged = State::first(classes.len()).collect::<Vec<_>>();

        Merging {
            classes,
            class_of,
            next_merged: merged.clone(),
            merged,
            sizes: vec![1; classes.len()],
            sources,
            signatures: iter::repeat_with(|| None).take(classes.len()).collect(),
            table: HashTable::with_capacity(classes.len()),
        }
    }

    /// Merges until no two classes are equal and returns the class that each class is in.
    fn run(mut self) -> Vec<State> {
        let mut stack = self.merged.clone();
        let mut is_waiting = vec![true; self.classes.len()];
        let mut union = StateUnion::new();

        while let Some(class) = stack.pop() {
            is_waiting[class] = false;

            let Some(absorbed) = self.compare(class, &mut union) else {
                continue;
            };

            for member in cycle(&self.next_merged, absorbed) {
                for source in self.sources.get(member.index()) {
                    let source = self.merged[*source];

                    if !is_waiting[source] {
                        is_waiting[source] = true;
                        stack.push(source);
                    }
                }
            }

            let kept = self.merged[absorbed];
            self.next_merged.swap(kept.index(), absorbed.index());
        }

        self.merged
    }

    /// Puts a class into the table with its transitions as they are now.
    ///
    /// If an equal class is there, the smaller one of the two gets the number of the other and is returned.
    fn compare(&mut self, class: State, union: &mut StateUnion) -> Option<State> {
        if let Some(old) = self.signatures[class].take()
            && let Ok(slot) = self.table.find_entry(old.hash, |&other| other == class)
        {
            slot.remove();
        }

        let key = &self.classes[class.index()].key;
        let post = self.current_post(class, union);
        let hash = FxBuildHasher.hash_one((key, &*post));

        let signature_of = |class: State| {
            self.signatures[class]
                .as_ref()
                .expect("a class in the table has a signature")
        };
        let is_equal = |&other: &State| {
            self.classes[other.index()].key == *key && signature_of(other).post == post
        };

        match self
            .table
            .entry(hash, is_equal, |&other| signature_of(other).hash)
        {
            Slot::Vacant(slot) => {
                slot.insert(class);
                self.signatures[class] = Some(Signature { hash, post });

                None
            }
            Slot::Occupied(mut slot) => {
                let mut kept = *slot.get();
                let mut absorbed = class;

                if self.sizes[absorbed] > self.sizes[kept] {
                    mem::swap(&mut kept, &mut absorbed);
                    *slot.get_mut() = kept;
                    self.signatures[kept] = self.signatures[absorbed].take();
                }

                self.sizes[kept] += self.sizes[absorbed];
                self.sizes[absorbed] = 0;

                for member in cycle(&self.next_merged, absorbed) {
                    self.merged[member] = kept;
                }

                Some(absorbed)
            }
        }
    }

    /// The transitions of a class to the classes as they are now.
    fn current_post(&self, class: State, union: &mut StateUnion) -> Post<K> {
        let entries = self.classes[class.index()].entries;
        let class_of = |target: State| self.merged[self.class_of[target]];

        Post::between_classes(
            entries,
            |target| Some(class_of(target)),
            |entry| {
                let classes = union.collect(entry.targets().iter().copied().map(class_of));
                Entry::from_sorted(entry.key(), classes)
            },
        )
    }
}

impl<K: Key> Automaton<K> {
    /// Merges the states that have equal keys and, under every symbol, transitions to the same merged states.
    ///
    /// The keys belong to the states 0, 1, 2 and so on, and there is one for every state. For an NFA, the key of a
    /// state is whether it is final. The states of a transducer are kept apart by their levels, too.
    ///
    /// Merged states are bisimilar, so the [quotient](Automaton::merged) has the same language, and the merged states
    /// simulate the same states as before. This is far cheaper than the simulation, but finds no equivalent states that
    /// lie on different cycles.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 1), (2, b'a', 3)].into(),
    ///     initial: [0, 2].into(),
    ///     finals: [1, 3].into(),
    /// };
    ///
    /// // The final states have no transitions, so they are merged, and then the other two are.
    /// let classes = nfa.identical_successor_classes(nfa.states().map(|q| nfa.finals.contains(q)));
    /// assert_eq!(nfa.merged(&classes).num_states(), 2);
    /// ```
    #[must_use]
    pub fn identical_successor_classes<T: Eq + Hash>(
        &self,
        keys: impl IntoIterator<Item = T, IntoIter: ExactSizeIterator>,
    ) -> Renaming {
        let keys = keys.into_iter();
        let mut classes: FirstClasses<'_, K, T> =
            IndexSet::with_capacity_and_hasher(keys.len(), FxBuildHasher);

        let class_of: Vec<State> = keys
            .enumerate()
            .map(|(state, key)| {
                let entries = &*self.delta[State::from_index(state)];
                let (class, _) = classes.insert_full(FirstClass { key, entries });

                State::from_index(class)
            })
            .collect();

        if classes.len() == class_of.len() {
            return Renaming::merging(classes.len(), class_of.iter().map(|class| class.index()));
        }

        let merged = Merging::new(&classes, &class_of).run();

        Renaming::merging(
            classes.len(),
            class_of.iter().map(|class| merged[*class].index()),
        )
    }
}

/// The system with the same states and transitions.
///
/// # Panics
///
/// If there are more than [`MAX_TRANSITIONS`](State::MAX_TRANSITIONS) transitions.
impl From<&Delta> for Lts {
    fn from(delta: &Delta) -> Lts {
        State::assert_transitions(delta.num_transitions());

        let posts = delta.posts().iter();
        let posts = posts.map(|post| post.iter().map(|entry| (entry.key(), entry.targets())));

        Lts::from_posts(delta.used_keys(), posts)
    }
}

/// The members of the cycle that `first` is on.
fn cycle(next: &[State], first: State) -> impl Iterator<Item = State> {
    iter::successors(Some(first), move |state| {
        Some(next[*state]).filter(|&next| next != first)
    })
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::nfa::RandomShape;

    /// The quotient by some pairs of states is the one by all of them.
    #[test]
    fn quotient_by_pairs() {
        for seed in 0..2000 {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
            let num_states = rng.random_range(1..30);
            let mut nfa = Nfa::with_states(num_states);
            nfa.initial.insert(0);

            for _ in 0..rng.random_range(0..4 * num_states) {
                let [source, target] =
                    [(); 2].map(|()| State::from_index(rng.random_range(0..num_states)));

                nfa.delta
                    .insert(source, Symbol::new(rng.random_range(0..3)), target);
            }

            nfa.finals = nfa.states().filter(|_| rng.random_bool(0.3)).collect();

            if let Some((reduced, renaming)) = nfa.with_finality().quotient_by_pairs(&nfa.to_lts())
            {
                let (expected, expected_renaming) = nfa.quotient_by_all_classes(&nfa.simulation());
                assert_eq!(renaming, expected_renaming);
                assert!(reduced.is_identical(&expected));
            }
        }
    }

    #[test]
    fn entries_without_targets() {
        let mut nfa = Nfa::new();
        let [p, q] = [0, 1].map(State::from);
        let [a, b] = [0, 1].map(Symbol::new);
        for symbol in [a, b] {
            nfa.delta.insert(p, symbol, q);
        }

        nfa.delta.insert(q, b, q);
        nfa.delta.posts_mut()[p].entries_mut()[0].remove(q);

        let (reduced, renaming) = nfa.reduce_by_simulation(Direction::Forward);
        assert!(renaming.new_states().eq([Some(p); 2]));
        assert_eq!(reduced.delta[p].len(), 1);
        assert_eq!(reduced.delta[p].targets(b), [p]);
    }

    #[test]
    fn limited_steps() {
        let automata = (0..200).map(|seed| {
            let num_states = 1 + seed % 11;
            let shape = RandomShape {
                num_states,
                num_symbols: 1 + seed % 3,
                num_transitions: seed % (2 * num_states),
                num_finals: 1 + seed % 4,
            };

            Nfa::random(shape, 0)
        });

        let mut is_too_long = false;

        for nfa in automata.chain([Nfa::new()]) {
            let classes = nfa.bisimulation();
            let within = |max_steps| nfa.with_finality().bisimulation_within(max_steps);
            assert_eq!(within(usize::MAX), Some(classes.clone()));

            // The first round reads all transitions at most, and no more than that follow for each further class.
            let enough = nfa.delta.num_transitions() * (classes.num_new_states() + 1);
            assert_eq!(within(enough), Some(classes.clone()));

            let least = (0..=enough).find(|&limit| within(limit).is_some()).unwrap();
            assert_eq!(within(least), Some(classes));
            is_too_long |= least > 0;
        }

        assert!(is_too_long);
    }

    #[cfg(feature = "state64")]
    #[test]
    #[should_panic(expected = "at most 2^32 blocks")]
    fn move_to_a_block_with_a_wide_number() {
        Move::new(Symbol::new(1), Block::from(1 << 32));
    }
}
