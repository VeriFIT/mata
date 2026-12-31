//! Reading words with a transducer.

use std::borrow::Borrow;
use std::collections::BTreeSet;

use mata_core::nft::{EpsilonClosure, JumpMode, TapeWords};
use mata_core::{Level, Nft, State, StateSet, Symbol, Transition, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::jumps::read;
use super::{A, B, C, random_starts, transducer};
use crate::random;

const SEEDS: u64 = 300;

/// A state with the number of symbols that were read from each tape.
type Config = (State, Vec<usize>);

/// How often a run may visit level 0 after its start.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rounds {
    One,
    Any,
}

/// The symbols that random words consist of. No transition reads the first one.
const SYMBOLS: [Symbol; 5] = [C, A, B, Symbol::DONT_CARE, Symbol::EPSILON];

/// A word for most tapes.
fn random_words(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Vec<Option<Word>> {
    (0..num_levels)
        .map(|_| {
            rng.random_ratio(3, 4)
                .then(|| random::word(rng, &SYMBOLS, 3))
        })
        .collect()
}

fn tape_words(words: &[Option<Word>]) -> TapeWords<'_> {
    (0..)
        .zip(words)
        .fold(TapeWords::new(), |words, (level, word)| match word {
            Some(word) => words.with_word(level, word),
            None => words,
        })
}

fn matches(symbol: Symbol, other: Symbol) -> bool {
    symbol == other
        || ([symbol, other].contains(&Symbol::DONT_CARE)
            && ![symbol, other].contains(&Symbol::EPSILON))
}

/// All configurations that runs from `states` pass, where jumps are read level by level.
fn configs(
    nft: &Nft,
    states: impl IntoIterator<Item: Borrow<State>>,
    words: &[Option<Word>],
    rounds: Rounds,
) -> BTreeSet<Config> {
    let levels = nft.levels();
    let mut reached = BTreeSet::new();

    let mut waiting = states
        .into_iter()
        .map(|state| (*state.borrow(), vec![0; words.len()]))
        .collect::<Vec<_>>();

    if rounds == Rounds::Any {
        reached.extend(waiting.iter().cloned());
    }

    while let Some((state, positions)) = waiting.pop() {
        for (symbol, target) in nft.automaton().delta[state].moves() {
            let first_level = levels.level(state).index();
            let transition = Transition::new(state, symbol, target);
            let num_steps = read(levels, JumpMode::default(), transition).len();
            let mut ways = vec![positions.clone()];

            for level in (first_level..).take(num_steps) {
                let Some(word) = &words[level] else {
                    continue;
                };

                let mut longer = ways.clone();

                longer.retain_mut(|way| {
                    let next = word.get(way[level]).copied();
                    way[level] += 1;

                    next.is_some_and(|next| matches(symbol, next))
                });

                if symbol != Symbol::EPSILON {
                    ways.clear();
                }

                ways.append(&mut longer);
            }

            for way in ways {
                let config = (target, way);
                let is_inner = rounds == Rounds::Any || levels.level(target) != Level::ZERO;

                if reached.insert(config.clone()) && is_inner {
                    waiting.push(config);
                }
            }
        }
    }

    reached
}

/// The states of the configurations on level 0, or only of those at the ends of the words.
fn on_level_zero(nft: &Nft, configs: &BTreeSet<Config>, ends: Option<&[usize]>) -> StateSet {
    configs
        .iter()
        .filter(|(state, _)| nft.levels().level(*state) == Level::ZERO)
        .filter(|(_, positions)| ends.is_none_or(|ends| positions == ends))
        .map(|&(state, _)| state)
        .collect()
}

fn ends(words: &[Option<Word>]) -> Vec<usize> {
    words
        .iter()
        .map(|word| word.as_ref().map_or(0, Vec::len))
        .collect()
}

#[test]
fn words() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);
        let words = random_words(&mut rng, num_levels);
        let states = random_starts(&mut rng, &nft);

        let expected = configs(&nft, &states, &words, Rounds::Any);
        let ends = on_level_zero(&nft, &expected, Some(&ends(&words)));
        let passed = on_level_zero(&nft, &expected, None);

        // The positions in the words, without the tapes that have none.
        let expected = expected.into_iter().map(|(state, positions)| {
            let positions = positions.into_iter().zip(&words);
            let positions =
                positions.filter_map(|(position, word)| word.as_ref().and(Some(position)));

            (state, positions.collect())
        });

        let expected = expected.collect::<BTreeSet<Config>>();
        let words = tape_words(&words);
        assert_eq!(nft.read_words(&states, &words), ends);
        assert_eq!(
            nft.read_words(&states, &words.clone().any_prefixes()),
            passed
        );

        let mut seen = BTreeSet::new();
        let reached = nft.read_words_until(&states, &words, |state, positions| {
            assert!(seen.insert((state, positions.to_vec())));
            false
        });

        assert_eq!((reached.ends, reached.passed), (ends, passed));
        assert_eq!(seen, expected);
    }
}

#[test]
fn accepted_words() {
    let mut num_accepted = 0;

    for seed in 0..3 * SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);
        let words = random_words(&mut rng, num_levels);

        let initial = &nft.automaton().initial;
        let configs = configs(&nft, initial, &words, Rounds::Any);

        let is_accepted = |ends| {
            on_level_zero(&nft, &configs, ends)
                .iter()
                .any(|state| nft.automaton().finals.contains(state))
        };

        let ends = ends(&words);
        let is_whole_accepted = is_accepted(Some(&ends));
        let words_to_read = tape_words(&words);
        assert_eq!(nft.accepts_with(&words_to_read), is_whole_accepted);
        assert_eq!(
            nft.accepts_with(&words_to_read.any_prefixes()),
            is_accepted(None)
        );

        num_accepted += usize::from(is_whole_accepted);
    }

    assert!(num_accepted > 100);
}

#[test]
fn closures_around_one_symbol() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);
        let states = random_starts(&mut rng, &nft);
        let tape = rng.random_range(0..num_levels);

        let word = |word: Word| {
            let mut words = vec![None; num_levels];
            words[tape] = Some(word);

            words
        };

        for symbol in SYMBOLS {
            let nothing = word(Word::new());
            let one = word(vec![symbol]);

            let step = |states: &StateSet| {
                let configs = configs(&nft, states, &one, Rounds::One);
                on_level_zero(&nft, &configs, Some(&ends(&one)))
            };

            let close = |states: &StateSet| {
                let configs = configs(&nft, states, &nothing, Rounds::Any);
                on_level_zero(&nft, &configs, None)
            };

            let words = tape_words(&one);

            for (closure, expected) in [
                (EpsilonClosure::None, step(&states)),
                (EpsilonClosure::Before, step(&close(&states))),
                (EpsilonClosure::After, close(&step(&states))),
                (
                    EpsilonClosure::BeforeAndAfter,
                    close(&step(&close(&states))),
                ),
            ] {
                assert_eq!(
                    nft.read_words(&states, &words.clone().closure(closure)),
                    expected
                );
            }

            let nothing = tape_words(&nothing);

            for (closure, expected) in [
                (EpsilonClosure::Before, states.clone()),
                (EpsilonClosure::After, close(&states)),
            ] {
                assert_eq!(
                    nft.read_words(&states, &nothing.clone().closure(closure)),
                    expected
                );
            }
        }
    }
}

#[test]
fn search_until_a_goal() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);
        let words = random_words(&mut rng, num_levels);
        let words = tape_words(&words);
        let states = random_starts(&mut rng, &nft);

        let all = nft.read_words_until(&states, &words, |_, _| false);
        let num_calls = rng.random_range(1..6);
        let mut calls = 0;

        let reached = nft.read_words_until(&states, &words, |_, _| {
            calls += 1;
            calls == num_calls
        });

        assert!(calls <= num_calls);
        assert!(reached.ends.iter().all(|state| all.ends.contains(state)));
        assert!(
            reached
                .passed
                .iter()
                .all(|state| all.passed.contains(state))
        );
        assert!(calls == num_calls || reached == all);
    }
}

/// The transducer with one state, on level 0, that reads any words of the same length from its tapes.
fn loop_over_tapes(num_levels: usize) -> Nft {
    transducer(num_levels, &[0], &[(0, Symbol::DONT_CARE, 0)], 0)
}

#[test]
fn many_tapes() {
    let nft = loop_over_tapes(40);
    let word = vec![A; 3];
    let shorter = &word[1..];

    assert!(nft.accepts(vec![&word; 40]));

    let words = (0..40).fold(TapeWords::new(), |words, level| {
        let word = if level == 20 { shorter } else { &word };
        words.with_word(level, word)
    });

    assert!(!nft.accepts_with(&words));
    assert!(nft.accepts_with(&words.any_prefixes()));
}

#[test]
fn tapes_that_are_not_there() {
    let a = [A];

    for num_levels in [1, 2] {
        let nft = loop_over_tapes(num_levels);
        assert!(nft.accepts_with(&TapeWords::from_iter([&a[..0]; 3])));
        assert!(nft.accepts(vec![&a; num_levels]));
        assert!(!nft.accepts(vec![&a; num_levels - 1]));
        assert!(!nft.accepts(vec![&a[..0]; num_levels + 1]));

        let level = u32::try_from(num_levels).unwrap();
        let words = TapeWords::new().with_word(level, &a);
        assert!(!nft.accepts_with(&words));
        assert!(nft.read_words([0], &words).is_empty());
        assert!(nft.accepts_with(&words.any_prefixes()));
    }
}

#[test]
fn replaced_word() {
    let nft = loop_over_tapes(2);
    let word = [A; 2];

    let words = TapeWords::from_iter([&word[..], &word[1..]]);
    assert!(!nft.accepts_with(&words));
    assert!(nft.accepts_with(&words.with_word(1, &word)));

    let words = [(1, &word[1..]), (0, &word), (1, &word)];
    let words = words.map(|(level, word)| (Level::new(level), word));
    assert!(!nft.accepts_with(&TapeWords::from_iter(words[..2].iter().copied())));
    assert!(nft.accepts_with(&TapeWords::from_iter(words)));
}

#[test]
fn states_that_are_not_there() {
    let nft = loop_over_tapes(1);
    let state = State::from(7);
    assert_eq!(nft.read_words([state], &TapeWords::new()), [state].into());

    let word = [A];
    assert!(
        nft.read_words([state], &TapeWords::from_iter([&word]))
            .is_empty()
    );
    assert!(nft.post([state], word[0]).is_empty());
}

#[test]
fn post() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nft = random::nft(&mut rng, 2);
        let states = random_starts(&mut rng, &nft);

        for symbol in SYMBOLS {
            let expected = nft
                .automaton()
                .delta
                .transitions()
                .filter(|t| states.contains(t.source) && matches(t.symbol, symbol))
                .map(|t| t.target)
                .collect::<StateSet>();

            assert_eq!(nft.post(&states, symbol), expected);
        }
    }
}
