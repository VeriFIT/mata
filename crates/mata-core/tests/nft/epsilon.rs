//! Rounds in which a transducer reads nothing, and their removal.

use std::collections::BTreeSet;

use mata_core::{IntervalNft, Level, Levels, Nfa, Nft, State, Symbol, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use super::{A, LETTERS, transducer};
use crate::{naive, random};

const SEEDS: u64 = 300;

/// Adds rounds that read nothing, some of which end in several states.
fn add_epsilon_rounds(rng: &mut Xoshiro256PlusPlus, nft: Nft) -> Nft {
    let num_levels = nft.levels().num_levels();
    let (mut automaton, levels) = nft.into_parts();
    let mut levels = levels.to_vec();

    let ends: Vec<State> = automaton
        .states()
        .filter(|state| levels[*state] == Level::ZERO)
        .collect();

    for _ in 0..rng.random_range(0..5) {
        let Some(&(mut last)) = ends.choose(rng) else {
            break;
        };

        for level in (1..).take(num_levels - 1) {
            let next = automaton.add_state();
            levels.push(Level::new(level));
            automaton.delta.insert(last, Symbol::EPSILON, next);
            last = next;
        }

        for &end in ends.sample(rng, 2) {
            automaton.delta.insert(last, Symbol::EPSILON, end);
        }
    }

    Nft::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

/// What the accepting runs read in at most two rounds that read something.
fn words_without_empty_rounds(nft: &Nft) -> BTreeSet<Word> {
    let num_levels = nft.levels().num_levels();
    let (automaton, levels) = nft.clone().into_parts();

    // The words that lead from one state to another one in a round.
    let rounds: Vec<(State, State, Word)> = automaton
        .states()
        .flat_map(|source| automaton.states().map(move |target| [source, target]))
        .filter(|ends| ends.iter().all(|&end| levels.level(end) == Level::ZERO))
        .flat_map(|[source, target]| {
            let part = Nfa {
                delta: automaton.delta.clone(),
                initial: [source].into(),
                finals: [target].into(),
            };

            // The states at the end may be left out.
            let levels = levels.iter().copied().take(part.num_states());
            let part = Nft::new(part, Levels::new(num_levels, levels)).unwrap();

            naive::level_words(&part, &LETTERS, 1)
                .into_iter()
                .filter(|word| !word.is_empty())
                .map(move |word| (source, target, word))
        })
        .collect();

    let mut open: Vec<(State, Word)> = automaton
        .initial
        .iter()
        .map(|&state| (state, Word::new()))
        .collect();

    let mut visited: BTreeSet<(State, Word)> = open.iter().cloned().collect();

    while let Some((state, word)) = open.pop() {
        for (_, target, round) in rounds.iter().filter(|(source, ..)| *source == state) {
            let longer = if round.iter().all(|symbol| symbol.is_epsilon()) {
                word.clone()
            } else {
                [word.as_slice(), round].concat()
            };

            if longer.len() <= 2 * num_levels && visited.insert((*target, longer.clone())) {
                open.push((*target, longer));
            }
        }
    }

    visited
        .into_iter()
        .filter(|(state, _)| automaton.finals.contains(*state))
        .map(|(_, word)| word)
        .collect()
}

#[test]
fn epsilon_removal_from_random_transducers() {
    for num_levels in 1..4 {
        for (seed, nft) in (0..).zip(random::nfts(SEEDS, num_levels)) {
            let nft = add_epsilon_rounds(&mut Xoshiro256PlusPlus::seed_from_u64(seed), nft);
            let mut result = nft.clone();
            result.remove_epsilon(Symbol::EPSILON);

            assert_eq!(
                words_without_empty_rounds(&result),
                words_without_empty_rounds(&nft)
            );
            assert_eq!(result.levels(), nft.levels());
            assert_eq!(result.check_levels(), Ok(()));
        }
    }
}

/// Whether removing epsilon from these transitions leaves none under it. The states 0 and 3 are on level 0, 1 and 4 on
/// level 1, 2 and 5 on level 2.
fn leaves_no_epsilon(transitions: &[(u16, Symbol, u16)]) -> bool {
    let mut nft = transducer(3, &[0, 1, 2, 0, 1, 2], transitions, 3);
    nft.remove_epsilon(Symbol::EPSILON);

    !nft.automaton().delta.used_keys().contains(&Symbol::EPSILON)
}

#[test]
fn epsilon_rounds() {
    let [a, epsilon] = [A, Symbol::EPSILON];
    let round = [(0, epsilon, 1), (1, epsilon, 2), (2, epsilon, 3)];
    let with = |more: &[(u16, Symbol, u16)]| leaves_no_epsilon(&[&round, more].concat());

    assert!(leaves_no_epsilon(&round));
    assert!(with(&[(2, epsilon, 0)]));
    assert!(with(&[(0, a, 4), (4, a, 5), (5, a, 3)]));
    assert!(with(&[(3, epsilon, 4), (4, epsilon, 5), (5, epsilon, 0)]));
    assert!(with(&[(0, epsilon, 4), (4, epsilon, 5), (5, epsilon, 0)]));

    assert!(!with(&[(1, a, 5)]));
    assert!(!with(&[(2, a, 3)]));
    assert!(!with(&[(3, a, 1)]));
    assert!(!with(&[(4, a, 2)]));
    assert!(!with(&[(0, epsilon, 4)]));
    assert!(!with(&[(1, epsilon, 5)]));
    assert!(!leaves_no_epsilon(&round[..2]));
    assert!(!leaves_no_epsilon(&[
        (0, epsilon, 2),
        (2, epsilon, 3),
        (3, epsilon, 4)
    ]));
}

/// Two rounds under epsilon and two other transitions under it leave one state.
#[test]
fn epsilon_beside_other_transitions() {
    let [a, epsilon] = [A, Symbol::EPSILON];
    let transitions = [
        (0, epsilon, 1),
        (1, epsilon, 2),
        (0, epsilon, 3),
        (3, epsilon, 4),
        (0, epsilon, 5),
        (5, a, 2),
        (0, epsilon, 6),
        (4, a, 4),
    ];

    let nft = transducer(2, &[0, 1, 0, 1, 0, 1, 0], &transitions, 2);
    let [start, inner, other, other_end, before_a, jump_end] = [0, 1, 3, 4, 5, 6].map(State::from);
    let mut result = nft.clone();
    result.remove_epsilon(epsilon);
    let delta = &result.automaton().delta;
    assert_eq!(delta[start].targets(epsilon), [before_a, jump_end]);
    assert_eq!(delta[start].targets(a), [other_end]);
    assert!(delta[inner].is_empty());
    assert!(delta[other].is_empty());
    assert!(result.automaton().finals.contains(start));

    let mut intervals = IntervalNft::from(&nft);
    intervals.remove_epsilon(epsilon);
    assert!(intervals.to_nft().is_identical(&result));
}

/// Whether some state reaches itself under epsilon.
fn returns_to_a_state(nft: &Nft) -> bool {
    nft.automaton().states().any(|start| {
        let mut reached = BTreeSet::new();
        let mut open = vec![start];

        while let Some(state) = open.pop() {
            for &target in nft.automaton().delta[state].targets(Symbol::EPSILON) {
                if reached.insert(target) {
                    open.push(target);
                }
            }
        }

        reached.contains(&start)
    })
}

#[test]
fn epsilon_cycles() {
    for num_levels in 1..4 {
        for (seed, nft) in (0..).zip(random::nfts(SEEDS, num_levels)) {
            let nft = add_epsilon_rounds(&mut Xoshiro256PlusPlus::seed_from_u64(seed), nft);
            assert_eq!(nft.has_epsilon_cycle(), returns_to_a_state(&nft));
        }
    }
}
