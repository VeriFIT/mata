//! Residual reductions.
//!
//! The states of a subset construction stand for sets of states of the original automaton, their macrostates. A state
//! is covered by others if its macrostate is the union of theirs. It then accepts what they accept together, so the
//! transitions to it may go to all of them instead, and it is not needed any more.
//!
//! In an automaton that is deterministic when it is read backwards, no other states are superfluous in this way. What
//! is left of its subset construction are the states of the canonical residual automaton of Denis, Lemay and Terlutte,
//! "Residual Finite State Automata" (2002).

use std::cmp::{Ordering, Reverse};
use std::slice;

use mata_types::collections::bits::WORD_BITS;
use mata_types::collections::slices::{SliceTable, Slices};

use super::chunk::{self, Chunk};
use super::{Determinization, Direction, Epsilon};
use crate::delta::{Entry, Post, StateUnion};
use crate::{KeyGroups, Limits, Nfa, State};

/// When a subset construction gives up the states that others cover.
///
/// Neither way is always the faster one. As many states lie on accepting runs either way, but their numbers and
/// transitions may differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ResidualConstruction {
    /// When the construction has ended. This is the default.
    #[default]
    After,
    /// As soon as they are covered. The construction does not go on from them.
    During,
}

/// How a residual automaton is built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ResidualOptions {
    /// Whether the states accept residuals of the language, or of the language read backwards.
    pub direction: Direction,
    /// When covered states are given up.
    pub construction: ResidualConstruction,
    /// Which transitions read nothing. The result has none of them.
    pub epsilon: Epsilon,
}

/// How much of a macrostate the smaller ones cover.
struct Item {
    /// The number of states in the macrostate.
    len: usize,
    /// The states of the macrostate that are not in those of the states in `covering`.
    rest: Vec<Chunk>,
    /// The uncovered states with a macrostate in this one, but only those found until this one was covered. For an
    /// uncovered state, some of them may be covered by now. They are sorted.
    covering: Vec<State>,
    is_covered: bool,
}

/// The comparison of a macrostate with smaller ones.
struct Comparison {
    /// The bits of its states, all zeros between two comparisons.
    states: Vec<u64>,
    /// The bits of its states that no smaller macrostate had so far. Only the words with states count.
    rest: Vec<u64>,
}

impl Comparison {
    /// For macrostates of an automaton with `num_states` states.
    fn new(num_states: usize) -> Comparison {
        let num_words = num_states.div_ceil(WORD_BITS);

        Comparison {
            states: vec![0; num_words],
            rest: vec![0; num_words],
        }
    }

    fn start(&mut self, macrostate: &[Chunk]) {
        for chunk in macrostate {
            self.states[chunk.word] = chunk.bits;
            self.rest[chunk.word] = chunk.bits;
        }
    }

    /// Adds a smaller macrostate if it is in this one, and returns whether it is.
    #[inline]
    fn add(&mut self, other: &[Chunk]) -> bool {
        let is_subset = other
            .iter()
            .all(|chunk| chunk.bits & !self.states[chunk.word] == 0);

        if is_subset {
            for chunk in other {
                self.rest[chunk.word] &= !chunk.bits;
            }
        }

        is_subset
    }

    /// Ends the comparison and returns the states that no smaller macrostate had.
    fn finish(&mut self, macrostate: &[Chunk]) -> Vec<Chunk> {
        for chunk in macrostate {
            self.states[chunk.word] = 0;
        }

        macrostate
            .iter()
            .map(|chunk| Chunk {
                bits: self.rest[chunk.word],
                word: chunk.word,
            })
            .filter(|chunk| chunk.bits != 0)
            .collect()
    }
}

/// The macrostates that a construction has found, and which of them are covered.
struct Macrostates {
    /// The macrostate of every state.
    sets: SliceTable<State>,
    /// The macrostates once more, for comparisons.
    chunks: Slices<Chunk>,
    comparison: Comparison,
    items: Vec<Item>,
    uncovered: Vec<State>,
    covered: Vec<State>,
}

impl Macrostates {
    /// Compares the macrostate of a new state with the others. Returns the older states that it helps to cover.
    fn compare(&mut self, state: State) -> Vec<State> {
        let states = self.sets.get(state.index());
        self.chunks.push(chunk::of_sorted(states));

        let macrostate = self.chunks.get(state.index());
        let mut covering = Vec::new();
        let mut covered = Vec::new();
        self.comparison.start(macrostate);

        for &other_state in &self.uncovered {
            let other = self.chunks.get(other_state.index());
            let other_item = &mut self.items[other_state];

            match other_item.len.cmp(&states.len()) {
                Ordering::Less if self.comparison.add(other) => {
                    covering.push(other_state);
                }
                Ordering::Greater if chunk::is_subset(macrostate, other) => {
                    other_item.covering.push(state);
                    chunk::remove(&mut other_item.rest, macrostate);

                    if other_item.rest.is_empty() {
                        covered.push(other_state);
                    }
                }
                _ => {}
            }
        }

        let rest = self.comparison.finish(macrostate);
        let is_covered = rest.is_empty();
        self.items.push(Item {
            len: states.len(),
            rest,
            covering,
            is_covered,
        });

        for &state in &covered {
            self.cover(state);
        }

        if !covered.is_empty() {
            self.uncovered
                .retain(|state| !self.items[*state].is_covered);
        }

        // A covered state helps no larger macrostate, whose union had the states that cover it before.
        if is_covered {
            self.covered.push(state);
        } else {
            self.uncovered.push(state);
        }

        covered
    }

    /// Marks a state as covered. The states that cover it or another state stay uncovered ones.
    fn cover(&mut self, state: State) {
        let mut covering = Vec::new();

        for &other in &self.items[state].covering {
            let other_item = &self.items[other];

            if other_item.is_covered {
                covering.extend_from_slice(&other_item.covering);
            } else {
                covering.push(other);
            }
        }

        covering.sort_unstable();
        covering.dedup();

        for other in &self.covered {
            let other_covering = &mut self.items[*other].covering;

            if let Ok(index) = other_covering.binary_search(&state) {
                other_covering.remove(index);
                other_covering.extend_from_slice(&covering);
                other_covering.sort_unstable();
                other_covering.dedup();
            }
        }

        let item = &mut self.items[state];
        item.covering = covering;
        item.is_covered = true;
        self.covered.push(state);
    }
}

/// A subset construction that gives up covered states while it goes on.
struct Construction<'a> {
    nfa: &'a Nfa,
    residual: Nfa,
    macrostates: Macrostates,
    /// The states whose transitions are missing.
    stack: Vec<State>,
}

impl<'a> Construction<'a> {
    fn new(nfa: &'a Nfa) -> Construction<'a> {
        Construction {
            nfa,
            residual: Nfa::new(),
            macrostates: Macrostates {
                sets: SliceTable::new(),
                chunks: Slices::new(),
                comparison: Comparison::new(nfa.num_states()),
                items: Vec::new(),
                uncovered: Vec::new(),
                covered: Vec::new(),
            },
            stack: Vec::new(),
        }
    }

    fn run(mut self) -> Nfa {
        let initial = self.state_of(&self.nfa.initial.to_sorted());
        self.residual.initial.insert(initial);

        let mut union = StateUnion::new();
        let mut groups = KeyGroups::new();

        while let Some(source) = self.stack.pop() {
            let macrostate = self.macrostates.sets.get(source.index());
            groups.start(macrostate.iter().map(|&state| &self.nfa.delta[state]));

            while let Some((symbol, entries)) = groups.next_group() {
                let targets = union.unite(entries.iter().map(|entry| entry.targets()));

                if targets.is_empty() {
                    continue;
                }

                let target = self.state_of(targets);

                // A covered state loses its transitions in the end.
                if !self.macrostates.items[source].is_covered {
                    let entry = Entry::with_target(symbol, target);
                    self.residual.delta.insert_entry(source, entry);
                }
            }
        }

        let covered = self.macrostates.covered.iter().map(|&state| {
            let item = &self.macrostates.items[state];
            (state, &*item.covering)
        });
        self.residual.redirect_covered(covered);

        self.residual
    }

    /// The state of a macrostate, which is a new one if the macrostate is.
    fn state_of(&mut self, macrostate: &[State]) -> State {
        let (index, is_new) = self.macrostates.sets.find_or_insert(macrostate);

        if !is_new {
            return State::from_index(index);
        }

        let state = self.residual.add_state();

        for covered in self.macrostates.compare(state) {
            let covering = &self.macrostates.items[covered].covering;
            self.residual.replace_covered(covered, covering);
        }

        if !self.macrostates.items[state].is_covered {
            if self.nfa.is_accepting(macrostate) {
                self.residual.finals.insert(state);
            }

            self.stack.push(state);
        }

        state
    }
}

/// A state of the subset construction.
struct Candidate {
    state: State,
    /// The number of states in its macrostate.
    len: usize,
    is_visited: bool,
    is_covered: bool,
}

/// A covered state while the states that cover it are visited.
struct Open {
    index: usize,
    /// The states that cover it, of which others may turn out to be covered too.
    covering: Vec<usize>,
    num_visited: usize,
}

/// A search for the covered states of a finished subset construction.
struct Coverage {
    /// The largest macrostates come first, so all macrostates in one of them come after it.
    candidates: Vec<Candidate>,
    /// The macrostates of the candidates.
    macrostates: Slices<Chunk>,
    comparison: Comparison,
    /// The covered states with the uncovered ones that cover them.
    covered: Vec<(State, Vec<State>)>,
}

impl Coverage {
    /// The macrostates are of an automaton with `num_states` states.
    fn new(macrostates: &Slices<Chunk>, num_states: usize) -> Coverage {
        let mut candidates = macrostates
            .iter()
            .enumerate()
            .map(|(state, macrostate)| Candidate {
                state: State::from_index(state),
                len: macrostate.iter().map(|chunk| chunk.len()).sum(),
                is_visited: false,
                is_covered: false,
            })
            .collect::<Vec<_>>();

        candidates.sort_by_key(|candidate| Reverse(candidate.len));

        let macrostates = candidates
            .iter()
            .map(|candidate| macrostates.get(candidate.state.index()).iter().copied())
            .collect::<Slices<_>>();

        Coverage {
            candidates,
            macrostates,
            comparison: Comparison::new(num_states),
            covered: Vec::new(),
        }
    }

    fn run(mut self) -> Vec<(State, Vec<State>)> {
        for index in 0..self.candidates.len() {
            if !self.candidates[index].is_visited {
                self.visit(index, index + 1..self.candidates.len());
            }
        }

        self.covered
    }

    /// Finds out whether a state is covered, and if it is, does the same for the states that cover it.
    ///
    /// All uncovered states with a macrostate in the one of the state are in `others`.
    fn visit(&mut self, index: usize, others: impl Iterator<Item = usize>) {
        let mut stack = Vec::from_iter(self.enter(index, others));

        while let Some(last) = stack.last_mut() {
            if let Some(&other) = last.covering.get(last.num_visited) {
                last.num_visited += 1;

                if !self.candidates[other].is_visited {
                    let others = last.covering[last.num_visited..].iter().copied();
                    let entered = self.enter(other, others);
                    stack.extend(entered);
                }

                continue;
            }

            let mut covering = last
                .covering
                .iter()
                .map(|&other| &self.candidates[other])
                .filter(|other| !other.is_covered)
                .map(|other| other.state)
                .collect::<Vec<_>>();

            covering.sort_unstable();

            let candidate = &mut self.candidates[last.index];
            candidate.is_covered = true;
            self.covered.push((candidate.state, covering));
            stack.pop();
        }
    }

    /// Marks a state as visited and returns it if it is covered.
    fn enter(&mut self, index: usize, others: impl Iterator<Item = usize>) -> Option<Open> {
        self.candidates[index].is_visited = true;

        // No other macrostate is in one with a single state.
        if self.candidates[index].len <= 1 {
            return None;
        }

        let covering = self.find_covering(index, others)?;

        Some(Open {
            index,
            covering,
            num_visited: 0,
        })
    }

    /// The uncovered ones of `others` with a macrostate in the one at `index`, if it is the union of theirs.
    fn find_covering(
        &mut self,
        index: usize,
        others: impl Iterator<Item = usize>,
    ) -> Option<Vec<usize>> {
        let len = self.candidates[index].len;
        let macrostate = self.macrostates.get(index);
        let mut covering = Vec::new();
        self.comparison.start(macrostate);

        for index in others {
            let other = &self.candidates[index];

            if !other.is_covered
                && other.len < len
                && self.comparison.add(self.macrostates.get(index))
            {
                covering.push(index);
            }
        }

        let rest = self.comparison.finish(macrostate);

        rest.is_empty().then_some(covering)
    }
}

impl Nfa {
    /// An automaton for the same language in which every state accepts a residual, that is, all the words that may
    /// follow some prefix. No such automaton has fewer states.
    ///
    /// It has at most as many states as the minimal DFA and is often much smaller, but its construction determinizes
    /// twice.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The words over a and b with an a at the third position from the end.
    /// let nfa = Nfa {
    ///     delta: [
    ///         (0, b'a', 0), (0, b'b', 0), (0, b'a', 1),
    ///         (1, b'a', 2), (1, b'b', 2), (2, b'a', 3), (2, b'b', 3),
    ///     ].into(),
    ///     initial: [0].into(),
    ///     finals: [3].into(),
    /// };
    ///
    /// let residual = nfa.residual_automaton();
    /// assert_eq!(residual.num_states(), 4);
    /// assert_eq!(nfa.minimize().num_states(), 8);
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn residual_automaton(&self) -> Nfa {
        self.residual_automaton_with(ResidualOptions::default())
    }

    /// Does the same as [`residual_automaton`](Nfa::residual_automaton) with the given options.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn residual_automaton_with(&self, options: ResidualOptions) -> Nfa {
        let automaton = self.without_epsilon(options.epsilon);

        // Every step frees the automaton before it. In one chain of calls, all of them would live until the end.
        let mut deterministic = match options.direction {
            Direction::Forward => automaton
                .reverted()
                .determinize_with(Determinization::over_symbols()),
            Direction::Backward => automaton.determinize_with(Determinization::over_symbols()),
        };

        deterministic = deterministic.reverted();

        let mut residual = deterministic.residual_subset_construction(options.construction);

        if options.direction == Direction::Backward {
            residual = residual.reverted();
        }

        residual.trim();

        residual
    }

    /// The subset construction without the states that others cover, one step of
    /// [`residual_automaton`](Nfa::residual_automaton).
    ///
    /// These are still there, but have no transitions any more, are not final, and no transition leads to them.
    /// [`EPSILON`](crate::Symbol::EPSILON) is a symbol like the others here.
    ///
    /// ```
    /// use mata_core::nfa::ResidualConstruction;
    /// use mata_core::Nfa;
    ///
    /// // After a, the NFA can be in 1 or 2. This set is covered by those after b and after c.
    /// let nfa = Nfa {
    ///     delta: [
    ///         (0, b'a', 1), (0, b'a', 2), (0, b'b', 1), (0, b'c', 2),
    ///         (1, b'd', 3), (2, b'e', 3),
    ///     ].into(),
    ///     initial: [0].into(),
    ///     finals: [3].into(),
    /// };
    ///
    /// for construction in [ResidualConstruction::After, ResidualConstruction::During] {
    ///     let mut residual = nfa.residual_subset_construction(construction);
    ///     residual.trim();
    ///     assert_eq!(residual.num_states(), 4);
    /// }
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn residual_subset_construction(&self, construction: ResidualConstruction) -> Nfa {
        match construction {
            ResidualConstruction::After => {
                let (mut dfa, macrostates) = Limits::unlimited(|limits| {
                    self.construct(Determinization::over_symbols(), limits)
                });

                dfa.remove_covered(&macrostates.into_chunks(), self.num_states());

                dfa
            }
            ResidualConstruction::During => Construction::new(self).run(),
        }
    }

    /// Gives up the states of a finished subset construction that others cover. The construction was for an automaton
    /// with `num_states` states.
    fn remove_covered(&mut self, macrostates: &Slices<Chunk>, num_states: usize) {
        let covered = Coverage::new(macrostates, num_states).run();

        for (state, covering) in &covered {
            self.replace_covered(*state, covering);
        }

        self.redirect_covered(
            covered
                .iter()
                .map(|(state, covering)| (*state, &**covering)),
        );
    }

    /// Lets runs start in the states that cover `state` instead of in `state`, and no run end in `state`.
    fn replace_covered(&mut self, state: State, covering: &[State]) {
        self.finals.remove(state);

        if self.initial.remove(state) {
            self.initial.extend(covering.iter().copied());
        }
    }

    /// Moves the transitions to the covered states, given with the states that cover them, to the latter, and removes
    /// the transitions from the covered ones.
    fn redirect_covered<'a>(
        &mut self,
        covered: impl ExactSizeIterator<Item = (State, &'a [State])>,
    ) {
        if covered.len() == 0 {
            return;
        }

        let mut covering_of: Vec<Option<&[State]>> = vec![None; self.num_states()];
        for (state, covering) in covered {
            covering_of[state] = Some(covering);
        }

        for (post, covering) in self.delta.posts_mut().iter_mut().zip(&covering_of) {
            if covering.is_some() {
                *post = Post::new();
                continue;
            }

            for entry in post.entries_mut() {
                let is_affected = |target: &State| covering_of[*target].is_some();

                if entry.targets().iter().any(is_affected) {
                    let mut targets = entry
                        .targets()
                        .iter()
                        .flat_map(|target| covering_of[*target].unwrap_or(slice::from_ref(target)))
                        .copied()
                        .collect::<Vec<_>>();

                    targets.sort_unstable();
                    targets.dedup();
                    *entry = Entry::from_sorted(entry.key(), &targets);
                }
            }
        }
    }
}
