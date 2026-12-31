//! The result of a composition while it is built, and the removal of the states that stand for no pair of places.
//!
//! Such states come from the levels that one transducer reads while the other one waits. [`Draft`] remembers them as
//! [`Generated`], and [`Normalizer`] first removes rounds that read nothing and then merges states with the same
//! transitions.

use std::{iter, mem};

use rustc_hash::FxHashMap;

use super::{CompositionKey, Moves};
use crate::delta::{Entry, Post, PostBuilder};
use crate::nfa::SccSearch;
use crate::nft::{JumpMode, Levels, Transducer};
use crate::{Automaton, Delta, Key, Level, Renaming, SparseSet, State, Symbol};

/// The states that stand for no pair of places.
///
/// They are neither initial nor final nor on level 0, and a transition enters them as soon as they are there.
#[derive(Debug, Default)]
pub(super) struct Generated {
    /// In increasing order.
    states: Vec<State>,
    /// The number of transitions into each state of the result. One that was added twice counts twice, so that some
    /// states stay that could go.
    in_degrees: Vec<u32>,
    /// The states on level 0 with a transition under `EPSILON`. They can repeat.
    epsilon_sources: Vec<State>,
}

impl Generated {
    /// Counts one more transition into each of `targets`, all of which are below `num_states`.
    #[cold]
    fn link(&mut self, num_states: usize, targets: &[State]) {
        self.in_degrees.resize(num_states, 0);

        for target in targets {
            let in_degree = &mut self.in_degrees[*target];
            *in_degree = in_degree.saturating_add(1);
        }
    }
}

/// A transducer that gets its states and transitions step by step.
#[derive(Debug)]
pub(super) struct Draft<K: CompositionKey> {
    posts: Vec<Post<K>>,
    levels: Levels,
    pub(super) initial: SparseSet,
    pub(super) finals: SparseSet,
    /// The targets of the next entry. They can repeat.
    pub(super) targets: Vec<State>,
    /// The transitions of the state that is expanded.
    moves: K::Moves,
    /// Whether several transitions under `EPSILON` in a row become one jump.
    jumps_under_epsilon: bool,
    /// The first state of a path under `EPSILON` that leads only to the given state, and the number of its states.
    paths: FxHashMap<(State, usize), State>,
    /// The states that stand for no pair, if they will be merged.
    generated: Option<Generated>,
}

impl<K: CompositionKey> Draft<K> {
    /// A result without states, whose jumps are read in the given mode.
    pub(super) fn new(num_levels: usize, mode: JumpMode, generated: Option<Generated>) -> Draft<K> {
        Draft {
            posts: Vec::new(),
            levels: Levels::empty(num_levels),
            initial: SparseSet::new(),
            finals: SparseSet::new(),
            targets: Vec::new(),
            moves: K::Moves::default(),
            jumps_under_epsilon: mode == JumpMode::RepeatSymbol,
            paths: FxHashMap::default(),
            generated,
        }
    }

    #[inline]
    pub(super) fn num_states(&self) -> usize {
        self.posts.len()
    }

    pub(super) fn num_levels(&self) -> usize {
        self.levels.num_levels()
    }

    #[inline]
    pub(super) fn level(&self, state: State) -> Level {
        self.levels.level(state)
    }

    /// The level after a transition from `level` that reads from `num_read` levels.
    #[inline]
    pub(super) fn level_after(&self, level: Level, num_read: usize) -> Level {
        level.after(num_read, self.levels.num_levels())
    }

    /// The number of the next new state.
    #[inline]
    pub(super) fn next_state(&self) -> State {
        State::from_index(self.posts.len())
    }

    #[inline]
    pub(super) fn add_state(&mut self, level: Level) -> State {
        let state = self.next_state();
        self.posts.push(Post::new());
        self.levels.push(level);

        state
    }

    /// Adds a state that stands for no pair.
    pub(super) fn add_generated_state(&mut self, level: Level) -> State {
        let state = self.add_state(level);

        if let Some(generated) = &mut self.generated {
            generated.states.push(state);
        }

        state
    }

    /// Collects the transitions of `source` under `key` to the `targets`, which this clears.
    #[inline]
    pub(super) fn collect(&mut self, source: State, key: K) {
        if let &[target] = self.targets.as_slice() {
            self.record(source, key, &[target]);
            self.moves.insert(key, target);
            self.targets.clear();
        } else if let Some(entry) = self.entry_of(key) {
            self.record(source, key, entry.targets());
            self.moves.insert_entry(entry);
        }
    }

    /// Collects one transition.
    #[inline]
    pub(super) fn add_move(&mut self, key: K, target: State) {
        self.moves.insert(key, target);
    }

    /// Gives the collected transitions to `source`.
    #[inline]
    pub(super) fn flush(&mut self, source: State) {
        self.moves.move_to(&mut self.posts[source]);
    }

    /// Leads from `source` to the `targets` under `EPSILON`, with `num_between` new states on the way, and clears
    /// them.
    ///
    /// Paths that end in the same single state share their states.
    pub(super) fn connect(&mut self, source: State, num_between: usize) {
        let Some(last) = self.entry_of(K::from(Symbol::EPSILON)) else {
            return;
        };

        if let &[target] = last.targets()
            && num_between > 0
        {
            if let Some(&first) = self.paths.get(&(target, num_between)) {
                self.insert(source, Entry::with_target(last.key(), first));
                return;
            }

            self.paths.insert((target, num_between), self.next_state());
        }

        let state = self.add_path(source, num_between);
        self.insert(state, last);
    }

    /// Leads from `source` to `target` under `EPSILON` on all levels between them.
    pub(super) fn connect_levels(&mut self, source: State, target: State) {
        let num_between = if self.jumps_under_epsilon {
            0
        } else {
            self.levels
                .num_passed(self.level(source), self.level(target))
        };

        self.targets.push(target);
        self.connect(source, num_between);
    }

    /// Adds a path with `len` new states under `EPSILON` and returns its last state, `source` if there are none.
    pub(super) fn add_path(&mut self, source: State, len: usize) -> State {
        let num_read = if self.jumps_under_epsilon {
            len.max(1)
        } else {
            1
        };

        let mut last = source;

        for _ in 0..len / num_read {
            let level = self.level_after(self.level(last), num_read);
            let next = self.add_generated_state(level);
            self.insert(last, Entry::with_target(Symbol::EPSILON.into(), next));
            last = next;
        }

        last
    }

    fn insert(&mut self, source: State, entry: Entry<K>) {
        self.record(source, entry.key(), entry.targets());
        let post = &mut self.posts[source];

        if post.is_empty() {
            *post = Post::from_entry(entry);
        } else {
            post.merge(entry);
        }
    }

    #[inline]
    fn record(&mut self, source: State, key: K, targets: &[State]) {
        if let Some(generated) = &mut self.generated {
            let gets_epsilon =
                key.first_symbol() == Symbol::EPSILON && self.levels.level(source) == Level::ZERO;

            generated.link(self.posts.len(), targets);

            if gets_epsilon {
                generated.epsilon_sources.push(source);
            }
        }
    }

    /// The entry with the `targets`, which this clears, or nothing if there are none.
    #[inline]
    fn entry_of(&mut self, key: K) -> Option<Entry<K>> {
        if self.targets.is_empty() {
            return None;
        }

        if !self.targets.is_sorted_by(|a, b| a < b) {
            self.targets.sort_unstable();
            self.targets.dedup();
        }

        let entry = Entry::from_sorted(key, &self.targets);
        self.targets.clear();

        Some(entry)
    }

    /// The finished transducer and what is known about its generated states.
    pub(super) fn finish(self) -> (Transducer<K>, Option<Generated>) {
        let nft = Transducer {
            automaton: Automaton {
                delta: Delta::from_posts(self.posts),
                initial: self.initial,
                finals: self.finals,
            },
            levels: self.levels,
        };

        (nft, self.generated)
    }
}

/// A run from one state on level 0 to another one that reads `EPSILON` on every level, through generated states with
/// no other transitions.
#[derive(Clone, Copy, Debug)]
struct EpsilonRound {
    /// The second state, which can be the last one.
    head: State,
    end: State,
    num_inside: usize,
}

struct Normalizer<'a, K: Key> {
    nft: &'a mut Transducer<K>,
    generated: Generated,
    is_generated: Vec<bool>,
    mode: JumpMode,
    /// False for the states that no transition enters any more.
    keeps: Vec<bool>,
}

impl<K: CompositionKey> Normalizer<'_, K> {
    /// Removes rounds of `EPSILON`, the ones that other rounds lead to first. Those on cycles and into cycles stay.
    fn close_rounds(&mut self) {
        let num_states = self.nft.num_states();
        let mut rounds = Vec::new();
        // The graph of the rounds, which has an entry for each of them.
        let mut edges = Vec::<Entry>::new();
        let mut ranges = vec![0..0; num_states];

        for &source in &self.generated.epsilon_sources {
            let start = rounds.len();

            if ranges[source].is_empty() {
                rounds.extend(self.rounds_from(source));
                edges.extend(
                    rounds[start..]
                        .iter()
                        .map(|round| Entry::with_target(Symbol::EPSILON, round.end)),
                );
                ranges[source] = start..rounds.len();
            }
        }

        if rounds.is_empty() {
            return;
        }

        let sources = self.generated.epsilon_sources.clone();
        let mut roots = sources.into_iter();
        let mut search = SccSearch::new(num_states);
        let mut is_on_cycle = vec![false; num_states];

        while let Some(component) =
            search.next_component(&mut roots, |state| &edges[ranges[state].clone()])
        {
            let source = component[0];
            let rounds = &rounds[ranges[source].clone()];

            if component.len() > 1 || rounds.iter().any(|round| round.end == source) {
                for state in component {
                    is_on_cycle[*state] = true;
                }
            } else {
                for &round in rounds {
                    if !is_on_cycle[round.end] {
                        self.close(source, round);
                    }
                }
            }
        }
    }

    fn rounds_from(&self, source: State) -> impl Iterator<Item = EpsilonRound> {
        self.nft.automaton.delta[source]
            .epsilon_targets()
            .iter()
            .filter_map(move |&head| self.round(source, head))
    }

    /// The round that starts with the transition under `EPSILON` from `source` to `head`, if there is one.
    fn round(&self, source: State, head: State) -> Option<EpsilonRound> {
        let mut state = source;
        let mut next = head;
        let mut num_inside = 0;

        loop {
            if !self.can_pass(state, next) {
                return None;
            }

            if self.nft.levels.level(next) == Level::ZERO {
                return Some(EpsilonRound {
                    head,
                    end: next,
                    num_inside,
                });
            }

            if !self.is_generated[next] || self.generated.in_degrees[next] != 1 {
                return None;
            }

            state = next;
            next = only_epsilon_target(&self.nft.automaton.delta[state])?;
            num_inside += 1;
        }
    }

    /// Whether a round can go on with this transition under `EPSILON`. It stops at jumps if they append `DONT_CARE`.
    fn can_pass(&self, source: State, target: State) -> bool {
        let levels = &self.nft.levels;

        self.mode != JumpMode::AppendDontCares
            || levels.num_levels() == 1
            || levels.are_adjacent(levels.level(source), levels.level(target))
    }

    /// Lets `source` take over the transitions of the end of `round`, unless copying them makes the result larger.
    fn close(&mut self, source: State, round: EpsilonRound) {
        let automaton = &mut self.nft.automaton;
        let is_only_way =
            self.generated.in_degrees[round.end] == 1 && !automaton.initial.contains(round.end);
        let num_copied = automaton.delta[round.end].num_transitions();

        // This many states and transitions go away. A single transition is not worth a copied one.
        let num_removed = match round.num_inside {
            0 => 0,
            num_inside => num_inside + 1,
        };

        if !is_only_way && num_copied > num_removed {
            return;
        }

        let posts = automaton.delta.posts_mut();
        posts[source].remove(Symbol::EPSILON, round.head);
        let mut state = round.head;

        while state != round.end {
            let post = mem::take(&mut posts[state]);
            self.generated.in_degrees[state] = 0;
            self.keeps[state] = false;
            state = post[0].targets()[0];
        }

        self.generated.in_degrees[round.end] -= 1;

        let taken = if is_only_way {
            self.keeps[round.end] = false;
            mem::take(&mut posts[round.end])
        } else {
            posts[round.end].clone()
        };

        if !is_only_way {
            for entry in &taken {
                self.generated.link(posts.len(), entry.targets());
            }
        }

        K::Builder::default().extend(&mut posts[source], iter::once(&taken));

        if automaton.finals.contains(round.end) {
            automaton.finals.insert(source);
        }
    }

    /// Merges generated states on the same level that have the same transitions, from the last level to the first, so
    /// that the targets of a state are merged before it.
    fn merge_alike(&mut self) {
        let mut states = self
            .generated
            .states
            .iter()
            .copied()
            .filter(|state| self.keeps[*state])
            .collect::<Vec<_>>();

        states.sort_by_key(|&state| self.nft.levels.level(state));

        let mut representatives = self.nft.automaton.states().collect::<Vec<_>>();
        let mut by_moves = FxHashMap::<Vec<(K, State)>, State>::default();
        let mut moves = Vec::new();
        let mut is_changed = false;

        for states in states
            .chunk_by(|&a, &b| self.nft.levels.level(a) == self.nft.levels.level(b))
            .rev()
        {
            by_moves.clear();

            for &state in states {
                moves.clear();
                moves.extend(
                    self.nft.automaton.delta[state]
                        .moves()
                        .map(|(key, target)| (key, representatives[target])),
                );

                moves.sort_unstable();
                moves.dedup();

                let first = if let Some(&first) = by_moves.get(&moves) {
                    first
                } else {
                    by_moves.insert(moves.clone(), state);
                    state
                };

                if first != state {
                    representatives[state] = first;
                    self.keeps[state] = false;
                    is_changed = true;
                }
            }
        }

        if is_changed {
            self.redirect(&representatives);
        }
    }

    /// Lets every transition enter the representative of its target.
    fn redirect(&mut self, representatives: &[State]) {
        let mut targets = Vec::new();

        let is_merged = |target: &State| representatives[*target] != *target;

        for post in self.nft.automaton.delta.posts_mut() {
            let mut is_changed = false;

            for entry in post.entries_mut() {
                if !entry.targets().iter().any(is_merged) {
                    continue;
                }

                is_changed = true;
                targets.clear();
                targets.extend(
                    entry
                        .targets()
                        .iter()
                        .map(|target| representatives[*target]),
                );
                targets.sort_unstable();
                targets.dedup();
                *entry = Entry::from_sorted(entry.key(), &targets);
            }

            if is_changed {
                post.join_neighbours();
            }
        }
    }
}

/// Makes the result of a composition smaller, whose jumps are read in the given mode.
///
/// First, a state on level 0 takes over the transitions of another one that it reaches by a round of `EPSILON`, and the
/// round goes away. This is left out if it would make the result larger. Then generated states on the same level with
/// the same transitions become one state. In the end, the states that this leaves over are removed, or with `trims` all
/// states that are on no accepting run.
pub(super) fn normalize<K: CompositionKey>(
    nft: &mut Transducer<K>,
    generated: Generated,
    mode: JumpMode,
    trims: bool,
) {
    let mut is_generated = vec![false; nft.num_states()];

    for state in &generated.states {
        is_generated[*state] = true;
    }

    let mut normalizer = Normalizer {
        keeps: vec![true; nft.num_states()],
        nft,
        generated,
        is_generated,
        mode,
    };

    normalizer.close_rounds();
    normalizer.merge_alike();
    let keeps = normalizer.keeps;

    if trims {
        nft.trim();
    } else {
        let renaming = Renaming::keeping(&keeps);
        nft.automaton.rename(&renaming);
        nft.levels.rename(&renaming);
    }
}

/// The target of the only transition in `post`, if this is one under `EPSILON`.
fn only_epsilon_target<K: Key>(post: &Post<K>) -> Option<State> {
    match (&**post, post.epsilon_targets()) {
        ([_], &[target]) => Some(target),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Nfa, Nft};

    /// Normalizes a transducer with the start 0 and with these levels, whose other states count as generated.
    fn check(levels: &[u32], transitions: &[(u16, u8, u16)], num_states: usize) {
        let automaton = Nfa {
            delta: transitions.iter().copied().collect(),
            initial: [0].into(),
            finals: [0].into(),
        };

        let levels = Levels::new(3, levels.iter().copied());
        let nft = Nft::new(automaton, levels).unwrap();
        let mut generated = Generated::default();
        generated.states.extend(nft.states().skip(1));

        for t in nft.automaton().delta.transitions() {
            generated.link(nft.num_states(), &[t.target]);
        }

        let mut normalized = nft.clone();
        normalize(&mut normalized, generated, JumpMode::RepeatSymbol, false);
        assert_eq!(normalized.num_states(), num_states);
        assert_eq!(normalized.is_equivalent_to(&nft), Ok(true));
    }

    #[test]
    fn alike_after_others_are_merged() {
        // The states 1 and 2 have the same transitions as soon as 3 and 6 are one state and 4 and 5 another one.
        check(
            &[0, 1, 1, 2, 2, 2, 2],
            &[
                (0, b'a', 1),
                (0, b'b', 2),
                (1, b'a', 3),
                (1, b'a', 4),
                (2, b'a', 5),
                (2, b'a', 6),
                (3, b'a', 0),
                (4, b'b', 0),
                (5, b'b', 0),
                (6, b'a', 0),
            ],
            4,
        );

        // Here as soon as 3, 4 and 5 are one state, so that 1 has one transition left.
        check(
            &[0, 1, 1, 2, 2, 2],
            &[
                (0, b'a', 1),
                (0, b'b', 2),
                (1, b'a', 3),
                (1, b'a', 4),
                (2, b'a', 5),
                (3, b'a', 0),
                (4, b'a', 0),
                (5, b'a', 0),
            ],
            3,
        );
    }
}
