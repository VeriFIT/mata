//! Searches in the graph of an automaton against naive ones.

use std::collections::BTreeSet;

use mata_core::{Delta, IntervalNfa, Nfa, State, StateSet, Symbol};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::naive::is_accepting_run;
use crate::{interval, nth_state, random};

const SEEDS: u64 = 500;

/// Whether each state can reach each other one in at least one step.
fn closure(nfa: &Nfa) -> Vec<Vec<bool>> {
    let mut reaches = vec![vec![false; nfa.num_states()]; nfa.num_states()];

    for transition in nfa.delta.transitions() {
        reaches[transition.source][transition.target] = true;
    }

    for middle in 0..nfa.num_states() {
        for source in 0..nfa.num_states() {
            for target in 0..nfa.num_states() {
                reaches[source][target] |= reaches[source][middle] && reaches[middle][target];
            }
        }
    }

    reaches
}

struct Expected {
    reachable: Vec<bool>,
    terminating: Vec<bool>,
    reaches: Vec<Vec<bool>>,
}

fn expected(nfa: &Nfa) -> Expected {
    let reaches = closure(nfa);
    let is_reachable = |state: State| {
        nfa.initial.contains(state) || nfa.initial.iter().any(|root| reaches[*root][state])
    };
    let is_terminating = |state: State| {
        nfa.finals.contains(state) || nfa.finals.iter().any(|last| reaches[state][*last])
    };

    Expected {
        reachable: nfa.states().map(is_reachable).collect(),
        terminating: nfa.states().map(is_terminating).collect(),
        reaches,
    }
}

fn automata() -> impl Iterator<Item = Nfa> {
    (0..SEEDS).map(|seed| random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed)))
}

#[test]
fn literals() {
    let [p, q, r] = [0, 1, 2].map(State::from);
    let mut expected = Nfa::new();
    expected.delta.insert(p, b'a', q);
    expected.delta.insert(q, b'b', p);
    expected.initial.insert(p);
    expected.finals.extend([r, p]);

    let nfa = Nfa {
        delta: [(1, b'b', 0), (0, b'a', 1), (1, b'b', 0)].into(),
        initial: [0].into(),
        finals: [2, 0].into(),
    };

    assert!(nfa.is_identical(&expected));
    assert_eq!(nfa.num_states(), 3);
    assert_eq!(
        nfa.delta,
        Delta::from([(q, Symbol::from(b'b'), p), (p, Symbol::from(b'a'), q)])
    );

    let letters = interval(1, 3);
    let intervals = IntervalNfa {
        delta: [(0, letters, 1)].into(),
        initial: [0].into(),
        finals: [1].into(),
    };

    assert!(intervals.delta.contains(p, 2_u32, q));
}

fn states(marks: &[bool]) -> StateSet {
    (0..marks.len())
        .filter(|&state| marks[state])
        .map(nth_state)
        .collect()
}

#[test]
fn reachability() {
    for nfa in automata() {
        let expected = expected(&nfa);
        assert_eq!(nfa.reachable_states(), states(&expected.reachable));
        assert_eq!(nfa.terminating_states(), states(&expected.terminating));

        let useful = nfa
            .states()
            .map(|q| expected.reachable[q] && expected.terminating[q])
            .collect::<Vec<_>>();

        assert_eq!(nfa.useful_states(), states(&useful));
        assert_eq!(nfa.is_lang_empty(), !useful.contains(&true));
    }
}

#[test]
fn reachability_between_given_states() {
    for nfa in automata() {
        let reaches = closure(&nfa);
        let last = nfa.num_states() - 1;

        // States may repeat, and those that the automaton does not have do not count.
        let given = [last, 0, last, 0, last + 1].map(nth_state).repeat(last + 1);

        let is_reached = |state: usize| {
            [0, last]
                .iter()
                .any(|&root| root == state || reaches[root][state])
        };
        let is_reaching = |state: usize| {
            [0, last]
                .iter()
                .any(|&goal| goal == state || reaches[state][goal])
        };
        let reachable = (0..=last).map(is_reached).collect::<Vec<_>>();
        let reaching = (0..=last).map(is_reaching).collect::<Vec<_>>();
        let useful = (0..=last)
            .map(|state| is_reached(state) && is_reaching(state))
            .collect::<Vec<_>>();

        assert_eq!(nfa.reachable_from(&given), states(&reachable));
        assert_eq!(nfa.states_reaching(&given), states(&reaching));
        assert_eq!(nfa.useful_between(&given, &given), states(&useful));
    }
}

#[test]
fn accepting_runs() {
    for nfa in automata() {
        let run = nfa.find_accepting_run();
        assert_eq!(run.is_none(), nfa.is_lang_empty());
        assert_eq!(
            nfa.find_accepting_path(),
            run.as_ref().map(|run| run.path.clone())
        );

        let Some(run) = run else {
            continue;
        };

        assert!(is_accepting_run(&nfa, &run));

        let distances = nfa.distances_from_initial();
        let shortest = nfa
            .finals
            .iter()
            .filter_map(|&state| distances.get(state))
            .min();

        assert_eq!(shortest, Some(run.word.len()));
    }
}

/// The length of a shortest way from `starts` to each state, found by steps from all states at once.
fn shortest_ways(
    num_states: usize,
    starts: &[State],
    steps: &[(State, State)],
) -> Vec<Option<usize>> {
    let mut lengths = (0..num_states)
        .map(|state| starts.contains(&nth_state(state)).then_some(0))
        .collect::<Vec<_>>();

    for length in 1..num_states {
        for &(source, target) in steps {
            if lengths[source] == Some(length - 1) && lengths[target].is_none() {
                lengths[target] = Some(length);
            }
        }
    }

    lengths
}

#[test]
fn distances() {
    for nfa in automata() {
        let steps = nfa.delta.transitions().map(|t| (t.source, t.target));
        let steps = steps.collect::<Vec<_>>();
        let from_initial = shortest_ways(nfa.num_states(), &nfa.initial, &steps);
        assert!(nfa.distances_from_initial().iter().eq(from_initial));

        let steps_back = steps.iter().map(|&(source, target)| (target, source));
        let steps_back = steps_back.collect::<Vec<_>>();
        let to_final = shortest_ways(nfa.num_states(), &nfa.finals, &steps_back);
        assert!(nfa.distances_to_final().iter().eq(to_final));
    }
}

#[test]
fn trim() {
    for original in automata() {
        let useful = original.useful_states();
        let mut nfa = original.clone();
        let renaming = nfa.trim();
        assert_eq!(nfa.num_states(), useful.len());
        assert_eq!(renaming.num_new_states(), nfa.num_states());

        for state in original.states() {
            assert_eq!(renaming.get(state).is_some(), useful.contains(state));
        }

        let expected = original
            .delta
            .transitions()
            .filter_map(|t| Some((renaming.get(t.source)?, t.symbol, renaming.get(t.target)?)))
            .collect::<Vec<_>>();

        let trimmed = nfa
            .delta
            .transitions()
            .map(|t| (t.source, t.symbol, t.target))
            .collect::<Vec<_>>();

        assert_eq!(trimmed, expected);
        assert_eq!(nfa.delta.num_transitions(), expected.len());

        let rename = |states: &[State]| {
            states
                .iter()
                .filter_map(|&state| renaming.get(state))
                .collect::<BTreeSet<_>>()
        };
        assert!(
            nfa.initial
                .to_sorted()
                .iter()
                .eq(&rename(&original.initial))
        );
        assert!(nfa.finals.to_sorted().iter().eq(&rename(&original.finals)));
        assert!(nfa.trim().is_identity());
    }
}

#[test]
fn components() {
    for nfa in automata() {
        let expected = expected(&nfa);
        let mut seen = BTreeSet::new();
        let mut copies = nfa.sccs();
        let mut sccs = nfa.sccs();
        let mut has_cycle = false;

        while let Some(component) = sccs.next_component() {
            let root = component[0].index();
            let members = nfa
                .states()
                .filter(|state| {
                    state.index() == root
                        || expected.reaches[root][*state] && expected.reaches[*state][root]
                })
                .collect::<BTreeSet<_>>();

            assert_eq!(component.iter().copied().collect::<BTreeSet<_>>(), members);
            assert_eq!(component.len(), members.len());
            assert_eq!(copies.next().as_deref(), Some(component));
            has_cycle |= expected.reaches[root][root];

            // Everything outside the component that it can reach came earlier.
            for state in nfa.states().filter(|state| expected.reaches[root][*state]) {
                assert!(seen.contains(&state) || members.contains(&state));
            }

            seen.extend(members);
        }

        assert_eq!(copies.next(), None);
        assert!(seen.into_iter().eq(&states(&expected.reachable)));
        assert_eq!(nfa.is_acyclic(), !has_cycle);
    }
}

#[test]
fn long_chain() {
    let length = 200_000;
    let mut nfa = Nfa::new();

    for index in 0..length {
        nfa.delta
            .insert(nth_state(index), 0_u32, nth_state(index + 1));
    }

    nfa.initial.insert(0);
    nfa.finals.insert(nth_state(length));
    assert!(nfa.is_acyclic());
    assert_eq!(
        nfa.find_accepting_run().map(|run| run.path.len()),
        Some(length + 1)
    );
    assert!(nfa.trim().is_identity());
}

#[test]
fn states_without_transitions() {
    let mut nfa = Nfa::new();
    nfa.initial.insert(4);
    assert_eq!(nfa.num_states(), 5);
    assert!(nfa.is_lang_empty());
    nfa.finals.insert(4);
    assert!(!nfa.is_lang_empty());
    assert_eq!(nfa.trim().get(4), Some(State::from(0)));
    assert_eq!(nfa.num_states(), 1);
    assert_eq!(nfa.add_state(), State::from(1));
}
