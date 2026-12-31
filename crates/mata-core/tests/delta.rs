//! Transitions against a sorted set of them, and posts whose keys are intervals against maps from
//! symbols to targets.

use std::collections::{BTreeMap, BTreeSet};

use mata_core::delta::{Entry, IntervalPostBuilder, Post};
use mata_core::{Delta, Interval, State, Symbol, Transition};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::{interval, nth_state, random};

const NUM_STATES: usize = 9;

fn transition(source: u16, symbol: u32, target: u16) -> Transition {
    Transition::new(source, Symbol::new(symbol), target)
}

fn check(delta: &Delta, expected: &BTreeSet<Transition>) {
    assert!(delta.transitions().eq(expected.iter().copied()));
    assert_eq!(delta.num_transitions(), expected.len());
    assert_eq!(delta.is_empty(), expected.is_empty());

    let keys = expected
        .iter()
        .map(|transition| transition.symbol)
        .collect::<BTreeSet<_>>();

    assert!(delta.used_keys().iter().eq(&keys));

    let mut moves = expected
        .iter()
        .map(|transition| (transition.source, transition.symbol));

    let distinct = moves.clone().collect::<BTreeSet<_>>().len();
    assert_eq!(
        delta.has_unique_targets(),
        distinct == moves.by_ref().count()
    );

    assert!(
        delta
            .posts()
            .iter()
            .flatten()
            .all(|entry| !entry.targets().is_empty())
    );
}

#[test]
fn random_edits() {
    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let mut delta = Delta::new();
        let mut expected = BTreeSet::new();

        for _ in 0..60 {
            let new = random::transitions(&mut rng, NUM_STATES, 5, 1)[0];

            match rng.random_range(0..8) {
                0..=2 => {
                    assert_eq!(
                        delta.insert(new.source, new.symbol, new.target),
                        expected.insert(new)
                    );
                }
                3..=4 => {
                    assert_eq!(
                        delta.remove(new.source, new.symbol, new.target),
                        expected.remove(&new)
                    );
                }
                5 => {
                    let count = rng.random_range(0..20);
                    let more = random::transitions(&mut rng, NUM_STATES, 5, count);
                    delta.extend(more.iter().copied());
                    expected.extend(more);
                }
                6 => {
                    let mut targets = (0..rng.random_range(0..4))
                        .map(|_| random::state(&mut rng, NUM_STATES))
                        .collect::<Vec<_>>();

                    targets.sort_unstable();
                    targets.dedup();

                    delta.insert_entry(new.source, Entry::from_sorted(new.symbol, &targets));
                    expected.extend(targets.iter().map(|&target| Transition { target, ..new }));
                }
                _ => {
                    let kept = delta.clone();
                    assert_eq!(kept, delta);
                    delta = kept;
                }
            }

            check(&delta, &expected);
            assert_eq!(
                delta.contains(new.source, new.symbol, new.target),
                expected.contains(&new)
            );
        }
    }
}

#[test]
fn num_states() {
    let mut delta = Delta::new();
    assert!(delta.insert(2, 0_u32, 5));
    assert_eq!(delta.num_states(), 6);
    assert!(delta[100].is_empty());

    let more = Delta::with_states(10);
    assert!(more.is_empty());
    assert_ne!(delta, more);
    assert!(delta.remove(2, 0_u32, 5));
    assert_eq!(delta, more);
    assert_eq!(delta.num_states(), 6);
}

#[test]
fn states_without_transitions() {
    let mut delta = Delta::with_states(7);
    delta.extend([
        transition(3, 1, 2),
        transition(0, 4, 1),
        transition(3, 1, 2),
    ]);
    assert_eq!(delta.num_states(), 7);
    assert!(
        delta
            .transitions()
            .eq([transition(0, 4, 1), transition(3, 1, 2)])
    );
    assert_eq!(
        [transition(0, 0, 8)]
            .into_iter()
            .collect::<Delta>()
            .num_states(),
        9
    );
}

#[test]
fn many_keys() {
    let delta = (0..500)
        .rev()
        .flat_map(|key| [transition(0, key, 1), transition(1, 1000 - key, 0)])
        .collect::<Delta>();

    let expected = (0..500)
        .chain(501..=1000)
        .map(Symbol::new)
        .collect::<Vec<_>>();

    assert_eq!(delta.used_keys(), expected);
}

#[test]
fn drop_unused_states() {
    let [p, q, r] = [0, 1, 2].map(State::from);
    let symbol = Symbol::new(0);
    let mut delta: Delta = Delta::with_states(6);
    delta.drop_unused_states();
    assert_eq!(delta.num_states(), 0);

    // A state is used if a transition leaves it or enters it.
    delta.insert(q, symbol, p);
    delta.allocate(6);
    delta.drop_unused_states();
    assert_eq!(delta.num_states(), 2);

    delta.insert(p, symbol, r);
    delta.allocate(6);
    delta.drop_unused_states();
    assert_eq!(delta.num_states(), 3);
    assert_eq!(delta.num_transitions(), 2);

    // The last state is used.
    delta.insert(r, symbol, q);
    delta.drop_unused_states();
    assert_eq!(delta.num_states(), 3);
    assert_eq!(delta.num_transitions(), 3);
}

#[test]
fn printed_transition() {
    let transition = Transition::new(0, Symbol::from(b'a'), 1);
    assert_eq!(transition.to_string(), "q0 97 q1");
}

#[test]
fn reverted() {
    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let transitions = random::transitions(&mut rng, NUM_STATES, 3, 25);
        let delta = transitions.iter().copied().collect::<Delta>();
        let expected = transitions
            .iter()
            .map(|t| Transition::new(t.target, t.symbol, t.source))
            .collect();

        check(&delta.reverted(NUM_STATES), &expected);
        assert_eq!(delta.reverted(20).num_states(), 20);
    }

    let without_transitions: Delta = Delta::with_states(3);
    assert_eq!(without_transitions.reverted(2).num_states(), 3);
    assert_eq!(without_transitions.reverted(4).num_states(), 4);
}

#[test]
fn append_shifted() {
    let mut delta = [transition(0, 1, 1)].into_iter().collect::<Delta>();
    delta.append_shifted(
        [transition(0, 1, 1), transition(1, 2, 0)]
            .into_iter()
            .collect(),
        4,
    );
    assert_eq!(delta.num_states(), 6);
    check(
        &delta,
        &BTreeSet::from([
            transition(0, 1, 1),
            transition(4, 1, 5),
            transition(5, 2, 4),
        ]),
    );
}

#[test]
fn transitions_to() {
    let delta = [
        transition(0, 1, 2),
        transition(0, 3, 2),
        transition(1, 1, 1),
        transition(2, 0, 2),
    ]
    .into_iter()
    .collect::<Delta>();
    let entering = delta.transitions_to(2).collect::<Vec<_>>();
    assert_eq!(
        entering,
        [
            transition(0, 1, 2),
            transition(0, 3, 2),
            transition(2, 0, 2)
        ]
    );
}

#[test]
#[should_panic(expected = "too many states")]
fn state_out_of_range() {
    Delta::new().append_shifted(Delta::with_states(1), State::MAX_STATES);
}

/// The least and the greatest symbols, with a gap in between that every interval has as a whole or not at all.
const SYMBOLS: [u32; 10] = [
    0,
    1,
    2,
    3,
    4,
    u32::MAX - 4,
    u32::MAX - 3,
    u32::MAX - 2,
    u32::MAX - 1,
    u32::MAX,
];

type Model = BTreeMap<u32, BTreeSet<State>>;

fn random_interval(rng: &mut Xoshiro256PlusPlus) -> Interval {
    let last = SYMBOLS.len() - 1;
    let mut bounds = [(); 2].map(|()| rng.random_range(0..last));
    bounds.sort_unstable();

    if rng.random_bool(0.1) {
        Interval::EPSILON
    } else {
        interval(SYMBOLS[bounds[0]], SYMBOLS[bounds[1]])
    }
}

fn random_move(rng: &mut Xoshiro256PlusPlus) -> (Interval, State) {
    (random_interval(rng), nth_state(rng.random_range(0..3)))
}

fn symbols_of(interval: Interval) -> impl Iterator<Item = u32> {
    SYMBOLS
        .into_iter()
        .filter(move |&symbol| interval.contains(symbol))
}

fn model(post: &Post<Interval>) -> Model {
    let mut model = Model::new();

    for (interval, target) in post.moves() {
        for symbol in symbols_of(interval) {
            model.entry(symbol).or_default().insert(target);
        }
    }

    model
}

/// Whether the intervals are sorted and disjoint, and no two of them could be one.
fn is_canonical(post: &Post<Interval>) -> bool {
    let is_valid = |entry: &Entry<Interval>| {
        let key = entry.key();

        !entry.targets().is_empty()
            && entry.targets().is_sorted_by(|a, b| a < b)
            && Interval::new(key.start(), key.end()) == Ok(key)
    };

    let are_apart = |pair: &[Entry<Interval>]| {
        let [end, start] = [pair[0].key().end(), pair[1].key().start()];

        end < start
            && (pair[0].targets() != pair[1].targets()
                || end.value() + 1 < start.value()
                || start >= Symbol::DONT_CARE)
    };

    post.iter().all(is_valid) && post.windows(2).all(are_apart)
}

#[test]
fn edits_of_intervals() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);
    let source = State::from(1);

    for _ in 0..500 {
        let mut delta = Delta::<Interval>::default();
        let mut expected = Model::new();

        for _ in 0..rng.random_range(1..25) {
            let (interval, target) = random_move(&mut rng);
            let old = delta[source].clone();
            let old_model = expected.clone();

            let is_change = if rng.random_bool(0.6) {
                for symbol in symbols_of(interval) {
                    expected.entry(symbol).or_default().insert(target);
                }

                delta.insert(source, interval, target)
            } else {
                for symbol in symbols_of(interval) {
                    if let Some(targets) = expected.get_mut(&symbol) {
                        targets.remove(&target);
                    }
                }

                delta.remove(source, interval, target)
            };

            expected.retain(|_, targets| !targets.is_empty());
            let post = &delta[source];

            assert_eq!(model(post), expected, "{old:?} {interval} {target}");
            assert!(is_canonical(post), "{old:?} {interval} {target}");
            assert_eq!(is_change, *post != old);
            assert!(is_change || expected == old_model);
            assert_eq!(delta.num_transitions(), post.moves().count());
            assert_eq!(
                delta.has_unique_targets(),
                post.iter().all(|entry| entry.targets().len() == 1)
            );
            assert!(
                delta
                    .used_keys()
                    .iter()
                    .copied()
                    .eq(post.iter().map(Entry::key))
            );

            for symbol in SYMBOLS.map(Symbol::new) {
                let targets = post
                    .targets(symbol)
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>();

                assert_eq!(
                    targets,
                    expected.get(&symbol.value()).cloned().unwrap_or_default()
                );
                assert_eq!(post.entry(symbol).is_some(), !targets.is_empty());
            }
        }
    }
}

#[test]
fn ways_to_build() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(3);
    let mut builder = IntervalPostBuilder::new();
    let source = State::from(0);

    for _ in 0..5000 {
        let moves = (0..rng.random_range(0..12))
            .map(|_| random_move(&mut rng))
            .collect::<Vec<_>>();

        let mut inserted = Delta::<Interval>::with_states(3);

        for &(interval, target) in &moves {
            inserted.insert(source, interval, target);
            builder.insert(interval, target);
        }

        assert_eq!(builder.is_empty(), moves.is_empty());
        let built = builder.build();
        assert!(builder.is_empty());
        assert!(is_canonical(&built));
        assert_eq!(built, inserted[source], "{moves:?}");

        let entries = moves
            .iter()
            .map(|&(interval, target)| Entry::with_target(interval, target));

        assert_eq!(entries.collect::<Post<_>>(), built);

        let transitions = moves
            .iter()
            .map(|&(interval, target)| Transition::new(source, interval, target));

        let mut collected = transitions.collect::<Delta<_>>();
        collected.allocate(3);
        assert_eq!(collected, inserted);
    }
}

#[test]
fn several_targets() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(6);

    for _ in 0..2000 {
        let mut post = Post::<Interval>::new();
        let mut expected = Post::new();
        post.reserve_exact(4);

        for _ in 0..rng.random_range(1..8) {
            let interval = random_interval(&mut rng);
            let targets = (0..3)
                .map(State::from)
                .filter(|_| rng.random_bool(0.5))
                .collect::<Vec<_>>();

            let old = expected.clone();

            for &target in &targets {
                expected.insert(interval, target);
            }

            assert_eq!(post.insert_all(interval, &targets), expected != old);
            assert_eq!(post, expected);
        }

        post.clear();
        assert!(post.is_empty());
    }
}

#[test]
fn edits_of_one_post() {
    let [p, q] = [0, 1].map(State::from);
    let mut delta = Delta::<Interval>::default();

    delta.insert(p, interval(1, 5), p);
    assert_eq!(delta.num_transitions(), 1);
    assert_eq!(delta.used_keys(), [interval(1, 5)]);

    delta.post_mut(q).insert_all(interval(2, 3), &[p, q]);
    assert_eq!(delta.num_states(), 2);
    assert_eq!(delta.num_transitions(), 3);
    assert_eq!(delta.used_keys(), [interval(1, 5), interval(2, 3)]);

    delta.post_mut(p).clear();
    assert_eq!(delta.num_transitions(), 2);
    assert_eq!(delta.used_keys(), [interval(2, 3)]);
}

#[test]
fn united_posts() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(4);

    for _ in 0..2000 {
        let mut builder = IntervalPostBuilder::new();
        let mut expected = Model::new();

        for _ in 0..rng.random_range(0..4) {
            let post = (0..rng.random_range(0..5))
                .map(|_| random_move(&mut rng))
                .map(|(interval, target)| Entry::with_target(interval, target))
                .collect::<Post<_>>();

            for (symbol, targets) in model(&post) {
                expected.entry(symbol).or_default().extend(targets);
            }

            builder.insert_post(&post);
        }

        let union = builder.build();
        assert_eq!(model(&union), expected);
        assert!(is_canonical(&union));
    }
}

/// Intervals of several states that overlap lead to one state.
#[test]
fn reverted_intervals() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(5);

    for _ in 0..1000 {
        let mut delta = Delta::<Interval>::default();
        let mut expected = Delta::<Interval>::with_states(4);

        for _ in 0..rng.random_range(0..12) {
            let (interval, target) = random_move(&mut rng);
            let source = nth_state(rng.random_range(0..3));
            delta.insert(source, interval, target);
        }

        for t in delta.transitions() {
            expected.insert(t.target, t.symbol, t.source);
        }

        let reverted = delta.reverted(4);
        assert_eq!(reverted, expected);
        assert!(reverted.posts().iter().all(is_canonical));
    }
}

#[test]
fn renamed_states_of_intervals() {
    let [p, q, r] = [0, 1, 2].map(State::from);
    let mut delta = Delta::<Interval>::default();

    delta.insert(p, interval(1, 5), p);
    delta.insert(p, interval(6, 9), p);
    delta.insert(p, interval(6, 9), q);
    delta.insert(p, interval(11, 12), q);
    delta.insert(p, interval(13, u32::MAX - 1), r);

    delta.rename(|state| [Some(p), None, Some(q)][state]);
    assert_eq!(
        delta[p].moves().collect::<Vec<_>>(),
        [(interval(1, 9), p), (interval(13, u32::MAX - 1), q)]
    );
    assert_eq!(delta.num_transitions(), 2);
}

/// An interval of ordinary symbols ends before `DONT_CARE`, unless `DONT_CARE` was in it from the start.
#[test]
fn cuts_at_dont_care() {
    let [p, q] = [0, 1].map(State::from);
    let last = u32::MAX - 2;
    let parts = [interval(5, last), interval(last + 1, last + 1)];

    for order in [[0, 1], [1, 0]] {
        let mut delta = Delta::<Interval>::default();

        for part in order.map(|index| parts[index]) {
            assert!(delta.insert(p, part, q));
        }

        assert_eq!(delta.used_keys(), parts);

        let entries = order.map(|index| Entry::with_target(parts[index], q));
        assert_eq!(entries.into_iter().collect::<Post<_>>(), delta[p]);
    }

    let whole = Entry::with_target(interval(5, last + 1), q);
    assert_eq!([whole].into_iter().collect::<Post<_>>().len(), 1);
}

/// Only the interval `EPSILON` ends at `EPSILON`.
#[test]
fn epsilon_beside_an_interval() {
    let [p, q] = [0, 1].map(State::from);
    let mut delta = Delta::<Interval>::default();

    delta.insert(p, interval(5, Symbol::DONT_CARE.value()), p);
    assert_eq!(delta[p].targets(Symbol::EPSILON), []);

    delta.insert(p, Interval::EPSILON, q);
    assert_eq!(delta[p].targets(Symbol::DONT_CARE), [p]);
    assert_eq!(delta[p].targets(Symbol::EPSILON), [q]);
    assert_eq!(delta[p].len(), 2);
}
