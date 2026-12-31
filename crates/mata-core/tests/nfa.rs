//! The type of automata: edits, isomorphism, limits of the operations and traits of the standard library.

use std::collections::BTreeSet;

use mata_core::nfa::{
    DecodeError, Determinization, Direction, EmptyWord, Epsilon, Frontier, NotDeterministic,
    Product, ResidualConstruction, ResidualOptions, SubsetConstruction, Words,
};
use mata_core::nft::{NftWords, TapeWords};
use mata_core::{
    Alphabet, Automaton, IntervalNfa, IntervalNft, IntervalSet, Key, LimitExceeded, Limits, Nfa,
    Nft, SparseSet, State, StateSet, Symbol, Transition,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};

use crate::determinize::exponential;
use crate::intervals::{random_nfa, random_set};
use crate::naive::{self, common_sets};
use crate::random::{self, SYMBOLS};
use crate::{interval, nth_state};

const SEEDS: u64 = 300;

const WITH_EPSILON: [Symbol; 3] = [Symbol::new(0), Symbol::new(1), Symbol::EPSILON];

#[test]
fn new_words() {
    let mut nfa = Nfa::with_states(1);
    let [source, target] = [0, 1].map(State::from);
    let [a, b, c] = [0, 1, 2].map(Symbol::new);

    assert_eq!(nfa.insert_word(source, b"", target), Err(EmptyWord));
    assert_eq!(nfa.num_states(), 1);

    nfa.insert_word(source, [a, b, c], target).unwrap();
    assert_eq!(nfa.num_states(), 4);
    assert_eq!(nfa.delta.num_transitions(), 3);

    nfa.initial.insert(source);
    nfa.finals.insert(target);
    assert!(nfa.words().eq([[a, b, c]]));

    nfa.insert_word(source, [a], source).unwrap();
    assert_eq!(nfa.num_states(), 4);
    assert_eq!(nfa.delta.num_transitions(), 4);
    assert!(nfa.delta.contains(source, a, source));
}

#[test]
fn words_and_symbols() {
    let [a, b] = [3, 5].map(Symbol::new);

    let word = Nfa::from_word([b, a, b]);
    let transitions = word.delta.transitions().collect::<Vec<_>>();
    assert_eq!(*word.initial, [State::from(0)]);
    assert_eq!(*word.finals, [State::from(3)]);
    assert_eq!(transitions.len(), 3);

    for (index, (transition, symbol)) in transitions.iter().zip([b, a, b]).enumerate() {
        assert_eq!(transition.source.index(), index);
        assert_eq!(transition.symbol, symbol);
        assert_eq!(transition.target.index(), index + 1);
    }

    let empty = Nfa::from_word(b"");
    assert!(empty.is_identical(&Nfa::universal(b"")));
    assert_eq!(empty.num_states(), 1);

    let all = Nfa::universal([b, a]);
    let loops = all.delta.transitions().map(|transition| transition.symbol);
    assert_eq!(loops.collect::<BTreeSet<_>>(), BTreeSet::from([a, b]));
    assert_eq!(all.initial, all.finals);
    assert!(Nfa::sigma_star([b, a]).is_identical(&all));
}

#[test]
fn words_to_new_states() {
    let [a, b] = [0, 1].map(Symbol::new);
    let [start, unknown] = [0, 3].map(State::from);

    for word in [vec![a], vec![a, b, b]] {
        for source in [start, unknown] {
            let mut nfa = Nfa::with_states(1);
            assert_eq!(nfa.add_word(source, b""), Err(EmptyWord));
            assert_eq!(nfa.num_states(), 1);

            // The states up to `source` come first.
            let end = nfa.add_word(source, &word).unwrap();
            assert!(end > source);
            assert_eq!(nfa.num_states(), source.index() + 1 + word.len());
            assert_eq!(nfa.delta.num_transitions(), word.len());

            nfa.initial.insert(source);
            nfa.finals.insert(end);
            assert!(nfa.words().eq([word.clone()]));
        }
    }
}

#[test]
fn unified_states() {
    let words = naive::all_words(&WITH_EPSILON, 4);

    for nfa in random::nfas_with_epsilon(SEEDS) {
        let new = nth_state(nfa.num_states());
        let mut initial = nfa.clone();
        assert_eq!(initial.add_unified_initial(), new);
        assert_eq!(*initial.initial, [new]);

        let mut finals = nfa.clone();
        assert_eq!(finals.add_unified_final(), new);
        assert_eq!(*finals.finals, [new]);

        for word in &words {
            let is_accepted = naive::accepts(&nfa, word, Epsilon::Symbol);
            assert_eq!(naive::accepts(&initial, word, Epsilon::Symbol), is_accepted);
            assert_eq!(naive::accepts(&finals, word, Epsilon::Symbol), is_accepted);
        }

        // One state stays as it is, and so does none.
        let mut unified = nfa.clone();
        unified.unify_initial();

        let expected = if nfa.initial.len() > 1 {
            &initial
        } else {
            &nfa
        };

        assert!(unified.is_identical(expected));

        let mut unified = nfa.clone();
        unified.unify_final();
        let expected = if nfa.finals.len() > 1 { &finals } else { &nfa };
        assert!(unified.is_identical(expected));
    }
}

#[test]
fn one_letter() {
    let letter = Symbol::new(9);

    for nfa in random::nfas_with_epsilon(SEEDS) {
        let expected = nfa
            .delta
            .transitions()
            .map(|t| (t.source, letter, t.target).into())
            .collect::<BTreeSet<_>>();

        let one_letter = nfa.one_letter_automaton(letter);
        assert!(one_letter.delta.transitions().eq(expected));
        assert_eq!(one_letter.num_states(), nfa.num_states());
        assert_eq!(one_letter.initial, nfa.initial);
        assert_eq!(one_letter.finals, nfa.finals);
    }
}

#[test]
fn trimmed_copy() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let mut expected = nfa.clone();
        let expected_renaming = expected.trim();
        let (trimmed, renaming) = nfa.trimmed_between(&nfa.initial, &nfa.finals);
        assert!(trimmed.is_identical(&expected));
        assert_eq!(trimmed.num_states(), expected.num_states());
        assert_eq!(renaming, expected_renaming);

        let mut other = nfa.clone();
        other.initial = SparseSet::from([State::from(0)]);
        other.finals = nfa.states().collect();
        let (trimmed, renaming) = nfa.trimmed_between(&other.initial, &other.finals);
        assert_eq!(renaming, other.trim());
        assert!(trimmed.is_identical(&other));
    }
}

#[test]
fn renamings_after_another() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let (mut reduced, merged) = nfa.reduce_by_simulation(Direction::Forward);
        assert!(merged.new_states().all(|state| state.is_some()));

        let trimmed = reduced.trim();
        let renaming = merged.then(&trimmed).expect("nothing changed in between");

        let one_by_one = nfa
            .states()
            .map(|state| merged.get(state).and_then(|state| trimmed.get(state)));

        assert!(renaming.new_states().eq(one_by_one));
        assert_eq!(renaming.num_new_states(), reduced.num_states());

        let numbers = renaming.representatives().map(|state| renaming.get(state));
        assert!(numbers.eq(reduced.states().map(Some)));

        // A renaming of an automaton with one state more.
        reduced.add_state();
        assert_eq!(renaming.then(&reduced.trim()), None);
    }
}

#[test]
fn flat() {
    let mut num_flat = 0;

    for nfa in random::nfas_with_epsilon(SEEDS) {
        let mut is_flat = true;
        let reachable = nfa.reachable_states();

        for state in &reachable {
            let num_inside = nfa.delta[state]
                .successors()
                .filter(|&target| nfa.reachable_from([target]).contains(state))
                .count();

            is_flat &= num_inside <= 1;
        }

        assert_eq!(nfa.is_flat(), is_flat);
        num_flat += u32::from(is_flat);
    }

    assert!((50..250).contains(&num_flat));
}

/// Whether every state is together with only one of the other automaton after all words that lead to it.
fn is_isomorphic(left: &Nfa, right: &Nfa) -> bool {
    let nfas = [left, right];
    let pairs = common_sets(nfas, [nfas.map(naive::initial)], &SYMBOLS);

    let is_same = pairs.iter().all(|[a, b]| {
        a.is_empty() == b.is_empty()
            && naive::is_accepting(left, a) == naive::is_accepting(right, b)
    });

    let has_one_partner = |side: usize| {
        let sets = pairs.iter().map(|pair| &pair[side]);
        sets.collect::<BTreeSet<_>>().len() == pairs.len()
    };

    is_same && has_one_partner(0) && has_one_partner(1)
}

/// The automaton with other numbers of the states, one of which is new and out of reach.
fn renumbered(rng: &mut Xoshiro256PlusPlus, nfa: &Nfa) -> Nfa {
    let mut numbers = (0..=nfa.num_states()).map(nth_state).collect::<Vec<_>>();
    numbers.shuffle(rng);

    let mut result = Nfa::with_states(numbers.len());
    result
        .initial
        .extend(nfa.initial.iter().map(|&q| numbers[q]));

    result.finals.extend(nfa.finals.iter().map(|&q| numbers[q]));
    result
        .delta
        .extend(nfa.delta.transitions().map(|transition| Transition {
            source: numbers[transition.source],
            target: numbers[transition.target],
            ..transition
        }));

    result
}

/// Leads one transition to another state, if there are transitions.
fn redirect(rng: &mut Xoshiro256PlusPlus, dfa: &mut Nfa, target: State) {
    let transitions = dfa.delta.transitions().collect::<Vec<_>>();

    if let Some(&transition) = transitions.get(rng.random_range(0..=transitions.len())) {
        let Transition { source, symbol, .. } = transition;
        dfa.delta.remove(source, symbol, transition.target);
        dfa.delta.insert(source, symbol, target);
    }
}

/// Gives one transition another symbol, under which its state has none, if there is such a transition.
fn change_symbol(rng: &mut Xoshiro256PlusPlus, dfa: &mut Nfa) {
    let transitions = dfa.delta.transitions().collect::<Vec<_>>();

    if let Some(&transition) = transitions.choose(rng) {
        let Transition { source, target, .. } = transition;
        let post = &dfa.delta[source];
        let free = SYMBOLS
            .iter()
            .find(|&&symbol| post.targets(symbol).is_empty());

        if let Some(&symbol) = free {
            dfa.delta.remove(source, transition.symbol, target);
            dfa.delta.insert(source, symbol, target);
        }
    }
}

#[test]
fn isomorphic_dfas() {
    let mut num_same = 0;

    for seed in 0..1000 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let dfa = random::dfa(&mut rng, false);
        let copy = renumbered(&mut rng, &dfa);
        assert_eq!(dfa.is_isomorphic_to(&copy), Ok(true));

        let mut changed = copy.clone();
        let state = random::state(&mut rng, copy.num_states());

        match seed % 4 {
            0 => redirect(&mut rng, &mut changed, state),
            1 => change_symbol(&mut rng, &mut changed),
            2 => {
                if !changed.finals.remove(state) {
                    changed.finals.insert(state);
                }
            }
            _ => {
                // Two states with the same transitions.
                let twin = changed.add_state();
                let moves = copy.delta[state].moves();
                let transitions = moves.map(|(symbol, target)| (twin, symbol, target));
                changed.delta.extend(transitions);
                redirect(&mut rng, &mut changed, twin);
            }
        }

        let expected = is_isomorphic(&dfa, &changed);
        assert_eq!(dfa.is_isomorphic_to(&changed), Ok(expected));
        assert_eq!(changed.is_isomorphic_to(&dfa), Ok(expected));

        let [left, right] = [&dfa, &changed].map(IntervalNfa::from);
        assert_eq!(left.is_isomorphic_to(&right), Ok(expected));

        num_same += usize::from(expected);
    }

    assert!((200..800).contains(&num_same));
}

#[test]
fn several_runs_of_one_word() {
    let dfa = Nfa::from_word(b"a");
    let without_initial = Nfa::new();
    let mut two_targets = dfa.clone();
    let [p, q] = [0, 1].map(State::from);
    two_targets.delta.insert(p, b'a', p);
    let mut two_initial = dfa.clone();
    two_initial.initial.insert(q);

    for nfa in [without_initial, two_targets, two_initial] {
        assert_eq!(nfa.is_isomorphic_to(&dfa), Err(NotDeterministic));
        assert_eq!(dfa.is_isomorphic_to(&nfa), Err(NotDeterministic));
    }
}

/// Checks `within` with limits around the sizes of its result, which is `expected`. On the way, it may build automata
/// that are not larger than `largest`.
#[track_caller]
fn check_limits<K: Key>(
    expected: &Automaton<K>,
    largest: &Automaton<K>,
    within: impl Fn(&Limits) -> Result<Automaton<K>, LimitExceeded>,
) {
    let states = |nfa: &Automaton<K>| nfa.num_states();
    let transitions = |nfa: &Automaton<K>| nfa.delta.num_transitions();

    let max_states = states(expected).max(states(largest));
    let max_transitions = transitions(expected).max(transitions(largest));
    let limits = Limits::new()
        .max_states(max_states)
        .max_transitions(max_transitions);

    for limits in [Limits::new(), limits] {
        assert!(within(&limits).unwrap().is_identical(expected));
    }

    for max_states in 0..states(expected) {
        let limits = Limits::new().max_states(max_states);
        let error = LimitExceeded::States { max_states };
        assert_eq!(within(&limits).err(), Some(error));
    }

    for max_transitions in 0..transitions(expected) {
        let limits = Limits::new().max_transitions(max_transitions);
        let error = LimitExceeded::Transitions { max_transitions };
        assert_eq!(within(&limits).err(), Some(error));
    }
}

#[test]
fn limits_of_random_automata() {
    for (index, [left, right]) in random::pairs(200).enumerate() {
        let dfa = left.determinize();
        check_limits(&dfa, &dfa, |limits| left.determinize_within(limits));
        check_limits(&left.minimize(), &dfa, |limits| {
            left.minimize_within(limits)
        });

        let symbols = &SYMBOLS[..index % 4];
        check_limits(&left.complement(symbols), &dfa, |limits| {
            left.complement_within(symbols, limits)
        });

        let difference = left.difference(&right);
        check_limits(&difference, &difference, |limits| {
            left.difference_within(&right, limits)
        });

        let common = left.intersection(&right).automaton;
        check_limits(&common, &common, |limits| {
            left.intersection_within(&right, limits)
                .map(|product| product.automaton)
        });

        let is_final = |left, right| left == right;
        let product = left.product(&right, is_final).automaton;
        check_limits(&product, &product, |limits| {
            left.product_within(&right, limits, is_final)
                .map(|product| product.automaton)
        });
    }
}

#[test]
fn limits_over_intervals() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..200 {
        let [left, right] = [(); 2].map(|()| random_nfa(&mut rng));
        let symbols = random_set(&mut rng);
        let dfa = left.determinize();

        check_limits(&dfa, &dfa, |limits| left.determinize_within(limits));

        let common = left.intersection(&right).automaton;
        check_limits(&common, &common, |limits| {
            left.intersection_within(&right, limits)
                .map(|product| product.automaton)
        });

        for max_states in 0..12 {
            let limits = Limits::new().max_states(max_states);
            let is_small = |nfa: &IntervalNfa| nfa.num_states() <= max_states;

            for (within, result) in [
                (left.minimize_within(&limits), left.minimize()),
                (
                    left.complement_within(&symbols, &limits),
                    left.complement(&symbols),
                ),
            ] {
                match within {
                    Ok(found) => assert!(found.is_identical(&result) && is_small(&found)),
                    Err(error) => {
                        assert_eq!(error, LimitExceeded::States { max_states });
                        assert!(!is_small(&dfa) || !is_small(&result));
                    }
                }
            }
        }
    }
}

/// Without a limit, each of these would take all memory.
#[test]
fn results_that_blow_up() {
    let nfa = exponential(60, 0);
    let [a, b, _] = SYMBOLS;

    for (limits, error) in [
        (
            Limits::new().max_states(1000),
            LimitExceeded::States { max_states: 1000 },
        ),
        (
            Limits::new().max_transitions(1000),
            LimitExceeded::Transitions {
                max_transitions: 1000,
            },
        ),
    ] {
        assert_eq!(nfa.determinize_within(&limits).err(), Some(error));
        assert_eq!(nfa.minimize_within(&limits).err(), Some(error));
        assert_eq!(nfa.complement_within([a, b], &limits).err(), Some(error));

        let everything = Nfa::universal([a, b]);
        let difference = everything.difference_within(&nfa, &limits);
        assert_eq!(difference.err(), Some(error));

        let intervals = IntervalNfa::from(&nfa);
        assert_eq!(intervals.determinize_within(&limits).err(), Some(error));
        assert_eq!(intervals.minimize_within(&limits).err(), Some(error));
    }
}

/// The largest limits are those that an automaton has anyway.
#[test]
fn largest_limits() {
    let largest = Limits::new()
        .max_states(usize::MAX)
        .max_transitions(usize::MAX);

    assert_eq!(largest, Limits::new());
}

#[test]
fn many_pairs_of_states() {
    const NUM_STATES: usize = 100_000;

    // One transition of the product leads to all pairs of states.
    let mut fan = Nfa::with_states(NUM_STATES);
    let first = State::from(0);
    let transitions = fan.states().map(|target| (first, SYMBOLS[0], target));

    fan.delta.extend(transitions.collect::<Vec<_>>());
    fan.initial.insert(first);
    fan.finals.extend(fan.states());

    let mut all_initial = fan.clone();
    all_initial.initial.extend(fan.states());

    for nfa in [fan, all_initial] {
        let limits = Limits::new().max_states(1000);
        let error = LimitExceeded::States { max_states: 1000 };
        let product = nfa.intersection_within(&nfa, &limits);
        assert_eq!(product.err(), Some(error));
    }
}

/// One path for all sequences of four bytes.
#[test]
fn limits_of_code_points() {
    let mut nfa = Nfa::new();
    let symbols = |bytes: std::ops::Range<u32>| bytes.map(Symbol::new);

    for symbol in symbols(0xF0..0xF5) {
        nfa.delta.insert(0, symbol, 1);
    }

    for index in 1..4 {
        for symbol in symbols(0x80..0xC0) {
            let [source, target] = [index, index + 1].map(State::from);
            nfa.delta.insert(source, symbol, target);
        }
    }

    nfa.initial.insert(0);
    nfa.finals.insert(4);

    let num_code_points = 0x10_0000;
    let limits = Limits::new().max_transitions(num_code_points);
    let decoded = nfa.decode_utf8_within(&limits).unwrap();
    assert_eq!(decoded.delta.num_transitions(), num_code_points);

    let intervals = IntervalNfa::from(&nfa);
    let decoded = intervals.decode_utf8_within(&limits).unwrap();
    assert_eq!(decoded.delta.num_transitions(), 1);

    for max_transitions in [0, 1000, num_code_points - 1] {
        let limits = Limits::new().max_transitions(max_transitions);
        let error = DecodeError::TooLarge(LimitExceeded::Transitions { max_transitions });
        assert_eq!(nfa.decode_utf8_within(&limits).err(), Some(error));
        assert_eq!(intervals.decode_utf8_within(&limits).err(), Some(error));
    }

    let limits = Limits::new().max_states(4);
    let error = DecodeError::TooLarge(LimitExceeded::States { max_states: 4 });
    assert_eq!(nfa.decode_utf8_within(&limits).err(), Some(error));
}

const fn is_send_and_sync<T: Send + Sync>() {}

/// Many threads can read one automaton. This compiles only if it holds.
const _: () = {
    is_send_and_sync::<Nfa>();
    is_send_and_sync::<IntervalNfa>();
    is_send_and_sync::<Nft>();
    is_send_and_sync::<IntervalNft>();
    is_send_and_sync::<Product<Nfa>>();
    is_send_and_sync::<Alphabet>();
    is_send_and_sync::<StateSet>();
    is_send_and_sync::<Frontier>();
    is_send_and_sync::<Words<'_>>();
    is_send_and_sync::<NftWords>();
    is_send_and_sync::<TapeWords<'_>>();
};

#[test]
fn iteration_by_reference() {
    let intervals = [interval(0, 2), interval(5, 9)];
    let set = IntervalSet::from_iter(intervals);
    assert!((&set).into_iter().eq(&intervals));

    for nfa in random::nfas_with_epsilon(50) {
        let mut frontier = Frontier::new();
        frontier.start(&nfa.initial);
        assert!((&frontier).into_iter().eq(&nfa.initial.to_sorted()));

        for post in nfa.delta.posts() {
            for entry in post {
                let mut num_targets = 0;

                for target in entry.targets() {
                    assert!(entry.targets().contains(target));
                    num_targets += 1;
                }

                assert_eq!(num_targets, entry.targets().len());
            }
        }

        let distances = nfa.distances_to_final();
        let expected = nfa.states().map(|state| distances.get(state));
        assert!((&distances).into_iter().eq(expected));

        let (_, renaming) = nfa.trimmed_between(&nfa.initial, &nfa.finals);
        let expected = nfa
            .states()
            .filter_map(|old| Some((old, renaming.get(old)?)));

        assert!((&renaming).into_iter().eq(expected));

        let (dfa, subsets) = nfa.determinize_with_subsets(Determinization::default());
        assert_eq!(subsets.iter().len(), dfa.num_states());
        assert!(
            (&subsets)
                .into_iter()
                .eq(dfa.states().map(|state| &subsets[state]))
        );
    }
}

/// Checks that two results have the same language, and that the first one has a target for every key.
#[track_caller]
fn assert_same_with_targets(result: &Nfa, expected: &Nfa) {
    assert!(naive::is_same(result, expected));

    let mut entries = result.delta.posts().iter().flatten();
    assert!(entries.all(|entry| !entry.targets().is_empty()));
}

#[test]
fn keys_without_targets() {
    let rng = &mut Xoshiro256PlusPlus::seed_from_u64(0);

    let mut nfas = || {
        let mut nfa = if rng.random_bool(0.3) {
            random::dfa(rng, false)
        } else {
            random::nfa(rng)
        };

        random::take_targets(rng, &mut nfa.delta);

        let mut expected = nfa.clone();
        expected.delta.drop_empty_entries();

        [nfa, expected]
    };

    let options = [
        Determinization::default(),
        Determinization {
            construction: SubsetConstruction::Classical,
            ..Determinization::default()
        },
        Determinization {
            symbols: Some(&SYMBOLS[..2]),
            ..Determinization::default()
        },
    ];

    for _ in 0..SEEDS {
        let [nfa, expected] = nfas();
        let [other, expected_other] = nfas();
        assert!(naive::is_same(&nfa, &expected));

        for options in options {
            let (dfa, subsets) = nfa.determinize_with_subsets(options);
            let (expected_dfa, expected_subsets) = expected.determinize_with_subsets(options);
            assert_same_with_targets(&dfa, &expected_dfa);
            assert_eq!(
                subsets.iter().collect::<BTreeSet<_>>(),
                expected_subsets.iter().collect::<BTreeSet<_>>()
            );
        }

        for construction in [ResidualConstruction::After, ResidualConstruction::During] {
            let [residual, expected_residual] =
                [&nfa, &expected].map(|nfa| nfa.residual_subset_construction(construction));
            assert_same_with_targets(&residual, &expected_residual);

            for direction in [Direction::Forward, Direction::Backward] {
                let options = ResidualOptions {
                    direction,
                    construction,
                    ..ResidualOptions::default()
                };

                let [residual, expected_residual] =
                    [&nfa, &expected].map(|nfa| nfa.residual_automaton_with(options));
                assert_same_with_targets(&residual, &expected_residual);
            }
        }

        let markers = &SYMBOLS[..2];
        assert_same_with_targets(
            &nfa.order_adjacent_markers(markers),
            &expected.order_adjacent_markers(markers),
        );

        for direction in [Direction::Forward, Direction::Backward] {
            let (reduced, _) = nfa.reduce_by_simulation(direction);
            assert!(naive::is_same(&reduced, &expected));
        }

        let (reduced, _) = nfa.reduce_by_bisimulation();
        assert!(naive::is_same(&reduced, &expected));
        assert!(naive::is_same(&nfa.minimize(), &expected));
        assert!(naive::is_same(&nfa.reverted(), &expected.reverted()));
        assert!(naive::is_same(
            &nfa.complement(SYMBOLS),
            &expected.complement(SYMBOLS)
        ));

        assert_eq!(nfa.is_lang_empty(), expected.is_lang_empty());
        assert_eq!(nfa.is_universal(SYMBOLS), expected.is_universal(SYMBOLS));
        assert!(nfa.words_up_to(3).eq(expected.words_up_to(3)));

        assert_eq!(
            nfa.is_included_in(&other),
            expected.is_included_in(&expected_other)
        );

        for (combined, expected) in [
            (nfa.union(&other), expected.union(&expected_other)),
            (nfa.concat(&other), expected.concat(&expected_other)),
            (nfa.difference(&other), expected.difference(&expected_other)),
            (
                nfa.intersection(&other).automaton,
                expected.intersection(&expected_other).automaton,
            ),
            (
                nfa.left_quotient(&other),
                expected.left_quotient(&expected_other),
            ),
            (
                nfa.right_quotient(&other),
                expected.right_quotient(&expected_other),
            ),
        ] {
            assert!(naive::is_same(&combined, &expected));
        }

        let mut trimmed = nfa;
        trimmed.trim();
        assert!(naive::is_same(&trimmed, &expected));
    }
}

#[test]
fn text() {
    let nfa = Nfa::from_word([Symbol::new(300), Symbol::EPSILON]);
    let lines = nfa.to_string();
    assert_eq!(
        lines.lines().skip(2).collect::<Vec<_>>(),
        ["%Initial q0", "%Final q2", "q0 300 q1", "q1 <eps> q2"]
    );

    let mut alphabet = mata_core::alphabet::Numbers;
    let read = Nfa::parse(&lines, &mut alphabet).unwrap();
    assert!(read.is_identical(&nfa));
    assert_eq!(read.finals.iter().next(), Some(&State::from(2)));
}
