//! Reading words, one set of states after the other.

use std::ops::Deref;
use std::{iter, mem, slice};

use fixedbitset::FixedBitSet;
use mata_types::ids::Distance;

use super::Epsilon;
use crate::delta::Entry;
use crate::{Automaton, Key, Run, State, StateSet, Symbol, Word};

/// The states that an automaton can be in while it reads a word.
///
/// It dereferences to the slice of the states, which is sorted and has every state once. It keeps its memory from one
/// step to the next, so one value serves a whole word.
///
/// ```
/// use mata_core::nfa::Frontier;
/// use mata_core::{Nfa, State, Symbol};
///
/// let a = Symbol::from(b'a');
/// let mut nfa = Nfa::new();
/// nfa.delta = [(0, a, 0), (0, a, 1), (1, Symbol::EPSILON, 2)].into();
///
/// let mut states = Frontier::new();
/// states.start([0]);
/// states.step(&nfa, a);
/// assert_eq!(*states, [0, 1].map(State::from));
///
/// states.close(&nfa, [Symbol::EPSILON]);
/// assert_eq!(*states, [0, 1, 2].map(State::from));
/// ```
#[derive(Clone, Debug, Default)]
pub struct Frontier {
    states: Vec<State>,
    /// The states before the last step.
    sources: Vec<State>,
    /// Some states during a call, none between two calls.
    marks: FixedBitSet,
}

impl Frontier {
    /// No states.
    #[must_use]
    pub fn new() -> Frontier {
        Frontier::default()
    }

    /// Replaces the states by the given ones, which may come in any order.
    pub fn start(&mut self, states: impl IntoIterator<Item: Into<State>>) {
        self.states.clear();
        self.states.extend(states.into_iter().map(Into::into));
        self.sort();
    }

    /// Does the same as [`start`](Frontier::start) for states next to each other, which are copied at once.
    #[doc(hidden)]
    pub fn start_at(&mut self, states: &[State]) {
        self.states.clear();
        self.states.extend_from_slice(states);
        self.sort();
    }

    /// Replaces the states by those that their transitions under `symbol` lead to.
    pub fn step<K: Key>(&mut self, automaton: &Automaton<K>, symbol: Symbol) {
        mem::swap(&mut self.states, &mut self.sources);
        self.states.clear();

        // With more targets, going through the marks of all states takes less time than sorting.
        let most_sorted = (automaton.delta.num_states() / 8).max(128);

        for (position, &source) in self.sources.iter().enumerate() {
            let targets = automaton.delta[source].targets(symbol);

            if !self.states.is_empty() && self.states.len() + targets.len() > most_sorted {
                self.finish_with_marks(automaton, symbol, position);
                return;
            }

            self.states.extend_from_slice(targets);
        }

        self.sort();
    }

    /// Finishes a step from the source at `position` on.
    fn finish_with_marks<K: Key>(
        &mut self,
        automaton: &Automaton<K>,
        symbol: Symbol,
        position: usize,
    ) {
        let targets = self.sources[position..]
            .iter()
            .flat_map(|&source| automaton.delta[source].targets(symbol));

        self.marks
            .extend(self.states.iter().chain(targets).map(|state| state.index()));

        self.states.clear();
        self.states.extend(self.marks.ones().map(State::from_index));
        self.marks.clear();
    }

    /// Adds the states that transitions under `epsilons` lead to, one after the other.
    pub fn close<K: Key>(
        &mut self,
        automaton: &Automaton<K>,
        epsilons: impl IntoIterator<Item: Into<Symbol>, IntoIter: Clone>,
    ) {
        let epsilons = epsilons.into_iter();

        self.close_over(|state| {
            let post = &automaton.delta[state];
            epsilons.clone().filter_map(|epsilon| post.entry(epsilon))
        });
    }

    /// Adds the states that transitions under `first` and the symbols above it lead to, one after the other.
    pub(super) fn close_from<K: Key>(&mut self, automaton: &Automaton<K>, first: Symbol) {
        self.close_over(|state| {
            let entries = automaton.delta[state].iter().rev();
            entries.take_while(|entry| entry.key().last_symbol() >= first)
        });
    }

    /// Adds the states that a move leads to, one after the other. `moves` gives the moves of a state.
    fn close_over<'a, K, I>(&mut self, moves: impl Fn(State) -> I)
    where
        K: Key,
        I: Iterator<Item = &'a Entry<K>>,
    {
        let has_move = |&state: &State| moves(state).next().is_some();

        let Some(mut position) = self.states.iter().position(has_move) else {
            return;
        };

        self.marks
            .extend(self.states.iter().map(|state| state.index()));

        while let Some(&state) = self.states.get(position) {
            position += 1;

            for entry in moves(state) {
                let targets = entry.targets();
                let end = targets.last().map_or(0, |target| target.index() + 1);
                self.marks.grow(end);

                for &target in targets {
                    if !self.marks.put(target.index()) {
                        self.states.push(target);
                    }
                }
            }
        }

        for state in &self.states {
            self.marks.remove(state.index());
        }

        self.states.sort_unstable();
    }

    fn sort(&mut self) {
        if !self.states.is_sorted_by(|a, b| a < b) {
            self.states.sort_unstable();
            self.states.dedup();
        }
    }

    fn start_reading<K: Key>(
        &mut self,
        automaton: &Automaton<K>,
        initial: &[State],
        first_epsilon: Option<Symbol>,
    ) {
        self.start(initial);

        if let Some(first) = first_epsilon {
            self.close_from(automaton, first);
        }
    }

    fn read<K: Key>(
        &mut self,
        automaton: &Automaton<K>,
        symbol: Symbol,
        first_epsilon: Option<Symbol>,
    ) {
        let Some(first) = first_epsilon else {
            self.step(automaton, symbol);
            return;
        };

        if symbol < first {
            self.step(automaton, symbol);
            self.close_from(automaton, first);
        }
    }
}

impl Deref for Frontier {
    type Target = [State];

    #[inline]
    fn deref(&self) -> &[State] {
        &self.states
    }
}

impl<'a> IntoIterator for &'a Frontier {
    type Item = &'a State;
    type IntoIter = slice::Iter<'a, State>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<S: Into<State>> FromIterator<S> for Frontier {
    fn from_iter<I: IntoIterator<Item = S>>(states: I) -> Frontier {
        let mut frontier = Frontier::new();
        frontier.start(states);

        frontier
    }
}

impl From<Frontier> for StateSet {
    fn from(frontier: Frontier) -> StateSet {
        // The largest state comes first, so the set grows only once.
        frontier.states.into_iter().rev().collect()
    }
}

/// What has to be accepted of a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Whole,
    AnyPrefix,
}

impl<K: Key> Automaton<K> {
    /// Whether the automaton accepts `word`.
    ///
    /// A word is everything that gives symbols, such as bytes, the letters of a text, or a [`Word`] by reference.
    ///
    /// ```
    /// use mata_core::nfa::Epsilon;
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, Symbol::from('a'), 0), (0, Symbol::EPSILON, 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// assert!(nfa.accepts(b"aa"));
    /// assert!(nfa.accepts("aa".chars()));
    /// assert!(!nfa.accepts(b"ab"));
    ///
    /// assert!(!nfa.accepts_with(b"", Epsilon::Symbol));
    /// assert!(nfa.accepts_with([Symbol::EPSILON], Epsilon::Symbol));
    /// ```
    #[must_use]
    pub fn accepts(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> bool {
        self.accepts_with(word, Epsilon::default())
    }

    /// Does the same as [`accepts`](Automaton::accepts), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn accepts_with(
        &self,
        word: impl IntoIterator<Item: Into<Symbol>>,
        epsilon: Epsilon,
    ) -> bool {
        self.is_accepted(word.into_iter().map(Into::into), epsilon, Part::Whole)
    }

    /// Whether the automaton accepts `word` or a prefix of it.
    #[must_use]
    pub fn accepts_prefix(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> bool {
        self.accepts_prefix_with(word, Epsilon::default())
    }

    /// Does the same as [`accepts_prefix`](Automaton::accepts_prefix), where `epsilon` says which transitions read
    /// nothing.
    #[must_use]
    pub fn accepts_prefix_with(
        &self,
        word: impl IntoIterator<Item: Into<Symbol>>,
        epsilon: Epsilon,
    ) -> bool {
        self.is_accepted(word.into_iter().map(Into::into), epsilon, Part::AnyPrefix)
    }

    /// The states that the automaton can be in after reading `word`.
    ///
    /// ```
    /// use mata_core::{Nfa, StateSet};
    ///
    /// let nfa = Nfa {
    ///     delta: [(0, b'a', 0), (0, b'a', 1), (1, b'b', 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [2].into(),
    /// };
    ///
    /// assert_eq!(nfa.read_word(b"aa"), StateSet::from([0, 1]));
    /// assert_eq!(nfa.read_word(b"aab"), StateSet::from([2]));
    /// ```
    #[must_use]
    pub fn read_word(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> StateSet {
        self.read_word_with(word, Epsilon::default())
    }

    /// Does the same as [`read_word`](Automaton::read_word), where `epsilon` says which transitions read nothing.
    #[must_use]
    pub fn read_word_with(
        &self,
        word: impl IntoIterator<Item: Into<Symbol>>,
        epsilon: Epsilon,
    ) -> StateSet {
        let first_epsilon = epsilon.first();
        let mut frontier = Frontier::new();
        frontier.start_reading(self, &self.initial, first_epsilon);

        for symbol in word {
            if frontier.is_empty() {
                break;
            }

            frontier.read(self, symbol.into(), first_epsilon);
        }

        StateSet::from(frontier)
    }

    /// The state in which a deterministic automaton is after reading `word`.
    ///
    /// In another automaton, it is the end of the run that starts in the first of the initial states and always goes to
    /// the least target. [`EPSILON`](Symbol::EPSILON) is a symbol like the others.
    #[must_use]
    pub fn read_word_deterministic(
        &self,
        word: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Option<State> {
        let initial = *self.initial.first()?;

        word.into_iter().try_fold(initial, |state, symbol| {
            self.delta[state].targets(symbol).first().copied()
        })
    }

    /// The states that transitions under `symbol` from one of `states` lead to.
    ///
    /// A [`Frontier`] takes several steps with less work.
    #[must_use]
    pub fn post(
        &self,
        states: impl IntoIterator<Item: Into<State>>,
        symbol: impl Into<Symbol>,
    ) -> StateSet {
        let mut frontier = Frontier::from_iter(states);
        frontier.step(self, symbol.into());

        StateSet::from(frontier)
    }

    /// The given states and all that transitions under `epsilons` lead to from them, one after the other.
    #[must_use]
    pub fn epsilon_closure(
        &self,
        states: impl IntoIterator<Item: Into<State>>,
        epsilons: impl IntoIterator<Item: Into<Symbol>, IntoIter: Clone>,
    ) -> StateSet {
        let mut frontier = Frontier::from_iter(states);
        frontier.close(self, epsilons);

        StateSet::from(frontier)
    }

    /// The word that a run along the states of `path` reads, with the least symbol for every step.
    ///
    /// It is `None` if two neighbours on the path have no transition between them.
    #[must_use]
    pub fn word_for_path(&self, path: impl IntoIterator<Item: Into<State>>) -> Option<Word> {
        let path = path.into_iter().map(Into::into).collect::<Vec<State>>();

        path.array_windows()
            .map(|&[source, target]| {
                self.delta[source]
                    .iter()
                    .find(|entry| entry.targets().contains(&target))
                    .map(|entry| entry.key().first_symbol())
            })
            .collect()
    }

    /// A shortest accepting run from `state`, if there is any.
    ///
    /// `distances` has the length of the shortest path from every state to a final one, as
    /// [`distances_to_final`](Automaton::distances_to_final) finds them. The run reads the least possible symbol in
    /// every step.
    #[doc(hidden)]
    #[must_use]
    pub fn find_shortest_run_from(&self, state: State, distances: &[Distance]) -> Option<Run> {
        let run = Run {
            word: Word::new(),
            path: vec![state],
        };

        self.complete_run(run, distances)
    }

    /// Continues `run` as [`find_shortest_run_from`](Automaton::find_shortest_run_from) goes on from its last state.
    pub(super) fn complete_run(&self, mut run: Run, distances: &[Distance]) -> Option<Run> {
        let distance = |state: State| {
            distances
                .get(state.index())
                .copied()
                .unwrap_or(Distance::NO_PATH)
        };

        let mut state = *run.path.last()?;

        while !self.finals.contains(state) {
            let (key, target) = self.delta[state]
                .moves()
                .find(|&(_, target)| distance(target) < distance(state))?;

            run.word.push(key.first_symbol());
            run.path.push(target);
            state = target;
        }

        Some(run)
    }

    /// Whether an initial state is final.
    pub(super) fn has_accepting_start(&self) -> bool {
        self.is_accepting(&self.initial)
    }

    /// Whether one of `states` is final.
    #[inline]
    pub(crate) fn is_accepting(&self, states: &[State]) -> bool {
        states.iter().any(|&state| self.finals.contains(state))
    }

    /// Reads `word` without sets of states as long as there is only one state to be in.
    fn is_accepted(
        &self,
        mut word: impl Iterator<Item = Symbol>,
        epsilon: Epsilon,
        part: Part,
    ) -> bool {
        let first_epsilon = epsilon.first();

        let &[mut state] = &*self.initial else {
            return self.is_accepted_from(&self.initial, word, first_epsilon, part);
        };

        loop {
            let post = &self.delta[state];

            if let Some(first) = first_epsilon
                && post
                    .last()
                    .is_some_and(|entry| entry.key().last_symbol() >= first)
            {
                return self.is_accepted_from(&[state], word, first_epsilon, part);
            }

            if part == Part::AnyPrefix && self.finals.contains(state) {
                return true;
            }

            let Some(symbol) = word.next() else {
                return self.finals.contains(state);
            };

            state = match post.targets(symbol) {
                [] if first_epsilon.is_some_and(|first| symbol >= first) => state,
                [] => return false,
                &[next] => next,
                _ => {
                    let word = iter::once(symbol).chain(word);
                    return self.is_accepted_from(&[state], word, first_epsilon, part);
                }
            };
        }
    }

    fn is_accepted_from(
        &self,
        initial: &[State],
        word: impl Iterator<Item = Symbol>,
        first_epsilon: Option<Symbol>,
        part: Part,
    ) -> bool {
        let mut frontier = Frontier::new();
        frontier.start_reading(self, initial, first_epsilon);

        for symbol in word {
            if part == Part::AnyPrefix && self.is_accepting(&frontier) {
                return true;
            }

            frontier.read(self, symbol, first_epsilon);

            if frontier.is_empty() {
                return false;
            }
        }

        self.is_accepting(&frontier)
    }
}
