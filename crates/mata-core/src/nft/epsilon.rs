//! Transitions that read nothing.
//!
//! A state cannot simply take over the transitions of the states that it reaches without reading, as these can be on
//! another level. So whole rounds from level 0 to level 0 are removed.

use std::slice;

use super::Transducer;
use crate::delta::{Entry, StateUnion};
use crate::nfa::SccSearch;
use crate::{Key, Level, State, Symbol};

/// Where the transitions under an epsilon from a state on level 0 lead.
#[derive(Default)]
struct EpsilonRounds {
    /// The states after the first one of each round that is easy to cut out, one round after the other.
    inner: Vec<State>,
    /// The states that all other transitions lead to.
    others: Vec<State>,
}

impl<K: Key> Transducer<K> {
    /// Whether some run under [`EPSILON`](Symbol::EPSILON) comes back to its first state, reachable or not.
    #[must_use]
    pub fn has_epsilon_cycle(&self) -> bool {
        let delta = &self.automaton.delta;
        // `EPSILON` is the last symbol.
        let entry_of = |state: State| delta[state].last().filter(|entry| entry.key().is_epsilon());

        let mut sources = self
            .automaton
            .states()
            .filter(|&state| entry_of(state).is_some());

        let mut search = SccSearch::among(sources.clone(), self.num_states());

        while let Some(component) = search.next_component(&mut sources, |state| {
            entry_of(state).map_or(&[], slice::from_ref)
        }) {
            let first = component[0];

            if component.len() > 1 || delta[first].contains(Symbol::EPSILON, first) {
                return true;
            }
        }

        false
    }

    /// Removes simple rounds from level 0 to level 0 that read `epsilon` from every tape.
    ///
    /// The state where such a round starts takes over the transitions of the state where it ends, and becomes final if
    /// that one is. So the transducer still accepts the same tuples, and its states keep their numbers.
    ///
    /// A round is simple if it has a state on each level and if those after level 0 belong to this round alone. No
    /// other transition leads to them, all of their transitions are under `epsilon`, and only the last one has more
    /// than one. Other transitions under `epsilon` stay. With one tape, all of them are removed.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft, Symbol};
    ///
    /// // A round that reads nothing leads from 0 to 2, and one that reads a letter from both tapes from 2 to 4.
    /// let [a, epsilon] = [Symbol::from(b'a'), Symbol::EPSILON];
    /// let automaton = Nfa {
    ///     delta: [(0, epsilon, 1), (1, epsilon, 2), (2, a, 3), (3, a, 4)].into(),
    ///     initial: [0].into(),
    ///     finals: [2, 4].into(),
    /// };
    ///
    /// let mut nft = Nft::from_interleaved(automaton, 2)?;
    /// nft.remove_epsilon(epsilon);
    /// assert_eq!(nft.automaton().delta.used_keys(), [a]);
    /// assert!(nft.automaton().finals.contains(0));
    /// # Ok::<(), LevelError>(())
    /// ```
    pub fn remove_epsilon(&mut self, epsilon: impl Into<Symbol>) {
        self.remove_rounds(epsilon.into());
    }

    /// Removes the rounds that read only `epsilon`.
    fn remove_rounds(&mut self, epsilon: Symbol) {
        if self.levels.num_levels() <= 1 {
            // The C++ API can leave entries without targets.
            self.automaton.delta.drop_empty_entries();
            self.automaton.remove_epsilon(epsilon);

            return;
        }

        let mut in_degrees = vec![0_usize; self.num_states()];

        for entry in self.automaton.delta.posts().iter().flatten() {
            // Most entries have one target, and reading it alone is faster.
            if let Some(target) = entry.single_target() {
                in_degrees[target] += 1;
            } else {
                entry
                    .targets()
                    .iter()
                    .for_each(|target| in_degrees[*target] += 1);
            }
        }

        let mut moves = Vec::new();
        let mut rounds = EpsilonRounds::default();
        let mut union = StateUnion::new();

        for state in self.automaton.states() {
            if self.levels.level(state) == Level::ZERO {
                self.find_rounds(state, epsilon, &in_degrees, &mut rounds);

                if !rounds.inner.is_empty() {
                    moves.push((state, self.cut_out(state, &rounds, epsilon, &mut union)));
                }
            }
        }

        if !moves.is_empty() {
            self.automaton.unite_closures(&moves);
        }
    }

    /// Removes all rounds of a transducer with two levels that read nothing from both.
    ///
    /// This does the same as [`remove_epsilon`](Transducer::remove_epsilon), but also for jumps and for rounds that
    /// share their inner state with others. New states take the place of such inner states in the other rounds.
    #[doc(hidden)]
    pub fn remove_empty_rounds(&mut self) {
        let moves = self.empty_rounds();

        if moves.is_empty() {
            return;
        }

        let inner = (0..self.num_states())
            .map(|state| self.without_epsilon(State::from_index(state)))
            .collect::<Vec<_>>();

        for (state, post) in self.automaton.delta.posts_mut().iter_mut().enumerate() {
            if self.levels.level(State::from_index(state)) != Level::ZERO {
                continue;
            }

            if let Some(mut entry) = post.take(Symbol::EPSILON) {
                entry.filter_map(|next| inner[next]);

                if !entry.targets().is_empty() {
                    post.push(entry);
                }
            }
        }

        self.automaton.unite_closures(&moves);
    }

    /// The states where rounds start that read nothing from both levels, each with the states where these end.
    fn empty_rounds(&self) -> Vec<(State, Entry<K>)> {
        let next = |state: State| self.automaton.delta[state].epsilon_targets();
        let is_start = |state: State| self.levels.level(state) == Level::ZERO;
        let mut union = StateUnion::new();
        let mut moves = Vec::new();

        for start in self.round_starts() {
            let ends = next(start).iter().flat_map(|state| {
                if is_start(*state) {
                    slice::from_ref(state)
                } else {
                    next(*state)
                }
            });

            let ends = union.collect(ends.copied());

            if !ends.is_empty() {
                moves.push((start, Entry::from_sorted(Symbol::EPSILON.into(), ends)));
            }
        }

        moves
    }

    /// The state that has the transitions of `state` except for those under [`EPSILON`](Symbol::EPSILON), a new one if
    /// there are both. There is none for a state on level 0 and if no transitions are left.
    fn without_epsilon(&mut self, state: State) -> Option<State> {
        let level = self.levels.level(state);
        let post = &self.automaton.delta[state];

        if level == Level::ZERO {
            return None;
        }

        if post.entry(Symbol::EPSILON).is_none() {
            return Some(state);
        }

        if post.len() == 1 {
            return None;
        }

        let mut others = post.clone();
        others.take(Symbol::EPSILON);
        let copy = self.push_state(level);
        *self.automaton.delta.post_mut(copy) = others;

        Some(copy)
    }

    /// Finds the rounds from `start` that read nothing and are easy to cut out.
    fn find_rounds(
        &self,
        start: State,
        epsilon: Symbol,
        in_degrees: &[usize],
        rounds: &mut EpsilonRounds,
    ) {
        rounds.inner.clear();
        rounds.others.clear();

        // An interval with other symbols cannot go.
        let targets_of = |state: State| {
            let entry = self.automaton.delta[state].entry(epsilon);

            entry
                .filter(|entry| entry.key() == epsilon.into())
                .map_or(&[][..], Entry::targets)
        };

        let num_inner = self.levels.num_levels() - 1;

        for &first in targets_of(start) {
            let num_found = rounds.inner.len();
            let mut targets = slice::from_ref(&first);

            for level in (1..=num_inner).map(Level::from_index) {
                let &[state] = targets else {
                    break;
                };

                if self.levels.level(state) != level
                    || in_degrees[state] != 1
                    || self.automaton.delta[state].len() != 1
                {
                    break;
                }

                rounds.inner.push(state);
                targets = targets_of(state);
            }

            if rounds.inner.len() < num_found + num_inner || targets.is_empty() {
                rounds.inner.truncate(num_found);
                rounds.others.push(first);
            }
        }
    }

    /// Removes the transitions of the rounds from `start` and returns those of their last states.
    fn cut_out(
        &mut self,
        start: State,
        rounds: &EpsilonRounds,
        epsilon: Symbol,
        union: &mut StateUnion,
    ) -> Entry<K> {
        let num_inner = self.levels.num_levels() - 1;
        let delta = &self.automaton.delta;

        let ends = rounds
            .inner
            .chunks_exact(num_inner)
            .map(|round| delta[round[num_inner - 1]].targets(epsilon));

        let ends = Entry::from_sorted(epsilon.into(), union.unite(ends));
        let posts = self.automaton.delta.posts_mut();

        for &state in [start].iter().chain(&rounds.inner) {
            posts[state].take(epsilon);
        }

        posts[start].merge(Entry::from_sorted(epsilon.into(), &rounds.others));

        ends
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IntervalNfa, IntervalNft, Levels};

    #[test]
    fn empty_rounds_with_a_shared_inner_state() {
        let [start, inner, end] = [0, 1, 2].map(State::from);
        let a = Symbol::from(b'a').into();
        let epsilon = Symbol::EPSILON.into();
        let mut automaton = IntervalNfa::new();

        // All rounds from the start under `a` or nothing, except that nothing can also be read in one jump.
        for (source, key, target) in [
            (start, a, inner),
            (start, epsilon, inner),
            (inner, a, end),
            (inner, epsilon, end),
            (end, epsilon, start),
        ] {
            automaton.delta.insert(source, key, target);
        }

        automaton.initial.insert(start);
        automaton.finals.insert(end);
        let levels = Levels::new(2, [0, 1, 0]);
        let mut nft = IntervalNft::new(automaton, levels).unwrap();
        nft.remove_empty_rounds();

        let copy = State::from(3);
        assert_eq!(nft.levels().level(copy), Level::new(1));
        assert_eq!(*nft.automaton().finals, [end, start]);
        let delta = &nft.automaton().delta;

        for state in [start, end] {
            assert_eq!(delta[state].targets(b'a'), [inner]);
            assert_eq!(delta[state].targets(Symbol::EPSILON), [copy]);
        }

        assert!(delta[copy].moves().eq([(a, end)]));
        assert_eq!(nft.empty_rounds(), Vec::new());
    }
}
