//! Subset constructions with all of their options.

use std::collections::BTreeSet;
use std::ops::ControlFlow;

use mata_core::nfa::{
    BlockSize, ComplementOptions, Complementation, Determinization, Epsilon, SubsetConstruction,
    SubsetReduction, Subsets,
};
use mata_core::{Interval, IntervalSet, Nfa, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};

use crate::intervals::{random_interval, random_nfa, symbols_of};
use crate::naive::{self, States};
use crate::{nth_state, random};

pub(crate) fn transition(nfa: &mut Nfa, source: usize, symbol: u32, target: usize) {
    nfa.delta
        .insert(nth_state(source), symbol, nth_state(target));
}

/// An automaton for the words with a 1 at the position `length` from the end.
///
/// Each of the states after that 1 also leads to `fan` more under the symbol 2, where the words end. The DFA has
/// `2^length` states without such a fan, and one less than twice as many with one.
pub(crate) fn exponential(length: usize, fan: usize) -> Nfa {
    let width = fan + 1;
    let mut nfa = Nfa::new();
    transition(&mut nfa, 0, 0, 0);
    transition(&mut nfa, 0, 1, 0);
    transition(&mut nfa, 0, 1, width);

    for position in 1..=length {
        let state = position * width;

        if position < length {
            transition(&mut nfa, state, 0, state + width);
            transition(&mut nfa, state, 1, state + width);
        }

        for end in 1..width {
            transition(&mut nfa, state, 2, state + end);
        }
    }

    nfa.initial.insert(0);
    nfa.finals.insert(nth_state(length * width));

    nfa
}

/// The symbols of the transitions, and a few others, each with the given chance.
pub(crate) fn some_symbols(nfa: &Nfa, rng: &mut Xoshiro256PlusPlus) -> Vec<Symbol> {
    let mut symbols = nfa.delta.used_keys().to_vec();
    symbols.extend([1, 7, 100].map(Symbol::new));
    symbols.retain(|_| rng.random_ratio(2, 3));
    symbols.sort_unstable();
    symbols.dedup();

    symbols
}

const BLOCK_SIZES: [u32; 8] = [0, 1, 2, 4, 8, 16, 32, 64];

fn four_russians(block_size: u32) -> SubsetConstruction {
    SubsetConstruction::FourRussians(BlockSize::try_from(block_size).unwrap())
}

fn options(construction: SubsetConstruction, symbols: Option<&[Symbol]>) -> Determinization<'_> {
    Determinization {
        construction,
        symbols,
        epsilon: Epsilon::Symbol,
        ..Determinization::default()
    }
}

/// Checks the macrostates of a DFA over `symbols` and its transitions one by one.
fn check_steps(nfa: &Nfa, symbols: &[Symbol], dfa: &Nfa, subsets: &Subsets) {
    assert_eq!(dfa.initial.len(), 1);
    assert_eq!(subsets[dfa.initial[0]], *nfa.initial.to_sorted());
    assert_eq!(dfa.reachable_states().len(), dfa.num_states());

    let different = subsets.iter().collect::<BTreeSet<_>>();
    assert_eq!(different.len(), dfa.num_states());
    assert_eq!(subsets.get(nth_state(dfa.num_states())), None);

    let used = dfa.delta.used_keys();
    assert!(used.iter().all(|symbol| symbols.contains(symbol)));

    for (state, subset) in dfa.states().zip(subsets) {
        let subset = subset.iter().copied().collect::<States>();
        let is_final = naive::is_accepting(nfa, &subset);
        assert_eq!(dfa.finals.contains(state), is_final);

        for &symbol in symbols {
            let next = naive::step(nfa, &subset, symbol);

            match dfa.delta[state].targets(symbol) {
                [] => assert!(next.is_empty()),
                [target] => assert!(next.iter().eq(&subsets[*target])),
                _ => panic!("two targets"),
            }
        }
    }
}

/// Checks the DFA over `symbols`, which has to be the same for the classical construction and for all block sizes.
fn assert_correct(nfa: &Nfa, symbols: Option<&[Symbol]>, block_sizes: &[u32]) {
    let classical = options(SubsetConstruction::Classical, symbols);
    let (dfa, subsets) = nfa.determinize_with_subsets(classical);
    let used = nfa.delta.used_keys();
    check_steps(nfa, symbols.unwrap_or(used), &dfa, &subsets);

    for &block_size in block_sizes {
        let options = options(four_russians(block_size), symbols);
        let (other, other_subsets) = nfa.determinize_with_subsets(options);
        assert!(other.is_identical(&dfa), "block size {block_size}");
        assert_eq!(other_subsets, subsets);
        assert!(nfa.determinize_with(options).is_identical(&dfa));
    }
}

#[test]
fn random_states() {
    let mut num_large = 0;

    for seed in 0..100 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfa = random::grouped_nfa(&mut rng);
        let symbols = some_symbols(&nfa, &mut rng);
        let num_states = nfa.determinize().num_states();

        if num_states < 500 {
            assert_correct(&nfa, None, &BLOCK_SIZES);
            assert_correct(&nfa, Some(&symbols), &BLOCK_SIZES);
            num_large += usize::from(num_states >= 10);
        }
    }

    assert!(num_large > 8, "{num_large}");
}

#[test]
fn empty_automaton() {
    let nfa = Nfa::new();
    assert_correct(&nfa, None, &BLOCK_SIZES);
    assert_eq!(nfa.determinize().num_states(), 1);
}

#[test]
fn no_initial_state() {
    let mut nfa = Nfa::new();
    transition(&mut nfa, 0, 0, 1);
    nfa.finals.insert(1);
    assert_correct(&nfa, None, &BLOCK_SIZES);
}

#[test]
fn largest_symbols() {
    let mut nfa = Nfa::new();

    for symbol in [0, u32::MAX - 64, u32::MAX - 1, u32::MAX] {
        transition(&mut nfa, 0, symbol, 0);
        transition(&mut nfa, 0, symbol, 1);
    }

    nfa.initial.insert(0);
    nfa.finals.insert(1);
    assert_correct(&nfa, None, &BLOCK_SIZES);
}

#[test]
fn deterministic_input() {
    for seed in 0..50 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_states = rng.random_range(1..60);
        let mut dfa = Nfa::with_states(num_states);

        for source in 0..num_states {
            for symbol in 0..4 {
                if rng.random_ratio(2, 3) {
                    transition(&mut dfa, source, symbol, rng.random_range(0..num_states));
                }
            }
        }

        dfa.initial.insert(nth_state(num_states / 2));
        dfa.finals.insert(nth_state(num_states / 3));

        let symbols = some_symbols(&dfa, &mut rng);
        assert_correct(&dfa, None, &[0, 8]);
        assert_correct(&dfa, Some(&symbols), &[0, 8]);
        assert!(dfa.clone().into_dfa(Epsilon::Symbol).is_identical(&dfa));

        // Only the transitions under the other symbols are nondeterministic.
        for target in 0..num_states {
            transition(&mut dfa, 0, 9, target);
        }

        assert_correct(&dfa, Some(&symbols), &[0, 8]);
        assert!(
            dfa.clone()
                .into_dfa(Epsilon::Symbol)
                .is_identical(&dfa.determinize())
        );
    }
}

#[test]
fn many_macrostates() {
    for (length, fan, block_sizes, num_states) in [
        (11, 9, &[0, 1, 8, 64][..], 4_095),
        (13, 20, &[0], 16_383),
        (15, 0, &[0], 32_768),
    ] {
        let nfa = exponential(length, fan);
        assert_eq!(nfa.determinize().num_states(), num_states);

        assert_correct(&nfa, None, block_sizes);
    }
}

/// Many macrostates that no transition leaves come before all others.
#[test]
fn late_renumbering() {
    const NUM_SETS: u32 = 4_200;
    let mut nfa = exponential(15, 9);
    let initial = nfa.num_states();
    nfa.initial = [nth_state(initial)].into_iter().collect();
    transition(&mut nfa, initial, 0, 0);

    for set in 1..NUM_SETS {
        for position in (0..13).filter(|position| set >> position & 1 != 0) {
            transition(&mut nfa, initial, set, initial + 1 + position);
        }
    }

    let (dfa, subsets) = nfa.determinize_with_subsets(options(four_russians(0), None));
    let num_states = 65_535 + NUM_SETS as usize;
    assert_eq!(dfa.num_states(), num_states);

    let classical = options(SubsetConstruction::Classical, None);
    let (expected, expected_subsets) = nfa.determinize_with_subsets(classical);
    assert!(dfa.is_identical(&expected));
    assert_eq!(subsets, expected_subsets);
}

/// The symbols lead to the states in the opposite order of their numbers.
#[test]
fn states_from_last_to_first() {
    let mut nfa = Nfa::new();
    nfa.initial.insert(0);

    for symbol in 0..150 {
        transition(&mut nfa, 0, symbol, 200 - symbol as usize);
    }

    // Both the state 200 alone and the states 150 and 199 together lead to the set of 51 and 200.
    for (source, symbol, target) in [
        (0, 150, 150),
        (0, 150, 199),
        (150, 0, 200),
        (199, 0, 51),
        (200, 0, 51),
        (200, 0, 200),
    ] {
        transition(&mut nfa, source, symbol, target);
    }

    assert_correct(&nfa, None, &BLOCK_SIZES);
}

/// The calls of `discover` for the first `limit` states.
fn check_discovery(
    nfa: &Nfa,
    construction: SubsetConstruction,
    symbols: Option<&[Symbol]>,
    limit: usize,
) {
    let options = options(construction, symbols);
    let (full, subsets) = nfa.determinize_with_subsets(options);
    let mut num_calls = 0;

    let dfa = nfa.determinize_while(options, |dfa, state, subset| {
        assert_eq!(state.index(), num_calls);
        assert_eq!(dfa.num_states(), num_calls + 1);
        assert_eq!(*subset, subsets[state]);
        assert_eq!(dfa.finals.contains(state), full.finals.contains(state));

        // There is only one transition to the state yet.
        assert_eq!(
            dfa.delta.transitions_to(state).count(),
            usize::from(num_calls > 0)
        );
        assert!(
            dfa.delta
                .transitions()
                .all(|t| full.delta.contains(t.source, t.symbol, t.target))
        );
        num_calls += 1;

        if num_calls == limit {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });

    if nfa.delta.is_empty() {
        assert_eq!(num_calls, 0);
        assert_eq!(dfa.num_states(), 1);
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
    let mut num_large = 0;

    for seed in 0..60 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfa = random::grouped_nfa(&mut rng);
        let symbols = some_symbols(&nfa, &mut rng);

        let num_states = nfa.determinize().num_states();

        if num_states > 100 {
            continue;
        }

        num_large += usize::from(num_states >= 10);

        for construction in [
            SubsetConstruction::Classical,
            four_russians(0),
            four_russians(4),
        ] {
            for limit in [1, 2, 5, usize::MAX] {
                check_discovery(&nfa, construction, None, limit);
                check_discovery(&nfa, construction, Some(&symbols), limit);
            }
        }
    }

    assert!(num_large > 5, "{num_large}");
}

#[test]
fn discovery_of_many_macrostates() {
    let nfa = exponential(11, 9);

    for construction in [SubsetConstruction::Classical, four_russians(0)] {
        let options = options(construction, None);
        let (dfa, subsets) = nfa.determinize_with_subsets(options);
        let mut num_calls = 0;

        let while_dfa = nfa.determinize_while(options, |_, state, subset| {
            assert_eq!(*subset, subsets[state]);
            num_calls += 1;

            ControlFlow::Continue(())
        });

        assert_eq!(num_calls, dfa.num_states());
        assert!(while_dfa.is_identical(&dfa));
    }
}

#[test]
fn reused_place() {
    let [first, second] = [3, 4].map(|length| exponential(length, 0));
    let mut dfa = first.determinize();
    let construction = SubsetConstruction::default();
    second.determinize_into(&mut dfa, construction, None, |_, _, _| {
        ControlFlow::Continue(())
    });

    assert!(dfa.is_identical(&second.determinize()));
}

#[test]
fn invalid_block_sizes() {
    for size in [3, 6, 65, 128, u32::MAX] {
        let error = BlockSize::try_from(size).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!(
                "block size must be 0 (automatic) or a power of two between 1 and 64, got {size}"
            )
        );
    }
}

const REDUCTIONS: [SubsetReduction; 3] = [
    SubsetReduction::Bisimulation,
    SubsetReduction::Simulation,
    SubsetReduction::Adaptive,
];

fn constructions() -> [SubsetConstruction; 4] {
    let [one, four, automatic] = [1, 4, 0].map(four_russians);
    [one, four, automatic, SubsetConstruction::Classical]
}

fn reduced(
    nfa: &Nfa,
    reduction: SubsetReduction,
    construction: SubsetConstruction,
    symbols: Option<&[Symbol]>,
) -> (Nfa, Subsets) {
    nfa.determinize_with_subsets(Determinization {
        construction,
        reduction: Some(reduction),
        symbols,
        epsilon: Epsilon::Symbol,
    })
}

fn subset(states: &[State]) -> States {
    states.iter().copied().collect()
}

/// Every state of the DFA accepts the words that its macrostate accepts, and the first one those of the automaton.
fn assert_reduced(nfa: &Nfa, symbols: Option<&[Symbol]>) {
    let used = symbols.unwrap_or(nfa.delta.used_keys());
    let full = nfa.determinize_with(Determinization {
        symbols,
        epsilon: Epsilon::Symbol,
        ..Determinization::default()
    });

    for reduction in REDUCTIONS {
        for construction in constructions() {
            let (dfa, subsets) = reduced(nfa, reduction, construction, symbols);
            assert_eq!(dfa.initial.len(), 1);
            assert!(dfa.delta.has_unique_targets());
            assert!(dfa.num_states() <= full.num_states());
            assert_eq!(subsets.len(), dfa.num_states());

            let different = subsets.iter().collect::<BTreeSet<_>>();
            assert_eq!(different.len(), subsets.len());

            let initial = [subset(&dfa.initial), subset(&nfa.initial)];
            let others = dfa
                .states()
                .map(|state| [subset(&[state]), subset(&subsets[state])]);

            assert!(naive::is_equivalent(
                [&dfa, nfa],
                others.chain([initial]),
                used
            ));
        }
    }
}

#[test]
fn reduction_of_random_states() {
    let mut num_large = 0;

    for seed in 0..100 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfa = random::grouped_nfa(&mut rng);
        let symbols = some_symbols(&nfa, &mut rng);
        let num_states = nfa.determinize().num_states();

        if num_states < 60 {
            assert_reduced(&nfa, None);
            assert_reduced(&nfa, Some(&symbols));
            num_large += usize::from(num_states >= 10);
        }
    }

    assert!(num_large > 5, "{num_large}");
}

#[test]
fn reduction_of_the_empty_language() {
    let mut nfa = Nfa::new();
    assert_reduced(&nfa, None);
    transition(&mut nfa, 0, 0, 1);
    nfa.initial.insert(0);
    assert_reduced(&nfa, None);

    for reduction in REDUCTIONS {
        let (dfa, subsets) = reduced(&nfa, reduction, SubsetConstruction::default(), None);
        assert_eq!(dfa.num_states(), 1);
        assert!(dfa.delta.is_empty() && dfa.finals.is_empty());
        assert_eq!(subsets[0], []);
    }
}

#[test]
fn reduction_with_a_universal_state() {
    let mut nfa = Nfa::new();

    for symbol in 0..2 {
        // The states 1 and 2 accept everything.
        for (source, target) in [(0, 0), (1, 2), (2, 1), (2, 0)] {
            transition(&mut nfa, source, symbol, target);
        }
    }

    transition(&mut nfa, 0, 1, 1);
    nfa.initial.insert(0);
    nfa.finals.extend([1, 2].map(State::from));
    assert_reduced(&nfa, None);

    for reduction in REDUCTIONS {
        for construction in constructions() {
            let (dfa, subsets) = reduced(&nfa, reduction, construction, None);
            assert_eq!(dfa.num_states(), 2);

            // One of the states 1 and 2 stands for both.
            assert!(subsets.iter().all(|subset| subset.len() == 1));
        }
    }
}

#[test]
fn reduction_of_a_simulated_state() {
    let mut nfa = Nfa::new();

    // After the symbol 0, the state 2 can do all that the state 1 can.
    for (source, symbol, target) in [(0, 0, 1), (0, 0, 2), (1, 1, 3), (2, 1, 3), (2, 2, 3)] {
        transition(&mut nfa, source, symbol, target);
    }

    nfa.initial.insert(0);
    nfa.finals.insert(3);
    assert_reduced(&nfa, None);

    for (reduction, expected) in [
        (SubsetReduction::Bisimulation, &[1, 2][..]),
        (SubsetReduction::Simulation, &[2]),
    ] {
        let expected = expected.iter().copied().map(State::from);
        let expected = expected.collect::<Vec<_>>();

        for construction in constructions() {
            let (_, subsets) = reduced(&nfa, reduction, construction, None);
            assert!(subsets.iter().any(|subset| *subset == expected));
        }
    }
}

/// Every state of a group leads to the whole next group, and each one under one symbol more than the one before it.
#[test]
fn simulated_states_of_many_groups() {
    const NUM_GROUPS: usize = 70;
    const GROUP_SIZE: usize = 4;
    let mut nfa = Nfa::new();

    for source in 0..GROUP_SIZE * (NUM_GROUPS - 1) {
        let next_group = (source / GROUP_SIZE + 1) * GROUP_SIZE;

        for symbol in (0_u32..).take(source % GROUP_SIZE + 1) {
            for target in next_group..next_group + GROUP_SIZE {
                transition(&mut nfa, source, symbol, target);
            }
        }
    }

    nfa.initial.extend((0..GROUP_SIZE).map(nth_state));
    nfa.finals.insert(nth_state(GROUP_SIZE * NUM_GROUPS - 1));

    assert_reduced(&nfa, None);

    for construction in constructions() {
        let (_, subsets) = reduced(&nfa, SubsetReduction::Simulation, construction, None);

        // The last state of a group simulates the others.
        let expected = (1..=NUM_GROUPS).map(|group| vec![nth_state(GROUP_SIZE * group - 1)]);
        let subsets = subsets.iter().map(<[State]>::to_vec);
        assert_eq!(BTreeSet::from_iter(subsets), BTreeSet::from_iter(expected));
    }
}

#[test]
fn reduction_of_bisimilar_states() {
    let mut nfa = Nfa::new();

    for (source, symbol, target) in [(0, 0, 1), (0, 1, 2), (1, 0, 3), (2, 0, 4)] {
        transition(&mut nfa, source, symbol, target);
    }

    nfa.initial.insert(0);
    nfa.finals.extend([3, 4].map(State::from));
    assert_reduced(&nfa, None);

    for reduction in REDUCTIONS {
        for construction in constructions() {
            let (dfa, subsets) = reduced(&nfa, reduction, construction, None);
            assert_eq!(dfa.num_states(), 3);
            assert!(subsets.iter().all(|subset| subset.len() == 1));
        }
    }
}

/// For the words with a 1 before `length - 1` more symbols and a 0.
///
/// Two chains read the end of a word. The states of the first one read no 2, and those of the second one simulate them.
fn with_simulated_chains(length: usize) -> Nfa {
    let mut nfa = Nfa::new();
    let last = 2 * length + 1;

    for symbol in 0..3 {
        transition(&mut nfa, 0, symbol, 0);
    }

    for position in 1..length {
        for symbol in 0..2 {
            transition(&mut nfa, position, symbol, position + 1);
        }

        for symbol in 0..3 {
            transition(&mut nfa, length + position, symbol, length + position + 1);
        }
    }

    transition(&mut nfa, 0, 1, 1);
    transition(&mut nfa, 0, 1, length + 1);
    transition(&mut nfa, length, 0, last);
    transition(&mut nfa, 2 * length, 0, last);
    nfa.initial.insert(0);
    nfa.finals.insert(nth_state(last));

    nfa
}

#[test]
fn adaptive_reduction() {
    let num_states = |nfa: &Nfa, reduction, construction| {
        let (dfa, _) = reduced(nfa, reduction, construction, None);
        dfa.num_states()
    };

    for construction in constructions() {
        for (length, chosen) in [
            (4, SubsetReduction::Bisimulation),
            (12, SubsetReduction::Simulation),
        ] {
            let nfa = with_simulated_chains(length);
            let [bisimulation, simulation, adaptive] =
                REDUCTIONS.map(|reduction| num_states(&nfa, reduction, construction));

            assert!(simulation < bisimulation);
            assert_eq!(adaptive, num_states(&nfa, chosen, construction));
        }
    }
}

/// Some symbols, sorted, and the same ones in another order and with repetitions.
fn sorted_and_shuffled(rng: &mut Xoshiro256PlusPlus) -> (Vec<Symbol>, Vec<Symbol>) {
    let mut sorted = [0, 1, 2, 3].map(Symbol::new).to_vec();
    sorted.push(Symbol::EPSILON);
    sorted.retain(|_| rng.random_bool(0.6));

    let mut list = sorted.clone();
    list.extend(sorted.iter().filter(|_| rng.random_bool(0.3)));
    list.shuffle(rng);

    (sorted, list)
}

fn options_over<K>(
    symbols: &[K],
    epsilon: Epsilon,
) -> impl Iterator<Item = Determinization<'_, K>> {
    let reductions = [
        None,
        Some(SubsetReduction::Bisimulation),
        Some(SubsetReduction::Simulation),
    ];

    reductions.into_iter().flat_map(move |reduction| {
        [SubsetConstruction::default(), SubsetConstruction::Classical].map(|construction| {
            Determinization {
                construction,
                reduction,
                symbols: Some(symbols),
                epsilon,
            }
        })
    })
}

#[test]
fn symbols_in_any_order() {
    for seed in 0..500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut nfa = random::nfa(&mut rng);
        let (sorted, list) = sorted_and_shuffled(&mut rng);

        for epsilon in [Epsilon::Symbol, Epsilon::Nothing] {
            let word = nfa.find_rejected_word_with(&list, epsilon);
            naive::check_rejected_word(&nfa, &sorted, epsilon, word);

            for (options, expected) in
                options_over(&list, epsilon).zip(options_over(&sorted, epsilon))
            {
                let dfa = nfa.determinize_with(options);
                assert!(dfa.is_deterministic());
                assert!(naive::is_same(&dfa, &nfa.determinize_with(expected)));
            }

            for algorithm in [Complementation::Classical, Complementation::Brzozowski] {
                let options = ComplementOptions { algorithm, epsilon };
                let expected = nfa.complement_with(&sorted, options);
                assert!(naive::is_same(
                    &nfa.complement_with(&list, options),
                    &expected
                ));

                let complement = nfa.clone().into_complement(&list, options);
                assert!(naive::is_same(&complement, &expected));
            }
        }

        let word = nfa.find_rejected_word_by_determinization(&list);
        naive::check_rejected_word(&nfa, &sorted, Epsilon::Symbol, word);
        assert_eq!(nfa.is_complete(&list), nfa.is_complete(&sorted));

        let mut expected = nfa.clone();
        let sink = expected.make_complete(&sorted, None);
        assert_eq!(nfa.make_complete(&list, None), sink);
        assert!(nfa.is_identical(&expected));
        assert_eq!(nfa.is_complete(&list), nfa.is_complete(&sorted));
    }
}

#[test]
fn union_of_complete_automata() {
    let [a, b] = b"ab".map(Symbol::from);
    let everything = Nfa::universal([a, b]);
    let mut nothing = everything.clone();
    nothing.finals.clear();

    let union = everything.union_det_complete(&nothing, [b, a, b]);
    assert!(naive::is_same(&union.unwrap(), &everything));
}

#[test]
fn intervals_in_any_order() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..500 {
        let nfa = random_nfa(&mut rng);
        let list = (0..rng.random_range(0..5))
            .map(|_| random_interval(&mut rng))
            .collect::<Vec<Interval>>();

        let sorted = list.iter().copied().collect::<IntervalSet>();
        let word = nfa.find_rejected_word_by_determinization(&list);
        naive::check_rejected_word(&nfa.to_nfa(), &symbols_of(&sorted), Epsilon::Symbol, word);

        for epsilon in [Epsilon::Symbol, Epsilon::Nothing] {
            for (options, expected) in
                options_over(&list, epsilon).zip(options_over(&sorted, epsilon))
            {
                let [dfa, expected] =
                    [options, expected].map(|options| nfa.determinize_with(options).to_nfa());

                assert!(dfa.is_deterministic());
                assert!(naive::is_same(&dfa, &expected));
            }
        }
    }
}
