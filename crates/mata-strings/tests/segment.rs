//! Segment automata, over symbols and over intervals, and the parts of their segments.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use mata_core::{IntervalNfa, Nfa, SparseSet, State, Symbol, Transition};
use mata_strings::noodles::{Ends, NoodleSegment, Segmentation, SharedSegments, segment_parts};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::random::{self, SEGMENT_SIZE};
use crate::{OVER_SYMBOLS, interval, nth_state};

pub(crate) const SEEDS: u64 = 300;
pub(crate) const DELIMITERS: [Symbol; 2] = [Symbol::DONT_CARE, Symbol::EPSILON];

pub(crate) fn automata(is_mixed: bool) -> impl Iterator<Item = Nfa> {
    (0..SEEDS).map(move |seed| {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        random::segment_automaton(&mut rng, &DELIMITERS, is_mixed)
    })
}

pub(crate) fn is_equivalent(first: &Nfa, second: &Nfa) -> bool {
    first.is_equivalent_to_with(second, OVER_SYMBOLS)
}

pub(crate) fn some_of(states: &[State]) -> Vec<Option<State>> {
    states.iter().copied().map(Some).collect()
}

/// The part of a segment between two ends.
pub(crate) fn part(segment: &Nfa, ends: Ends) -> Nfa {
    let mut part = segment.clone();

    if let Some(initial) = ends.initial {
        part.initial = SparseSet::from([initial]);
    }

    if let Some(last) = ends.last {
        part.finals = SparseSet::from([last]);
    }

    part.trim();

    part
}

fn check_segmentation(nfa: &Nfa, is_mixed: bool) {
    let segmentation = Segmentation::new(nfa, DELIMITERS);
    let reachable = nfa.reachable_states();
    let segment_of = |state: State| state.index() / SEGMENT_SIZE;

    let mut cuts = segmentation.cuts().concat();
    cuts.sort();
    let expected = nfa
        .delta
        .transitions()
        .filter(|cut| DELIMITERS.contains(&cut.symbol) && reachable.contains(cut.source));

    assert!(expected.eq(cuts.iter().copied()));

    for (index, cuts) in segmentation.cuts().iter().enumerate() {
        assert!(cuts.iter().all(|cut| segment_of(cut.source) == index));
    }

    for state in nfa.states() {
        let mut from_state = segmentation.cuts_from(state).to_vec();
        from_state.sort();
        let expected = cuts.iter().filter(|cut| cut.source == state);
        assert!(expected.eq(&from_state));

        let is_target = reachable
            .iter()
            .any(|source| nfa.delta[source].successors().any(|target| target == state));

        let counts = segmentation.counts(state);
        assert_eq!(counts.is_some(), is_target);

        let Some(counts) = counts else {
            continue;
        };

        assert_eq!(counts.iter().sum::<u32>() as usize, segment_of(state));

        if !is_mixed {
            let before = segmentation.cuts()[..segment_of(state)].iter();
            let symbols = before.map(|cuts| cuts[0].symbol).collect::<Vec<_>>();
            let count = |&delimiter: &Symbol| symbols.iter().filter(|&&s| s == delimiter).count();
            let expected = DELIMITERS.iter().map(count);
            assert!(expected.eq(counts.iter().map(|&count| count as usize)));
        }
    }

    let past_the_end = nth_state(nfa.num_states());
    assert_eq!(segmentation.cuts_from(past_the_end), []);
    assert_eq!(segmentation.counts(past_the_end), None);

    let num_segments = segmentation.num_segments();
    assert!(segmentation.segment(nfa, num_segments).is_none());
    let larger = Nfa::with_states(nfa.num_states() + 1);
    assert!(segmentation.segment(&larger, 0).is_none());

    for index in 0..segmentation.num_segments() {
        let segment = segmentation.segment(nfa, index).unwrap();
        let from_segment = segment.reachable_states();

        let expected = nfa.delta.transitions().filter(|transition| {
            from_segment.contains(transition.source) && !DELIMITERS.contains(&transition.symbol)
        });
        assert!(expected.eq(segment.delta.transitions()));
        assert!(from_segment.iter().all(|state| segment_of(state) == index));
    }
}

#[test]
fn segments_of_segment_automata() {
    for is_mixed in [false, true] {
        automata(is_mixed).for_each(|nfa| check_segmentation(&nfa, is_mixed));
    }
}

#[test]
fn delimiters_in_any_order() {
    let [first, second] = DELIMITERS;

    for nfa in automata(true).take(50) {
        let sorted = Segmentation::new(&nfa, [first, second]);
        let unsorted = Segmentation::new(&nfa, [second, first, second]);
        assert_eq!(unsorted.cuts(), sorted.cuts());

        for state in nfa.states() {
            assert_eq!(unsorted.counts(state), sorted.counts(state));
        }
    }
}

#[test]
fn order_of_cuts() {
    let states = [0, 1, 2, 3, 4, 5].map(State::from);
    let [start, near, other_near, far, other_far, end] = states;
    let letter = Symbol::new(0);
    let mut nfa = Nfa::new();
    nfa.initial.insert(start);
    nfa.finals.insert(end);

    for (source, target) in [
        (start, near),
        (start, other_near),
        (near, far),
        (other_near, other_far),
    ] {
        nfa.delta.insert(source, letter, target);
    }

    for state in [other_far, far, other_near, near] {
        nfa.delta.insert(state, Symbol::EPSILON, end);
    }

    // The search comes to the near states before the far ones.
    let segmentation = Segmentation::new(&nfa, DELIMITERS);
    let sources = segmentation.cuts()[0].iter().map(|cut| cut.source);
    let mut sources = sources.collect::<Vec<_>>();
    sources[..2].sort();
    sources[2..].sort();
    assert_eq!(sources, [near, other_near, far, other_far]);
}

#[test]
fn delimiter_loop() {
    let state = State::from(0);
    let cut = Transition::new(state, Symbol::EPSILON, state);
    let mut nfa = Nfa::new();
    nfa.initial.insert(state);
    nfa.finals.extend([state, State::from(3)]);
    nfa.delta.extend([cut]);

    let segmentation = Segmentation::new(&nfa, DELIMITERS);
    assert_eq!(segmentation.cuts(), [[cut]]);

    // The state belongs to the first segment, which loses the transition.
    let segments = [0, 1].map(|index| segmentation.segment(&nfa, index).unwrap());
    assert_eq!(segments[0].delta.num_transitions(), 0);
    assert!(
        segments
            .iter()
            .all(|segment| segment.num_states() == nfa.num_states())
    );
}

#[test]
fn new_segments() {
    let nfa = Nfa::from_word([0_u32]);
    let [start, end, missing] = [0, 1, 2].map(State::from);
    let segment = NoodleSegment::new(&nfa, end).unwrap();
    assert!(segment.accepts_only_empty_word());
    assert_eq!(segment.initial(), end);
    assert!(NoodleSegment::new(&nfa, missing).is_none());

    // The same automaton at another address is another one.
    let copy = nfa.clone();
    let segments = [
        segment,
        NoodleSegment::new(&nfa, end).unwrap(),
        NoodleSegment::new(&nfa, start).unwrap(),
        NoodleSegment::new(&copy, end).unwrap(),
    ];
    assert_eq!(HashSet::from(segments).len(), 3);
}

#[test]
fn parts_of_segments() {
    for nfa in automata(true) {
        let segmentation = Segmentation::new(&nfa, DELIMITERS);
        let num_segments = segmentation.num_segments();
        let segments = (0..num_segments)
            .map(|index| segmentation.segment(&nfa, index).unwrap())
            .collect::<Vec<_>>();

        for keeps_empty in [false, true] {
            let segments = segments.iter().collect::<Vec<_>>();
            let parts = segment_parts(&segments, keeps_empty, &mut SharedSegments);
            let num_parts = parts.len();
            let mut parts = parts
                .into_iter()
                .map(|part| (part.ends, part.segment))
                .collect::<HashMap<_, _>>();

            assert_eq!(parts.len(), num_parts);

            for (index, segment) in segments.iter().enumerate() {
                let initials = if index == 0 {
                    vec![None]
                } else {
                    some_of(&segment.initial)
                };

                let lasts = if index > 0 && index + 1 == num_segments {
                    vec![None]
                } else {
                    some_of(&segment.finals)
                };

                for last in lasts {
                    for &initial in &initials {
                        let ends = Ends { initial, last };
                        let expected = part(segment, ends);

                        if expected.num_states() > 0 || keeps_empty {
                            let segment = parts.remove(&ends).unwrap();
                            assert!(is_equivalent(&segment.to_automaton(), &expected));
                        }
                    }
                }
            }

            assert!(parts.is_empty());
        }
    }
}

/// Between them are symbols, some lie next to each other, and one reads nothing.
pub(crate) const INTERVAL_DELIMITERS: [&[u32]; 5] =
    [&[], &[2], &[1, 4], &[2, 3], &[0, 5, u32::MAX]];

pub(crate) fn symbols(delimiters: &[u32]) -> Vec<Symbol> {
    delimiters.iter().copied().map(Symbol::new).collect()
}

/// An automaton in which every interval can have delimiters and other symbols.
fn mixed_automaton(rng: &mut Xoshiro256PlusPlus) -> IntervalNfa {
    let num_states = rng.random_range(1..8);
    let mut nfa = IntervalNfa::with_states(num_states);
    let state = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_states));

    for _ in 0..rng.random_range(0..2 * num_states) {
        let start = rng.random_range(0..6);
        let end = rng.random_range(start..6);
        let source = state(rng);
        nfa.delta.insert(source, interval(start, end), state(rng));
    }

    for _ in 0..rng.random_range(1..3) {
        nfa.initial.insert(state(rng));
        nfa.finals.insert(state(rng));
    }

    nfa
}

/// Segment automata with the given delimiters and other automata.
pub(crate) fn interval_automata(delimiters: &[u32]) -> impl Iterator<Item = IntervalNfa> {
    let delimiters = symbols(delimiters);

    (0..SEEDS).map(move |seed| {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

        if delimiters.is_empty() || rng.random_bool(0.5) {
            mixed_automaton(&mut rng)
        } else {
            let nfa = random::segment_automaton(&mut rng, &delimiters, true);
            (&nfa).into()
        }
    })
}

fn check_interval_segmentation(delimiters: &[u32]) {
    for nfa in interval_automata(delimiters) {
        let expanded = nfa.to_nfa();
        let found = Segmentation::new(&nfa, symbols(delimiters));
        let expected = Segmentation::new(&expanded, symbols(delimiters));
        assert_eq!(found.cuts(), expected.cuts());

        for state in nfa.states() {
            assert_eq!(found.cuts_from(state), expected.cuts_from(state));
            assert_eq!(found.counts(state), expected.counts(state));
        }

        for index in 0..expected.num_segments() {
            let segment = found.segment(&nfa, index).unwrap();
            let expected = expected.segment(&expanded, index).unwrap();
            assert!(segment.to_nfa().is_identical(&expected));
        }
    }
}

#[test]
fn segments_over_intervals() {
    for delimiters in INTERVAL_DELIMITERS {
        check_interval_segmentation(delimiters);
    }
}

/// Checks that the segments accept the same words.
pub(crate) fn check_segments<'a>(
    found: impl Iterator<Item = &'a NoodleSegment<Arc<IntervalNfa>>>,
    expected: impl Iterator<Item = &'a NoodleSegment>,
) {
    let found = found.collect::<Vec<_>>();
    let expected = expected.collect::<Vec<_>>();
    assert_eq!(found.len(), expected.len());

    // Many noodles have the same segments.
    let pairs = found
        .into_iter()
        .zip(expected)
        .map(|(found, expected)| {
            let automata = (
                Arc::as_ptr(found.automaton()),
                Arc::as_ptr(expected.automaton()),
            );

            let initial = (found.initial(), expected.initial());

            ((automata, initial), (found, expected))
        })
        .collect::<BTreeMap<_, _>>();

    for (found, expected) in pairs.into_values() {
        let found = found.to_automaton().to_nfa();
        assert!(is_equivalent(&found, &expected.to_automaton()));
    }
}

#[test]
fn parts_of_segments_over_intervals() {
    for nfa in interval_automata(&[2, 3]) {
        let segmentation = Segmentation::new(&nfa, symbols(&[2, 3]));
        let segments = (0..segmentation.num_segments())
            .map(|index| segmentation.segment(&nfa, index).unwrap())
            .collect::<Vec<_>>();

        let expanded = segments.iter().map(IntervalNfa::to_nfa).collect::<Vec<_>>();

        for keeps_empty in [false, true] {
            let segments = segments.iter().collect::<Vec<_>>();
            let expanded = expanded.iter().collect::<Vec<_>>();
            let found = segment_parts(&segments, keeps_empty, &mut SharedSegments);
            let expected = segment_parts(&expanded, keeps_empty, &mut SharedSegments);
            let ends = found.iter().map(|part| part.ends);
            assert!(ends.eq(expected.iter().map(|part| part.ends)));

            check_segments(
                found.iter().map(|part| &part.segment),
                expected.iter().map(|part| &part.segment),
            );
        }
    }
}
