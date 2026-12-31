//! Simulations, and automata with merged states.

use std::collections::BTreeSet;

use mata_core::nfa::Granularity;
use mata_core::simulation::Relation;
use mata_core::{Renaming, State, Symbol};
use mata_tree::{Rule, Ta, Tree};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::{accepts, for_random, has_distinct_rules, mask, nth_state, pairs, random_ta, trees};

/// Whether the rules and the final states of `reduced` are those of `automaton` between the states that `renaming`
/// keeps, under their new numbers.
fn is_renamed(automaton: &Ta, reduced: &Ta, renaming: &Renaming) -> bool {
    let new_state = |state: &State| renaming.get(*state);
    let rules = automaton
        .rules()
        .filter_map(|rule| {
            let children = rule.children.iter().map(new_state);
            let children = children.collect::<Option<Vec<_>>>()?;

            Some((rule.label, children, new_state(&rule.target)?))
        })
        .collect::<BTreeSet<_>>();

    let finals = automaton.finals().iter().filter_map(new_state);

    renaming.num_old_states() == automaton.num_states()
        && renaming.num_new_states() == reduced.num_states()
        && finals.collect::<BTreeSet<_>>() == reduced.finals().iter().copied().collect()
        && reduced
            .rules()
            .map(|rule| (rule.label, rule.children.to_vec(), rule.target))
            .collect::<BTreeSet<_>>()
            == rules
}

/// The greatest relation in which `is_kept` holds for every pair, found by the definition.
fn greatest(
    num_states: usize,
    is_kept: impl Fn(&BTreeSet<(State, State)>, State, State) -> bool,
) -> BTreeSet<(State, State)> {
    let states = || (0..num_states).map(nth_state);
    let mut relation = states()
        .flat_map(|state| states().map(move |other| (state, other)))
        .collect::<BTreeSet<_>>();

    loop {
        let kept = relation
            .iter()
            .copied()
            .filter(|&(state, other)| is_kept(&relation, state, other))
            .collect::<BTreeSet<_>>();

        if kept == relation {
            return relation;
        }

        relation = kept;
    }
}

#[test]
fn simulations_and_reductions() {
    let trees = trees(5);
    let mut num_smaller = 0;

    for seed in 0..400 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let automaton = random_ta(&mut rng, 7);
        let rules_of = |state| automaton.rules().filter(move |rule| rule.target == state);
        let are_related =
            |relation: &BTreeSet<(State, State)>, rule: &Rule<'_>, other: &Rule<'_>, hole| {
                let mut pairs = rule.children.iter().zip(other.children).enumerate();
                pairs.all(|(index, (&child, &other))| {
                    Some(index) == hole || relation.contains(&(child, other))
                })
            };

        let downward = greatest(automaton.num_states(), |relation, state, other| {
            rules_of(state).all(|rule| {
                rules_of(other).any(|other| {
                    rule.label == other.label && are_related(relation, &rule, &other, None)
                })
            })
        });

        let holes_of = |state| {
            automaton.rules().flat_map(move |rule| {
                let holes =
                    (0..rule.children.len()).filter(move |&hole| rule.children[hole] == state);
                holes.map(move |hole| (rule, hole))
            })
        };
        let is_final = |state| automaton.finals().contains(&state);
        let upward = greatest(automaton.num_states(), |relation, state, other| {
            (!is_final(state) || is_final(other))
                && holes_of(state).all(|(rule, hole)| {
                    holes_of(other).any(|(other, other_hole)| {
                        rule.label == other.label
                            && hole == other_hole
                            && relation.contains(&(rule.target, other.target))
                            && are_related(&downward, &rule, &other, Some(hole))
                    })
                })
        });

        for (relation, expected) in [
            (automaton.downward_simulation(), downward),
            (automaton.upward_simulation(), upward),
        ] {
            assert_eq!(relation.num_elements(), automaton.num_states());
            let expected = expected
                .into_iter()
                .map(|(state, other)| (state.index(), other.index()));

            assert!(relation.iter().eq(expected));
        }

        let mut trimmed = automaton.clone();
        trimmed.trim();
        let (by_downward, renaming) = automaton.reduce_by_downward_simulation();
        assert!(is_renamed(&automaton, &by_downward, &renaming));
        let (by_both, renaming) = automaton.reduce_by_composed_simulation();
        assert!(is_renamed(&automaton, &by_both, &renaming));
        assert!(by_downward.num_states() <= trimmed.num_states());
        assert!(by_both.num_states() <= by_downward.num_states());
        num_smaller += usize::from(by_both.num_states() < by_downward.num_states());

        for tree in &trees {
            let expected = accepts(&automaton, tree);
            assert_eq!(accepts(&by_downward, tree), expected, "{tree}");
            assert_eq!(accepts(&by_both, tree), expected, "{tree}");
        }
    }

    assert!(num_smaller > 0);
}

/// States whose rules all have different symbols.
#[test]
fn simulations_with_many_symbols() {
    const NUM_LEAVES: u32 = 100;

    let leaves = (0..NUM_LEAVES).map(|index| nth_state(index as usize));
    let root = nth_state(NUM_LEAVES as usize);
    let mut automaton = Ta::new();
    automaton.insert_final(root);

    for (index, leaf) in (0..).zip(leaves) {
        let [below, above] = [index, NUM_LEAVES + index].map(Symbol::new);
        automaton.insert(Rule::leaf(below, leaf)).unwrap();
        automaton.insert(Rule::new(above, &[leaf], root)).unwrap();
    }

    for relation in [
        automaton.downward_simulation(),
        automaton.upward_simulation(),
    ] {
        let identity = (0..automaton.num_states()).map(|state| (state, state));
        assert!(relation.iter().eq(identity));
    }
}

/// Copies of an automaton have the same classes of states as the automaton.
#[test]
fn reductions_of_copies() {
    for seed in 0..50 {
        let automaton = random_ta(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 7);
        let mut copies = automaton.clone();

        while copies.num_states() <= 128 {
            copies.unite(automaton.clone()).unwrap();
        }

        for reduce in [
            Ta::reduce_by_downward_simulation,
            Ta::reduce_by_composed_simulation,
        ] {
            let (reduced, _) = reduce(&copies);
            assert!(has_distinct_rules(&reduced));
            assert_eq!(reduced.num_states(), reduce(&automaton).0.num_states());
            assert!(reduced.is_included_in(&automaton));
            assert!(automaton.is_included_in(&reduced));
        }
    }
}

/// Two states with the same contexts and different trees, which only the composed simulation relates.
#[test]
fn reduction_by_contexts() {
    let [a, b, f] = [0, 1, 2].map(Symbol::new);
    let [left, right, root] = [0, 1, 2].map(State::from);
    let mut automaton = Ta::new();

    for rule in [
        Rule::leaf(a, left),
        Rule::leaf(b, right),
        Rule::new(f, &[left], root),
        Rule::new(f, &[right], root),
    ] {
        automaton.insert(rule).unwrap();
    }

    automaton.insert_final(root);
    assert_eq!(automaton.reduce_by_downward_simulation().0.num_states(), 3);

    let (reduced, _) = automaton.reduce_by_composed_simulation();
    assert_eq!((reduced.num_states(), reduced.num_rules()), (2, 3));

    for leaf in [a, b].map(Tree::leaf) {
        assert!(!reduced.accepts(&leaf));
        assert!(reduced.accepts(&Tree::new(f, [leaf])));
    }
}

#[test]
fn collapsing_by_predicates() {
    let trees = trees(4);
    let mut num_larger = 0;

    for_random(3, |[automaton, first, second]| {
        let mut dfa = automaton.clone();
        dfa.trim();
        dfa = dfa.determinize();
        dfa.trim();

        for granularity in [Granularity::States, Granularity::Languages] {
            let collapsed = automaton.collapse_by_predicates([&first, &second], granularity);

            for tree in trees.iter().filter(|tree| accepts(&automaton, tree)) {
                assert!(accepts(&collapsed, tree), "{tree}");
            }

            if granularity == Granularity::States {
                for predicate in [&first, &second] {
                    let was_disjoint = automaton.intersection(predicate).is_lang_empty();
                    let is_disjoint = collapsed.intersection(predicate).is_lang_empty();
                    assert!(is_disjoint || !was_disjoint);
                }
            }

            // The states of the predicates that share a tree with each state.
            let partners = [&first, &second].map(|predicate| {
                let finals = mask(predicate.finals().iter().copied());
                let mut partners = vec![0; dfa.num_states()];

                for (state, states) in pairs(&dfa, predicate) {
                    partners[state] |= match granularity {
                        Granularity::States => states,
                        Granularity::Languages => states & finals,
                    };
                }

                partners
            });

            let classes = dfa
                .states()
                .map(|state| partners.each_ref().map(|masks| masks[state]));

            assert_eq!(
                collapsed.num_states(),
                classes.collect::<BTreeSet<_>>().len()
            );
            assert_eq!(collapsed.alphabet(), automaton.alphabet());
            assert!(has_distinct_rules(&collapsed));
        }
    });

    for seed in 0..50 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let automaton = random_ta(&mut rng, 4);
        let collapsed = automaton.collapse_by_predicates([], Granularity::States);
        assert!(collapsed.num_states() <= 1);
        num_larger += usize::from(!collapsed.is_included_in(&automaton));
    }

    assert!(num_larger > 10);
}

/// The number of classes of states with the same contexts up to a depth, found by the definition.
fn num_classes_by_contexts(dfa: &Ta, height: usize) -> usize {
    let mut class_of = dfa
        .states()
        .map(|state| usize::from(dfa.finals().contains(&state)))
        .collect::<Vec<_>>();

    for _ in 0..height {
        let signatures = dfa
            .states()
            .map(|state| {
                let contexts = dfa
                    .rules()
                    .flat_map(|rule| {
                        let holes = (0..rule.children.len())
                            .filter(move |&hole| rule.children[hole] == state);

                        holes.map(move |hole| (rule, hole))
                    })
                    .map(|(rule, hole)| {
                        let mut children = rule
                            .children
                            .iter()
                            .map(|child| Some(class_of[*child]))
                            .collect::<Vec<_>>();

                        children[hole] = None;

                        (rule.label, children, class_of[rule.target])
                    })
                    .collect::<BTreeSet<_>>();

                (class_of[state], contexts)
            })
            .collect::<Vec<_>>();
        let numbers = signatures.iter().collect::<BTreeSet<_>>();

        class_of = signatures
            .iter()
            .map(|signature| {
                numbers
                    .iter()
                    .position(|other| *other == signature)
                    .unwrap()
            })
            .collect();
    }

    class_of.into_iter().collect::<BTreeSet<_>>().len()
}

#[test]
fn collapsing_by_height() {
    let trees = trees(5);

    for_random(3, |[automaton]: [_; 1]| {
        let mut dfa = automaton.determinize();
        dfa.trim();

        for height in [0, 1, 2, 3, 100] {
            let collapsed = automaton.collapse_by_height(height);
            assert_eq!(
                collapsed.num_states(),
                num_classes_by_contexts(&dfa, height.min(20))
            );

            for tree in trees.iter().filter(|tree| accepts(&automaton, tree)) {
                assert!(accepts(&collapsed, tree), "{tree}");
            }
        }
    });
}

/// Two states whose only contexts are different symbols of the same rank.
#[test]
fn contexts_with_different_symbols() {
    let [a, b, f, g] = [0, 1, 2, 3].map(Symbol::new);
    let [left, right, root] = [0, 1, 2].map(State::from);
    let mut automaton = Ta::new();

    for rule in [
        Rule::leaf(a, left),
        Rule::leaf(b, right),
        Rule::new(f, &[left], root),
        Rule::new(g, &[right], root),
    ] {
        automaton.insert(rule).unwrap();
    }

    automaton.insert_final(root);
    assert_eq!(automaton.collapse_by_height(0).num_states(), 2);
    assert_eq!(automaton.collapse_by_height(1).num_states(), 3);
}
