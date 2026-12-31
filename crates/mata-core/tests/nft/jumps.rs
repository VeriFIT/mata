//! Jumps in all modes, compared with copies of the transducers that have a path in place of each jump.
//!
//! Some of the transducers have many more levels than states, which is a case of its own for many operations.

use std::collections::BTreeSet;

use mata_core::delta::{Delta, Entry};
use mata_core::nfa::{Epsilon, Frontier};
use mata_core::nft::{
    DontCare, EpsilonClosure, EpsilonPairing, InsertError, JumpMode, NftPartition, ProductOptions,
    ReadAs, TapeWords,
};
use mata_core::{
    Interval, IntervalNft, Key, Level, LevelError, Levels, LimitExceeded, Limits, Nfa, Nft, State,
    StateSet, Symbol, Transducer, Transition, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::{IndexedRandom, IteratorRandom};
use rand::{RngExt, SeedableRng};

use super::inclusion::{LISTS_OF_LETTERS, dense};
use super::insert::assert_same_paths;
use super::limits::{self, SMALL, changed, size};
use super::{A, B, C, LETTERS, random_starts, transducer};
use crate::naive::OVER_SYMBOLS;
use crate::random::{self, tape_symbol};
use crate::{interval, nth_state};

const SEEDS: u64 = 200;

pub(super) const MODES: [JumpMode; 3] = [
    JumpMode::RepeatSymbol,
    JumpMode::AppendDontCares,
    JumpMode::NoJump,
];

const PAIRINGS: [EpsilonPairing; 3] = [
    EpsilonPairing::Own,
    EpsilonPairing::OwnOrNone,
    EpsilonPairing::OwnOrDontCare,
];

pub(super) fn short_nft(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Nft {
    if rng.random_bool(0.5) {
        random::nft(rng, num_levels)
    } else {
        dense(rng, num_levels)
    }
}

/// The transducer with `widths[i]` levels in place of the level `i`, where only the first one of them has states.
pub(super) fn with_widths<K: Key>(nft: Transducer<K>, widths: &[usize]) -> Transducer<K> {
    let (automaton, levels) = nft.into_parts();
    let start = |level: &Level| Level::from_index(widths[..level.index()].iter().sum());
    let levels = Levels::new(widths.iter().sum(), levels.iter().map(start));

    Transducer::new(automaton, levels).unwrap()
}

/// A random transducer with many levels between two that states are on.
pub(super) fn nft_with_many_levels(rng: &mut Xoshiro256PlusPlus) -> Nft {
    let num_groups = rng.random_range(1..5);
    let nft = short_nft(rng, num_groups);

    let mut widths = (0..num_groups)
        .map(|_| rng.random_range(1..4))
        .collect::<Vec<_>>();

    widths[rng.random_range(0..num_groups)] = rng.random_range(110..130);

    with_widths(nft, &widths)
}

/// At most `max_count` different levels of a transducer, of which some are next to that of a state.
pub(super) fn random_levels(
    rng: &mut Xoshiro256PlusPlus,
    nft: &Nft,
    max_count: usize,
) -> Vec<Level> {
    let num_levels = nft.levels().num_levels();

    let mut levels = (0..rng.random_range(1..=max_count.min(num_levels)))
        .map(|_| match nft.levels().choose(rng) {
            Some(level) if rng.random_bool(0.5) => {
                (level.index() + rng.random_range(0..2)).min(num_levels - 1)
            }
            _ => rng.random_range(0..num_levels),
        })
        .map(Level::from_index)
        .collect::<Vec<_>>();

    levels.sort_unstable();
    levels.dedup();

    levels
}

/// What a transition reads from its levels, by the definition of the mode.
pub(super) fn read(levels: &Levels, mode: JumpMode, transition: Transition) -> Word {
    let end = match levels.level(transition.target) {
        Level::ZERO => levels.num_levels(),
        level => level.index(),
    };

    let later_symbol = if mode == JumpMode::AppendDontCares && !transition.symbol.is_epsilon() {
        Symbol::DONT_CARE
    } else {
        transition.symbol
    };

    let mut word = vec![transition.symbol];
    word.resize(end - levels.level(transition.source).index(), later_symbol);

    word
}

/// What the rounds of a transducer read from each level, with the states on level 0 before and after them.
pub(super) fn rounds(nft: &Nft, mode: JumpMode) -> Vec<(State, Word, State)> {
    let levels = nft.levels();
    let mut rounds = Vec::new();
    let mut unfinished = nft
        .states()
        .filter(|&state| levels.level(state) == Level::ZERO)
        .map(|state| (state, Word::new(), state))
        .collect::<Vec<_>>();

    while let Some((start, word, source)) = unfinished.pop() {
        for (symbol, target) in nft.automaton().delta[source].moves() {
            let read = read(levels, mode, Transition::new(source, symbol, target));
            let round = (start, [word.as_slice(), &read].concat(), target);

            if levels.level(target) == Level::ZERO {
                rounds.push(round);
            } else {
                unfinished.push(round);
            }
        }
    }

    rounds
}

/// The transducer with a path in place of each jump, which has a state on each level and reads what the jump reads.
///
/// Without jumps, all modes are the same.
pub(super) fn written_out(nft: &Nft, mode: JumpMode) -> Nft {
    let mut written = nft.clone();
    written.automaton_mut().delta = Delta::with_states(nft.num_states());

    for transition in nft.automaton().delta.transitions() {
        let word = read(nft.levels(), mode, transition);
        written
            .insert_transition(transition.source, &word, transition.target)
            .unwrap();
    }

    written
}

/// The automaton for the words that a transducer reads from all levels in turns, with `letters` in place of
/// `DONT_CARE`.
pub(super) fn flat(nft: &Nft, mode: JumpMode, letters: DontCare<'_>) -> Nfa {
    let mut written = written_out(nft, mode);
    written.unwind_jumps(letters);

    written.into_parts().0
}

/// Checks that `nft` reads in `mode` what `expected` reads without jumps.
#[track_caller]
pub(super) fn assert_alike(nft: &Nft, mode: JumpMode, expected: &Nft) {
    assert_eq!(nft.check_levels(), Ok(()));
    assert_eq!(nft.levels().num_levels(), expected.levels().num_levels());

    let letters = DontCare::Replace(&LETTERS);
    let found = flat(nft, mode, letters);
    let expected = flat(expected, JumpMode::default(), letters);
    assert!(
        found.is_equivalent_to_with(&expected, OVER_SYMBOLS),
        "{nft:?} {mode:?}"
    );
}

/// Calls `check` with a source of random numbers, a transducer, a mode, and what the transducer is in this mode without
/// jumps.
pub(super) fn for_each_nft(mut check: impl FnMut(&mut Xoshiro256PlusPlus, &Nft, JumpMode, &Nft)) {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

        let nft = if seed.is_multiple_of(5) {
            nft_with_many_levels(&mut rng)
        } else {
            let num_levels = rng.random_range(1..4);
            short_nft(&mut rng, num_levels)
        };

        for mode in MODES {
            check(&mut rng, &nft, mode, &written_out(&nft, mode));
        }
    }
}

fn unwound(nft: &Nft, mode: JumpMode, dont_care: DontCare<'_>) -> Nft {
    changed(nft, |nft| {
        nft.unwind_jumps_as(mode, dont_care, &Limits::NONE)
    })
    .unwrap()
}

#[test]
fn unwound_jumps() {
    for_each_nft(|_, nft, mode, written| {
        assert_eq!(nft.has_jumps(), written.num_states() > nft.num_states());

        for dont_care in [
            DontCare::Keep,
            DontCare::Replace(&[]),
            DontCare::Replace(&LETTERS),
            DontCare::Replace(&[A, B, C, Symbol::DONT_CARE]),
        ] {
            let unwound = unwound(nft, mode, dont_care);
            assert!(!unwound.has_jumps() && unwound.is_unwound(dont_care));
            assert_eq!(nft.is_unwound(dont_care), unwound.is_identical(nft));
            assert_eq!(unwound.check_levels(), Ok(()));
            assert_eq!(unwound.num_states(), written.num_states());
            assert_eq!(unwound.automaton().initial, nft.automaton().initial);
            assert_eq!(unwound.automaton().finals, nft.automaton().finals);

            for state in nft.states() {
                assert_eq!(unwound.levels().level(state), nft.levels().level(state));
            }

            let expected = flat(written, JumpMode::default(), dont_care);
            let found = unwound.automaton();
            assert!(found.is_equivalent_to_with(&expected, OVER_SYMBOLS));

            if mode == JumpMode::default() {
                let mut usual = nft.clone();
                usual.unwind_jumps(dont_care);
                assert!(usual.is_identical(&unwound));
            }
        }
    });
}

#[test]
fn wound_jumps() {
    for_each_nft(|_, nft, mode, written| {
        for nft in [nft, written] {
            let mut wound = nft.clone();
            wound.wind_jumps_as(mode);

            if mode == JumpMode::NoJump {
                assert!(wound.is_identical(nft));
                continue;
            }

            assert_eq!(wound.num_states(), nft.num_states());
            assert_alike(&wound, mode, written);

            // No transition leads to a state that a jump can pass over.
            let delta = &wound.automaton().delta;

            for t in delta.transitions() {
                if wound.levels().level(t.target) != Level::ZERO
                    && let [after] = &*delta[t.target]
                {
                    match mode {
                        JumpMode::AppendDontCares => {
                            assert!(t.symbol.is_epsilon() || after.key() != Symbol::DONT_CARE);
                        }
                        _ => assert_ne!(after.key(), t.symbol),
                    }
                }
            }
        }
    });
}

/// Unwinding the jumps of a transducer with four tapes and winding them again gives the same transducer.
#[test]
fn whole_paths() {
    let nft = transducer(4, &[0, 0], &[(0, A, 1), (0, Symbol::DONT_CARE, 1)], 1);

    for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
        let mut wound = unwound(&nft, mode, DontCare::Keep);
        let mut levels = wound.levels().to_vec();
        levels.sort_unstable();
        assert_eq!(levels, [0, 0, 1, 1, 2, 2, 3, 3].map(Level::new));

        wound.wind_jumps_as(mode);
        wound.trim();
        assert!(wound.is_identical(&nft));
    }
}

/// The words of all accepting runs with at most `max_transitions` transitions.
pub(super) fn words_of_runs(nft: &Nft, mode: JumpMode, max_transitions: usize) -> BTreeSet<Word> {
    let transitions = nft.automaton().delta.transitions().collect::<Vec<_>>();
    let initial = nft.automaton().initial.iter();
    let mut runs = initial
        .map(|&state| (state, Word::new()))
        .collect::<BTreeSet<_>>();

    let mut words = BTreeSet::new();

    for _ in 0..=max_transitions {
        let mut longer = BTreeSet::new();

        for (state, word) in &runs {
            if nft.automaton().finals.contains(*state) {
                words.insert(word.clone());
            }

            for t in transitions.iter().filter(|t| t.source == *state) {
                let read = read(nft.levels(), mode, *t);
                longer.insert((t.target, [word.as_slice(), &read].concat()));
            }
        }

        runs = longer;
    }

    words
}

#[test]
fn words_of_short_runs() {
    for seed in 0..3 * SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(rng, num_levels);
        let mode = JumpMode::AppendDontCares;
        let written = written_out(&nft, mode);

        for max_transitions in 0..5 {
            let expected = words_of_runs(&nft, mode, max_transitions);
            let nft = nft.read_as(mode);
            let sorted = nft.sorted_words_up_to(max_transitions);
            assert!(sorted.eq(expected.iter().cloned()));

            let mut expected = expected.into_iter().collect::<Vec<_>>();
            expected.sort_by_key(Vec::len);
            assert!(nft.words_up_to(max_transitions).eq(expected));

            let [found, expected] = [JumpMode::NoJump, JumpMode::RepeatSymbol]
                .map(|mode| written.read_as(mode).words_up_to(max_transitions));

            assert!(found.eq(expected));
        }
    }
}

#[test]
fn words() {
    const COUNT: usize = 20;

    let mut num_words = 0;

    for_each_nft(|_, nft, mode, written| {
        // In the mode without jumps, the words end at the first one.
        if mode == JumpMode::NoJump && nft.has_jumps() {
            return;
        }

        let words = nft.read_as(mode).words_up_to(usize::MAX);
        let words = words.take(COUNT).collect::<Vec<_>>();
        num_words += words.len();
        assert!(written.words().take(COUNT).eq(words));

        let max_len = 2 * nft.levels().num_levels();
        let mut short = nft.read_as(mode).words_up_to(usize::MAX).max_len(max_len);
        let mut expected = written.words().max_len(max_len);

        assert!(short.by_ref().take(COUNT).eq(expected.by_ref().take(COUNT)));
        assert_eq!(short.has_longer(), expected.has_longer());
    });

    assert!(num_words > 700, "{num_words}");
}

#[test]
fn words_up_to_a_jump() {
    // The words before the jump from the last state are found.
    let nft = transducer(2, &[0, 1, 0], &[(0, A, 1), (1, A, 2), (2, A, 2)], 2);
    let nft = nft.read_as(JumpMode::NoJump);
    let mut words = nft.words_up_to(usize::MAX);
    assert_eq!(words.next(), Some(vec![A; 2]));
    assert!(!words.has_met_jump());
    assert_eq!(words.next(), None);
    assert!(words.has_met_jump());
    assert_eq!(words.next(), None);

    let mut words = nft.sorted_words_up_to(2);
    assert_eq!(words.next(), Some(vec![A; 2]));
    assert_eq!(words.next(), None);
    assert!(!words.has_met_jump());

    let mut words = nft.sorted_words_up_to(3);
    assert_eq!(words.next(), None);
    assert!(words.has_met_jump());
}

#[test]
fn jump_that_leads_to_no_word() {
    // After the jump to the state 1, there is no transition left for the way to the last state.
    let mut nft = transducer(2, &[0, 0, 0], &[(0, A, 1), (1, A, 2)], 2);
    nft.insert_final(0).unwrap();

    let nft = nft.read_as(JumpMode::NoJump);
    let mut words = nft.words_up_to(1);
    assert_eq!(words.next(), Some(vec![]));
    assert_eq!(words.next(), None);
    assert!(words.has_met_jump());

    let mut words = nft.words_up_to(0);
    assert_eq!(words.by_ref().count(), 1);
    assert!(!words.has_met_jump());
}

/// Words for some of the tapes.
fn random_words(rng: &mut Xoshiro256PlusPlus, nft: &Nft) -> Vec<(Level, Word)> {
    random_levels(rng, nft, 3)
        .into_iter()
        .map(|level| {
            let word = (0..rng.random_range(0..4)).map(|_| match rng.random_range(0..9) {
                0 => C,
                _ => tape_symbol(rng),
            });

            (level, word.collect())
        })
        .collect()
}

fn read_words<K: Key>(nft: ReadAs<'_, K>, starts: &StateSet, words: &TapeWords<'_>) -> StateSet {
    let mut frontier = starts.iter().collect::<Frontier>();
    nft.read_words(&mut frontier, words);

    frontier.into()
}

#[test]
fn words_on_tapes() {
    let mut num_accepted = 0;

    for_each_nft(|rng, nft, mode, written| {
        let words = random_words(rng, nft);
        let words = words.iter().map(|(level, word)| (*level, word.as_slice()));
        let words = words.collect::<TapeWords<'_>>();
        let starts = random_starts(rng, nft);
        let nft_in_mode = nft.read_as(mode);

        for closure in [
            EpsilonClosure::None,
            EpsilonClosure::Before,
            EpsilonClosure::After,
            EpsilonClosure::BeforeAndAfter,
        ] {
            let words = words.clone().closure(closure);

            for words in [words.clone(), words.any_prefixes()] {
                let is_accepted = nft_in_mode.accepts(&words);
                assert_eq!(is_accepted, written.accepts_with(&words));
                num_accepted += usize::from(is_accepted);

                let ends = read_words(nft_in_mode, &starts, &words);
                assert_eq!(ends, written.read_words(&starts, &words));

                let mut seen = BTreeSet::new();

                let reached = nft_in_mode.read_words_until(&starts, &words, |state, positions| {
                    assert!(seen.insert((state, positions.to_vec())));
                    false
                });

                let mut expected_seen = BTreeSet::new();

                let expected = written.read_words_until(&starts, &words, |state, positions| {
                    // The states inside of jumps come after the others.
                    if state.index() < nft.num_states() {
                        expected_seen.insert((state, positions.to_vec()));
                    }

                    false
                });

                assert_eq!(reached, expected);
                assert_eq!(seen, expected_seen);
            }
        }
    });

    assert!(num_accepted > 60, "{num_accepted}");
}

#[test]
fn projections() {
    for_each_nft(|rng, nft, mode, written| {
        let levels = random_levels(rng, nft, 5);
        let kept = nft.read_as(mode).project_to(&levels).unwrap();
        assert_alike(&kept, mode, &written.project_to(&levels).unwrap());
        assert!(kept.num_states() <= nft.num_states());

        if levels.len() < nft.levels().num_levels() {
            assert_eq!(kept.automaton().useful_states().len(), kept.num_states());

            let rest = nft.read_as(mode).project_out(&levels).unwrap();
            assert_alike(&rest, mode, &written.project_out(&levels).unwrap());
            assert!(rest.num_states() <= nft.num_states());
        }
    });
}

#[test]
fn new_levels() {
    for_each_nft(|rng, nft, mode, written| {
        let num_new = rng.random_range(1..4);
        let num_old = nft.levels().num_levels();

        let levels = if rng.random_bool(0.5) {
            Level::all(num_old + num_new).sample(rng, num_new)
        } else {
            random_levels(rng, nft, num_new)
        };

        let inserted = nft.read_as(mode).with_inserted_levels(&levels).unwrap();
        let expected = written.with_inserted_levels(&levels).unwrap();
        assert_alike(&inserted, mode, &expected);

        // The new level and those that are missing before it.
        let level = rng.random_range(0..num_old + 5);
        let levels = (level.min(num_old)..=level)
            .map(Level::from_index)
            .collect::<Vec<_>>();

        let inserted = nft
            .read_as(mode)
            .with_inserted_level(Level::from_index(level));

        let expected = written.with_inserted_levels(&levels).unwrap();
        assert_alike(&inserted.unwrap(), mode, &expected);
    });
}

#[test]
fn inversions() {
    for_each_nft(|_, nft, mode, written| {
        let expected = written.inverted();
        assert_alike(&nft.read_as(mode).inverted(), mode, &expected);
    });
}

/// Operations without a mode that are right in all modes.
#[test]
fn operations_without_a_mode() {
    for_each_nft(|_, nft, mode, written| {
        assert_alike(&nft.reduce_by_simulation().0, mode, written);
        assert_alike(&nft.reduce_by_bisimulation().0, mode, written);

        let twice = nft.concat_over(nft, Symbol::EPSILON).unwrap();
        let expected = written.concat_over(written, Symbol::EPSILON).unwrap();
        assert_alike(&twice, mode, &expected);

        let minimal = unwound(nft, mode, DontCare::Keep).minimize();
        assert!(!minimal.has_jumps() && minimal.automaton().is_minimal());
        assert_alike(&minimal, mode, written);
    });
}

/// The transducer without some of its transitions and final states, with letters in place of `DONT_CARE` on others.
fn variation(rng: &mut Xoshiro256PlusPlus, nft: &Nft) -> Nft {
    let (mut automaton, levels) = nft.clone().into_parts();

    for t in nft.automaton().delta.transitions() {
        if t.symbol == Symbol::DONT_CARE && rng.random_bool(0.3) {
            automaton.delta.remove(t.source, t.symbol, t.target);

            for letter in LETTERS {
                automaton.delta.insert(t.source, letter, t.target);
            }
        } else if rng.random_bool(0.05) {
            automaton.delta.remove(t.source, t.symbol, t.target);
        }
    }

    for &state in &nft.automaton().finals {
        if rng.random_bool(0.1) {
            automaton.finals.remove(state);
        }
    }

    let mut other = Nft::new(automaton, levels).unwrap();

    if nft.levels().num_levels() < 4 && rng.random_bool(0.5) {
        other
            .unite(short_nft(rng, nft.levels().num_levels()))
            .unwrap();
    }

    other
}

#[test]
fn inclusions() {
    let mut num_included = 0;
    let mut num_inside = 0;

    for_each_nft(|rng, nft, mode, written| {
        let other = variation(rng, nft);
        let written_other = written_out(&other, mode);
        let nfts = [(nft, written), (&other, &written_other)];

        for [smaller, bigger] in [nfts, [nfts[1], nfts[0]]] {
            let letters = *LISTS_OF_LETTERS.choose(rng).unwrap();
            let flat_smaller = flat(smaller.1, JumpMode::default(), letters);
            let flat_bigger = flat(bigger.1, JumpMode::default(), letters);
            let is_included = flat_smaller.is_included_in_with(&flat_bigger, OVER_SYMBOLS);
            let is_equivalent = flat_smaller.is_equivalent_to_with(&flat_bigger, OVER_SYMBOLS);
            let [smaller, bigger] = [smaller.0, bigger.0];

            assert_eq!(
                smaller.read_as(mode).is_included_in_with(bigger, letters),
                Ok(is_included)
            );
            assert_eq!(
                smaller.read_as(mode).is_equivalent_to_with(bigger, letters),
                Ok(is_equivalent)
            );
            num_included += usize::from(is_included && !flat_smaller.is_lang_empty());

            let find = |limits: &Limits| {
                smaller
                    .read_as(mode)
                    .find_run_not_in_within(bigger, letters, limits)
            };

            let run = find(&Limits::new()).unwrap();
            assert_eq!(run.is_none(), is_included);

            let Some(run) = run else {
                continue;
            };

            assert!(flat_smaller.accepts_with(&run.word, Epsilon::Symbol));
            assert!(!flat_bigger.accepts_with(&run.word, Epsilon::Symbol));

            // The path has nothing for the places inside of jumps.
            let states = run.path.iter().copied().flatten().collect::<Vec<_>>();
            assert_eq!(run.path.len(), run.word.len() + 1);
            num_inside += usize::from(states.len() < run.path.len());

            // In place of `DONT_CARE`, a word can have an `EPSILON` that the symbol does not match.
            let has_epsilon = run.word.contains(&Symbol::EPSILON);
            assert!(has_epsilon || is_word_of_path(smaller, mode, &run.word, &states));
            assert!(smaller.automaton().initial.contains(states[0]));
            assert!(
                smaller
                    .automaton()
                    .finals
                    .contains(states[states.len() - 1])
            );

            let mut positions = (0..).zip(&run.path);
            assert!(positions.all(|(position, state)| {
                let level = position % smaller.levels().num_levels();
                state.is_none_or(|state| smaller.levels().level(state).index() == level)
            }));

            if let Some(max_transitions) = run.word.len().checked_sub(1) {
                let limits = Limits::new().max_transitions(max_transitions);
                let error = LimitExceeded::Transitions { max_transitions };
                assert_eq!(find(&limits), Err(LevelError::TooLarge(error)));
            }
        }
    });

    assert!(num_included > 130, "{num_included}");
    assert!(num_inside > 130, "{num_inside}");
}

/// Whether the transitions between the states of `path` can read `word`.
fn is_word_of_path(nft: &Nft, mode: JumpMode, word: &[Symbol], path: &[State]) -> bool {
    let mut rest = word;

    let is_read = path.array_windows().all(|step| {
        let part = nft
            .automaton()
            .delta
            .transitions()
            .filter(|t| [t.source, t.target] == *step)
            .map(|t| read(nft.levels(), mode, t))
            .find(|part| {
                let mut pairs = part.iter().zip(rest);
                rest.len() >= part.len() && pairs.all(|(symbol, &read)| symbol.matches(read))
            });

        rest = &rest[part.as_ref().map_or(0, Vec::len)..];

        part.is_some()
    });

    is_read && rest.is_empty()
}

/// Two transducers with the same number of levels, some of which no state is on if `is_stretched`.
fn pair<K: Key>(
    rng: &mut Xoshiro256PlusPlus,
    is_stretched: bool,
    nft: impl Fn(&mut Xoshiro256PlusPlus, usize) -> Transducer<K>,
) -> [Transducer<K>; 2] {
    let num_levels = rng.random_range(1..4);
    let nfts = [(); 2].map(|()| nft(rng, num_levels));

    if !is_stretched {
        return nfts;
    }

    let mut widths = vec![1; num_levels];
    widths[rng.random_range(0..num_levels)] = rng.random_range(4..10);

    nfts.map(|nft| with_widths(nft, &widths))
}

pub(super) fn is_final(left: State, right: State) -> bool {
    (left.index() + right.index()).is_multiple_of(3)
}

/// The same for pairs of states on level 0 only.
fn is_final_outside<K: Key>(
    [left, right]: [&Transducer<K>; 2],
) -> impl Fn(State, State) -> bool + Copy {
    |state, other| {
        left.levels().level(state) == Level::ZERO
            && right.levels().level(other) == Level::ZERO
            && is_final(state, other)
    }
}

#[test]
fn products() {
    let mut num_nonempty = 0;

    for seed in 0..SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfts = pair(rng, seed.is_multiple_of(4), short_nft);
        let [left, right] = nfts.each_ref();

        for mode in MODES {
            let written = nfts.each_ref().map(|nft| written_out(nft, mode));

            let options = ProductOptions {
                epsilon: *PAIRINGS.choose(rng).unwrap(),
                ..ProductOptions::default()
            };

            let left = left.read_as(mode);
            let common = left.intersection_with(right, options).unwrap();
            let expected = written[0].intersection_with(&written[1], options).unwrap();
            assert_alike(&common.automaton, mode, &expected.automaton);
            num_nonempty += usize::from(!expected.automaton.is_lang_empty());

            let product = left
                .product_with_inner_finals(right, options, is_final_outside(nfts.each_ref()))
                .unwrap();

            let expected = written[0]
                .product_with(&written[1], options, is_final)
                .unwrap();

            assert_alike(&product.automaton, mode, &expected.automaton);

            let nft = product.automaton;

            for (&(left, right), state) in product.pairs.iter().zip(nft.states()) {
                let is_outer = nft.levels().level(state) == Level::ZERO;
                let is_final = is_outer && is_final(left, right);
                assert_eq!(nft.automaton().finals.contains(state), is_final);
            }
        }
    }

    assert!(num_nonempty > 60, "{num_nonempty}");
}

#[test]
fn auxiliary_states() {
    let mut num_left_out = 0;

    for seed in 0..SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfts = [(); 2].map(|()| short_nft(rng, 2));
        let [left, right] = nfts.each_ref();

        let first_auxiliary = nfts
            .each_ref()
            .map(|nft| nth_state(rng.random_range(0..=nft.num_states())));

        let is_auxiliary = |&(left, right): &(State, State)| {
            left >= first_auxiliary[0] && right >= first_auxiliary[1]
        };

        for mode in MODES {
            let left = left.read_as(mode);

            let options = ProductOptions {
                epsilon: EpsilonPairing::OwnOrDontCare,
                ..ProductOptions::default()
            };

            let all = left.intersection_with(right, options).unwrap();
            let (mut automaton, levels) = all.automaton.into_parts();

            for t in automaton.delta.clone().transitions() {
                if is_auxiliary(&all.pairs[t.target]) {
                    automaton.delta.remove(t.source, t.symbol, t.target);
                    num_left_out += 1;
                }
            }

            let expected = Nft::new(automaton, levels).unwrap();

            let options = ProductOptions {
                first_auxiliary: Some(first_auxiliary),
                ..options
            };

            let product = left.intersection_with(right, options).unwrap();
            let num_initial = product.automaton.automaton().initial.len();
            assert!(!product.pairs.iter().skip(num_initial).any(is_auxiliary));
            assert_alike(&product.automaton, mode, &written_out(&expected, mode));
        }
    }

    assert!(num_left_out > 200, "{num_left_out}");
}

/// Products over intervals, where pairs inside of jumps can be final too.
#[test]
fn products_over_intervals() {
    let mut num_jump_ends = 0;

    for seed in 0..10 * SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfts = pair(rng, seed.is_multiple_of(4), |rng, num_levels| {
            random::transducer(rng, num_levels, random::interval)
        });

        let [left, right] = nfts.each_ref();
        let is_final_outside = is_final_outside(nfts.each_ref());
        let wide = nfts.each_ref().map(IntervalNft::to_nft);

        for mode in MODES {
            let options = ProductOptions {
                epsilon: if rng.random() {
                    EpsilonPairing::Own
                } else {
                    EpsilonPairing::OwnOrNone
                },
                ..ProductOptions::default()
            };

            let left = left.read_as(mode);
            let wide_left = wide[0].read_as(mode);

            let assert_same = |nft: &IntervalNft, expected: &Nft| {
                let letters = DontCare::Replace(&LETTERS);
                let found = flat(&nft.to_nft(), mode, letters);
                let expected = flat(expected, mode, letters);
                assert!(found.is_equivalent_to_with(&expected, OVER_SYMBOLS));
            };

            let (common, _) = left.intersection_with_inner_finals(right, options).unwrap();
            let expected = wide_left.intersection_with(&wide[1], options).unwrap();
            assert_eq!(common.automaton.check_levels(), Ok(()));
            assert_same(&common.automaton, &expected.automaton);

            let (product, _) = left
                .product_with_inner_finals(right, options, is_final_outside)
                .unwrap();

            let expected = wide_left
                .product_with_inner_finals(&wide[1], options, is_final_outside)
                .unwrap();

            assert_eq!(product.pairs.len(), product.automaton.num_states());
            assert_eq!(product.automaton.check_levels(), Ok(()));
            assert_same(&product.automaton, &expected.automaton);

            let (product, jump_ends) = left
                .product_with_inner_finals(right, options, is_final)
                .unwrap();

            let expected = wide_left
                .product_with_inner_finals(&wide[1], options, is_final)
                .unwrap();

            let nft = product.automaton;
            assert_same(&nft, &expected.automaton);
            let finals = &nft.automaton().finals;
            num_jump_ends += jump_ends.len();
            assert!(jump_ends.iter().all(|&state| finals.contains(state)));

            for (&(left, right), state) in product.pairs.iter().zip(nft.states()) {
                assert_eq!(finals.contains(state), is_final(left, right));
            }
        }
    }

    assert!(num_jump_ends > 30, "{num_jump_ends}");
}

/// The jump of the first transducer meets two states of the second one on level 1.
#[test]
fn final_pairs_inside_of_jumps() {
    let jump = transducer(3, &[0, 0], &[(0, interval(1, 9), 1)], 1);

    let transitions = [
        (0, interval(1, 2), 1),
        (0, interval(3, 4), 2),
        (1, interval(1, 9), 3),
        (2, interval(1, 9), 3),
    ];

    let steps = transducer(3, &[0, 1, 1, 0], &transitions, 3);

    let inner = [1, 2].map(State::from);
    let (product, jump_ends) = jump
        .read_as(JumpMode::RepeatSymbol)
        .product_with_inner_finals(&steps, ProductOptions::default(), |_, right| {
            inner.contains(&right)
        })
        .unwrap();

    let product = product.automaton;
    assert_eq!(product.automaton().finals.to_sorted(), jump_ends);
    assert_eq!(jump_ends.len(), 1);
    assert_eq!(product.levels().level(jump_ends[0]), Level::new(1));
}

#[test]
fn padding_over_several_levels() {
    const EPSILON: Symbol = Symbol::EPSILON;

    let mode = JumpMode::AppendDontCares;

    let common = |left: &Nft, right: &Nft| {
        let common = left
            .read_as(mode)
            .intersection_with(right, ProductOptions::default());

        let nft = common.unwrap().automaton;
        assert_eq!(nft.check_levels(), Ok(()));

        nft.read_as(mode)
            .words_up_to(usize::MAX)
            .collect::<Vec<_>>()
    };

    let left = transducer(3, &[0, 2, 0], &[(0, A, 1), (1, C, 2)], 2);
    let right = transducer(3, &[0, 1, 2, 0], &[(0, A, 1), (1, B, 2), (2, C, 3)], 3);
    assert_eq!(common(&left, &right), [[A, B, C]]);
    assert_eq!(common(&right, &left), [[A, B, C]]);

    // The jump reads `EPSILON` from all levels, also from the last one.
    let left = transducer(3, &[0, 0], &[(0, EPSILON, 1)], 1);

    for (last, words) in [(EPSILON, vec![vec![EPSILON; 3]]), (C, vec![])] {
        let transitions = [(0, EPSILON, 1), (1, EPSILON, 2), (2, last, 3)];
        let right = transducer(3, &[0, 1, 2, 0], &transitions, 3);
        assert_eq!(common(&left, &right), words);
        assert_eq!(common(&right, &left), words);
    }
}

#[test]
fn padding_over_intervals() {
    let [a, b, both] = [interval(1, 5), interval(3, 9), interval(3, 5)];
    let epsilon = Interval::EPSILON;

    // After a round without symbols, in one jump or in two steps, both read the same round.
    let left = transducer(
        2,
        &[0, 0, 1, 0],
        &[(0, epsilon, 1), (1, a, 2), (2, b, 3)],
        3,
    );
    let [right, expected] = [[b, a], [both; 2]].map(|[first, second]| {
        let transitions = [
            (0, epsilon, 1),
            (1, epsilon, 2),
            (2, first, 3),
            (3, second, 4),
        ];

        transducer(2, &[0, 1, 0, 1, 0], &transitions, 4)
    });
    let expected = expected.to_nft();

    for [left, right] in [[&left, &right], [&right, &left]] {
        let common = left
            .read_as(JumpMode::AppendDontCares)
            .intersection_with_inner_finals(right, ProductOptions::default());

        let common = common.unwrap().0.automaton.to_nft();
        assert_eq!(common.is_equivalent_to(&expected), Ok(true));
    }
}

#[test]
fn automata_on_the_first_tape() {
    for seed in 0..SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nfa = random::nft(rng, 1).into_parts().0;

        let paths = nfa.delta.transitions().map(|t| (t.source, t.symbol));
        let num_paths = paths.collect::<BTreeSet<_>>().len();

        for num_levels in 1..5 {
            for next_symbol in [None, Some(B), Some(C), Some(Symbol::EPSILON)] {
                let usual = Nft::from_nfa(&nfa, num_levels, next_symbol).unwrap();
                let written = written_out(&usual, JumpMode::default());

                for mode in MODES {
                    let within =
                        |limits: &_| Nft::from_nfa_as(&nfa, num_levels, next_symbol, mode, limits);

                    let nft = within(&Limits::NONE).unwrap();
                    limits::check(&nft, size(&nft), within);

                    if mode == JumpMode::default() {
                        assert!(nft.is_identical(&usual));
                        continue;
                    }

                    assert_eq!(nft.automaton().initial, nfa.initial);
                    assert_eq!(nft.automaton().finals, nfa.finals);
                    assert!(nft.num_states() <= nfa.num_states() + num_paths * (num_levels - 1));

                    for t in nft.automaton().delta.transitions() {
                        let is_step = read(nft.levels(), mode, t).len() == 1;
                        assert!(is_step || t.symbol == Symbol::EPSILON);
                    }

                    assert_alike(&nft, mode, &written);
                }
            }
        }
    }

    for mode in MODES {
        let error = Nft::from_nfa_as(&Nfa::new(), 0, None, mode, &Limits::NONE).unwrap_err();
        assert_eq!(error, LevelError::NoLevels);
    }
}

/// In the other modes, what is inserted has a state on each level.
#[test]
fn inserted_paths() {
    let mut num_refused = 0;

    for seed in 0..3 * SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..5);
        let mut nft = short_nft(rng, num_levels);
        let level = Level::from_index(rng.random_range(0..num_levels));
        let source = nft.add_state(level).unwrap();
        let symbol = tape_symbol(rng);

        let symbols = (0..rng.random_range(0..4))
            .map(|_| tape_symbol(rng))
            .collect::<Word>();

        // Some of the states are not there.
        let num_known = nft.num_states() + usize::from(rng.random_ratio(1, 3));
        let targets = (0..rng.random_range(0..4))
            .map(|_| random::state(rng, num_known))
            .collect::<Vec<_>>();

        let length = rng.random_range(0..=num_levels);

        for mode in [JumpMode::AppendDontCares, JumpMode::NoJump] {
            let mut expected = nft.clone();

            for &symbol in &symbols {
                expected
                    .insert_word(source, vec![symbol; num_levels], source)
                    .unwrap();
            }

            let inserted = changed(&nft, |nft| {
                nft.insert_identity_as(source, &symbols, mode, &Limits::NONE)
            });
            assert_same_paths(&inserted.unwrap(), &expected, nft.num_states());

            // What the usual form refuses, the other ones refuse too.
            let [usual, inserted] = [JumpMode::default(), mode].map(|mode| {
                changed(&nft, |nft| {
                    nft.add_transition_of_length_as(source, symbol, length, mode, &Limits::NONE)
                })
            });

            if let Err(error) = usual {
                assert_eq!(inserted.unwrap_err(), error);
                num_refused += 1;
            } else {
                let mut expected = nft.clone();

                if length > 0 {
                    let end = expected
                        .add_state(Level::from_index((level.index() + length) % num_levels))
                        .unwrap();

                    expected
                        .insert_transition(source, vec![symbol; length], end)
                        .unwrap();
                }

                assert_same_paths(&inserted.unwrap(), &expected, nft.num_states());
            }

            let [usual, inserted] = [JumpMode::default(), mode].map(|mode| {
                changed(&nft, |nft| {
                    nft.insert_transitions_as(source, symbol, &targets, mode, &Limits::NONE)
                })
            });

            if let Err(error) = usual {
                assert_eq!(inserted.unwrap_err(), error);
                num_refused += 1;

                continue;
            }

            let transition = Transition::new(source, symbol, targets[0]);
            let num_steps = read(nft.levels(), mode, transition).len();
            let mut expected = nft.clone();
            expected
                .insert_transition(source, vec![symbol; num_steps], targets[0])
                .unwrap();

            // All targets are entered from the last state of the path.
            let is_new = |state: &State| state.index() >= nft.num_states();
            let last = expected
                .states()
                .filter(is_new)
                .max_by_key(|&state| expected.levels().level(state))
                .unwrap_or(source);

            for &target in &targets {
                expected.insert_transition(last, [symbol], target).unwrap();
            }

            assert_same_paths(&inserted.unwrap(), &expected, nft.num_states());
        }
    }

    assert!(num_refused > 60, "{num_refused}");
}

#[test]
fn unknown_source() {
    let nft = Nft::empty_word(2).unwrap();
    let [known, unknown] = [0, 1].map(State::from);

    for mode in MODES {
        for result in [
            changed(&nft, |nft| {
                nft.insert_transitions_as(unknown, A, [known], mode, &Limits::NONE)
            }),
            changed(&nft, |nft| {
                nft.insert_identity_as(unknown, &[A], mode, &Limits::NONE)
            }),
            changed(&nft, |nft| {
                nft.add_transition_of_length_as(unknown, A, 0, mode, &Limits::NONE)
                    .map(|_| ())
            }),
        ] {
            let error = InsertError::UnknownState { state: unknown };
            assert_eq!(result.unwrap_err(), error);
        }
    }
}

#[test]
fn limits_of_changes() {
    let new = [5, 6].map(Symbol::new);

    for seed in 0..SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let mut nft = short_nft(rng, num_levels);
        let [start, end] = [(); 2].map(|()| nft.add_state(Level::ZERO).unwrap());

        for mode in MODES {
            let check = |change: &dyn Fn(&mut Nft, &Limits) -> Result<(), InsertError>| {
                let within = |limits: &_| changed(&nft, |nft| change(nft, limits));
                let expected = within(&Limits::NONE).unwrap();
                limits::check(&expected, size(&expected), within);
            };

            check(&|nft, limits| nft.insert_identity_as(start, &new, mode, limits));
            check(&|nft, limits| {
                nft.insert_transitions_as(start, new[0], [start, end], mode, limits)
            });
            check(&|nft, limits| {
                nft.add_transition_of_length_as(start, new[0], num_levels, mode, limits)
                    .map(|_| ())
            });
            check(&|nft, limits| Ok(nft.unwind_jumps_as(mode, DontCare::Keep, limits)?));

            // The numbers of the result can be below those that are counted, as some transitions count twice.
            let dont_care = DontCare::Replace(&[A, B]);
            let unwound = unwound(&nft, mode, dont_care);
            let [num_states, num_transitions] = size(&unwound);

            limits::check(&unwound, [num_states, 2 * num_transitions], |limits| {
                changed(&nft, |nft| nft.unwind_jumps_as(mode, dont_care, limits))
            });
        }
    }
}

/// Without a limit, each of the results would have a state for each of the levels.
#[test]
fn results_with_many_levels() {
    const NUM_LEVELS: usize = 100_000;

    let start = State::from(0);
    let nft = Nft::empty_word(NUM_LEVELS).unwrap();
    let mut jump = nft.clone();
    jump.insert_transition(start, [A], start).unwrap();

    for (limits, error) in SMALL {
        for mode in [JumpMode::AppendDontCares, JumpMode::NoJump] {
            for result in [
                changed(&nft, |nft| {
                    nft.insert_identity_as(start, &[A], mode, &limits)
                }),
                changed(&nft, |nft| {
                    nft.insert_transitions_as(start, A, [start], mode, &limits)
                }),
                changed(&nft, |nft| {
                    nft.add_transition_of_length_as(start, A, NUM_LEVELS, mode, &limits)
                        .map(|_| ())
                }),
            ] {
                assert_eq!(result.err(), Some(InsertError::TooLarge(error)));
            }

            let nfa = Nfa::from_word([A]);
            let tapes = Nft::from_nfa_as(&nfa, NUM_LEVELS, Some(B), mode, &limits);
            assert_eq!(tapes.err(), Some(error.into()));

            let unwound = changed(&jump, |nft| {
                nft.unwind_jumps_as(mode, DontCare::Keep, &limits)
            });

            assert_eq!(unwound.err(), Some(error));
        }
    }
}

/// Transducers over intervals do what those over their symbols do.
#[test]
fn intervals() {
    for seed in 0..3 * SEEDS {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::transducer(rng, num_levels, random::interval);
        let wide = nft.to_nft();
        let kept = random_levels(rng, &wide, num_levels);
        let new_levels = Level::all(num_levels + 2).sample(rng, 2);
        let words = random_words(rng, &wide);
        let words = words.iter().map(|(level, word)| (*level, word.as_slice()));
        let words = words.collect::<TapeWords<'_>>();
        let starts = random_starts(rng, &nft);

        // Jumps on the classes of the symbols read what they read on the symbols.
        let partition = nft.separated_intervals().collect::<NftPartition>();

        for mode in MODES {
            let assert_same = |nft: &IntervalNft, expected: &Nft| {
                assert_alike(&nft.to_nft(), mode, &written_out(expected, mode));
            };

            assert_same(
                &nft.read_as(mode).inverted(),
                &wide.read_as(mode).inverted(),
            );
            assert_same(
                &nft.read_as(mode).project_to(&kept).unwrap(),
                &wide.read_as(mode).project_to(&kept).unwrap(),
            );
            assert_same(
                &nft.read_as(mode).with_inserted_levels(&new_levels).unwrap(),
                &wide
                    .read_as(mode)
                    .with_inserted_levels(&new_levels)
                    .unwrap(),
            );

            let mut wound = unwound(&partition.to_nft(&nft), mode, DontCare::Keep);
            wound.wind_jumps_as(mode);
            assert_same(&partition.from_nft(&wound).unwrap(), &wide);

            let (nft, wide) = (nft.read_as(mode), wide.read_as(mode));

            for words in [words.clone(), words.clone().any_prefixes()] {
                for closure in [EpsilonClosure::None, EpsilonClosure::BeforeAndAfter] {
                    let words = words.clone().closure(closure);
                    assert_eq!(nft.accepts(&words), wide.accepts(&words));

                    let ends = read_words(nft, &starts, &words);
                    assert_eq!(ends, read_words(wide, &starts, &words));

                    assert_eq!(
                        nft.read_words_until(&starts, &words, |_, _| false),
                        wide.read_words_until(&starts, &words, |_, _| false)
                    );
                }
            }
        }
    }
}

/// Only a path that reads the symbol again after the new level needs a transition for each symbol of the interval.
#[test]
fn new_level_beside_a_jump() {
    let interval = interval(5, 6);

    for mode in MODES {
        let keys_with_level_1 = |num_levels| {
            let nft = transducer(num_levels, &[0, 0], &[(0, interval, 1)], 1);
            let nft = nft.read_as(mode);
            let inserted = nft.with_inserted_levels(&[Level::new(1)]).unwrap();
            let post = &inserted.automaton().delta[0];

            post.iter().map(Entry::key).collect::<Vec<_>>()
        };

        let split = match mode {
            JumpMode::AppendDontCares => vec![interval],
            _ => interval.symbols().map(Interval::from).collect(),
        };

        assert_eq!(keys_with_level_1(2), split);
        assert_eq!(keys_with_level_1(1), [interval]);
    }
}
