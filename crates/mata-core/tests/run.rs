//! Reading words, and the states that they lead to.

use std::collections::{BTreeSet, LinkedList};

use mata_core::nfa::{Epsilon, Frontier};
use mata_core::{Interval, IntervalNfa, Nfa, State, StateSet, Symbol, Word};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::{naive, random};

const SEEDS: u64 = 300;

const EPSILONS: [Epsilon; 3] = [
    Epsilon::Symbol,
    Epsilon::Nothing,
    Epsilon::NothingFrom(Symbol::new(1)),
];

fn set(states: &BTreeSet<State>) -> StateSet {
    states.iter().copied().collect()
}

#[test]
fn accepted_words() {
    let symbols = [Symbol::new(0), Symbol::new(1), Symbol::EPSILON];
    let words = naive::all_words(&symbols, 3);

    for seed in 0..SEEDS {
        let nfa = naive::with_epsilon(&random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed)));

        for word in &words {
            assert_eq!(nfa.accepts(word), nfa.accepts_with(word, Epsilon::Nothing));

            for epsilon in EPSILONS {
                let run = naive::run(&nfa, word, epsilon);
                let states = &run[word.len()];
                assert_eq!(nfa.read_word_with(word, epsilon), set(states));

                let is_accepted = naive::is_accepting(&nfa, states);
                assert_eq!(nfa.accepts_with(word, epsilon), is_accepted);

                let is_prefix_accepted = run.iter().any(|states| naive::is_accepting(&nfa, states));

                assert_eq!(nfa.accepts_prefix_with(word, epsilon), is_prefix_accepted);
            }
        }
    }
}

#[test]
fn kinds_of_words() {
    let digits = IntervalNfa {
        delta: [(0, Interval::new(b'0', b'9').unwrap(), 1)].into(),
        initial: [0].into(),
        finals: [1].into(),
    };

    let word: Word = vec![Symbol::from('7')];
    assert!(digits.accepts(b"7"));
    assert!(digits.accepts("7".bytes()));
    assert!(digits.accepts("7".chars()));
    assert!(digits.accepts(&word));
    assert!(digits.accepts(word.as_slice()));
    assert!(digits.accepts(LinkedList::from_iter(word)));

    let letters = Nfa::from_word("a\u{10FFFF}".chars());
    assert!(letters.accepts([Symbol::new(0x61), Symbol::new(0x10_FFFF)]));
    assert!(!letters.accepts("a\u{10FFFF}".bytes()));
    assert!(letters.accepts_prefix("a\u{10FFFF}b".chars()));
    assert_eq!(letters.read_word(b"a"), StateSet::from([1]));
}

fn steps(num_states: usize, num_targets: usize) {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let count = num_states * num_targets;
    let mut nfa = Nfa::with_states(num_states);
    nfa.delta
        .extend(random::transitions(&mut rng, num_states, 3, count));

    let nfa = naive::with_epsilon(&nfa);
    let mut frontier = Frontier::new();

    for size in [0, 1, 2, 15, 60, num_states] {
        let states = (0..size)
            .map(|_| random::state(&mut rng, num_states))
            .collect::<Vec<_>>();

        let given = states.iter().copied().collect::<BTreeSet<_>>();
        frontier.start(&states);
        assert!(frontier.iter().eq(&given));
        assert!(Frontier::from_iter(states.clone()).iter().eq(&given));

        for symbol in [0, 1, 7].map(Symbol::new) {
            let targets = naive::step(&nfa, &given, symbol);
            assert_eq!(nfa.post(&states, symbol), set(&targets));

            frontier.start(&states);
            frontier.step(&nfa, symbol);
            assert!(frontier.iter().eq(&targets));

            let closure = naive::closure(&nfa, targets, &[Symbol::EPSILON]);
            let mut closed = frontier.clone();
            closed.close(&nfa, [Symbol::EPSILON]);
            assert!(closed.iter().eq(&closure));

            // A set of states is a result and an argument.
            let closed = nfa.epsilon_closure(&nfa.post(&states, symbol), [Symbol::EPSILON]);
            assert_eq!(closed, set(&closure));
        }

        for epsilons in [
            [].as_slice(),
            &[Symbol::EPSILON],
            &[Symbol::new(1), Symbol::EPSILON],
        ] {
            let closure = naive::closure(&nfa, given.clone(), epsilons);
            assert_eq!(nfa.epsilon_closure(&states, epsilons), set(&closure));
        }
    }
}

#[test]
fn few_targets() {
    steps(200, 1);
}

#[test]
fn many_targets() {
    steps(400, 20);
}

#[test]
fn deterministic_run() {
    let mut nfa = Nfa::new();
    let [a, b] = [0, 1].map(Symbol::new);
    assert_eq!(nfa.read_word_deterministic(b""), None);

    nfa.initial.insert(1);
    nfa.delta.insert(1, a, 2);
    nfa.delta.insert(2, b, 0);
    assert_eq!(nfa.read_word_deterministic(b""), Some(State::from(1)));
    assert_eq!(nfa.read_word_deterministic([a, b]), Some(State::from(0)));
    assert_eq!(nfa.read_word_deterministic([a, a]), None);
    assert_eq!(nfa.read_word_deterministic([a, a, b]), None);

    // A second target does not matter, since the run takes the least one.
    nfa.delta.insert(1, a, 3);
    assert_eq!(nfa.read_word_deterministic([a]), Some(State::from(2)));
}

#[test]
fn words_of_paths() {
    let mut nfa = Nfa::new();
    let [first, second, third] = [0, 1, 2].map(State::from);
    let [a, b] = [0, 1].map(Symbol::new);
    nfa.delta.insert(first, b, second);
    nfa.delta.insert(first, a, second);
    nfa.delta.insert(first, a, third);
    nfa.delta.insert(second, b, second);

    assert_eq!(nfa.word_for_path(&StateSet::default()), Some(vec![]));
    assert_eq!(nfa.word_for_path([third]), Some(vec![]));
    assert_eq!(nfa.word_for_path([first, second, second]), Some(vec![a, b]));
    assert_eq!(nfa.word_for_path([first, third]), Some(vec![a]));
    assert_eq!(nfa.word_for_path([first, second, third]), None);
    assert_eq!(nfa.word_for_path([State::from(9), first]), None);
}

#[test]
fn shortest_runs() {
    for seed in 0..SEEDS {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let distances = nfa.distances_to_final();

        for state in nfa.states() {
            let run = nfa.find_shortest_run_from(state, distances.as_slice());
            assert_eq!(run.is_some(), distances.get(state).is_some());

            let Some(run) = run else {
                continue;
            };

            assert_eq!(Some(run.word.len()), distances.get(state));
            assert_eq!(run.path.first(), Some(&state));
            assert!(run.path.last().is_some_and(|&q| nfa.finals.contains(q)));
            assert_eq!(nfa.word_for_path(&run.path), Some(run.word));
        }
    }
}
