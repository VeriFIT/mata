//! Operations on transducers that give up at a limit.

use std::fmt::Debug;

use mata_core::nft::{CompositionError, DontCare, InsertError};
use mata_core::{
    IntervalNft, Key, Level, LevelError, Levels, LimitExceeded, Limits, Nfa, Nft, State, Symbol,
    Transducer,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::{A, B};
use crate::intervals::{random_interval, random_set};
use crate::{interval, random};

/// The limits that a test exceeds, with their errors.
pub(super) const SMALL: [(Limits, LimitExceeded); 2] = [
    (
        Limits::new().max_states(1000),
        LimitExceeded::States { max_states: 1000 },
    ),
    (
        Limits::new().max_transitions(1000),
        LimitExceeded::Transitions {
            max_transitions: 1000,
        },
    ),
];

pub(super) fn size<K: Key>(nft: &Transducer<K>) -> [usize; 2] {
    [nft.num_states(), nft.automaton().delta.num_transitions()]
}

/// Checks `within`, whose result is `expected`, with limits below the size of the result and with others. The numbers
/// of states and transitions in `enough` have to be enough for it, whatever it builds on the way.
#[track_caller]
pub(super) fn check<K: Key, E: Debug + PartialEq + From<LimitExceeded>>(
    expected: &Transducer<K>,
    enough: [usize; 2],
    within: impl Fn(&Limits) -> Result<Transducer<K>, E>,
) {
    let [num_states, num_transitions] = size(expected);
    let enough = Limits::new()
        .max_states(enough[0].max(num_states))
        .max_transitions(enough[1].max(num_transitions));

    for limits in [Limits::new(), enough] {
        assert!(within(&limits).unwrap().is_identical(expected));
    }

    // The largest limit that is too small, and some others.
    let below = |size: usize| (0..size).step_by(size / 4 + 1).chain(size.checked_sub(1));

    for max_states in below(num_states) {
        let limits = Limits::new().max_states(max_states);
        let error = LimitExceeded::States { max_states };
        assert_eq!(within(&limits).err(), Some(error.into()));
    }

    for max_transitions in below(num_transitions) {
        let limits = Limits::new().max_transitions(max_transitions);
        let error = LimitExceeded::Transitions { max_transitions };
        assert_eq!(within(&limits).err(), Some(error.into()));
    }
}

/// A changed copy of `nft`, which `change` has to leave as it was if it fails.
pub(super) fn changed<K: Key, T, E>(
    nft: &Transducer<K>,
    change: impl FnOnce(&mut Transducer<K>) -> Result<T, E>,
) -> Result<Transducer<K>, E> {
    let mut copy = nft.clone();
    let result = change(&mut copy);

    if result.is_err() {
        assert!(copy.is_identical(nft));
    }

    result.map(|_| copy)
}

#[test]
fn products() {
    for seed in 0..100 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let is_final = |left, right| left == right;

        let [left, right] = [(); 2].map(|()| random::nft(&mut rng, num_levels));
        let common = left.intersection(&right).unwrap().automaton;
        check(&common, size(&common), |limits| {
            left.intersection_within(&right, limits)
                .map(|product| product.automaton)
        });

        let product = left.product(&right, is_final).unwrap().automaton;
        check(&product, size(&product), |limits| {
            left.product_within(&right, limits, is_final)
                .map(|product| product.automaton)
        });

        let [left, right] =
            [(); 2].map(|()| random::transducer(&mut rng, num_levels, random_interval));

        let common = left.intersection(&right).unwrap().automaton;
        check(&common, size(&common), |limits| {
            left.intersection_within(&right, limits)
                .map(|product| product.automaton)
        });

        let product = left.product(&right, is_final).unwrap().automaton;
        check(&product, size(&product), |limits| {
            left.product_within(&right, limits, is_final)
                .map(|product| product.automaton)
        });
    }
}

#[test]
fn compositions() {
    // The composition has many states that are on no accepting run.
    let enough = [10_000; 2];

    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

        let [left, right] = [(); 2].map(|()| random::nft(&mut rng, 2));
        check(&left.compose(&right).unwrap(), enough, |limits| {
            left.compose_within(&right, limits)
        });

        let [left, right] = [(); 2].map(|()| random::transducer(&mut rng, 2, random_interval));
        check(&left.compose(&right).unwrap(), enough, |limits| {
            left.compose_within(&right, limits)
        });
    }
}

#[test]
fn deterministic_transducers() {
    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::nft(&mut rng, num_levels);

        let dfa = nft.determinize();
        check(&dfa, size(&dfa), |limits| nft.determinize_within(limits));

        for symbols in [&[][..], &[A], &[B, A]] {
            check(&nft.complement(symbols), size(&dfa), |limits| {
                nft.complement_within(symbols, limits)
            });
        }

        let mut unwound = nft.clone();
        unwound.unwind_jumps(DontCare::Keep);
        let [unwound, dfa] = [size(&unwound), size(&unwound.determinize())];
        let enough = [unwound[0].max(dfa[0]), unwound[1].max(dfa[1])];
        check(&nft.minimize(), enough, |limits| {
            nft.minimize_within(limits)
        });
    }
}

#[test]
fn changes() {
    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let mut nft = random::nft(&mut rng, num_levels);
        let start = nft.add_state(Level::ZERO).unwrap();

        let mut unwound = nft.clone();
        unwound.unwind_jumps(DontCare::Keep);
        check(&unwound, size(&unwound), |limits| {
            changed(&nft, |nft| nft.unwind_jumps_within(DontCare::Keep, limits))
        });

        // Some transitions count twice.
        let letters = DontCare::Replace(&[A, B]);
        let mut unwound = nft.clone();
        unwound.unwind_jumps(letters);
        let enough = size(&unwound).map(|size| 2 * size);
        check(&unwound, enough, |limits| {
            changed(&nft, |nft| nft.unwind_jumps_within(letters, limits))
        });

        let new = [5, 6].map(Symbol::new);
        let mut copied = nft.clone();
        copied.insert_identity(start, new).unwrap();

        check(&copied, size(&copied), |limits| {
            changed(&nft, |nft| nft.insert_identity_within(start, new, limits))
        });

        for symbols in [&[][..], &[A], &[B, A, Symbol::EPSILON]] {
            let mut complete = nft.clone();
            complete.make_complete(symbols);
            check(&complete, size(&complete), |limits| {
                changed(&nft, |nft| nft.make_complete_within(symbols, limits))
            });
        }

        let mut larger = nft.clone();
        larger.add_state_on_each_level(&Limits::new()).unwrap();
        check(&larger, size(&larger), |limits| {
            changed(&nft, |nft| nft.add_state_on_each_level(limits))
        });

        let words = vec![vec![A; rng.random_range(2..5)]; num_levels];
        let mut longer = nft.clone();
        longer.insert_words(start, &words, start).unwrap();
        check(&longer, size(&longer), |limits| {
            changed(&nft, |nft| {
                nft.insert_words_within(start, &words, start, limits)
            })
        });

        let mut longer = nft.clone();
        longer.add_words(start, &words).unwrap();
        check(&longer, size(&longer), |limits| {
            changed(&nft, |nft| {
                nft.insert_loop_of_words(start, &words, None, limits)
            })
        });
    }
}

#[test]
fn transducers_over_intervals() {
    for seed in 0..200 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let num_levels = rng.random_range(1..4);
        let nft = random::transducer(&mut rng, num_levels, random_interval);

        let expanded = nft.to_nft();
        check(&expanded, size(&expanded), |limits| {
            nft.to_nft_within(limits)
        });

        let symbols = random_set(&mut rng);
        let mut complete = nft.clone();
        complete.make_complete(&symbols);
        check(&complete, size(&complete), |limits| {
            changed(&nft, |nft| nft.make_complete_within(&symbols, limits))
        });
    }
}

/// A word counts as the path that reads it.
#[test]
fn words() {
    let nft = Nft::empty_word(3).unwrap();
    let word = [A, B, A, B, A, B];
    let split = nft.split_word(word).unwrap();

    let mut loops = nft.clone();
    let start = State::from(0);
    loops.insert_identity(start, [A]).unwrap();

    for max_len in 0..8 {
        let limits = Limits::new().max_transitions(max_len);
        let error = LimitExceeded::Transitions {
            max_transitions: max_len,
        };

        let within = |len| if len <= max_len { Ok(()) } else { Err(error) };

        assert_eq!(
            nft.split_word_within(word, &limits),
            within(3).map(|()| Some(split.clone()))
        );
        assert_eq!(
            nft.join_words_within(&split, &limits),
            within(6).map(|()| Some(word.to_vec()))
        );
        assert_eq!(
            loops.word_for_path_within([start; 3], &limits),
            within(6).map(|()| Some(vec![A; 6]))
        );
    }
}

#[test]
fn identity() {
    for num_levels in 1..5 {
        for symbols in [&[][..], &[A], &[B, A]] {
            let identity = Nft::identity(symbols, num_levels).unwrap();
            check(&identity, size(&identity), |limits| {
                Nft::identity_within(symbols, num_levels, limits)
            });
        }
    }

    let error = Nft::identity_within([A], 0, &Limits::new());
    assert_eq!(error.err(), Some(LevelError::NoLevels));
}

/// Without a limit, each of the results would have a state or a transition for each of the levels, many times.
#[test]
fn results_with_many_levels() {
    const NUM_LEVELS: usize = 100_000;
    const NUM_SYMBOLS: u32 = 10_000;

    let start = State::from(0);
    let symbols = (0..NUM_SYMBOLS).map(Symbol::new).collect::<Vec<_>>();
    let empty_word = Nft::empty_word(NUM_LEVELS).unwrap();

    let mut jumps = empty_word.clone();
    jumps.insert_identity(start, &symbols).unwrap();

    // A loop from a state on another level than 0 is no jump.
    let mut inner_state = empty_word.clone();
    inner_state.add_state(1).unwrap();

    let mut words = vec![&[][..]; NUM_LEVELS];
    words[1] = &symbols;

    for (limits, error) in &SMALL {
        let identity = Nft::identity_within(&symbols, NUM_LEVELS, limits);
        assert_eq!(identity.err(), Some((*error).into()));

        let loops = changed(&inner_state, |nft| {
            nft.insert_identity_within(1, &symbols, limits)
        });
        assert_eq!(loops.err(), Some(InsertError::TooLarge(*error)));

        let path = changed(&empty_word, |nft| {
            nft.insert_words_within(start, words.iter().copied(), start, limits)
        });
        assert_eq!(path.err(), Some(InsertError::TooLarge(*error)));

        let word = jumps.word_for_path_within([start; 2], limits);
        assert_eq!(word.err(), Some(*error));
        assert_eq!(jumps.split_word_within(b"", limits).err(), Some(*error));

        let unwound = changed(&jumps, |nft| {
            nft.unwind_jumps_within(DontCare::Keep, limits)
        });
        assert_eq!(unwound.err(), Some(*error));

        let complete = changed(&empty_word, |nft| {
            nft.make_complete_within(&symbols, limits)
        });
        assert_eq!(complete.err(), Some(*error));

        let minimal = jumps.minimize_within(limits);
        assert_eq!(minimal.err(), Some(*error));

        let nothing = Nft::new(Nfa::new(), Levels::empty(NUM_LEVELS)).unwrap();

        for nft in [&nothing, &empty_word] {
            let complement = nft.complement_within(&symbols, limits);
            assert_eq!(complement.err(), Some(*error));
        }
    }
}

/// The transducer for the words over a and b on two tapes that have an a before `length` more rounds.
fn a_before(length: u16, has_jumps: bool) -> Nft {
    let last = State::from(length + 1);
    let mut nft = Nft::empty_word(2).unwrap();
    let states = (0..=length).map(|_| nft.add_state(Level::ZERO).unwrap());
    assert_eq!(states.last(), Some(last));

    let mut read = |source: State, symbol: Symbol, target: State| {
        let symbols = if has_jumps {
            &[symbol][..]
        } else {
            &[symbol, A]
        };

        nft.insert_transition(source, symbols, target).unwrap();
    };

    read(State::from(0), A, State::from(1));

    for symbol in [A, B] {
        read(State::from(0), symbol, State::from(0));

        for index in 1..=length {
            read(State::from(index), symbol, State::from(index + 1));
        }
    }

    nft.insert_final(last).unwrap();

    nft
}

/// Without a limit, each of the deterministic transducers would have more than 2^60 states.
#[test]
fn exponential_results() {
    for has_jumps in [false, true] {
        let nft = a_before(60, has_jumps);

        for (limits, error) in &SMALL {
            assert_eq!(nft.determinize_within(limits).err(), Some(*error));
            assert_eq!(nft.complement_within([A, B], limits).err(), Some(*error));

            let minimal = nft.minimize_within(limits);
            assert_eq!(minimal.err(), Some(*error));
        }
    }
}

/// A transducer that relates a to itself in `count` ways, each over another state on `level`.
fn fan(count: usize, level: Level) -> Nft {
    let mut nfa = Nfa::with_states(count + 2);
    let [start, other] = [0, 1].map(State::from);
    let others = nfa.states().skip(2);

    let (from_start, to_end) = if level == Level::ZERO {
        nfa.delta.insert(start, A, other);
        (other, None)
    } else {
        (start, Some(other))
    };

    let mut transitions = Vec::new();

    for state in others {
        transitions.push((from_start, A, state));

        match to_end {
            Some(end) => transitions.push((state, A, end)),
            None => {
                nfa.finals.insert(state);
            }
        }
    }

    nfa.delta.extend(transitions);
    nfa.initial.insert(start);
    nfa.finals.extend(to_end);

    let other_level = Level::new((level == Level::ZERO).into());
    let mut levels = vec![level; count + 2];
    levels[..2].copy_from_slice(&[Level::ZERO, other_level]);

    Nft::new(nfa, Levels::new(2, levels)).unwrap()
}

/// Without a limit, each of the results would have 10^10 states after one step, or at the start.
#[test]
fn many_pairs_of_states() {
    const NUM_STATES: usize = 100_000;

    let [outer, inner] = [0, 1].map(|level| fan(NUM_STATES, Level::new(level)));
    let mut all_initial = outer.clone();

    for &state in &outer.automaton().finals {
        all_initial.insert_initial(state).unwrap();
    }

    let limits = Limits::new().max_states(1000);
    let error = LimitExceeded::States { max_states: 1000 };

    for nft in [&outer, &inner, &all_initial] {
        let product = nft.intersection_within(nft, &limits);
        assert_eq!(product.err(), Some(error.into()));

        let nft = IntervalNft::from(nft);
        let product = nft.intersection_within(&nft, &limits);
        assert_eq!(product.err(), Some(error.into()));
    }

    for (left, right) in [(&outer, &inner), (&all_initial, &all_initial)] {
        let composed = left.compose_within(right, &limits);
        assert_eq!(composed.err(), Some(CompositionError::TooLarge(error)));
    }
}

/// A transducer that goes in a circle through `length` states on level 0 while it reads `keys` from its two tapes.
fn circle<K: Key>(length: usize, keys: &[K]) -> Transducer<K> {
    let mut nft = Transducer::empty_word(2).unwrap();
    let mut source = State::from(0);

    for _ in 1..length {
        let target = nft.add_state(Level::ZERO).unwrap();
        nft.insert_transition(source, keys, target).unwrap();
        source = target;
    }

    nft.insert_transition(source, keys, 0).unwrap();

    nft
}

/// Without a limit, each of the compositions would have more than 10^9 states.
#[test]
fn compositions_of_circles() {
    const LENGTHS: [usize; 2] = [40_000, 39_999];

    let wide = interval(0, 9);

    for (limits, error) in &SMALL {
        for symbols in [&[A, A][..], &[A], &[A, Symbol::DONT_CARE]] {
            let [left, right] = LENGTHS.map(|length| circle(length, symbols));
            let composed = left.compose_within(&right, limits);
            assert_eq!(composed.err(), Some(CompositionError::TooLarge(*error)));

            let product = left.product_within(&right, limits, |_, _| true);
            assert_eq!(product.err(), Some(LevelError::TooLarge(*error)));
        }

        for keys in [&[wide, wide][..], &[wide]] {
            let [left, right] = LENGTHS.map(|length| circle(length, keys));
            let composed = left.compose_within(&right, limits);
            assert_eq!(composed.err(), Some(CompositionError::TooLarge(*error)));

            let product = left.product_within(&right, limits, |_, _| true);
            assert_eq!(product.err(), Some(LevelError::TooLarge(*error)));
        }
    }
}

/// Without a limit, each of the compositions would have a state for every pair, since the right transducer can start to
/// read alone in every state of the left one.
#[test]
fn compositions_of_rounds_without_a_common_symbol() {
    let mut left = circle(40_000, &[A, Symbol::EPSILON]);
    let right = circle(39_999, &[Symbol::EPSILON, A]);

    for state in left.automaton().states() {
        if left.levels().level(state) == Level::ZERO {
            left.insert_final(state).unwrap();
        }
    }

    for (limits, error) in &SMALL {
        let error = Some(CompositionError::TooLarge(*error));
        assert_eq!(left.compose_within(&right, limits).err(), error);

        let [left, right] = [&left, &right].map(IntervalNft::from);
        assert_eq!(left.compose_within(&right, limits).err(), error);
    }
}

/// Without a limit, there would be a transition for each of the most symbols.
#[test]
fn symbols_of_a_wide_interval() {
    let wide = interval(0, u32::MAX - 2);
    let nft = circle(1, &[wide, Symbol::DONT_CARE.into()]);

    let limits = Limits::new().max_transitions(1000);
    let error = LimitExceeded::Transitions {
        max_transitions: 1000,
    };

    assert_eq!(nft.to_nft_within(&limits).err(), Some(error));

    let composed = nft.compose_within(&nft, &limits);
    assert_eq!(composed.err(), Some(CompositionError::TooLarge(error)));
}
