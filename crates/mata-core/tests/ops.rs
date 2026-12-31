//! Operations on languages against their definitions on short words.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use mata_core::nfa::{
    BoundedWords, Direction, Epsilon, Granularity, LengthCollapse, PredicateCollapse, UnionError,
    UnknownSymbol,
};
use mata_core::{Nfa, State, Symbol};
use rand::SeedableRng;
use rand::rngs::Xoshiro256PlusPlus;

use crate::naive::{self, States, common_sets, indices, is_included};
use crate::nth_state;
use crate::random::{self, SYMBOLS};

const SEEDS: u64 = 200;

/// Not the default one. It is the symbol after those that count as letters.
const EPSILON: Symbol = Symbol::new(3);

const NOTHING: Epsilon = Epsilon::NothingFrom(EPSILON);

type Words = BTreeSet<Vec<Symbol>>;

/// A random automaton, which may have transitions under `EPSILON`.
fn random_nfa(rng: &mut Xoshiro256PlusPlus, max_states: usize, has_epsilon: bool) -> Nfa {
    random::small_nfa(rng, max_states, 3 + u32::from(has_epsilon))
}

/// The words with at most `length` symbols that `accepts` holds for, by the states that they lead to from `start`.
fn words_from(nfa: &Nfa, start: States, length: usize, accepts: impl Fn(&States) -> bool) -> Words {
    let mut words = Words::new();
    let closure = |states| naive::closure(nfa, states, &[EPSILON]);
    let mut level = BTreeMap::from([(Vec::new(), closure(start))]);

    for _ in 0..=length {
        let mut next_level = BTreeMap::new();

        for (word, states) in level {
            for symbol in SYMBOLS {
                let targets = naive::step(nfa, &states, symbol);

                if !targets.is_empty() {
                    let longer = word.iter().copied().chain([symbol]).collect::<Vec<_>>();
                    next_level.insert(longer, closure(targets));
                }
            }

            if accepts(&states) {
                words.insert(word);
            }
        }

        level = next_level;
    }

    words
}

fn words(nfa: &Nfa, length: usize) -> Words {
    let accepts = |states: &States| naive::is_accepting(nfa, states);
    words_from(nfa, naive::initial(nfa), length, accepts)
}

/// The words `u v` with at most `length` symbols.
fn products(left: &Words, right: &Words, length: usize) -> Words {
    left.iter()
        .flat_map(|u| right.iter().map(move |v| [u.as_slice(), v].concat()))
        .filter(|word| word.len() <= length)
        .collect()
}

fn has_epsilon(nfa: &Nfa) -> bool {
    nfa.delta.used_keys().contains(&EPSILON)
}

#[test]
fn remove_epsilon() {
    for seed in 0..SEEDS {
        let original = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 8, true);
        let mut nfa = original.clone();
        nfa.remove_epsilon(EPSILON);
        assert!(!has_epsilon(&nfa));
        assert_eq!(nfa.num_states(), original.num_states());
        assert_eq!(nfa.delta.num_transitions(), nfa.delta.transitions().count());

        // Every state has the words that it had before.
        for state in original.states() {
            let words_of = |nfa: &Nfa| {
                let mut nfa = nfa.clone();
                nfa.initial = [state].into();

                words(&nfa, 3)
            };
            assert_eq!(words_of(&nfa), words_of(&original));
        }
    }
}

#[test]
fn epsilon_cycle_of_all_states() {
    let mut nfa = Nfa::new();
    let num_states = 1000;

    for state in 0..num_states {
        let next = State::from((state + 1) % num_states);
        nfa.delta.insert(state, Symbol::EPSILON, next);
        nfa.delta.insert(state, u32::from(state), state);
    }

    nfa.initial.insert(0);
    nfa.finals.insert(7);
    nfa.remove_epsilon(Symbol::EPSILON);
    assert_eq!(nfa.finals.len(), nfa.num_states());

    for state in nfa.states() {
        assert!(
            nfa.delta[state]
                .moves()
                .eq((0..num_states).map(|q| (Symbol::from(u32::from(q)), State::from(q))))
        );
    }
}

#[test]
fn union_and_concatenation() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let left = random_nfa(&mut rng, 5, seed % 2 == 0);
        let right = random_nfa(&mut rng, 5, seed % 3 == 0);
        let left_words = words(&left, 4);
        let right_words = words(&right, 4);

        let union = left.union(&right);
        assert_eq!(words(&union, 4), &left_words | &right_words);

        let concatenation = left.concat(&right);
        let expected = products(&left_words, &right_words, 4);
        assert_eq!(words(&concatenation, 4), expected);
        assert_eq!(
            concatenation.num_states(),
            left.num_states() + right.num_states()
        );

        let connected = left.concat_over(&right, EPSILON);
        assert_eq!(words(&connected, 4), expected);
        assert_eq!(connected.num_states(), concatenation.num_states());

        let in_place = |edit: fn(&mut Nfa, Nfa)| {
            let mut nfa = left.clone();
            edit(&mut nfa, right.clone());

            nfa
        };

        assert!(union.is_identical(&in_place(Nfa::unite)));
        assert!(concatenation.is_identical(&in_place(Nfa::append)));
        assert!(connected.is_identical(&in_place(|nfa, other| nfa.append_over(other, EPSILON))));
    }
}

/// The operators against the words that both, one or only the left automaton accepts.
#[test]
fn operators() {
    let symbols = [Symbol::new(0), Symbol::new(1), Symbol::EPSILON];
    let words = naive::all_words(&symbols, 3);
    let automata = random::nfas_with_epsilon(2 * SEEDS).collect::<Vec<_>>();
    let (pairs, _) = automata.as_chunks();

    for [left, right] in pairs {
        let mut united = left.clone();
        united |= right;

        for word in &words {
            let [in_left, in_right] =
                [left, right].map(|nfa| naive::accepts(nfa, word, Epsilon::Nothing));

            for (result, expected) in [
                (left & right, in_left && in_right),
                (left.clone() & right, in_left && in_right),
                (left | right, in_left || in_right),
                (left.clone() | right, in_left || in_right),
                (united.clone(), in_left || in_right),
                (left - right, in_left && !in_right),
                (left.clone() - right, in_left && !in_right),
            ] {
                assert_eq!(result.accepts(word), expected);
            }
        }
    }
}

#[test]
fn unite_with_nothing() {
    let mut nfa = Nfa::with_states(2);
    nfa.initial.insert(0);
    nfa.finals.insert(1);
    let original = nfa.clone();

    // An automaton without a final state has no words.
    let mut without_words = original.clone();
    without_words.finals.clear();
    nfa.unite(without_words.clone());
    assert!(nfa.is_identical(&original));

    without_words.unite(nfa);
    assert!(without_words.is_identical(&original));
}

#[test]
fn power() {
    for seed in 0..SEEDS {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 4, false);
        let base = words(&nfa, 4);
        let mut expected = Words::from([Vec::new()]);

        for exponent in 0..6 {
            let power = nfa.clone().power(exponent);
            assert_eq!(words(&power, 4), expected);
            expected = products(&expected, &base, 4);
        }
    }
}

#[test]
fn map_symbols() {
    let mut nfa = Nfa {
        delta: [
            (0, Symbol::new(3), 1),
            (0, Symbol::new(5), 2),
            (0, Symbol::new(7), 1),
            (0, Symbol::EPSILON, 2),
            (2, Symbol::new(5), 0),
        ]
        .into(),
        initial: [0].into(),
        finals: [1].into(),
    };

    nfa.add_state();

    // The symbols 3 and 7 become one, and the order of the others changes.
    let mapped = nfa.map_symbols(|symbol| match symbol.value() {
        3 | 7 => Symbol::new(9),
        5 => Symbol::EPSILON,
        _ => Symbol::new(1),
    });

    let expected = Nfa {
        delta: [
            (0, Symbol::new(1), 2),
            (0, Symbol::new(9), 1),
            (0, Symbol::EPSILON, 2),
            (2, Symbol::EPSILON, 0),
        ]
        .into(),
        initial: nfa.initial.clone(),
        finals: nfa.finals.clone(),
    };

    assert!(mapped.is_identical(&expected));
    assert_eq!(mapped.num_states(), nfa.num_states());
    assert!(nfa.map_symbols(|symbol| symbol).is_identical(&nfa));

    let no_transitions = Nfa::with_states(3).map_symbols(|symbol| symbol);
    assert_eq!(no_transitions.num_states(), 3);
}

#[test]
fn reverted() {
    for seed in 0..SEEDS {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 6, true);
        let expected = words(&nfa, 4)
            .into_iter()
            .map(|word| word.into_iter().rev().collect())
            .collect::<Words>();

        assert_eq!(words(&nfa.reverted(), 4), expected);
        assert!(nfa.reverted().reverted().is_identical(&nfa));
    }
}

#[test]
fn stop_at_finals() {
    for seed in 0..SEEDS {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 6, false);
        let dfa = nfa.into_dfa(Epsilon::Symbol);
        let mut shortest = dfa.clone();
        shortest.stop_at_finals();
        assert_eq!(shortest.num_states(), dfa.num_states());

        for word in naive::all_words(&SYMBOLS, 4) {
            let is_shortest = naive::accepts(&dfa, &word, Epsilon::Symbol)
                && !(0..word.len()).any(|len| naive::accepts(&dfa, &word[..len], Epsilon::Symbol));

            assert_eq!(
                naive::accepts(&shortest, &word, Epsilon::Symbol),
                is_shortest
            );
        }
    }

    // The transitions end before state 9.
    let mut word = Nfa::from_word(&SYMBOLS[..1]);
    word.finals.insert(9);
    let expected = word.clone();
    word.stop_at_finals();
    assert!(word.is_identical(&expected));
}

/// The pairs of states of the two automata that some word leads to from a pair of initial states.
fn reachable_pairs(left: &Nfa, right: &Nfa, epsilon: Epsilon) -> BTreeSet<(State, State)> {
    let mut waiting = left
        .initial
        .iter()
        .flat_map(|&p| right.initial.iter().map(move |&q| (p, q)))
        .collect::<Vec<_>>();

    let mut pairs = BTreeSet::new();

    while let Some(pair) = waiting.pop() {
        if pairs.insert(pair) {
            let moves = naive::product_moves([left, right], pair, epsilon);
            waiting.extend(moves.into_iter().map(|(_, target)| target));
        }
    }

    pairs
}
#[test]
fn quotients() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfa = random_nfa(&mut rng, 7, seed % 2 == 0);
        let other = random_nfa(&mut rng, 5, seed % 3 == 0);

        let after = |nfa: &Nfa, words: &Nfa| {
            reachable_pairs(nfa, words, NOTHING)
                .into_iter()
                .filter(|pair| words.finals.contains(pair.1))
                .map(|pair| pair.0)
                .collect::<BTreeSet<_>>()
        };

        let quotient = nfa.left_quotient_with(&other, NOTHING);
        assert!(quotient.initial.to_sorted().iter().eq(&after(&nfa, &other)));
        assert!(quotient.delta == nfa.delta && quotient.finals == nfa.finals);
        assert!(quotient.is_identical(&nfa.clone().into_left_quotient(&other, NOTHING)));

        let quotient = nfa.right_quotient_with(&other, NOTHING);
        let expected = after(&nfa.reverted(), &other.reverted());
        assert!(quotient.finals.to_sorted().iter().eq(&expected));
        assert!(quotient.delta == nfa.delta && quotient.initial == nfa.initial);
        assert!(quotient.is_identical(&nfa.into_right_quotient(&other, NOTHING)));
    }
}

#[test]
fn quotient_by_the_empty_word() {
    let mut nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(1), 7, false);
    nfa.initial = [State::from(1), State::from(0)].into();
    nfa.finals = [State::from(2)].into();
    let empty_word = Nfa::new().power(0);
    assert!(
        nfa.left_quotient_with(&empty_word, NOTHING)
            .is_identical(&nfa)
    );
    assert!(
        nfa.right_quotient_with(&empty_word, NOTHING)
            .is_identical(&nfa)
    );

    // No word is left without prefixes to remove.
    assert!(
        nfa.left_quotient_with(&Nfa::new(), NOTHING)
            .initial
            .is_empty()
    );
}

#[test]
fn order_adjacent_markers() {
    // The markers are 2 and 0, in this order.
    let markers = [2, 0].map(Symbol::new);
    let is_ordered =
        |word: &Vec<Symbol>| !word.windows(2).any(|pair| pair == [markers[1], markers[0]]);

    for seed in 0..SEEDS {
        let nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 6, false);
        let ordered = nfa.order_adjacent_markers(markers);
        let expected = words(&nfa, 5)
            .into_iter()
            .filter(is_ordered)
            .collect::<Words>();

        assert_eq!(words(&ordered, 5), expected);
        assert_eq!(ordered.useful_states().len(), ordered.num_states());

        let mut trimmed = nfa.clone();
        trimmed.trim();
        assert_eq!(words(&nfa.order_adjacent_markers(b""), 5), words(&nfa, 5));
        assert_eq!(
            nfa.order_adjacent_markers(b"").num_states(),
            trimmed.num_states()
        );
    }
}

/// The deterministic automaton of the reachable sets of states, with a transition for every used symbol.
struct Subsets {
    symbols: Vec<Symbol>,
    sets: Vec<States>,
    /// The sets that the symbols lead to.
    targets: Vec<Vec<usize>>,
}

impl Subsets {
    fn new(nfa: &Nfa) -> Subsets {
        let mut subsets = Subsets {
            symbols: nfa.delta.used_keys().to_vec(),
            sets: vec![naive::initial(nfa)],
            targets: Vec::new(),
        };

        while let Some(set) = subsets.sets.get(subsets.targets.len()).cloned() {
            let targets = subsets
                .symbols
                .iter()
                .map(|&symbol| {
                    let target = naive::step(nfa, &set, symbol);
                    let known = subsets.sets.iter().position(|set| *set == target);

                    known.unwrap_or_else(|| {
                        subsets.sets.push(target);
                        subsets.sets.len() - 1
                    })
                })
                .collect();

            subsets.targets.push(targets);
        }

        subsets
    }

    /// The automaton with a state for each label, without useless states.
    fn merged(&self, labels: &[impl Ord], is_final: impl Fn(&States) -> bool) -> Nfa {
        let distinct = labels.iter().collect::<BTreeSet<_>>();
        let state_of = |set: usize| {
            let position = distinct.iter().position(|&label| *label == labels[set]);
            nth_state(position.expect("every label is there"))
        };
        let mut merged = Nfa::new();
        merged.initial.insert(state_of(0));

        for (set, targets) in self.targets.iter().enumerate() {
            if is_final(&self.sets[set]) {
                merged.finals.insert(state_of(set));
            }

            for (&symbol, &target) in self.symbols.iter().zip(targets) {
                merged.delta.insert(state_of(set), symbol, state_of(target));
            }
        }

        merged.trim();

        merged
    }
}

/// Whether the automata have the same words and, whatever the numbers of the states are, the same sizes.
fn assert_same(nfa: &Nfa, expected: &Nfa) {
    assert_eq!(nfa.num_states(), expected.num_states());
    assert_eq!(
        nfa.delta.num_transitions(),
        expected.delta.num_transitions()
    );
    assert_eq!(nfa.initial.len(), expected.initial.len());
    assert_eq!(nfa.finals.len(), expected.finals.len());
    assert_eq!(words(nfa, 5), words(expected, 5));
}

/// Random automata without useless states that accept something.
fn trimmed() -> impl Iterator<Item = Nfa> {
    (0..SEEDS / 2)
        .map(|seed| {
            let mut nfa = random_nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 6, false);
            nfa.trim();

            nfa
        })
        .filter(|nfa| nfa.num_states() > 0)
}

fn by_length(nfa: &Nfa, length: usize, words: BoundedWords, direction: Direction) -> Nfa {
    let options = LengthCollapse {
        words,
        direction,
        epsilon: NOTHING,
    };

    nfa.collapse_by_length_with(length, options)
}

fn by_predicates<'a>(
    nfa: &Nfa,
    predicates: impl IntoIterator<Item = &'a Nfa>,
    granularity: Granularity,
    direction: Direction,
) -> Nfa {
    let options = PredicateCollapse {
        granularity,
        direction,
        epsilon: NOTHING,
    };

    nfa.collapse_by_predicates_with(predicates, options)
}

#[test]
fn collapse_by_length() {
    for nfa in trimmed() {
        let subsets = Subsets::new(&nfa);
        let is_final = |set: &States| naive::is_accepting(&nfa, set);
        let is_any = |set: &States| !set.is_empty();

        for length in 0..4 {
            let labels = |accepts: &dyn Fn(&States) -> bool| {
                let words_of = |set: &States| words_from(&nfa, set.clone(), length, accepts);
                subsets.sets.iter().map(words_of).collect::<Vec<_>>()
            };

            let accepted = by_length(&nfa, length, BoundedWords::Accepted, Direction::Forward);
            assert_same(&accepted, &subsets.merged(&labels(&is_final), is_final));

            let readable = by_length(&nfa, length, BoundedWords::Readable, Direction::Forward);
            assert_same(&readable, &subsets.merged(&labels(&is_any), is_any));

            for words in [BoundedWords::Accepted, BoundedWords::Readable] {
                let backward = by_length(&nfa.reverted(), length, words, Direction::Backward);
                let forward = by_length(&nfa, length, words, Direction::Forward);
                assert_same(&backward.reverted(), &forward);
            }
        }

        // All words of the automaton stay, and no word up to the length is new.
        let collapsed = by_length(&nfa, 2, BoundedWords::Accepted, Direction::Forward);
        assert_eq!(words(&collapsed, 2), words(&nfa, 2));
        assert!(words(&collapsed, 5).is_superset(&words(&nfa, 5)));
    }
}

#[test]
fn collapse_by_predicates() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(SEEDS);

    for nfa in trimmed() {
        let predicates = [4, 3].map(|max_states| random_nfa(&mut rng, max_states, false));
        let subsets = Subsets::new(&nfa);
        let is_final = |set: &States| naive::is_accepting(&nfa, set);

        for granularity in [Granularity::States, Granularity::Languages] {
            // The states of the predicates that have a word in common with a set.
            let label = |set: &States| {
                let partners = predicates
                    .iter()
                    .enumerate()
                    .flat_map(|(index, predicate)| {
                        reachable_pairs(&nfa.reverted(), &predicate.reverted(), Epsilon::Symbol)
                            .into_iter()
                            .filter(|pair| set.contains(&pair.0))
                            .filter(|pair| {
                                granularity == Granularity::States
                                    || predicate.initial.contains(pair.1)
                            })
                            .map(move |pair| (index, pair.1))
                    });

                // The empty set is no state that could be merged.
                (set.is_empty(), partners.collect::<BTreeSet<_>>())
            };
            let labels = subsets.sets.iter().map(label).collect::<Vec<_>>();
            let expected = subsets.merged(&labels, is_final);
            let forward = by_predicates(&nfa, &predicates, granularity, Direction::Forward);
            assert_same(&forward, &expected);

            let reverted = predicates.each_ref().map(Nfa::reverted);
            let backward =
                by_predicates(&nfa.reverted(), &reverted, granularity, Direction::Backward);

            assert_same(&backward.reverted(), &forward);
        }
    }
}

#[test]
fn collapse_nothing() {
    let mut nfa = Nfa::with_states(3);
    nfa.initial.insert(2);
    let mut expected = Nfa::with_states(1);
    expected.initial.insert(0);

    for direction in [Direction::Forward, Direction::Backward] {
        let by_length = by_length(&nfa, 1, BoundedWords::Readable, direction);
        let by_predicates = by_predicates(&nfa, [&nfa], Granularity::States, direction);
        assert!(by_length.is_identical(&expected));
        assert!(by_predicates.is_identical(&expected));
    }
}

#[test]
fn union_of_random_automata() {
    for seed in 0..500 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let [left, right] = [(); 2].map(|()| random::dfa(rng, true));
        let union = left.union_det_complete(&right, SYMBOLS).unwrap();

        for word in naive::all_words(&SYMBOLS, 5) {
            assert_eq!(
                naive::accepts(&union, &word, Epsilon::Symbol),
                naive::accepts(&left, &word, Epsilon::Symbol)
                    || naive::accepts(&right, &word, Epsilon::Symbol)
            );
        }

        // The union is deterministic and complete again.
        assert!(union.union_det_complete(&left, SYMBOLS).is_ok());
    }
}

#[test]
fn union_over_different_symbols() {
    let [a, b, _] = SYMBOLS;
    let [only_a, only_b] = [a, b].map(|symbol| Nfa::universal([symbol]));

    for (left, right) in [(&only_a, &only_b), (&only_b, &only_a)] {
        for (alphabet, symbol) in [(a, b), (b, a)] {
            assert_eq!(
                left.union_det_complete(right, [alphabet]).unwrap_err(),
                UnionError::UnknownSymbol(UnknownSymbol { symbol })
            );
        }

        assert_eq!(
            left.union_det_complete(right, [a, b]).unwrap_err(),
            UnionError::NotComplete
        );
    }

    // With a state for the words that have the other symbol.
    let [only_a, only_b] = [(only_a, a, b), (only_b, b, a)].map(|(mut nfa, own, other)| {
        nfa.delta.insert(0, other, 1);
        nfa.delta.insert(1, own, 1);
        nfa.delta.insert(1, other, 1);

        nfa
    });
    let union = only_a.union_det_complete(&only_b, [a, b]).unwrap();

    for word in naive::all_words(&SYMBOLS, 4) {
        let is_accepted = [a, b]
            .iter()
            .any(|symbol| word.iter().all(|other| other == symbol));

        assert_eq!(naive::accepts(&union, &word, Epsilon::Symbol), is_accepted);
    }
}

#[test]
fn union_of_incomplete_automata() {
    let mut nfa = Nfa::universal(SYMBOLS);
    assert!(nfa.union_det_complete(&nfa, SYMBOLS).is_ok());

    // The state 2 has no transitions, which matters as soon as a run can reach it.
    nfa.finals.insert(2);
    assert!(nfa.union_det_complete(&nfa, SYMBOLS).is_ok());

    nfa.delta.remove(0, SYMBOLS[0], 0);
    nfa.delta.insert(0, SYMBOLS[0], 2);
    assert_eq!(
        nfa.union_det_complete(&nfa, SYMBOLS).unwrap_err(),
        UnionError::NotComplete
    );
}

#[test]
fn union_of_nondeterministic_automata() {
    let dfa = Nfa::universal(SYMBOLS);
    let mut two_targets = dfa.clone();
    two_targets.delta.insert(0, SYMBOLS[0], 1);

    let mut two_initial = dfa.clone();
    two_initial.initial.insert(1);

    for nfa in [two_targets, two_initial, Nfa::new()] {
        for (left, right) in [(&nfa, &dfa), (&dfa, &nfa)] {
            assert_eq!(
                left.union_det_complete(right, SYMBOLS).unwrap_err(),
                UnionError::NotDeterministic
            );
        }
    }
}

#[test]
fn union_with_epsilon() {
    let mut nfa = Nfa::universal(b"");
    nfa.finals = [State::from(1)].into_iter().collect();

    for state in [0, 1].map(State::from) {
        nfa.delta.insert(state, SYMBOLS[0], state);
        nfa.delta.insert(state, Symbol::EPSILON, 1);
    }

    let union = nfa
        .union_det_complete(&nfa, [SYMBOLS[0], Symbol::EPSILON])
        .unwrap();

    // All four pairs of states are reachable, and all but the initial one are final.
    assert_eq!((union.num_states(), union.finals.len()), (4, 3));
    assert_eq!(union.delta[0].successors().count(), 3);
}

/// Checks a difference, and that its new states are announced in order and with the right sets.
fn check_difference(left: &Nfa, right: &Nfa) {
    let mut sets = Vec::new();

    let difference = left.difference_while(right, Epsilon::default(), |new| {
        assert_eq!(new.state.index(), sets.len());
        assert_eq!(new.difference.num_states(), sets.len() + 1);
        assert!(new.included.is_sorted() && new.excluded.is_sorted());

        let pair = [new.included, new.excluded].map(|set| set.iter().copied().collect::<States>());
        let is_final = naive::is_accepting(left, &pair[0]) && !naive::is_accepting(right, &pair[1]);
        assert_eq!(new.difference.finals.contains(new.state), is_final);
        sets.push(pair);

        ControlFlow::Continue(())
    });

    assert!(difference.is_identical(&left.difference(right)));
    assert!(difference.delta.has_unique_targets());
    assert_eq!(difference.initial.len(), 1);

    let mut expected = common_sets([left, right], [[left, right].map(naive::initial)], &SYMBOLS);
    expected.retain(|[left_states, _]| !left_states.is_empty());
    expected.extend(sets.first().cloned());
    let mut found = sets.clone();
    found.sort_unstable();
    assert!(found.iter().eq(&expected));

    for transition in difference.delta.transitions() {
        let [source, target] = [transition.source, transition.target].map(State::index);
        let [left_states, right_states] = &sets[source];
        let next = [
            naive::step(left, left_states, transition.symbol),
            naive::step(right, right_states, transition.symbol),
        ];
        assert_eq!(next, sets[target]);
    }

    assert_eq!(difference.is_lang_empty(), is_included(left, right));
    assert!(difference.is_disjoint_from(right));
    assert!(is_included(&difference, left));
}

#[test]
fn difference_of_random_automata() {
    for [left, right] in random::pairs(500) {
        check_difference(&left, &right);
    }
}

#[test]
fn difference_of_deterministic_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..500 {
        check_difference(&random::dfa(&mut rng, false), &random::dfa(&mut rng, false));
    }
}

#[test]
fn difference_with_an_early_end() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);

    for num_states in 1..6 {
        for _ in 0..100 {
            for [left, right] in [
                [random::dfa(&mut rng, false), random::dfa(&mut rng, false)],
                [random::nfa(&mut rng), random::nfa(&mut rng)],
            ] {
                let whole = left.difference(&right);

                let part = left.difference_while(&right, Epsilon::default(), |new| {
                    if new.state.index() + 1 == num_states {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                });

                assert_eq!(part.num_states(), num_states.min(whole.num_states()));

                for transition in part.delta.transitions() {
                    assert!(whole.delta.contains(
                        transition.source,
                        transition.symbol,
                        transition.target
                    ));
                }

                let finals = indices(&whole.finals.to_sorted())
                    .into_iter()
                    .filter(|&state| state < num_states)
                    .collect::<Vec<_>>();

                assert_eq!(indices(&part.finals.to_sorted()), finals);
            }
        }
    }
}
