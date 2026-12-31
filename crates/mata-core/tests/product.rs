//! Products of automata, and what the words and runs of the automata have in common.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use mata_core::nfa::Epsilon;
use mata_core::{Nfa, Product, State, Symbol, Transition};

use crate::naive::{self, is_accepting_run};
use crate::{nth_state, random};

const EPSILONS: [Epsilon; 4] = [
    Epsilon::Symbol,
    Epsilon::Nothing,
    Epsilon::NothingFrom(Symbol::new(2)),
    Epsilon::NothingFrom(Symbol::new(1)),
];

/// Checks that the product has the pairs of states that runs of both automata reach together, with their moves.
fn check_product(
    product: &Product<Nfa>,
    [left, right]: [&Nfa; 2],
    epsilon: Epsilon,
    is_final: impl Fn(State, State) -> bool,
) {
    let pairs = &product.pairs;
    assert_eq!(pairs.len(), product.automaton.num_states());
    assert_eq!(pairs.iter().collect::<BTreeSet<_>>().len(), pairs.len());

    let states = pairs
        .iter()
        .zip(product.automaton.states())
        .map(|(&pair, state)| (pair, state))
        .collect::<BTreeMap<_, _>>();

    let expected = states
        .iter()
        .flat_map(|(&pair, &source)| {
            naive::product_moves([left, right], pair, epsilon)
                .into_iter()
                .map(|(symbol, target)| Transition::new(source, symbol, states[&target]))
                .collect::<Vec<_>>()
        })
        .collect::<BTreeSet<_>>();

    assert!(product.automaton.delta.transitions().eq(expected));
    assert_eq!(product.automaton.reachable_states().len(), pairs.len());

    let initial = left
        .initial
        .iter()
        .flat_map(|&p| right.initial.iter().map(move |&q| (p, q)))
        .map(|pair| states[&pair])
        .collect::<BTreeSet<_>>();

    assert!(product.automaton.initial.to_sorted().iter().eq(&initial));

    for (state, &(left, right)) in product.automaton.states().zip(pairs) {
        assert_eq!(
            product.automaton.finals.contains(state),
            is_final(left, right)
        );
    }
}

#[test]
fn product_by_definition() {
    for (seed, [left, right]) in random::pairs(400).enumerate() {
        let epsilon = EPSILONS[seed % 4];
        let nfas = [&left, &right];

        let is_final = |left: State, right: State| (left.index() + right.index()).is_multiple_of(3);
        let product = left.product_with(&right, epsilon, is_final);
        check_product(&product, nfas, epsilon, is_final);

        let intersection = left.intersection_with(&right, epsilon);

        if nfas.iter().any(|nfa| nfa.finals.is_empty()) {
            assert_eq!(intersection.automaton.num_states(), 0);
        } else {
            let is_final = |p, q| left.finals.contains(p) && right.finals.contains(q);
            check_product(&intersection, nfas, epsilon, is_final);
        }
    }
}

#[test]
fn intersection_and_common_words() {
    let mut num_words = 0;

    for (seed, [left, right]) in random::pairs(1000).enumerate() {
        let epsilon = EPSILONS[seed % 4];
        let product = left.intersection_with(&right, epsilon).automaton;
        let word = left.find_common_word_with(&right, epsilon);

        let is_disjoint = product.is_lang_empty();
        assert_eq!(word.is_none(), is_disjoint);
        assert_eq!(left.is_disjoint_from_with(&right, epsilon), is_disjoint);

        let Some(word) = word else {
            continue;
        };

        num_words += 1;

        assert!(
            word.iter()
                .all(|&symbol| !naive::is_nothing(symbol, epsilon))
        );

        for nfa in [&left, &right, &product] {
            assert!(naive::accepts(nfa, &word, epsilon));
        }
    }

    assert!(num_words > 50);
}

#[test]
fn shortest_common_run() {
    for (seed, [left, right]) in random::pairs(1000).enumerate() {
        let epsilon = EPSILONS[seed % 4];
        let run = left.find_shortest_common_run_with(&right, epsilon);
        let product = left.intersection_with(&right, epsilon).automaton;
        let path = product.find_accepting_path();
        assert_eq!(run.is_some(), path.is_some());

        let (Some(run), Some(path)) = (run, path) else {
            continue;
        };

        assert!(is_accepting_run(&left, &run));
        assert!(naive::accepts(&right, &run.word, epsilon));

        // The other automaton may have taken steps alone.
        assert!(run.path.len() <= path.len());
        assert!(epsilon != Epsilon::Symbol || run.path.len() == path.len());
    }
}

#[test]
fn intersection_with_an_empty_language() {
    let state = State::from(0);
    let mut loops = Nfa::new();
    loops.delta.insert(state, 0_u32, state);
    loops.initial.insert(state);

    let mut accepting = loops.clone();
    accepting.finals.insert(state);

    for (left, right) in [(&loops, &accepting), (&accepting, &loops)] {
        assert_eq!(left.intersection(right).automaton.num_states(), 0);
        assert_eq!(left.product(right, |_, _| false).automaton.num_states(), 1);
    }
}

/// A chain over one symbol that a run has to walk to its end.
fn chain(num_states: usize) -> Nfa {
    Nfa::from_word(iter::repeat_n(Symbol::new(0), num_states - 1))
}

/// Small and large automata that meet in few and in many pairs of states.
#[test]
fn many_pairs() {
    for num_states in [10, 100, 300, 800, 8000] {
        let mut left = chain(num_states);
        let right = chain(num_states);

        let word = left.find_common_word(&right);
        assert_eq!(word, Some(vec![Symbol::new(0); num_states - 1]));
        assert_eq!(left.intersection(&right).automaton.num_states(), num_states);

        // The states now meet each other in many pairs.
        let last = nth_state(num_states - 1);
        left.delta.insert(last, 0_u32, 0);
        assert!(!left.is_disjoint_from(&right));

        if num_states < 500 {
            let mut shorter = chain(num_states - 1);
            let last = nth_state(num_states - 2);
            shorter.delta.insert(last, 0_u32, 0);
            let product = left.product(&shorter, |left, right| left > right);
            assert_eq!(product.pairs.len(), num_states * (num_states - 1));
            assert!(!left.is_disjoint_from(&shorter));

            shorter.finals.clear();
            assert!(left.is_disjoint_from(&shorter));
        }
    }
}
