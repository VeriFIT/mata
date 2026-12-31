//! Automata that read code points in place of their bytes in UTF-8.

use std::assert_matches;

use mata_core::alphabet::encode_utf8;
use mata_core::delta::Entry;
use mata_core::nfa::{DecodeError, Epsilon};
use mata_core::{Nfa, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::nth_state;

/// An automaton with the given transitions, the initial state 0 and the final state `last`.
fn nfa(transitions: &[(u16, u32, u16)], last: u16) -> Nfa {
    let mut nfa = Nfa::new();
    nfa.initial.insert(0);
    nfa.finals.insert(last);

    for &(source, symbol, target) in transitions {
        nfa.delta.insert(source, symbol, target);
    }

    nfa
}

const EPSILON: u32 = Symbol::EPSILON.value();

#[track_caller]
fn check(encoded: &[(u16, u32, u16)], decoded: &[(u16, u32, u16)], last: u16) {
    let encoded = nfa(encoded, last);
    let result = encoded.decode_utf8().unwrap();
    assert_eq!(result.num_states(), encoded.num_states());
    assert_eq!(result.initial, encoded.initial);
    assert_eq!(result.finals, encoded.finals);
    assert!(
        result
            .delta
            .transitions()
            .eq(nfa(decoded, last).delta.transitions())
    );
}

#[test]
fn sequences() {
    check(
        &[(0, 0x00, 1), (1, 0x7F, 2)],
        &[(0, 0x00, 1), (1, 0x7F, 2)],
        2,
    );
    check(&[(0, 0xC2, 1), (1, 0x80, 2)], &[(0, 0x80, 2)], 2);
    check(&[(0, 0xDF, 1), (1, 0xBF, 0)], &[(0, 0x7FF, 0)], 1);
    check(
        &[
            (0, 0xE0, 1),
            (1, 0xA0, 2),
            (2, 0x80, 3),
            (0, 0xEF, 4),
            (4, 0xBF, 5),
            (5, 0xBF, 0),
        ],
        &[(0, 0x800, 3), (0, 0xFFFF, 0)],
        5,
    );
    check(
        &[
            (0, 0xF0, 1),
            (1, 0x90, 2),
            (2, 0x80, 3),
            (3, 0x80, 4),
            (4, 0xF4, 5),
            (5, 0x8F, 6),
            (6, 0xBF, 7),
            (7, 0xBF, 0),
        ],
        &[(0, 0x1_0000, 4), (4, 0x10_FFFF, 0)],
        4,
    );
}

#[test]
fn nondeterministic_sequences() {
    // The larger code point comes through the smaller state.
    check(
        &[
            (0, 0xC8, 1),
            (0, 0xC8, 2),
            (1, 0x88, 3),
            (2, 0x80, 3),
            (2, 0x88, 4),
        ],
        &[(0, 0x200, 3), (0, 0x208, 3), (0, 0x208, 4)],
        3,
    );
}

/// Two states start sequences that go on in the same 100 states.
#[test]
fn shared_sequences() {
    let mut encoded = vec![(0, 0x61, 1)];
    let mut decoded = encoded.clone();

    for (inner, last) in (2..102).zip(102..) {
        encoded.extend([(0, 0xC3, inner), (1, 0xC3, inner), (inner, 0xA9, last)]);
        decoded.extend([(0, 0xE9, last), (1, 0xE9, last)]);
    }

    check(&encoded, &decoded, 201);
}

/// Between two bytes there are `width` states, and every one of them leads to all after the next byte.
#[test]
fn many_ways() {
    for (width, bytes) in [
        (
            256,
            vec![0xF1..=0xF1, 0x80..=0x80, 0x80..=0x83, 0x80..=0xBF],
        ),
        (200, vec![0xC2..=0xDF, 0x80..=0xBF]),
    ] {
        let states = |num_read: usize| {
            let states = if num_read == 0 || num_read == bytes.len() {
                0..1
            } else {
                (num_read - 1) * width + 1..num_read * width + 1
            };

            states.map(nth_state)
        };

        let mut nfa = Nfa::new();
        nfa.initial.insert(0);
        nfa.finals.insert(0);

        for (index, bytes) in bytes.iter().enumerate() {
            let targets = states(index + 1).collect::<Vec<_>>();

            for source in states(index) {
                for byte in bytes.clone().map(Symbol::new) {
                    let entry = Entry::from_sorted(byte, &targets);
                    nfa.delta.insert_entry(source, entry);
                }
            }
        }

        // One way that comes before the others.
        nfa.delta.insert(0, b'a', 0);

        let decoded = nfa.decode_utf8().unwrap();
        let words = bytes.iter().map(|bytes| bytes.clone().count());
        let num_words = 1 + words.product::<usize>();
        assert_eq!(decoded.delta.num_transitions(), num_words);
        assert_eq!(decoded.delta.used_keys().len(), num_words);
        assert!(
            decoded.delta.posts()[1..]
                .iter()
                .all(|post| post.is_empty())
        );
    }
}

#[test]
fn unreachable_states() {
    check(
        &[(0, 0x61, 1), (2, 0x61, 1), (2, 0x80, 1)],
        &[(0, 0x61, 1)],
        1,
    );
}

#[test]
fn epsilon_beside_a_sequence() {
    check(
        &[
            (0, EPSILON, 1),
            (0, EPSILON, 2),
            (1, 0x61, 5),
            (2, 0xC3, 3),
            (3, 0xA9, 5),
        ],
        &[(0, EPSILON, 1), (0, EPSILON, 2), (1, 0x61, 5), (2, 0xE9, 5)],
        5,
    );
}

#[test]
fn epsilon_before_a_symbol() {
    check(
        &[(0, EPSILON, 1), (1, 0x61, 2)],
        &[(0, EPSILON, 1), (1, 0x61, 2)],
        2,
    );
}

#[test]
fn epsilon_inside_a_sequence() {
    check(
        &[
            (0, 0xC3, 1),
            (1, EPSILON, 2),
            (2, EPSILON, 3),
            (3, 0xA9, 4),
            (4, EPSILON, 0),
        ],
        &[(0, 0xE9, 4), (4, EPSILON, 0)],
        4,
    );
}

#[test]
fn overlong_sequences() {
    check(&[(0, 0xC1, 1), (1, 0xBF, 2)], &[], 2);
    check(&[(0, 0xE0, 1), (1, 0x9F, 2), (2, 0xBF, 3)], &[], 3);
    check(
        &[(0, 0xF0, 1), (1, 0x8F, 2), (2, 0xBF, 3), (3, 0xBF, 4)],
        &[],
        4,
    );
}

#[test]
fn no_code_points() {
    check(
        &[(0, 0xF4, 1), (1, 0x90, 2), (2, 0x80, 3), (3, 0x80, 4)],
        &[],
        4,
    );
    check(
        &[(0, 0xF7, 1), (1, 0xBF, 2), (2, 0xBF, 3), (3, 0xBF, 4)],
        &[],
        4,
    );
    // The sequence has no end.
    check(&[(0, 0xE0, 1), (1, 0xA0, 2)], &[], 2);
}

#[track_caller]
fn check_error(encoded: &[(u16, u32, u16)], error: DecodeError, message: &str) {
    assert_matches!(nfa(encoded, 1).decode_utf8(), Err(e) if e == error);
    assert_eq!(error.to_string(), message);
}

#[test]
fn not_utf8() {
    let [first, second, third] = [0, 1, 2].map(State::from);

    check_error(
        &[(0, 0x80, 1), (1, 0x90, 2), (2, 0x80, 3), (3, 0x80, 4)],
        DecodeError::Start {
            state: first,
            byte: Symbol::new(0x80),
        },
        "decode_utf8: state 0 reads byte 128, which does not start a UTF-8 sequence",
    );
    check_error(
        &[(0, 0x61, 1), (1, 0xF8, 2)],
        DecodeError::Start {
            state: second,
            byte: Symbol::new(0xF8),
        },
        "decode_utf8: state 1 reads byte 248, which does not start a UTF-8 sequence",
    );
    check_error(
        &[(0, 0xC3, 1), (1, 0x29, 2)],
        DecodeError::Continuation {
            state: second,
            byte: Symbol::new(0x29),
        },
        "decode_utf8: state 1 reads byte 41, which does not continue a UTF-8 sequence",
    );
    check_error(
        &[(0, 0xE1, 1), (1, 0x80, 2), (2, 0xC0, 3)],
        DecodeError::Continuation {
            state: third,
            byte: Symbol::new(0xC0),
        },
        "decode_utf8: state 2 reads byte 192, which does not continue a UTF-8 sequence",
    );

    let symbol = Symbol::new(0x100);
    check_error(
        &[(0, 0x100, 1)],
        DecodeError::Symbol {
            state: first,
            symbol,
        },
        "decode_utf8: state 0 reads symbol 256, which is not a byte",
    );
    check_error(
        &[(0, 0xC3, 1), (1, 0x100, 2)],
        DecodeError::Symbol {
            state: second,
            symbol,
        },
        "decode_utf8: state 1 reads symbol 256, which is not a byte",
    );
}

#[test]
fn random_words() {
    const NUM_STATES: usize = 6;
    const LIMITS: [u32; 4] = [0x80, 0x800, 0x1_0000, 0x11_0000];

    let mut rng = Xoshiro256PlusPlus::seed_from_u64(11);
    let mut num_words = 0;

    for _ in 0..200 {
        let mut encoded = Nfa::with_states(NUM_STATES);
        let mut expected = Nfa::with_states(NUM_STATES);

        for _ in 0..15 {
            let source = nth_state(rng.random_range(0..NUM_STATES));
            let target = nth_state(rng.random_range(0..NUM_STATES));
            let limit = LIMITS[rng.random_range(0..LIMITS.len())];
            let symbol = Symbol::new(rng.random_range(0..limit));
            let bytes = encode_utf8([symbol]).unwrap();
            encoded.insert_word(source, &bytes, target).unwrap();
            expected.delta.insert(source, symbol, target);
        }

        encoded.initial = encoded.states().take(NUM_STATES).collect();
        encoded.finals.insert(0);

        let decoded = encoded.decode_utf8().unwrap();
        assert!(decoded.delta.transitions().eq(expected.delta.transitions()));

        for word in decoded.words().take(20) {
            let bytes = encode_utf8(&word).unwrap();
            assert!(encoded.accepts_with(&bytes, Epsilon::Symbol));
            num_words += 1;
        }
    }

    assert!(num_words > 2000, "{num_words}");
}
