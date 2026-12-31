//! The operations on tree automata and tree transducers, compared with slow ones that follow the definitions.

mod automaton;
mod determinize;
mod inclusion;
mod product;
mod reduce;
mod text;

use std::collections::{BTreeSet, HashSet};

use mata_core::{State, Symbol};
use mata_tree::{Label, Rule, SymbolPair, Ta, Tree, TreeAutomaton, TreeTransducer};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

/// The symbols of the random automata with their ranks.
const SYMBOLS: [(u32, usize); 5] = [(0, 0), (1, 0), (2, 1), (3, 2), (4, 3)];

/// The state with number `index`.
fn nth_state(index: usize) -> State {
    State::new(index).unwrap()
}

fn state(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> State {
    nth_state(rng.random_range(0..num_states))
}

/// An automaton with at most `max_states` states and random labels made by `label`.
fn random<L: Label>(
    rng: &mut Xoshiro256PlusPlus,
    max_states: usize,
    mut label: impl FnMut(&mut Xoshiro256PlusPlus, Symbol, usize) -> L,
) -> TreeAutomaton<L> {
    let num_states = rng.random_range(1..=max_states);
    let density = rng.random_range(1..=4);
    let mut automaton = TreeAutomaton::new();

    for (symbol, rank) in SYMBOLS {
        for _ in 0..rng.random_range(0..=density * num_states.min(2 + rank)) {
            let children = (0..rank)
                .map(|_| state(rng, num_states))
                .collect::<Vec<_>>();

            let label = label(rng, Symbol::new(symbol), rank);
            let target = state(rng, num_states);

            automaton
                .insert(Rule::new(label, &children, target))
                .unwrap();
        }
    }

    for _ in 0..rng.random_range(0..3) {
        automaton.insert_final(state(rng, num_states));
    }

    automaton
}

fn random_ta(rng: &mut Xoshiro256PlusPlus, max_states: usize) -> Ta {
    random(rng, max_states, |_, symbol, _| symbol)
}

/// Writes a symbol of the same rank.
fn random_transducer(rng: &mut Xoshiro256PlusPlus) -> TreeTransducer {
    random(rng, 3, |rng, symbol, rank| {
        let same_rank = SYMBOLS.iter().filter(|&&(_, other)| other == rank);
        let written = same_rank.map(|&(symbol, _)| symbol).collect::<Vec<_>>();
        SymbolPair::new(
            symbol,
            Symbol::new(written[rng.random_range(0..written.len())]),
        )
    })
}

/// Calls `test` with many random automata.
fn for_random<const N: usize>(max_states: usize, test: impl Fn([Ta; N])) {
    for seed in 0..300 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        test([(); N].map(|()| random_ta(&mut rng, max_states)));
    }
}

/// All trees with at most `max_nodes` nodes.
fn trees(max_nodes: usize) -> Vec<Tree> {
    let mut by_size = vec![Vec::new()];

    for size in 1..=max_nodes {
        let mut trees = Vec::new();

        for (symbol, rank) in SYMBOLS {
            let forests = forests(&by_size, size - 1, rank);
            let symbol = Symbol::new(symbol);
            trees.extend(forests.into_iter().map(|forest| Tree::new(symbol, forest)));
        }

        by_size.push(trees);
    }

    by_size.into_iter().flatten().collect()
}

/// All lists of `len` trees with `num_nodes` nodes together.
fn forests(by_size: &[Vec<Tree>], num_nodes: usize, len: usize) -> Vec<Vec<Tree>> {
    if len == 0 {
        return if num_nodes == 0 {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
    }

    (1..=num_nodes)
        .flat_map(|size| {
            let others = forests(by_size, num_nodes - size, len - 1);

            others.into_iter().flat_map(move |others| {
                by_size[size].iter().map(move |tree| {
                    let mut forest = others.clone();
                    forest.push(tree.clone());

                    forest
                })
            })
        })
        .collect()
}

/// The states of the root of `tree` by the definition of a run.
fn evaluate(automaton: &Ta, tree: &Tree) -> BTreeSet<State> {
    let mut stack = Vec::<BTreeSet<State>>::new();

    for node in tree.nodes() {
        let children = stack.split_off(stack.len() - node.rank);
        stack.push(targets(automaton, node.symbol, &children));
    }

    stack.pop().unwrap()
}

fn targets(automaton: &Ta, symbol: Symbol, children: &[BTreeSet<State>]) -> BTreeSet<State> {
    automaton
        .rules()
        .filter(|rule| rule.label == symbol && rule.children.len() == children.len())
        .filter(|rule| {
            let mut pairs = rule.children.iter().zip(children);
            pairs.all(|(child, states)| states.contains(child))
        })
        .map(|rule| rule.target)
        .collect()
}

fn accepts(automaton: &Ta, tree: &Tree) -> bool {
    evaluate(automaton, tree)
        .iter()
        .any(|state| automaton.finals().contains(state))
}

/// The set with the bits of the states.
fn mask(states: impl IntoIterator<Item = State>) -> u32 {
    states
        .into_iter()
        .fold(0, |mask, state| mask | 1 << state.index())
}

/// All pairs of a state of `smaller` and the set of states of `bigger` at the root of the same tree.
fn pairs(smaller: &Ta, bigger: &Ta) -> BTreeSet<(State, u32)> {
    let mut pairs = BTreeSet::<(State, u32)>::new();

    loop {
        let mut found = pairs.clone();

        for rule in smaller.rules() {
            // The rules of the other automaton that fit the children chosen so far.
            let candidates = bigger
                .rules()
                .filter(|other| {
                    (other.label, other.children.len()) == (rule.label, rule.children.len())
                })
                .collect::<Vec<_>>();

            let mut choices = BTreeSet::from([(0..candidates.len()).collect::<Vec<_>>()]);

            for (position, child) in rule.children.iter().enumerate() {
                let sets = pairs.iter().filter(|(state, _)| state == child);

                choices = choices
                    .iter()
                    .flat_map(|choice| sets.clone().map(move |&(_, set)| (choice, set)))
                    .map(|(choice, set)| {
                        let fits = |&&other: &&usize| {
                            set & mask([candidates[other].children[position]]) != 0
                        };

                        choice.iter().filter(fits).copied().collect()
                    })
                    .collect();
            }

            for choice in choices {
                let targets = mask(choice.into_iter().map(|other| candidates[other].target));
                found.insert((rule.target, targets));
            }
        }

        if found == pairs {
            return pairs;
        }

        pairs = found;
    }
}

fn has_distinct_rules<L: Label>(automaton: &TreeAutomaton<L>) -> bool {
    automaton.rules().collect::<HashSet<_>>().len() == automaton.num_rules()
}
