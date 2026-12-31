//! Minimization against Moore's algorithm.

use std::collections::{BTreeMap, BTreeSet};

use mata_core::nfa::NotDeterministic;
use mata_core::{Nfa, State, Symbol};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::naive::is_same;
use crate::nth_state;
use crate::random::{self, SYMBOLS};

const SEEDS: u64 = 1000;

fn nfa(transitions: &[(usize, u32, usize)], initial: &[usize], finals: &[usize]) -> Nfa {
    let mut nfa = Nfa::new();
    nfa.initial = initial.iter().copied().map(nth_state).collect();
    nfa.finals = finals.iter().copied().map(nth_state).collect();

    for &(source, symbol, target) in transitions {
        nfa.delta
            .insert(nth_state(source), symbol, nth_state(target));
    }

    nfa
}

/// The classes of the states that accept the same words. The last class is that of a state that accepts none.
fn moore(dfa: &Nfa) -> Vec<usize> {
    let dead = dfa.num_states();
    let successor = |state: usize, symbol: Symbol| {
        dfa.delta
            .posts()
            .get(state)
            .and_then(|post| post.iter().find(|entry| entry.key() == symbol))
            .map_or(dead, |entry| entry.targets()[0].index())
    };

    let mut classes = (0..=dead)
        .map(|state| usize::from(dfa.finals.contains(nth_state(state))))
        .collect::<Vec<_>>();

    loop {
        let mut numbers = BTreeMap::new();
        let refined = (0..=dead)
            .map(|state| {
                let targets = SYMBOLS.map(|symbol| classes[successor(state, symbol)]);
                let next = numbers.len();
                *numbers.entry((classes[state], targets)).or_insert(next)
            })
            .collect::<Vec<_>>();

        if numbers.len() == classes.iter().collect::<BTreeSet<_>>().len() {
            return refined;
        }

        classes = refined;
    }
}

fn pairs_of_states(nfa: &Nfa) -> impl Iterator<Item = (State, State)> {
    nfa.states().flat_map(|p| nfa.states().map(move |q| (p, q)))
}

fn is_minimal(dfa: &Nfa) -> bool {
    if dfa.initial.len() != 1 || !dfa.delta.has_unique_targets() {
        return false;
    }

    if dfa.finals.is_empty() {
        return dfa.num_states() == 1 && dfa.delta.is_empty();
    }

    let classes = moore(dfa).into_iter().collect::<BTreeSet<_>>();

    dfa.reachable_states().len() == dfa.num_states() && classes.len() == dfa.num_states() + 1
}

#[test]
fn examples() {
    // Each automaton with the numbers of the states and transitions of the minimal one.
    let examples = [
        (nfa(&[], &[0], &[0]), 1, 0),
        (nfa(&[(0, 0, 1)], &[0], &[1]), 2, 1),
        (nfa(&[(0, 0, 1), (1, 0, 2), (2, 0, 3)], &[0], &[3]), 4, 3),
        (
            nfa(&[(0, 1, 2), (1, 0, 1), (1, 1, 1), (2, 1, 1)], &[0], &[1]),
            3,
            4,
        ),
        (
            nfa(
                &[
                    (0, 0, 1),
                    (1, 0, 2),
                    (2, 0, 4),
                    (4, 1, 5),
                    (4, 0, 3),
                    (5, 0, 6),
                    (3, 0, 1),
                ],
                &[0],
                &[1, 6],
            ),
            6,
            6,
        ),
        // The states 1 and 2 accept the same words, and so do 3 and 4.
        (
            nfa(
                &[
                    (0, 0, 1),
                    (0, 1, 2),
                    (1, 0, 3),
                    (2, 0, 4),
                    (3, 1, 3),
                    (4, 1, 4),
                ],
                &[0],
                &[3, 4],
            ),
            3,
            4,
        ),
        // The words with the symbol 0 in the third place from the end.
        (
            nfa(
                &[
                    (0, 0, 0),
                    (0, 1, 0),
                    (0, 0, 1),
                    (1, 0, 2),
                    (1, 1, 2),
                    (2, 0, 3),
                    (2, 1, 3),
                ],
                &[0],
                &[3],
            ),
            8,
            16,
        ),
    ];

    for (nfa, num_states, num_transitions) in examples {
        let minimal = nfa.minimize();
        assert_eq!(minimal.num_states(), num_states);
        assert_eq!(minimal.delta.num_transitions(), num_transitions);
        assert!(minimal.is_minimal());
        assert!(is_minimal(&minimal));
        assert!(is_same(&minimal, &nfa));
    }
}

#[test]
fn empty_language() {
    let without_finals = nfa(&[(0, 0, 1), (1, 1, 0)], &[0], &[]);
    let without_initial = nfa(&[(0, 0, 1), (1, 1, 0)], &[], &[1]);
    let unreachable = nfa(&[(0, 0, 0), (1, 1, 2)], &[0], &[2]);

    for nfa in [Nfa::new(), without_finals, without_initial, unreachable] {
        let minimal = nfa.minimize();
        assert_eq!(minimal.num_states(), 1);
        assert_eq!(*minimal.initial, [State::from(0)]);
        assert!(minimal.finals.is_empty());
        assert!(minimal.delta.is_empty());
        assert!(minimal.is_minimal());
    }
}

#[test]
fn useless_states() {
    // The first automaton accepts nothing in spite of its loop. The others have a state that no run reaches, or one
    // that no accepting run visits.
    for nfa in [
        nfa(&[(0, 0, 0)], &[0], &[]),
        nfa(&[(1, 0, 0)], &[0], &[0]),
        nfa(&[(0, 0, 1)], &[0], &[0]),
    ] {
        assert!(!nfa.is_minimal());
        assert!(nfa.minimize().is_minimal());
    }
}

#[test]
fn random_automata() {
    for seed in 0..SEEDS {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let minimal = nfa.minimize();
        assert!(is_minimal(&minimal));
        assert!(minimal.is_minimal());
        assert!(is_same(&minimal, &nfa));
    }
}

#[test]
fn random_dfas() {
    let mut num_minimal = 0;

    for seed in 0..SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut dfa = random::dfa(rng, seed % 2 == 0);
        let (reduced, renaming) = dfa.minimize_dfa().unwrap();
        assert!(reduced.is_identical(&dfa.merged(&renaming)));
        assert!(reduced.delta.is_empty() || reduced.delta.has_unique_targets());
        assert!(is_same(&reduced, &dfa));
        assert_eq!(dfa.is_minimal(), is_minimal(&dfa));

        // Merged states accept the same words, also those that lie on no accepting run.
        let classes = moore(&dfa);

        for (left, right) in pairs_of_states(&dfa) {
            let is_merged = renaming.get(left) == renaming.get(right);
            assert!(!is_merged || classes[left] == classes[right]);
        }

        // Only the states on accepting runs count for the minimal automaton.
        dfa.trim();
        assert_eq!(dfa.is_minimal(), is_minimal(&dfa));
        num_minimal += u64::from(dfa.is_minimal());

        if !dfa.finals.is_empty() {
            let classes = moore(&dfa);
            let (minimal, renaming) = dfa.minimize_dfa().unwrap();
            assert!(is_minimal(&minimal));
            assert_eq!(minimal.is_isomorphic_to(&dfa.minimize()), Ok(true));

            for (left, right) in pairs_of_states(&dfa) {
                let is_merged = renaming.get(left) == renaming.get(right);
                assert_eq!(is_merged, classes[left] == classes[right]);
            }
        }
    }

    assert!((SEEDS / 10..SEEDS * 9 / 10).contains(&num_minimal));
}

#[test]
fn not_deterministic() {
    let two_targets = nfa(&[(0, 0, 0), (0, 0, 1)], &[0], &[1]);
    let two_initial = nfa(&[(0, 0, 1)], &[0, 1], &[1]);
    let no_initial = nfa(&[(0, 0, 1)], &[], &[1]);
    let two_initial_without_transitions = nfa(&[], &[0, 1], &[0, 1]);

    for nfa in [
        two_targets,
        two_initial,
        no_initial,
        two_initial_without_transitions,
    ] {
        assert_eq!(nfa.minimize_dfa().unwrap_err(), NotDeterministic);
        assert!(!nfa.is_minimal());
    }
}

#[test]
fn no_transitions() {
    for nfa in [Nfa::new(), nfa(&[], &[], &[2]), nfa(&[], &[1], &[0, 1])] {
        let (same, renaming) = nfa.minimize_dfa().unwrap();
        assert!(same.is_identical(&nfa));
        assert!(renaming.is_identity());
        assert_eq!(renaming.num_old_states(), nfa.num_states());
    }
}

#[test]
fn states_without_a_post() {
    // No transition leaves the state 3 or leads to it.
    let mut dfa = nfa(&[(0, 0, 1), (0, 1, 2)], &[0], &[1, 2]);
    assert!(!dfa.is_minimal());
    dfa.finals.insert(3);
    assert!(!dfa.is_minimal());

    let (reduced, _) = dfa.minimize_dfa().unwrap();
    assert_eq!(reduced.num_states(), 2);
    assert!(is_same(&reduced, &dfa));
}
