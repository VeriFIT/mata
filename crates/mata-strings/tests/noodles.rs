//! Noodles of segment automata, over symbols and over intervals.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mata_core::nfa::Epsilon;
use mata_core::{IntervalNfa, Nfa, SparseSet, State, Symbol};
use mata_strings::noodles::{
    self, Ends, NoodleOptions, NoodleOrder, NoodleSegment, Noodles, OwnedCountedSegment,
    SegmentStore, Segmentation, SharedSegments, merge_noodles,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::equation::{LETTERS, all_letters};
use crate::segment::{
    DELIMITERS, INTERVAL_DELIMITERS, SEEDS, automata, check_segments, interval_automata,
    is_equivalent, part, some_of, symbols,
};
use crate::{naive, nth_state, random};

/// Automata that are no segment automata can have very many noodles.
const MAX_NOODLES: usize = 100;

fn with_one_delimiter() -> impl Iterator<Item = Nfa> {
    (0..SEEDS).map(|seed| {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        random::segment_automaton(&mut rng, &[Symbol::EPSILON], false)
    })
}

/// Adds many segments behind the final states, which stay final. The last segment reads one symbol, and the others only
/// the empty word.
fn with_long_chain(mut nfa: Nfa) -> Nfa {
    let mut ends = nfa.finals.to_vec();

    for symbol in [Symbol::EPSILON; 20].into_iter().chain([Symbol::new(0)]) {
        let next = nth_state(nfa.num_states());

        for end in ends {
            nfa.delta.insert(end, symbol, next);
        }

        ends = vec![next];
    }

    nfa.finals.extend(ends);

    nfa
}

fn options(order: NoodleOrder, keeps_empty: bool) -> NoodleOptions {
    NoodleOptions { order, keeps_empty }
}

/// A segment of a noodle as the slow version finds it.
#[derive(Clone, Debug)]
struct Expected {
    index: usize,
    ends: Ends,
    language: Nfa,
    counts: Vec<u32>,
}

type ExpectedNoodle = Vec<Expected>;

/// Follows every route through the segments, transition by transition.
struct Routes {
    segmentation: Segmentation,
    segments: Vec<Nfa>,
    keeps_empty: bool,
    leaves_out: bool,
    noodle: ExpectedNoodle,
    noodles: Vec<ExpectedNoodle>,
}

impl Routes {
    fn new(nfa: &Nfa, delimiters: &[Symbol], keeps_empty: bool, leaves_out: bool) -> Routes {
        let segmentation = Segmentation::new(nfa, delimiters);
        let segments = (0..segmentation.num_segments())
            .map(|index| segmentation.segment(nfa, index).unwrap())
            .collect();

        Routes {
            segmentation,
            segments,
            keeps_empty,
            leaves_out,
            noodle: Vec::new(),
            noodles: Vec::new(),
        }
    }

    /// All noodles, the segments chosen from the first one to the last.
    fn find(mut self) -> Vec<ExpectedNoodle> {
        self.visit(0, None);

        let mut seen = BTreeSet::new();
        self.noodles.retain(|noodle| {
            let ends = noodle
                .iter()
                .map(|segment| (segment.index, segment.ends.initial, segment.ends.last));

            seen.insert(ends.collect::<Vec<_>>())
        });

        self.noodles
    }

    fn visit(&mut self, index: usize, initial: Option<State>) {
        let is_last = index + 1 == self.segments.len();

        let lasts = if is_last {
            vec![None]
        } else {
            some_of(&self.segments[index].finals)
        };

        for last in lasts {
            let ends = Ends { initial, last };
            let language = part(&self.segments[index], ends);

            if language.num_states() == 0 && !self.keeps_empty {
                continue;
            }

            let is_whole = self.segments.len() == 1;
            let is_kept = !self.leaves_out || is_whole || !language.accepts_only_empty_word();

            if is_kept {
                let counts = initial.and_then(|state| self.segmentation.counts(state));
                let counts = counts.map_or(vec![0; DELIMITERS.len()], <[u32]>::to_vec);

                self.noodle.push(Expected {
                    index,
                    ends,
                    language,
                    counts,
                });
            }

            if let Some(last) = last {
                for cut in self.segmentation.cuts_from(last).to_vec() {
                    self.visit(index + 1, Some(cut.target));
                }
            } else {
                self.noodles.push(self.noodle.clone());
            }

            if is_kept {
                self.noodle.pop();
            }
        }
    }
}

fn are_same<'a>(
    noodle: impl ExactSizeIterator<Item = &'a NoodleSegment>,
    expected: &ExpectedNoodle,
) -> bool {
    noodle.len() == expected.len()
        && noodle
            .zip(expected)
            .all(|(segment, expected)| is_equivalent(&segment.to_automaton(), &expected.language))
}

#[test]
fn counted_noodles() {
    for (nfa, keeps_empty) in automata(true)
        .chain(automata(false))
        .chain(automata(true).take(50).map(with_long_chain))
        .flat_map(|nfa| [(nfa.clone(), false), (nfa, true)])
    {
        let expected = Routes::new(&nfa, &DELIMITERS, keeps_empty, true).find();
        let noodles = noodles::counted_noodles(
            &nfa,
            &DELIMITERS,
            options(NoodleOrder::Forward, keeps_empty),
        );
        let noodles = noodles.collect::<Vec<_>>();
        assert_eq!(noodles.len(), expected.len());

        for (noodle, expected) in noodles.iter().zip(&expected) {
            assert!(are_same(
                noodle.iter().map(|counted| &counted.segment),
                expected
            ));

            let counts = noodle.iter().map(|counted| &counted.counts);
            assert!(counts.eq(expected.iter().map(|segment| &segment.counts)));
        }

        let num_segments = Segmentation::new(&nfa, DELIMITERS).num_segments();

        // The orders can disagree about noodles that are the same without the segments that are left out.
        if expected.iter().all(|noodle| noodle.len() == num_segments) {
            let options = options(NoodleOrder::Reverse, keeps_empty);
            let noodles = noodles::counted_noodles(&nfa, &DELIMITERS, options);
            let noodles = noodles.collect::<Vec<_>>();
            assert_eq!(noodles.len(), expected.len());

            for (noodle, expected) in noodles.iter().zip(expected.iter().rev()) {
                let segments = noodle.iter().map(|counted| &counted.segment);
                assert!(are_same(segments, expected));
            }
        }
    }
}

#[test]
fn noodles_with_all_segments() {
    for (nfa, keeps_empty) in with_one_delimiter()
        .chain(with_one_delimiter().take(50).map(with_long_chain))
        .flat_map(|nfa| [(nfa.clone(), false), (nfa, true)])
    {
        let mut expected = Routes::new(&nfa, &[Symbol::EPSILON], keeps_empty, false).find();

        for order in [NoodleOrder::Forward, NoodleOrder::Reverse] {
            let noodles = noodles::noodles(&nfa, Symbol::EPSILON, options(order, keeps_empty));
            let noodles = noodles.collect::<Vec<_>>();
            assert_eq!(noodles.len(), expected.len());

            let mut pairs = noodles.iter().zip(&expected);
            assert!(pairs.all(|(noodle, expected)| are_same(noodle.iter(), expected)));

            expected.reverse();
        }
    }
}

/// The address of the automaton and the state of every segment, which tell segments of one iterator apart.
fn identity(noodle: &[NoodleSegment]) -> Vec<(*const Nfa, State)> {
    noodle
        .iter()
        .map(|segment| (Arc::as_ptr(segment.automaton()), segment.initial()))
        .collect()
}

#[test]
fn orders_by_size() {
    for nfa in with_one_delimiter() {
        let num_noodles = noodles::noodles(&nfa, Symbol::EPSILON, NoodleOptions::default()).count();

        for order in [NoodleOrder::SmallestFirst, NoodleOrder::LargestFirst] {
            let noodles = noodles::noodles(&nfa, Symbol::EPSILON, options(order, false));
            let noodles = noodles.collect::<Vec<_>>();
            assert_eq!(noodles.len(), num_noodles);

            // The sizes of the segments that come after the same first segments.
            let mut sizes = BTreeMap::<_, Vec<_>>::new();

            for noodle in &noodles {
                for (index, segment) in noodle.iter().enumerate() {
                    let sizes = sizes.entry(identity(&noodle[..index])).or_default();
                    sizes.push(segment.to_automaton().num_states());
                }
            }

            assert!(sizes.values().all(|sizes| match order {
                NoodleOrder::SmallestFirst => sizes.is_sorted(),
                _ => sizes.is_sorted_by(|a, b| a >= b),
            }));
        }
    }
}

#[test]
fn many_segments() {
    const NUM_CUTS: usize = 20_000;

    let mut nfa = Nfa::with_states(NUM_CUTS + 1);
    nfa.initial.insert(0);
    nfa.finals.insert(nth_state(NUM_CUTS));

    for index in 0..NUM_CUTS {
        let [source, target] = [index, index + 1].map(nth_state);
        nfa.delta.insert(source, Symbol::EPSILON, target);
    }

    let noodles = noodles::noodles(&nfa, Symbol::EPSILON, NoodleOptions::default());
    let lengths = noodles.map(|noodle| noodle.len()).collect::<Vec<_>>();
    assert_eq!(lengths, [NUM_CUTS + 1]);
}

/// Two states of each segment lead to both of the next one, but only one way of its own leads to the end.
#[test]
fn many_ways_without_an_end() {
    const NUM_SEGMENTS: usize = 50;

    let state = |segment: usize, index| nth_state(3 * segment + index);
    let mut nfa = Nfa::with_states(3 * NUM_SEGMENTS);
    nfa.initial.extend((0..3).map(|index| state(0, index)));
    nfa.finals.insert(state(NUM_SEGMENTS - 1, 0));

    for next in 1..NUM_SEGMENTS {
        for (source, target) in [(0, 0), (1, 1), (1, 2), (2, 1), (2, 2)] {
            let [source, target] = [state(next - 1, source), state(next, target)];
            nfa.delta.insert(source, Symbol::EPSILON, target);
        }
    }

    for order in [NoodleOrder::Forward, NoodleOrder::SmallestFirst] {
        let options = options(order, false);
        assert_eq!(noodles::noodles(&nfa, Symbol::EPSILON, options).count(), 1);
    }
}

#[test]
fn size_of_empty_segments() {
    let [start, end, dead] = [0, 1, 2].map(State::from);
    let mut nfa = Nfa::new();
    nfa.initial.insert(start);
    nfa.finals.insert(end);

    for target in [end, dead] {
        nfa.delta.insert(start, Symbol::EPSILON, target);
    }

    // The two segments have the same size, so they stay in the forward order.
    for order in [NoodleOrder::SmallestFirst, NoodleOrder::LargestFirst] {
        let noodles = noodles::noodles(&nfa, Symbol::EPSILON, options(order, true));
        let noodles = noodles.collect::<Vec<_>>();
        let last_segments = noodles.iter().map(|noodle| &noodle[1]);

        let accept = last_segments
            .clone()
            .map(NoodleSegment::accepts_only_empty_word);

        assert!(accept.eq([true, false]));

        let are_empty = last_segments.map(|segment| segment.to_automaton().is_lang_empty());
        assert!(are_empty.eq([false, true]));
    }
}

/// Sorts noodles by what they accept. Without segments that are left out, no two of them are the same.
fn sorted_words(noodles: impl Iterator<Item = Vec<Nfa>>) -> Vec<Vec<String>> {
    let mut noodles = noodles
        .map(|noodle| {
            let segments = noodle.iter().map(|segment| {
                let words = segment.words_up_to(3).collect::<Vec<_>>();
                format!("{words:?}")
            });

            segments.collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    noodles.sort();

    noodles
}

#[test]
fn noodles_in_every_order() {
    let orders = [
        NoodleOrder::Reverse,
        NoodleOrder::SmallestFirst,
        NoodleOrder::LargestFirst,
        NoodleOrder::Random { seed: 1 },
        NoodleOrder::Random { seed: 2 },
    ];

    for nfa in automata(true) {
        let words = |order| {
            let noodles = noodles::counted_noodles(&nfa, &DELIMITERS, options(order, false));

            sorted_words(noodles.map(|noodle| {
                let segments = noodle.iter().map(|counted| counted.segment.to_automaton());
                segments.collect()
            }))
        };

        let expected = words(NoodleOrder::Forward);
        assert!(orders.iter().all(|&order| words(order) == expected));

        let intervals = IntervalNfa::from(&nfa);
        let options = options(NoodleOrder::Random { seed: 1 }, false);
        let noodles = noodles::counted_noodles(&intervals, &DELIMITERS, options);

        let words = sorted_words(noodles.map(|noodle| {
            let segments = noodle.iter().map(|counted| counted.segment.to_automaton());
            segments.map(|segment| segment.to_nfa()).collect()
        }));

        assert_eq!(words, expected);
    }

    for nfa in with_one_delimiter() {
        let words = |order| {
            let noodles = noodles::noodles(&nfa, Symbol::EPSILON, options(order, false));
            sorted_words(
                noodles.map(|noodle| noodle.iter().map(NoodleSegment::to_automaton).collect()),
            )
        };

        let expected = words(NoodleOrder::Forward);
        assert!(orders.iter().all(|&order| words(order) == expected));
    }
}

#[test]
fn segments_share_automata() {
    let mut num_shared = 0;

    for (nfa, keeps_empty) in automata(true).flat_map(|nfa| [(nfa.clone(), false), (nfa, true)]) {
        let expected = Routes::new(&nfa, &DELIMITERS, keeps_empty, true).find();
        let noodles = noodles::counted_noodles(
            &nfa,
            &DELIMITERS,
            options(NoodleOrder::Forward, keeps_empty),
        );
        let mut automata = BTreeMap::new();

        for (noodle, expected) in noodles.collect::<Vec<_>>().iter().zip(&expected) {
            for (counted, expected) in noodle.iter().zip(expected) {
                // Only segments with words end somewhere.
                if expected.language.num_states() == 0 {
                    continue;
                }

                let address = Arc::as_ptr(counted.segment.automaton());
                let end = (expected.index, expected.ends.last);

                if let Some(known) = automata.insert(end, address) {
                    assert_eq!(known, address);
                    num_shared += 1;
                }
            }
        }
    }

    assert!(num_shared > 100);
}

/// Counts the automata that a search builds.
struct Counter<'a> {
    count: &'a mut usize,
}

impl SegmentStore<Nfa> for Counter<'_> {
    type Stored = Arc<Nfa>;

    fn store(&mut self, automaton: Nfa) -> Arc<Nfa> {
        *self.count += 1;
        SharedSegments.store(automaton)
    }
}

#[test]
fn lazy_segments() {
    const NUM_SEGMENTS: usize = 6;
    const WIDTH: usize = 5;

    // Every state of a segment has a transition to every state of the next one.
    let mut nfa = Nfa::with_states(NUM_SEGMENTS * WIDTH);
    let state = |segment: usize, index| nth_state(segment * WIDTH + index);

    for index in 0..WIDTH {
        nfa.initial.insert(state(0, index));
        nfa.finals.insert(state(NUM_SEGMENTS - 1, index));

        for segment in 0..NUM_SEGMENTS {
            let source = state(segment, index);
            nfa.delta.insert(source, 0_u32, source);

            for next in (0..WIDTH).filter(|_| segment + 1 < NUM_SEGMENTS) {
                let target = state(segment + 1, next);
                nfa.delta.insert(source, Symbol::EPSILON, target);
            }
        }
    }

    for order in [NoodleOrder::Forward, NoodleOrder::Random { seed: 0 }] {
        let options = options(order, false);
        let mut num_built = 0;
        let store = Counter {
            count: &mut num_built,
        };
        assert!(
            Noodles::with_store(&nfa, Symbol::EPSILON, options, store)
                .next()
                .is_some()
        );
        assert_eq!(num_built, NUM_SEGMENTS);

        let mut num_built = 0;
        let store = Counter {
            count: &mut num_built,
        };
        assert!(
            Noodles::counted_with_store(&nfa, DELIMITERS, options, store)
                .next()
                .is_some()
        );
        assert_eq!(num_built, NUM_SEGMENTS);
    }
}

#[test]
fn automaton_without_delimiters() {
    let mut nfa = Nfa::with_states(4);
    let [p, q, dead_end, unreachable] = [0, 1, 2, 3].map(State::from);
    let [a, useless] = [0, 1].map(Symbol::new);
    nfa.initial.extend([p, q]);
    nfa.finals.extend([q, unreachable]);
    nfa.delta.insert(p, a, q);
    nfa.delta.insert(p, useless, dead_end);
    nfa.delta.insert(unreachable, useless, unreachable);

    let noodles = noodles::noodles(&nfa, Symbol::EPSILON, NoodleOptions::default());
    assert_eq!(noodles.num_segments(), 1);

    let noodles = noodles.collect::<Vec<_>>();
    let [noodle] = noodles.as_slice() else {
        panic!("there is one noodle");
    };

    assert_eq!(noodle.len(), 1);
    let segment = noodle[0].to_automaton();
    assert_eq!(segment.delta.used_keys(), [a]);
    assert!(is_equivalent(&segment, &nfa));

    // A run from every state of the shared automaton reaches a final one.
    let automaton = noodle[0].automaton();
    assert_eq!(automaton.terminating_states().len(), automaton.num_states());

    // The empty word is not left out here.
    let mut empty_word = Nfa::with_states(1);
    empty_word.initial.insert(p);
    empty_word.finals.insert(p);
    let mut noodles = noodles::counted_noodles(&empty_word, &DELIMITERS, NoodleOptions::default());
    let noodle = noodles.next().unwrap();
    assert!(noodle[0].segment.accepts_only_empty_word());
    assert_eq!(noodle[0].counts, [0, 0]);
    assert!(noodles.next().is_none());

    for keeps_empty in [false, true] {
        let noodles = noodles::counted_noodles(
            &Nfa::new(),
            &DELIMITERS,
            options(NoodleOrder::Forward, keeps_empty),
        );

        let noodles = noodles.collect::<Vec<_>>();
        assert_eq!(noodles.len(), usize::from(keeps_empty));
        assert!(
            noodles
                .iter()
                .all(|noodle| noodle[0].segment.to_automaton().is_lang_empty())
        );
    }
}

#[test]
fn other_automata() {
    let mut num_noodles = 0;

    for seed in 0..SEEDS {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let delimiter = Symbol::new(2);

        for keeps_empty in [false, true] {
            for order in [NoodleOrder::Forward, NoodleOrder::SmallestFirst] {
                let options = options(order, keeps_empty);
                let noodles = noodles::noodles(&nfa, delimiter, options);
                let num_segments = noodles.num_segments();
                let noodles = noodles.take(MAX_NOODLES).collect::<Vec<_>>();
                assert!(noodles.iter().all(|noodle| noodle.len() == num_segments));
                num_noodles += noodles.len();

                let noodles = noodles::counted_noodles(&nfa, [delimiter], options);
                let mut noodles = noodles.take(MAX_NOODLES);
                assert!(noodles.all(|noodle| noodle.len() <= num_segments));
            }
        }
    }

    assert!(num_noodles > 100);
}

/// The orders that say which noodle comes next.
const ORDERS: [NoodleOrder; 4] = [
    NoodleOrder::Forward,
    NoodleOrder::Reverse,
    NoodleOrder::SmallestFirst,
    NoodleOrder::LargestFirst,
];

fn check_interval_noodles(delimiters: &[u32]) {
    for nfa in interval_automata(delimiters) {
        let expanded = nfa.to_nfa();

        for (order, keeps_empty) in ORDERS
            .iter()
            .flat_map(|&order| [(order, false), (order, true)])
        {
            let options = NoodleOptions { order, keeps_empty };
            let found = noodles::counted_noodles(&nfa, symbols(delimiters), options);
            let expected = noodles::counted_noodles(&expanded, symbols(delimiters), options);

            let found = found.take(MAX_NOODLES).collect::<Vec<_>>();
            let expected = expected.take(MAX_NOODLES).collect::<Vec<_>>();
            let lengths = found.iter().map(Vec::len);
            assert!(lengths.eq(expected.iter().map(Vec::len)));

            let found = found.iter().flatten();
            let expected = expected.iter().flatten();
            let counts = found.clone().map(|counted| &counted.counts);
            assert!(counts.eq(expected.clone().map(|counted| &counted.counts)));

            check_segments(
                found.map(|counted| &counted.segment),
                expected.map(|counted| &counted.segment),
            );

            if let &[delimiter] = delimiters {
                let delimiter = Symbol::new(delimiter);
                let found = noodles::noodles(&nfa, delimiter, options);
                let expected = noodles::noodles(&expanded, delimiter, options);
                assert_eq!(found.num_segments(), expected.num_segments());

                let found = found.take(MAX_NOODLES).collect::<Vec<_>>();
                let expected = expected.take(MAX_NOODLES).collect::<Vec<_>>();
                assert_eq!(found.len(), expected.len());
                check_segments(found.iter().flatten(), expected.iter().flatten());
            }
        }
    }
}

#[test]
fn noodles_over_intervals() {
    for delimiters in INTERVAL_DELIMITERS {
        check_interval_noodles(delimiters);
    }
}

/// Noodles whose segments share an automaton in which every state stands for some words.
fn random_noodles(rng: &mut Xoshiro256PlusPlus) -> Vec<Vec<OwnedCountedSegment>> {
    const NUM_STATES: usize = 5;
    let mut automaton = Nfa::with_states(NUM_STATES);
    let pick = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..NUM_STATES));
    automaton.finals.extend([pick(rng), pick(rng)]);

    for _ in 0..8 {
        let symbol = [LETTERS[0], LETTERS[1], Symbol::EPSILON][rng.random_range(0..3)];
        let source = pick(rng);
        automaton.delta.insert(source, symbol, pick(rng));
    }

    let automaton = Arc::new(automaton);

    (0..rng.random_range(0..12))
        .map(|_| {
            let segments = (0..rng.random_range(1..4)).map(|position| {
                let segment = NoodleSegment::new(Arc::clone(&automaton), pick(rng)).unwrap();
                let counts = vec![position, u32::from(position == 1 && rng.random_bool(0.3))];

                OwnedCountedSegment { segment, counts }
            });

            segments.collect()
        })
        .collect()
}

fn counts(noodle: &[OwnedCountedSegment]) -> Vec<&[u32]> {
    noodle.iter().map(|counted| &*counted.counts).collect()
}

/// Whether the words of segment number `position` of a noodle are words of another one and the rest is equal.
fn is_covered(
    noodle: &[OwnedCountedSegment],
    other: &[OwnedCountedSegment],
    position: usize,
) -> bool {
    let is_included = |smaller: &NoodleSegment, bigger: &NoodleSegment| {
        let [smaller, bigger] = [smaller, bigger].map(|segment| {
            let mut nfa = segment.to_automaton();
            nfa.remove_epsilon(Symbol::EPSILON);

            nfa
        });

        smaller
            .words_up_to(6)
            .all(|word| naive::accepts(&bigger, &word, Epsilon::Symbol))
    };

    counts(noodle) == counts(other)
        && noodle
            .iter()
            .zip(other)
            .enumerate()
            .all(|(index, (counted, other))| {
                counted.segment == other.segment
                    || index == position && is_included(&counted.segment, &other.segment)
            })
}

#[test]
fn merged_noodles() {
    for seed in 0..SEEDS {
        let noodles = random_noodles(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let kept = merge_noodles(&noodles);

        // No remaining noodle covers another one.
        for &noodle in &kept {
            let others = kept.iter().filter(|&&other| other != noodle);

            for &other in others {
                let mut positions = 0..noodles[noodle].len();
                let covers = |position| is_covered(&noodles[noodle], &noodles[other], position);
                assert!(!positions.any(covers));
            }
        }

        // Every other one is covered in some steps.
        let mut covered = kept.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(covered.len(), kept.len());

        for _ in 0..3 {
            let is_step = |noodle: &usize| {
                let noodle = &noodles[*noodle];

                (0..noodle.len()).any(|position| {
                    let mut others = covered.iter();
                    others.any(|&other| is_covered(noodle, &noodles[other], position))
                })
            };

            let new = (0..noodles.len()).filter(is_step).collect::<Vec<_>>();
            covered.extend(new);
        }

        assert_eq!(covered.len(), noodles.len());

        // Those with the same counts come one after the other.
        let counts = |&noodle: &usize| counts(&noodles[noodle]);
        let groups = kept.chunk_by(|first, second| counts(first) == counts(second));
        let all_counts = groups.clone().map(|group| counts(&group[0]));
        assert_eq!(all_counts.collect::<BTreeSet<_>>().len(), groups.count());
    }
}

#[test]
fn duplicate_noodles() {
    let automaton = Arc::new(all_letters());
    let segment = NoodleSegment::new(automaton, 0).unwrap();
    let noodle = vec![OwnedCountedSegment {
        segment,
        counts: vec![0, 0],
    }];

    assert_eq!(merge_noodles(&[noodle.clone(), noodle]).len(), 1);
    assert_eq!(merge_noodles::<Symbol, Arc<Nfa>>(&[]), Vec::<usize>::new());
}

#[test]
fn larger_segments() {
    // The states accept 0, then 0 or 1, and then 1.
    let mut automaton = Nfa::with_states(4);
    let states = [0, 1, 2, 3].map(State::from);
    automaton.finals = SparseSet::from([states[3]]);

    for (source, symbol) in [(0, 0), (1, 0), (1, 1), (2, 1)] {
        let symbol = Symbol::new(symbol);
        automaton.delta.insert(states[source], symbol, states[3]);
    }

    let automaton = Arc::new(automaton);
    let noodle = |starts: [usize; 2]| {
        let segments = starts.map(|start| OwnedCountedSegment {
            segment: NoodleSegment::new(Arc::clone(&automaton), states[start]).unwrap(),
            counts: vec![0, 0],
        });

        segments.to_vec()
    };

    assert_eq!(merge_noodles(&[noodle([0, 2]), noodle([1, 2])]), [1]);
    assert_eq!(merge_noodles(&[noodle([1, 2]), noodle([0, 2])]), [0]);
    assert_eq!(merge_noodles(&[noodle([0, 2]), noodle([1, 1])]).len(), 2);
    assert_eq!(
        merge_noodles(&[noodle([0, 0]), noodle([2, 0]), noodle([1, 0])]),
        [2]
    );

    // The first position is merged before the second one, and only then are the first segments the same.
    let noodles = [noodle([0, 0]), noodle([1, 0]), noodle([1, 1])];
    assert_eq!(merge_noodles(&noodles), [2]);
}
