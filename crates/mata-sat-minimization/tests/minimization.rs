//! Automata with the fewest states, found with a simple solver.

use std::assert_matches;
use std::collections::{BTreeSet, HashSet, VecDeque};

use mata_core::{Nfa, State, Symbol, Transition, Word};
use mata_sat_minimization::{
    Formula, Goal, Literal, MinimizationError, Model, Samples, Verdict, find_smaller, minimize,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

/// A model found by unit propagation and trying both values. All variables that do not matter are true in it.
fn solve(formula: &Formula) -> Option<Model> {
    let clauses: Vec<&[Literal]> = formula.clauses().collect();
    let values = vec![None; formula.num_variables() + 1];

    extend(&clauses, values).map(|values| {
        (1..)
            .zip(&values[1..])
            .filter_map(|(variable, value)| {
                let literal = Literal::new(variable)?;
                Some(if value.unwrap_or(true) {
                    literal
                } else {
                    -literal
                })
            })
            .collect()
    })
}

fn extend(clauses: &[&[Literal]], mut values: Vec<Option<bool>>) -> Option<Vec<Option<bool>>> {
    let mut shortest: Option<(usize, Literal)> = None;
    let mut is_changed = true;

    while is_changed {
        is_changed = false;
        shortest = None;

        for clause in clauses {
            let value = |literal: &Literal| {
                values[literal.variable()].map(|value| value == literal.is_positive())
            };

            if clause.iter().any(|literal| value(literal) == Some(true)) {
                continue;
            }

            let free: Vec<Literal> = clause
                .iter()
                .copied()
                .filter(|literal| value(literal).is_none())
                .collect();

            match free[..] {
                [] => return None,
                [only] => {
                    values[only.variable()] = Some(only.is_positive());
                    is_changed = true;
                }
                [first, ..] if shortest.is_none_or(|(len, _)| free.len() < len) => {
                    shortest = Some((free.len(), first));
                }
                _ => {}
            }
        }
    }

    let Some((_, literal)) = shortest else {
        return Some(values);
    };

    [literal.is_positive(), !literal.is_positive()]
        .into_iter()
        .find_map(|value| {
            let mut values = values.clone();
            values[literal.variable()] = Some(value);

            extend(clauses, values)
        })
}

/// The states after each prefix of a word.
type States = BTreeSet<State>;

/// Compares two automata over symbols below `num_symbols` on all words, the shortest ones first.
fn compare(wanted: &Nfa, found: &Nfa, num_symbols: u32) -> Verdict {
    let is_accepting =
        |nfa: &Nfa, states: &States| states.iter().any(|&state| nfa.finals.contains(state));
    let step = |nfa: &Nfa, states: &States, symbol| -> States {
        states
            .iter()
            .flat_map(|&state| nfa.delta[state].targets(symbol))
            .copied()
            .collect()
    };

    let start: (States, States) = (
        wanted.initial.iter().copied().collect(),
        found.initial.iter().copied().collect(),
    );
    let mut known = HashSet::from([start.clone()]);
    let mut open = VecDeque::from([(start, Word::new())]);

    while let Some(((lhs, rhs), word)) = open.pop_front() {
        match (is_accepting(wanted, &lhs), is_accepting(found, &rhs)) {
            (true, false) => return Verdict::Missing(word),
            (false, true) => return Verdict::Extra(word),
            _ => {}
        }

        for symbol in (0..num_symbols).map(Symbol::new) {
            let next = (step(wanted, &lhs, symbol), step(found, &rhs, symbol));

            if known.insert(next.clone()) {
                open.push_back((next, [&word[..], &[symbol]].concat()));
            }
        }
    }

    Verdict::Equal
}

/// The words over 0 and 1 whose symbol at place `k` from the end is 1. The smallest automaton has `k + 1` states and
/// the smallest deterministic one `2^k`.
fn kth_last_is_one(k: usize) -> Nfa {
    let state = |state| State::new(state).unwrap();
    let [zero, one] = [Symbol::new(0), Symbol::new(1)];

    let mut nfa = Nfa::with_states(k + 1);
    nfa.initial.insert(state(0));
    nfa.finals.insert(state(k));
    nfa.delta.insert(state(0), zero, state(0));
    nfa.delta.insert(state(0), one, state(0));
    nfa.delta.insert(state(0), one, state(1));

    for index in 1..k {
        nfa.delta.insert(state(index), zero, state(index + 1));
        nfa.delta.insert(state(index), one, state(index + 1));
    }

    nfa
}

fn smallest(goal: Goal, wanted: &Nfa, bound: usize) -> Option<Nfa> {
    find_smaller(
        goal,
        bound,
        2,
        Samples::default(),
        |formula| Ok(solve(formula)),
        |found| compare(wanted, found, 2),
    )
    .unwrap()
}

#[test]
fn smallest_automata() {
    for k in 1..=2 {
        let wanted = kth_last_is_one(k);

        for (goal, num_states) in [(Goal::NfaBySat, k + 1), (Goal::DfaBySat, 1 << k)] {
            let found = smallest(goal, &wanted, num_states + 1).unwrap();
            assert_eq!(found.num_states(), num_states);
            assert_eq!(compare(&wanted, &found, 2), Verdict::Equal);
            assert!(smallest(goal, &wanted, num_states).is_none());

            if goal == Goal::DfaBySat {
                assert_eq!(found.initial.len(), 1);
                let mut entries = found.delta.posts().iter().flatten();
                assert!(entries.all(|entry| entry.targets().len() == 1));
            }
        }
    }
}

#[test]
fn needed_parts() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let mut num_found = 0;

    for _ in 0..40 {
        let mut wanted = Nfa::with_states(4);
        wanted.initial.insert(0);
        wanted.finals.insert(rng.random_range(0..4));

        for _ in 0..7 {
            wanted.delta.insert(
                rng.random_range(0..4),
                Symbol::new(rng.random_range(0..2)),
                rng.random_range(0..4),
            );
        }

        if wanted.is_lang_empty() {
            continue;
        }

        let Some(found) = smallest(Goal::NfaBySat, &wanted, 3) else {
            continue;
        };

        num_found += 1;
        assert_eq!(compare(&wanted, &found, 2), Verdict::Equal);

        let transitions: Vec<Transition> = found.delta.transitions().collect();

        for transition in transitions {
            let mut smaller = found.clone();
            smaller
                .delta
                .remove(transition.source, transition.symbol, transition.target);

            assert_ne!(compare(&wanted, &smaller, 2), Verdict::Equal);
        }

        for &state in &found.initial {
            let mut smaller = found.clone();
            smaller.initial.remove(state);
            assert_ne!(compare(&wanted, &smaller, 2), Verdict::Equal);
        }

        for &state in &found.finals {
            let mut smaller = found.clone();
            smaller.finals.remove(state);
            assert_ne!(compare(&wanted, &smaller, 2), Verdict::Equal);
        }
    }

    assert!(num_found > 10, "{num_found}");
}

#[test]
fn minimizations() {
    let wanted = kth_last_is_one(2);
    let symbols = [Symbol::from(b'a'), Symbol::from(b'b')];
    let nfa = wanted
        .determinize()
        .map_symbols(|symbol| symbols[symbol.value() as usize]);

    for (goal, num_states) in [(Goal::NfaBySat, 3), (Goal::DfaBySat, 4)] {
        let found = minimize(&nfa, goal, |formula| Ok(solve(formula))).unwrap();
        assert_eq!(found.num_states(), num_states);
        assert_eq!(found.used_symbols(), symbols);

        let found = found.map_symbols(|symbol| u32::from(symbol == symbols[1]));
        assert_eq!(compare(&wanted, &found, 2), Verdict::Equal);

        // The solver finds no automaton with fewer states.
        let kept = minimize(&nfa, goal, |_| Ok(None)).unwrap();
        assert!(kept.num_states() <= nfa.num_states());
        let kept = kept.map_symbols(|symbol| u32::from(symbol == symbols[1]));
        assert_eq!(compare(&wanted, &kept, 2), Verdict::Equal);
    }
}

/// The words `a*b*` in four states with redundant transitions that read nothing.
#[test]
fn transitions_that_read_nothing() {
    let [a, b] = [0, 1].map(Symbol::new);
    let nfa = Nfa {
        delta: [
            (0, a, 0),
            (0, Symbol::EPSILON, 1),
            (1, Symbol::EPSILON, 2),
            (2, Symbol::EPSILON, 3),
            (3, b, 3),
        ]
        .into(),
        initial: [0].into(),
        finals: [3].into(),
    };

    let expected = Nfa {
        delta: [(0, a, 0), (0, b, 1), (1, b, 1)].into(),
        initial: [0].into(),
        finals: [0, 1].into(),
    };

    for goal in [Goal::NfaBySat, Goal::DfaBySat] {
        let found = minimize(&nfa, goal, |formula| Ok(solve(formula))).unwrap();
        assert_eq!(found.num_states(), 2);
        assert_eq!(found.used_symbols(), [a, b]);
        assert_eq!(compare(&expected, &found, 2), Verdict::Equal);
    }
}

/// All words but those whose second last symbol is 1, among them the empty one.
#[test]
fn minimization_with_the_empty_word() {
    let symbols = [0, 1].map(Symbol::new);
    let wanted = kth_last_is_one(2).complement(symbols);
    let copies = &wanted | &wanted;

    for goal in [Goal::NfaBySat, Goal::DfaBySat] {
        let expected = smallest(goal, &wanted, 5).unwrap();
        let found = minimize(&copies, goal, |formula| Ok(solve(formula))).unwrap();
        assert_eq!(found.num_states(), expected.num_states());
        assert_eq!(compare(&wanted, &found, 2), Verdict::Equal);
    }
}

#[test]
fn minimizations_without_a_solver() {
    let no_solver = |_: &Formula| -> Result<Option<Model>, MinimizationError> {
        panic!("a solver is not needed")
    };
    let state = State::from(0);

    for goal in [Goal::NfaBySat, Goal::DfaBySat, Goal::NfaByQbf] {
        let mut rejecting = Nfa::with_states(2);
        rejecting.initial.insert(state);
        rejecting.delta.insert(state, 5_u32, 1);

        let found = minimize(&rejecting, goal, no_solver).unwrap();
        assert!(found.is_lang_empty());
        assert_eq!(found.is_deterministic(), goal == Goal::DfaBySat);

        let mut accepting = Nfa::with_states(2);
        accepting.initial.extend([0, 1].map(State::from));
        accepting.finals.extend([0, 1].map(State::from));

        let found = minimize(&accepting, goal, no_solver).unwrap();
        assert_eq!(found.num_states(), 1);
        assert!(found.accepts_only_empty_word());
    }
}

#[test]
fn contradicting_verdicts() {
    let word = vec![Symbol::new(0)];
    let result = find_smaller(
        Goal::NfaBySat,
        3,
        1,
        Samples::default(),
        |_| Ok(Some(Model::default())),
        |_| Verdict::Extra(word.clone()),
    );

    assert_matches!(result, Err(MinimizationError::WrongModel));
    assert_eq!(
        MinimizationError::WrongModel.to_string(),
        "The automaton found by the solver does not agree with the sample words it was built from."
    );
}

#[test]
fn unknown_symbols() {
    let word = |symbols: &[u32]| symbols.iter().copied().map(Symbol::new).collect::<Word>();
    let samples = |word| Samples {
        accepted: BTreeSet::from([word]),
        rejected: BTreeSet::new(),
    };

    for (samples, verdict, is_known) in [
        (samples(word(&[0, 1])), Verdict::Equal, true),
        (samples(word(&[0, 2])), Verdict::Equal, false),
        (Samples::default(), Verdict::Missing(word(&[2])), false),
        (Samples::default(), Verdict::Extra(word(&[1, 2])), false),
    ] {
        let model = |_: &Formula| Ok(Some(Model::default()));
        let result = find_smaller(Goal::DfaBySat, 2, 2, samples, model, |_| verdict.clone());

        match result {
            Ok(found) => assert!(is_known && found.is_some()),
            Err(MinimizationError::UnknownSymbol { symbol }) => {
                assert!(!is_known);
                assert_eq!(symbol, Symbol::new(2));
            }
            Err(error) => panic!("{error}"),
        }
    }

    // A word to reject is checked too.
    let samples = Samples {
        accepted: BTreeSet::new(),
        rejected: BTreeSet::from([vec![Symbol::EPSILON]]),
    };

    let result = find_smaller(
        Goal::NfaBySat,
        3,
        1,
        samples,
        |_| Ok(None),
        |_| Verdict::Equal,
    );

    assert_matches!(result, Err(MinimizationError::UnknownSymbol { .. }));
}

#[test]
fn quantified_formulas() {
    // Its answers are not checked here, only what it is asked.
    let mut formulas = Vec::new();
    let samples = Samples {
        accepted: BTreeSet::from([vec![Symbol::new(1)]]),
        rejected: BTreeSet::from([vec![Symbol::new(0)]]),
    };

    let result = find_smaller(
        Goal::NfaByQbf,
        4,
        2,
        samples,
        |formula| {
            formulas.push((formula.logic(), formula.universal_variables().count()));
            Ok(None)
        },
        |_| Verdict::Equal,
    );

    assert!(result.unwrap().is_none());
    assert_eq!(formulas.len(), 3);
    let logic = Goal::NfaByQbf.logic();
    assert!(formulas.iter().all(|&(other, _)| other == logic));
    // With several states, the rejected word can have several runs.
    assert!(formulas[1..].iter().all(|&(_, count)| count > 0));
}
