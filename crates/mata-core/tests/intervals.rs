//! Automata over intervals against the automata over symbols that they stand for.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use mata_core::alphabet::Numbers;
use mata_core::nfa::{
    AlphabetPartition, BlockSize, ComplementOptions, Complementation, DecodeError, Determinization,
    Direction, Distinction, DotOptions, EmptyWord, Epsilon, InclusionAlgorithm, InclusionOptions,
    Minimization, MinimizationOptions, SubsetConstruction, SubsetReduction,
};
use mata_core::{
    Delta, Interval, IntervalNfa, IntervalSet, Nfa, Renaming, Run, State, Symbol, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::naive::{self, OVER_SYMBOLS, all_words, merged_states};
use crate::{interval, nth_state};

/// The symbols of the random automata.
const SYMBOLS: [u32; 8] = [0, 1, 2, 3, 4, u32::MAX - 2, u32::MAX - 1, u32::MAX];

pub(crate) fn random_interval(rng: &mut Xoshiro256PlusPlus) -> Interval {
    let ranges = [(0, 4), (5, 6), (7, 7)];
    let (first, last) = ranges[rng.random_range(0..ranges.len())];
    let start = rng.random_range(first..=last);
    let end = rng.random_range(start..=last);

    interval(SYMBOLS[start], SYMBOLS[end])
}

/// An automaton whose intervals have few symbols.
pub(crate) fn random_nfa(rng: &mut Xoshiro256PlusPlus) -> IntervalNfa {
    let num_states = rng.random_range(1..8);

    let mut nfa = if rng.random_bool(0.5) {
        IntervalNfa::with_states(num_states)
    } else {
        IntervalNfa::new()
    };

    for _ in 0..rng.random_range(0..3 * num_states) {
        let [source, target] = [(); 2].map(|()| nth_state(rng.random_range(0..num_states)));
        nfa.delta.insert(source, random_interval(rng), target);
    }

    for states in [&mut nfa.initial, &mut nfa.finals] {
        for _ in 0..rng.random_range(0..3) {
            states.insert(nth_state(rng.random_range(0..num_states)));
        }
    }

    nfa
}

pub(crate) fn random_symbol(rng: &mut Xoshiro256PlusPlus) -> Symbol {
    Symbol::new(SYMBOLS[rng.random_range(0..SYMBOLS.len())])
}

pub(crate) fn random_set(rng: &mut Xoshiro256PlusPlus) -> IntervalSet {
    (0..rng.random_range(0..4))
        .map(|_| random_interval(rng))
        .collect()
}

pub(crate) fn symbols_of(set: &IntervalSet) -> Vec<Symbol> {
    set.iter().flat_map(|interval| interval.symbols()).collect()
}

/// Neighbouring intervals with the same targets are joined, however the automaton was built.
#[track_caller]
pub(crate) fn check_joined(nfa: &IntervalNfa) {
    let rebuilt = nfa.delta.transitions().collect::<Delta<_>>();
    assert_eq!(rebuilt, nfa.delta, "{nfa:?}");
}

#[track_caller]
fn check_equal(nfa: &IntervalNfa, expected: &Nfa) {
    let expanded = nfa.to_nfa();
    assert!(expanded.is_identical(expected), "{nfa:?}\n{expected:?}");
    assert_eq!(nfa.num_states(), expected.num_states());
    check_joined(nfa);
}

/// Compares two automata up to the numbers of their states. The names say what the states stand for.
#[track_caller]
fn check_named<T: Ord>(nfa: &IntervalNfa, names: &[T], expected: &Nfa, expected_names: &[T]) {
    let renumbered = naive::renumbered(&nfa.to_nfa(), names, expected_names);
    assert!(renumbered.is_identical(expected), "{nfa:?}\n{expected:?}");
    assert_eq!(names.len(), expected.num_states());
    check_joined(nfa);
}

#[track_caller]
fn check_merged(
    (nfa, renaming): &(IntervalNfa, Renaming),
    (expected, expected_renaming): &(Nfa, Renaming),
) {
    let [names, expected_names] = [renaming, expected_renaming].map(merged_states);
    check_named(nfa, &names, expected, &expected_names);
}

/// Checks an accepting run of the first automaton over a word that the second one rejects.
#[track_caller]
fn check_distinguishing_run(run: &Run, [accepting, rejecting]: [&Nfa; 2], epsilon: Epsilon) {
    assert!(naive::is_accepting_run(accepting, run));
    assert!(!naive::accepts(rejecting, &run.word, epsilon));
}

/// Compares `edit` of automata over intervals with `expected` of the automata over symbols.
#[track_caller]
fn check_edit(
    nfa: &IntervalNfa,
    edit: impl FnOnce(&mut IntervalNfa),
    expected: impl FnOnce(&mut Nfa),
) {
    let mut edited = nfa.clone();
    let mut expanded = nfa.to_nfa();
    assert_eq!(edited.delta.is_empty(), expanded.delta.is_empty());

    edit(&mut edited);
    expected(&mut expanded);
    check_equal(&edited, &expanded);
    assert_eq!(
        edited.delta.num_transitions(),
        edited.delta.transitions().count()
    );
}

#[test]
fn structure() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..1500 {
        let nfa = random_nfa(&mut rng);
        let other = random_nfa(&mut rng);
        let epsilon = random_symbol(&mut rng);
        let key = random_interval(&mut rng);

        check_edit(
            &nfa,
            |nfa| nfa.unite(other.clone()),
            |nfa| nfa.unite(other.to_nfa()),
        );
        check_edit(
            &nfa,
            |nfa| nfa.append(other.clone()),
            |nfa| nfa.append(other.to_nfa()),
        );
        check_edit(
            &nfa,
            |nfa| nfa.append_over(other.clone(), epsilon),
            |nfa| nfa.append_over(other.to_nfa(), epsilon),
        );
        check_edit(
            &nfa,
            |nfa| *nfa = nfa.clone().power(3),
            |nfa| *nfa = nfa.clone().power(3),
        );
        check_edit(
            &nfa,
            |nfa| nfa.remove_epsilon(epsilon),
            |nfa| nfa.remove_epsilon(epsilon),
        );
        check_edit(&nfa, IntervalNfa::unify_initial, Nfa::unify_initial);
        check_edit(&nfa, IntervalNfa::unify_final, Nfa::unify_final);
        check_edit(
            &nfa,
            |nfa| {
                nfa.add_unified_initial();
                nfa.add_unified_final();
            },
            |nfa| {
                nfa.add_unified_initial();
                nfa.add_unified_final();
            },
        );
        check_edit(
            &nfa,
            |nfa| {
                nfa.trim();
            },
            |nfa| {
                nfa.trim();
            },
        );
        check_edit(
            &nfa,
            |nfa| *nfa = nfa.trimmed_between(&other.initial, &nfa.finals).0,
            |nfa| *nfa = nfa.trimmed_between(&other.initial, &nfa.finals).0,
        );
        check_edit(
            &nfa,
            |nfa| *nfa = nfa.reverted(),
            |nfa| *nfa = nfa.reverted(),
        );

        let mut expected = nfa.to_nfa().one_letter_automaton(key.start());

        for t in expected.delta.clone().transitions() {
            for symbol in key.symbols() {
                expected.delta.insert(t.source, symbol, t.target);
            }
        }

        check_equal(&nfa.one_letter_automaton(key), &expected);
    }
}

#[test]
fn symbols_and_lengths_of_words() {
    for seed in 0..500 {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let expanded = nfa.to_nfa();
        let accepted = nfa.accepted_symbols();
        assert!(
            accepted
                .iter()
                .flat_map(|symbols| symbols.symbols())
                .eq(expanded.accepted_symbols().iter().copied())
        );
        assert_eq!(nfa.word_lengths(), expanded.word_lengths());
        assert_eq!(
            nfa.accepts_only_empty_word(),
            expanded.accepts_only_empty_word()
        );
    }
}

#[test]
fn reductions() {
    for seed in 0..500 {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let expanded = nfa.to_nfa();

        for direction in [Direction::Forward, Direction::Backward] {
            check_merged(
                &nfa.reduce_by_simulation(direction),
                &expanded.reduce_by_simulation(direction),
            );
        }

        check_merged(
            &nfa.reduce_by_bisimulation(),
            &expanded.reduce_by_bisimulation(),
        );
    }
}

#[test]
fn inserted_words() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);

    for _ in 0..500 {
        let nfa = random_nfa(&mut rng);
        let [source, target] = [(); 2].map(|()| nth_state(rng.random_range(0..9)));
        let word = (0..rng.random_range(1..5))
            .map(|_| random_symbol(&mut rng))
            .collect::<Word>();

        check_edit(
            &nfa,
            |nfa| nfa.insert_word(source, &word, target).unwrap(),
            |nfa| nfa.insert_word(source, &word, target).unwrap(),
        );
        check_equal(&IntervalNfa::from_word(&word), &Nfa::from_word(&word));
        assert_eq!(nfa.clone().insert_word(source, b"", target), Err(EmptyWord));
    }
}

#[test]
fn read_words() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(4);
    let words = all_words(&[1, 4, u32::MAX - 1, u32::MAX].map(Symbol::new), 3);

    for _ in 0..200 {
        let nfa = random_nfa(&mut rng);
        let expanded = nfa.to_nfa();

        for word in &words {
            for epsilon in [Epsilon::Symbol, Epsilon::Nothing] {
                assert_eq!(
                    nfa.accepts_with(word, epsilon),
                    expanded.accepts_with(word, epsilon)
                );
                assert_eq!(
                    nfa.read_word_with(word, epsilon),
                    expanded.read_word_with(word, epsilon)
                );
                assert_eq!(
                    nfa.accepts_prefix_with(word, epsilon),
                    expanded.accepts_prefix_with(word, epsilon)
                );
            }

            assert_eq!(
                nfa.read_word_deterministic(word),
                expanded.read_word_deterministic(word)
            );
        }

        let epsilons = [random_symbol(&mut rng), random_symbol(&mut rng)];
        let states = nfa
            .states()
            .filter(|_| rng.random_bool(0.4))
            .collect::<Vec<_>>();

        assert_eq!(
            nfa.epsilon_closure(&states, &epsilons),
            expanded.epsilon_closure(&states, &epsilons)
        );
        assert_eq!(
            nfa.post(&states, epsilons[0]),
            expanded.post(&states, epsilons[0])
        );
    }
}

#[test]
fn found_words() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(5);

    for _ in 0..3000 {
        let nfa = random_nfa(&mut rng);
        let expanded = nfa.to_nfa();
        let first_epsilon = random_symbol(&mut rng);

        for epsilon in [Epsilon::Symbol, Epsilon::NothingFrom(first_epsilon)] {
            assert_eq!(
                nfa.find_accepted_word_with(epsilon),
                expanded.find_accepted_word_with(epsilon)
            );
            assert_eq!(
                nfa.find_shortest_word_with(epsilon),
                expanded.find_shortest_word_with(epsilon),
                "{nfa:?} {epsilon:?}"
            );
        }

        let distances = nfa.distances_to_final();
        let distances = distances.as_slice();

        for state in nfa.states() {
            let run = nfa.find_shortest_run_from(state, distances);
            assert_eq!(run, expanded.find_shortest_run_from(state, distances));

            if let Some(run) = run {
                assert_eq!(
                    nfa.word_for_path(&run.path),
                    expanded.word_for_path(&run.path)
                );
            }
        }
    }
}

#[test]
fn properties() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(6);
    let mut num_complete = 0;

    for _ in 0..5000 {
        let nfa = random_nfa(&mut rng);
        let expanded = nfa.to_nfa();
        let set = random_set(&mut rng);
        let symbols = symbols_of(&set);

        assert_eq!(nfa.is_flat(), expanded.is_flat(), "{nfa:?}");
        assert_eq!(nfa.is_acyclic(), expanded.is_acyclic());
        assert_eq!(nfa.is_deterministic(), expanded.is_deterministic());
        assert_eq!(symbols_of(&nfa.used_symbols()), expanded.delta.used_keys());

        let is_complete = nfa.is_complete(&set);
        assert_eq!(
            is_complete,
            expanded.is_complete(&symbols),
            "{nfa:?} {set:?}"
        );
        num_complete += usize::from(is_complete == Ok(true));

        let sink = rng
            .random_bool(0.5)
            .then(|| nth_state(rng.random_range(0..9)));

        check_edit(
            &nfa,
            |nfa| {
                nfa.make_complete(&set, sink);
            },
            |nfa| {
                nfa.make_complete(&symbols, sink);
            },
        );
        assert_eq!(
            nfa.clone().make_complete(&set, sink),
            nfa.to_nfa().make_complete(&symbols, sink)
        );
        check_edit(
            &nfa,
            |nfa| nfa.complement_deterministic(&set, sink),
            |nfa| nfa.complement_deterministic(&symbols, sink),
        );
    }

    assert!(num_complete > 50);
}

#[test]
fn partitions() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);

    for _ in 0..1000 {
        let nfa = random_nfa(&mut rng);
        let set = random_set(&mut rng);
        let intervals = nfa.delta.used_keys().iter().chain(&*set).copied();
        let partition = intervals.collect::<AlphabetPartition>();

        let classes = (0..partition.num_classes() - 1)
            .map(|number| Symbol::new(u32::try_from(number).unwrap()))
            .chain([Symbol::EPSILON])
            .map(|number| (number, partition.interval(number).unwrap()))
            .collect::<Vec<_>>();

        // The classes have every symbol once, and each interval has all symbols of a class or none.
        let num_symbols = classes
            .iter()
            .map(|(_, class)| class.num_symbols())
            .sum::<u64>();

        assert_eq!(num_symbols, 1 << 32);
        assert!(
            classes
                .array_windows()
                .all(|[(_, lhs), (_, rhs)]| lhs.end() < rhs.start())
        );
        assert_eq!(
            partition.interval(Symbol::new(u32::try_from(classes.len()).unwrap())),
            None
        );

        for &(number, class) in &classes {
            assert_eq!(partition.number(class.start()), number);
            assert_eq!(partition.number(class.end()), number);

            for &key in nfa.delta.used_keys().iter().chain(&*set) {
                assert!(key.intersection(class).is_none_or(|shared| shared == class));
                let is_inside = partition.numbers(key).contains(number);
                assert_eq!(is_inside, key.contains(class.start()));
                assert_eq!(partition.to_symbols([key]).contains(&number), is_inside);
            }
        }

        let numbered = partition.to_nfa(&nfa);
        let converted = partition.from_nfa(&numbered).unwrap();
        check_equal(&converted, &nfa.to_nfa());

        if let Some(word) = numbered.find_accepted_word_with(Epsilon::Symbol) {
            let word = partition.to_word(&word).unwrap();
            assert!(nfa.accepts_with(&word, Epsilon::Symbol));
        }
    }

    let partition = AlphabetPartition::default();
    let unknown = Nfa::from_word([1_u32]);
    assert_eq!(partition.num_classes(), 2);
    assert!(partition.from_nfa(&unknown).is_none());
    assert_eq!(partition.to_word([0_u32, 1_u32]), None);

    // A partition for other intervals reads more symbols.
    let mut nfa = IntervalNfa::new();
    let [p, q] = [0, 1].map(State::from);
    nfa.delta.insert(p, interval(1, 2), p);
    nfa.delta.insert(p, interval(4, 5), q);
    let numbered = partition.to_nfa(&nfa);
    assert_eq!(numbered.delta[p].targets(0_u32), [p, q]);
    assert_eq!(numbered.delta[p].len(), 1);
}

#[test]
fn joined_symbols() {
    let [p, q] = [0, 1].map(State::from);
    let mut nfa = Nfa::new();
    nfa.delta.insert(p, 1_u32, q);
    nfa.delta.insert(p, 2_u32, q);

    let nfa = IntervalNfa::from(&nfa);
    assert_eq!(nfa.delta[p].len(), 1);
    assert_eq!(nfa.delta[p].targets(2_u32), [q]);
}

#[test]
fn decoded_utf8() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(8);
    let ranges = [
        (0, 0x7F),
        (0xC2, 0xDF),
        (0x80, 0xBF),
        (0xE1, 0xE2),
        (0xFF, 0xFF),
        (u32::MAX, u32::MAX),
    ];
    let mut num_decoded = 0;

    for _ in 0..2000 {
        let mut nfa = IntervalNfa::with_states(4);
        nfa.initial.insert(0);
        nfa.finals.insert(3);

        for _ in 0..rng.random_range(0..6) {
            let (first, last) = ranges[rng.random_range(0..ranges.len())];
            let start = rng.random_range(first..=last);
            let end = rng.random_range(start..=last);
            let [source, target] = [(); 2].map(|()| nth_state(rng.random_range(0..4)));
            nfa.delta.insert(source, interval(start, end), target);
        }

        let decoded = nfa.decode_utf8();
        let expected = nfa.to_nfa().decode_utf8();
        assert_eq!(decoded.is_ok(), expected.is_ok());

        if let (Ok(decoded), Ok(expected)) = (decoded, expected) {
            num_decoded += usize::from(!decoded.delta.is_empty());
            check_equal(&decoded, &expected);
        }
    }

    assert!(num_decoded > 100);

    let mut nfa = IntervalNfa::new();
    let state = State::from(0);
    nfa.delta.insert(state, interval(97, 256), state);
    let symbol = Symbol::new(256);
    assert_eq!(
        nfa.decode_utf8().unwrap_err(),
        DecodeError::Symbol { state, symbol }
    );
}

#[test]
fn graphs() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(10);

    for _ in 0..500 {
        let mut nfa = random_nfa(&mut rng);
        let transitions = nfa.delta.transitions();
        // The name of `DONT_CARE` is its number in an automaton over intervals.
        let mut ordinary = transitions
            .filter(|t| !t.symbol.contains(Symbol::DONT_CARE))
            .collect::<Delta<_>>();

        ordinary.allocate(nfa.num_states());
        nfa.delta = ordinary;

        for max_label_len in [None, Some(0), Some(3)] {
            let options = DotOptions {
                uses_intervals: true,
                max_label_len,
            };
            let [mut dot, mut expected] = [String::new(), String::new()];
            nfa.write_dot(&Numbers, options, &mut dot).unwrap();
            nfa.to_nfa()
                .write_dot(&Numbers, options, &mut expected)
                .unwrap();

            assert_eq!(dot, expected);
        }
    }

    let [p, q] = [0, 1].map(State::from);
    let mut nfa = IntervalNfa::new();
    nfa.delta.insert(p, interval(1, 1), p);
    nfa.delta.insert(p, interval(1, 2), q);
    nfa.delta.insert(p, interval(4, u32::MAX - 1), q);
    nfa.delta.insert(p, interval(u32::MAX - 1, u32::MAX - 1), p);
    nfa.delta.insert(p, Interval::EPSILON, q);

    let mut dot = String::new();
    nfa.write_dot(&Numbers, DotOptions::default(), &mut dot)
        .unwrap();

    assert!(dot.contains("0 -> 0 [label=\"1,4294967294\"];"), "{dot}");
    assert!(
        dot.contains("0 -> 1 [label=\"[1-2],[4-4294967294],<eps>\"];"),
        "{dot}"
    );
}

/// A random automaton with many transitions between its only initial state and the only final one, which differ.
fn random_dense_nfa(rng: &mut Xoshiro256PlusPlus) -> IntervalNfa {
    let num_states = rng.random_range(2..6);
    let mut nfa = IntervalNfa::with_states(num_states);

    for _ in 0..rng.random_range(num_states..4 * num_states) {
        let [source, target] = [(); 2].map(|()| nth_state(rng.random_range(0..num_states)));
        nfa.delta.insert(source, random_interval(rng), target);
    }

    nfa.initial.insert(0);
    nfa.finals.insert(nth_state(num_states - 1));

    nfa
}

fn random_epsilon(rng: &mut Xoshiro256PlusPlus) -> Epsilon {
    match rng.random_range(0..5) {
        0 => Epsilon::Symbol,
        1 => Epsilon::Nothing,
        _ => Epsilon::NothingFrom(random_symbol(rng)),
    }
}

#[test]
fn products() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let mut num_words = 0;

    for _ in 0..1500 {
        let random = if rng.random_bool(0.5) {
            random_nfa
        } else {
            random_dense_nfa
        };

        let [left, right] = [(); 2].map(|()| random(&mut rng));
        let epsilon = random_epsilon(&mut rng);
        let [left_symbols, right_symbols] = [&left, &right].map(IntervalNfa::to_nfa);
        let is_final = |left: State, right: State| (left.index() + right.index()).is_multiple_of(3);

        let product = left.product_with(&right, epsilon, is_final);
        let expected = left_symbols.product_with(&right_symbols, epsilon, is_final);
        check_named(
            &product.automaton,
            &product.pairs,
            &expected.automaton,
            &expected.pairs,
        );

        let intersection = left.intersection_with(&right, epsilon);
        let expected = left_symbols.intersection_with(&right_symbols, epsilon);
        check_named(
            &intersection.automaton,
            &intersection.pairs,
            &expected.automaton,
            &expected.pairs,
        );

        let word = left.find_common_word_with(&right, epsilon);
        let are_disjoint = left_symbols.is_disjoint_from_with(&right_symbols, epsilon);
        assert_eq!(word.is_none(), are_disjoint);
        assert_eq!(left.is_disjoint_from_with(&right, epsilon), are_disjoint);

        if let Some(word) = word {
            assert!(naive::accepts(&left_symbols, &word, epsilon));
            assert!(naive::accepts(&right_symbols, &word, epsilon));
            num_words += usize::from(!word.is_empty());
        }
    }

    assert!(num_words > 50, "{num_words} words");
}

/// The options of a determinization over the intervals of `symbols`.
fn classical(symbols: Option<&IntervalSet>) -> Determinization<'_, Interval> {
    Determinization {
        construction: SubsetConstruction::Classical,
        symbols: symbols.map(|symbols| &**symbols),
        ..Determinization::default()
    }
}

#[test]
fn determinization() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let mut num_smaller = 0;

    for _ in 0..1000 {
        let nfa = random_nfa(&mut rng);
        let symbols = rng.random_bool(0.5).then(|| random_set(&mut rng));
        let expanded = nfa.to_nfa();
        let expanded_symbols = symbols.as_ref().map(symbols_of);

        let epsilon = random_epsilon(&mut rng);
        let options = Determinization {
            epsilon,
            ..classical(symbols.as_ref())
        };

        let expected = Determinization {
            construction: SubsetConstruction::Classical,
            reduction: None,
            symbols: expanded_symbols.as_deref(),
            epsilon,
        };

        let (expected_dfa, expected_subsets) = expanded.determinize_with_subsets(expected);
        let expected_subsets = expected_subsets.iter().collect::<Vec<_>>();
        let dfa = nfa.determinize_with(options).to_nfa();
        assert_eq!(dfa.is_isomorphic_to(&expected_dfa), Ok(true));

        for construction in [
            SubsetConstruction::Classical,
            SubsetConstruction::FourRussians(BlockSize::try_from(2).unwrap()),
        ] {
            let options = Determinization {
                construction,
                ..options
            };

            let (dfa, subsets) = nfa.determinize_with_subsets(options);
            let subsets = subsets.iter().collect::<Vec<_>>();
            check_named(&dfa, &subsets, &expected_dfa, &expected_subsets);

            for reduction in [SubsetReduction::Bisimulation, SubsetReduction::Simulation] {
                let dfa = nfa.determinize_with(Determinization {
                    reduction: Some(reduction),
                    ..options
                });

                assert!(dfa.is_deterministic());
                assert!(naive::is_same(&dfa.to_nfa(), &expected_dfa));
                assert!(dfa.num_states() <= expected_dfa.num_states());
                num_smaller += usize::from(dfa.num_states() < expected_dfa.num_states());
                check_joined(&dfa);
            }
        }
    }

    assert!(num_smaller > 50, "{num_smaller} automata");
}

/// The parts of the DFA that the callback sees, and the one that is left.
fn check_discovery(nfa: &IntervalNfa, symbols: Option<&IntervalSet>, limit: usize) {
    let symbols = symbols.map(|symbols| &**symbols);
    let (full, subsets) = nfa.determinize_with_subsets(Determinization {
        construction: SubsetConstruction::Classical,
        symbols,
        epsilon: Epsilon::Symbol,
        ..Determinization::default()
    });

    let mut num_calls = 0;
    let mut dfa = nfa.clone();

    nfa.determinize_into(&mut dfa, symbols, |dfa, state, subset| {
        assert_eq!(state.index(), num_calls);
        assert_eq!(dfa.num_states(), num_calls + 1);
        assert_eq!(*subset, subsets[state]);
        assert_eq!(dfa.finals.contains(state), full.finals.contains(state));
        num_calls += 1;

        // Only a single interval leads to the state yet.
        let entering = dfa.delta.transitions_to(state).collect::<Vec<_>>();
        assert_eq!(entering.len(), usize::from(num_calls > 1));

        let mut transitions = full.delta.transitions();
        assert!(
            entering
                .iter()
                .all(|t| transitions.any(|other| other == *t))
        );

        if num_calls == limit {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });

    if nfa.delta.is_empty() {
        assert_eq!((num_calls, dfa.num_states()), (0, 1));
    } else {
        assert_eq!(num_calls, limit.min(full.num_states()));
        assert_eq!(dfa.num_states(), num_calls);
    }

    if num_calls < limit {
        assert!(dfa.is_identical(&full));
    }
}

#[test]
fn discovery() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(5);

    for _ in 0..500 {
        let nfa = random_nfa(&mut rng);
        let symbols = random_set(&mut rng);

        for limit in [1, 2, 4, usize::MAX] {
            check_discovery(&nfa, None, limit);
            check_discovery(&nfa, Some(&symbols), limit);
        }
    }
}

#[test]
fn minimization() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(6);
    let mut num_minimal = 0;

    for _ in 0..1000 {
        let nfa = random_nfa(&mut rng);
        let expanded = nfa.to_nfa();

        let epsilon = random_epsilon(&mut rng);
        let comparison = InclusionOptions {
            epsilon,
            ..InclusionOptions::default()
        };

        for algorithm in [Minimization::Hopcroft, Minimization::Brzozowski] {
            let options = MinimizationOptions { algorithm, epsilon };
            let minimal = nfa.minimize_with(options);
            let expected = expanded.minimize_with(options);
            assert_eq!(minimal.num_states(), expected.num_states());
            assert!(minimal.is_minimal());
            assert!(
                minimal
                    .to_nfa()
                    .is_equivalent_to_with(&expanded, comparison)
            );
        }

        assert_eq!(nfa.is_minimal(), expanded.is_minimal());
        num_minimal += usize::from(nfa.is_minimal());

        match (nfa.minimize_dfa(), expanded.minimize_dfa()) {
            (Ok(minimal), Ok(expected)) => check_merged(&minimal, &expected),
            (result, expected) => assert_eq!(result.err(), expected.err()),
        }
    }

    assert!(num_minimal > 10);
}

#[test]
fn complements() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(7);

    for _ in 0..1000 {
        let nfa = random_nfa(&mut rng);
        let symbols = random_set(&mut rng);

        let epsilon = random_epsilon(&mut rng);
        let letters = symbols_of(&symbols)
            .into_iter()
            .filter(|&symbol| !naive::is_nothing(symbol, epsilon))
            .map(Interval::from)
            .collect::<IntervalSet>();

        for algorithm in [Complementation::Classical, Complementation::Brzozowski] {
            let options = ComplementOptions { algorithm, epsilon };
            let complement = nfa.complement_with(&symbols, options);
            let expected = nfa.to_nfa().complement_with(symbols_of(&symbols), options);
            let owned = nfa.clone().into_complement(&symbols, options);

            assert!(owned.is_identical(&complement));
            assert_eq!(complement.is_complete(&letters), Ok(true));
            assert_eq!(complement.num_states(), expected.num_states());
            assert!(
                complement
                    .to_nfa()
                    .is_equivalent_to_with(&expected, OVER_SYMBOLS)
            );
        }
    }
}

#[test]
fn rejected_words() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(8);
    let mut num_universal = 0;
    let mut num_words = 0;

    for _ in 0..1500 {
        let mut nfa = random_dense_nfa(&mut rng);
        let symbols = random_set(&mut rng);

        // Most sets of states have a final one.
        nfa.finals.extend(
            (0..nfa.num_states())
                .filter(|_| rng.random_bool(0.8))
                .map(nth_state),
        );

        let expanded = nfa.to_nfa();
        let expanded_symbols = symbols_of(&symbols);
        let epsilon = random_epsilon(&mut rng);
        let word = nfa.find_rejected_word_with(&symbols, epsilon);
        assert_eq!(nfa.is_universal_with(&symbols, epsilon), word.is_none());
        num_universal += usize::from(word.is_none() && !symbols.is_empty());
        num_words += usize::from(word.as_ref().is_some_and(|word| word.len() > 1));
        naive::check_rejected_word(&expanded, &expanded_symbols, epsilon, word);

        let word = nfa.find_rejected_word_by_determinization(&symbols);
        naive::check_rejected_word(&expanded, &expanded_symbols, Epsilon::Symbol, word);
    }

    assert!(num_universal > 50, "{num_universal} automata");
    assert!(num_words > 50, "{num_words} words");
}

#[test]
fn inclusion() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(10);
    let mut num_included = 0;
    let mut num_words = 0;

    for _ in 0..1500 {
        let left = random_dense_nfa(&mut rng);
        let mut right = random_dense_nfa(&mut rng);

        if rng.random_bool(0.5) {
            right.unite(left.clone());
        }

        let [left_symbols, right_symbols] = [&left, &right].map(IntervalNfa::to_nfa);

        for algorithm in [
            InclusionAlgorithm::Antichains,
            InclusionAlgorithm::Congruence,
        ] {
            let epsilon = random_epsilon(&mut rng);
            let options = InclusionOptions { algorithm, epsilon };
            let nfas = [&left_symbols, &right_symbols];

            let run = left.find_run_not_in_with(&right, options);
            let is_included = left_symbols.is_included_in_with(&right_symbols, options);
            assert_eq!(run.is_none(), is_included);
            assert_eq!(left.is_included_in_with(&right, options), is_included);
            num_included += usize::from(is_included);

            if let Some(run) = run {
                check_distinguishing_run(&run, nfas, epsilon);
                num_words += usize::from(run.word.len() > 1);
            }

            let are_equivalent = left_symbols.is_equivalent_to_with(&right_symbols, options);
            assert_eq!(left.is_equivalent_to_with(&right, options), are_equivalent);

            match left.find_distinguishing_run_with(&right, options) {
                None => assert!(are_equivalent),
                Some(Distinction::OnlyFirst(run)) => check_distinguishing_run(&run, nfas, epsilon),
                Some(Distinction::OnlySecond(run)) => {
                    let [left, right] = nfas;
                    check_distinguishing_run(&run, [right, left], epsilon);
                }
            }
        }
    }

    assert!(num_included > 100, "{num_included} inclusions");
    assert!(num_words > 50, "{num_words} words");
}

#[test]
fn adjacent_markers() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(12);

    for _ in 0..1500 {
        let nfa = random_dense_nfa(&mut rng);
        let mut markers = Vec::new();

        for _ in 0..rng.random_range(0..4) {
            let marker = random_symbol(&mut rng);

            if !markers.contains(&marker) {
                markers.push(marker);
            }
        }

        let ordered = nfa.order_adjacent_markers(&markers);
        let expected = nfa.to_nfa().order_adjacent_markers(&markers);
        assert_eq!(ordered.useful_states().len(), ordered.num_states());
        assert!(naive::is_same(&ordered.to_nfa(), &expected));
        check_joined(&ordered);
    }
}

#[test]
fn identical_successors() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(13);
    let mut num_merged = 0;

    for _ in 0..1500 {
        let mut nfa = random_dense_nfa(&mut rng);
        nfa.unite(nfa.clone());
        nfa.unite(random_nfa(&mut rng));

        let keys = nfa
            .states()
            .map(|_| rng.random_bool(0.2))
            .collect::<Vec<_>>();

        let classes = nfa.identical_successor_classes(&keys);
        num_merged += usize::from(classes.num_new_states() < nfa.num_states());

        let expected = nfa.to_nfa().identical_successor_classes(&keys);
        let [classes, expected] =
            [classes, expected].map(|classes| BTreeSet::from_iter(merged_states(&classes)));

        assert_eq!(classes, expected);
    }

    assert!(num_merged > 50, "{num_merged} automata");
}

#[test]
fn neighbouring_intervals() {
    // States 2 and 3 are alike, so the two intervals of state 1 lead to the same class, as the one of state 0 does.
    let nfa = IntervalNfa {
        delta: [
            (0, interval(0, 3), 2),
            (1, interval(0, 1), 2),
            (1, interval(2, 3), 3),
        ]
        .into(),
        initial: [0, 1].into(),
        finals: [2, 3].into(),
    };

    let is_final = nfa.states().map(|state| nfa.finals.contains(state));
    let classes = merged_states(&nfa.identical_successor_classes(is_final));
    let expected = [[0, 1], [2, 3]].map(|states| states.map(State::from).to_vec());
    assert_eq!(BTreeSet::from_iter(classes), BTreeSet::from(expected));
}
