//! Rules, runs, emptiness and unions of automata.

use std::collections::BTreeSet;
use std::iter;

use mata_core::nfa::Granularity;
use mata_core::{State, StateSet, Symbol};
use mata_tree::{RankedAlphabet, RankedSymbol, Rule, SymbolPair, Ta, Tree, TreeTransducer};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{accepts, evaluate, for_random, nth_state, pairs, random_ta, state, trees};

#[test]
fn identical_automata() {
    let [a, b, f] = [0, 1, 2].map(Symbol::new);
    let states = [0, 1].map(State::from);
    let [first, last] = states;
    let [leaf_a, leaf_b] = [Rule::leaf(a, first), Rule::leaf(b, last)];
    let node = Rule::new(f, &states, last);

    let automaton = |rules: [Rule<'_>; 3], last| {
        let mut automaton = Ta::new();

        for rule in rules {
            automaton.insert(rule).unwrap();
        }

        automaton.insert_final(last);

        automaton
    };

    let expected = automaton([leaf_a, leaf_b, node], last);
    assert!(expected.is_identical(&automaton([node, leaf_a, leaf_b], last)));

    for other in [
        automaton([leaf_a, leaf_b, node], first),
        automaton([leaf_a, leaf_b, leaf_b], last),
        automaton([leaf_a, leaf_b, Rule::new(f, &[last, first], last)], last),
    ] {
        assert!(!expected.is_identical(&other));
        assert!(!other.is_identical(&expected));
    }
}

/// Repeated rules, also in trimmed automata.
#[test]
fn repeated_rules() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..100 {
        let mut automaton = random_ta(&mut rng, 4);

        if rng.random_bool(0.5) {
            automaton.trim();
        }

        let other = random_ta(&mut rng, 4);
        let mut expected = automaton
            .rules()
            .map(|rule| (rule.label, rule.children.to_vec(), rule.target))
            .collect::<BTreeSet<_>>();

        for rule in other.rules() {
            let key = (rule.label, rule.children.to_vec(), rule.target);
            assert_eq!(automaton.contains(rule), expected.contains(&key));
            assert_eq!(automaton.insert(rule), Ok(expected.insert(key)));
            assert!(automaton.contains(rule));
        }

        assert_eq!(automaton.num_rules(), expected.len());

        let mut rules = automaton.rules();
        let num_left = expected.len() - usize::from(rules.next().is_some());
        assert_eq!(rules.len(), num_left);
    }
}

#[test]
fn ranks_of_symbols() {
    let [f, g] = [0, 1].map(Symbol::new);
    let q = State::from(0);
    let mut alphabet = RankedAlphabet::from_symbols([RankedSymbol::new(f, 1)]).unwrap();
    assert_eq!(alphabet.insert(RankedSymbol::new(f, 1)), Ok(false));
    assert_eq!(alphabet.len(), 1);

    let mut automaton = Ta::with_alphabet(alphabet);

    let error = automaton.insert(Rule::leaf(f, q)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "ranked alphabet: symbol 0 has arity 1, not 0"
    );
    assert_eq!((automaton.num_states(), automaton.num_rules()), (0, 0));

    let mut transducer = TreeTransducer::new();
    transducer
        .insert(Rule::new(SymbolPair::new(f, g), &[q], q))
        .unwrap();

    // A symbol may have another rank on the other side.
    transducer
        .insert(Rule::leaf(SymbolPair::new(g, f), q))
        .unwrap();

    for label in [SymbolPair::new(f, 2_u32), SymbolPair::new(2_u32, g)] {
        let error = transducer.insert(Rule::leaf(label, q)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "tree transducer rule rank disagrees with its ranked alphabet"
        );
    }

    assert_eq!(transducer.num_rules(), 2);
    assert_eq!(transducer.alphabet().input.len(), 2);
    assert_eq!(transducer.alphabet().output.len(), 2);
}

#[test]
fn determinism() {
    let [a, f] = [0, 1].map(Symbol::new);
    let [p, q] = [0, 1].map(State::from);
    let mut automaton = Ta::new();
    assert!(automaton.is_deterministic());

    automaton.insert(Rule::leaf(a, p)).unwrap();
    automaton.insert(Rule::new(f, &[p, q], q)).unwrap();
    automaton.insert(Rule::new(f, &[q, p], q)).unwrap();
    assert!(automaton.is_deterministic());

    automaton.insert(Rule::new(f, &[q, p], p)).unwrap();
    assert!(!automaton.is_deterministic());
}

#[test]
fn evaluation() {
    let trees = trees(5);

    for_random(6, |[automaton]: [_; 1]| {
        for tree in &trees {
            let expected = evaluate(&automaton, tree);
            assert_eq!(
                automaton.evaluate(tree),
                StateSet::from_iter(expected),
                "{tree}"
            );
            assert_eq!(automaton.accepts(tree), accepts(&automaton, tree));
        }
    });
}

/// Trees in which many states get to each node, and few to some of them.
#[test]
fn evaluation_with_many_rules() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let [a, b, f, g, second] = [0, 1, 2, 3, 4].map(Symbol::new);
    let num_states = 60;
    let mut automaton = Ta::new();

    for index in 0..num_states {
        let target = nth_state(index);
        automaton.insert(Rule::leaf(a, target)).unwrap();

        if index % 29 == 0 {
            automaton.insert(Rule::leaf(b, target)).unwrap();
        }
    }

    for _ in 0..3000 {
        let children = [(); 3].map(|()| state(&mut rng, num_states));
        let label = if rng.random_bool(0.5) { f } else { g };
        let hub = nth_state(rng.random_range(0..2));
        let children = [hub, children[1], children[2]];
        automaton
            .insert(Rule::new(label, &children, state(&mut rng, num_states)))
            .unwrap();
    }

    // A node with this symbol has the states of its second child.
    for index in 0..num_states * num_states {
        let children = [index / num_states, index % num_states].map(nth_state);
        let rule = Rule::new(second, &children, children[1]);
        automaton.insert(rule).unwrap();
    }

    let leaves = [a, b].map(Tree::leaf);
    let mut trees = leaves.to_vec();

    for _ in 0..60 {
        let children = [(); 3].map(|()| {
            let index = if rng.random_bool(0.7) {
                rng.random_range(0..2)
            } else {
                rng.random_range(0..trees.len())
            };

            trees[index].clone()
        });
        trees.push(Tree::new(f, children));
    }

    let deep = (0..20).fold(Tree::leaf(a), |tree, _| {
        let first = Tree::new(f, [a, b, b].map(Tree::leaf));
        Tree::new(second, [first, tree])
    });

    for tree in trees {
        let expected = StateSet::from_iter(evaluate(&automaton, &tree));
        assert_eq!(automaton.evaluate(&tree), expected);

        let tree = Tree::new(second, [deep.clone(), tree]);
        assert_eq!(automaton.evaluate(&tree), expected);
    }
}

#[test]
fn unknown_symbols_and_ranks() {
    let [a, f] = [0, 1].map(Symbol::new);
    let q = State::from(0);
    let mut automaton = Ta::new();
    automaton.insert(Rule::leaf(a, q)).unwrap();
    automaton.insert(Rule::new(f, &[q], q)).unwrap();
    automaton.insert_final(q);

    let leaf = Tree::leaf(a);
    assert!(automaton.accepts(&Tree::new(f, [leaf.clone()])));

    for tree in [
        Tree::leaf(f),
        Tree::new(f, [leaf.clone(), leaf.clone()]),
        Tree::new(a, [leaf.clone()]),
        Tree::new(Symbol::EPSILON, [leaf.clone()]),
        Tree::new(f, [Tree::leaf(7_u32)]),
    ] {
        assert!(automaton.evaluate(&tree).is_empty(), "{tree}");
    }
}

/// An automaton for one tree, and this tree. Its root has so many children, which are leaves with symbols and states
/// from the first one to the last one of `num_leaves` in turn.
fn wide_tree(rank: usize, num_leaves: usize) -> (Ta, Tree) {
    let leaf = |index: usize| Symbol::new(u32::try_from(index % num_leaves).unwrap());
    let root = Symbol::new(u32::try_from(num_leaves).unwrap());
    let children = (0..rank).map(|index| nth_state(index % num_leaves));
    let target = nth_state(num_leaves);
    let mut automaton = Ta::new();

    for index in 0..num_leaves {
        let rule = Rule::leaf(leaf(index), nth_state(index));
        automaton.insert(rule).unwrap();
    }

    automaton
        .insert(Rule::new(root, &children.collect::<Vec<_>>(), target))
        .unwrap();

    automaton.insert_final(target);

    let tree = Tree::new(root, (0..rank).map(|index| Tree::leaf(leaf(index))));

    (automaton, tree)
}

#[test]
fn many_children() {
    for (rank, num_leaves) in [(200_000, 1), (200_000, 3), (10_000, 10_000)] {
        let (automaton, tree) = wide_tree(rank, num_leaves);

        for copy in [
            automaton.determinize(),
            automaton.intersection(&automaton),
            automaton.collapse_by_height(rank),
            automaton.collapse_by_predicates([&automaton], Granularity::States),
        ] {
            assert_eq!(copy.num_states(), automaton.num_states());
            assert_eq!(copy.num_rules(), automaton.num_rules());
            assert!(copy.accepts(&tree));
            assert!(copy.is_included_in(&automaton));
        }

        assert_eq!(automaton.find_tree_not_in(&Ta::new()), Some(tree));
    }
}

/// Rules that differ only in their targets.
#[test]
fn many_rules_with_many_children() {
    const RANK: usize = 20_000;

    let (mut automaton, tree) = wide_tree(RANK, 1);
    let [leaf, root] = [0, 1].map(Symbol::new);
    let children = vec![State::from(0); RANK];
    let targets = (0..17).map(State::from);

    for target in targets.clone() {
        automaton
            .insert(Rule::new(root, &children, target))
            .unwrap();
    }

    let children = iter::repeat_n(tree, 8).chain(iter::repeat_n(Tree::leaf(leaf), RANK - 8));
    let states = automaton.evaluate(&Tree::new(root, children));
    assert!(states.iter().eq(targets));
}

#[test]
fn emptiness_and_trimming() {
    let trees = trees(5);

    for_random(7, |[automaton]: [_; 1]| {
        // The states with a tree, and those with a context that leads to a final state.
        let productive = pairs(&automaton, &Ta::new())
            .into_iter()
            .map(|(state, _)| state)
            .collect::<BTreeSet<_>>();

        let mut useful = automaton
            .finals()
            .iter()
            .copied()
            .filter(|state| productive.contains(state))
            .collect::<BTreeSet<_>>();

        for _ in 0..automaton.num_states() {
            let rules = automaton.rules().filter(|rule| {
                useful.contains(&rule.target)
                    && rule.children.iter().all(|child| productive.contains(child))
            });
            let children = rules
                .flat_map(|rule| rule.children)
                .copied()
                .collect::<Vec<_>>();

            useful.extend(children);
        }

        assert_eq!(automaton.is_lang_empty(), useful.is_empty());
        let tree = automaton.find_tree();
        assert_eq!(tree.is_some(), !useful.is_empty());
        assert!(tree.is_none_or(|tree| accepts(&automaton, &tree)));

        let mut trimmed = automaton.clone();
        let renaming = trimmed.trim();
        assert_eq!(trimmed.num_states(), useful.len());
        assert!(
            renaming
                .iter()
                .map(|(old, _)| old)
                .eq(useful.iter().copied())
        );
        assert_eq!(trimmed.alphabet(), automaton.alphabet());
        assert!(trimmed.rules().is_sorted_by_key(|rule| rule.target));
        assert!(
            trees
                .iter()
                .all(|tree| accepts(&trimmed, tree) == accepts(&automaton, tree))
        );
    });
}

#[test]
fn empty_automata() {
    let empty = Ta::new();
    let mut useless = Ta::new();
    useless
        .insert(Rule::new(1_u32, &[State::from(2)], 1))
        .unwrap();

    useless.insert_final(1);

    for (num_states, expected) in [(1, 3), (5, 5)] {
        useless.reserve_states(num_states);
        assert_eq!(useless.num_states(), expected);
    }

    for automaton in [empty, useless] {
        assert!(automaton.is_lang_empty());
        assert_eq!(automaton.find_tree(), None);
        assert!(automaton.is_included_in(&Ta::new()));
        assert!(Ta::new().is_included_in(&automaton));

        for result in [
            automaton.determinize(),
            automaton.intersection(&automaton),
            automaton.reduce_by_downward_simulation().0,
            automaton.reduce_by_composed_simulation().0,
            automaton.collapse_by_height(2),
            automaton.collapse_by_predicates([&automaton], Granularity::States),
            TreeTransducer::new().apply(&automaton),
        ] {
            assert_eq!(result.num_states(), 0);
            assert_eq!(result.num_rules(), 0);
        }
    }
}

#[test]
fn union_with_nothing() {
    let [a, b] = [0, 1].map(Symbol::new);
    let mut leaf = Ta::new();
    leaf.insert(Rule::leaf(a, 0)).unwrap();
    leaf.insert_final(0);

    let alphabet = RankedAlphabet::from_symbols([RankedSymbol::new(b, 2)]).unwrap();
    let nothing = Ta::with_alphabet(alphabet);

    for union in [nothing.union(&leaf), leaf.union(&nothing)] {
        let union = union.unwrap();
        assert_eq!(union.num_states(), 1);
        assert!(union.accepts(&Tree::leaf(a)));
        assert_eq!(
            [a, b].map(|symbol| union.alphabet().rank(symbol)),
            [Some(0), Some(2)]
        );
    }
}
