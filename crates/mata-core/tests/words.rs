//! The words that automata accept or reject, against all short words.

use std::collections::BTreeSet;
use std::iter;

use mata_core::nfa::{Epsilon, WordOrder, WordsOptions};
use mata_core::{Nfa, SparseSet, State, Symbol, Word};

use crate::epsilon::without_epsilon;
use crate::{naive, nth_state, random};

const SEEDS: u64 = 300;
const MAX_LEN: usize = 5;

const EPSILONS: [Epsilon; 2] = [Epsilon::Symbol, Epsilon::Nothing];

const SYMBOLS: [Symbol; 3] = [Symbol::new(0), Symbol::new(1), Symbol::EPSILON];

/// The symbols that a word can have.
fn letters(epsilon: Epsilon) -> Vec<Symbol> {
    let mut letters = SYMBOLS.to_vec();
    letters.retain(|&symbol| !naive::is_nothing(symbol, epsilon));

    letters
}

/// Random automata with `EPSILON` in both of its meanings, and automata for the same words without silent transitions.
fn automata() -> impl Iterator<Item = (Nfa, Epsilon, Nfa)> {
    random::nfas_with_epsilon(SEEDS).flat_map(|nfa| {
        EPSILONS.map(|epsilon| {
            let without_silent = if epsilon == Epsilon::Nothing {
                without_epsilon(&nfa)
            } else {
                nfa.clone()
            };

            (nfa.clone(), epsilon, without_silent)
        })
    })
}

#[test]
fn accepted_words() {
    let all_words = EPSILONS.map(|epsilon| naive::all_words(&letters(epsilon), MAX_LEN));

    for nfa in random::nfas_with_epsilon(SEEDS) {
        for (epsilon, words) in EPSILONS.into_iter().zip(&all_words) {
            for max_len in 0..=MAX_LEN {
                let mut accepted = words
                    .iter()
                    .filter(|word| word.len() <= max_len)
                    .filter(|word| naive::accepts(&nfa, word, epsilon))
                    .cloned()
                    .collect::<Vec<_>>();

                let options = WordsOptions {
                    max_len,
                    epsilon,
                    ..WordsOptions::default()
                };

                let found = nfa.words_with(options).collect::<Vec<_>>();
                assert_eq!(found, accepted);

                let first = nfa
                    .words_with(WordsOptions {
                        epsilon,
                        ..WordsOptions::default()
                    })
                    .take_while(|word| word.len() <= max_len);

                assert_eq!(first.take(accepted.len()).collect::<Vec<_>>(), accepted);

                accepted.sort();
                let options = WordsOptions {
                    order: WordOrder::Dictionary,
                    ..options
                };

                let sorted = nfa.words_with(options).collect::<Vec<_>>();
                assert_eq!(sorted, accepted);

                if epsilon == Epsilon::Nothing {
                    assert!(nfa.words_up_to(max_len).eq(found));
                    assert!(nfa.sorted_words_up_to(max_len).eq(accepted));
                }
            }
        }
    }
}

#[test]
fn finite_languages() {
    for (nfa, epsilon, mut without_silent) in automata() {
        without_silent.trim();

        if !without_silent.is_acyclic() {
            continue;
        }

        let options = WordsOptions {
            epsilon,
            ..WordsOptions::default()
        };

        let mut words = nfa.words_with(options);
        let count = words.by_ref().count();

        let sorted = nfa.words_with(WordsOptions {
            order: WordOrder::Dictionary,
            ..options
        });

        assert_eq!(count, sorted.count());
        assert_eq!(words.next(), None);
        assert_eq!(words.next_word(), None);
    }
}

#[test]
fn long_words() {
    const LEN: usize = 50_000;

    let mut nfa = Nfa::with_states(2);
    let word = vec![Symbol::new(3); LEN];
    let [first, last] = [0, 1].map(State::from);
    nfa.insert_word(first, &word, last).unwrap();
    nfa.initial.insert(first);
    nfa.finals.insert(last);

    assert_eq!(nfa.words().next().as_ref(), Some(&word));
    assert_eq!(nfa.words().count(), 1);
    assert_eq!(nfa.sorted_words_up_to(LEN - 1).next(), None);
    assert_eq!(nfa.find_accepted_word(), Some(word));
}

/// The least number of symbols that are no epsilon on a run to a final state.
fn shortest_len(nfa: &Nfa) -> Option<usize> {
    let words = naive::all_words(&SYMBOLS[..2], 7);

    words
        .iter()
        .find(|word| naive::accepts(nfa, word, Epsilon::Nothing))
        .map(Word::len)
}

#[test]
fn some_accepted_word() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let word = nfa.find_accepted_word();
        assert_eq!(word.is_none(), nfa.is_lang_empty());
        assert!(word.is_none_or(|word| naive::accepts(&nfa, &word, Epsilon::Nothing)));

        let word = nfa.find_accepted_word_with(Epsilon::Symbol);
        assert_eq!(word.is_none(), nfa.is_lang_empty());
        assert!(word.is_none_or(|word| naive::accepts(&nfa, &word, Epsilon::Symbol)));

        let word = nfa.find_shortest_word_with(Epsilon::Symbol);
        let first = nfa.shortest_words_with(Epsilon::Symbol).next();
        assert_eq!(word.as_ref().map(Word::len), first.as_ref().map(Word::len));
        assert!(word.is_none_or(|word| naive::accepts(&nfa, &word, Epsilon::Symbol)));

        let word = nfa.find_shortest_word();
        assert_eq!(word.is_none(), nfa.is_lang_empty());

        if let Some(word) = word {
            assert!(naive::accepts(&nfa, &word, Epsilon::Nothing));
            assert!(shortest_len(&nfa).is_none_or(|len| len == word.len()));
        }
    }
}

#[test]
fn some_and_shortest_words() {
    let mut nfa = Nfa::new();
    let [a, b, c] = [0, 1, 2].map(Symbol::new);
    let [first, second, third, last] = [0, 1, 2, 3].map(State::from);
    nfa.initial.insert(first);
    nfa.finals.insert(last);

    for (source, symbol, target) in [
        (first, a, second),
        (second, a, third),
        (third, b, first),
        (third, b, last),
        (first, c, last),
    ] {
        nfa.delta.insert(source, symbol, target);
    }

    assert!(nfa.accepts(nfa.find_accepted_word().unwrap()));
    assert_eq!(nfa.find_shortest_word(), Some(vec![c]));

    let epsilon = Epsilon::NothingFrom(b);
    let word = nfa.find_accepted_word_with(epsilon).unwrap();
    assert!(nfa.accepts_with(word, epsilon));
    assert_eq!(nfa.find_shortest_word_with(epsilon), Some(vec![]));
}

#[test]
fn some_rejected_word() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let word = nfa.find_rejected_word_by_determinization(&SYMBOLS[..2]);
        naive::check_rejected_word(&nfa, &SYMBOLS[..2], Epsilon::Symbol, word);
    }
}

#[test]
fn rejected_after_all_short_words() {
    let mut nfa = Nfa::new();
    let [a, b, c] = [0, 1, 2].map(Symbol::new);
    let [first, second, third] = [0, 1, 2].map(State::from);
    nfa.initial.insert(first);
    nfa.finals.extend([first, second]);

    for (source, symbol, target) in [
        (first, a, second),
        (first, b, first),
        (second, a, first),
        (second, b, second),
        (second, c, third),
    ] {
        nfa.delta.insert(source, symbol, target);
    }

    assert_eq!(nfa.find_rejected_word_by_determinization(&[a, b]), None);
    assert_eq!(nfa.find_rejected_word_by_determinization(&[b]), None);
    assert_eq!(nfa.find_rejected_word_by_determinization(&[]), None);

    // First, c is rejected on its own, and then only after an a.
    for _ in 0..2 {
        let word = nfa.find_rejected_word_by_determinization(&[a, b, c]);
        naive::check_rejected_word(&nfa, &[a, b, c], Epsilon::Symbol, word);
        nfa.delta.insert(first, c, first);
    }

    let empty = Nfa::new();
    assert_eq!(
        empty.find_rejected_word_by_determinization(&[]),
        Some(vec![])
    );
}

/// The accepted words among all those that are not longer than the number of states.
fn short_words(nfa: &Nfa, epsilon: Epsilon) -> Vec<Word> {
    let options = WordsOptions {
        max_len: nfa.num_states(),
        order: WordOrder::Dictionary,
        epsilon,
    };

    nfa.words_with(options).collect()
}

fn words_of_length(words: &[Word], len: usize) -> Vec<Word> {
    words
        .iter()
        .filter(|word| word.len() == len)
        .cloned()
        .collect()
}

#[test]
fn shortest_and_longest_words() {
    for (nfa, epsilon, mut without_silent) in automata() {
        let words = short_words(&nfa, epsilon);

        let shortest = words.iter().map(Vec::len).min().unwrap_or_default();
        let expected = words_of_length(&words, shortest);
        let found = nfa.shortest_words_with(epsilon).collect::<Vec<_>>();
        assert_eq!(found, expected);

        let longest = nfa
            .longest_words_with(epsilon)
            .map(|mut words| (words.by_ref().collect::<Vec<_>>(), words.next()));

        without_silent.trim();

        let expected = without_silent.is_acyclic().then(|| {
            let longest = words.iter().map(Vec::len).max().unwrap_or_default();
            (words_of_length(&words, longest), None)
        });

        assert_eq!(longest, expected);

        if epsilon == Epsilon::Nothing {
            assert!(nfa.shortest_words().eq(found));
            let expected = expected.map(|(words, _)| words);
            assert_eq!(nfa.longest_words().map(Iterator::collect), expected);
        }
    }
}

#[test]
fn shortest_words_from_states() {
    for nfa in random::nfas_with_epsilon(SEEDS) {
        let distances = nfa.distances_to_final();
        let past_the_end = nth_state(nfa.num_states());

        for state in nfa.states() {
            let mut started = nfa.clone();
            started.initial = SparseSet::from([state]);
            let expected = started.shortest_words_with(Epsilon::Symbol);
            let expected = expected.collect::<Vec<_>>();

            for states in [vec![state], vec![past_the_end, state, state]] {
                let words = nfa.shortest_words_from(&states, distances.as_slice());
                assert_eq!(words.collect::<Vec<_>>(), expected);
            }
        }

        let mut words = nfa.shortest_words_from(&[past_the_end], distances.as_slice());
        assert_eq!(words.next(), None);
    }
}

#[test]
fn accepted_symbols_and_the_empty_word() {
    for (nfa, epsilon, _) in automata() {
        let words = short_words(&nfa, epsilon);
        let symbols = words_of_length(&words, 1).concat().into_iter().collect();
        let is_only_empty = words == [Word::new()];

        assert_eq!(nfa.accepted_symbols_with(epsilon), symbols);
        assert_eq!(nfa.accepts_only_empty_word_with(epsilon), is_only_empty);

        if epsilon == Epsilon::Nothing {
            assert_eq!(nfa.accepted_symbols(), symbols);
            assert_eq!(nfa.accepts_only_empty_word(), is_only_empty);
        }
    }
}

#[test]
fn lengths_of_words() {
    const MAX_LEN: usize = 60;

    for (nfa, epsilon, without_silent) in automata() {
        // The states after every number of symbols.
        let steps = iter::successors(Some(naive::initial(&nfa)), |states| {
            let next = states
                .iter()
                .flat_map(|&state| without_silent.delta[state].successors());

            Some(next.collect::<BTreeSet<_>>())
        });

        let expected = steps
            .take(MAX_LEN)
            .enumerate()
            .filter(|(_, states)| naive::is_accepting(&without_silent, states))
            .map(|(length, _)| length)
            .collect::<Vec<_>>();

        let lengths = nfa.word_lengths_with(epsilon);
        assert!(lengths.is_sorted_by(|a, b| a.least < b.least));

        let mut found = lengths
            .iter()
            .flat_map(|lengths| {
                let count = if lengths.period == 0 { 1 } else { MAX_LEN };
                (0..count).map(|i| lengths.least + i * lengths.period)
            })
            .filter(|&length| length < MAX_LEN)
            .collect::<Vec<_>>();

        found.sort_unstable();
        assert_eq!(found, expected);

        if epsilon == Epsilon::Nothing {
            assert_eq!(nfa.word_lengths(), lengths);
        }
    }
}
