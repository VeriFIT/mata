//! Inclusion, and trees that automata accept.

use mata_core::{LimitExceeded, Limits, Symbol};
use mata_tree::{Rule, Ta};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{accepts, for_random, mask, nth_state, pairs, random_ta};

#[test]
fn inclusion() {
    let mut num_included = 0;

    for seed in 0..500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let smaller = random_ta(&mut rng, 3);
        let mut bigger = random_ta(&mut rng, 3);

        if rng.random_bool(0.5) {
            bigger.unite(smaller.clone()).unwrap();
        }

        let finals = mask(bigger.finals().iter().copied());
        let is_included = pairs(&smaller, &bigger)
            .iter()
            .all(|(state, states)| !smaller.finals().contains(state) || states & finals != 0);

        num_included += usize::from(is_included);

        assert_eq!(smaller.is_included_in(&bigger), is_included);
        let tree = smaller.find_tree_not_in(&bigger);
        assert_eq!(tree.is_none(), is_included);

        if let Some(tree) = tree {
            assert!(
                accepts(&smaller, &tree) && !accepts(&bigger, &tree),
                "{tree}"
            );
        }
    }

    assert!((200..400).contains(&num_included), "{num_included}");
}

/// Automata that lack only the trees with one set of states at the root.
#[test]
fn missing_sets_of_states() {
    for_random(4, |[automaton]: [_; 1]| {
        let mut dfa = automaton.determinize();
        dfa.trim();
        assert!(automaton.is_included_in(&dfa));

        for removed in dfa.finals() {
            let mut smaller = Ta::new();

            for rule in dfa.rules() {
                smaller.insert(rule).unwrap();
            }

            for &state in dfa.finals().iter().filter(|&state| state != removed) {
                smaller.insert_final(state);
            }

            let tree = automaton.find_tree_not_in(&smaller).unwrap();
            assert!(accepts(&automaton, &tree) && !accepts(&smaller, &tree));
        }
    });
}

/// An automaton for the tree with a binary symbol on so many levels above the leaves.
fn full_binary_tree(height: usize) -> Ta {
    let [f, a] = [0, 1].map(Symbol::new);
    let mut automaton = Ta::new();
    automaton.insert(Rule::leaf(a, 0)).unwrap();

    for level in 0..height {
        let children = [nth_state(level); 2];
        let target = nth_state(level + 1);
        automaton.insert(Rule::new(f, &children, target)).unwrap();
    }

    automaton.insert_final(nth_state(height));

    automaton
}

#[test]
fn trees_within_limits() {
    let limits = |max_nodes| Limits::new().max_nodes(max_nodes);
    let small = full_binary_tree(5);
    let large = full_binary_tree(40);
    let none = Ta::new();
    assert_eq!(small.find_tree().unwrap().nodes().len(), 63);

    for max_nodes in [63, 1000] {
        let limits = limits(max_nodes);
        assert_eq!(small.find_tree_within(&limits), Ok(small.find_tree()));
        assert_eq!(
            small.find_tree_not_in_within(&none, &limits),
            Ok(small.find_tree_not_in(&none))
        );
    }

    for (automaton, max_nodes) in [(&small, 0), (&small, 62), (&large, 1000)] {
        let limits = limits(max_nodes);
        let error = LimitExceeded::Nodes { max_nodes };
        assert_eq!(automaton.find_tree_within(&limits), Err(error));
        assert_eq!(
            automaton.find_tree_not_in_within(&none, &limits),
            Err(error)
        );
    }

    assert_eq!(none.find_tree_within(&limits(0)), Ok(None));
    assert_eq!(large.find_tree_not_in_within(&large, &limits(0)), Ok(None));
}
