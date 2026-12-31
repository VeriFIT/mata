//! Transducers with their tapes in the opposite order.
//!
//! [`reverted`](Transducer::reverted) turns all transitions around, which also reverses the words. An [`Inversion`]
//! keeps the words. It turns around only the part of a run between two states on level 0, its head and its tail.

use std::collections::hash_map;
use std::mem;

use mata_types::ids::OptionalState;
use rustc_hash::FxHashMap;

use super::{JumpMode, Levels, ReadAs, Transducer};
use crate::delta::{Post, PostBuilder};
use crate::nfa::Predecessors;
use crate::{Automaton, Delta, Key, Level, SparseSet, State, Symbol, Transition};

impl<K: Key> Transducer<K> {
    /// The reversed transducer, whose runs are those of this one from the end to the start.
    ///
    /// It reads all words backwards and has the tapes in the opposite order. The states keep their numbers. With
    /// [`inverted`](Transducer::inverted), only the order of the tapes changes.
    #[doc(alias = "reverse")]
    #[must_use]
    pub fn reverted(&self) -> Transducer<K> {
        let num_levels = self.levels.num_levels();

        let levels = self
            .automaton
            .states()
            .map(|state| self.levels.level(state).inverted(num_levels));

        Transducer {
            automaton: self.automaton.reverted(),
            levels: Levels::new(num_levels, levels),
        }
    }

    /// The transducer with the tapes in the opposite order, which reads the same words from them.
    ///
    /// A state after level 0 gets a copy for every pair of states on level 0 between which it lies.
    ///
    /// ```
    /// use mata_core::Nft;
    /// use mata_core::nft::InsertError;
    ///
    /// // Relates the words over the first symbol to the words over the second one of the same length.
    /// let replace = |symbols: &[u8; 2]| {
    ///     let mut nft = Nft::empty_word(2)?;
    ///     nft.insert_transition(0, symbols, 0)?;
    ///
    ///     Ok::<Nft, InsertError>(nft)
    /// };
    ///
    /// let inverted = replace(b"ab")?.inverted();
    /// assert!(inverted.is_equivalent_to(&replace(b"ba")?)?);
    /// # Ok::<(), InsertError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn inverted(&self) -> Transducer<K> {
        self.read_as(JumpMode::default()).inverted()
    }
}

/// How the runs from a head come to a state after level 0.
#[derive(Clone, Copy, Debug)]
struct Visit {
    head: OptionalState,
    /// The position of the first transition from the head to the state in `head_moves`, or their number if there is
    /// none.
    first_move: usize,
}

/// A transition from a state after level 0 to a tail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct End<K> {
    tail: State,
    state: State,
    key: K,
}

/// The inverted transducer.
struct Output<K: Key> {
    mode: JumpMode,
    levels: Levels,
    posts: Vec<Post<K>>,
    /// The transitions of the current head, and then those of one state after another.
    moves: Vec<(K, State)>,
    /// The transitions of the other states without a post.
    transitions: Vec<Transition<K>>,
    /// The states before the last level of a jump, by its source and its target.
    last_steps: FxHashMap<[State; 2], State>,
    builder: K::Builder,
}

impl<K: Key> Output<K> {
    fn add_state(&mut self, level: Level) -> State {
        let state = State::from_index(self.levels.len());
        self.levels.push(level);

        state
    }

    /// Adds a transition that reads what the original one did, whose `key` came from the last level now.
    fn add_transition(&mut self, source: State, key: K, target: State) {
        let level = |state| self.levels.level(state);

        if self.mode != JumpMode::AppendDontCares
            || key.is_epsilon()
            || self.levels.are_adjacent(level(source), level(target))
        {
            self.push(source, key, target);
            return;
        }

        let last_level = Level::from_index(self.levels.end(level(target)) - 1);

        let last_step = match self.last_steps.entry([source, target]) {
            hash_map::Entry::Occupied(last_step) => *last_step.get(),
            hash_map::Entry::Vacant(place) => {
                let last_step = *place.insert(State::from_index(self.levels.len()));
                self.levels.push(last_level);
                self.push(source, Symbol::DONT_CARE.into(), last_step);

                last_step
            }
        };

        self.push(last_step, key, target);
    }

    fn push(&mut self, source: State, key: K, target: State) {
        if self.levels.level(source) == Level::ZERO {
            self.moves.push((key, target));
        } else {
            self.transitions.push(Transition::new(source, key, target));
        }
    }

    /// Writes the posts of the current head and of the states since the last call, all of which have a transition.
    fn write_posts(&mut self, head: State) {
        self.moves.sort_unstable();
        self.posts[head] = self.builder.build_sorted(&self.moves);
        self.transitions.sort_unstable();

        for run in self.transitions.chunk_by(|a, b| a.source == b.source) {
            debug_assert_eq!(run[0].source.index(), self.posts.len());
            self.moves.clear();
            self.moves.extend(run.iter().map(|t| (t.symbol, t.target)));
            self.posts.push(self.builder.build_sorted(&self.moves));
        }

        self.moves.clear();
        self.transitions.clear();
    }
}

/// The runs from a state on level 0, the head, to the next one, the tail, are inverted together. The states on them get
/// copies of their own.
///
/// If one copy were shared by all pairs of heads and tails, a run could go through it from the inverted transitions of
/// one pair to those of another one.
struct Inversion<'a, K: Key> {
    nft: &'a Transducer<K>,
    /// The sources of all transitions, if there can be some between states after level 0.
    predecessors: Option<&'a Predecessors>,
    /// For every state on level 0 its copy, and for the others the one that they got last.
    copies: Vec<State>,
    /// The transitions of the current head to states after level 0, sorted.
    head_moves: Vec<(State, K)>,
    /// For every state after level 0 how the last head came to it.
    visits: Vec<Visit>,
    /// The transitions to level 0 after the current head, sorted.
    ends: Vec<End<K>>,
    /// The states between the current head and the current tail.
    between: Vec<State>,
    stack: Vec<State>,
    output: Output<K>,
}

impl<'a, K: Key> Inversion<'a, K> {
    fn new(
        ReadAs { nft, mode }: ReadAs<'a, K>,
        predecessors: Option<&'a Predecessors>,
    ) -> Inversion<'a, K> {
        let not_visited = Visit {
            head: OptionalState::NONE,
            first_move: 0,
        };

        Inversion {
            nft,
            predecessors,
            copies: vec![State::default(); nft.num_states()],
            head_moves: Vec::new(),
            visits: vec![not_visited; nft.num_states()],
            ends: Vec::new(),
            between: Vec::new(),
            stack: Vec::new(),
            output: Output {
                mode,
                levels: Levels::empty(nft.levels.num_levels()),
                posts: Vec::with_capacity(nft.num_states()),
                moves: Vec::new(),
                transitions: Vec::new(),
                last_steps: FxHashMap::default(),
                builder: K::Builder::default(),
            },
        }
    }

    fn run(mut self) -> Transducer<K> {
        for head in self.nft.round_starts() {
            self.copies[head] = self.output.add_state(Level::ZERO);
            self.output.posts.push(Post::new());
        }

        for head in self.nft.round_starts() {
            self.invert_from(head);
        }

        let copies = |states: &SparseSet| states.iter().map(|&state| self.copies[state]).collect();

        Transducer {
            automaton: Automaton {
                initial: copies(&self.nft.automaton.initial),
                finals: copies(&self.nft.automaton.finals),
                delta: Delta::from_posts(self.output.posts),
            },
            levels: self.output.levels,
        }
    }

    fn invert_from(&mut self, head: State) {
        self.head_moves.clear();

        for entry in &self.nft.automaton.delta[head] {
            for &target in entry.targets() {
                if self.nft.levels.level(target) == Level::ZERO {
                    let [head, tail] = [head, target].map(|state| self.copies[state]);
                    self.output.add_transition(head, entry.key(), tail);
                } else {
                    self.head_moves.push((target, entry.key()));
                }
            }
        }

        self.head_moves.sort_unstable();
        self.find_ends(head);
        let ends = mem::take(&mut self.ends);

        for ends in ends.chunk_by(|a, b| a.tail == b.tail) {
            self.invert_between(head, ends);
        }

        self.ends = ends;
        self.output.write_posts(self.copies[head]);
    }

    /// Finds the states after `head` and before the next level 0, and their transitions to level 0.
    fn find_ends(&mut self, head: State) {
        let head = OptionalState::from(head);
        self.ends.clear();

        for (first_move, &(state, _)) in self.head_moves.iter().enumerate() {
            if self.visits[state].head != head {
                self.visits[state] = Visit { head, first_move };
                self.stack.push(state);
            }
        }

        while let Some(state) = self.stack.pop() {
            for entry in &self.nft.automaton.delta[state] {
                for &target in entry.targets() {
                    if self.nft.levels.level(target) == Level::ZERO {
                        self.ends.push(End {
                            tail: target,
                            state,
                            key: entry.key(),
                        });
                    } else if self.visits[target].head != head {
                        self.visits[target] = Visit {
                            head,
                            first_move: self.head_moves.len(),
                        };

                        self.stack.push(target);
                    }
                }
            }
        }

        self.ends.sort_unstable();
    }

    /// Inverts the runs from `head` to one tail, which end as the `ends` say.
    fn invert_between(&mut self, head: State, ends: &[End<K>]) {
        let first_copy = self.output.levels.len();
        self.between.clear();

        let mut ends_by_state = ends.chunk_by(|a, b| a.state == b.state);

        for ends in ends_by_state.clone() {
            self.copy_state(ends[0].state);
        }

        while let Some(state) = self.stack.pop() {
            let sources = self.predecessors.map_or(&[][..], |all| all.of(state));

            for &predecessor in sources {
                if self.visits[predecessor].head.get() == Some(head)
                    && self.copies[predecessor].index() < first_copy
                {
                    self.copy_state(predecessor);
                }
            }
        }

        let [head, tail] = [head, ends[0].tail].map(|state| self.copies[state]);

        for &state in &self.between {
            let copy = self.copies[state];

            // The states with transitions to the tail were copied first.
            for end in ends_by_state.next().unwrap_or_default() {
                self.output.add_transition(head, end.key, copy);
            }

            if self.predecessors.is_some() {
                for (key, target) in self.nft.automaton.delta[state].moves() {
                    let target = self.copies[target];

                    if target.index() >= first_copy {
                        self.output.add_transition(target, key, copy);
                    }
                }
            }

            let moves = &self.head_moves[self.visits[state].first_move..];

            for &(_, key) in moves.iter().take_while(|&&(target, _)| target == state) {
                self.output.add_transition(copy, key, tail);
            }
        }
    }

    /// Adds a copy of a state between the current head and the current tail.
    fn copy_state(&mut self, state: State) {
        let level = self.nft.levels.level(state);
        let level = level.inverted(self.nft.levels.num_levels());
        self.copies[state] = self.output.add_state(level);
        self.between.push(state);
        self.stack.push(state);
    }
}

impl<K: Key> ReadAs<'_, K> {
    /// Does the same as [`inverted`](Transducer::inverted) for jumps that read what the mode says.
    #[must_use]
    pub fn inverted(self) -> Transducer<K> {
        // With two levels, every transition leaves or enters level 0.
        let has_inner = self.nft.levels.num_levels() > 2;
        let predecessors = has_inner.then(|| self.nft.automaton.predecessors());

        Inversion::new(self, predecessors.as_ref()).run()
    }
}
