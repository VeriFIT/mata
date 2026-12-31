//! Accepted words, words of paths and words of given lengths.

use std::collections::BTreeSet;

use mata_core::nft::{DontCare, JumpMode, WordsOfLengthsError};
use mata_core::{Levels, Limits, Nfa, Nft, State, Symbol, Transition, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IteratorRandom;
use rand::{RngExt, SeedableRng};

use super::jumps::{read, short_nft, words_of_runs};
use super::{A, B, transducer};
use crate::{naive, random};

const SEEDS: u64 = 300;

fn transducers() -> impl Iterator<Item = Nft> {
    (1..4).flat_map(|num_levels| random::nfts(SEEDS, num_levels))
}

/// The words in another order, the shorter ones first.
fn shortest_first(words: BTreeSet<Word>) -> Vec<Word> {
    let mut words = words.into_iter().collect::<Vec<_>>();
    words.sort_by_key(Vec::len);

    words
}

/// The transducers, and the same with more final states, which can be on any level in the C++ API.
#[test]
fn accepted_words() {
    let with_finals = transducers().map(|mut nft| {
        let states = nft.automaton().states().step_by(2);
        let states = states.collect::<Vec<_>>();
        nft.automaton_mut().finals.extend(states);

        nft
    });

    for nft in transducers().chain(with_finals) {
        for max_transitions in 0..5 {
            let expected = words_of_runs(&nft, JumpMode::default(), max_transitions);

            let sorted = nft.sorted_words_up_to(max_transitions);
            assert!(sorted.eq(expected.iter().cloned()));

            let words = nft.words_up_to(max_transitions);
            assert_eq!(words.collect::<Vec<_>>(), shortest_first(expected));
        }
    }
}

#[test]
fn words_of_any_runs() {
    const MAX_ROUNDS: usize = 2;

    for nft in transducers() {
        let max_len = MAX_ROUNDS * nft.levels().num_levels();
        let expected = naive::level_words(&nft, &[Symbol::DONT_CARE], MAX_ROUNDS);
        let words = nft.words();
        let first = words.take_while(|word| word.len() <= max_len);
        assert_eq!(
            first.take(expected.len()).collect::<Vec<_>>(),
            shortest_first(expected)
        );
    }
}

#[test]
fn finite_languages() {
    for mut nft in transducers() {
        nft.trim();

        if nft.automaton().is_acyclic() {
            let max_transitions = nft.num_states();
            let mut words = nft.words();
            let count = words.by_ref().count();

            let sorted = nft.sorted_words_up_to(max_transitions);
            assert_eq!(count, sorted.count());
            assert_eq!(words.next(), None);
            assert_eq!(words.next_word(), None);
        }
    }
}

#[test]
fn length_of_a_jump() {
    let nft = transducer(3, &[0], &[(0, A, 0)], 0);
    assert!(nft.words_up_to(1).eq([vec![], vec![A; 3]]));
}

/// In the C++ API, final states can be on any level. The one on level 1 accepts the shorter word.
#[test]
fn final_state_on_an_inner_level() {
    let transitions = [(0, A, 1), (1, A, 2), (2, A, 3), (2, A, 4)];
    let mut nft = transducer(3, &[0, 0, 0, 0, 1], &transitions, 3);
    nft.automaton_mut().finals.insert(4);

    assert!(nft.words().eq([vec![A; 7], vec![A; 9]]));
}

#[test]
fn words_for_paths() {
    let mut num_words = 0;

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);

        let max_len = if nft.num_states() == 0 { 1 } else { 4 };
        let mut path = Vec::<State>::new();

        // Most steps follow a transition, if there is one.
        for _ in 0..rng.random_range(0..max_len) {
            let next = path
                .last()
                .filter(|_| rng.random_bool(0.8))
                .and_then(|&last| nft.automaton().delta[last].successors().choose(&mut rng))
                .unwrap_or_else(|| random::state(&mut rng, nft.num_states()));

            path.push(next);
        }

        let steps = path.array_windows().map(|&[source, target]| {
            let mut moves = nft.automaton().delta[source].moves();
            let (symbol, _) = moves.find(|&(_, other)| other == target)?;

            let transition = Transition::new(source, symbol, target);

            Some(read(nft.levels(), JumpMode::default(), transition))
        });

        let expected = steps.collect::<Option<Vec<_>>>().map(|read| read.concat());
        assert_eq!(nft.word_for_path(&path), expected);
        num_words += usize::from(expected.as_ref().is_some_and(|word| !word.is_empty()));
        assert_eq!(nft.word_for_path_within(&path, &Limits::NONE), Ok(expected));
    }

    assert!(num_words > 40, "{num_words}");
}

#[test]
fn split_and_joined_words() {
    let nft = |num_levels| Nft::new(Nfa::new(), Levels::empty(num_levels)).unwrap();
    let [a, b, c, d] = [0, 1, 2, 3].map(Symbol::new);
    let epsilon = Symbol::EPSILON;

    assert_eq!(
        nft(2).join_words([&[a, b], &[c, d]]),
        Some(vec![a, c, b, d])
    );
    assert_eq!(
        nft(2).split_word([a, c, b, d]),
        Some(vec![vec![a, b], vec![c, d]])
    );

    let joined = nft(3).join_words([&[a][..], &[], &[b, c]]);
    assert_eq!(joined, Some(vec![a, epsilon, b, epsilon, epsilon, c]));

    assert_eq!(nft(2).join_words([&[a]]), None);
    assert_eq!(nft(2).split_word([a, b, c]), None);
    assert_eq!(nft(2).join_words([b"", b""]), Some(vec![]));
    assert_eq!(nft(2).split_word(b""), Some(vec![vec![], vec![]]));
}

#[test]
fn joined_words() {
    // Reads ab from the first tape and cd from the second one, in turns.
    let [a, b, c, d] = [0, 1, 2, 3].map(Symbol::new);
    let nft = Nft::from_interleaved(Nfa::from_word([a, c, b, d]), 2).unwrap();

    let words: [&[Symbol]; 2] = [&[a, b], &[c, d]];
    assert!(nft.accepts(words));

    let joined = nft.join_words(words).unwrap();
    assert_eq!(nft.words().collect::<Vec<_>>(), [joined]);
}

const MAX_ROWS: usize = 3;

/// The tuples that runs of at most `MAX_ROWS` rows accept, each with `EPSILON` left out.
fn short_tuples(nft: &Nft) -> BTreeSet<Vec<Word>> {
    let num_levels = nft.levels().num_levels();

    naive::level_words(nft, &[Symbol::DONT_CARE], MAX_ROWS)
        .iter()
        .map(|word| {
            (0..num_levels)
                .map(|level| {
                    let tape = word.iter().skip(level).step_by(num_levels);

                    tape.copied()
                        .filter(|symbol| !symbol.is_epsilon())
                        .collect()
                })
                .collect()
        })
        .collect()
}

/// Whether some run reads `words`, found by a search through all numbers of symbols that were read from the tapes.
fn accepts(nft: &Nft, words: &[Word]) -> bool {
    let delta = &nft.automaton().delta;
    let start = vec![0; words.len()];
    let initial = nft.automaton().initial.iter();
    let mut open = initial
        .map(|&state| (state, start.clone()))
        .collect::<Vec<_>>();

    let mut visited = BTreeSet::new();

    while let Some((state, read)) = open.pop() {
        if !visited.insert((state, read.clone())) {
            continue;
        }

        let level = nft.levels().level(state).index();
        let is_read = read.iter().copied().eq(words.iter().map(Vec::len));

        if is_read && nft.automaton().finals.contains(state) {
            return true;
        }

        for (symbol, target) in delta[state].moves() {
            if symbol.is_epsilon() {
                open.push((target, read.clone()));
            } else if words[level].get(read[level]) == Some(&symbol) {
                let mut read = read.clone();
                read[level] += 1;
                open.push((target, read));
            }
        }
    }

    false
}

#[test]
fn random_lengths() {
    let mut num_long = 0;

    for seed in 0..400 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let mut nft = short_nft(&mut rng, num_levels);

        if nft.has_jumps() {
            let error = nft.find_words_of_lengths(&vec![0; num_levels]).unwrap_err();
            assert_eq!(error, WordsOfLengthsError::Jump);
            nft.unwind_jumps(DontCare::Keep);
        }

        let tuples = short_tuples(&nft);
        let num_choices = (MAX_ROWS + 1).pow(u32::try_from(num_levels).unwrap());

        for choice in 0..num_choices {
            let lengths = (0..num_levels)
                .scan(choice, |rest, _| {
                    let length = *rest % (MAX_ROWS + 1);
                    *rest /= MAX_ROWS + 1;

                    Some(length)
                })
                .collect::<Vec<_>>();

            let has_lengths = |words: &Vec<Word>| words.iter().map(Vec::len).eq(lengths.clone());

            match nft.find_words_of_lengths(&lengths).unwrap() {
                Some(words) => {
                    assert!(has_lengths(&words) && accepts(&nft, &words));
                    num_long += usize::from(lengths.iter().all(|&length| length > 1));
                }
                None => assert!(!tuples.iter().any(has_lengths)),
            }
        }
    }

    assert!(num_long > 100, "{num_long}");
}

/// Relates the words over 0 to the words over 1 of the same length.
fn same_length() -> Nft {
    transducer(2, &[0, 1], &[(0, A, 1), (1, B, 0)], 0)
}

#[test]
fn long_words() {
    let length = 1000;
    let words = same_length().find_words_of_lengths(&[length; 2]).unwrap();
    let expected = [A, B].map(|symbol| vec![symbol; length]);
    assert_eq!(words.as_deref(), Some(expected.as_slice()));

    let words = same_length().find_words_of_lengths(&[length, length - 1]);
    assert_eq!(words, Ok(None));
}

#[test]
fn wrong_lengths() {
    let nft = same_length();

    for lengths in [&[][..], &[1], &[1; 3]] {
        assert_eq!(
            nft.find_words_of_lengths(lengths),
            Err(WordsOfLengthsError::Count)
        );
    }

    for lengths in [[usize::MAX, 0], [usize::MAX / 2, 1], [usize::MAX / 2, 0]] {
        assert_eq!(
            nft.find_words_of_lengths(&lengths),
            Err(WordsOfLengthsError::TooLong)
        );
    }
}
