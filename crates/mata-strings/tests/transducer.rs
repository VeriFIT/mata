//! The noodles of transducers.

use std::assert_matches;
use std::collections::BTreeSet;
use std::sync::Arc;

use mata_core::nfa::Epsilon;
use mata_core::nft::{Composition, CompositionError, DontCare};
use mata_core::{
    Interval, IntervalNfa, IntervalNft, Level, Levels, Nfa, Nft, State, Symbol, Transducer, Word,
};
use mata_strings::noodles::{
    NoodleOrder, PlacedSegment, ProjectionCache, TransducerProductError, TransducerProductOptions,
    TransducerSegment, minimal_if_smaller, reads_in_one_state, transducer_noodles,
    transducer_product,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::equation::{LETTERS, all_letters};
use crate::{OVER_SYMBOLS, interval, naive, nth_state};

const SEEDS: u64 = 150;
const MAX_LEN: usize = 2;

const ALL_OPTIONS: [TransducerProductOptions; 4] = [
    options(false, false),
    options(false, true),
    options(true, false),
    options(true, true),
];

const fn options(reduces_segments: bool, splits_input: bool) -> TransducerProductOptions {
    TransducerProductOptions {
        reduces_segments,
        splits_input,
    }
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

/// Rows of an input and an output symbol between a few states.
fn transducer(rng: &mut Xoshiro256PlusPlus) -> Nft {
    let symbols = [LETTERS[0], LETTERS[1], Symbol::EPSILON];
    let num_ends = rng.random_range(1..4);
    let pick = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_ends));
    let mut automaton = Nfa::with_states(num_ends);

    for states in [&mut automaton.initial, &mut automaton.finals] {
        states.insert(pick(rng));

        if rng.random_ratio(1, 4) {
            states.insert(pick(rng));
        }
    }

    for _ in 0..rng.random_range(1..6) {
        let inner = automaton.add_state();
        let source = pick(rng);
        let [input, output] = [(); 2].map(|()| symbols[rng.random_range(0..3)]);
        automaton.delta.insert(source, input, inner);
        automaton.delta.insert(inner, output, pick(rng));
    }

    let level = |state| Level::new(u32::from(state >= num_ends));
    let levels = Levels::new(2, (0..automaton.num_states()).map(level));

    Transducer::new(automaton, levels).unwrap()
}

fn operands(rng: &mut Xoshiro256PlusPlus) -> Vec<Nfa> {
    let operand = |rng: &mut Xoshiro256PlusPlus| {
        let num_states = rng.random_range(1..3);
        let pick = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_states));
        let mut nfa = Nfa::with_states(num_states);

        for states in [&mut nfa.initial, &mut nfa.finals] {
            states.insert(pick(rng));

            if rng.random_ratio(1, 4) {
                states.insert(pick(rng));
            }
        }

        for _ in 0..rng.random_range(1..5) {
            let source = pick(rng);
            let symbol = LETTERS[rng.random_range(0..2)];
            nfa.delta.insert(source, symbol, pick(rng));
        }

        nfa
    };

    (0..rng.random_range(1..3)).map(|_| operand(rng)).collect()
}

/// All words with at most `MAX_LEN` letters.
fn short_words() -> Vec<Word> {
    let [a, b] = LETTERS;

    [&[][..], &[a], &[b], &[a, a], &[a, b], &[b, a], &[b, b]]
        .map(<[_]>::to_vec)
        .to_vec()
}

/// One word for every operand, together at most `MAX_LEN` letters.
fn splits(operands: &[Nfa]) -> Vec<Vec<Word>> {
    let mut splits = vec![Vec::new()];

    for operand in operands {
        splits = splits
            .iter()
            .flat_map(|split: &Vec<Word>| {
                let words = short_words().into_iter();

                words
                    .filter(|word| {
                        split.iter().map(Vec::len).sum::<usize>() + word.len() <= MAX_LEN
                            && naive::accepts(operand, word, Epsilon::Symbol)
                    })
                    .map(|word| [split.as_slice(), &[word]].concat())
                    .collect::<Vec<_>>()
            })
            .collect();
    }

    splits
}

type Split = (Vec<Word>, Vec<Word>);

/// The words for the operands that the noodle contains, together at most `MAX_LEN` letters on each tape.
fn splits_of_noodle(
    noodle: &[PlacedSegment],
    num_inputs: usize,
    num_outputs: usize,
) -> BTreeSet<Split> {
    let len = |words: &[Word]| words.iter().map(Vec::len).sum::<usize>();
    let empty = (
        vec![Word::new(); num_inputs],
        vec![Word::new(); num_outputs],
    );
    let mut splits = BTreeSet::from([empty]);

    for placed in noodle {
        let words = short_words();
        let pairs = words
            .iter()
            .flat_map(|input| words.iter().map(move |output| (input, output)))
            .filter(|&(input, output)| {
                accepts(&placed.segment.transducer, &[input.clone(), output.clone()])
            })
            .collect::<Vec<_>>();

        splits = splits
            .iter()
            .flat_map(|split| {
                pairs.iter().map(|&(input, output)| {
                    let (mut inputs, mut outputs) = split.clone();
                    inputs[placed.input as usize].extend(input);
                    outputs[placed.output as usize].extend(output);

                    (inputs, outputs)
                })
            })
            .filter(|(inputs, outputs)| len(inputs) <= MAX_LEN && len(outputs) <= MAX_LEN)
            .collect();
    }

    splits
}

/// Checks the noodles that `find` returns, which split the words of `inputs` and `outputs` that `nft` relates.
fn check_noodles(
    nft: &Nft,
    inputs: &[Nfa],
    outputs: &[Nfa],
    find: impl Fn(TransducerProductOptions) -> Vec<Vec<PlacedSegment>>,
) {
    let expected = splits(inputs)
        .iter()
        .flat_map(|input| {
            splits(outputs)
                .into_iter()
                .map(|output| (input.clone(), output))
        })
        .filter(|(input, output)| accepts(nft, &[input.concat(), output.concat()]))
        .collect::<BTreeSet<_>>();

    for options in ALL_OPTIONS {
        let noodles = find(options);
        let mut segments = noodles.iter().flatten();
        assert!(segments.all(|placed| !placed.segment.input.is_lang_empty()));

        let found = noodles
            .iter()
            .flat_map(|noodle| splits_of_noodle(noodle, inputs.len(), outputs.len()))
            .collect::<BTreeSet<_>>();

        assert_eq!(found, expected);
    }
}

#[test]
fn random_transducers() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nft = transducer(&mut rng);
        let inputs = operands(&mut rng);
        let outputs = operands(&mut rng);
        let order = NoodleOrder::Random { seed };

        check_noodles(&nft, &inputs, &outputs, |options| {
            let noodles = transducer_noodles(&nft, &inputs, &outputs, options, order);
            noodles.unwrap().collect()
        });
    }
}

/// Rows and jumps between a few states, where rows can share their inner states.
fn interval_transducer(rng: &mut Xoshiro256PlusPlus) -> IntervalNft {
    let labels = [
        interval(0, 0),
        interval(1, 1),
        interval(0, 1),
        Interval::EPSILON,
    ];

    let num_ends = rng.random_range(1..4);
    let num_inner = rng.random_range(1..4);
    let end = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_ends));
    let inner = |rng: &mut Xoshiro256PlusPlus| nth_state(num_ends + rng.random_range(0..num_inner));
    let label = |rng: &mut Xoshiro256PlusPlus| labels[rng.random_range(0..labels.len())];
    let mut automaton = IntervalNfa::with_states(num_ends + num_inner);
    automaton.initial.insert(end(rng));
    automaton.finals.insert(end(rng));

    for _ in 0..rng.random_range(1..6) {
        let source = end(rng);
        let target = inner(rng);
        automaton.delta.insert(source, label(rng), target);
        let source = inner(rng);
        automaton.delta.insert(source, label(rng), end(rng));
    }

    if rng.random_bool(0.7) {
        for _ in 0..rng.random_range(1..3) {
            let source = end(rng);
            let target = end(rng);
            automaton.delta.insert(source, label(rng), target);
        }
    }

    let level = |state| Level::new(u32::from(state >= num_ends));
    let levels = Levels::new(2, (0..automaton.num_states()).map(level));

    Transducer::new(automaton, levels).unwrap()
}

/// The transducer over symbols without jumps that relates the same words.
fn expanded(nft: &IntervalNft) -> Nft {
    let mut nft = nft.to_nft();
    nft.unwind_jumps(DontCare::Keep);

    nft
}

#[test]
fn random_interval_transducers() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nft = interval_transducer(&mut rng);
        let inputs = operands(&mut rng);
        let outputs = operands(&mut rng);
        assert_eq!(reads_in_one_state(&nft), reads_in_one_state(&nft.to_nft()));

        let operands = [&inputs, &outputs].map(|operands| {
            let intervals = operands.iter().map(IntervalNfa::from);
            intervals.collect::<Vec<_>>()
        });

        let [interval_inputs, interval_outputs] = &operands;
        let order = NoodleOrder::Random { seed };

        check_noodles(&expanded(&nft), &inputs, &outputs, |options| {
            let noodles =
                transducer_noodles(&nft, interval_inputs, interval_outputs, options, order);

            let expand = |placed: PlacedSegment<Interval>| PlacedSegment {
                segment: Arc::new(TransducerSegment {
                    transducer: expanded(&placed.segment.transducer),
                    input: placed.segment.input.to_nfa(),
                    output: placed.segment.output.to_nfa(),
                }),
                input: placed.input,
                output: placed.output,
            };

            noodles
                .unwrap()
                .map(|noodle| noodle.into_iter().map(expand).collect())
                .collect()
        });
    }
}

#[test]
fn tapes_of_segments() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut nft = transducer(&mut rng);
        nft.trim();
        let segment = TransducerSegment::new(nft.clone()).unwrap();

        for word in short_words() {
            let has_partner = |tape: Level| {
                // No shorter partner is enough for a transducer of this size.
                (0..12).any(|len| {
                    let mut lengths = [len; 2];
                    lengths[tape.index()] = word.len();
                    let only_word = Nfa::from_word(&word);
                    let tapes = [tape];

                    let composition = Composition {
                        keeps_levels: true,
                        ..Composition::new(&[Level::ZERO], &tapes)
                    };

                    let restricted = Nft::from(only_word).compose_with(&nft, composition);

                    restricted
                        .unwrap()
                        .find_words_of_lengths(&lengths)
                        .unwrap()
                        .is_some()
                })
            };

            let is_accepted = |words| naive::accepts(words, &word, Epsilon::Symbol);
            assert_eq!(is_accepted(&segment.input), has_partner(Level::ZERO));
            assert_eq!(is_accepted(&segment.output), has_partner(Level::new(1)));
        }
    }
}

#[test]
fn tapes_of_interval_segments() {
    let mut cache = ProjectionCache::new();

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut nft = interval_transducer(&mut rng);
        nft.trim();
        let segment = TransducerSegment::new(nft.clone()).unwrap();
        let expected = TransducerSegment::new(expanded(&nft)).unwrap();

        for (found, expected) in [
            (&segment.input, &expected.input),
            (&segment.output, &expected.output),
        ] {
            assert!(found.to_nfa().is_equivalent_to_with(expected, OVER_SYMBOLS));
            assert!(!found.delta.used_keys().contains(&Interval::EPSILON));
        }

        // The first of these calls can find the words of another segment, the second one those of the first.
        for _ in 0..2 {
            let cached = cache.segment(nft.clone()).unwrap();
            assert!(cached.input.is_identical(&segment.input));
            assert!(cached.output.is_identical(&segment.output));
        }
    }
}

/// The words of digits in which the digit number `position` from the end is 0, as an automaton with `num_loops` initial
/// states in a loop, which read any digits first.
fn zero_before_end(position: usize, num_loops: usize) -> IntervalNfa {
    let digits = interval(0, 9);
    let mut nfa = IntervalNfa::new();

    for index in 0..num_loops {
        let next = (index + 1) % num_loops;
        nfa.initial.insert(nth_state(index));
        nfa.delta.insert(nth_state(index), digits, nth_state(next));
        nfa.delta
            .insert(nth_state(index), interval(0, 0), nth_state(num_loops));
    }

    for index in num_loops + 1..num_loops + position {
        nfa.delta
            .insert(nth_state(index - 1), digits, nth_state(index));
    }

    nfa.finals.insert(nth_state(num_loops + position - 1));

    nfa
}

#[test]
fn smaller_minimal_automata() {
    // The minimal automaton has 2^position states.
    for (position, num_loops) in (1..=100)
        .map(|num_loops| (3, num_loops))
        .chain([(7, 60), (30, 100)])
    {
        let nfa = zero_before_end(position, num_loops);

        if let Some(minimal) = minimal_if_smaller(&nfa) {
            assert_eq!(minimal.num_states(), 1 << position);
            assert!(minimal.num_states() < nfa.num_states());
            assert!(minimal.is_equivalent_to_with(&nfa, OVER_SYMBOLS));
        }
    }

    assert!(minimal_if_smaller(&zero_before_end(3, 100)).is_some());

    // It is minimal already.
    let word = (0..70).map(Symbol::new).collect::<Vec<_>>();
    assert!(minimal_if_smaller(&IntervalNfa::from_word(&word)).is_none());

    let without_words = IntervalNfa::with_states(100);
    assert!(minimal_if_smaller(&without_words).is_some_and(|minimal| minimal.is_lang_empty()));
}

/// Reads one letter and writes the same one.
fn identity() -> Nft {
    let [start, after_a, after_b] = [0, 1, 2].map(State::from);
    let mut automaton = Nfa::with_states(3);
    automaton.initial.insert(start);
    automaton.finals.insert(start);

    for (letter, inner) in LETTERS.into_iter().zip([after_a, after_b]) {
        automaton.delta.insert(start, letter, inner);
        automaton.delta.insert(inner, letter, start);
    }

    Nft::new(automaton, Levels::new(2, [0, 1, 1])).unwrap()
}

#[test]
fn noodles_share_segments() {
    let any = all_letters();

    let noodles = |order| {
        let operands = [&any, &any, &any];
        let options = TransducerProductOptions::default();

        transducer_noodles(&identity(), operands, operands, options, order).unwrap()
    };

    let count_segments = |noodles: &[Vec<PlacedSegment>]| {
        let segments = noodles.iter().flatten();
        let addresses = segments.map(|placed| Arc::as_ptr(&placed.segment));

        addresses.collect::<BTreeSet<_>>().len()
    };

    let all: Vec<_> = noodles(NoodleOrder::Forward).collect();
    let num_segments = all.iter().map(Vec::len).sum::<usize>();
    assert!(count_segments(&all) < num_segments / 2);
}

/// The first output takes a part of the input, and the order says whether it starts with the shortest or the longest.
#[test]
fn order_of_noodles() {
    let letter = LETTERS[0];
    let input = Nfa::from_word([letter; 2]);
    let mut output = Nfa::from_word(b"");
    output.delta.insert(0, letter, 0);

    for (order, expected) in [
        (NoodleOrder::SmallestFirst, [0, 1, 2]),
        (NoodleOrder::LargestFirst, [2, 1, 0]),
    ] {
        let options = TransducerProductOptions::default();
        let sides = [&output, &output];
        let noodles = transducer_noodles(&identity(), [&input], sides, options, order).unwrap();

        let lens = noodles.map(|noodle| {
            let first = noodle.iter().filter(|part| part.output == 0);
            let words = first.flat_map(|part| part.segment.output.shortest_words());

            words.map(|word| word.len()).sum::<usize>()
        });

        assert_eq!(lens.collect::<Vec<_>>(), expected);
    }
}

#[test]
fn transducers_without_noodles() {
    let word = |letter| Nfa::from_word([letter]);
    let [a, b] = LETTERS.map(word);
    let nft = identity();

    let nothing = Nfa::new();

    let without_noodles = [
        (vec![], vec![&a]),
        (vec![&a], vec![]),
        (vec![&a], vec![&b]),
        (vec![&a], vec![&a, &a]),
        (vec![&nothing], vec![&a]),
        (vec![&a], vec![&nothing]),
    ];

    for options in ALL_OPTIONS {
        for (inputs, outputs) in without_noodles.clone() {
            let order = NoodleOrder::default();
            let mut noodles = transducer_noodles(&nft, inputs, outputs, options, order).unwrap();

            assert!(noodles.next().is_none());
        }

        let product = transducer_product(&nft, [&a, &b], [&a, &b], options);
        assert!(product.unwrap().is_some());
    }
}

#[test]
fn reduced_product() {
    // The transducer first reads and writes nothing, and then two paths do the same.
    let states = [0, 1, 2, 3, 4, 5, 6].map(State::from);
    let [start, inner, middle, left, left_end, right, right_end] = states;
    let [a, b] = LETTERS;
    let mut automaton = Nfa::with_states(states.len());
    automaton.initial.insert(start);
    automaton.finals.extend([left_end, right_end]);

    for (source, symbol, target) in [
        (start, Symbol::EPSILON, inner),
        (inner, Symbol::EPSILON, middle),
        (middle, a, left),
        (left, b, left_end),
        (middle, a, right),
        (right, b, right_end),
    ] {
        automaton.delta.insert(source, symbol, target);
    }

    let levels = Levels::new(2, [0, 1, 0, 1, 0, 1, 0]);
    let nft = Nft::new(automaton, levels).unwrap();
    let [input, output] = LETTERS.map(|letter| Nfa::from_word([letter]));

    let [plain, reduced] = [false, true].map(|reduces_segments| {
        let product =
            transducer_product(&nft, [&input], [&output], options(reduces_segments, false));

        product.unwrap().unwrap().num_states()
    });
    assert!(reduced < plain);
}

#[test]
fn wrong_transducers() {
    let a = Nfa::from_word([LETTERS[0]]);

    for num_levels in [1, 3] {
        let nft = Nft::empty_word(num_levels).unwrap();
        let error = transducer_product(&nft, [&a], [&a], ALL_OPTIONS[0]).unwrap_err();
        assert_eq!(error, TransducerProductError::NumLevels { num_levels });
    }

    // A jump from level 0 to level 0.
    let [p, q] = [0, 1].map(State::from);
    let mut automaton = Nfa::new();
    automaton.delta.insert(p, LETTERS[0], q);
    automaton.initial.insert(p);
    automaton.finals.insert(q);
    let nft = Nft::new(automaton, Levels::new(2, [Level::ZERO; 2])).unwrap();

    for options in ALL_OPTIONS {
        let error = transducer_product(&nft, [&a], [&a], options).unwrap_err();
        assert_matches!(
            error,
            TransducerProductError::Composition(CompositionError::Jump { .. })
        );
    }

    let error = TransducerSegment::new(a.into()).unwrap_err();
    assert_eq!(error, TransducerProductError::NumLevels { num_levels: 1 });
}
