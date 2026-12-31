//! Intersections, unions and transducers.

use std::collections::BTreeSet;

use mata_core::{State, Symbol};
use mata_tree::{Label, Rule, Ta, Tree, TreeAutomaton, TreeTransducer};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{
    SYMBOLS, accepts, for_random, has_distinct_rules, random_ta, random_transducer, state, trees,
};

/// The rules and final states as text.
fn text<L: Label>(automaton: &TreeAutomaton<L>) -> String {
    format!("{} {automaton}", automaton.num_states())
}

#[test]
fn intersection_and_union() {
    let trees = trees(5);

    for_random(5, |[left, right]| {
        let intersection = left.intersection(&right);
        let union = left.union(&right).unwrap();
        assert_eq!(union.num_states(), left.num_states() + right.num_states());

        for tree in &trees {
            let [left, right] = [&left, &right].map(|automaton| accepts(automaton, tree));
            assert_eq!(accepts(&intersection, tree), left && right, "{tree}");
            assert_eq!(accepts(&union, tree), left || right, "{tree}");
        }

        let mut trimmed = intersection.clone();
        trimmed.trim();
        assert_eq!(trimmed.num_states(), intersection.num_states());
        assert_eq!(intersection.alphabet(), left.alphabet());
        assert!(has_distinct_rules(&intersection));

        for symbol in SYMBOLS.map(|(symbol, _)| Symbol::new(symbol)) {
            let rank = |automaton: &Ta| automaton.alphabet().rank(symbol);
            assert_eq!(rank(&union), rank(&left).or(rank(&right)));
        }
    });
}

/// The rules of the product are those for two rules whose children share trees.
#[test]
fn intersection_with_many_children() {
    let mut num_partial = 0;

    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let rank = rng.random_range(2..40);

        let [left, right] = [(); 2].map(|()| {
            let mut automaton = Ta::new();

            for symbol in 0..3 {
                let rule = Rule::leaf(Symbol::new(symbol), state(&mut rng, 3));
                automaton.insert(rule).unwrap();
            }

            for _ in 0..6 {
                let choices = [(); 2].map(|()| state(&mut rng, 3));
                let children = (0..rank)
                    .map(|_| choices[rng.random_range(0..2)])
                    .collect::<Vec<_>>();

                let target = state(&mut rng, 4);
                let rule = Rule::new(3_u32, &children, target);
                automaton.insert(rule).unwrap();
            }

            for state in (0..4).map(State::from) {
                automaton.insert_final(state);
            }

            automaton
        });

        let rules = || {
            let pairs = left
                .rules()
                .flat_map(|rule| right.rules().map(move |other| (rule, other)));

            pairs.filter(|(rule, other)| rule.label == other.label)
        };

        let mut shared = BTreeSet::new();
        let is_used = |shared: &BTreeSet<_>, (rule, other): (Rule<_>, Rule<_>)| {
            let mut children = rule.children.iter().zip(other.children);
            children.all(|(&child, &other)| shared.contains(&(child, other)))
        };

        while let Some((rule, other)) = rules().find(|&(rule, other)| {
            !shared.contains(&(rule.target, other.target)) && is_used(&shared, (rule, other))
        }) {
            shared.insert((rule.target, other.target));
        }

        let num_rules = rules().filter(|&pair| is_used(&shared, pair)).count();
        num_partial += usize::from((4..30).contains(&num_rules));

        let both = left.intersection(&right);
        assert_eq!(both.num_states(), shared.len());
        assert_eq!(both.num_rules(), num_rules);
        assert!(has_distinct_rules(&both));
    }

    assert!(num_partial > 50, "{num_partial}");
}

#[test]
fn different_ranks() {
    let [f, a, b] = [0, 1, 2].map(Symbol::new);
    let q = State::from(0);
    let [mut leaf, unary, binary] = [0, 1, 2].map(|rank| {
        let mut automaton = Ta::new();
        automaton.insert(Rule::new(f, &vec![q; rank], q)).unwrap();
        automaton.insert(Rule::leaf(a, q)).unwrap();
        automaton.insert_final(q);

        automaton
    });

    // All of them accept a, and only the trees with f differ.
    for [left, right] in [[&leaf, &unary], [&unary, &binary], [&leaf, &binary]] {
        for [left, right] in [[left, right], [right, left]] {
            let both = left.intersection(right);
            assert_eq!(both.num_rules(), 1);
            assert!(both.accepts(&Tree::leaf(a)));
            assert!(!left.is_included_in(right));
        }
    }

    // The symbol b may not get into the alphabet when f does not fit.
    let mut other = unary;
    other.insert(Rule::leaf(b, q)).unwrap();
    let before = text(&leaf);
    assert!(leaf.union(&other).is_err());
    assert!(leaf.unite(other).is_err());
    assert_eq!(text(&leaf), before);
    assert_eq!(leaf.alphabet().rank(b), None);
}

/// The outputs of all runs of a transducer on `tree` with the states at the root.
fn outputs(transducer: &TreeTransducer, tree: &Tree) -> Vec<(State, Tree)> {
    let mut stack = Vec::<Vec<(State, Tree)>>::new();

    for node in tree.nodes() {
        let children = stack.split_off(stack.len() - node.rank);
        let mut written = Vec::new();

        for rule in transducer
            .rules()
            .filter(|rule| rule.label.input == node.symbol)
        {
            let mut choices = vec![Vec::new()];

            for (state, outputs) in rule.children.iter().zip(&children) {
                choices = choices
                    .into_iter()
                    .flat_map(|choice| {
                        let matching = outputs.iter().filter(|(other, _)| other == state);

                        matching.map(move |(_, output)| {
                            let mut choice: Vec<Tree> = choice.clone();
                            choice.push(output.clone());

                            choice
                        })
                    })
                    .collect();
            }

            let trees = choices
                .into_iter()
                .map(|children| (rule.target, Tree::new(rule.label.output, children)));

            written.extend(trees);
        }

        stack.push(written);
    }

    stack.pop().unwrap()
}

#[test]
fn transducers() {
    let trees = trees(5);

    for seed in 0..150 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let transducer = random_transducer(&mut rng);
        let input = random_ta(&mut rng, 4);
        let output = transducer.apply(&input);
        let inverted = transducer.inverted();
        assert_eq!(output.alphabet(), &transducer.alphabet().output);
        assert!(has_distinct_rules(&output));
        assert_eq!(inverted.alphabet().input, transducer.alphabet().output);

        let restored = inverted.inverted();
        assert_eq!(restored.num_states(), transducer.num_states());
        assert_eq!(restored.alphabet(), transducer.alphabet());
        assert!(restored.is_identical(&transducer));

        // A run keeps the shape, so the outputs have as many nodes as the inputs.
        let relation = trees
            .iter()
            .flat_map(|tree| {
                let outputs = outputs(&transducer, tree).into_iter();
                let accepted = outputs.filter(|(state, _)| transducer.finals().contains(state));

                accepted.map(move |(_, output)| (tree, output.to_string()))
            })
            .collect::<Vec<_>>();

        let written = relation
            .iter()
            .filter(|(tree, _)| accepts(&input, tree))
            .map(|(_, output)| output.clone())
            .collect::<BTreeSet<_>>();

        let read = inverted.apply(&input);
        let inverse = relation
            .iter()
            .filter(|(_, output)| {
                let output = trees.iter().find(|tree| tree.to_string() == *output);
                accepts(&input, output.unwrap())
            })
            .map(|(tree, _)| tree.to_string())
            .collect::<BTreeSet<_>>();

        for tree in &trees {
            assert_eq!(
                accepts(&output, tree),
                written.contains(&tree.to_string()),
                "{tree}"
            );
            assert_eq!(
                accepts(&read, tree),
                inverse.contains(&tree.to_string()),
                "{tree}"
            );
        }
    }
}
