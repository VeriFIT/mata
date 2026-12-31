//! Products of transducers against the words that both read.

use std::collections::BTreeSet;
use std::iter;

use mata_core::nft::{EpsilonPairing, ProductOptions, TapeWords};
use mata_core::{
    Interval, IntervalNfa, IntervalNft, Key, Level, LevelError, Levels, Nft, Product, State,
    Symbol, Transducer, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::jumps::is_final;
use super::{A, B, C, LETTERS, transducer};
use crate::{interval, naive, nth_state, random};

const SEEDS: u64 = 400;

fn random_pair(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> [Nft; 2] {
    [(); 2].map(|()| random::nft(rng, num_levels))
}

/// Checks the pairs of the states and the initial states.
fn check_pairs(product: &Product<Nft>, [left, right]: [&Nft; 2]) {
    let nft = &product.automaton;
    let pairs = &product.pairs;
    assert_eq!(pairs.len(), nft.num_states());

    let initial = nft
        .automaton()
        .initial
        .iter()
        .map(|&state| pairs[state])
        .collect::<BTreeSet<_>>();

    let expected = left.automaton().initial.iter().flat_map(|&left| {
        let right = &right.automaton().initial;
        right.iter().map(move |&right| (left, right))
    });

    assert_eq!(initial, expected.collect());
    assert_eq!(initial.len(), nft.automaton().initial.len());
}

/// The words that both transducers read level by level in at most `max_rows` rows.
fn common_words(nfts: [&Nft; 2], letters: &[Symbol], max_rows: usize) -> BTreeSet<Word> {
    let [left, right] = nfts.map(|nft| naive::level_words(nft, letters, max_rows));
    &left & &right
}

#[test]
fn intersection_by_words() {
    let with_epsilon = [A, B, C, Symbol::EPSILON];

    for (num_levels, max_rows) in [(1, 3), (2, 2), (3, 1)] {
        for seed in 0..SEEDS {
            let nfts = random_pair(&mut Xoshiro256PlusPlus::seed_from_u64(seed), num_levels);
            let [left, right] = nfts.each_ref();

            for (epsilon, letters) in [
                (EpsilonPairing::default(), LETTERS.as_slice()),
                (EpsilonPairing::OwnOrDontCare, with_epsilon.as_slice()),
            ] {
                let options = ProductOptions {
                    epsilon,
                    ..ProductOptions::default()
                };

                let product = left.intersection_with(right, options).unwrap();
                assert_eq!(product.automaton.check_levels(), Ok(()));

                let has_words = |nft: &Nft| {
                    !nft.automaton().initial.is_empty() && !nft.automaton().finals.is_empty()
                };

                if has_words(left) && has_words(right) {
                    check_pairs(&product, [left, right]);
                } else {
                    assert_eq!(product.automaton.num_states(), 0);
                }

                assert_eq!(
                    naive::level_words(&product.automaton, letters, max_rows),
                    common_words([left, right], letters, max_rows),
                    "seed {seed}, {epsilon:?}"
                );
            }
        }
    }
}

#[test]
fn epsilon_on_one_level() {
    let epsilon = one_jump(Symbol::EPSILON, 1);
    let nothing = one_run(&[], 1);

    let common = epsilon.intersection(&epsilon).unwrap().automaton;
    let words = common.words().collect::<Vec<_>>();
    assert_eq!(words, [[Symbol::EPSILON]]);

    let common = epsilon.intersection(&nothing).unwrap().automaton;
    assert!(common.automaton().is_lang_empty());

    let [epsilon, nothing] = [&epsilon, &nothing].map(IntervalNft::from);
    let common = epsilon.intersection(&nothing).unwrap().automaton;
    assert!(common.automaton().is_lang_empty());
}

#[test]
fn epsilon_alone_on_one_level() {
    for seed in 0..SEEDS {
        let nfts = random_pair(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 1);
        let [left, right] = nfts.each_ref();

        let options = ProductOptions {
            epsilon: EpsilonPairing::OwnOrNone,
            ..ProductOptions::default()
        };

        let product = left.intersection_with(right, options).unwrap();

        for word in naive::all_words(&LETTERS, 3) {
            let words = TapeWords::from_iter([&word]);
            assert_eq!(
                product.automaton.accepts_with(&words),
                left.accepts_with(&words) && right.accepts_with(&words)
            );
        }
    }
}

#[test]
fn final_pairs() {
    for seed in 0..SEEDS {
        let nfts = random_pair(&mut Xoshiro256PlusPlus::seed_from_u64(seed), 2);
        let [left, right] = nfts.each_ref();

        let product = left.product(right, is_final).unwrap();
        check_pairs(&product, [left, right]);

        for ((left, right), state) in product.pairs.iter().copied().zip(0..) {
            let state = State::from(state);
            let level = product.automaton.levels().level(state);
            assert_eq!(
                product.automaton.automaton().finals.contains(state),
                level == Level::ZERO && is_final(left, right)
            );
        }

        assert_eq!(product.automaton.check_levels(), Ok(()));
    }
}

/// A transducer whose only run has a transition under each of `moves`, with the level that it leads to.
fn one_run<K: Key>(moves: &[(K, u32)], num_levels: usize) -> Transducer<K> {
    let levels = moves.iter().map(|&(_, level)| level);
    let levels = iter::once(0).chain(levels).collect::<Vec<_>>();
    let transitions = (0..)
        .zip(moves)
        .map(|(state, &(key, _))| (state, key, state + 1));

    let last = u16::try_from(moves.len()).unwrap();

    transducer(num_levels, &levels, &transitions.collect::<Vec<_>>(), last)
}

/// A transducer with one transition, from state 0 to state 1, that reads from all levels.
fn one_jump(symbol: Symbol, num_levels: usize) -> Nft {
    one_run(&[(symbol, 0)], num_levels)
}

#[test]
fn different_numbers_of_levels() {
    let [left, right] = [2, 3].map(|num_levels| one_jump(A, num_levels));
    let error = LevelError::Mismatch { left: 2, right: 3 };

    assert_eq!(left.intersection(&right).unwrap_err(), error);
    assert_eq!(left.product(&right, |_, _| true).unwrap_err(), error);
}

#[test]
fn row_of_epsilon() {
    let [epsilon, dont_care] =
        [Symbol::EPSILON, Symbol::DONT_CARE].map(|symbol| one_jump(symbol, 2));

    let common = epsilon.intersection(&dont_care).unwrap().automaton;
    assert!(common.is_lang_empty());

    let options = ProductOptions {
        epsilon: EpsilonPairing::OwnOrDontCare,
        ..ProductOptions::default()
    };

    let product = epsilon.intersection_with(&dont_care, options).unwrap();
    let words = product.automaton.words();
    assert_eq!(words.collect::<Vec<_>>(), [[Symbol::EPSILON; 2]]);
}

/// A jump that waits for the other transducer keeps its symbol, also if the other one reads a symbol that a second jump
/// from the same state could read.
#[test]
fn epsilon_of_a_jump_beside_dont_care() {
    let left = one_run(&[(Symbol::DONT_CARE, 1), (Symbol::EPSILON, 0)], 2);
    let jumps = [(0, Symbol::EPSILON, 1), (0, Symbol::DONT_CARE, 2)];
    let right = transducer(2, &[0; 3], &jumps, 2);

    let options = ProductOptions {
        epsilon: EpsilonPairing::OwnOrDontCare,
        ..ProductOptions::default()
    };

    for [left, right] in [[&left, &right], [&right, &left]] {
        let common = left.intersection_with(right, options).unwrap().automaton;
        assert!(common.words().eq([[Symbol::DONT_CARE, Symbol::EPSILON]]));

        let [left, right] = [left, right].map(IntervalNft::from);
        let common = left.intersection_with(&right, options).unwrap().automaton;
        assert!(
            common
                .to_nft()
                .words()
                .eq([[Symbol::DONT_CARE, Symbol::EPSILON]])
        );
    }
}

#[test]
fn intervals_by_words() {
    for seed in 0..4000 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let max_rows = if num_levels == 3 { 1 } else { 2 };

        let nfts = [(); 2]
            .map(|()| random::transducer::<Interval>(&mut rng, num_levels, random::interval));

        let [left, right] = nfts.each_ref();
        let expanded = nfts.each_ref().map(IntervalNft::to_nft);
        let words = |nft: &Nft| naive::level_words(nft, &LETTERS, max_rows);

        let common = left.intersection(right).unwrap();
        let levels = common.automaton.levels();
        assert_eq!(common.automaton.check_levels(), Ok(()));

        for transition in common.automaton.automaton().delta.transitions() {
            let [source, target] =
                [transition.source, transition.target].map(|state| levels.level(state));
            assert!(source.can_lead_to(target), "seed {seed}");
        }

        assert_eq!(
            words(&common.automaton.to_nft()),
            common_words(expanded.each_ref(), &LETTERS, max_rows),
            "seed {seed}"
        );

        let product = left.product(right, is_final).unwrap();
        let expected = expanded[0].product(&expanded[1], is_final).unwrap();
        assert_eq!(product.pairs.len(), product.automaton.num_states());
        assert_eq!(product.automaton.check_levels(), Ok(()));
        assert_eq!(
            words(&product.automaton.to_nft()),
            words(&expected.automaton),
            "seed {seed}"
        );
    }
}

/// A transducer that reads rows of one symbol level by level, with so many states on each level but the first one.
/// There it has two initial states with the same transitions, and the first one is final.
fn steps_through_levels(num_levels: usize, width: usize) -> IntervalNft {
    let states = |level: usize| {
        let states = if level == 0 || level == num_levels {
            0..1
        } else {
            (level - 1) * width + 1..level * width + 1
        };

        states.map(nth_state)
    };

    let mut automaton = IntervalNfa::new();

    for level in 0..num_levels {
        for source in states(level) {
            // Only the first state of a level reads the symbol 9 too.
            for (target, last) in states(level + 1).zip([9, 8]) {
                automaton.delta.insert(source, interval(1, last), target);
            }
        }
    }

    let other = automaton.add_state();
    let post = automaton.delta[0].clone();

    for entry in &post {
        automaton.delta.insert_entry(other, entry.clone());
    }

    automaton.initial.extend([State::from(0), other]);
    automaton.finals.insert(0);

    let levels = (0..num_levels).flat_map(|level| {
        let number = Level::new(u32::try_from(level).unwrap());
        states(level).map(move |_| number)
    });
    let levels = levels.chain([Level::ZERO]);

    IntervalNft::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

/// A jump goes over as many levels as the other transducer has, on each way through its states.
#[test]
fn jumps_over_many_levels() {
    for (num_levels, width) in [(50_000, 1), (40, 2)] {
        let jump: IntervalNft = transducer(num_levels, &[0], &[(0, interval(1, 9), 0)], 0);
        let steps = steps_through_levels(num_levels, width);
        let expected = jump.to_nft();

        for [left, right] in [[&jump, &steps], [&steps, &jump]] {
            let common = left.intersection(right).unwrap().automaton;
            assert!(common.num_states() < 5);
            assert_eq!(common.to_nft().is_equivalent_to(&expected), Ok(true));
        }
    }
}

/// Every level reads the symbols from 1 to 100, those up to a symbol of its own to one state and the others to another.
#[test]
fn jump_over_split_symbols() {
    const NUM_LEVELS: usize = 30;

    let mut automaton = IntervalNfa::with_states(2 * NUM_LEVELS);

    for (level, split) in (0..NUM_LEVELS).zip(1..) {
        let next = (level + 1) % NUM_LEVELS;
        let [low, high] = [next, NUM_LEVELS + next].map(nth_state);

        for source in [level, NUM_LEVELS + level].map(nth_state) {
            automaton.delta.insert(source, interval(1, split), low);
            automaton
                .delta
                .insert(source, interval(split + 1, 100), high);
        }
    }

    automaton.initial.insert(0);
    automaton.finals.extend([0, NUM_LEVELS].map(nth_state));

    let levels = (0..).map(Level::new).take(NUM_LEVELS);
    let levels = Levels::new(NUM_LEVELS, levels.clone().chain(levels));
    let steps = IntervalNft::new(automaton, levels).unwrap();
    let jump = one_run(&[(interval(1, 100), 0)], NUM_LEVELS);

    for [left, right] in [[&jump, &steps], [&steps, &jump]] {
        let common = left.intersection(right).unwrap();

        for symbol in 0..=101 {
            let words = [[Symbol::new(symbol)]; NUM_LEVELS];
            let is_common = (1..=100).contains(&symbol);
            assert_eq!(common.automaton.accepts(words), is_common);
        }
    }
}

#[test]
fn intervals_of_a_jump() {
    let last = Symbol::DONT_CARE.value();
    let any = interval(last, last);
    let wide = interval(10, last - 1);

    let keys = |left: &[(Interval, u32)], right: &[(Interval, u32)]| {
        let [left, right] = [left, right].map(|moves| one_run(moves, 2));
        let common = left.intersection(&right).unwrap();

        common.automaton.automaton().delta.used_keys().to_vec()
    };

    // One transition reads the symbols that all levels have in common.
    let jump = [(wide, 0)];
    assert_eq!(
        keys(&jump, &[(interval(0, 30), 1), (interval(20, 90), 0)]),
        [interval(20, 30)]
    );
    assert_eq!(
        keys(&jump, &[(any, 1), (interval(20, 90), 0)]),
        [interval(20, 90)]
    );
    assert_eq!(
        keys(&jump, &[(interval(0, 30), 1), (interval(31, 90), 0)]),
        []
    );

    // A jump under `DONT_CARE` reads any symbols, but only one that starts an interval has this meaning.
    assert_eq!(
        keys(&[(any, 0)], &[(interval(1, 2), 1), (interval(3, 4), 0)]),
        [interval(1, 2), interval(3, 4)]
    );
    assert_eq!(keys(&[(interval(5, last), 0)], &[(interval(1, 2), 0)]), []);
    assert_eq!(
        keys(&[(interval(5, last), 0)], &[(any, 0)]),
        [interval(5, last - 1), any]
    );
}

#[test]
fn jumps_of_two_lengths() {
    let any = Symbol::DONT_CARE.into();
    let letters = interval(1, 5);
    let [left, right]: [IntervalNft; 2] = [
        &[(0, any, 1), (0, any, 2), (1, letters, 2)][..],
        &[(0, letters, 1), (1, any, 2)],
    ]
    .map(|transitions| transducer(2, &[0, 1, 0], transitions, 2));

    // The left one accepts all pairs of symbols.
    let expected = right.to_nft();

    for [left, right] in [[&left, &right], [&right, &left]] {
        let common = left.intersection(right).unwrap().automaton;
        assert_eq!(common.to_nft().is_equivalent_to(&expected), Ok(true));
    }
}

#[test]
fn auxiliary_states_over_intervals() {
    let nft = one_run(&[(interval(1, 9), 1), (interval(3, 4), 0)], 2);

    let options = ProductOptions {
        first_auxiliary: Some([State::from(1); 2]),
        ..ProductOptions::default()
    };

    let product = nft.intersection_with(&nft, options).unwrap();
    assert_eq!(product.pairs, [(State::from(0), State::from(0))]);
    assert_eq!(product.automaton.automaton().delta.num_transitions(), 0);
}
