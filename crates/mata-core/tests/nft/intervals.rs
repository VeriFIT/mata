//! Transducers over intervals against the transducers over symbols that they stand for.

use std::collections::BTreeSet;
use std::iter;

use mata_core::alphabet::Numbers;
use mata_core::delta::Entry;
use mata_core::nfa::DotOptions;
use mata_core::nft::{DontCare, EpsilonClosure, IntervalNftReader, NftPartition, TapeWords};
use mata_core::{
    Automaton, Delta, Interval, IntervalNfa, IntervalNft, IntervalSet, Level, Nft, State, Symbol,
    Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::{A, B, random_starts, transducer};
use crate::intervals::{check_joined, random_interval};
use crate::text::printed_names;
use crate::{interval, nth_state, random};

/// The symbols of the random intervals and some others.
const SYMBOLS: [Symbol; 8] = [
    A,
    B,
    Symbol::new(3),
    Symbol::new(4),
    Symbol::new(9),
    Symbol::new(u32::MAX - 2),
    Symbol::DONT_CARE,
    Symbol::EPSILON,
];

fn random_nft(rng: &mut Xoshiro256PlusPlus) -> IntervalNft {
    let num_levels = rng.random_range(1..4);
    random::transducer(rng, num_levels, random_interval)
}

fn random_symbol(rng: &mut Xoshiro256PlusPlus) -> Symbol {
    SYMBOLS[rng.random_range(0..SYMBOLS.len())]
}

fn random_levels(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Vec<Level> {
    Level::all(num_levels)
        .filter(|_| rng.random_bool(0.5))
        .collect()
}

#[track_caller]
fn check_equal(nft: &IntervalNft, expected: &Nft) {
    let expanded = nft.to_nft();
    assert!(expanded.is_identical(expected), "{nft:?}\n{expected:?}");
    assert_eq!(nft.num_states(), expected.num_states());
    check_joined(nft.automaton());
}

/// Compares only the words and the number of states.
#[track_caller]
fn check_alike(nft: &IntervalNft, expected: &Nft) {
    let expanded = nft.to_nft();
    assert_eq!(
        expanded.is_equivalent_to_with(expected, DontCare::Keep),
        Ok(true),
        "{nft:?}\n{expected:?}"
    );
    assert_eq!(nft.num_states(), expected.num_states());
    check_joined(nft.automaton());
}

#[test]
fn partitions() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..1000 {
        let nft = random_nft(&mut rng);
        let others = [(); 2].map(|()| random_interval(&mut rng));
        let labels = nft.automaton().delta.used_keys().iter().copied();

        for partition in [
            labels.chain(others).collect::<NftPartition>(),
            nft.separated_intervals().chain(others).collect(),
        ] {
            let numbered = partition.to_nft(&nft);
            check_equal(&partition.from_nft(&numbered).unwrap(), &nft.to_nft());

            let max_number = u32::try_from(partition.num_classes()).unwrap();
            let is_number = |symbol: Symbol| {
                symbol.value() < max_number
                    || [Symbol::DONT_CARE, Symbol::EPSILON].contains(&symbol)
            };
            assert!(
                numbered
                    .automaton()
                    .delta
                    .used_keys()
                    .iter()
                    .copied()
                    .all(is_number)
            );

            for interval in others {
                let numbers = partition.to_symbols([interval]);
                let symbols = numbers
                    .iter()
                    .flat_map(|&number| partition.interval(number).unwrap().symbols());

                assert!(symbols.eq(interval.symbols()));
            }
        }
    }
}

#[test]
fn separated_jump() {
    let transitions = [(0, interval(5, 7), 0), (0, interval(8, 9), 1)];
    let nft: IntervalNft = transducer(2, &[0, 1], &transitions, 0);
    let expected = [(5, 5), (6, 6), (7, 7), (8, 9)].map(|(start, end)| interval(start, end));
    assert!(nft.separated_intervals().eq(expected));
}

/// Unwinding jumps on numbers is right only if every symbol of a jump has a class of its own.
#[test]
fn separated_intervals() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);

    for _ in 0..1000 {
        let nft = random_nft(&mut rng);
        let partition = nft.separated_intervals().collect::<NftPartition>();

        let mut numbered = partition.to_nft(&nft);
        numbered.unwind_jumps(DontCare::Keep);
        numbered.wind_jumps();
        numbered.trim();

        let mut expected = nft.to_nft();
        expected.unwind_jumps(DontCare::Keep);
        expected.wind_jumps();
        expected.trim();

        check_equal(&partition.from_nft(&numbered).unwrap(), &expected);
    }
}

#[test]
fn classes_of_special_symbols() {
    let partition = NftPartition::from_iter([interval(5, u32::MAX - 1)]);

    assert_eq!(partition.num_classes(), 2);
    assert_eq!(partition.number(7_u32), Symbol::new(1));
    assert_eq!(partition.interval(1_u32), Some(interval(5, u32::MAX - 2)));
    assert_eq!(partition.interval(2_u32), None);

    let numbers = |interval: Interval| partition.numbers(interval).collect::<Vec<_>>();

    for symbol in [Symbol::DONT_CARE, Symbol::EPSILON] {
        assert_eq!(partition.number(symbol), symbol);
        assert_eq!(partition.interval(symbol), Some(symbol.into()));
        assert_eq!(numbers(symbol.into()), [symbol]);
    }

    assert_eq!(
        numbers(interval(0, u32::MAX - 1)),
        [Symbol::new(0), Symbol::new(1), Symbol::DONT_CARE]
    );
    assert_eq!(partition.to_word([1_u32, 2_u32]), None);
    assert_eq!(
        partition.to_word([Symbol::new(1), Symbol::EPSILON]),
        Some(vec![Symbol::new(5), Symbol::EPSILON])
    );
}

/// Two transducers with the same number of levels.
fn pairs() -> impl Iterator<Item = (Xoshiro256PlusPlus, [IntervalNft; 2])> {
    (0..1000).map(|seed| {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nfts = [(); 2].map(|()| random::transducer(&mut rng, num_levels, random_interval));

        (rng, nfts)
    })
}

#[test]
fn appended() {
    for (mut rng, [first, second]) in pairs() {
        let epsilon = random_symbol(&mut rng);
        let wide = [&first, &second].map(IntervalNft::to_nft);

        let mut union = first.clone();
        union.unite(second.clone()).unwrap();
        let mut expected = wide[0].clone();
        expected.unite(wide[1].clone()).unwrap();
        check_equal(&union, &expected);

        let mut concatenation = first.clone();
        concatenation.append(second.clone()).unwrap();
        let mut expected = wide[0].clone();
        expected.append(wide[1].clone()).unwrap();
        check_equal(&concatenation, &expected);

        let mut concatenation = first.clone();
        concatenation.append_over(second.clone(), epsilon).unwrap();

        let mut expected = wide[0].clone();
        expected.append_over(wide[1].clone(), epsilon).unwrap();
        check_equal(&concatenation, &expected);

        let exponent = rng.random_range(0..4);
        check_equal(&second.power(exponent), &wide[1].clone().power(exponent));
    }
}

#[test]
fn removed_epsilon() {
    for (mut rng, [mut nft, _]) in pairs() {
        let epsilon = random_symbol(&mut rng);
        let mut expected = nft.to_nft();
        assert_eq!(nft.can_read_only(epsilon), expected.can_read_only(epsilon));
        assert_eq!(nft.has_epsilon_cycle(), expected.has_epsilon_cycle());

        nft.remove_epsilon(epsilon);
        expected.remove_epsilon(epsilon);
        check_equal(&nft, &expected);
    }
}

/// A round goes only if its intervals have no other symbols, whose words would be lost.
#[test]
fn rounds_with_other_symbols() {
    let [start, inner] = [0, 1].map(State::from);
    let [epsilon, wide] = [interval(1, 1), interval(0, 1)];

    for (first, second, is_removed) in [
        (wide, epsilon, false),
        (epsilon, wide, false),
        (epsilon, epsilon, true),
    ] {
        let mut nft = IntervalNft::empty_word(2).unwrap();
        nft.insert_word(start, [first, second], start).unwrap();

        nft.remove_epsilon(1_u32);
        assert_eq!(nft.automaton().delta[start].is_empty(), is_removed);
        assert_eq!(nft.automaton().delta[inner].is_empty(), is_removed);
    }
}

#[test]
fn changed_levels() {
    for (mut rng, [nft, _]) in pairs() {
        let num_levels = nft.levels().num_levels();
        let wide = nft.to_nft();
        check_equal(&nft.reverted(), &wide.reverted());
        check_alike(&nft.inverted(), &wide.inverted());

        let levels = random_levels(&mut rng, num_levels);
        let projection = nft.project_out(&levels);
        let expected = wide.project_out(&levels);
        assert_eq!(projection.is_ok(), expected.is_ok());

        if let (Ok(projection), Ok(expected)) = (projection, expected) {
            check_alike(&projection, &expected);
        }

        let symbol = random_symbol(&mut rng);
        check_equal(
            &nft.one_letter_transducer(symbol, |level| levels.contains(&level)),
            &wide.one_letter_transducer(symbol, |level| levels.contains(&level)),
        );

        let new_levels = random_levels(&mut rng, num_levels + 2);
        let new_levels = &new_levels[..new_levels.len().min(2)];
        let new_levels = new_levels
            .iter()
            .copied()
            .filter(|level| level.index() < num_levels + new_levels.len())
            .collect::<Vec<_>>();

        let inserted = nft.with_inserted_levels(&new_levels).unwrap();
        let expected = wide.with_inserted_levels(&new_levels).unwrap();
        assert!(
            inserted
                .to_nft()
                .is_equivalent_to_with(&expected, DontCare::Keep)
                .unwrap(),
            "{nft:?}\n{inserted:?}"
        );
    }
}

#[test]
fn determinism() {
    let mut num_deterministic = 0;

    for (_, [nft, _]) in pairs() {
        // Most transducers have too many initial states or transitions.
        let mut automaton = Automaton::with_states(nft.num_states());
        let mut transitions = nft.automaton().delta.transitions();
        automaton.initial.insert(0);
        automaton.delta.extend(transitions.by_ref().take(3));

        for nft in [IntervalNft::from(automaton), nft.clone()] {
            let is_deterministic = nft.is_deterministic();
            assert_eq!(is_deterministic, nft.to_nft().is_deterministic());
            num_deterministic += u32::from(is_deterministic);
        }
    }

    assert!(
        (200..1800).contains(&num_deterministic),
        "{num_deterministic}"
    );
}

#[test]
fn symbols_of_levels() {
    for (_, [nft, _]) in pairs() {
        let wide = nft.to_nft();
        let transitions = wide.automaton().delta.transitions();

        for level in [0, 1, 2].map(Level::new) {
            let symbols = transitions
                .clone()
                .filter(|transition| nft.levels().level(transition.source) == level)
                .map(|transition| transition.symbol)
                .collect::<BTreeSet<_>>();

            let intervals = symbols.iter().copied().map(Interval::from);
            assert_eq!(nft.used_symbols(Some(level)), intervals.collect());
            assert!(wide.used_symbols(Some(level)).into_iter().eq(symbols));
        }

        assert_eq!(wide.used_symbols(None), wide.automaton().delta.used_keys());
    }
}

#[test]
fn completed() {
    for (mut rng, [nft, _]) in pairs() {
        let wide = nft.to_nft();
        let intervals = [(); 3].map(|()| random_interval(&mut rng));

        for symbols in [
            nft.used_symbols(None),
            intervals.iter().copied().collect(),
            IntervalSet::from_iter([interval(0, 4), interval(u32::MAX - 2, u32::MAX - 1)]),
        ] {
            let letters = symbols
                .iter()
                .flat_map(|interval| interval.symbols())
                .collect::<Vec<_>>();

            assert_eq!(nft.is_complete(&symbols), wide.is_complete(&letters));

            let [mut completed, mut with_sinks] = [&nft; 2].map(IntervalNft::clone);
            let mut expected = wide.clone();
            let sinks = expected.make_complete(&letters);
            assert_eq!(completed.make_complete(&symbols), sinks);
            check_equal(&completed, &expected);

            let levels = (0..).map(Level::new).take(nft.levels().num_levels());
            let mut expected = wide.clone();

            let sinks = levels
                .map(|level| {
                    expected.add_state(level).unwrap();
                    with_sinks.add_state(level).unwrap()
                })
                .collect::<Vec<_>>();

            assert_eq!(
                with_sinks.make_complete_with(&symbols, &sinks),
                expected.make_complete_with(&letters, &sinks)
            );
            check_equal(&with_sinks, &expected);
        }
    }
}

#[test]
fn completed_with_dont_care() {
    let state = State::from(0);
    let mut nft = IntervalNft::from(IntervalNfa::with_states(1));
    let symbols = IntervalSet::from_iter([interval(3, u32::MAX - 1)]);
    assert_eq!(nft.make_complete(&symbols), Some(vec![State::from(1)]));

    let keys = nft.automaton().delta[state].iter().map(Entry::key);
    assert!(keys.eq([interval(3, u32::MAX - 2), Symbol::DONT_CARE.into()]));
}

#[test]
fn read_words() {
    for (mut rng, [nft, _]) in pairs() {
        let wide = nft.to_nft();
        let num_levels = nft.levels().num_levels();

        let states = random_starts(&mut rng, &nft);
        let symbol = random_symbol(&mut rng);
        assert_eq!(nft.post(&states, symbol), wide.post(&states, symbol));

        for _ in 0..4 {
            let words = [(); 3].map(|()| random::word(&mut rng, &SYMBOLS, 3));

            let words = (0..)
                .map(Level::new)
                .zip(words.iter().map(Vec::as_slice))
                .take(num_levels)
                .filter(|_| rng.random_ratio(4, 5))
                .collect::<TapeWords<'_>>();

            assert_eq!(
                nft.accepts_with(&words),
                wide.accepts_with(&words),
                "{nft:?} {words:?}"
            );

            let prefixes = words.clone().any_prefixes();
            assert_eq!(nft.accepts_with(&prefixes), wide.accepts_with(&prefixes));

            for closure in [EpsilonClosure::None, EpsilonClosure::BeforeAndAfter] {
                let words = words.clone().closure(closure);
                assert_eq!(
                    nft.read_words(&states, &words),
                    wide.read_words(&states, &words)
                );

                let [reached, expected] = [
                    nft.read_words_until(&states, &words, |_, _| false),
                    wide.read_words_until(&states, &words, |_, _| false),
                ];
                assert_eq!(reached.ends, expected.ends);
                assert_eq!(reached.passed, expected.passed);
            }
        }

        let delta = &nft.automaton().delta;

        for first in delta.transitions().take(3) {
            for (_, last) in delta[first.target]
                .moves()
                .chain([(interval(0, 0), first.source)])
            {
                let path = [first.source, first.target, last];
                assert_eq!(nft.word_for_path(path), wide.word_for_path(path));
            }
        }
    }
}

#[test]
fn inserted_words() {
    let keys = |word: &Word| word.iter().copied().map(Interval::from).collect::<Vec<_>>();

    for (mut rng, [mut nft, _]) in pairs() {
        if nft.num_states() == 0 {
            continue;
        }

        let mut expected = nft.to_nft();
        let source = nth_state(rng.random_range(0..nft.num_states()));
        let word = random::word(&mut rng, &SYMBOLS, 4);

        assert_eq!(
            nft.add_word(source, keys(&word)),
            expected.add_word(source, &word)
        );

        // From another level than 0, there is a path for each symbol.
        let max_symbols = match nft.levels().level(source) {
            Level::ZERO => 3,
            _ => 1,
        };

        let num_symbols = rng.random_range(1..=max_symbols);
        let symbols = Interval::between(Symbol::new(0), Symbol::new(num_symbols - 1));
        let letters = symbols.symbols().collect::<Vec<_>>();
        nft.insert_identity(source, [symbols]).unwrap();
        expected.insert_identity(source, &letters).unwrap();

        let words = iter::repeat_with(|| random::word(&mut rng, &SYMBOLS, 3))
            .take(nft.levels().num_levels())
            .collect::<Vec<_>>();

        let intervals = words.iter().map(keys).collect::<Vec<_>>();

        assert_eq!(
            nft.add_words(source, &intervals),
            expected.add_words(source, &words)
        );
        check_equal(&nft, &expected);
    }
}

#[test]
fn printed_transducers() {
    for (_, nfts) in pairs() {
        for nft in nfts {
            let text = nft.to_string();
            let names = printed_names();
            let reader = IntervalNftReader::new().with_names(&names);
            assert!(
                reader.read(&text).unwrap().automaton.is_identical(&nft),
                "{text}"
            );
        }
    }
}

#[test]
fn graphs() {
    let before_dont_care = Symbol::new(Symbol::DONT_CARE.value() - 1);

    for (_, [mut nft, _]) in pairs() {
        // Next to `DONT_CARE`, the label of a transducer over symbols joins it with the others.
        let transitions = nft.automaton().delta.transitions();
        let mut delta = transitions
            .filter(|transition| !transition.symbol.contains(before_dont_care))
            .collect::<Delta<_>>();

        delta.allocate(nft.num_states());
        let (mut automaton, levels) = nft.into_parts();
        automaton.delta = delta;
        nft = IntervalNft::new(automaton, levels).unwrap();

        for max_label_len in [None, Some(0), Some(3)] {
            let options = DotOptions {
                uses_intervals: true,
                max_label_len,
            };

            let [mut dot, mut expected] = [String::new(), String::new()];
            nft.write_dot(&Numbers, options, &mut dot).unwrap();
            nft.to_nft()
                .write_dot(&Numbers, options, &mut expected)
                .unwrap();

            assert_eq!(dot, expected);
        }
    }
}
