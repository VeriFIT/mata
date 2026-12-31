//! Inclusion and universality against the sets of states that all words lead to.

use std::collections::BTreeSet;

use mata_core::nfa::{Distinction, Epsilon, InclusionAlgorithm, InclusionOptions};
use mata_core::{Nfa, Run, State, Symbol, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::epsilon::without_epsilon;
use crate::naive::{self, common_sets, is_accepting_run, is_included};
use crate::nth_state;
use crate::random::{self, SYMBOLS};

const ALGORITHMS: [InclusionAlgorithm; 2] = [
    InclusionAlgorithm::Antichains,
    InclusionAlgorithm::Congruence,
];

/// Both algorithms with `EPSILON` as a symbol.
fn over_symbols() -> [InclusionOptions; 2] {
    ALGORITHMS.map(|algorithm| InclusionOptions {
        algorithm,
        epsilon: Epsilon::Symbol,
    })
}

/// An automaton with many transitions, which is universal quite often.
fn dense(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let num_states = rng.random_range(1..8);
    let mut nfa = Nfa::with_states(num_states);
    let transitions = random::transitions(rng, num_states, 3, 6 * num_states);
    nfa.delta.extend(transitions);

    for _ in 0..3 {
        nfa.initial.insert(random::state(rng, num_states));
    }

    for state in nfa.states() {
        if rng.random_bool(0.8) {
            nfa.finals.insert(state);
        }
    }

    nfa
}

#[test]
fn inclusion_of_random_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let dense_pairs = (0..500).map(|_| [(); 2].map(|()| dense(&mut rng)));
    let mut num_included = 0;

    // Many of the automata with a few transitions accept no word at all.
    for [left, right] in random::pairs(1500).chain(dense_pairs) {
        let expected = [is_included(&left, &right), is_included(&right, &left)];
        num_included += usize::from(expected[0] && !is_included(&left, &Nfa::new()));

        for options in over_symbols() {
            assert_eq!(left.is_included_in_with(&right, options), expected[0]);

            let run = left.find_run_not_in_with(&right, options);
            assert_eq!(run.is_none(), expected[0]);

            if let Some(run) = &run {
                assert!(is_accepting_run(&left, run));
                assert!(!naive::accepts(&right, &run.word, Epsilon::Symbol));
            }

            assert_eq!(
                left.find_word_not_in_with(&right, options),
                run.as_ref().map(|run| run.word.clone())
            );

            let are_equivalent = expected[0] && expected[1];
            assert_eq!(left.is_equivalent_to_with(&right, options), are_equivalent);

            let distinction = left.find_distinguishing_run_with(&right, options);
            let word = left.find_distinguishing_word_with(&right, options);
            assert_eq!(
                word.map(Distinction::into_inner),
                distinction.clone().map(|run| run.into_inner().word)
            );

            match distinction {
                None => assert!(are_equivalent),
                Some(Distinction::OnlyFirst(run)) => {
                    assert!(is_accepting_run(&left, &run));
                    assert!(!naive::accepts(&right, &run.word, Epsilon::Symbol));
                }
                Some(Distinction::OnlySecond(run)) => {
                    assert!(expected[0]);
                    assert!(is_accepting_run(&right, &run));
                    assert!(!naive::accepts(&left, &run.word, Epsilon::Symbol));
                }
            }
        }
    }

    assert!((200..1200).contains(&num_included), "{num_included}");
}

/// An automaton whose states have one transition under each of two symbols, and of which a half is initial.
///
/// The sets of states are large at first and shrink with every symbol.
fn shrinking(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> Nfa {
    let mut nfa = Nfa::with_states(num_states);

    for source in nfa.states() {
        for symbol in [0, 1].map(Symbol::new) {
            let target = random::state(rng, num_states);
            nfa.delta.insert(source, symbol, target);
        }

        if rng.random_bool(0.5) {
            nfa.initial.insert(source);
        }

        if rng.random_bool(0.8) {
            nfa.finals.insert(source);
        }
    }

    nfa
}

#[test]
fn large_sets_of_states() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let [mut num_found, mut num_included] = [0; 2];

    for num_states in [15, 70] {
        for _ in 0..10 {
            let left = shrinking(&mut rng, num_states);
            let mut right = left.clone();

            for options in over_symbols() {
                assert!(left.is_equivalent_to_with(&right, options));
            }

            let removed = random::state(&mut rng, num_states);
            right.finals.remove(removed);

            // The larger automata have too many sets of states for a search through all of them.
            let has_other_word = if num_states < 20 {
                !is_included(&left, &right)
            } else {
                (0..200).any(|_| {
                    let word = random::word(&mut rng, &SYMBOLS[..2], 30);
                    let [is_in_left, is_in_right] =
                        [&left, &right].map(|nfa| naive::accepts(nfa, &word, Epsilon::Symbol));

                    is_in_left && !is_in_right
                })
            };

            for options in over_symbols() {
                assert!(right.is_included_in_with(&left, options));

                let run = left.find_run_not_in_with(&right, options);
                assert_eq!(left.is_included_in_with(&right, options), run.is_none());

                if let Some(run) = run {
                    assert!(is_accepting_run(&left, &run));
                    assert!(!naive::accepts(&right, &run.word, Epsilon::Symbol));
                    num_found += 1;
                } else {
                    assert!(!has_other_word);
                    num_included += 1;
                }
            }
        }
    }

    assert!(
        num_found > 5 && num_included > 5,
        "{num_found} {num_included}"
    );
}

#[test]
fn empty_word() {
    let state = State::from(0);
    let mut accepting = Nfa::new();
    accepting.initial.insert(state);
    accepting.finals.insert(state);
    let nothing = Nfa::new();

    for options in over_symbols() {
        let run = Run {
            word: Vec::new(),
            path: vec![state],
        };
        assert_eq!(
            accepting.find_run_not_in_with(&nothing, options),
            Some(run.clone())
        );
        assert!(nothing.is_included_in_with(&accepting, options));
        assert!(nothing.is_equivalent_to_with(&nothing, options));

        let distinction = nothing.find_distinguishing_run_with(&accepting, options);
        assert_eq!(distinction, Some(Distinction::OnlySecond(run)));
    }
}

/// The word of a run without `EPSILON`.
fn read_symbols(run: &Run) -> Word {
    let is_read = |symbol: &Symbol| !symbol.is_epsilon();
    run.word.iter().copied().filter(is_read).collect()
}

#[test]
fn silent_epsilon() {
    let mut num_silent = 0;
    let nfas = random::nfas_with_epsilon(800).collect::<Vec<_>>();

    for [left, right] in nfas.as_chunks().0 {
        let [left_copy, right_copy] = [left, right].map(without_epsilon);

        let expected = [
            is_included(&left_copy, &right_copy),
            is_included(&right_copy, &left_copy),
        ];

        assert_eq!(left.is_included_in(right), expected[0]);
        assert_eq!(left.is_equivalent_to(right), expected == [true; 2]);

        for algorithm in ALGORITHMS {
            let options = InclusionOptions {
                algorithm,
                ..InclusionOptions::default()
            };

            assert_eq!(left.is_included_in_with(right, options), expected[0]);

            let run = left.find_run_not_in_with(right, options);
            assert_eq!(run.is_none(), expected[0]);

            // The word leaves out what the run reads silently.
            let word = left.find_word_not_in_with(right, options);
            let read = run.clone().map(|run| read_symbols(&run));
            assert_eq!(word, read);

            if let Some(run) = run {
                assert!(is_accepting_run(left, &run));
                assert!(!naive::accepts(right, &run.word, Epsilon::Nothing));
                num_silent += usize::from(run.word.contains(&Symbol::EPSILON));
            }

            let distinction = left.find_distinguishing_run_with(right, options);
            let word = left.find_distinguishing_word_with(right, options);
            let read = distinction.clone().map(|distinction| match distinction {
                Distinction::OnlyFirst(run) => Distinction::OnlyFirst(read_symbols(&run)),
                Distinction::OnlySecond(run) => Distinction::OnlySecond(read_symbols(&run)),
            });
            assert_eq!(word, read);

            match distinction {
                None => assert_eq!(expected, [true; 2]),
                Some(Distinction::OnlyFirst(run)) => {
                    assert!(is_accepting_run(left, &run));
                    assert!(!naive::accepts(right, &run.word, Epsilon::Nothing));
                }
                Some(Distinction::OnlySecond(run)) => {
                    assert_eq!(expected, [true, false]);
                    assert!(is_accepting_run(right, &run));
                    assert!(!naive::accepts(left, &run.word, Epsilon::Nothing));
                }
            }
        }
    }

    assert!(num_silent > 50, "{num_silent} runs");
}

/// Epsilon is a symbol like any other.
#[test]
fn epsilon() {
    let [p, q] = [0, 1].map(State::from);
    let mut nfa = Nfa::new();
    nfa.delta.insert(p, Symbol::EPSILON, q);
    nfa.initial.insert(p);
    nfa.finals.insert(q);

    let mut empty_word = Nfa::new();
    empty_word.initial.insert(p);
    empty_word.finals.insert(p);

    for options in over_symbols() {
        let run = nfa.find_run_not_in_with(&empty_word, options).unwrap();
        assert_eq!(run.word, [Symbol::EPSILON]);
        assert_eq!(run.path, [p, q]);
    }
}

#[test]
fn universality_of_random_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let mut num_universal = 0;

    for _ in 0..1000 {
        let nfa = dense(&mut rng);

        for num_symbols in 0..=3 {
            let symbols = &SYMBOLS[..num_symbols];
            let is_universal =
                common_sets([&nfa, &nfa], [[&nfa, &nfa].map(naive::initial)], symbols)
                    .iter()
                    .all(|[states, _]| naive::is_accepting(&nfa, states));

            let word = nfa.find_rejected_word(symbols);
            assert_eq!(word.is_none(), is_universal);
            assert_eq!(nfa.is_universal(symbols), is_universal);

            if let Some(word) = word {
                assert!(!naive::accepts(&nfa, &word, Epsilon::Symbol));
                assert!(word.iter().all(|symbol| symbols.contains(symbol)));
            } else if num_symbols == 3 {
                num_universal += 1;
            }
        }
    }

    assert!((200..800).contains(&num_universal));
}

#[test]
fn universality_without_states() {
    let nfa = Nfa::new();
    let word = nfa.find_rejected_word(SYMBOLS);
    assert!(word.is_some());
    naive::check_rejected_word(&nfa, &SYMBOLS, Epsilon::Symbol, word);
}

/// Words with a certain symbol `num_states` before the end, which takes all sets of states.
#[test]
fn universality_by_many_sets_of_states() {
    let [a, b, _] = SYMBOLS;
    let num_states = 12;
    let mut nfa = Nfa::with_states(num_states);
    let states = nfa.states().collect::<BTreeSet<State>>();
    let first = State::from(0);

    for symbol in [a, b] {
        nfa.delta.insert(first, symbol, first);

        for &state in &states {
            if state != first && state.index() + 1 < num_states {
                let next = nth_state(state.index() + 1);
                nfa.delta.insert(state, symbol, next);
            }
        }
    }

    nfa.delta.insert(first, a, 1);
    nfa.initial.insert(first);
    nfa.finals.extend(states.iter().copied().skip(1));
    let word = nfa.find_rejected_word([a, b]);
    assert!(word.is_some());
    naive::check_rejected_word(&nfa, &[a, b], Epsilon::Symbol, word);

    nfa.finals.insert(first);
    assert!(nfa.is_universal([a, b]));
    assert!(!nfa.is_universal([a, b, Symbol::new(2)]));
}
