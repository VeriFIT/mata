//! Complements and complete transducers.

use std::array;
use std::collections::BTreeSet;

use mata_core::delta::Post;
use mata_core::nfa::{Epsilon, UnknownSymbol};
use mata_core::nft::{DontCare, WrongSinks};
use mata_core::{Level, Levels, Nfa, Nft, State, Symbol};

use super::inclusion::{ALPHABETS, SEEDS, flat, letters_of, transducers};
use super::{A, B, C};
use crate::naive::{self, OVER_SYMBOLS};
use crate::nth_state;

/// Whether exactly one of the automata accepts each word over `letters` whose length is a multiple of `num_levels`.
pub(super) fn are_complements(
    left: &Nfa,
    right: &Nfa,
    letters: &[Symbol],
    num_levels: usize,
) -> bool {
    let initial = [left, right].map(naive::initial);
    let mut visited = BTreeSet::from([(0, initial.clone())]);
    let mut stack = vec![(0, initial)];

    while let Some((level, sets)) = stack.pop() {
        if level == 0 && naive::is_accepting(left, &sets[0]) == naive::is_accepting(right, &sets[1])
        {
            return false;
        }

        for &letter in letters {
            let next = (
                (level + 1) % num_levels,
                [
                    naive::step(left, &sets[0], letter),
                    naive::step(right, &sets[1], letter),
                ],
            );

            if visited.insert(next.clone()) {
                stack.push(next);
            }
        }
    }

    true
}

#[test]
fn random_complements() {
    for nft in transducers(SEEDS / 3) {
        let num_levels = nft.levels().num_levels();

        for symbols in ALPHABETS {
            let letters = letters_of(symbols);
            let complement = nft.complement(symbols);
            assert_eq!(complement.check_levels(), Ok(()));
            assert_eq!(complement.levels().len(), complement.num_states());

            for state in &complement.automaton().reachable_states() {
                let post = &complement.automaton().delta[state];
                assert!(letters.iter().all(|&letter| post.entry(letter).is_some()));
            }

            if !nft.automaton().initial.is_empty() {
                assert!(complement.is_deterministic());
            }

            let accepting = flat(&nft, DontCare::Replace(symbols));
            let rejecting = flat(&complement, DontCare::Keep);
            assert!(are_complements(
                &accepting, &rejecting, &letters, num_levels
            ));
        }
    }
}

/// The complement of nothing has all words, also those with more symbols on some tapes than on others.
#[test]
fn complement_without_initial_states() {
    const LEN: usize = 6;

    let nft = Nft::new(Nfa::with_states(1), Levels::new(3, [Level::ZERO])).unwrap();
    let complement = nft.complement([A]);
    let accepting = flat(&complement, DontCare::Keep);

    for choice in 0..1 << LEN {
        let word: [Symbol; LEN] = array::from_fn(|index| {
            if choice >> index & 1 == 0 {
                A
            } else {
                Symbol::EPSILON
            }
        });

        assert!(naive::accepts(&accepting, &word, Epsilon::Symbol));
    }
}

/// Several jumps under each symbol, where those under C lead to no final state.
#[test]
fn complement_of_many_jumps() {
    let letters = [A, B, C];
    let [end, dead_end] = [6, 7].map(nth_state);
    let mut automaton = Nfa::with_states(8);
    automaton.finals.insert(end);

    for source in (0..6).map(nth_state) {
        automaton.initial.insert(source);
        automaton.delta.insert(source, A, end);
        automaton.delta.insert(source, B, end);
        automaton.delta.insert(source, C, dead_end);
    }

    let nft = Nft::new(automaton, Levels::new(2, [Level::ZERO; 8])).unwrap();
    let complement = nft.complement(letters);
    let accepting = flat(&nft, DontCare::Keep);
    let rejecting = flat(&complement, DontCare::Keep);
    assert!(are_complements(&accepting, &rejecting, &letters, 2));
}

#[test]
fn complete() {
    for nft in transducers(SEEDS) {
        for symbols in [
            &[A, B][..],
            &[A, B, C],
            &[A, B, Symbol::EPSILON],
            &[A, B, Symbol::DONT_CARE],
        ] {
            let is_total = |post: &Post| {
                symbols.iter().all(|&symbol| {
                    post.entry(symbol).is_some()
                        || !symbol.is_epsilon() && post.entry(Symbol::DONT_CARE).is_some()
                })
            };

            let expected = nft
                .automaton()
                .reachable_states()
                .iter()
                .all(|state| is_total(&nft.automaton().delta[state]));

            assert_eq!(nft.is_complete(symbols), Ok(expected));
        }
    }

    let mut automaton = Nfa::new();
    let state = State::from(0);
    automaton.delta.insert(state, B, state);
    automaton.initial.insert(state);
    let nft = Nft::from(automaton);
    assert_eq!(nft.is_complete([A]), Err(UnknownSymbol { symbol: B }));
    assert_eq!(nft.is_complete(b""), Err(UnknownSymbol { symbol: B }));
}

#[test]
fn missing_transitions() {
    for nft in transducers(SEEDS) {
        let num_states = nft.num_states();
        let num_levels = nft.levels().num_levels();
        let next = |level: Level| (level.index() + 1) % num_levels;

        for symbols in ALPHABETS {
            let misses_any = nft.automaton().states().any(|state| {
                symbols
                    .iter()
                    .any(|&symbol| nft.automaton().delta[state].entry(symbol).is_none())
            });

            let sinks = (num_states..num_states + num_levels)
                .map(nth_state)
                .collect::<Vec<_>>();

            let mut completed = nft.clone();
            let new_sinks = completed.make_complete(symbols);
            assert_eq!(new_sinks, misses_any.then(|| sinks.clone()));

            if !misses_any {
                assert!(completed.is_identical(&nft));
                continue;
            }

            assert_eq!(completed.num_states(), num_states + num_levels);
            assert_eq!(completed.check_levels(), Ok(()));

            for state in completed.automaton().states() {
                let post = &completed.automaton().delta[state];
                let sink = num_states + next(completed.levels().level(state));

                for symbol in [A, B, C, Symbol::DONT_CARE, Symbol::EPSILON] {
                    let old = nft.automaton().delta[state].targets(symbol);

                    if old.is_empty() && symbols.contains(&symbol) {
                        assert_eq!(post.targets(symbol), [nth_state(sink)]);
                    } else {
                        assert_eq!(post.targets(symbol), old);
                    }
                }
            }

            // The same states serve as sinks once more, and nothing is left to add.
            let mut again = completed.clone();
            assert_eq!(again.make_complete_with(symbols, &sinks), Ok(false));
            assert!(again.is_identical(&completed));

            let mut others = nft.clone();

            for level in 0..num_levels {
                others
                    .add_state(Level::new(level.try_into().unwrap()))
                    .unwrap();
            }

            assert_eq!(others.make_complete_with(symbols, &sinks), Ok(true));
            assert!(others.is_identical(&completed));
        }
    }
}

#[test]
fn symbols_in_any_order() {
    let mut num_accepting = 0;

    for nft in transducers(SEEDS / 2) {
        for symbols in ALPHABETS {
            let mut others = symbols.iter().rev().copied().collect::<Vec<_>>();
            others.extend(symbols);

            assert_eq!(nft.is_complete(&others), nft.is_complete(symbols));
            let [found, expected] =
                [&others, symbols].map(|symbols| flat(&nft.complement(symbols), DontCare::Keep));

            assert!(found.is_equivalent_to_with(&expected, OVER_SYMBOLS));

            let is_universal = nft.is_universal(symbols);
            assert_eq!(nft.is_universal(&others), is_universal);

            let rejected = nft.find_rejected_word(&others);
            assert_eq!(rejected.is_none(), is_universal);
            num_accepting += usize::from(rejected != Some(vec![]));

            if let Some(rejected) = rejected {
                let accepting = flat(&nft, DontCare::Replace(symbols));
                assert!(!naive::accepts(&accepting, &rejected, Epsilon::Symbol));
            }

            let [mut completed, mut expected] = [&nft; 2].map(Nft::clone);
            let sinks = expected.make_complete(symbols);
            assert_eq!(completed.make_complete(&others), sinks);
            assert!(completed.is_identical(&expected));

            if let Some(sinks) = sinks {
                let is_changed = completed.make_complete_with(&others, &sinks);
                assert_eq!(is_changed, Ok(false));
            }

            let [found, expected] =
                [&others, symbols].map(|symbols| flat(&nft, DontCare::Replace(symbols)));

            assert!(found.is_equivalent_to_with(&expected, OVER_SYMBOLS));
        }
    }

    assert!(num_accepting > 50, "{num_accepting}");
}

#[test]
fn wrong_sinks() {
    let mut nft = Nft::new(Nfa::new(), Levels::empty(2)).unwrap();
    let [inner, outer] = [1, 0].map(|level| nft.add_state(level).unwrap());
    let outside = State::from(2);

    for sinks in [
        &[][..],
        &[outer],
        &[inner, outer],
        &[outer, outer],
        &[outer, outside],
        &[outside, inner],
        &[outer, inner, outside],
    ] {
        assert_eq!(nft.make_complete_with([A], sinks), Err(WrongSinks));
    }

    assert_eq!(nft.make_complete_with([A], [outer, inner]), Ok(true));
    assert_eq!(nft.automaton().delta[outer].targets(A), [inner]);
    assert_eq!(nft.automaton().delta[inner].targets(A), [outer]);
}
