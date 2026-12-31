//! States that others cover against the definition.

use std::collections::{BTreeMap, BTreeSet};

use mata_core::nfa::{Determinization, Direction, ResidualConstruction, ResidualOptions};
use mata_core::{Nfa, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

use crate::random::nfas_with_copies;
use crate::{naive, nth_state};

const SEEDS: u64 = 500;

const MAX_STATES: usize = 9;

const MAX_DEGREE: usize = 9;

fn used_keys(nfa: &Nfa) -> Vec<Symbol> {
    nfa.delta
        .transitions()
        .map(|transition| transition.symbol)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The uncovered macrostates properly inside of each covered one. A macrostate is covered if it is the union of the
/// macrostates properly inside of it.
fn covering(macrostates: &[Vec<State>]) -> BTreeMap<usize, BTreeSet<usize>> {
    let sets: Vec<BTreeSet<State>> = macrostates
        .iter()
        .map(|macrostate| macrostate.iter().copied().collect())
        .collect();

    let inside = |set: usize| {
        let sets = &sets;
        (0..sets.len()).filter(move |&other| other != set && sets[other].is_subset(&sets[set]))
    };
    let is_covered = |&set: &usize| {
        let union: BTreeSet<State> = inside(set)
            .flat_map(|other| sets[other].iter().copied())
            .collect();

        !union.is_empty() && union == sets[set]
    };

    (0..sets.len())
        .filter(is_covered)
        .map(|set| {
            (
                set,
                inside(set).filter(|other| !is_covered(other)).collect(),
            )
        })
        .collect()
}

fn indices(states: &[State]) -> BTreeSet<usize> {
    states.iter().map(|state| state.index()).collect()
}

/// Takes all covered states out of the subset construction of `nfa` one transition at a time and compares the result.
fn check_removal(nfa: &Nfa, residual: &Nfa) -> usize {
    let (dfa, subsets) = nfa.determinize_with_subsets(Determinization::default());
    let macrostates: Vec<Vec<State>> = subsets.iter().map(<[State]>::to_vec).collect();
    let covering = covering(&macrostates);
    let instead = |states: &[State]| -> BTreeSet<usize> {
        indices(states)
            .into_iter()
            .flat_map(|state| {
                covering
                    .get(&state)
                    .cloned()
                    .unwrap_or_else(|| BTreeSet::from([state]))
            })
            .collect()
    };

    assert_eq!(residual.num_states(), dfa.num_states());
    assert_eq!(indices(&residual.initial), instead(&dfa.initial));

    for state in dfa.states() {
        if covering.contains_key(&state.index()) {
            assert!(!residual.finals.contains(state));
            assert!(residual.delta[state].is_empty());

            continue;
        }

        assert_eq!(residual.finals.contains(state), dfa.finals.contains(state));
        assert_eq!(residual.delta[state].len(), dfa.delta[state].len());

        for entry in &dfa.delta[state] {
            let targets = residual.delta[state].targets(entry.key());
            assert!(targets.is_sorted());
            assert_eq!(indices(targets), instead(entry.targets()));
        }
    }

    let num_transitions = residual.delta.transitions().count();
    assert_eq!(residual.delta.num_transitions(), num_transitions);
    assert_eq!(residual.delta.used_keys(), used_keys(residual));

    covering.len()
}

#[test]
fn random_automata() {
    let mut num_covered = 0;

    for nfa in nfas_with_copies(SEEDS, MAX_STATES, MAX_DEGREE) {
        let mut after = nfa.residual_subset_construction(ResidualConstruction::After);
        num_covered += check_removal(&nfa, &after);
        assert!(naive::is_same(&nfa, &after));

        let mut during = nfa.residual_subset_construction(ResidualConstruction::During);
        assert!(during.num_states() <= after.num_states());
        assert!(naive::is_same(&nfa, &during));

        after.trim();
        during.trim();
        assert_eq!(during.num_states(), after.num_states());
    }

    assert!(num_covered > 100);
}

/// Different sets, many of which are unions of others, in a random order.
fn macrostates(rng: &mut Xoshiro256PlusPlus) -> Vec<Vec<State>> {
    let mut sets: BTreeSet<Vec<State>> = BTreeSet::new();

    for _ in 0..rng.random_range(2..12) {
        let first = rng.random_range(0..200);
        let len = *[1, 5, 40, 90, 300].get(rng.random_range(0..5)).unwrap();
        let step = *[1, 1, 2, 70].get(rng.random_range(0..4)).unwrap();
        sets.insert(
            (0..len)
                .map(|index| nth_state(first + index * step))
                .collect(),
        );
    }

    for _ in 0..rng.random_range(0..12) {
        let sources: Vec<&Vec<State>> = sets.iter().collect();
        let union: BTreeSet<State> = (0..rng.random_range(2..4))
            .flat_map(|_| sources[rng.random_range(0..sources.len())])
            .copied()
            .collect();

        sets.insert(union.into_iter().collect());
    }

    let mut sets: Vec<Vec<State>> = sets.into_iter().collect();
    sets.shuffle(rng);

    sets
}

/// The automaton that goes from its initial state to the macrostate with number `i` under symbol `i`. Every state of a
/// macrostate has a language of its own.
fn fan(macrostates: &[Vec<State>]) -> Nfa {
    let num_states = macrostates.iter().flatten().max().unwrap().index() + 1;
    let [initial, last] = [num_states, num_states + 1].map(nth_state);
    let symbol = |index: usize| Symbol::new(u32::try_from(index).unwrap());
    let mut nfa = Nfa::with_states(num_states + 2);
    nfa.initial.insert(initial);
    nfa.finals.insert(last);

    for (index, macrostate) in macrostates.iter().enumerate() {
        for &state in macrostate {
            nfa.delta.insert(initial, symbol(index), state);
            nfa.delta
                .insert(state, symbol(macrostates.len() + state.index()), last);
        }
    }

    nfa
}

/// Each of the large macrostates is the union of the next smaller one and one with a single state.
// WebAssembly has no threads here.
#[cfg(not(target_os = "emscripten"))]
#[test]
fn nested_macrostates() {
    const NUM_STATES: usize = 500;

    let single = (1..NUM_STATES).map(|state| state..state + 1);
    let nested = (1..=NUM_STATES).map(|len| 0..len);
    let macrostates = single
        .chain(nested)
        .map(|states| states.map(nth_state).collect())
        .collect::<Vec<Vec<_>>>();

    let nfa = fan(&macrostates);

    // The stack is too small for one call inside of another for each macrostate.
    let thread = std::thread::Builder::new().stack_size(64 << 10);
    let search = move || {
        let mut residual = nfa.residual_subset_construction(ResidualConstruction::After);
        residual.trim();

        residual.num_states()
    };

    // The initial and the final state are left beside those with a single state.
    assert_eq!(
        thread.spawn(search).unwrap().join().unwrap(),
        NUM_STATES + 2
    );
}

#[test]
fn large_macrostates() {
    let mut num_covered = 0;

    for seed in 0..60 {
        let macrostates = macrostates(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let nfa = fan(&macrostates);
        let after = nfa.residual_subset_construction(ResidualConstruction::After);
        num_covered += check_removal(&nfa, &after);

        let covering = covering(&macrostates);
        let residual = nfa.residual_subset_construction(ResidualConstruction::During);
        let initial = &residual.delta[residual.initial[0]];
        assert_eq!(initial.len(), macrostates.len());

        // The macrostate of each state that is still there.
        let mut macrostate_of = BTreeMap::new();

        for (index, entry) in initial.iter().enumerate() {
            if !covering.contains_key(&index) {
                assert_eq!(entry.targets().len(), 1);
                macrostate_of.insert(entry.targets()[0], index);
            }
        }

        assert_eq!(macrostate_of.len(), macrostates.len() - covering.len());

        for (index, entry) in initial.iter().enumerate() {
            let Some(covering) = covering.get(&index) else {
                continue;
            };

            let targets: BTreeSet<usize> = entry
                .targets()
                .iter()
                .map(|state| macrostate_of[state])
                .collect();

            let union: BTreeSet<State> = targets
                .iter()
                .flat_map(|&target| macrostates[target].iter().copied())
                .collect();

            assert!(targets.is_subset(covering));
            assert!(union.iter().eq(&macrostates[index]));
        }
    }

    assert!(num_covered > 100);
}

/// How many residuals of the language are not the union of others. The states of the minimal DFA accept the residuals.
fn num_prime_residuals(nfa: &Nfa) -> usize {
    let dfa = nfa.minimize();
    let from = |states: &[State]| Nfa {
        initial: states.iter().copied().collect(),
        ..dfa.clone()
    };

    dfa.states()
        .filter(|&state| {
            let included: Vec<State> = dfa
                .states()
                .filter(|&other| other != state)
                .filter(|&other| naive::is_same(&from(&[state, other]), &from(&[state])))
                .collect();

            !naive::is_same(&from(&included), &from(&[state]))
        })
        .count()
}

#[test]
fn residual_automata() {
    let mut num_smaller = 0;

    for nfa in nfas_with_copies(200, 7, 4) {
        let reverted = nfa.reverted();
        let num_forward = num_prime_residuals(&nfa);
        let num_backward = num_prime_residuals(&reverted);
        num_smaller += usize::from(num_forward < nfa.minimize().num_states());

        for construction in [ResidualConstruction::After, ResidualConstruction::During] {
            for (direction, num_residuals) in [
                (Direction::Forward, num_forward),
                (Direction::Backward, num_backward),
            ] {
                let residual = nfa.residual_automaton_with(ResidualOptions {
                    direction,
                    construction,
                    ..ResidualOptions::default()
                });

                assert_eq!(residual.num_states(), num_residuals);
                assert!(naive::is_same(&residual, &nfa));
            }
        }
    }

    assert!(num_smaller > 20);
}

#[test]
fn without_initial_states() {
    let mut nfa = Nfa::with_states(2);
    nfa.finals.insert(1);

    for construction in [ResidualConstruction::After, ResidualConstruction::During] {
        let residual = nfa.residual_subset_construction(construction);
        assert_eq!(residual.num_states(), 1);
        assert_eq!(*residual.initial, [State::from(0)]);
        assert!(residual.finals.is_empty());
        assert!(residual.delta.is_empty());

        let residual = nfa.residual_automaton_with(ResidualOptions {
            construction,
            ..ResidualOptions::default()
        });

        assert_eq!(residual.num_states(), 0);
    }
}
