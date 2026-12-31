//! Random automata.

use mata_core::{Nfa, State, Symbol, Transition};
use rand::RngExt;
use rand::rngs::Xoshiro256PlusPlus;

use crate::nth_state;

/// The number of states in a segment of [`segment_automaton`].
pub(crate) const SEGMENT_SIZE: usize = 4;

fn state(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> State {
    nth_state(rng.random_range(0..num_states))
}

fn transitions(
    rng: &mut Xoshiro256PlusPlus,
    num_states: usize,
    num_symbols: u32,
    count: usize,
) -> Vec<Transition> {
    (0..count)
        .map(|_| {
            let source = state(rng, num_states);
            let symbol = Symbol::new(rng.random_range(0..num_symbols));

            Transition::new(source, symbol, state(rng, num_states))
        })
        .collect()
}

pub(crate) fn nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let num_states = rng.random_range(1..12);
    let count = rng.random_range(0..3 * num_states);
    let mut nfa = Nfa::with_states(num_states);
    nfa.delta.extend(transitions(rng, num_states, 3, count));

    for _ in 0..rng.random_range(0..3) {
        nfa.initial.insert(state(rng, num_states));
    }

    for _ in 0..rng.random_range(0..3) {
        nfa.finals.insert(state(rng, num_states));
    }

    nfa
}

/// A deterministic automaton, complete over the three symbols if `is_complete`.
pub(crate) fn dfa(rng: &mut Xoshiro256PlusPlus, is_complete: bool) -> Nfa {
    let num_states = rng.random_range(1..12);
    let mut dfa = Nfa::with_states(num_states);
    dfa.initial.insert(state(rng, num_states));

    for source in 0..num_states {
        for symbol in 0..3 {
            if is_complete || rng.random_bool(0.6) {
                let target = state(rng, num_states);
                dfa.delta
                    .insert(nth_state(source), Symbol::new(symbol), target);
            }
        }

        if rng.random_bool(0.3) {
            dfa.finals.insert(nth_state(source));
        }
    }

    dfa
}

/// A chain of automata that read the symbols 0 and 1, with transitions under `delimiters` from each to the next one.
///
/// Every cut has the same delimiter for all its transitions, or several ones if `is_mixed`. The states of a segment
/// have `SEGMENT_SIZE` consecutive numbers.
pub(crate) fn segment_automaton(
    rng: &mut Xoshiro256PlusPlus,
    delimiters: &[Symbol],
    is_mixed: bool,
) -> Nfa {
    let num_segments = rng.random_range(1..5);
    let mut nfa = Nfa::with_states(num_segments * SEGMENT_SIZE);
    let pick = |rng: &mut Xoshiro256PlusPlus, segment: usize| {
        nth_state(segment * SEGMENT_SIZE + rng.random_range(0..SEGMENT_SIZE))
    };

    for segment in 0..num_segments {
        for _ in 0..rng.random_range(0..6) {
            let source = pick(rng, segment);
            let symbol = Symbol::new(rng.random_range(0..2));
            nfa.delta.insert(source, symbol, pick(rng, segment));
        }

        if segment + 1 < num_segments {
            let common = delimiters[rng.random_range(0..delimiters.len())];

            for _ in 0..rng.random_range(1..5) {
                let symbol = if is_mixed {
                    delimiters[rng.random_range(0..delimiters.len())]
                } else {
                    common
                };

                let source = pick(rng, segment);
                nfa.delta.insert(source, symbol, pick(rng, segment + 1));
            }
        }
    }

    for _ in 0..rng.random_range(1..3) {
        nfa.initial.insert(pick(rng, 0));
        nfa.finals.insert(pick(rng, num_segments - 1));
    }

    nfa
}
