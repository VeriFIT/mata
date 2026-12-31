//! Compositions on any number of common levels, against naive ones and those of transducers without jumps.

use std::collections::BTreeSet;
use std::{array, assert_matches, iter};

use mata_core::nft::{Composition, CompositionError, DontCare, JumpMode, ReadAs, Side};
use mata_core::{
    Automaton, Interval, IntervalNft, Key, Level, LevelError, Levels, LimitExceeded, Limits, Nfa,
    Nft, State, Symbol, Transducer, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IteratorRandom;
use rand::{RngExt, SeedableRng};

use crate::naive::OVER_SYMBOLS;
use crate::nft::jumps::{
    self, MODES, nft_with_many_levels, random_levels, rounds, short_nft, with_widths, written_out,
};
use crate::nft::{A, B, LETTERS, transducer};
use crate::{nth_state, random};

/// The row of the result for a row of each transducer if they agree on the common levels.
fn join(left: &[Symbol], right: &[Symbol], composition: Composition<'_>) -> Option<Word> {
    let mut row = Word::new();
    let mut next = (0, 0);

    for (left_level, right_level) in iter::zip(composition.left_levels, composition.right_levels) {
        let [left_level, right_level] = [left_level, right_level].map(|level| level.index());
        row.extend(&left[next.0..left_level]);
        row.extend(&right[next.1..right_level]);
        next = (left_level + 1, right_level + 1);

        let symbol = match (left[left_level], right[right_level]) {
            (Symbol::DONT_CARE, symbol) | (symbol, Symbol::DONT_CARE) => symbol,
            (left, right) if left == right => left,
            _ => return None,
        };

        if composition.keeps_levels {
            row.push(symbol);
        }
    }

    row.extend(&left[next.0..]);
    row.extend(&right[next.1..]);

    Some(row)
}

/// The composition with a state for each pair of states on level 0 and a path for each row between them.
fn naive_composition(left: &Nft, right: &Nft, composition: Composition<'_>) -> Nft {
    let num_removed = composition.left_levels.len() * if composition.keeps_levels { 1 } else { 2 };
    let num_levels = left.levels().num_levels() + right.levels().num_levels() - num_removed;
    let num_right = right.num_states();
    let pair = |left: State, right: State| nth_state(left.index() * num_right + right.index());

    // What a transducer does in a round of the composition, where it can also wait.
    let rounds_or_waits = |nft: &Nft| {
        let read = rounds(nft, JumpMode::default())
            .into_iter()
            .collect::<BTreeSet<_>>();

        let nothing = vec![Symbol::EPSILON; nft.levels().num_levels()];
        let states = nft
            .states()
            .filter(|&state| nft.levels().level(state) == Level::ZERO);

        let waits = states.map(|state| ((state, nothing.clone(), state), false));

        read.into_iter()
            .map(|round| (round, true))
            .chain(waits)
            .collect::<Vec<_>>()
    };

    let mut automaton = Nfa::with_states(left.num_states() * num_right);
    let mut levels = vec![Level::ZERO; automaton.num_states()];

    let right_rounds = rounds_or_waits(right);

    for ((left_source, left_row, left_target), left_moves) in rounds_or_waits(left) {
        for ((right_source, right_row, right_target), right_moves) in &right_rounds {
            if !left_moves && !right_moves {
                continue;
            }

            let Some(row) = join(&left_row, right_row, composition) else {
                continue;
            };

            let mut state = pair(left_source, *right_source);

            for (level, &symbol) in (1..).zip(&row) {
                let target = if level == num_levels {
                    pair(left_target, *right_target)
                } else {
                    levels.push(Level::from_index(level));
                    automaton.add_state()
                };

                automaton.delta.insert(state, symbol, target);
                state = target;
            }
        }
    }

    for &left_state in &left.automaton().initial {
        for &right_state in &right.automaton().initial {
            automaton.initial.insert(pair(left_state, right_state));
        }
    }

    for &left_state in &left.automaton().finals {
        for &right_state in &right.automaton().finals {
            automaton.finals.insert(pair(left_state, right_state));
        }
    }

    levels.resize(automaton.num_states(), Level::ZERO);

    Nft::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

/// The automaton that reads the symbols of all levels in turns, with the letters in place of `DONT_CARE`.
fn flat(nft: &Nft, mode: JumpMode) -> Nfa {
    let mut trimmed = nft.clone();
    trimmed.trim();

    jumps::flat(&trimmed, mode, DontCare::Replace(&LETTERS))
}

/// As many different levels of each of two transducers, in increasing order.
fn common_levels(
    rng: &mut Xoshiro256PlusPlus,
    nfts: [&Nft; 2],
    max_count: usize,
) -> [Vec<Level>; 2] {
    let nums_levels = nfts.map(|nft| nft.levels().num_levels());
    let max_count = nums_levels.into_iter().fold(max_count, usize::min);
    let count = rng.random_range(1..=max_count);

    nums_levels.map(|num_levels| {
        let mut levels = Level::all(num_levels).sample(rng, count);
        levels.sort_unstable();

        levels
    })
}

/// The transducer with many levels in place of some, which its transitions pass in jumps.
fn stretch(rng: &mut Xoshiro256PlusPlus, nft: Nft) -> Nft {
    let widths = (0..nft.levels().num_levels())
        .map(|_| {
            if rng.random_bool(0.5) {
                1
            } else {
                rng.random_range(8..20)
            }
        })
        .collect::<Vec<_>>();

    with_widths(nft, &widths)
}

/// Compares compositions with the naive ones and returns how many of them accept something.
fn compare_with_naive(
    left: &Nft,
    right: &Nft,
    [left_levels, right_levels]: &[Vec<Level>; 2],
) -> usize {
    let mut num_nonempty = 0;

    for keeps_levels in [false, true] {
        let composition = Composition {
            keeps_levels,
            ..Composition::new(left_levels, right_levels)
        };

        let composed = left.compose_with(right, composition);

        if !keeps_levels
            && [left, right].map(|nft| nft.levels().num_levels()) == [left_levels.len(); 2]
        {
            assert_matches!(composed, Err(CompositionError::NoLevels { .. }));
            continue;
        }

        let mut composed = composed.unwrap();
        assert_eq!(composed.check_levels(), Ok(()));
        assert_eq!(composed.levels().len(), composed.num_states());

        let expected = naive_composition(left, right, composition);
        assert_eq!(
            composed.levels().num_levels(),
            expected.levels().num_levels()
        );

        let [found, expected] = [&composed, &expected].map(|nft| flat(nft, JumpMode::default()));
        num_nonempty += usize::from(!expected.is_lang_empty());

        assert!(
            found.is_equivalent_to_with(&expected, OVER_SYMBOLS),
            "{left:?}\n{right:?}\n{composition:?}"
        );

        let num_states = composed.num_states();
        composed.trim();
        assert!(keeps_levels || composed.num_states() == num_states);
    }

    num_nonempty
}

#[test]
fn random_transducers() {
    let mut num_nonempty = 0;

    for seed in 0..1500 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nums_levels: [usize; 2] = array::from_fn(|_| rng.random_range(1..4));
        let [left, right] = nums_levels.map(|num_levels| random::nft(rng, num_levels));
        let common_levels = common_levels(rng, [&left, &right], 3);
        num_nonempty += compare_with_naive(&left, &right, &common_levels);
    }

    assert!(num_nonempty > 100);
}

/// Transducers with several levels in place of some, which only jumps pass.
#[test]
fn random_transducers_with_long_jumps() {
    let mut num_nonempty = 0;

    for seed in 0..1500 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);

        let [left, right] = [(); 2].map(|()| {
            let num_levels = rng.random_range(1..6);
            let nft = random::nft(rng, num_levels);

            stretch(rng, nft)
        });

        let common_levels = common_levels(rng, [&left, &right], 6);
        num_nonempty += compare_with_naive(&left, &right, &common_levels);
    }

    assert!(num_nonempty > 100);
}

/// Transducers that read many neighbouring levels together, which only jumps pass.
#[test]
fn neighbouring_common_levels() {
    let mut num_nonempty = 0;

    for seed in 0..500 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_common = rng.random_range(2..20);

        let [(left, left_start), (right, right_start)] = [(); 2].map(|()| {
            let num_levels = rng.random_range(1..4);
            let nft = random::nft(rng, num_levels);
            let common = rng.random_range(0..num_levels);

            let widths = (0..num_levels)
                .map(|level| match level {
                    _ if level == common => num_common,
                    _ if rng.random_bool(0.5) => 1,
                    _ => rng.random_range(8..20),
                })
                .collect::<Vec<_>>();

            let start = widths[..common].iter().sum::<usize>();

            (with_widths(nft, &widths), start)
        });

        let common_levels = [left_start, right_start].map(|start| {
            (start..start + num_common)
                .map(Level::from_index)
                .collect::<Vec<_>>()
        });

        num_nonempty += compare_with_naive(&left, &right, &common_levels);

        let composition = Composition {
            keeps_levels: true,
            ..Composition::new(&common_levels[0], &common_levels[1])
        };

        let on_level = left
            .read_as(JumpMode::default())
            .compose_on_level(&right, composition, &Limits::NONE)
            .unwrap();

        assert!(on_level.is_identical(&left.compose_with(&right, composition).unwrap()));
    }

    assert!(num_nonempty > 50, "{num_nonempty}");
}

/// A transducer with one state, on level 0, that leads under `key` to each of `count` final states on level 0.
fn star<K: Key>(num_levels: usize, key: K, count: usize) -> Transducer<K> {
    let mut automaton = Automaton::with_states(count + 1);
    let start = State::from(0);
    automaton.initial.insert(start);

    for target in automaton.states().skip(1) {
        automaton.delta.insert(start, key, target);
        automaton.finals.insert(target);
    }

    let levels = Levels::new(num_levels, vec![Level::ZERO; count + 1]);

    Transducer::new(automaton, levels).unwrap()
}

/// Without a limit, one step of each of the compositions would lead to 10^10 pairs of states.
#[test]
fn many_targets_of_one_step() {
    const COUNT: usize = 100_000;

    let limits = Limits::new().max_states(1000);
    let error = CompositionError::TooLarge(LimitExceeded::States { max_states: 1000 });

    // The jumps copy a symbol from the first tape to the second one, which both read.
    let symbol = LETTERS[0];
    let composed = star(2, symbol, COUNT).compose_within(&star(1, symbol, COUNT), &limits);
    assert_eq!(composed.err(), Some(error));

    let letters = Interval::new(LETTERS[0], LETTERS[2]).unwrap();
    let copy: IntervalNft = star(2, letters, COUNT);
    let composed = copy.compose_within(&star(1, letters, COUNT), &limits);
    assert_eq!(composed.err(), Some(error));
}

#[test]
fn bad_requests() -> Result<(), LevelError> {
    let nft = Nft::new(Nfa::new(), Levels::empty(2))?;

    let error = |left_levels: &[u32], right_levels: &[u32]| {
        let [left_levels, right_levels] = [left_levels, right_levels]
            .map(|levels| levels.iter().copied().map(Level::new).collect::<Vec<_>>());

        nft.compose_with(&nft, Composition::new(&left_levels, &right_levels))
            .unwrap_err()
    };

    assert_eq!(
        error(&[0, 1], &[0]),
        CompositionError::NumSynchronized { left: 2, right: 1 }
    );
    assert_eq!(
        error(&[1, 0], &[0, 1]),
        CompositionError::Order { side: Side::Left }
    );
    assert_eq!(
        error(&[0], &[2]),
        CompositionError::OutOfRange {
            side: Side::Right,
            level: Level::new(2),
            num_levels: 2
        }
    );
    assert_eq!(
        error(&[0, 1], &[0, 1]),
        CompositionError::NoLevels {
            left: 2,
            right: 2,
            num_synchronized: 2,
            keeps_levels: false
        }
    );

    Ok(())
}

/// The composition that is faster if it relates the same words as the general one.
fn compose_in_any_way(
    left: ReadAs<'_>,
    right: &Nft,
    composition: Composition<'_>,
) -> Result<Nft, CompositionError> {
    match left.compose_alike(right, composition, &Limits::NONE)? {
        Some(composed) => Ok(composed),
        None => left.compose_general(right, composition, &Limits::NONE),
    }
}

/// Compares compositions in all modes with the usual one of transducers without jumps, and returns how many of them
/// accept something.
fn compare_without_jumps(
    left: &Nft,
    right: &Nft,
    [left_levels, right_levels]: &[Vec<Level>; 2],
) -> usize {
    let mut num_nonempty = 0;

    for (mode, keeps_levels) in MODES
        .into_iter()
        .flat_map(|mode| [false, true].map(|keeps_levels| (mode, keeps_levels)))
    {
        let composition = Composition {
            keeps_levels,
            ..Composition::new(left_levels, right_levels)
        };

        let written = [left, right].map(|nft| written_out(nft, mode));
        let expected = written[0].compose_with(&written[1], composition);

        let [left_in_mode, written_left] = [left, &written[0]].map(|nft| nft.read_as(mode));
        let general = left_in_mode.compose_general(right, composition, &Limits::new());
        let chosen = compose_in_any_way(left_in_mode, right, composition);
        let padded = left_in_mode.compose_padded(right, composition, &Limits::new());

        // Without jumps, no transition can end like another one from the same state.
        let padded_written = written_left.compose_padded(&written[1], composition, &Limits::new());

        let Ok(expected) = expected else {
            for composition in [expected, general, chosen, padded, padded_written] {
                assert_matches!(composition, Err(CompositionError::NoLevels { .. }));
            }

            continue;
        };

        let general = general.unwrap();
        assert_eq!(general.levels().len(), general.num_states());
        assert!(mode != JumpMode::NoJump || !general.has_jumps());

        let [padded, padded_written] = [padded, padded_written].map(Result::unwrap);

        for composed in [&general, &padded, &padded_written] {
            assert_eq!(composed.check_levels(), Ok(()));
            assert_eq!(
                composed.levels().num_levels(),
                expected.levels().num_levels()
            );
        }

        let are_equivalent =
            |left: &Nfa, right: &Nfa| left.is_equivalent_to_with(right, OVER_SYMBOLS);

        let mut expected = flat(&expected, JumpMode::default());
        num_nonempty += usize::from(!expected.is_lang_empty());

        let [mut general, mut padded, mut padded_written] =
            [general, padded, padded_written].map(|nft| flat(&nft, mode));

        assert!(
            are_equivalent(&general, &expected),
            "{left:?}\n{right:?}\n{composition:?} {mode:?}"
        );

        // On one level and without jumps, `DONT_CARE` does not match `EPSILON`.
        if mode != JumpMode::NoJump || left_levels.len() > 1 {
            let mut chosen = chosen.unwrap();
            assert_eq!(chosen.check_levels(), Ok(()));
            assert!(are_equivalent(&flat(&chosen, mode), &expected));

            let num_states = chosen.num_states();
            chosen.trim();
            assert!(keeps_levels || chosen.num_states() == num_states);
        }

        // If both read just one level, the loops with which they wait become loops of the result.
        if [left, right].map(|nft| nft.levels().num_levels()) == [1; 2] {
            for nfa in [
                &mut expected,
                &mut general,
                &mut padded,
                &mut padded_written,
            ] {
                nfa.remove_epsilon(Symbol::EPSILON);
            }
        }

        assert!(
            are_equivalent(&padded, &expected) && are_equivalent(&padded_written, &expected),
            "padded {left:?}\n{right:?}\n{composition:?} {mode:?}"
        );
    }

    num_nonempty
}

#[test]
fn random_transducers_in_all_modes() {
    let mut num_nonempty = 0;

    for seed in 0..1000 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);

        let [left, right] = array::from_fn(|_| {
            let num_levels = rng.random_range(1..4);
            random::nft(rng, num_levels)
        });

        let common_levels = common_levels(rng, [&left, &right], 3);
        num_nonempty += compare_without_jumps(&left, &right, &common_levels);
    }

    assert!(num_nonempty > 300, "{num_nonempty}");
}

/// Transducers with many levels that only jumps pass.
#[test]
fn long_jumps_in_all_modes() {
    let mut num_nonempty = 0;

    for seed in 0..500 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);

        let [left, right] = array::from_fn(|_| {
            let num_levels = rng.random_range(1..6);
            let nft = random::nft(rng, num_levels);

            stretch(rng, nft)
        });

        let common_levels = common_levels(rng, [&left, &right], 6);
        num_nonempty += compare_without_jumps(&left, &right, &common_levels);
    }

    assert!(num_nonempty > 50, "{num_nonempty}");
}

/// Transducers with many more levels than states.
#[test]
fn many_levels() {
    let mut num_nonempty = 0;

    for seed in 0..30 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let long = nft_with_many_levels(rng);

        let other = if rng.random_bool(0.5) {
            nft_with_many_levels(rng)
        } else {
            let num_levels = rng.random_range(1..4);
            short_nft(rng, num_levels)
        };

        let mut levels = [&long, &other].map(|nft| random_levels(rng, nft, 3));
        let num_common = levels[0].len().min(levels[1].len());

        for levels in &mut levels {
            levels.truncate(num_common);
        }

        num_nonempty += if rng.random_bool(0.5) {
            compare_without_jumps(&long, &other, &levels)
        } else {
            levels.reverse();
            compare_without_jumps(&other, &long, &levels)
        };
    }

    assert!(num_nonempty > 10, "{num_nonempty}");
}

#[test]
fn one_long_jump() {
    let a = Symbol::from(b'a');
    let copy = transducer(200, &[0], &[(0, a, 0)], 0);

    let last = [Level::new(199)];

    let compose = |mode| {
        let composition = Composition {
            keeps_levels: true,
            ..Composition::new(&last, &[Level::ZERO])
        };

        copy.read_as(mode)
            .compose_general(&copy, composition, &Limits::new())
            .unwrap()
    };

    let composition = compose(JumpMode::RepeatSymbol);
    assert_eq!(composition.levels().num_levels(), 399);
    assert!(composition.num_states() < 5);
    assert!(composition.automaton().delta.num_transitions() < 5);

    // Without jumps, there is a state on each level.
    assert!(compose(JumpMode::NoJump).num_states() >= 399);
}

/// Two transitions under a are one jump only if a jump repeats its symbol.
#[test]
fn transitions_under_one_symbol() {
    let transitions = [(0, A, 1), (1, A, 2), (2, B, 0)];
    let left = transducer(20, &[0, 1, 2], &transitions, 0);
    let right = transducer(1, &[0], &[(0, B, 0)], 0);

    let common_levels = [19, 0].map(|level| vec![Level::new(level)]);
    let num_nonempty = compare_without_jumps(&left, &right, &common_levels);
    assert_eq!(num_nonempty, 6);
}

/// With 32 bits, there are fewer numbers of states than pairs of a state and a level.
#[test]
fn many_states_on_many_levels() {
    let [a, b] = b"ab".map(Symbol::from);
    let num_levels = 22_000;

    // Most of the states have no transitions.
    let left = transducer(
        num_levels,
        &vec![0; 70_000],
        &[(0, a, 0), (0, b, 1), (1, a, 0)],
        0,
    );

    let right = transducer(2, &[0, 1], &[(0, a, 1), (0, b, 1), (1, b, 0)], 0);

    let composed = left
        .compose_with(&right, Composition::new(&[Level::ZERO], &[Level::ZERO]))
        .unwrap();

    // The last level of the result is that of the right transducer.
    let expected = transducer(
        num_levels,
        &[0, 21_999, 0],
        &[(0, a, 1), (1, b, 0), (0, b, 2), (2, a, 1)],
        0,
    );

    assert_eq!(composed.is_equivalent_to(&expected), Ok(true));
}

/// The order of rounds of one transducer alone does not matter, so the result has only one of the two.
#[test]
fn independent_rounds() {
    let mut step = Nfa::with_states(2);
    let [start, end] = [0, 1].map(State::from);
    step.delta.insert(start, Symbol::EPSILON, end);
    step.initial.insert(start);
    step.finals.insert(end);
    let step = Nft::from(step);

    let composition = Composition {
        keeps_levels: true,
        ..Composition::new(&[Level::ZERO], &[Level::ZERO])
    };

    let mut composed = step
        .read_as(JumpMode::default())
        .compose_general(&step, composition, &Limits::new())
        .unwrap();

    composed.trim();

    // Both orders would take four states and five transitions.
    assert!(composed.num_states() < 4);
    assert!(composed.automaton().delta.num_transitions() < 5);
}

#[test]
fn many_projected_levels() {
    // Each common level can be left in two ways that meet again, so there are 2^100 ways through all of them.
    let num_levels: u16 = 101;
    let levels = iter::once(0)
        .chain((1..num_levels.into()).flat_map(|level| [level; 2]))
        .collect::<Vec<_>>();

    let mut transitions = vec![(0, A, 1), (0, A, 2)];

    for level in 1..num_levels {
        for source in [2 * level - 1, 2 * level] {
            if level + 1 == num_levels {
                transitions.push((source, B, 0));
            } else {
                transitions
                    .extend([2 * level + 1, 2 * level + 2].map(|target| (source, A, target)));
            }
        }
    }

    let nft = transducer(num_levels.into(), &levels, &transitions, 0);

    let common = (0..u32::from(num_levels) - 1)
        .map(Level::new)
        .collect::<Vec<_>>();

    let composition = nft
        .read_as(JumpMode::default())
        .compose_general(&nft, Composition::new(&common, &common), &Limits::new())
        .unwrap();

    assert!(composition.num_states() < 10);
    let expected = transducer(2, &[0, 1], &[(0, B, 1), (1, B, 0)], 0);
    assert_eq!(composition.is_equivalent_to(&expected), Ok(true));
}
