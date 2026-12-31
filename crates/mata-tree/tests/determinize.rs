//! Determinization, and limits on the results of this and of products.

use std::iter;

use mata_core::nfa::Granularity;
use mata_core::{LimitExceeded, Limits, Symbol};
use mata_tree::{Label, Rule, SymbolPair, Ta, TreeAutomaton, TreeTransducer};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::{
    accepts, evaluate, for_random, has_distinct_rules, nth_state, pairs, random_ta,
    random_transducer, trees,
};

#[test]
fn determinization() {
    let trees = trees(4);

    for_random(4, |[automaton]: [_; 1]| {
        let (dfa, subsets) = automaton.determinize_with_subsets();
        assert!(dfa.is_deterministic());
        assert!(has_distinct_rules(&dfa));
        assert_eq!(dfa.num_states(), subsets.len());
        assert_eq!(dfa.alphabet(), automaton.alphabet());

        for tree in &trees {
            let expected = evaluate(&automaton, tree);
            let states = evaluate(&dfa, tree);
            assert_eq!(accepts(&dfa, tree), accepts(&automaton, tree));

            match states.first() {
                Some(&state) => assert!(subsets[state].iter().eq(&expected)),
                None => assert!(expected.is_empty()),
            }
        }

        // Every state is there because some tree gets it.
        let reached = pairs(&dfa, &Ta::new());
        assert_eq!(reached.len(), dfa.num_states());
    });
}

/// The least limits on states and on rules, up to `most`, with which `operation` gives a result, which is `expected`.
fn least_limits(
    operation: impl Fn(&Limits) -> Result<Ta, LimitExceeded>,
    most: [usize; 2],
    expected: &Ta,
) -> [usize; 2] {
    let limits = [Limits::max_states, Limits::max_transitions];

    let least = [0, 1].map(|index| {
        let numbers = (0..=most[index]).collect::<Vec<_>>();
        numbers.partition_point(|&max| operation(&limits[index](Limits::new(), max)).is_err())
    });

    let [max_states, max_transitions] = least;
    let limits = Limits::new()
        .max_states(max_states)
        .max_transitions(max_transitions);

    assert!(operation(&limits).unwrap().is_identical(expected));

    if let Some(max_states) = max_states.checked_sub(1) {
        let error = operation(&limits.clone().max_states(max_states)).err();
        assert_eq!(error, Some(LimitExceeded::States { max_states }));
    }

    if let Some(max_transitions) = max_transitions.checked_sub(1) {
        let error = operation(&limits.max_transitions(max_transitions)).err();
        assert_eq!(error, Some(LimitExceeded::Transitions { max_transitions }));
    }

    least
}

#[test]
fn automata_within_limits() {
    let sizes = |automaton: &Ta| [automaton.num_states(), automaton.num_rules()];

    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let [left, right] = [(); 2].map(|()| random_ta(&mut rng, 4));
        let transducer = random_transducer(&mut rng);

        let dfa = left.determinize();
        let least = least_limits(|limits| left.determinize_within(limits), sizes(&dfa), &dfa);
        assert_eq!(least, sizes(&dfa));

        // A deterministic automaton counts, not the smaller result. The one of the useful states is the smallest.
        let mut smallest = left.clone();
        smallest.trim();
        smallest = smallest.determinize();
        smallest.trim();

        for height in [0, 2] {
            let collapsed = left.collapse_by_height(height);
            let least = least_limits(
                |limits| left.collapse_by_height_within(height, limits),
                sizes(&dfa),
                &collapsed,
            );

            assert!(iter::zip(sizes(&smallest), least).all(|(size, least)| size <= least));
            assert!(iter::zip(least, sizes(&dfa)).all(|(least, size)| least <= size));
        }

        // The pairs of states count before the useless ones are left out.
        let common = left.intersection(&right);
        let written = transducer.apply(&left);
        let [states, rules] = sizes(&left);

        let least = least_limits(
            |limits| left.intersection_within(&right, limits),
            [states * right.num_states(), rules * right.num_rules()],
            &common,
        );

        assert!(iter::zip(least, sizes(&common)).all(|(least, size)| least >= size));

        let least = least_limits(
            |limits| transducer.apply_within(&left, limits),
            [
                states * transducer.num_states(),
                rules * transducer.num_rules(),
            ],
            &written,
        );

        assert!(iter::zip(least, sizes(&written)).all(|(least, size)| least >= size));
    }
}

/// An automaton for all trees with one symbol for a leaf and one for the nodes above it, which counts them up to `len`.
fn cycle<L: Label>(len: usize, leaf: L, inner: L) -> TreeAutomaton<L> {
    let mut automaton = TreeAutomaton::new();
    automaton.insert(Rule::leaf(leaf, nth_state(0))).unwrap();

    for index in 0..len {
        let [child, target] = [index, (index + 1) % len].map(nth_state);
        automaton
            .insert(Rule::new(inner, &[child], target))
            .unwrap();

        automaton.insert_final(target);
    }

    automaton
}

#[test]
fn huge_results() {
    let [f, g, a] = [0, 1, 2].map(Symbol::new);
    let limits = Limits::new().max_states(1000);
    let too_large = Some(LimitExceeded::States { max_states: 1000 });

    // The results would have 10^10 states.
    let [left, right] = [99_991, 100_003].map(|len| cycle(len, a, f));
    let copy = |symbol| SymbolPair::new(symbol, symbol);
    let transducer: TreeTransducer = cycle(right.num_states(), copy(a), copy(f));
    assert_eq!(left.intersection_within(&right, &limits).err(), too_large);
    assert_eq!(transducer.apply_within(&left, &limits).err(), too_large);

    // The node at the 40th place from the root has the symbol `g`, so the result would have 2^40 states.
    let mut place = Ta::new();
    place.insert(Rule::leaf(a, nth_state(0))).unwrap();
    place.insert_final(nth_state(40));

    let steps = (1..40).flat_map(|index| [(f, index, index + 1), (g, index, index + 1)]);

    for (symbol, child, target) in [(f, 0, 0), (g, 0, 0), (g, 0, 1)].into_iter().chain(steps) {
        let [child, target] = [child, target].map(nth_state);
        place.insert(Rule::new(symbol, &[child], target)).unwrap();
    }

    assert_eq!(place.determinize_within(&limits).err(), too_large);
    assert_eq!(place.collapse_by_height_within(1, &limits).err(), too_large);

    let collapsed = place.collapse_by_predicates_within([&place], Granularity::States, &limits);
    assert_eq!(collapsed.err(), too_large);
}
