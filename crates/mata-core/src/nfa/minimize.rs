//! Minimal deterministic automata.
//!
//! [`hopcroft`] starts with the final states and the others as two blocks and splits blocks until the states of each
//! one have transitions to the same blocks. The other way is the algorithm of Brzozowski, which determinizes the
//! reversed automaton and then the reversed result.

use std::borrow::Cow;

use indexmap::IndexSet;
use mata_types::collections::partition::{Block, Partition};
use mata_types::collections::slices::Buckets;
use mata_types::number;
use rustc_hash::FxBuildHasher;
use thiserror::Error;

use super::{Determinization, Epsilon};
use crate::{Automaton, Key, LimitExceeded, Limits, Nfa, Renaming, State, Symbol};

/// An algorithm for the minimal deterministic automaton of a language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Minimization {
    /// Determinizes the automaton if it has to, and merges the states that accept the same words by the algorithm of
    /// Hopcroft. This is the default.
    #[default]
    Hopcroft,
    /// Determinizes the reversed automaton and then the reversed result. It may take exponential time even for a
    /// deterministic automaton.
    Brzozowski,
}

/// How an automaton is minimized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MinimizationOptions {
    /// The algorithm.
    pub algorithm: Minimization,
    /// Which transitions read nothing. The result has none of them.
    pub epsilon: Epsilon,
}

/// The automaton has several initial states, none, or a state with several transitions under one symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("the automaton is not deterministic")]
pub struct NotDeterministic;

impl<K: Key> Automaton<K> {
    /// The minimal deterministic automaton for the language of this automaton.
    ///
    /// Every state of it lies on an accepting run, so a state may lack transitions under some symbols. For the empty
    /// language, it is one initial state without transitions.
    ///
    /// An automaton that is not deterministic is determinized first, which can take exponential time.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The words over a and b that end with a.
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 0), (0, b'b', 0), (0, b'a', 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// let minimal = nfa.minimize();
    /// assert!(minimal.is_minimal());
    /// assert_eq!((minimal.num_states(), minimal.delta.num_transitions()), (2, 4));
    /// ```
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](crate::State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn minimize(&self) -> Automaton<K> {
        self.minimize_with(MinimizationOptions::default())
    }

    /// Does the same as [`minimize`](Automaton::minimize) with the given options.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](crate::State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn minimize_with(&self, options: MinimizationOptions) -> Automaton<K> {
        let automaton = self.without_epsilon(options.epsilon);

        match options.algorithm {
            Minimization::Hopcroft => {
                Limits::unlimited(|limits| automaton.merge_all_equivalent(limits))
            }
            Minimization::Brzozowski => {
                // Every step frees the automaton before it. In one chain of calls, all of them would live until the
                // end.
                let mut automaton = automaton.reverted();
                automaton = automaton.determinize_with(Determinization::over_symbols());
                automaton = automaton.reverted();

                automaton.determinize_with(Determinization::over_symbols())
            }
        }
    }

    /// Does the same as [`minimize`](Automaton::minimize), but gives up if the minimal automaton or a DFA on the way
    /// exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn minimize_within(&self, limits: &Limits) -> Result<Automaton<K>, LimitExceeded> {
        self.without_epsilon(Epsilon::default())
            .merge_all_equivalent(limits)
    }

    /// Does the same as [`minimize_within`](Automaton::minimize_within) with [`EPSILON`](crate::Symbol::EPSILON) as a
    /// symbol like the others.
    pub(crate) fn merge_all_equivalent(
        &self,
        limits: &Limits,
    ) -> Result<Automaton<K>, LimitExceeded> {
        let trimmed = self.to_trimmed();

        if trimmed.num_states() == 0 {
            limits.check_size(1, 0)?;
            return Ok(Automaton::empty_dfa());
        }

        let dfa = if trimmed.is_deterministic() {
            trimmed
        } else {
            // Every set of useful states is a useful state.
            Cow::Owned(trimmed.determinize_limited(Determinization::over_symbols(), limits)?)
        };

        let (minimal, _) = K::run_on_symbols(&dfa, None, |dfa, _| {
            dfa.check_input(limits)?;
            Ok(merge_equivalent(dfa).expect("the automaton is deterministic"))
        })?;

        minimal.check_limits(limits)?;

        Ok(minimal)
    }

    /// This deterministic automaton with the states merged that accept the same words, and the new number of every
    /// state, by Hopcroft's algorithm.
    ///
    /// The result is minimal if every state lies on an accepting run. An automaton without transitions and with at most
    /// one initial state is returned as it is.
    ///
    /// ```
    /// use mata_core::{Nfa, State};
    ///
    /// let dfa = Nfa {
    ///     delta: [(0, b'a', 1), (0, b'b', 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [1, 2].into(),
    /// };
    ///
    /// let (minimal, renaming) = dfa.minimize_dfa()?;
    /// assert_eq!(minimal.num_states(), 2);
    /// assert_eq!(renaming.get(2), Some(State::from(1)));
    /// # Ok::<(), mata_core::nfa::NotDeterministic>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`NotDeterministic`] unless every state has at most one transition under each symbol and exactly one state is
    /// initial. An automaton without transitions may also have no initial state.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](crate::State::MAX_TRANSITIONS) transitions.
    pub fn minimize_dfa(&self) -> Result<(Automaton<K>, Renaming), NotDeterministic> {
        if self.delta.is_empty() && self.initial.len() <= 1 {
            return Ok((
                self.clone(),
                Renaming::keeping(&vec![true; self.num_states()]),
            ));
        }

        if self.initial.len() != 1 {
            return Err(NotDeterministic);
        }

        K::run_on_symbols(self, None, |dfa, _| {
            merge_equivalent(dfa).ok_or(NotDeterministic)
        })
    }

    /// Whether this is the minimal deterministic automaton for its language, as [`minimize`](Automaton::minimize) gives
    /// it, up to the numbers of the states.
    ///
    /// [`EPSILON`](crate::Symbol::EPSILON) is a symbol like the others here.
    ///
    /// # Panics
    ///
    /// If there are more than [`MAX_TRANSITIONS`](crate::State::MAX_TRANSITIONS) transitions.
    #[must_use]
    pub fn is_minimal(&self) -> bool {
        let num_states = self.num_states();

        if self.finals.is_empty() {
            return self.initial.len() == 1 && num_states == 1 && self.delta.is_empty();
        }

        self.useful_states().len() == num_states
            && self.initial.len() == 1
            && K::run_on_symbols(self, None, |dfa, _| {
                // The merged automaton is not needed, so it is not built.
                hopcroft(dfa, [&*dfa.finals])
                    .filter(|classes| classes.num_new_states() == num_states)
                    .map(|_| (Nfa::new(), ()))
                    .ok_or(NotDeterministic)
            })
            .is_ok()
    }
}

/// The quotient of a deterministic automaton by the equivalence of states, or nothing if a state does not have exactly
/// one target under each symbol of its post.
fn merge_equivalent(dfa: &Nfa) -> Option<(Nfa, Renaming)> {
    let classes = hopcroft(dfa, [&*dfa.finals])?;
    let merged = dfa.quotient(&classes, |_| {
        unreachable!("a state has one target under each symbol")
    });

    Some((merged, classes))
}

number! {
    /// A transition, by its position among all transitions of the automaton.
    Edge
}

/// A partition with the list of its blocks that have marked items.
struct Marked<T> {
    partition: Partition<T>,
    blocks: Vec<Block>,
}

impl<T: Copy + Default + Into<usize>> Marked<T> {
    fn new(partition: Partition<T>) -> Marked<T> {
        Marked {
            partition,
            blocks: Vec::new(),
        }
    }

    /// Marks `item`, which is not marked yet.
    #[inline]
    fn mark(&mut self, item: T) {
        if self.partition.mark(item) {
            self.blocks.push(self.partition.block_of(item));
        }
    }
}

struct HopcroftRefinement {
    sources: Vec<State>,
    /// The transitions into each state.
    incoming: Buckets<Edge>,
    states: Marked<State>,
    /// The transitions with the same symbol and block of the target are a block, a splitter.
    edges: Marked<Edge>,
    /// The splitters that are not processed yet.
    splitters: Vec<Block>,
}

impl HopcroftRefinement {
    fn new(nfa: &Nfa) -> Option<HopcroftRefinement> {
        let num_edges = nfa.delta.num_transitions();
        State::assert_transitions(num_edges);

        let mut sources = Vec::with_capacity(num_edges);
        let mut targets = Vec::with_capacity(num_edges);
        let mut splitter_of = Vec::with_capacity(num_edges);
        let mut symbols: IndexSet<Symbol, FxBuildHasher> = IndexSet::default();

        for (source, post) in nfa.delta.posts().iter().enumerate() {
            // Posts tend to have the same symbols in the same order, which saves most of the searches.
            let mut expected = 0;

            for entry in post {
                let &[target] = entry.targets() else {
                    return None;
                };

                let symbol = entry.key();

                if symbols.get_index(expected) != Some(&symbol) {
                    (expected, _) = symbols.insert_full(symbol);
                }

                sources.push(State::from_index(source));
                targets.push(target);
                splitter_of.push(Block::from(expected));
                expected += 1;
            }
        }

        let edges = (0..num_edges).map(Edge::from);
        let items = targets.iter().map(|target| target.index());
        let incoming = Buckets::from_items(nfa.num_states(), items.zip(edges.clone()));
        // The partitions need the memory.
        drop(targets);

        Some(HopcroftRefinement {
            sources,
            incoming,
            states: Marked::new(Partition::new(
                1,
                vec![Block::default(); nfa.num_states()],
                nfa.states(),
            )),
            edges: Marked::new(Partition::new(symbols.len(), splitter_of, edges)),
            splitters: (0..symbols.len()).map(Block::from).collect(),
        })
    }

    /// Splits the blocks with marked states, and with each block the splitters that enter its smaller half.
    fn split_marked(&mut self) {
        while let Some(block) = self.states.blocks.pop() {
            let Some(new) = self.states.partition.split(block) else {
                continue;
            };

            let smaller = if self.states.partition.items(block).len()
                < self.states.partition.items(new).len()
            {
                block
            } else {
                new
            };

            for state in self.states.partition.items(smaller) {
                for &edge in self.incoming.get(state.index()) {
                    self.edges.mark(edge);
                }
            }

            while let Some(splitter) = self.edges.blocks.pop() {
                if let Some(new) = self.edges.partition.split(splitter) {
                    self.splitters.push(new);
                }
            }
        }
    }
}

/// The renaming that merges the states of each block of a partition, by Hopcroft's algorithm on partial transition
/// functions.
///
/// It is the coarsest partition that separates the states of each group from the others and in which the states of a
/// block have, under every symbol, transitions to the same block or none.
///
/// Nothing if a state does not have exactly one target under each symbol of its post.
///
/// A splitter is the set of all transitions under one symbol into one block. The blocks are split into the states with
/// a transition in the splitter and those without one, for every splitter in turn. When a block is split, so are the
/// splitters that enter it, and only the smaller half of the block gives new ones to process.
///
/// This is the algorithm of Valmari and Lehtinen, "Efficient Minimization of DFAs with Partial Transition Functions"
/// (STACS 2008). It takes `O(m log n)` steps for `n` states and `m` transitions.
pub(super) fn hopcroft<'a>(
    nfa: &Nfa,
    groups: impl IntoIterator<Item = &'a [State]>,
) -> Option<Renaming> {
    let mut refinement = HopcroftRefinement::new(nfa)?;

    for group in groups {
        for &state in group {
            refinement.states.mark(state);
        }

        refinement.split_marked();
    }

    while let Some(splitter) = refinement.splitters.pop() {
        for &edge in refinement.edges.partition.items(splitter) {
            refinement.states.mark(refinement.sources[edge]);
        }

        refinement.split_marked();
    }

    let partition = refinement.states.partition;
    let blocks = nfa.states().map(|state| partition.block_of(state).index());

    Some(Renaming::merging(partition.num_blocks(), blocks))
}
