//! Compositions on one common level of each transducer, against the composition by its definition and the general one.

mod general;

use std::collections::BTreeSet;
use std::error::Error;
use std::{array, assert_matches, slice};

use mata_core::nft::{
    Composition, CompositionError, CompositionNormalization, DontCare, JumpMode, Side,
};
use mata_core::{
    Automaton, Interval, IntervalNft, Key, Level, LevelError, Levels, LimitExceeded, Limits, Nfa,
    Nft, State, Symbol, Transducer, Transition, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use super::jumps::{self, MODES, assert_alike, short_nft, with_widths, written_out};
use super::{A, B, transducer};
use crate::{interval, naive, random};

const LETTERS: [Symbol; 2] = [A, B];

/// The levels of the transducers and one more.
const LEVELS: &[Level] = &[Level::ZERO, Level::new(1), Level::new(2)];

/// The composition on one level of each transducer.
fn composition(left_level: usize, right_level: usize) -> Composition<'static> {
    Composition::new(
        slice::from_ref(&LEVELS[left_level]),
        slice::from_ref(&LEVELS[right_level]),
    )
}

const NORMALIZATIONS: [CompositionNormalization; 3] = [
    CompositionNormalization::None,
    CompositionNormalization::Generated,
    CompositionNormalization::Trim,
];

/// A transducer with some states on each level and transitions from all of them, which accepts something in most
/// cases.
fn dense_transducer<K: Key>(
    rng: &mut Xoshiro256PlusPlus,
    num_levels: usize,
    mut key: impl FnMut(&mut Xoshiro256PlusPlus) -> K,
) -> Transducer<K> {
    let levels = (0..)
        .map(Level::new)
        .take(num_levels)
        .flat_map(|level| vec![level; rng.random_range(1..4)])
        .collect::<Vec<_>>();

    let mut automaton = Automaton::with_states(levels.len());

    for (source, &level) in levels.iter().enumerate() {
        let next = (level.index() + 1) % num_levels;

        for _ in 0..rng.random_range(1..4) {
            let ends = (0..levels.len())
                .filter(|&target| {
                    let target = levels[target];
                    target.index() == next || rng.random_ratio(1, 4) && level.can_lead_to(target)
                })
                .collect::<Vec<_>>();

            let key = key(rng);
            let target = *ends.choose(rng).unwrap();
            let [source, target] = [source, target].map(State::from_index);
            automaton.delta.insert(source, key, target);
        }

        if level == Level::ZERO && rng.random_bool(0.5) {
            automaton.finals.insert(State::from_index(source));
        }
    }

    automaton.initial.insert(0);

    Transducer::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

/// An automaton that reads a symbol from every tape at once, or `EPSILON`, which reads nothing.
#[derive(Debug)]
struct RowAutomaton<Q> {
    initial: BTreeSet<Q>,
    finals: BTreeSet<Q>,
    /// Sorted by their source.
    moves: Vec<(Q, Word, Q)>,
}

impl<Q: Copy + Ord> RowAutomaton<Q> {
    fn new(
        initial: BTreeSet<Q>,
        finals: BTreeSet<Q>,
        mut moves: Vec<(Q, Word, Q)>,
    ) -> RowAutomaton<Q> {
        moves.sort_unstable();

        RowAutomaton {
            initial,
            finals,
            moves,
        }
    }

    fn moves_from(&self, state: Q) -> &[(Q, Word, Q)] {
        let start = self.moves.partition_point(|(source, ..)| *source < state);
        let len = self.moves[start..].partition_point(|(source, ..)| *source == state);

        &self.moves[start..start + len]
    }

    /// Whether the state is final and the positions are those at the ends of the words.
    fn is_accepting(&self, state: Q, positions: &[usize], words: &[&[Symbol]]) -> bool {
        self.finals.contains(&state)
            && positions
                .iter()
                .copied()
                .eq(words.iter().map(|word| word.len()))
    }

    /// Whether some run reads the given words, one from each tape.
    fn relates(&self, words: &[&[Symbol]]) -> bool {
        let start = vec![0; words.len()];
        let mut stack = self
            .initial
            .iter()
            .map(|&state| (state, start.clone()))
            .collect::<Vec<_>>();

        let mut seen = stack.iter().cloned().collect::<BTreeSet<_>>();

        while let Some((state, positions)) = stack.pop() {
            if self.is_accepting(state, &positions, words) {
                return true;
            }

            for (_, row, target) in self.moves_from(state) {
                let next = (*target, read(row, &positions, words));

                if let (target, Some(positions)) = next
                    && seen.insert((target, positions.clone()))
                {
                    stack.push((target, positions));
                }
            }
        }

        false
    }

    /// The number of runs that read the given words, if there is no cycle under `EPSILON`.
    fn num_accepting_runs(&self, words: &[&[Symbol]]) -> usize {
        let start = vec![0; words.len()];

        self.initial
            .iter()
            .map(|&state| self.num_runs(state, &start, words))
            .sum()
    }

    /// The number of runs from `state` and `positions` on that read the rest of the given words.
    fn num_runs(&self, state: Q, positions: &[usize], words: &[&[Symbol]]) -> usize {
        let num_longer = self
            .moves_from(state)
            .iter()
            .filter_map(|(_, row, target)| {
                read(row, positions, words)
                    .map(|positions| self.num_runs(*target, &positions, words))
            })
            .sum::<usize>();

        usize::from(self.is_accepting(state, positions, words)) + num_longer
    }
}

/// The positions in `words` after `row` has been read.
fn read(row: &[Symbol], positions: &[usize], words: &[&[Symbol]]) -> Option<Vec<usize>> {
    row.iter()
        .zip(positions)
        .zip(words)
        .map(|((&symbol, &position), word)| {
            if symbol == Symbol::EPSILON {
                Some(position)
            } else {
                (word.get(position) == Some(&symbol)).then_some(position + 1)
            }
        })
        .collect()
}

/// The rounds of a transducer, where `DONT_CARE` reads each of three letters.
fn rounds(nft: &Nft, mode: JumpMode) -> RowAutomaton<State> {
    let moves = jumps::rounds(nft, mode)
        .into_iter()
        .flat_map(|(source, row, target)| {
            let rows = row.iter().fold(vec![Word::new()], |rows, symbol| {
                let read = if *symbol == Symbol::DONT_CARE {
                    super::LETTERS.as_slice()
                } else {
                    slice::from_ref(symbol)
                };

                naive::longer_words(&rows, read)
            });

            rows.into_iter().map(move |row| (source, row, target))
        });

    let initial = nft.automaton().initial.iter().copied().collect();
    let finals = nft.automaton().finals.iter().copied().collect();

    RowAutomaton::new(initial, finals, moves.collect())
}

/// The composition by its definition. The two read a round together, or one of them reads a round with `EPSILON` on
/// the common level alone.
fn composed_rounds(
    left: &Nft,
    right: &Nft,
    composition: Composition<'_>,
    mode: JumpMode,
) -> RowAutomaton<(State, State)> {
    let common = common_levels(composition);
    let empty_left = vec![Symbol::EPSILON; left.levels().num_levels()];
    let empty_right = vec![Symbol::EPSILON; right.levels().num_levels()];
    let left_states = left.automaton().states();
    let right_states = right.automaton().states();
    let [left, right] = [left, right].map(|nft| rounds(nft, mode));

    let row = |left: &[Symbol], right: &[Symbol]| {
        let (left_before, left_after) = left.split_at(common[0]);
        let (right_before, right_after) = right.split_at(common[1]);
        let kept = &left_after[..usize::from(composition.keeps_levels)];

        [
            left_before,
            right_before,
            kept,
            &left_after[1..],
            &right_after[1..],
        ]
        .concat()
    };

    let mut moves = Vec::new();

    for (left_source, left_row, left_target) in &left.moves {
        if left_row[common[0]] == Symbol::EPSILON {
            for state in right_states.clone() {
                moves.push((
                    (*left_source, state),
                    row(left_row, &empty_right),
                    (*left_target, state),
                ));
            }

            continue;
        }

        for (right_source, right_row, right_target) in &right.moves {
            if left_row[common[0]] == right_row[common[1]] {
                moves.push((
                    (*left_source, *right_source),
                    row(left_row, right_row),
                    (*left_target, *right_target),
                ));
            }
        }
    }

    for (source, right_row, target) in &right.moves {
        if right_row[common[1]] == Symbol::EPSILON {
            for state in left_states.clone() {
                moves.push((
                    (state, *source),
                    row(&empty_left, right_row),
                    (state, *target),
                ));
            }
        }
    }

    let pairs = |left: &BTreeSet<State>, right: &BTreeSet<State>| {
        left.iter()
            .flat_map(|&left| right.iter().map(move |&right| (left, right)))
            .collect()
    };

    RowAutomaton::new(
        pairs(&left.initial, &right.initial),
        pairs(&left.finals, &right.finals),
        moves,
    )
}

/// Whether the transition does not lead to the next level and is not one under `EPSILON` over a whole round.
fn is_jump<K: Key>(levels: &Levels, transition: Transition<K>) -> bool {
    let source = levels.level(transition.source).index();
    let target = levels.level(transition.target).index();
    let is_epsilon = transition.symbol == Symbol::EPSILON.into();
    let skips_round = is_epsilon && source == 0 && target == 0;

    target != (source + 1) % levels.num_levels() && !skips_round
}

/// Checks that the composition relates the same words as the one by definition, among all short ones, and returns how
/// many of them it relates.
fn assert_composition(
    left: &Nft,
    right: &Nft,
    composition: Composition<'_>,
    mode: JumpMode,
) -> usize {
    let composed = left
        .read_as(mode)
        .compose_on_level(right, composition, &Limits::new())
        .unwrap();

    assert_composed(&composed, left, right, composition, mode)
}

/// Checks that `composed` relates the same words as the composition by definition, among all short ones, and returns
/// how many of them it relates.
fn assert_composed(
    composed: &Nft,
    left: &Nft,
    right: &Nft,
    composition: Composition<'_>,
    mode: JumpMode,
) -> usize {
    assert_eq!(composed.check_levels(), Ok(()));

    if mode == JumpMode::NoJump {
        let mut transitions = composed.automaton().delta.transitions();
        assert!(!transitions.any(|transition| is_jump(composed.levels(), transition)));
    }

    if composition.normalization == CompositionNormalization::Trim || !composition.keeps_levels {
        let mut trimmed = composed.clone();
        trimmed.trim();
        assert_eq!(composed.num_states(), trimmed.num_states());
    }

    let expected = composed_rounds(left, right, composition, mode);

    assert_relation(composed, &expected, [left, right], composition, mode)
}

/// Checks that `composed` relates the same words as `expected`, among all short ones, and returns how many of them it
/// relates.
fn assert_relation<Q: Copy + Ord>(
    composed: &Nft,
    expected: &RowAutomaton<Q>,
    nfts: [&Nft; 2],
    composition: Composition<'_>,
    mode: JumpMode,
) -> usize {
    let found = rounds(composed, mode);
    let num_levels = composed.levels().num_levels();
    let words = naive::all_words(&LETTERS, if num_levels > 3 { 1 } else { 2 });
    let mut indices = vec![0; num_levels];
    let mut num_related = 0;

    loop {
        let tuple = indices
            .iter()
            .map(|&index: &usize| words[index].as_slice())
            .collect::<Vec<_>>();

        let is_related = expected.relates(&tuple);
        num_related += usize::from(is_related);

        assert_eq!(
            found.relates(&tuple),
            is_related,
            "{tuple:?} for {composition:?} of {nfts:?} in the mode {mode:?}"
        );

        let Some(level) = indices.iter().position(|&index| index + 1 < words.len()) else {
            return num_related;
        };

        indices[level] += 1;
        indices[..level].fill(0);
    }
}

/// The common level of the left transducer and the one of the right transducer.
fn common_levels(composition: Composition<'_>) -> [usize; 2] {
    [composition.left_levels, composition.right_levels].map(|levels| levels[0].index())
}

/// A random transducer that reads something in most cases, unlike that of `random::nft`.
fn dense_nft(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Nft {
    dense_transducer(rng, num_levels, |rng| match rng.random_range(0..10) {
        0 => Symbol::DONT_CARE,
        1 | 2 => Symbol::EPSILON,
        letter => LETTERS[letter % 2],
    })
}

/// Ways to split the symbols from 0 to 2 into classes, each with its first and its last symbol.
const CLASSES: [&[[u32; 2]]; 4] = [
    &[[0, 0], [1, 1], [2, 2]],
    &[[0, 0], [1, 2]],
    &[[0, 1], [2, 2]],
    &[[0, 2]],
];

/// A random interval that has all symbols of a class or none of them.
fn interval_of(rng: &mut Xoshiro256PlusPlus, classes: &[[u32; 2]]) -> Interval {
    let first = rng.random_range(0..classes.len());
    let last = rng.random_range(first..classes.len());

    interval(classes[first][0], classes[last][1])
}

/// A random transducer over intervals that reads something in most cases.
fn dense_interval_nft(
    rng: &mut Xoshiro256PlusPlus,
    num_levels: usize,
    classes: &[[u32; 2]],
) -> IntervalNft {
    dense_transducer(rng, num_levels, |rng| match rng.random_range(0..10) {
        0 => Symbol::DONT_CARE.into(),
        1 | 2 => Interval::EPSILON,
        _ => interval_of(rng, classes),
    })
}

/// A random composition of transducers with these numbers of levels and its mode, or nothing if its result has no
/// levels.
fn random_composition(
    rng: &mut Xoshiro256PlusPlus,
    num_levels: [usize; 2],
) -> Option<(Composition<'static>, JumpMode)> {
    let [left_level, right_level] = num_levels.map(|num_levels| rng.random_range(0..num_levels));

    let composition = Composition {
        keeps_levels: rng.random_bool(0.5),
        normalization: NORMALIZATIONS[rng.random_range(0..3)],
        ..composition(left_level, right_level)
    };

    let mode = MODES[rng.random_range(0..3)];

    (composition.keeps_levels || num_levels != [1, 1]).then_some((composition, mode))
}

#[test]
fn random() {
    let mut num_nonempty = 0;

    for seed in 0..1500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let [num_left, num_right] = [(); 2].map(|()| rng.random_range(1..4));

        let mut generate = |num_levels| {
            if seed % 3 == 0 {
                random::nft(&mut rng, num_levels)
            } else {
                dense_nft(&mut rng, num_levels)
            }
        };

        let [mut left, mut right] = [generate(num_left), generate(num_right)];

        let Some((composition, mode)) = random_composition(&mut rng, [num_left, num_right]) else {
            continue;
        };

        if mode == JumpMode::NoJump {
            for nft in [&mut left, &mut right] {
                nft.unwind_jumps(DontCare::Keep);
            }
        }

        let num_related = assert_composition(&left, &right, composition, mode);
        num_nonempty += usize::from(num_related > 0);
    }

    assert!(num_nonempty > 300, "{num_nonempty}");
}

/// Checks the fastest right composition among all short words. Without jumps, it relates the same ones as the
/// composition by definition, and else the same ones as the general composition. Returns how many of them it relates.
fn assert_fastest(
    left: &IntervalNft,
    right: &IntervalNft,
    composition: Composition<'_>,
    mode: JumpMode,
) -> usize {
    let composed = left
        .read_as(mode)
        .compose_in_any_way(right, composition, &Limits::NONE)
        .unwrap()
        .to_nft();

    let [left, right] = [left, right].map(IntervalNft::to_nft);

    if mode == JumpMode::NoJump {
        return assert_composed(&composed, &left, &right, composition, mode);
    }

    assert_eq!(composed.check_levels(), Ok(()));

    let general = left
        .read_as(mode)
        .compose_general(&right, composition, &Limits::new())
        .unwrap();

    let expected = rounds(&general, mode);

    assert_relation(&composed, &expected, [&left, &right], composition, mode)
}

/// The transducer without the jumps that are more than a round under `EPSILON`.
fn without_jumps(nft: IntervalNft) -> IntervalNft {
    let (mut automaton, levels) = nft.into_parts();

    automaton.delta = automaton
        .delta
        .transitions()
        .filter(|&transition| !is_jump(&levels, transition))
        .collect();

    while automaton.num_states() < levels.len() {
        automaton.add_state();
    }

    IntervalNft::new(automaton, levels).unwrap()
}

#[test]
fn random_intervals() {
    let mut num_alike = 0;

    for seed in 0..250 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = [(); 2].map(|()| rng.random_range(1..4));

        let Some((composition, mode)) = random_composition(&mut rng, num_levels) else {
            continue;
        };

        let classes = CLASSES[rng.random_range(0..CLASSES.len())];

        let [left, right] = num_levels.map(|num_levels| {
            let nft = dense_interval_nft(&mut rng, num_levels, classes);

            if mode == JumpMode::NoJump || rng.random_bool(0.8) {
                without_jumps(nft)
            } else {
                nft
            }
        });

        let composed = left
            .read_as(mode)
            .compose_on_level(&right, composition, &Limits::new())
            .unwrap();

        let (left_nft, right_nft) = (left.to_nft(), right.to_nft());
        assert_composed(&composed.to_nft(), &left_nft, &right_nft, composition, mode);

        assert_fastest(&left, &right, composition, mode);

        if let Some(alike) = left
            .read_as(mode)
            .compose_alike(&right, composition, &Limits::new())
            .unwrap()
        {
            assert_composed(&alike.to_nft(), &left_nft, &right_nft, composition, mode);
            num_alike += 1;
        }
    }

    assert!(num_alike > 25);
}

/// A random transducer with one or two levels whose jumps can copy a symbol from one tape to the other. Every second
/// one has jumps only, so no other transition can relate the words of a wrong one.
fn copying_nft(rng: &mut Xoshiro256PlusPlus, classes: &[[u32; 2]]) -> IntervalNft {
    let only_copies = rng.random_bool(0.5);

    let num_levels = if only_copies {
        1
    } else {
        rng.random_range(1..3)
    };

    let nft = dense_transducer(rng, num_levels, |rng| {
        if rng.random_ratio(1, 5) {
            Interval::EPSILON
        } else {
            interval_of(rng, classes)
        }
    });

    if !only_copies {
        return nft;
    }

    let (automaton, _) = nft.into_parts();
    let levels = Levels::new(2, automaton.states().map(|_| Level::ZERO));

    IntervalNft::new(automaton, levels).unwrap()
}

#[test]
fn random_transducers_that_copy() {
    let mut num_composed = [0; 4];

    for seed in 0..500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let classes = CLASSES[rng.random_range(0..CLASSES.len())];
        let nfts = [(); 2].map(|()| copying_nft(&mut rng, classes));
        let [left, right] = nfts.each_ref();
        let num_levels = nfts.each_ref().map(|nft| nft.levels().num_levels());

        let Some((composition, _)) = random_composition(&mut rng, num_levels) else {
            continue;
        };

        let mode = JumpMode::RepeatSymbol;

        let composition = Composition {
            normalization: CompositionNormalization::Trim,
            ..composition
        };

        assert_fastest(left, right, composition, mode);

        // Only one common level can be read this way.
        let both = Composition {
            left_levels: &LEVELS[..2],
            right_levels: &LEVELS[..2],
            keeps_levels: true,
            ..composition
        };

        if num_levels == [2, 2] {
            let composed = left.compose_identities(right, both, &Limits::new());
            assert!(composed.unwrap().is_none());
        }

        if let Some(composed) = left
            .compose_identities(right, composition, &Limits::new())
            .unwrap()
        {
            let levels = common_levels(composition);
            num_composed[2 * levels[0] + levels[1]] += 1;
            assert_composed(
                &composed.to_nft(),
                &left.to_nft(),
                &right.to_nft(),
                composition,
                mode,
            );
        }
    }

    // The second levels of both are never the common ones.
    assert!(
        num_composed[..3].iter().all(|&count| count > 20),
        "{num_composed:?}"
    );
    assert_eq!(num_composed[3], 0);
}

/// The transducer with one state, on level 0, and a loop under each of `keys`.
fn loops(num_levels: usize, keys: &[Interval]) -> IntervalNft {
    let transitions = keys.iter().map(|&key| (0, key, 0)).collect::<Vec<_>>();
    transducer(num_levels, &[0], &transitions, 0)
}

#[test]
fn waiting_rounds() {
    let letters = interval(1, 5);
    let copy = loops(2, &[letters]);
    let writer = interval_map(Interval::EPSILON, letters);
    let composition = composition(1, 0);
    let composed = copy
        .compose_identities(&writer, composition, &Limits::new())
        .unwrap();

    let composed = composed.unwrap().to_nft();
    assert_composed(
        &composed,
        &copy.to_nft(),
        &writer.to_nft(),
        composition,
        JumpMode::RepeatSymbol,
    );

    // In no round, both of them wait.
    assert!(!composed.has_epsilon_cycle());
}

#[test]
fn copied_symbols() {
    let letters = interval(1, 5);
    let map = interval_map(letters, interval(3, 9));
    let copy = loops(2, &[letters]);

    let is_composed =
        |left: &IntervalNft, right: &IntervalNft, levels: [usize; 2], keeps_levels| {
            let composition = Composition {
                keeps_levels,
                ..composition(levels[0], levels[1])
            };

            left.compose_identities(right, composition, &Limits::new())
                .unwrap()
                .is_some()
        };

    for keeps_levels in [false, true] {
        assert!(is_composed(&copy, &copy, [1, 0], keeps_levels));
        assert!(is_composed(&map, &copy, [1, 0], keeps_levels));
        assert!(is_composed(&copy, &map, [0, 1], keeps_levels));
        assert!(is_composed(&copy, &map, [0, 0], keeps_levels));
        assert!(!is_composed(&copy, &copy, [1, 1], keeps_levels));

        // The symbols that the right one copies have two places in the result if the common level stays.
        assert_eq!(
            is_composed(&map, &copy, [0, 0], keeps_levels),
            !keeps_levels
        );

        let others = [
            map.clone(),
            loops(2, &[Interval::EPSILON]),
            loops(1, &[letters]),
        ];

        for other in &others {
            assert!(!is_composed(&map, other, [1, 0], keeps_levels));
            assert!(!is_composed(other, &map, [0, 1], keeps_levels));
        }

        for other in [
            loops(3, &[letters]),
            loops(2, &[letters, Symbol::DONT_CARE.into()]),
        ] {
            assert!(!is_composed(&copy, &other, [1, 0], keeps_levels));
            assert!(!is_composed(&other, &copy, [1, 0], keeps_levels));
        }
    }
}

/// The transducer that reads `input` on one tape and `output` on the other one, over and over again.
fn interval_map(input: Interval, output: Interval) -> IntervalNft {
    transducer(2, &[0, 1], &[(0, input, 1), (1, output, 0)], 0)
}

#[test]
fn overlapping_intervals() {
    let [any, last] = [Symbol::DONT_CARE, Symbol::new(u32::MAX - 2)];
    let ends = [interval(1, 3), interval(7, 9)];

    // What the left one writes, what the right one reads, and the symbols on the common level.
    for (output, input, common) in [
        (interval(5, 20), interval(10, 30), Some(interval(10, 20))),
        (
            interval(0, last.value()),
            interval(8, 8),
            Some(interval(8, 8)),
        ),
        (interval(0, 4), interval(5, 6), None),
        (any.into(), interval(5, 6), Some(interval(5, 6))),
        (any.into(), any.into(), Some(any.into())),
        // `DONT_CARE` at the end of an interval is a symbol like the others.
        (interval(5, any.value()), interval(1, 3), None),
        (
            interval(5, any.value()),
            any.into(),
            Some(interval(5, any.value())),
        ),
        (
            interval(5, any.value()),
            interval(7, any.value()),
            Some(interval(7, any.value())),
        ),
    ] {
        let left = interval_map(ends[0], output);
        let right = interval_map(input, ends[1]);

        for keeps_levels in [false, true] {
            let composition = Composition {
                keeps_levels,
                normalization: CompositionNormalization::Trim,
                ..composition(1, 0)
            };

            let composed = left
                .read_as(JumpMode::NoJump)
                .compose_on_level(&right, composition, &Limits::new())
                .unwrap();

            let mut keys = composed.automaton().delta.used_keys().to_vec();
            keys.sort_unstable();
            let mut expected = Vec::from_iter(common.map(|_| ends).into_iter().flatten());
            expected.extend(common.filter(|_| keeps_levels));
            expected.sort_unstable();
            assert_eq!(keys, expected);
        }
    }
}

/// The words that a random run reads, if it ends in a final state.
fn random_tuple<Q: Copy + Ord>(
    rng: &mut Xoshiro256PlusPlus,
    automaton: &RowAutomaton<Q>,
) -> Option<Vec<Word>> {
    let mut state = *automaton.initial.first()?;
    let mut tuple = Vec::new();

    for _ in 0..rng.random_range(1..40) {
        let (_, row, target) = automaton.moves_from(state).choose(rng)?;
        tuple.resize(row.len(), Word::new());

        for (word, &symbol) in tuple.iter_mut().zip(row) {
            if symbol != Symbol::EPSILON {
                word.push(symbol);
            }
        }

        state = *target;
    }

    automaton.finals.contains(&state).then_some(tuple)
}

/// A transducer that maps letters to letters, with a state on level 1 for each state and letter. With
/// `probability`, there also is a jump over both levels.
fn letter_map(
    rng: &mut Xoshiro256PlusPlus,
    num_states: usize,
    num_targets: usize,
    probability: f64,
) -> Nft {
    let mut automaton = Nfa::with_states(num_states);

    let letter_or_special = |letter, rng: &mut Xoshiro256PlusPlus| match rng.random_range(0..40) {
        0 => Symbol::EPSILON,
        1 => Symbol::DONT_CARE,
        _ => letter,
    };

    for source in 0..num_states {
        for input in LETTERS {
            let input = letter_or_special(input, rng);

            if rng.random_bool(probability) {
                let target = State::from_index(rng.random_range(0..num_targets));
                automaton
                    .delta
                    .insert(State::from_index(source), input, target);

                if rng.random() {
                    continue;
                }
            }

            let inner = automaton.add_state();
            automaton
                .delta
                .insert(State::from_index(source), input, inner);

            let num_outputs = if rng.random_ratio(1, 10) { 2 } else { 1 };

            for _ in 0..num_outputs {
                let letter = LETTERS[rng.random_range(0..2)];
                let output = letter_or_special(letter, rng);
                let target = State::from_index(rng.random_range(0..num_targets));
                automaton.delta.insert(inner, output, target);
            }
        }

        if rng.random_bool(0.5) {
            automaton.finals.insert(State::from_index(source));
        }
    }

    automaton.initial.insert(0);

    let levels = automaton
        .states()
        .map(|state| Level::new((state.index() >= num_states).into()));

    let levels = Levels::new(2, levels);

    Nft::new(automaton, levels).unwrap()
}

#[test]
fn large() {
    let mut num_related = 0;

    for (seed, (num_targets, keeps_levels, mode, probability)) in (0..).zip([
        (40, false, JumpMode::RepeatSymbol, 0.0),
        (60, false, JumpMode::RepeatSymbol, 0.0),
        (160, false, JumpMode::RepeatSymbol, 0.0),
        (40, true, JumpMode::RepeatSymbol, 0.0),
        (40, false, JumpMode::RepeatSymbol, 0.6),
        (40, false, JumpMode::AppendDontCares, 0.2),
    ]) {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let left = letter_map(&mut rng, 200, 200, probability);
        let right = letter_map(&mut rng, 160, num_targets, probability);
        let composition = Composition {
            keeps_levels,
            ..composition(1, 0)
        };

        let composed = left
            .read_as(mode)
            .compose_on_level(&right, composition, &Limits::new())
            .unwrap();

        let [left_intervals, right_intervals] = [&left, &right].map(IntervalNft::from);

        let over_intervals = left_intervals
            .read_as(mode)
            .compose_on_level(&right_intervals, composition, &Limits::new())
            .unwrap()
            .to_nft();

        let expected = composed_rounds(&left, &right, composition, mode);

        for composed in [composed, over_intervals] {
            assert_eq!(composed.check_levels(), Ok(()));
            assert!(composed.num_states() > 1 << 12);

            let found = rounds(&composed, mode);

            for _ in 0..100 {
                for automaton in [
                    random_tuple(&mut rng, &found),
                    random_tuple(&mut rng, &expected),
                ] {
                    let Some(mut words) = automaton else {
                        continue;
                    };

                    for _ in 0..2 {
                        let tuple = words.iter().map(Vec::as_slice).collect::<Vec<_>>();
                        let is_related = expected.relates(&tuple);
                        assert_eq!(found.relates(&tuple), is_related, "{seed} {tuple:?}");
                        num_related += usize::from(is_related);
                        words.last_mut().unwrap().push(A);
                    }
                }
            }
        }
    }

    assert!(num_related > 200);
}

/// Reads `row`, or goes from the start into a cycle that it never leaves, or comes from such a cycle that it never
/// enters.
///
/// The cycles read `a`.
fn with_cycles(row: [Symbol; 2], lens: [usize; 2]) -> Nft {
    let [start, end] = [0, 1].map(State::from);
    let mut automaton = Nfa::with_states(2);
    let mut levels = vec![Level::ZERO; 2];

    let mut add = |automaton: &mut Nfa, source, [input, output]: [Symbol; 2], target| {
        let inner = automaton.add_state();
        automaton.delta.insert(source, input, inner);
        automaton.delta.insert(inner, output, target);
        levels.resize(inner.index(), Level::ZERO);
        levels.push(Level::new(1));
    };

    add(&mut automaton, start, row, end);

    for (is_ahead, len) in [true, false].into_iter().zip(lens) {
        let states = (0..len).map(|_| automaton.add_state()).collect::<Vec<_>>();

        for (index, &state) in states.iter().enumerate() {
            add(&mut automaton, state, [A, A], states[(index + 1) % len]);
        }

        if is_ahead {
            add(&mut automaton, start, [A, A], states[0]);
        } else {
            add(&mut automaton, states[0], [A, A], end);
        }
    }

    automaton.initial.insert(start);
    automaton.finals.insert(end);

    Nft::new(automaton, Levels::new(2, levels)).unwrap()
}

#[test]
fn trimmed_from_both_ends() {
    let [a, b] = LETTERS;
    // The pairs of states on two cycles form one long cycle, as the lengths have no common factor.
    let [none, small, large] = [[1, 1], [181, 191], [257, 263]];

    for (after_start, before_end) in [
        (none, none),
        (small, none),
        (none, small),
        (small, small),
        (large, small),
    ] {
        let left = with_cycles([a, b], [after_start[0], before_end[0]]);
        let right = with_cycles([b, b], [after_start[1], before_end[1]]);

        for (keeps_levels, row) in [(false, vec![a, b]), (true, vec![a, b, b])] {
            let composition = Composition {
                keeps_levels,
                normalization: CompositionNormalization::Trim,
                ..composition(1, 0)
            };

            let mode = JumpMode::RepeatSymbol;

            let composed = left
                .read_as(mode)
                .compose_on_level(&right, composition, &Limits::new())
                .unwrap();

            assert_eq!(composed.check_levels(), Ok(()));
            assert!(composed.clone().trim().is_identity());

            let found = rounds(&composed, mode);
            let source = *found.initial.first().unwrap();
            let target = *found.finals.first().unwrap();
            assert_eq!(found.moves, [(source, row, target)]);
        }
    }
}

#[test]
fn merged_states() {
    let mut num_smaller = 0;

    for seed in 0..500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let [left, right] = [(); 2].map(|()| dense_nft(&mut rng, 3));

        let sizes = NORMALIZATIONS.map(|normalization| {
            let composition = Composition {
                normalization,
                ..composition(1, 1)
            };

            let composed = left
                .read_as(JumpMode::RepeatSymbol)
                .compose_on_level(&right, composition, &Limits::new())
                .unwrap();

            composed.num_states() + composed.automaton().delta.num_transitions()
        });

        assert!(sizes[1] <= sizes[0] && sizes[2] <= sizes[0]);
        num_smaller += usize::from(sizes[1] < sizes[0]);
    }

    assert!(num_smaller > 50);
}

#[test]
fn same_transitions_on_two_levels() {
    let [a, b] = LETTERS;
    let epsilon = Symbol::EPSILON;
    let right = transducer(2, &[0], &[], 0);

    // The states 2 and 3 on the last two levels only differ in how far their jumps go.
    for symbols in [&[a][..], &[a, b]] {
        let mut moves = vec![(0, b, 1), (1, epsilon, 2), (0, a, 4), (4, epsilon, 3)];

        for &symbol in symbols {
            moves.extend([(2, symbol, 5), (3, symbol, 5)]);
        }

        let left = transducer(4, &[0, 1, 2, 3, 1, 0], &moves, 5);

        for normalization in NORMALIZATIONS {
            let composition = Composition {
                normalization,
                ..composition(1, 0)
            };

            assert_composition(&left, &right, composition, JumpMode::RepeatSymbol);
        }
    }
}

/// A transducer with `LEN` rounds that read the same symbols, where every state on level 0 is final.
fn repeated_rounds(input: Symbol, output: Symbol) -> Nft {
    const LEN: usize = 5;

    let mut automaton = Nfa::new();
    let mut levels = Vec::new();
    let mut last = automaton.add_state();
    levels.push(Level::ZERO);

    for _ in 0..LEN {
        let inner = automaton.add_state();
        let next = automaton.add_state();
        automaton.delta.insert(last, input, inner);
        automaton.delta.insert(inner, output, next);
        levels.extend([Level::new(1), Level::ZERO]);
        last = next;
    }

    automaton.initial.insert(0);
    automaton.finals = automaton
        .states()
        .filter(|state| levels[*state] == Level::ZERO)
        .collect();

    Nft::new(automaton, Levels::new(2, levels)).unwrap()
}

/// The same with rounds that are a single transition.
fn skipped_rounds() -> Nft {
    let mut nft = repeated_rounds(Symbol::EPSILON, Symbol::EPSILON);
    nft.wind_jumps();
    nft.trim();

    nft
}

#[test]
fn rounds_without_symbols() {
    let [a, epsilon] = [A, Symbol::EPSILON];
    let left = repeated_rounds(epsilon, epsilon);
    let right = repeated_rounds(epsilon, a);

    let num_pairs = |normalization| {
        let composition = Composition {
            normalization,
            ..composition(1, 0)
        };

        let composed = left
            .read_as(JumpMode::RepeatSymbol)
            .compose_on_level(&right, composition, &Limits::new())
            .unwrap();

        let states = composed.automaton().states();

        states
            .filter(|&state| composed.levels().level(state) == Level::ZERO)
            .count()
    };

    // The five rounds of the left transducer from the start read nothing.
    let [unchanged, without_generated] = [
        CompositionNormalization::None,
        CompositionNormalization::Generated,
    ]
    .map(num_pairs);

    assert!(without_generated < unchanged);
}

/// Rounds that only one of the two reads can come in many orders, of which the composition leaves out most.
#[test]
fn order_of_rounds() {
    let [a, epsilon] = [A, Symbol::EPSILON];

    let long: &[Symbol] = &[a; 5];

    for (left, right, words) in [
        (
            repeated_rounds(a, epsilon),
            repeated_rounds(epsilon, a),
            [long, long],
        ),
        (skipped_rounds(), repeated_rounds(epsilon, a), [&[], long]),
        (repeated_rounds(a, epsilon), skipped_rounds(), [long, &[]]),
    ] {
        let mode = JumpMode::RepeatSymbol;
        let composition = composition(1, 0);

        let composed = left
            .read_as(mode)
            .compose_on_level(&right, composition, &Limits::new())
            .unwrap();

        let found = rounds(&composed, mode).num_accepting_runs(&words);
        let in_all_orders =
            composed_rounds(&left, &right, composition, mode).num_accepting_runs(&words);

        assert!(found > 0);
        assert!(20 * found < in_all_orders, "{found} of {in_all_orders}");
    }
}

#[test]
fn alike() {
    let mut num_alike = 0;

    for seed in 0..300 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let [left, right] = [(); 2].map(|()| random::nft(&mut rng, 2));
        let composition = composition(1, 0);
        let left_repeating = left.read_as(JumpMode::RepeatSymbol);

        let composed = left_repeating
            .compose_on_level(&right, composition, &Limits::new())
            .unwrap();

        if let Some(alike) = left_repeating
            .compose_alike(&right, composition, &Limits::new())
            .unwrap()
        {
            assert!(alike.is_identical(&composed));
            assert!(
                !left
                    .automaton()
                    .delta
                    .used_keys()
                    .contains(&Symbol::DONT_CARE)
            );
            num_alike += 1;
        }
    }

    assert!(num_alike > 10);
}

#[test]
fn alike_over_intervals() {
    let letters = interval(1, 5);
    let map = interval_map(letters, letters);
    let is_alike = |left: &IntervalNft, right: &IntervalNft, mode| {
        let composed = left
            .read_as(mode)
            .compose_alike(right, composition(1, 0), &Limits::new());

        composed.unwrap().is_some()
    };

    assert!(is_alike(&map, &map, JumpMode::RepeatSymbol));
    assert!(is_alike(&map, &map, JumpMode::AppendDontCares));

    for other in [
        loops(2, &[letters]),
        interval_map(letters, Symbol::DONT_CARE.into()),
    ] {
        for [left, right] in [[&map, &other], [&other, &map]] {
            assert!(!is_alike(left, right, JumpMode::RepeatSymbol));
            assert!(!is_alike(left, right, JumpMode::AppendDontCares));
        }
    }

    // With an interval of few symbols, the end of the other one at `DONT_CARE` matters.
    let last = Symbol::DONT_CARE.value();
    let short = interval_map(interval(1, 1), interval(last - 1, last));
    let wide = interval_map(letters, interval(10, last));
    let single = interval_map(interval(1, 1), interval(1, 1));

    for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
        assert!(!is_alike(&single, &short, mode));
        assert!(!is_alike(&short, &single, mode));
        assert!(is_alike(&single, &wide, mode));
    }

    let with_epsilon = interval_map(letters, Interval::EPSILON);
    assert!(is_alike(&map, &with_epsilon, JumpMode::RepeatSymbol));
    assert!(!is_alike(&map, &with_epsilon, JumpMode::AppendDontCares));
}

#[test]
fn copies_of_copies() {
    // No interval tells the letters apart, but both tapes still have to agree on them.
    let copy = loops(2, &[interval(0, 1)]);

    for (levels, keeps_levels) in [
        ([1, 0], false),
        ([1, 0], true),
        ([0, 1], false),
        ([0, 0], false),
    ] {
        let composition = Composition {
            keeps_levels,
            ..composition(levels[0], levels[1])
        };

        let composed = copy
            .compose_identities(&copy, composition, &Limits::new())
            .unwrap();

        let copy = copy.to_nft();
        let composed = composed.unwrap().to_nft();
        assert_composed(&composed, &copy, &copy, composition, JumpMode::RepeatSymbol);
    }
}

/// Compositions of transducers with many levels are like those with fewer ones.
#[test]
fn compositions_with_many_levels() {
    let mut num_composed = 0;
    let mut num_nonempty = 0;

    for seed in 0..30 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let nums_levels: [usize; 2] = array::from_fn(|_| rng.random_range(2..4));
        let short = nums_levels.map(|num_levels| short_nft(rng, num_levels));
        let common = nums_levels.map(|num_levels| rng.random_range(0..num_levels));

        let widths = [0, 1].map(|side| {
            let mut widths = vec![1; nums_levels[side]];
            let wide = rng.random_range(0..widths.len());

            if wide != common[side] {
                widths[wide] = 90;
            }

            widths
        });

        let long = [0, 1].map(|side| with_widths(short[side].clone(), &widths[side]));

        let long_common = [0, 1].map(|side| {
            let before = &widths[side][..common[side]];
            Level::from_index(before.iter().sum())
        });

        let common_levels = common.map(Level::from_index);

        for (mode, keeps_levels) in MODES
            .into_iter()
            .flat_map(|mode| [false, true].map(|keeps_levels| (mode, keeps_levels)))
        {
            let compose = |nfts: &[Nft; 2], [left_level, right_level]: [Level; 2]| {
                let left_levels = [left_level];
                let right_levels = [right_level];

                let composition = Composition {
                    keeps_levels,
                    ..Composition::new(&left_levels, &right_levels)
                };

                let [left, right] = nfts;
                let left = left.read_as(mode);
                let composed = left.compose_on_level(right, composition, &Limits::new());

                let [left, right] = nfts.each_ref().map(IntervalNft::from);
                let left = left.read_as(mode);
                let by_intervals = left.compose_on_level(&right, composition, &Limits::new());

                match (&composed, by_intervals) {
                    (Ok(composed), Ok(by_intervals)) => {
                        let expected = written_out(&by_intervals.to_nft(), mode);
                        assert_alike(composed, mode, &expected);
                    }
                    (
                        Err(CompositionError::Jump { source, target, .. }),
                        Err(CompositionError::Jump {
                            source: other_source,
                            target: other_target,
                            ..
                        }),
                    ) => assert_eq!([*source, *target], [other_source, other_target]),
                    (composed, by_intervals) => panic!("{composed:?} {by_intervals:?}"),
                }

                composed
            };

            let composed = match compose(&long, long_common) {
                Ok(composed) => composed,
                Err(CompositionError::Jump {
                    side,
                    source,
                    source_level,
                    target,
                    target_level,
                    ..
                }) => {
                    assert_eq!(mode, JumpMode::NoJump);
                    let levels = &long[usize::from(side == Side::Right)].levels();
                    assert_eq!(levels.level(source), source_level);
                    assert_eq!(levels.level(target), target_level);

                    continue;
                }
                Err(error) => panic!("{error}"),
            };

            assert!(mode != JumpMode::NoJump || !composed.has_jumps());

            let [left, right] = [0, 1].map(|side| widths[side].split_at(common[side]));
            let kept = if keeps_levels { &[1][..] } else { &[] };
            let result_widths = [left.0, right.0, kept, &left.1[1..], &right.1[1..]].concat();
            let expected = compose(&short, common_levels).unwrap();
            let expected = with_widths(expected, &result_widths);
            assert_alike(&composed, mode, &written_out(&expected, mode));

            num_composed += 1;
            num_nonempty += usize::from(!composed.automaton().is_lang_empty());
        }
    }

    assert!(num_composed > 100, "{num_composed}");
    assert!(num_nonempty > 10, "{num_nonempty}");
}

#[test]
fn refused_jumps_and_levels() {
    let [a, epsilon] = [A, Symbol::EPSILON];
    let two = transducer(2, &[0, 1, 0], &[(0, a, 1), (1, a, 2)], 2);
    let jump = transducer(2, &[0, 0], &[(0, epsilon, 0), (0, a, 1)], 1);

    let error = two
        .read_as(JumpMode::NoJump)
        .compose_alike(&jump, composition(1, 0), &Limits::NONE)
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "the rhs transition 0 -0-> 1 from level 0 to level 0 is a jump, which this composition does not read: a \
         transition goes to the next level, or is an EPSILON transition from level 0 to level 0."
    );

    for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
        let composed = two
            .read_as(mode)
            .compose_on_level(&jump, composition(1, 0), &Limits::new());

        assert!(composed.is_ok());
    }

    // Two states break the rules, as only changes from outside can do.
    let mut late = two.clone();
    late.automaton_mut().initial.insert(1);
    let mut backwards = transducer(3, &[0, 2, 1], &[(0, a, 1)], 0);
    let [source, target] = [1, 2].map(State::from);
    backwards.automaton_mut().delta.insert(source, a, target);

    let late_error = CompositionError::Level(LevelError::Initial {
        state: State::from(1),
        level: Level::new(1),
    });
    let backwards_error = CompositionError::Backwards {
        source,
        source_level: Level::new(2),
        symbol: a,
        target,
        target_level: Level::new(1),
    };

    for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
        for (broken, error) in [(&late, late_error), (&backwards, backwards_error)] {
            let limits = Limits::new();
            let left = broken.read_as(mode);
            let composed = left.compose_on_level(&two, composition(1, 0), &limits);
            assert_eq!(composed.err(), Some(error));

            let left = two.read_as(mode);
            let composed = left.compose_on_level(broken, composition(1, 0), &limits);
            assert_eq!(composed.err(), Some(error));
        }
    }

    let jump = IntervalNft::from(&jump);

    let error = jump
        .read_as(JumpMode::NoJump)
        .compose_on_level(&jump, composition(1, 0), &Limits::new())
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "the lhs transition 0 -[0,0]-> 1 from level 0 to level 0 is a jump, which this composition does not read: a \
         transition goes to the next level, or is an EPSILON transition from level 0 to level 0."
    );

    let error = |left_levels: &[u32], right_levels: &[u32]| {
        let [left_levels, right_levels] = [left_levels, right_levels]
            .map(|levels| levels.iter().copied().map(Level::new).collect::<Vec<_>>());

        two.check_composition(&two, Composition::new(&left_levels, &right_levels))
    };

    assert_eq!(error(&[1], &[0]), Ok(()));
    assert_eq!(
        error(&[1], &[0, 1]),
        Err(CompositionError::NumSynchronized { left: 1, right: 2 })
    );
    assert_matches!(
        error(&[], &[]),
        Err(CompositionError::NumSynchronized { .. })
    );
    assert_matches!(error(&[0, 1], &[1, 1]), Err(CompositionError::Order { .. }));
    assert_matches!(
        error(&[0, 1], &[0, 1]),
        Err(CompositionError::NoLevels { .. })
    );
}

/// The left transducer can read a round alone. The states of this round exceed the small limits before the
/// composition comes to the round that both read together.
#[test]
fn trimmed_compositions() {
    let start = State::from(0);
    let [a, b] = LETTERS;
    let mut left = Nft::empty_word(2).unwrap();
    let mut right = left.clone();

    left.insert_transition(start, [Symbol::EPSILON, a], start)
        .unwrap();

    for nft in [&mut left, &mut right] {
        nft.insert_transition(start, [a, b], start).unwrap();
    }

    let composition = Composition {
        normalization: CompositionNormalization::Trim,
        ..composition(0, 0)
    };

    let left = left.read_as(JumpMode::RepeatSymbol);
    let compose = |limits: &Limits| left.compose_on_level(&right, composition, limits);
    let expected = compose(&Limits::new()).unwrap();

    for max_states in 0..expected.num_states() {
        let error = LimitExceeded::States { max_states };
        let composed = compose(&Limits::new().max_states(max_states));
        assert_eq!(composed.err(), Some(error.into()));
    }

    let composed = compose(&Limits::new().max_states(100)).unwrap();
    assert!(composed.is_identical(&expected));
}

#[test]
fn most_levels() {
    // Reads a up to the common level, and then b.
    let common = Level::from_index(Level::MAX_LEVELS / 2);
    let levels = [0, common.into(), 0];
    let nft = transducer(Level::MAX_LEVELS, &levels, &[(0, A, 1), (1, B, 2)], 2);

    let mut identity = Nft::empty_word(2).unwrap();
    identity.insert_identity(0, LETTERS).unwrap();

    // The other tape has the symbol of the common one.
    let left_levels = [common];
    let composition = Composition::new(&left_levels, &[Level::ZERO]);
    let limits = Limits::new();

    let repeating = nft.read_as(JumpMode::RepeatSymbol);

    for composed in [
        repeating.compose_on_level(&identity, composition, &limits),
        repeating.compose_padded(&identity, composition, &limits),
    ] {
        let composed = composed.unwrap();
        assert_eq!(composed.levels().num_levels(), Level::MAX_LEVELS);
        assert!(composed.num_states() < 10);
        assert_eq!(composed.is_equivalent_to(&nft), Ok(true));
    }
}

#[test]
fn errors() {
    let word = |num_levels: usize| {
        let nfa = Nfa::from_word(vec![Symbol::new(0); num_levels]);
        Nft::from_interleaved(nfa, num_levels).unwrap()
    };

    let [one, two] = [1, 2].map(word);

    let message = |left: &Nft, right: &Nft, composition: Composition<'_>| {
        let error = left.compose_with(right, composition).unwrap_err();
        assert!(error.source().is_none());

        error.to_string()
    };

    assert_eq!(
        message(&two, &one, composition(2, 0)),
        "synchronization level 2 is out of range for the lhs NFT with 2 levels."
    );
    assert_eq!(
        message(&two, &one, composition(1, 1)),
        "synchronization level 1 is out of range for the rhs NFT with 1 levels."
    );
    assert_eq!(
        message(&one, &one, composition(0, 0)),
        "composing 1 and 1 levels on 1 synchronization level(s) projected out leaves no levels."
    );

    // Only a transducer that breaks the rules of the levels has such a transition.
    let backwards = CompositionError::Backwards {
        source: State::from(1),
        source_level: Level::new(2),
        symbol: Symbol::new(5),
        target: State::from(2),
        target_level: Level::new(1),
    };
    assert_eq!(
        backwards.to_string(),
        "the transition 1 -5-> 2 goes from level 2 back to level 1."
    );
}

/// The last step has 10^10 pairs of targets, and only the limit stops it.
#[test]
fn many_targets_after_many_states() {
    const COUNT: usize = 100_000;
    const NUM_FIRST: usize = 5000;
    const MAX_STATES: usize = NUM_FIRST + 10;

    let [first, second, output] = b"abc".map(Symbol::from);
    let start = State::from(0);

    // Two rounds go to `NUM_FIRST` and to `COUNT` states.
    let mut left = Nfa::with_states(1);
    let mut left_levels = vec![Level::ZERO];
    let mut source = start;

    for (symbol, count) in [(first, NUM_FIRST), (second, COUNT)] {
        let inner = left.add_state();
        left.delta.insert(source, symbol, inner);
        left_levels.push(Level::new(1));

        for _ in 0..count {
            source = left.add_state();
            left.delta.insert(inner, symbol, source);
            left_levels.push(Level::ZERO);
        }
    }

    let mut right = Nfa::with_states(1);
    let mut right_levels = vec![Level::ZERO];

    for (symbol, count) in [(first, 1), (second, COUNT)] {
        for _ in 0..count {
            let inner = right.add_state();
            right.delta.insert(start, symbol, inner);
            right.delta.insert(inner, output, start);
            right_levels.push(Level::new(1));
        }
    }

    let [left, right] = [(left, left_levels), (right, right_levels)].map(|(mut nfa, levels)| {
        nfa.initial.insert(start);
        nfa.finals.insert(start);

        Nft::new(nfa, Levels::new(2, levels)).unwrap()
    });

    let composed = left.compose_within(&right, &Limits::new().max_states(MAX_STATES));

    assert_eq!(
        composed.err(),
        Some(CompositionError::TooLarge(LimitExceeded::States {
            max_states: MAX_STATES
        }))
    );
}
