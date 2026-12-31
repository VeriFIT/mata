//! Deterministic, minimal and reduced transducers, the last ones against naive relations on their states.

use std::collections::BTreeSet;

use mata_core::delta::Post;
use mata_core::nfa::Direction;
use mata_core::nft::{DontCare, Rounds};
use mata_core::simulation::Relation;
use mata_core::{IntervalNft, Levels, Nfa, Nft, Renaming, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::inclusion::{SEEDS, flat, transducers};
use super::{A, B, assert_same_words};
use crate::naive::{self, OVER_SYMBOLS, merged_states};
use crate::{nth_state, random};

#[test]
fn deterministic() {
    let mut num_deterministic = 0;

    for nft in transducers(SEEDS) {
        let is_unique = |post: &Post| {
            [A, B, Symbol::EPSILON].iter().all(|&symbol| {
                let own = post.targets(symbol);

                let any = if symbol.is_epsilon() {
                    &[]
                } else {
                    post.targets(Symbol::DONT_CARE)
                };

                own.iter().chain(any).collect::<BTreeSet<_>>().len() <= 1
            })
        };

        let expected = nft.automaton().initial.len() == 1
            && nft.automaton().delta.posts().iter().all(is_unique);

        assert_eq!(nft.is_deterministic(), expected);
        num_deterministic += usize::from(expected);
    }

    assert!(num_deterministic > 50);
}

#[test]
fn random_determinizations() {
    let mut num_split = 0;

    for nft in transducers(SEEDS) {
        let (deterministic, subsets) = nft.determinize_with_subsets();
        assert!(deterministic.is_identical(&nft.determinize()));
        assert!(deterministic.automaton().delta.has_unique_targets());
        assert_eq!(deterministic.check_levels(), Ok(()));
        assert_eq!(deterministic.levels().len(), deterministic.num_states());
        assert_eq!(subsets.len(), deterministic.num_states());

        let initial = &nft.automaton().initial;
        assert_eq!(
            deterministic.automaton().initial.len(),
            initial.len().min(1)
        );

        let [mut original, mut result] =
            [&nft, &deterministic].map(|nft| flat(nft, DontCare::Keep));

        assert!(original.is_equivalent_to_with(&result, OVER_SYMBOLS));

        // Every state of the result accepts the same words as its set of states.
        for (state, subset) in deterministic.automaton().states().zip(subsets.iter()) {
            let level = deterministic.levels().level(state);
            assert!(
                subset
                    .iter()
                    .all(|&other| nft.levels().level(other) == level)
            );

            if subset.is_empty() {
                num_split += 1;
            } else {
                result.initial = [state].into();
                original.initial = subset.iter().copied().collect();
                assert!(original.is_equivalent_to_with(&result, OVER_SYMBOLS));
            }
        }
    }

    assert!(num_split > 100, "{num_split}");
}

#[test]
fn keys_without_targets() {
    let rng = &mut Xoshiro256PlusPlus::seed_from_u64(0);

    for mut nft in transducers(SEEDS) {
        random::take_targets(rng, &mut nft.automaton_mut().delta);
        let mut expected = nft.clone();
        expected.automaton_mut().delta.drop_empty_entries();
        let letters = DontCare::Replace(&[A, B]);

        for (result, expected) in [
            (nft.determinize(), expected.determinize()),
            (nft.minimize(), expected.minimize()),
            (nft.reduce_by_simulation().0, expected.clone()),
            (nft.reduce_by_bisimulation().0, expected.clone()),
            (nft.complement([A, B]), expected.complement([A, B])),
            (nft.reverted(), expected.reverted()),
            (
                nft.intersection(&nft).unwrap().automaton,
                expected.intersection(&expected).unwrap().automaton,
            ),
        ] {
            let [result, expected] = [&result, &expected].map(|nft| flat(nft, letters));
            assert!(result.is_equivalent_to_with(&expected, OVER_SYMBOLS));
        }

        let [(_, subsets), (_, expected_subsets)] =
            [&nft, &expected].map(Nft::determinize_with_subsets);
        assert_eq!(
            subsets.iter().collect::<BTreeSet<_>>(),
            expected_subsets.iter().collect::<BTreeSet<_>>()
        );

        assert_eq!(nft.is_equivalent_to(&expected), Ok(true));
        assert_eq!(nft.is_universal([A]), expected.is_universal([A]));
        assert!(nft.words().max_len(4).eq(expected.words().max_len(4)));
    }
}

#[test]
fn random_minimizations() {
    for nft in transducers(SEEDS) {
        let minimal = nft.minimize();
        assert!(!minimal.has_jumps());
        assert!(minimal.automaton().is_minimal());

        let mut unwound = nft;
        unwound.unwind_jumps(DontCare::Keep);

        assert!(
            minimal
                .automaton()
                .is_equivalent_to_with(unwound.automaton(), OVER_SYMBOLS)
        );
    }
}

const BOTH: [Direction; 2] = [Direction::Forward, Direction::Backward];

/// Random transducers, where some states have the transitions of others or no state has several targets for a symbol.
fn transducers_with_copies() -> impl Iterator<Item = Nft> {
    (1..4).flat_map(|num_levels| {
        (0..SEEDS).map(move |seed| {
            let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
            let nft = random::nft(rng, num_levels);

            if seed % 3 == 0 {
                with_unique_targets(nft)
            } else {
                with_copies(rng, nft)
            }
        })
    })
}

fn with_unique_targets(nft: Nft) -> Nft {
    let (mut automaton, levels) = nft.into_parts();
    let mut last = None;

    let transitions: Vec<_> = automaton
        .delta
        .transitions()
        .filter(|t| last.replace((t.source, t.symbol)) != Some((t.source, t.symbol)))
        .collect();

    let num_states = automaton.num_states();
    automaton.delta = Nfa::with_states(num_states).delta;

    for t in transitions {
        automaton.delta.insert(t.source, t.symbol, t.target);
    }

    Nft::new(automaton, levels).unwrap()
}

fn with_copies(rng: &mut Xoshiro256PlusPlus, nft: Nft) -> Nft {
    let num_levels = nft.levels().num_levels();
    let (mut automaton, levels) = nft.into_parts();
    let mut levels = levels.to_vec();

    if automaton.num_states() == 0 {
        return Nft::new(automaton, Levels::new(num_levels, levels)).unwrap();
    }

    for _ in 0..rng.random_range(0..4) {
        let state = nth_state(rng.random_range(0..automaton.num_states()));
        let transitions: Vec<_> = automaton.delta.transitions().collect();
        let copy = automaton.add_state();
        levels.push(levels[state]);

        for t in transitions {
            if t.source == state {
                automaton.delta.insert(copy, t.symbol, t.target);
            }

            if t.target == state && rng.random_bool(0.5) {
                automaton.delta.insert(t.source, t.symbol, copy);
            }
        }

        for states in [&mut automaton.initial, &mut automaton.finals] {
            if states.contains(state) {
                states.insert(copy);
            }
        }
    }

    Nft::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

fn simulation(nft: &Nft) -> Vec<Vec<bool>> {
    let finals = &nft.automaton().finals;

    naive::greatest_relation(nft.automaton(), false, |p, q| {
        nft.levels().level(p) == nft.levels().level(q)
            && (!finals.contains(p) || finals.contains(q))
    })
}

fn bisimulation(nft: &Nft, direction: Direction) -> Vec<Vec<bool>> {
    let automaton = match direction {
        Direction::Forward => nft.automaton().clone(),
        Direction::Backward => nft.automaton().reverted(),
    };

    naive::greatest_relation(&automaton, true, |p, q| {
        nft.levels().level(p) == nft.levels().level(q)
            && automaton.finals.contains(p) == automaton.finals.contains(q)
    })
}

/// Checks that `renaming` merges the states that are related both ways.
fn assert_merges(renaming: &Renaming, related: &[Vec<bool>]) {
    let new_states = renaming.new_states().collect::<Vec<_>>();
    assert_eq!(new_states.len(), related.len());

    for p in 0..related.len() {
        for q in 0..related.len() {
            let are_equivalent = related[p][q] && related[q][p];
            assert_eq!(new_states[p] == new_states[q], are_equivalent);
        }
    }
}

#[test]
fn reduction_by_simulation() {
    for nft in transducers_with_copies() {
        let expected = simulation(&nft);
        let relation = nft.simulation();
        assert_eq!(relation.num_elements(), nft.num_states());

        for (p, row) in expected.iter().enumerate() {
            assert!((0..row.len()).all(|q| relation.get(p, q) == row[q]));
        }

        let (reduced, renaming) = nft.reduce_by_simulation();
        assert_eq!(reduced.check_levels(), Ok(()));
        assert_eq!(reduced.levels().num_levels(), nft.levels().num_levels());
        assert_merges(&renaming, &expected);
        assert_same_words(&reduced, &nft);

        // No other target makes a transition superfluous.
        let related = simulation(&reduced);

        for post in reduced.automaton().delta.posts() {
            for entry in post {
                let targets = entry.targets();
                assert!(
                    targets
                        .iter()
                        .all(|p| { targets.iter().all(|q| p == q || !related[*p][*q]) })
                );
            }
        }
    }
}

#[test]
fn reduction_by_simulation_over_intervals() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);

        let nft: IntervalNft = random::transducer(&mut rng, num_levels, random::interval);

        let (reduced, renaming) = nft.reduce_by_simulation();
        let over_symbols = nft.to_nft();
        assert_eq!(reduced.check_levels(), Ok(()));
        assert_merges(&renaming, &simulation(&over_symbols));
        assert_same_words(&reduced.to_nft(), &over_symbols);
    }
}

#[test]
fn reduction_by_bisimulation_over_intervals() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nft: IntervalNft = random::transducer(&mut rng, 2, random::interval);
        let over_symbols = nft.to_nft();

        for rounds in [
            Rounds::Once(Direction::Forward),
            Rounds::Once(Direction::Backward),
            Rounds::UntilStable,
        ] {
            let (reduced, renaming) = nft.reduce_by_bisimulation_with(rounds);
            let (expected, expected_renaming) = over_symbols.reduce_by_bisimulation_with(rounds);
            let [names, expected_names] = [&renaming, &expected_renaming].map(merged_states);
            let automaton =
                naive::renumbered(reduced.to_nft().automaton(), &names, &expected_names);
            assert!(automaton.is_identical(expected.automaton()));

            for (old, new) in &renaming {
                assert_eq!(reduced.levels().level(new), nft.levels().level(old));
            }
        }
    }
}

#[test]
fn reduction_by_bisimulation() {
    for nft in transducers_with_copies() {
        for rounds in [
            Rounds::Once(Direction::Forward),
            Rounds::Once(Direction::Backward),
            Rounds::Both,
            Rounds::UntilStable,
        ] {
            let (reduced, renaming) = nft.reduce_by_bisimulation_with(rounds);
            let new = |state: State| renaming.get(state).unwrap();

            if let Rounds::Once(direction) = rounds {
                assert_merges(&renaming, &bisimulation(&nft, direction));
            }

            let transitions =
                |nft: &Nft, new: &dyn Fn(State) -> State| -> BTreeSet<(State, Symbol, State)> {
                    nft.automaton()
                        .delta
                        .transitions()
                        .map(|t| (new(t.source), t.symbol, new(t.target)))
                        .collect()
                };

            assert_eq!(
                transitions(&reduced, &|state| state),
                transitions(&nft, &new)
            );

            for state in nft.automaton().states() {
                assert_eq!(
                    reduced.levels().level(new(state)),
                    nft.levels().level(state)
                );
            }

            assert_eq!(reduced.num_states(), renaming.num_new_states());
            assert_eq!(reduced.check_levels(), Ok(()));
            assert_same_words(&reduced, &nft);
        }
    }
}

#[test]
fn bisimilar_states_after_a_reduction() {
    for nft in transducers_with_copies() {
        let (reduced, _) = nft.reduce_by_bisimulation();

        for direction in BOTH {
            let related = bisimulation(&reduced, direction);
            let num_related: usize = related.iter().flatten().map(|&is| usize::from(is)).sum();
            assert_eq!(num_related, reduced.num_states());
        }
    }
}

/// Forward, `p` and `q` are bisimilar only after `first` and `second`, which are bisimilar backward, are merged.
#[test]
fn bisimilar_after_merging() {
    let [start, p, p_copy, q, first, second, end] = [0, 1, 2, 3, 4, 5, 6].map(nth_state);
    let [a, b] = [0, 1].map(Symbol::new);

    let mut automaton = Nfa::new();
    automaton.initial.insert(start);
    automaton.finals.insert(end);

    for (source, symbol, target) in [
        (start, a, p),
        (start, a, p_copy),
        (start, b, q),
        (p, a, first),
        (p_copy, a, second),
        (q, a, first),
        (q, a, second),
        (first, a, end),
        (second, b, end),
    ] {
        automaton.delta.insert(source, symbol, target);
    }

    let (reduced, renaming) = Nft::from(automaton).reduce_by_bisimulation();
    assert_eq!(reduced.num_states(), 4);
    assert_eq!(renaming.get(p), renaming.get(q));
}

#[test]
fn both_directions() {
    for nft in transducers_with_copies() {
        let (_, both) = nft.reduce_by_bisimulation_with(Rounds::Both);

        let (backward, first) = nft.reduce_by_bisimulation_with(Rounds::Once(Direction::Backward));
        let (_, second) = backward.reduce_by_bisimulation_with(Rounds::Once(Direction::Forward));
        let in_turns = first.then(&second).unwrap();

        let [both, in_turns] =
            [both, in_turns].map(|renaming| BTreeSet::from_iter(merged_states(&renaming)));

        assert_eq!(both, in_turns);
    }
}
