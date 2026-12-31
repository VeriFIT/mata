//! Abstractions that merge states with similar languages.
//!
//! The states are those of a DFA. They are split into classes, by the classes of their targets for words of bounded
//! length or by the states of the predicates that share a word with them, and every class becomes one state.

use std::borrow::Cow;

use super::search::PairStore;
use super::{Direction, Epsilon};
use crate::{Nfa, Renaming, State, Transition};

/// Which words of bounded length are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BoundedWords {
    /// The accepted ones. This is the default.
    #[default]
    Accepted,
    /// All that can be read, as if every state were final.
    Readable,
}

/// Which languages of a predicate are compared with those of the states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Granularity {
    /// The language of every state. This is the default.
    #[default]
    States,
    /// The languages of the initial states only.
    Languages,
}

/// How [`collapse_by_length`](Nfa::collapse_by_length) compares states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LengthCollapse {
    /// The words that count.
    pub words: BoundedWords,
    /// The side of a state on which the words are read.
    pub direction: Direction,
    /// Which transitions read nothing. The result has none of them.
    pub epsilon: Epsilon,
}

/// How [`collapse_by_predicates`](Nfa::collapse_by_predicates) compares states.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PredicateCollapse {
    /// The languages of the predicates that count.
    pub granularity: Granularity,
    /// The side of a state on which the words are read.
    pub direction: Direction,
    /// Which transitions read nothing, in the predicates too. The result has none of them.
    pub epsilon: Epsilon,
}

impl Nfa {
    /// The automaton in which the states are merged that agree on all words with at most `length` symbols.
    ///
    /// The states are those of a deterministic automaton for the same language, which the function builds first. The
    /// result accepts all words that this automaton accepts and maybe more, and may be nondeterministic. For a large
    /// enough `length` it is the least deterministic automaton of the language.
    ///
    /// An automaton that accepts nothing becomes a single initial state.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // Only the last two states accept a word with at most one symbol, and the others become one.
    /// let collapsed = Nfa::from_word(b"aaaa").collapse_by_length(1);
    /// assert!(collapsed.accepts(b"aaaa"));
    /// assert!(collapsed.accepts(b"aaaaaaa"));
    /// assert!(!collapsed.accepts(b"a"));
    /// ```
    #[must_use]
    pub fn collapse_by_length(&self, length: usize) -> Nfa {
        self.collapse_by_length_with(length, LengthCollapse::default())
    }

    /// Does the same as [`collapse_by_length`](Nfa::collapse_by_length) with the given options.
    #[must_use]
    pub fn collapse_by_length_with(&self, length: usize, options: LengthCollapse) -> Nfa {
        let mut oriented = self.oriented(options.direction, options.epsilon);

        if options.words == BoundedWords::Readable {
            let states = oriented.states();
            oriented.finals.extend(states);
        }

        if oriented.num_states() == 0 {
            return Nfa::empty_dfa();
        }

        let mut dfa = oriented.into_dfa(Epsilon::Symbol);

        // A missing transition and one into a state without short words have to look the same.
        let symbols = dfa.delta.used_keys().to_vec();
        dfa.make_complete(&symbols, None);

        let is_final = |state| usize::from(dfa.finals.contains(state));
        let mut classes = Renaming::merging(2, dfa.states().map(is_final));

        for _ in 0..length {
            let refined = classes.refined(|state| {
                let targets = dfa.delta[state].successors();
                targets.map(|target| classes.class_of(target))
            });

            if refined == classes {
                break;
            }

            classes = refined;
        }

        dfa.collapsed(&classes, options.direction)
    }

    /// The automaton in which the states are merged that `predicates` do not tell apart.
    ///
    /// The language of a state is the set of words from it to a final state. For each state, the function notes which
    /// states of the predicates share a word with it. States with the same notes become one.
    ///
    /// The states are those of a deterministic automaton for the same language, which the function builds first. The
    /// result accepts all words that this automaton accepts and maybe more, and may be nondeterministic. It has no word
    /// in common with a predicate unless this automaton has one.
    ///
    /// An automaton that accepts nothing becomes a single initial state.
    ///
    /// ```
    /// use mata_core::Nfa;
    ///
    /// // The first two states accept neither b nor the empty word, so they become one.
    /// let collapsed = Nfa::from_word(b"aab").collapse_by_predicates([&Nfa::from_word(b"b")]);
    /// assert!(collapsed.accepts(b"aab"));
    /// assert!(collapsed.accepts(b"aaaaab"));
    /// assert!(!collapsed.accepts(b"b"));
    /// ```
    #[must_use]
    pub fn collapse_by_predicates<'a>(&self, predicates: impl IntoIterator<Item = &'a Nfa>) -> Nfa {
        self.collapse_by_predicates_with(predicates, PredicateCollapse::default())
    }

    /// Does the same as [`collapse_by_predicates`](Nfa::collapse_by_predicates) with the given options.
    ///
    /// With [`Languages`](Granularity::Languages), the result can have a word in common with a predicate although this
    /// automaton has none.
    #[must_use]
    pub fn collapse_by_predicates_with<'a>(
        &self,
        predicates: impl IntoIterator<Item = &'a Nfa>,
        options: PredicateCollapse,
    ) -> Nfa {
        let oriented = self.oriented(options.direction, options.epsilon);

        if oriented.num_states() == 0 {
            return Nfa::empty_dfa();
        }

        let dfa = oriented.into_dfa(Epsilon::Symbol);
        let reverted = dfa.reverted();
        let mut classes = Renaming::merging(1, dfa.states().map(|_| 0));

        for predicate in predicates {
            let mut reverted_predicate = predicate.without_epsilon(options.epsilon);

            if options.direction == Direction::Forward {
                reverted_predicate = Cow::Owned(reverted_predicate.reverted());
            }

            let mut partners = partners(&reverted, &reverted_predicate, options.granularity);

            for states in &mut partners {
                states.sort_unstable();
            }

            classes = classes.refined(|state| partners[state].iter().copied());
        }

        dfa.collapsed(&classes, options.direction)
    }

    /// The useful part of the automaton without transitions that read nothing, turned around for the backward
    /// direction.
    fn oriented(&self, direction: Direction, epsilon: Epsilon) -> Nfa {
        let automaton = self.without_epsilon(epsilon);
        let mut oriented = match direction {
            Direction::Forward => automaton.into_owned(),
            Direction::Backward => automaton.reverted(),
        };

        oriented.trim();
        oriented.delta.drop_empty_entries();

        oriented
    }

    /// The automaton with a state for each class, turned back if this one was turned around.
    fn collapsed(&self, classes: &Renaming, direction: Direction) -> Nfa {
        let class_of = |state| classes.class_of(state);
        let transitions = self
            .delta
            .transitions()
            .map(|t| Transition::new(class_of(t.source), t.symbol, class_of(t.target)));

        let mut merged = Nfa::with_states(classes.num_new_states());
        merged.delta.extend(transitions);
        merged
            .initial
            .extend(self.initial.iter().copied().map(class_of));

        merged
            .finals
            .extend(self.finals.iter().copied().map(class_of));

        merged.trim();

        match direction {
            Direction::Forward => merged,
            Direction::Backward => merged.reverted(),
        }
    }
}

/// For every state of `reverted`, the states of the predicate with a common word.
///
/// Both automata are turned around, so that their runs start at the ends of the words.
fn partners(reverted: &Nfa, reverted_predicate: &Nfa, granularity: Granularity) -> Vec<Vec<State>> {
    let is_counted = |partner: &State| {
        granularity == Granularity::States || reverted_predicate.finals.contains(*partner)
    };
    let mut pairs = PairStore::new(reverted.num_states(), reverted_predicate.num_states());
    let mut partners = vec![Vec::new(); reverted.num_states()];

    for &state in &reverted.initial {
        for &partner in &reverted_predicate.initial {
            pairs.insert(state, partner);
        }
    }

    let mut batch = Vec::new();

    while let Some(state) = pairs.take_batch(&mut batch) {
        // Every pair is in one batch.
        partners[state].extend(batch.iter().copied().filter(is_counted));

        for &partner in &batch {
            let common = reverted.delta[state].common(&reverted_predicate.delta[partner]);

            for (entry, partner_entry) in common {
                for &target in entry.targets() {
                    for &partner_target in partner_entry.targets() {
                        pairs.insert(target, partner_target);
                    }
                }
            }
        }
    }

    partners
}
