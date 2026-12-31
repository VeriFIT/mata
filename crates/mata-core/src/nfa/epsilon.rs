//! Transitions that read nothing, and their removal.
//!
//! The removal visits the strongly connected components of these transitions, each one after all that it leads to. A
//! component takes over the transitions of those, which have all of theirs by then.

use std::borrow::Cow;
use std::{iter, mem, slice};

use indexmap::IndexMap;
use mata_types::ids::OptionalState;
use rustc_hash::FxBuildHasher;

use super::reachability::SccSearch;
use super::search::{Step, run_to};
use crate::delta::{Entry, PostBuilder, StateUnion, in_order};
use crate::{Automaton, Key, Run, State, Symbol, Word};

/// Which transitions read nothing. By default, these are the ones under [`EPSILON`](Symbol::EPSILON).
///
/// Most operations have two forms. The short one, such as [`accepts`](Automaton::accepts), uses the default, and so
/// does the one with limits. The one with options, such as [`accepts_with`](Automaton::accepts_with), takes this value,
/// alone or as a field of the options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Epsilon {
    /// None, so [`EPSILON`](Symbol::EPSILON) is a symbol like the others.
    Symbol,
    /// Those under [`EPSILON`](Symbol::EPSILON). It stands for nothing in a word, too. This is the default.
    #[default]
    Nothing,
    /// Those under this symbol and all larger ones, of which `EPSILON` is the largest. They stand for nothing in a
    /// word, too. This is for automata with several symbols that read nothing, such as those that mark a place in a
    /// word.
    NothingFrom(Symbol),
}

impl Epsilon {
    /// The first symbol that stands for nothing, if there is one. All symbols above it do so too.
    #[inline]
    pub(super) const fn first(self) -> Option<Symbol> {
        match self {
            Epsilon::Symbol => None,
            Epsilon::Nothing => Some(Symbol::EPSILON),
            Epsilon::NothingFrom(first) => Some(first),
        }
    }

    /// Takes the symbols that stand for nothing out of `word`.
    pub(super) fn remove_from(self, word: &mut Word) {
        if let Some(first) = self.first() {
            word.retain(|&symbol| symbol < first);
        }
    }

    /// The `symbols` that do not stand for nothing, in increasing order and each of them once.
    pub(super) fn letters_in<K: Key>(self, symbols: impl IntoIterator<Item: Into<K>>) -> Vec<K> {
        let mut letters = in_order::<K>(symbols);

        let Some(first) = self.first() else {
            return letters;
        };

        let num_letters = letters.partition_point(|key| key.last_symbol() < first);

        let Some(&next) = letters.get(num_letters) else {
            return letters;
        };

        letters.truncate(num_letters);

        // An interval can have symbols on both sides.
        if next.first_symbol() < first {
            letters.push(next.part_below(first));
        }

        letters
    }
}

impl<K: Key> Automaton<K> {
    /// An automaton for the same words without transitions that read nothing, which is this one if it has none. The
    /// states have the same numbers.
    pub(super) fn without_epsilon(&self, epsilon: Epsilon) -> Cow<'_, Automaton<K>> {
        let Some(first) = self.first_silent(epsilon) else {
            return Cow::Borrowed(self);
        };

        let mut automaton = self.clone();
        automaton.remove_epsilons_from(first);

        Cow::Owned(automaton)
    }

    /// The run of this automaton for a `run` of the automaton [`without_epsilon`](Automaton::without_epsilon), which
    /// has the steps that read nothing too.
    pub(super) fn with_silent_steps(&self, run: Run, epsilon: Epsilon) -> Run {
        let Some(first) = self.first_silent(epsilon) else {
            return run;
        };

        let mut complete = Run::default();

        for (&symbol, &[source, target]) in run.word.iter().zip(run.path.array_windows()) {
            let has_step = |state: State| self.delta[state].contains(symbol, target);
            self.append_silent_steps(&mut complete, source, first, has_step);
            complete.word.push(symbol);
        }

        let last = run.path[run.word.len()];
        let is_final = |state| self.finals.contains(state);
        self.append_silent_steps(&mut complete, last, first, is_final);

        complete
    }

    /// Appends the shortest run from `start` under `first` and the symbols above it to a state for which `is_end`
    /// holds.
    fn append_silent_steps(
        &self,
        run: &mut Run,
        start: State,
        first: Symbol,
        is_end: impl Fn(State) -> bool,
    ) {
        // The states that were found, each with the step that led to it first.
        let mut steps: IndexMap<State, Step, FxBuildHasher> =
            IndexMap::from_iter([(start, Step::root(0))]);

        let mut parent = 0;

        while let Some((&state, _)) = steps.get_index(parent)
            && !is_end(state)
        {
            let post = &self.delta[state];
            let num_read = post.partition_point(|entry| entry.key().last_symbol() < first);

            for entry in &post[num_read..] {
                let symbol = entry.key().first_symbol().max(first);

                for &target in entry.targets() {
                    steps.entry(target).or_insert(Step { parent, symbol });
                }
            }

            parent += 1;
        }

        let silent = run_to(parent, |node| steps[node], |node| steps.keys()[node]);
        run.word.extend(silent.word);
        run.path.extend(silent.path);
    }

    /// Does the same as [`without_epsilon`](Automaton::without_epsilon) in place.
    pub(super) fn drop_epsilon(&mut self, epsilon: Epsilon) {
        if let Some(first) = epsilon.first() {
            self.remove_epsilons_from(first);
        }
    }

    /// The first symbol that stands for nothing, if a transition is under it or a symbol above it.
    fn first_silent(&self, epsilon: Epsilon) -> Option<Symbol> {
        let first = epsilon.first()?;
        let mut last_entries = self.delta.posts().iter().filter_map(|post| post.last());

        last_entries
            .any(|entry| entry.key().last_symbol() >= first)
            .then_some(first)
    }

    /// Removes the transitions under `first` and the symbols above it like
    /// [`remove_epsilon`](Automaton::remove_epsilon).
    fn remove_epsilons_from(&mut self, first: Symbol) {
        let mut moves = Vec::new();
        let mut union = StateUnion::new();

        for (state, post) in self.delta.posts_mut().iter_mut().enumerate() {
            let mut num_kept = post.partition_point(|entry| entry.key().last_symbol() < first);

            let Some(entry) = post.get(num_kept) else {
                continue;
            };

            let targets = union.unite(post[num_kept..].iter().map(Entry::targets));
            moves.push((
                State::from_index(state),
                Entry::from_sorted(first.into(), targets),
            ));

            // An interval can have symbols on both sides.
            if entry.key().first_symbol() < first {
                post.entries_mut()[num_kept] = entry.with_key(entry.key().part_below(first));
                num_kept += 1;
            }

            post.remove_range(num_kept..post.len());
        }

        if !moves.is_empty() {
            self.unite_closures(&moves);
        }
    }

    /// Removes the transitions under `epsilon`, which read nothing.
    ///
    /// Every state takes over the transitions of the states that it reached by them, and becomes final if one of these
    /// is. So the accepted language stays the same, and so do the numbers of the states.
    ///
    /// ```
    /// use mata_core::{Nfa, Symbol};
    ///
    /// let a = Symbol::from(b'a');
    /// let mut nfa = Nfa {
    ///     delta: [(0, Symbol::EPSILON, 1), (1, a, 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    ///
    /// nfa.remove_epsilon(Symbol::EPSILON);
    /// assert_eq!(nfa.used_symbols(), [a]);
    /// assert!(nfa.finals.contains(0));
    /// assert!(nfa.accepts(b"a"));
    /// ```
    pub fn remove_epsilon(&mut self, epsilon: impl Into<Symbol>) {
        self.remove_moves(epsilon.into());
    }

    /// Removes the transitions under `symbol` as if they read nothing.
    fn remove_moves(&mut self, symbol: Symbol) {
        let mut moves = Vec::new();

        for (state, post) in self.delta.posts_mut().iter_mut().enumerate() {
            if let Some(entry) = post.take(symbol) {
                moves.push((State::from_index(state), entry));
            }
        }

        if !moves.is_empty() {
            self.unite_closures(&moves);
        }
    }

    /// Gives every state the transitions of all states that a path of `moves` leads to from it, and makes it final if
    /// one of these is.
    ///
    /// `moves` has every state with a move once, together with the states that it can move to. The symbols do not
    /// matter.
    pub(crate) fn unite_closures(&mut self, moves: &[(State, Entry<K>)]) {
        let num_states = moves
            .iter()
            .filter_map(|(state, entry)| entry.targets().last().max(Some(state)))
            .max()
            .map_or(0, |state| state.index() + 1);

        self.delta.allocate(num_states);
        let posts = self.delta.posts_mut();

        // The position of every state in `moves`.
        let mut positions = vec![OptionalState::NONE; posts.len()];

        for (position, (state, _)) in moves.iter().enumerate() {
            positions[*state] = State::from_index(position).into();
        }

        let entries_of = |state: State| {
            positions[state]
                .get()
                .map_or(&[][..], |position| slice::from_ref(&moves[position].1))
        };

        let sources = moves.iter().map(|&(state, _)| state);
        let mut search = SccSearch::among(sources.clone(), posts.len());
        let mut roots = sources.clone();

        let mut builder = K::Builder::default();
        // The states whose posts the closure of a component takes over.
        let mut parts = Vec::new();
        // The states of a component have the same closure. The first one stands for all of them.
        let mut leaders = State::first(posts.len()).collect::<Vec<_>>();
        // The leader of the last component that took the closure of a leader.
        let mut takers = vec![OptionalState::NONE; posts.len()];
        let mut is_final = vec![false; posts.len()];

        for state in &self.finals {
            if let Some(is_final) = is_final.get_mut(state.index()) {
                *is_final = true;
            }
        }

        // A component comes after all that it leads to, so their closures are there already.
        while let Some(component) = search.next_component(&mut roots, entries_of) {
            let leader = component[0];

            for state in component {
                leaders[*state] = leader;
            }

            parts.clear();
            parts.extend_from_slice(&component[1..]);

            for &state in component {
                for target in entries_of(state).iter().flat_map(Entry::targets) {
                    let part = leaders[*target];
                    let last = mem::replace(&mut takers[part], leader.into());

                    if last.get() != Some(leader) {
                        parts.push(part);
                    }
                }
            }

            let mut post = mem::take(&mut posts[leader]);
            builder.extend(&mut post, parts.iter().map(|part| &posts[*part]));

            let reaches_final = iter::once(&leader)
                .chain(&parts)
                .any(|part| is_final[*part]);

            for state in component {
                is_final[*state] = reaches_final;
            }

            for state in &component[1..] {
                posts[*state] = post.clone();
            }

            posts[leader] = post;
        }

        self.finals.extend(sources.filter(|state| is_final[*state]));
    }
}
