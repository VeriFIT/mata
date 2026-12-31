//! Replacing the matches of patterns in words, over symbols and over intervals.

use std::collections::BTreeSet;

use mata_core::nfa::Epsilon;
use mata_core::{
    Interval, IntervalNfa, IntervalNft, Key, Level, Nfa, Nft, Symbol, Transducer, Transition, Word,
};
use mata_regex::RegexProgram;
use mata_strings::replace::{
    IntervalReplacer, NotInAlphabet, ReplaceMode, Replacer, ReservedSymbol,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{interval, naive, random};

const MODES: [ReplaceMode; 2] = [ReplaceMode::Single, ReplaceMode::All];

/// The symbols of the random automata and one more.
const LETTERS: [Symbol; 4] = [
    Symbol::new(0),
    Symbol::new(1),
    Symbol::new(2),
    Symbol::new(3),
];

/// A symbol that no alphabet has.
const FOREIGN: Symbol = Symbol::new(9);

fn word(text: &str) -> Word {
    text.bytes().map(Symbol::from).collect()
}

/// All words that the transducer relates to `input`.
fn outputs<K: Key>(nft: &Transducer<K>, input: &[Symbol]) -> BTreeSet<Word> {
    assert_eq!(nft.levels().num_levels(), 2);

    let append = |output: &Word, symbol: Symbol| {
        let mut output = output.clone();
        output.extend((!symbol.is_epsilon()).then_some(symbol));

        output
    };

    let mut stack = nft
        .automaton()
        .initial
        .iter()
        .map(|&state| (state, 0, Word::new()))
        .collect::<Vec<_>>();

    let mut visited = BTreeSet::new();
    let mut outputs = BTreeSet::new();

    while let Some((state, position, output)) = stack.pop() {
        if !visited.insert((state, position, output.clone())) {
            continue;
        }

        if position == input.len() && nft.automaton().finals.contains(state) {
            outputs.insert(output.clone());
        }

        let is_reading = nft.levels().level(state) == Level::ZERO;

        for (key, target) in nft.automaton().delta[state].moves() {
            let is_jump = is_reading && nft.levels().level(target) == Level::ZERO;
            let symbols = key.first_symbol()..=key.last_symbol();

            let (symbol, next) = if !is_reading || key.is_epsilon() {
                assert_eq!(symbols.start(), symbols.end());
                (*symbols.start(), position)
            } else if let Some(symbol) = input.get(position)
                && symbols.contains(symbol)
            {
                (*symbol, position + 1)
            } else {
                continue;
            };

            let output = if is_reading && !is_jump {
                output.clone()
            } else {
                append(&output, symbol)
            };

            stack.push((target, next, output));
        }
    }

    outputs
}

/// Replaces the first or all matches, each of them the shortest one at its start.
fn replaced(
    input: &[Symbol],
    is_match: impl Fn(&[Symbol]) -> bool,
    replacement: &[Symbol],
    mode: ReplaceMode,
) -> Word {
    let min_len = usize::from(mode == ReplaceMode::All);
    let mut output = Word::new();
    let mut start = 0;

    while start <= input.len() {
        let end = (start + min_len..=input.len()).find(|&end| is_match(&input[start..end]));

        if let Some(end) = end {
            output.extend(replacement);
            start = end;

            if mode == ReplaceMode::Single {
                break;
            }
        } else {
            output.extend(input.get(start));
            start += 1;
        }
    }

    output.extend(input.iter().skip(start));

    output
}

/// Checks what the transducer does with all short words over `alphabet` and with some that have another symbol.
fn check<K: Key>(
    nft: &Transducer<K>,
    alphabet: &[Symbol],
    is_match: impl Fn(&[Symbol]) -> bool,
    replacement: &[Symbol],
    mode: ReplaceMode,
) {
    nft.check_levels().unwrap();
    let max_len = if alphabet.len() < 3 { 6 } else { 4 };

    for input in naive::all_words(alphabet, max_len) {
        let expected = replaced(&input, &is_match, replacement, mode);
        assert_eq!(outputs(nft, &input), BTreeSet::from([expected]));
    }

    for foreign in [&[FOREIGN][..], &[LETTERS[0], FOREIGN]] {
        assert_eq!(outputs(nft, foreign), BTreeSet::new());
    }
}

/// Checks that every state is on a run and that no transition is a jump.
fn check_form(nft: &Nft) {
    assert_eq!(nft.clone().trim().num_new_states(), nft.num_states());
    assert!(!nft.has_jumps());
}

fn check_languages(languages: impl IntoIterator<Item = Nfa>) {
    for (index, nfa) in languages.into_iter().enumerate() {
        // Symbols of the language can be missing in the alphabet, and the other way round.
        let alphabet = &LETTERS[..=index % 4];
        let replacement = &[LETTERS[1], FOREIGN, LETTERS[0]][..index % 3];

        for mode in MODES {
            let replacer = Replacer::new(alphabet.iter().copied(), mode);
            let nft = replacer.replace(&nfa, replacement).unwrap();
            let is_match = |word: &[Symbol]| naive::accepts(&nfa, word, Epsilon::Nothing);
            check(&nft, alphabet, is_match, replacement, mode);
            check_form(&nft);
            assert!(nft.is_identical(&replacer.replace(nfa.clone(), replacement).unwrap()));
        }
    }
}

/// Small automata, since the number of matches that can start at a place is exponential.
fn random_automata(count: usize) -> impl Iterator<Item = Nfa> {
    (0..)
        .map(|seed| {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

            match seed % 3 {
                0 => random::nfa(&mut rng),
                1 => random::dfa(&mut rng, false),
                _ => random::dfa(&mut rng, true),
            }
        })
        .filter(|nfa| nfa.num_states() < 6)
        .take(count)
}

/// Random automata in which one letter has become `EPSILON`.
fn automata_with_epsilon(count: usize) -> impl Iterator<Item = Nfa> {
    random_automata(count).map(|nfa| Nfa {
        delta: nfa
            .delta
            .transitions()
            .map(|transition| match transition.symbol {
                symbol if symbol == LETTERS[1] => Transition {
                    symbol: Symbol::EPSILON,
                    ..transition
                },
                _ => transition,
            })
            .collect(),
        ..nfa
    })
}

#[test]
fn replacing_words() {
    let alphabet = &LETTERS[..2];

    for (index, pattern) in naive::all_words(alphabet, 5).into_iter().enumerate() {
        let replacement = &[LETTERS[0], LETTERS[1], FOREIGN][..(index + 1) % 4];

        for mode in MODES {
            // Every place would be a match of the empty word.
            let is_match = |word: &[Symbol]| word == pattern;
            let replacer = Replacer::new(alphabet.iter().copied(), mode);
            let nft = replacer.replace(&pattern, replacement).unwrap();
            check(&nft, alphabet, is_match, replacement, mode);
            check_form(&nft);
        }
    }
}

#[test]
fn alphabet_in_any_order() {
    for mode in MODES {
        let replacer = Replacer::new(word("cbabca"), mode);
        let nft = replacer.replace(&word("ab"), word("c")).unwrap();
        assert_eq!(outputs(&nft, &word("bab")), BTreeSet::from([word("bc")]));
    }
}

#[test]
fn replacing_long_words() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);

    for _ in 0..60 {
        let num_letters = rng.random_range(1..4);
        let mut random_word = |len: usize| {
            (0..len)
                .map(|_| LETTERS[rng.random_range(0..num_letters)])
                .collect::<Word>()
        };

        let pattern = random_word(10);
        let between = [(); 3].map(|()| random_word(3));
        let start = &pattern[..7];
        let input = [&between[0], start, &pattern, &between[1], &pattern, start].concat();

        for mode in MODES {
            let replacer = Replacer::new(LETTERS, mode);
            let nft = replacer.replace(&pattern, &between[2]).unwrap();
            let is_match = |word: &[Symbol]| word == pattern;
            let expected = replaced(&input, is_match, &between[2], mode);
            assert_eq!(outputs(&nft, &input), BTreeSet::from([expected]));
        }
    }
}

#[test]
fn replacing_languages() {
    check_languages(random_automata(100));
    check_languages(automata_with_epsilon(100));
}

#[test]
fn replacing_special_languages() {
    let epsilon = Nfa::from_word(b"");
    let any = Nfa::universal(LETTERS);
    let mut no_finals = Nfa::from_word([LETTERS[0]]);
    no_finals.finals.clear();

    check_languages([Nfa::new(), epsilon, any, no_finals]);
}

#[test]
fn patterns_without_matches() {
    let replacement = [FOREIGN];

    let check_identity = |nft: &Nft, mode| {
        check(nft, &LETTERS, |_| false, &replacement, mode);
        check_form(nft);
    };

    for mode in MODES {
        let nft = Replacer::new(LETTERS, mode).replace(Nfa::new(), replacement);
        check_identity(&nft.unwrap(), mode);
    }

    let mode = ReplaceMode::All;
    let nft = Replacer::new(LETTERS, mode).replace(b"", replacement);
    check_identity(&nft.unwrap(), mode);
}

#[test]
fn replacing_symbols() {
    let alphabet = &LETTERS[..3];

    for symbol in alphabet {
        for replacement in [&[][..], &[FOREIGN], &[*symbol], &LETTERS[..3]] {
            for mode in MODES {
                let replacer = Replacer::new(alphabet.iter().copied(), mode);
                let nft = replacer.replace(*symbol, replacement).unwrap();
                check(&nft, alphabet, |word| word == [*symbol], replacement, mode);
                check_form(&nft);
            }
        }
    }
}

#[test]
fn foreign_symbols() {
    let alphabet = &[LETTERS[0], LETTERS[2]];

    for mode in MODES {
        let replacer = Replacer::new(alphabet.iter().copied(), mode);

        for symbol in [LETTERS[1], FOREIGN] {
            let error = replacer.replace(symbol, b"").unwrap_err();
            assert_eq!(error, NotInAlphabet { symbol });

            for pattern in [&[symbol][..], &[LETTERS[0], symbol, LETTERS[0]]] {
                let nft = replacer.replace(pattern, LETTERS).unwrap();
                check(&nft, alphabet, |_| false, &LETTERS, mode);
                check_form(&nft);
            }
        }
    }

    let nothing = Replacer::new(b"", ReplaceMode::Single);
    let nft = nothing.replace(&LETTERS, b"").unwrap();
    assert_eq!(outputs(&nft, &[]), BTreeSet::from([Word::new()]));
    assert_eq!(outputs(&nft, &LETTERS), BTreeSet::new());
}

#[test]
fn patterns_of_regular_expressions() {
    let program = "a+b".parse::<RegexProgram>().unwrap();
    let [alphabet, replacement] = ["abc", "bXa"].map(word);
    let [a, b] = [alphabet[0], alphabet[1]];

    let is_match = |word: &[Symbol]| {
        word.len() > 1 && word.ends_with(&[b]) && word[..word.len() - 1].iter().all(|&s| s == a)
    };

    for mode in MODES {
        let replacer = Replacer::new(alphabet.iter().copied(), mode);
        let nft = replacer.replace(&program, &replacement).unwrap();
        check(&nft, &alphabet, is_match, &replacement, mode);
    }
}

#[test]
fn size_for_a_long_word() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let alphabet = (0..200).map(Symbol::new).collect::<Vec<_>>();
    let len = 20;

    for num_letters in 1..4 {
        let word = (0..len).map(|_| LETTERS[rng.random_range(0..num_letters)]);
        let word = word.collect::<Word>();

        for mode in MODES {
            let nft = Replacer::new(alphabet.iter().copied(), mode).replace(&word, b"");
            // Every state and symbol of the word may write what was read. The rest of the alphabet is only copied.
            let max_written = 2 * len * len * (num_letters + 1);
            assert!(nft.unwrap().num_states() < 2 * alphabet.len() + max_written);
        }
    }
}

#[test]
fn size_for_a_language() {
    let everything = Nfa::universal(LETTERS);

    for nfa in random_automata(150) {
        let minimal = nfa.minimize();
        // These words start with a shorter match.
        let longer = nfa.concat(&everything);

        for mode in MODES {
            let replacer = Replacer::new(LETTERS, mode);
            let size = |language: &Nfa| replacer.replace(language, b"").unwrap().num_states();
            assert_eq!(size(&nfa), size(&minimal));

            // The empty word is only a match in one of the modes.
            if mode == ReplaceMode::Single || !nfa.accepts(Word::new()) {
                assert_eq!(size(&nfa), size(&longer));
            }
        }
    }
}

#[test]
fn greatest_symbols() {
    let alphabet = [u32::MAX - 2, u32::MAX - 3, 1].map(Symbol::new);
    let pattern = [alphabet[0], alphabet[2]];
    let is_match = |word: &[Symbol]| word == pattern;

    for mode in MODES {
        let replacer = Replacer::new(alphabet, mode);
        let nft = replacer.replace(&pattern, [LETTERS[0]]).unwrap();
        check(&nft, &alphabet, is_match, &[LETTERS[0]], mode);
    }
}

#[test]
fn replacing_in_texts() {
    let all = Replacer::new(word("abcf"), ReplaceMode::All);
    let single = Replacer::new(word("abcf"), ReplaceMode::Single);

    for (replacer, pattern, replacement, input, output) in [
        (&all, "a+b+c", "", "aaabbccbac", "cbac"),
        (&all, "a+b+c", "d", "aaabbccbababcabcb", "dcbabddb"),
        (&single, "a+b+c", "", "aaabbccbababcabcb", "cbababcabcb"),
        (&single, "a+b+c", "d", "cab", "cab"),
        (&all, "cb+a+", "ddd", "acbab", "adddb"),
        (&all, "cb+a+", "d", "cbbaacbacb", "dadcb"),
        (&all, "a", "f", "faa", "fff"),
    ] {
        let nft = replacer.replace(mata_regex::parse(pattern).unwrap(), word(replacement));
        let expected = BTreeSet::from([word(output)]);
        assert_eq!(outputs(&nft.unwrap(), &word(input)), expected);
    }

    for (replacer, pattern, replacement, input, output) in [
        (&all, "abcc", "a", "aaabaaabccaabcca", "aaabaaaaaa"),
        (&single, "abcc", "bbb", "aaabaaabccaabcc", "aaabaabbbaabcc"),
        (&all, "aabac", "d", "aaabaaabaca", "aaabada"),
        (&all, "abcc", "a", "cab", "cab"),
        (&all, "abcc", "a", "cabb", "cabb"),
        (&single, "", "ab", "ca", "abca"),
    ] {
        let nft = replacer.replace(&word(pattern), word(replacement));
        let expected = BTreeSet::from([word(output)]);
        assert_eq!(outputs(&nft.unwrap(), &word(input)), expected);
    }
}

fn interval_replacer(alphabet: &[Symbol], mode: ReplaceMode) -> IntervalReplacer {
    let intervals = alphabet.iter().copied().map(Interval::from);
    IntervalReplacer::new(intervals, mode).unwrap()
}

#[test]
fn replacing_words_over_intervals() {
    let alphabet = &LETTERS[..2];

    for (index, pattern) in naive::all_words(alphabet, 5).into_iter().enumerate() {
        let replacement = &[LETTERS[0], LETTERS[1], FOREIGN][..(index + 1) % 4];

        for mode in MODES {
            let nft = interval_replacer(alphabet, mode).replace(&pattern, replacement);
            let is_match = |word: &[Symbol]| word == pattern;
            check(&nft.unwrap(), alphabet, is_match, replacement, mode);
        }
    }
}

fn check_interval_languages(languages: impl IntoIterator<Item = Nfa>) {
    for (index, nfa) in languages.into_iter().enumerate() {
        // Symbols of the language can be missing in the alphabet, and the other way round.
        let alphabet = &LETTERS[..=index % 4];
        let replacement = &[LETTERS[1], FOREIGN, LETTERS[0]][..index % 3];

        for mode in MODES {
            let nft =
                interval_replacer(alphabet, mode).replace(IntervalNfa::from(&nfa), replacement);
            let is_match = |word: &[Symbol]| naive::accepts(&nfa, word, Epsilon::Nothing);
            check(&nft.unwrap(), alphabet, is_match, replacement, mode);
        }
    }
}

#[test]
fn replacing_languages_over_intervals() {
    check_interval_languages(random_automata(100));
    check_interval_languages(automata_with_epsilon(100));

    let without_words = Nfa::new();
    let only_empty_word = Nfa::from_word(b"");
    let symbols = Nfa::universal(LETTERS);
    check_interval_languages([without_words, only_empty_word, symbols]);
}

#[test]
fn replacing_symbols_over_intervals() {
    let alphabet = &LETTERS[..3];

    for mode in MODES {
        let replacer = interval_replacer(alphabet, mode);

        for symbol in alphabet {
            for replacement in [&[][..], &[FOREIGN], &[*symbol], &LETTERS[..3]] {
                let nft = replacer.replace(*symbol, replacement);
                let is_match = |word: &[Symbol]| word == [*symbol];
                check(&nft.unwrap(), alphabet, is_match, replacement, mode);
            }
        }

        let error = replacer.replace(FOREIGN, b"").unwrap_err();
        assert_eq!(error, NotInAlphabet { symbol: FOREIGN });

        for pattern in [&[FOREIGN][..], &[LETTERS[0], FOREIGN, LETTERS[0]]] {
            let nft = replacer.replace(pattern, LETTERS).unwrap();
            check(&nft, alphabet, |_| false, &LETTERS, mode);
        }
    }
}

#[test]
fn wide_alphabets() {
    let [a, b, c, d] = [3, 100, 95, 1 << 30].map(Symbol::new);

    let mut language = IntervalNfa::from_word([a, b]);
    language.delta.insert(1, interval(90, 99), 2);

    let transducers = |last: u32| -> [IntervalNft; 2] {
        let alphabet = [interval(10, last), interval(0, 5)];
        let replacer = IntervalReplacer::new(alphabet, ReplaceMode::All).unwrap();
        let by_word = replacer.replace(&[a, b], [d]).unwrap();
        let by_language = replacer.replace(&language, [d]).unwrap();

        [by_word, by_language]
    };

    let size = |nft: &IntervalNft| (nft.num_states(), nft.automaton().delta.num_transitions());
    let [by_word, by_language] = transducers(1 << 31);
    assert_eq!(
        transducers(1000).each_ref().map(size),
        [&by_word, &by_language].map(size)
    );

    for (input, from_word, from_language) in [
        (vec![a, a, b, b], vec![a, d, b], vec![a, d, b]),
        (vec![a, c], vec![a, c], vec![d]),
        (vec![a, d, a], vec![a, d, a], vec![a, d, a]),
    ] {
        assert_eq!(outputs(&by_word, &input), BTreeSet::from([from_word]));
        assert_eq!(
            outputs(&by_language, &input),
            BTreeSet::from([from_language])
        );
    }
}

#[test]
fn alphabets_with_reserved_symbols() {
    for reserved in [
        interval(0, u32::MAX - 1),
        Symbol::DONT_CARE.into(),
        Interval::EPSILON,
    ] {
        let replacer = IntervalReplacer::new([interval(1, 2), reserved], ReplaceMode::All);
        assert_eq!(replacer.unwrap_err(), ReservedSymbol);
    }

    let last = Interval::from(Symbol::new(u32::MAX - 2));
    assert!(IntervalReplacer::new([last], ReplaceMode::All).is_ok());

    let nothing = IntervalReplacer::new(b"", ReplaceMode::Single).unwrap();
    let nft = nothing.replace(&LETTERS, b"").unwrap();
    assert_eq!(outputs(&nft, &[]), BTreeSet::from([Word::new()]));
    assert_eq!(outputs(&nft, &LETTERS), BTreeSet::new());
}
