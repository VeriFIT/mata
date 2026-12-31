//! Merged states against their definitions.

use std::collections::{BTreeMap, BTreeSet};

use mata_core::nfa::Direction;
use mata_core::simulation::Relation;
use mata_core::{Nfa, Renaming, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::naive::{self, is_same};
use crate::nth_state;
use crate::random::{self, layered_nfas, nfas_with_copies};

const SEEDS: u64 = 1000;

fn check_classes(nfa: &Nfa, classes: &Renaming) {
    let related = naive::greatest_relation(nfa, true, |p, q| {
        nfa.finals.contains(p) == nfa.finals.contains(q)
    });

    let class_of = classes.new_states().collect::<Vec<_>>();
    assert_eq!(class_of.len(), nfa.num_states());

    for p in 0..nfa.num_states() {
        for q in 0..nfa.num_states() {
            assert_eq!(class_of[p] == class_of[q], related[p][q]);
        }
    }

    let different = class_of.iter().collect::<BTreeSet<_>>();
    assert_eq!(different.len(), classes.num_new_states());
}

fn check_quotient(nfa: &Nfa, classes: &Renaming) {
    let quotient = nfa.merged(classes);
    let class_of = |state: State| classes.get(state).unwrap();
    assert_eq!(quotient.num_states(), classes.num_new_states());

    let expected = nfa
        .delta
        .transitions()
        .map(|t| (class_of(t.source), t.symbol, class_of(t.target)))
        .collect::<BTreeSet<_>>();

    let transitions = quotient
        .delta
        .transitions()
        .map(|t| (t.source, t.symbol, t.target));

    assert!(transitions.eq(expected.iter().copied()));
    assert_eq!(quotient.delta.num_transitions(), expected.len());

    let merged = |states: &[State]| {
        states
            .iter()
            .map(|&state| class_of(state))
            .collect::<BTreeSet<_>>()
    };
    assert!(
        quotient
            .initial
            .to_sorted()
            .iter()
            .eq(&merged(&nfa.initial))
    );
    assert!(quotient.finals.to_sorted().iter().eq(&merged(&nfa.finals)));
    assert!(is_same(&quotient, nfa));
}

fn automata() -> impl Iterator<Item = Nfa> {
    (0..SEEDS).map(|seed| {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);

        if seed % 3 == 0 {
            random::dfa(rng, false)
        } else {
            random::nfa(rng)
        }
    })
}

#[test]
fn bisimulation() {
    for nfa in automata() {
        let classes = nfa.bisimulation();
        check_classes(&nfa, &classes);
        check_quotient(&nfa, &classes);
    }
}

#[test]
fn bisimulation_without_states() {
    let nfa = Nfa::new();
    let classes = nfa.bisimulation();
    assert_eq!(classes.num_new_states(), 0);
    assert_eq!(nfa.merged(&classes).num_states(), 0);
}

const MAX_STATES: usize = 14;

const MAX_DEGREE: usize = 4;

/// A relation as a row per state, with nothing but what every relation has to have.
struct Rows(Vec<Vec<bool>>);

impl Relation for Rows {
    fn num_elements(&self) -> usize {
        self.0.len()
    }

    fn get(&self, row: usize, column: usize) -> bool {
        self.0[row][column]
    }
}

/// The forward simulation.
fn simulation(nfa: &Nfa) -> Rows {
    Rows(naive::greatest_relation(nfa, false, |p, q| {
        !nfa.finals.contains(p) || nfa.finals.contains(q)
    }))
}

/// Numbers the states with equal labels by the smallest of them. States without a label have no number.
fn numbers<L: Ord>(labels: impl IntoIterator<Item = Option<L>>) -> Vec<Option<usize>> {
    let mut number_of = BTreeMap::new();

    labels
        .into_iter()
        .map(|label| {
            let next = number_of.len();
            label.map(|label| *number_of.entry(label).or_insert(next))
        })
        .collect()
}

/// The class of each state.
fn class_of(renaming: &Renaming) -> Vec<Option<usize>> {
    renaming
        .new_states()
        .map(|class| class.map(State::index))
        .collect()
}

/// The states that are related in both directions, but only those in `is_kept`.
fn classes(simulates: &Rows, is_kept: impl Fn(usize) -> bool) -> Vec<Option<usize>> {
    let least_equivalent = |state| {
        (0..simulates.num_elements())
            .find(|&other| simulates.get(state, other) && simulates.get(other, state))
            .expect("a simulation is reflexive")
    };

    numbers(
        (0..simulates.num_elements()).map(|state| is_kept(state).then(|| least_equivalent(state))),
    )
}

/// The automaton of the numbered classes, without the transitions to a state that another target simulates.
fn quotient(nfa: &Nfa, class_of: &[Option<usize>], simulates: &impl Relation) -> Nfa {
    let num_classes = class_of
        .iter()
        .flatten()
        .max()
        .map_or(0, |&class| class + 1);

    let mut quotient = Nfa::with_states(num_classes);

    for (state, class) in nfa.states().zip(class_of) {
        let Some(class) = class.map(nth_state) else {
            continue;
        };

        if nfa.initial.contains(state) {
            quotient.initial.insert(class);
        }

        if nfa.finals.contains(state) {
            quotient.finals.insert(class);
        }

        let is_first = class_of
            .iter()
            .position(|&other| other == Some(class.index()));

        if is_first != Some(state.index()) {
            continue;
        }

        for entry in &nfa.delta[state] {
            for target in entry.targets() {
                let is_superfluous = entry.targets().iter().any(|other| {
                    simulates.get(target.index(), other.index())
                        && !simulates.get(other.index(), target.index())
                });

                if !is_superfluous {
                    let target = class_of[*target].expect("a target has a class, too");
                    quotient.delta.insert(class, entry.key(), nth_state(target));
                }
            }
        }
    }

    quotient
}

/// The quotient by the forward simulation of all states.
fn quotient_of_all_states(nfa: &Nfa) -> (Nfa, Renaming) {
    let simulation = nfa.simulation();
    let least_equivalent = simulation.symmetric_quotient_projection();
    let classes = Renaming::merging(nfa.num_states(), least_equivalent);

    (nfa.quotient_by_simulation(&simulation, &classes), classes)
}

#[test]
fn simulation_and_its_quotient() {
    let mut num_merged = 0;
    let sparse_nfas = nfas_with_copies(SEEDS, MAX_STATES, 2);
    let dense_nfas = nfas_with_copies(30, 40, 100);
    let nfas = nfas_with_copies(SEEDS, MAX_STATES, MAX_DEGREE);

    for nfa in nfas.chain(sparse_nfas).chain(dense_nfas) {
        let simulates = simulation(&nfa);
        let computed = nfa.simulation();
        let blocks = nfa.block_simulation();
        assert_eq!(computed.num_elements(), nfa.num_states());

        for p in 0..nfa.num_states() {
            for q in 0..nfa.num_states() {
                assert_eq!(computed.get(p, q), simulates.get(p, q));
                assert_eq!(blocks.get(p, q), simulates.get(p, q));
            }
        }

        let expected_classes = classes(&simulates, |_| true);
        let expected = quotient(&nfa, &expected_classes, &simulates);
        num_merged += nfa.num_states() - expected.num_states();
        assert!(naive::is_same(&nfa, &expected));

        for (reduced, renaming) in [
            quotient_of_all_states(&nfa),
            nfa.reduce_by_simulation(Direction::Forward),
        ] {
            let class_of = class_of(&renaming);
            assert!(reduced.is_identical(&quotient(&nfa, &class_of, &simulates)));
            assert_eq!(numbers(class_of), expected_classes);
            assert_eq!(renaming.num_new_states(), expected.num_states());
        }

        let (reduced, renaming) = nfa.reverted().reduce_by_simulation(Direction::Backward);
        let class_of = class_of(&renaming);
        let expected = quotient(&nfa, &class_of, &simulates);
        assert!(reduced.is_identical(&expected.reverted()));
        assert_eq!(numbers(class_of), expected_classes);
    }

    assert!(num_merged > 1000);
}

#[test]
fn quotient_of_a_part() {
    for nfa in nfas_with_copies(SEEDS, MAX_STATES, MAX_DEGREE) {
        let simulates = simulation(&nfa);
        let mut is_kept = vec![false; nfa.num_states()];
        let mut open = vec![nth_state(nfa.num_states() / 2)];

        while let Some(state) = open.pop() {
            if !is_kept[state] {
                is_kept[state] = true;
                open.extend(nfa.delta[state].successors());
            }
        }

        let expected_classes = classes(&simulates, |state| is_kept[state]);
        let labels = simulates
            .symmetric_quotient_projection()
            .into_iter()
            .zip(&is_kept)
            .map(|(label, &is_kept)| is_kept.then_some(label));

        let renaming = Renaming::merging(nfa.num_states(), labels);

        let class_of = class_of(&renaming);
        let expected = quotient(&nfa, &class_of, &simulates);
        let quotient = nfa.quotient_by_simulation(&simulates, &renaming);
        assert!(quotient.is_identical(&expected));
        assert_eq!(numbers(class_of), expected_classes);
    }
}

/// Two copies of each cycle, whose states have transitions under a symbol of their own to some state of the next copy.
fn copied_cycles(lengths: &[usize]) -> Nfa {
    let mut nfa = Nfa::with_states(2 * lengths.iter().sum::<usize>());
    let mut first = 0;

    for &length in lengths {
        for copy in 0..2 {
            for index in 0..length {
                let state = |index: usize| nth_state(first + 2 * (index % length) + copy);
                let symbol = Symbol::new(u32::from(index % 7 == 0));
                nfa.delta.insert(state(index), symbol, state(index + 1));
            }

            nfa.finals.insert(nth_state(first + copy));
        }

        nfa.initial.insert(nth_state(first));
        first += 2 * length;
    }

    // The next state of the cycle and the final one after it.
    nfa.delta.insert(2, 0_u32, 0);

    // The state 2 can do all that the state 3 can, and it is another target under the same symbol.
    nfa.delta.insert(0, 1_u32, 3);

    nfa
}

#[test]
fn large_and_almost_deterministic() {
    let nfa = copied_cycles(&[150, 151, 330]);
    let (reduced, renaming) = nfa.reduce_by_simulation(Direction::Forward);
    let expected = quotient(&nfa, &class_of(&renaming), &nfa.simulation());
    assert!(reduced.is_identical(&expected));

    let (_, expected_classes) = quotient_of_all_states(&nfa);
    assert_eq!(
        numbers(class_of(&renaming)),
        numbers(class_of(&expected_classes))
    );

    // All copies are merged but those in the first cycle, where only one can take the shortcut.
    assert_eq!(reduced.num_states(), 300 + 151 + 330);
}

#[test]
fn large_and_nondeterministic() {
    const NUM_STATES: usize = 400;

    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut nfa = Nfa::with_states(NUM_STATES);
    let transitions = random::transitions(&mut rng, NUM_STATES, 4, 8 * NUM_STATES);
    nfa.delta.extend(transitions);
    nfa.initial.insert(0);
    nfa.finals.extend(
        (0..NUM_STATES)
            .filter(|state| state % 3 == 0)
            .map(nth_state),
    );

    // All states but the last one simulate each other.
    let mut equivalent = nfa.clone();
    equivalent.finals = nfa.states().take(NUM_STATES - 1).collect();

    for state in nfa.states() {
        for symbol in 0..4 {
            equivalent
                .delta
                .insert(state, Symbol::new(symbol), State::from(0));
        }
    }

    let similar = nfas_with_copies(20, 2 * NUM_STATES, 14);

    for nfa in [nfa, equivalent].into_iter().chain(similar) {
        let (reduced, renaming) = nfa.reduce_by_simulation(Direction::Forward);
        let expected = quotient(&nfa, &class_of(&renaming), &nfa.simulation());
        assert!(reduced.is_identical(&expected));

        let (_, expected_classes) = quotient_of_all_states(&nfa);
        assert_eq!(
            numbers(class_of(&renaming)),
            numbers(class_of(&expected_classes))
        );
    }
}

#[test]
fn bisimilar_states() {
    let mut num_unchanged = 0;
    let nfas = nfas_with_copies(SEEDS, MAX_STATES, MAX_DEGREE).chain(layered_nfas(SEEDS));

    for nfa in nfas {
        let classes = nfa.bisimulation();
        let (reduced, renaming) = nfa.reduce_by_bisimulation();
        assert!(reduced.is_identical(&nfa.merged(&renaming)));
        assert_eq!(numbers(class_of(&renaming)), numbers(class_of(&classes)));
        num_unchanged += usize::from(classes.is_identity());
    }

    assert!((100..1900).contains(&num_unchanged));
}

#[test]
fn bisimilar_states_of_small_automata() {
    let [a, b, c] = [0, 1, 2].map(Symbol::new);

    // The first two states have the same successors only after others were merged.
    let layers = Nfa {
        delta: [
            (0, a, 2),
            (1, a, 3),
            (2, b, 4),
            (3, b, 4),
            (2, b, 5),
            (3, b, 5),
        ]
        .into(),
        initial: [0, 1].into(),
        finals: [4, 5].into(),
    };

    assert_eq!(layers.reduce_by_bisimulation().0.num_states(), 3);

    let loops = Nfa {
        delta: [(0, a, 0), (1, a, 1)].into(),
        initial: [0, 1].into(),
        finals: [0, 1].into(),
    };

    assert_eq!(loops.reduce_by_bisimulation().0.num_states(), 1);

    // The state 3 accepts more than the state 2, so only the simulation leaves out a transition.
    let similar = Nfa {
        delta: [(0, a, 2), (0, a, 3), (2, b, 4), (3, b, 4), (3, c, 4)].into(),
        initial: [0].into(),
        finals: [4].into(),
    };

    let (by_simulation, _) = similar.reduce_by_simulation(Direction::Forward);
    assert_eq!(by_simulation.delta.num_transitions(), 4);
    let (by_bisimulation, _) = similar.reduce_by_bisimulation();
    assert_eq!(by_bisimulation.delta.num_transitions(), 5);

    for nfa in [layers, loops, similar] {
        let (reduced, _) = nfa.reduce_by_bisimulation();
        assert!(naive::is_same(&reduced, &nfa));
    }
}

/// A hub with a transition to each of `num_targets` states, which have `num_kinds` different languages, each of them
/// included in the next one.
fn wide_nfa(num_targets: usize, num_kinds: usize) -> Nfa {
    let mut nfa = Nfa::with_states(num_targets + 2);
    let [hub, last] = [0, num_targets + 1].map(nth_state);
    nfa.initial.insert(hub);
    nfa.finals.insert(last);

    for index in 0..num_targets {
        let state = nth_state(index + 1);
        nfa.delta.insert(hub, 0_u32, state);

        for symbol in 0..=index * 7 % num_kinds {
            nfa.delta
                .insert(state, Symbol::new(u32::try_from(symbol).unwrap()), last);
        }
    }

    nfa
}

#[test]
fn many_targets() {
    for (num_targets, num_kinds) in [(31, 3), (33, 2), (64, 5), (200, 90), (700, 3)] {
        let nfa = wide_nfa(num_targets, num_kinds);
        let hub = State::from(0);
        let (reduced, renaming) = nfa.reduce_by_simulation(Direction::Forward);
        assert_eq!(reduced.num_states(), num_kinds + 2);

        // The last kind simulates the others.
        let largest = (0..num_targets)
            .find(|index| index * 7 % num_kinds == num_kinds - 1)
            .unwrap();

        let expected = renaming.get(nth_state(largest + 1)).unwrap();
        assert_eq!(reduced.delta[hub].targets(0_u32), [expected]);

        let keys = nfa.states().map(|state| nfa.finals.contains(state));
        let classes = nfa.identical_successor_classes(keys);
        let merged = nfa.merged(&classes);
        assert_eq!(numbers(class_of(&classes)), numbers(class_of(&renaming)));
        assert_eq!(merged.delta[hub].targets(0_u32).len(), num_kinds);
    }
}

/// Joins states with the same key and transitions to the same classes until there are no two in different classes.
fn successor_classes(nfa: &Nfa, keys: &[u32]) -> Vec<Option<usize>> {
    let mut class_of: Vec<Option<usize>> = (0..nfa.num_states()).map(Some).collect();

    loop {
        let signature = |state: State| {
            let moves: BTreeSet<_> = nfa.delta[state]
                .moves()
                .map(|(symbol, target)| (symbol, class_of[target]))
                .collect();

            Some((keys[state], moves))
        };
        let merged = numbers(nfa.states().map(signature));

        if merged == class_of {
            return class_of;
        }

        class_of = merged;
    }
}

#[test]
fn identical_successors() {
    let mut num_merged = 0;
    let nfas = nfas_with_copies(SEEDS, MAX_STATES, MAX_DEGREE).chain(layered_nfas(SEEDS));

    for (seed, nfa) in nfas.enumerate() {
        let is_final = |state: State| u32::from(nfa.finals.contains(state));
        let level = |state: State| u32::try_from(state.index() % (seed % 3 + 1)).unwrap();
        let keys: Vec<u32> = nfa
            .states()
            .map(|state| is_final(state) + 2 * level(state))
            .collect();

        let expected = successor_classes(&nfa, &keys);
        let classes = nfa.identical_successor_classes(keys);
        assert_eq!(numbers(class_of(&classes)), expected);
        num_merged += nfa.num_states() - classes.num_new_states();

        let merged = nfa.merged(&classes);
        assert_eq!(merged.num_states(), classes.num_new_states());
        assert!(naive::is_same(&nfa, &merged));
    }

    assert!(num_merged > 1000);
}

#[test]
fn many_keys() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let keys: Vec<u64> = (0..1000).map(|_| rng.random()).collect();
    let nfa = Nfa::with_states(2 * keys.len());
    let classes = nfa.identical_successor_classes([&*keys, &*keys].concat());

    let expected = (0..2 * keys.len()).map(|state| Some(state % keys.len()));
    assert_eq!(numbers(class_of(&classes)), Vec::from_iter(expected));
}

#[test]
fn chains_of_equal_states() {
    // Two copies of a chain, whose states merge from the ends.
    let length = 500;
    let mut nfa = Nfa::with_states(2 * length);

    for chain in 0..2 {
        for index in 1..length {
            let [source, target] = [index - 1, index].map(|index| nth_state(2 * index + chain));
            nfa.delta.insert(source, 0_u32, target);
        }

        nfa.finals.insert(nth_state(2 * length - 2 + chain));
    }

    let keys = nfa.states().map(|state| nfa.finals.contains(state));
    let classes = nfa.identical_successor_classes(keys);
    assert_eq!(classes.num_new_states(), length);

    let expected = (0..2 * length).map(|state| Some(state / 2));
    assert_eq!(numbers(class_of(&classes)), Vec::from_iter(expected));
}

#[test]
fn final_states_without_transitions() {
    let mut nfa = Nfa::new();
    let [p, q, r, s] = [0, 1, 2, 5].map(State::from);
    nfa.delta.insert(p, 0_u32, q);
    nfa.delta.insert(p, 0_u32, r);
    nfa.finals.extend([r, s]);

    for (quotient, renaming) in [
        quotient_of_all_states(&nfa),
        nfa.reduce_by_simulation(Direction::Forward),
    ] {
        assert_eq!(numbers(class_of(&renaming)), [0, 1, 2, 1, 1, 2].map(Some));
        assert_eq!(quotient.num_states(), 3);

        let [source, target] = [p, r].map(|state| renaming.get(state).unwrap());
        assert_eq!(quotient.delta[source].targets(0_u32), [target]);
        assert_eq!(*quotient.finals, [target]);
    }
}

#[test]
fn states_without_a_class() {
    // State 0 has transitions to all others under `a`, only to the last one under `b`, and to the last two under `c`.
    // The last two have no class.
    for end in 1..4 {
        let to_others = |end: u16| (1..end).map(|target| (0, b'a', target));
        let last = [end, end + 1].map(State::from);

        let mut nfa = Nfa::new();
        nfa.delta.extend(to_others(end + 2));

        for (symbol, target) in [(b'b', last[1]), (b'c', last[0]), (b'c', last[1])] {
            nfa.delta.insert(0, symbol, target);
        }

        nfa.initial.insert(0);
        nfa.initial.extend(last);
        nfa.finals.extend(last);

        let mut expected = Nfa::with_states(usize::from(end));
        expected.delta.extend(to_others(end));
        expected.initial.insert(0);

        let labels = nfa
            .states()
            .map(|state| (!last.contains(&state)).then_some(state.index()));

        let merged = nfa.merged(&Renaming::merging(nfa.num_states(), labels));

        assert!(merged.is_identical(&expected));
        assert_eq!(merged.num_states(), usize::from(end));
        assert_eq!(merged.delta[0].len(), usize::from(end > 1));
    }
}
