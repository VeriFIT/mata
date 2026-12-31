//! Walks through the graph of an automaton, from the initial states on or back from the final ones, and its strongly
//! connected components.
//!
//! A walk back needs the [`Predecessors`], which list the sources of the transitions into each state. Shortest paths
//! come from a breadth-first search and components from [`SccSearch`], which is Tarjan's algorithm.

use std::{iter, mem, slice};

use mata_types::collections::slices::{BucketSizes, Buckets};
use mata_types::ids::{Distance, OptionalState};

use super::Distances;
use crate::delta::{Entry, Post};
use crate::{Automaton, Key, Run, State, StateSet};

/// The sources of the transitions into each state, in increasing order and once per transition.
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct Predecessors {
    sources: Buckets<State>,
}

impl Predecessors {
    /// The transitions of `posts`, each with its source.
    fn new<'a, K: Key>(
        num_states: usize,
        posts: impl Iterator<Item = (usize, &'a Post<K>)> + Clone,
    ) -> Predecessors {
        let mut sizes = BucketSizes::new(num_states);

        for (_, post) in posts.clone() {
            for entry in post {
                for target in entry.targets() {
                    sizes.count(target.index());
                }
            }
        }

        let mut sources = sizes.into_buckets(State::default());

        for (source, post) in posts {
            for entry in post {
                for target in entry.targets() {
                    sources.push(target.index(), State::from_index(source));
                }
            }
        }

        Predecessors { sources }
    }

    /// The sources of edges, which are pairs of a source and a target.
    pub(crate) fn of_edges(
        num_states: usize,
        edges: impl Iterator<Item = (State, State)> + Clone,
    ) -> Predecessors {
        let sources = edges.map(|(source, target)| (target.index(), source));

        Predecessors {
            sources: Buckets::from_items(num_states, sources),
        }
    }

    /// For every state, whether a path from it leads to one of `targets`.
    pub(crate) fn reaching(&self, targets: &[State]) -> Vec<bool> {
        reached(self, targets)
    }

    /// The length of the shortest path from each state to one of `targets`.
    pub(super) fn distances_to(&self, targets: &[State]) -> Distances {
        breadth_first(self, targets)
    }

    #[inline]
    #[must_use]
    pub fn of(&self, state: State) -> &[State] {
        self.sources.get(state.index())
    }
}

impl<K: Key> Automaton<K> {
    /// The states that a run can reach.
    ///
    /// ```
    /// use mata_core::{Nfa, StateSet};
    ///
    /// let mut nfa = Nfa::new();
    /// nfa.delta = [(0, b'a', 1), (0, b'a', 2), (3, b'b', 1)].into();
    /// nfa.initial = [0].into();
    ///
    /// let reachable = nfa.reachable_states();
    /// assert_eq!(reachable, StateSet::from([0, 1, 2]));
    /// assert!(!reachable.contains(3));
    /// ```
    #[must_use]
    pub fn reachable_states(&self) -> StateSet {
        self.reachable_from(&self.initial)
    }

    /// The states from which a run can reach a final state.
    #[must_use]
    pub fn terminating_states(&self) -> StateSet {
        self.states_reaching(&self.finals)
    }

    /// The states on accepting runs.
    #[must_use]
    pub fn useful_states(&self) -> StateSet {
        self.useful_between(&self.initial, &self.finals)
    }

    /// The states that a run from one of `initial` can reach.
    #[must_use]
    pub fn reachable_from(&self, initial: impl IntoIterator<Item: Into<State>>) -> StateSet {
        StateSet::marked(&self.reachable_marks(initial))
    }

    /// The states from which a run can reach one of `finals`.
    #[must_use]
    pub fn states_reaching(&self, finals: impl IntoIterator<Item: Into<State>>) -> StateSet {
        StateSet::marked(&self.terminating_marks(finals))
    }

    /// The states on runs from one of `initial` to one of `finals`.
    #[must_use]
    pub fn useful_between(
        &self,
        initial: impl IntoIterator<Item: Into<State>>,
        finals: impl IntoIterator<Item: Into<State>>,
    ) -> StateSet {
        StateSet::marked(&self.useful_marks(initial, finals))
    }

    /// For every state, whether it is one of [`reachable_from`](Automaton::reachable_from).
    #[doc(hidden)]
    #[must_use]
    pub fn reachable_marks(&self, initial: impl IntoIterator<Item: Into<State>>) -> Vec<bool> {
        reached(self, initial)
    }

    /// For every state, whether it is one of [`states_reaching`](Automaton::states_reaching).
    #[doc(hidden)]
    #[must_use]
    pub fn terminating_marks(&self, finals: impl IntoIterator<Item: Into<State>>) -> Vec<bool> {
        reached(&self.predecessors(), finals)
    }

    /// For every state, whether it is one of [`useful_between`](Automaton::useful_between).
    #[doc(hidden)]
    #[must_use]
    pub fn useful_marks(
        &self,
        initial: impl IntoIterator<Item: Into<State>>,
        finals: impl IntoIterator<Item: Into<State>>,
    ) -> Vec<bool> {
        let reachable = self.reachable_marks(initial);
        let predecessors = self.predecessors_among(&reachable);
        let finals = finals
            .into_iter()
            .map(Into::into)
            .filter(|state| reachable.get(state.index()) == Some(&true));

        reached(&predecessors, finals)
    }

    /// The length of the shortest path from an initial state to each state.
    #[must_use]
    pub fn distances_from_initial(&self) -> Distances {
        breadth_first(self, &self.initial)
    }

    /// The length of the shortest path from each state to a final state.
    #[must_use]
    pub fn distances_to_final(&self) -> Distances {
        self.predecessors().distances_to(&self.finals)
    }

    /// Whether no word is accepted.
    #[must_use]
    pub fn is_lang_empty(&self) -> bool {
        let mut is_reached = vec![false; self.num_states()];

        for state in &self.initial {
            is_reached[*state] = true;
        }

        let reached_final = search(
            self,
            &self.initial,
            |_, next| !mem::replace(&mut is_reached[next], true),
            |state| self.finals.contains(state),
        );

        reached_final.is_none()
    }

    /// A shortest accepting run, or `None` if no word is accepted.
    ///
    /// Of the runs with the fewest transitions, it is the first one that a breadth-first search finds. Each symbol is
    /// the first one that leads from a state to the next, [`EPSILON`](crate::Symbol::EPSILON) too.
    ///
    /// ```
    /// use mata_core::{Nfa, State, Symbol};
    ///
    /// let mut nfa = Nfa::from_word(b"a");
    /// nfa.delta.insert(0, Symbol::EPSILON, 0);
    ///
    /// let run = nfa.find_accepting_run().unwrap();
    /// assert_eq!(run.path, [0, 1].map(State::from));
    /// assert_eq!(run.word, [Symbol::from(b'a')]);
    /// assert_eq!(Nfa::new().find_accepting_run(), None);
    /// ```
    #[must_use]
    pub fn find_accepting_run(&self) -> Option<Run> {
        let path = self.find_accepting_path()?;
        let word = self.word_for_path(&path)?;

        Some(Run { word, path })
    }

    /// The states of [`find_accepting_run`](Automaton::find_accepting_run).
    #[doc(hidden)]
    #[must_use]
    pub fn find_accepting_path(&self) -> Option<Vec<State>> {
        // An initial state is its own parent.
        let mut parents = vec![OptionalState::NONE; self.num_states()];

        for &state in &self.initial {
            parents[state] = state.into();
        }

        let last = search(
            self,
            &self.initial,
            |state, next| {
                let is_new = parents[next].is_none();

                if is_new {
                    parents[next] = state.into();
                }

                is_new
            },
            |state| self.finals.contains(state),
        )?;

        Some(path_from_root(&parents, last))
    }

    /// The sources of the transitions into each state.
    pub(crate) fn predecessors(&self) -> Predecessors {
        Predecessors::new(self.num_states(), self.delta.posts().iter().enumerate())
    }

    /// The same without the sources for which `is_source` is false.
    #[doc(hidden)]
    pub fn predecessors_among(&self, is_source: &[bool]) -> Predecessors {
        let posts = self
            .delta
            .posts()
            .iter()
            .enumerate()
            .zip(is_source)
            .filter(|&(_, &is_source)| is_source)
            .map(|(post, _)| post);

        Predecessors::new(self.num_states(), posts)
    }
}

/// A state on the path with the next transition to follow.
#[derive(Clone, Copy, Debug)]
struct PathState {
    state: State,
    /// The least visit that the state is known to reach among the states without a component.
    low: usize,
    /// The position of the state in `open`.
    position: usize,
    entry: usize,
    target: usize,
}

impl PathState {
    /// Follows the transitions in `entries` up to one into a state that was not visited yet.
    ///
    /// That transition is followed again when the search comes back, which brings the low of its target.
    fn next_unvisited<K: Key>(&mut self, entries: &[Entry<K>], lows: &[usize]) -> Option<State> {
        for entry in &entries[self.entry..] {
            for &target in &entry.targets()[self.target..] {
                let low = lows[target];

                if low == 0 {
                    return Some(target);
                }

                self.low = self.low.min(low);
                self.target += 1;
            }

            self.entry += 1;
            self.target = 0;
        }

        None
    }
}

/// The search over any graph whose edges lie in entries.
#[derive(Debug)]
pub(crate) struct SccSearch {
    /// For every state the least visit that it is known to reach among the states without a component. It is zero
    /// before the state is visited, the number of its visit while it is on the path, and the largest number once the
    /// state has a component.
    lows: Vec<usize>,
    /// The path of the depth-first search.
    path: Vec<PathState>,
    /// The visited states that are in no component yet.
    open: Vec<State>,
    /// Where the last returned component starts in `open`.
    component: usize,
    num_visited: usize,
}

impl SccSearch {
    /// A search in a graph with the states `0..num_states`.
    pub(crate) fn new(num_states: usize) -> SccSearch {
        SccSearch {
            lows: vec![0; num_states],
            path: Vec::new(),
            open: Vec::new(),
            component: 0,
            num_visited: 0,
        }
    }

    /// A search that passes over all states of `0..num_states` but the given ones.
    pub(crate) fn among(states: impl Iterator<Item = State>, num_states: usize) -> SccSearch {
        let mut search = SccSearch::new(0);
        search.lows.resize(num_states, usize::MAX);

        for state in states {
            search.lows[state] = 0;
        }

        search
    }

    /// The states of the next component, in the order of their visits.
    ///
    /// The search starts at `roots` and follows the entries of a state that `entries_of` returns.
    pub(crate) fn next_component<'e, K: Key>(
        &mut self,
        roots: &mut impl Iterator<Item = State>,
        entries_of: impl Fn(State) -> &'e [Entry<K>],
    ) -> Option<&[State]> {
        self.open.truncate(self.component);

        loop {
            let Some(step) = self.path.last_mut() else {
                let root = roots.find(|root| self.lows[*root] == 0)?;
                self.enter(root);

                continue;
            };

            if let Some(next) = step.next_unvisited(entries_of(step.state), &self.lows) {
                self.enter(next);
                continue;
            }

            let PathState {
                state,
                low,
                position,
                ..
            } = *step;

            self.path.pop();

            if low < self.lows[state] {
                self.lows[state] = low;
                continue;
            }

            self.component = position;

            for state in &self.open[position..] {
                self.lows[*state] = usize::MAX;
            }

            return Some(&self.open[position..]);
        }
    }

    #[inline]
    fn enter(&mut self, state: State) {
        self.num_visited += 1;
        self.lows[state] = self.num_visited;
        self.path.push(PathState {
            state,
            low: self.num_visited,
            position: self.open.len(),
            entry: 0,
            target: 0,
        });
        self.open.push(state);
    }
}

/// A search for strongly connected components by Tarjan's algorithm.
///
/// Each component comes after all components that its states can reach.
#[derive(Debug)]
pub struct Sccs<'a, K: Key> {
    automaton: &'a Automaton<K>,
    roots: iter::Rev<iter::Copied<slice::Iter<'a, State>>>,
    search: SccSearch,
}

impl<K: Key> Sccs<'_, K> {
    /// The states of the next component, in the order of their visits.
    pub fn next_component(&mut self) -> Option<&[State]> {
        self.search
            .next_component(&mut self.roots, |state| &self.automaton.delta[state])
    }
}

/// Gives each component as a set of its own. [`next_component`](Sccs::next_component) gives a slice and copies nothing.
impl<K: Key> Iterator for Sccs<'_, K> {
    type Item = Vec<State>;

    fn next(&mut self) -> Option<Vec<State>> {
        self.next_component().map(<[State]>::to_vec)
    }
}

impl<K: Key> Automaton<K> {
    /// The strongly connected components of the reachable states.
    #[must_use]
    pub fn sccs(&self) -> Sccs<'_, K> {
        Sccs {
            automaton: self,
            roots: self.initial.iter().copied().rev(),
            search: SccSearch::new(self.num_states()),
        }
    }

    /// Whether no reachable state lies on a cycle.
    #[must_use]
    pub fn is_acyclic(&self) -> bool {
        let mut sccs = self.sccs();

        while let Some(component) = sccs.next_component() {
            if component.len() > 1 || self.has_self_loop(component[0]) {
                return false;
            }
        }

        true
    }

    /// Whether every reachable state has at most one transition to its own strongly connected component.
    ///
    /// Two transitions under different symbols to the same state are two.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        // The components are numbered from one on.
        let mut numbers = vec![0; self.num_states()];
        let mut num_components = 0;
        let mut sccs = self.sccs();

        while let Some(component) = sccs.next_component() {
            num_components += 1;

            for state in component {
                numbers[*state] = num_components;
            }

            for &state in component {
                let mut num_inside = 0;

                for entry in &self.delta[state] {
                    let key = entry.key();
                    let num_symbols =
                        u64::from(key.last_symbol().value() - key.first_symbol().value()) + 1;

                    for target in entry.targets() {
                        if numbers[*target] == num_components {
                            num_inside += num_symbols;
                        }
                    }
                }

                if num_inside > 1 {
                    return false;
                }
            }
        }

        true
    }

    /// Whether there is a transition from `state` to itself.
    #[must_use]
    pub fn has_self_loop(&self, state: impl Into<State>) -> bool {
        let state = state.into();

        self.delta[state]
            .iter()
            .any(|entry| entry.targets().binary_search(&state).is_ok())
    }
}

fn path_from_root(parents: &[OptionalState], last: State) -> Vec<State> {
    let parent_of = |&state: &State| parents[state].get().filter(|&parent| parent != state);
    let mut path = iter::successors(Some(last), parent_of).collect::<Vec<_>>();
    path.reverse();

    path
}

/// A graph on the states 0, 1, 2 and so on.
//
// The next states go to a closure and not into an iterator. Most states have only a few of them, and starting a nested
// iterator for each state would take longer than the visit.
trait Graph {
    fn num_states(&self) -> usize;

    fn for_each_next(&self, state: State, visit: impl FnMut(State));
}

impl<K: Key> Graph for Automaton<K> {
    fn num_states(&self) -> usize {
        Automaton::num_states(self)
    }

    #[inline]
    fn for_each_next(&self, state: State, mut visit: impl FnMut(State)) {
        for entry in &self.delta[state] {
            for &target in entry.targets() {
                visit(target);
            }
        }
    }
}

impl Graph for Predecessors {
    fn num_states(&self) -> usize {
        self.sources.num_buckets()
    }

    #[inline]
    fn for_each_next(&self, state: State, visit: impl FnMut(State)) {
        self.of(state).iter().copied().for_each(visit);
    }
}

/// Visits states breadth-first until `is_goal` holds for one, which is the result.
///
/// The search starts with `roots` and continues with every next state for which `is_new` holds. It gets a state and the
/// one after it. A state may be a root or new only once.
#[inline]
fn search(
    graph: &impl Graph,
    roots: &[State],
    mut is_new: impl FnMut(State, State) -> bool,
    mut is_goal: impl FnMut(State) -> bool,
) -> Option<State> {
    // A queue with room for all states and its ends in local variables is faster than one that may grow.
    let mut queue = vec![State::default(); graph.num_states()];
    queue[..roots.len()].copy_from_slice(roots);

    let mut head = 0;
    let mut tail = roots.len();

    while head < tail {
        let state = queue[head];
        head += 1;

        if is_goal(state) {
            return Some(state);
        }

        graph.for_each_next(state, |next| {
            if is_new(state, next) {
                queue[tail] = next;
                tail += 1;
            }
        });
    }

    None
}

/// For every state, whether a path leads to it from one of `roots`. Roots that are no states of the graph are skipped.
//
// The order is depth-first, which stays closer in memory than breadth-first on large automata. The state found last is
// the next one. It is not written to the stack and read back, which would take most of the time on a long path.
fn reached(graph: &impl Graph, roots: impl IntoIterator<Item: Into<State>>) -> Vec<bool> {
    let mut is_reached = vec![false; graph.num_states()];
    // A stack with room for all states and its end in a local variable is faster than one that may grow.
    let mut stack = vec![State::default(); graph.num_states()];
    let mut top = 0;

    for root in roots {
        let root = root.into();

        if is_reached.get(root.index()) == Some(&false) {
            is_reached[root] = true;
            stack[top] = root;
            top += 1;
        }
    }

    while top > 0 {
        top -= 1;
        let mut next_state = OptionalState::from(stack[top]);

        while let Some(state) = next_state.get() {
            let mut last = OptionalState::NONE;

            graph.for_each_next(state, |next| {
                if !is_reached[next] {
                    is_reached[next] = true;

                    if let Some(before) = last.get() {
                        stack[top] = before;
                        top += 1;
                    }

                    last = next.into();
                }
            });

            next_state = last;
        }
    }

    is_reached
}

fn breadth_first(graph: &impl Graph, roots: &[State]) -> Distances {
    let mut lengths = vec![Distance::NO_PATH; graph.num_states()];

    for root in roots {
        lengths[*root] = Distance::ZERO;
    }

    search(
        graph,
        roots,
        |state, next| {
            let is_new = lengths[next] == Distance::NO_PATH;

            if is_new {
                lengths[next] = lengths[state].next();
            }

            is_new
        },
        |_| false,
    );

    Distances::new(lengths)
}
