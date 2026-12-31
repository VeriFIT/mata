//! Chains of transducers that pass words on to each other.

use std::iter;

use mata_core::nft::{Chain, ChainError, ChainMinimization, JumpMode};
use mata_core::{Level, Levels, Nfa, Nft, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::jumps::rounds;
use super::{A, B, LETTERS};
use crate::naive::{self, OVER_SYMBOLS};
use crate::nth_state;

const MINIMIZATIONS: [ChainMinimization; 3] = [
    ChainMinimization::Never,
    ChainMinimization::Automatic,
    ChainMinimization::Always,
];

/// A random transducer with two tapes, with jumps and with `EPSILON`.
fn random_link(rng: &mut Xoshiro256PlusPlus) -> Nft {
    let num_outer = rng.random_range(1..4);
    let num_inner = rng.random_range(1..4);
    let mut automaton = Nfa::with_states(num_outer + num_inner);

    let outer = |rng: &mut Xoshiro256PlusPlus| nth_state(rng.random_range(0..num_outer));
    let inner =
        |rng: &mut Xoshiro256PlusPlus| nth_state(num_outer + rng.random_range(0..num_inner));

    let symbol = |rng: &mut Xoshiro256PlusPlus| {
        let letter = rng.random_range(0..LETTERS.len() + 1);
        LETTERS.get(letter).copied().unwrap_or(Symbol::EPSILON)
    };

    for _ in 0..rng.random_range(2..10) {
        let source = outer(rng);
        let target = outer(rng);

        if rng.random_bool(0.2) {
            automaton.delta.insert(source, symbol(rng), target);
        } else {
            let middle = inner(rng);
            automaton.delta.insert(source, symbol(rng), middle);
            automaton.delta.insert(middle, symbol(rng), target);
        }
    }

    for states in [&mut automaton.initial, &mut automaton.finals] {
        for _ in 0..rng.random_range(1..3) {
            states.insert(outer(rng));
        }
    }

    let levels =
        iter::repeat_n(Level::ZERO, num_outer).chain(iter::repeat_n(Level::new(1), num_inner));

    Nft::new(automaton, Levels::new(2, levels)).unwrap()
}

fn is_empty(links: &[&Nft]) -> bool {
    Chain::new(links.iter().copied()).unwrap().is_lang_empty()
}

/// The automaton for the words that the transducer writes if it reads a word of `words`.
fn naive_image(words: &Nfa, nft: &Nft) -> Nfa {
    let num_right = nft.num_states();
    let pair = |left: State, right: State| nth_state(left.index() * num_right + right.index());
    let mut image = Nfa::with_states(words.num_states() * num_right);

    for (right, row, right_target) in rounds(nft, JumpMode::default()) {
        let [input, output] = [row[0], row[1]];

        if input.is_epsilon() {
            for left in words.states() {
                image
                    .delta
                    .insert(pair(left, right), output, pair(left, right_target));
            }
        } else {
            for t in words.delta.transitions().filter(|t| t.symbol == input) {
                image
                    .delta
                    .insert(pair(t.source, right), output, pair(t.target, right_target));
            }
        }
    }

    for t in words.delta.transitions().filter(|t| t.symbol.is_epsilon()) {
        for right in nft.automaton().states() {
            image
                .delta
                .insert(pair(t.source, right), t.symbol, pair(t.target, right));
        }
    }

    for (states, left_states, right_states) in [
        (&mut image.initial, &words.initial, &nft.automaton().initial),
        (&mut image.finals, &words.finals, &nft.automaton().finals),
    ] {
        for &left in left_states {
            states.extend(right_states.iter().map(|&right| pair(left, right)));
        }
    }

    image
}

/// Whether the two automata accept the same words if `EPSILON` stands for no letter.
fn are_equivalent(left: &Nfa, right: &Nfa) -> bool {
    let [left, right] = [left, right].map(|nfa| {
        let mut nfa = nfa.clone();
        nfa.trim();
        nfa.remove_epsilon(Symbol::EPSILON);

        nfa
    });

    left.is_equivalent_to(&right)
}

#[test]
fn random_transducers() {
    let words = naive::all_words(&LETTERS, 2);
    let [mut num_empty, mut num_images] = [0; 2];

    for seed in 0..200 {
        let rng = &mut Xoshiro256PlusPlus::seed_from_u64(seed);
        let len = rng.random_range(1..5);
        let links = (0..len).map(|_| random_link(rng)).collect::<Vec<_>>();
        let chain = Chain::new(&links).unwrap();

        let compositions = MINIMIZATIONS.map(|minimization| {
            let composition = chain.compose(minimization);
            assert_eq!(composition.check_levels(), Ok(()));
            assert_eq!(composition.levels().num_levels(), 2);
            assert_eq!(composition.levels().len(), composition.num_states());
            assert!(composition.clone().trim().is_identity());

            composition
        });

        let is_empty = compositions[0].automaton().is_lang_empty();
        num_empty += usize::from(is_empty);
        assert_eq!(chain.is_lang_empty(), is_empty, "{links:?}");

        for word in &words {
            let expected = links.iter().fold(Nfa::from_word(word), |words, link| {
                naive_image(&words, link)
            });
            num_images += usize::from(!expected.is_lang_empty());

            let image = chain.apply(word).unwrap();
            assert!(image.clone().trim().is_identity());
            assert!(are_equivalent(&image, &expected), "{links:?} {word:?}");

            for composition in &compositions {
                let image = naive_image(&Nfa::from_word(word), composition);
                assert!(are_equivalent(&image, &expected), "{links:?} {word:?}");
            }
        }
    }

    assert!((20..180).contains(&num_empty));
    assert!(num_images > 100);
}

#[test]
fn many_transducers() {
    let link = |written| transducer(&[0, 1, 0], &[(0, 1, 1), (1, written, 2)], &[0], &[2]);
    let [same, other] = [1, 2].map(link);
    let links = || iter::repeat_n(&same, 20_000);

    assert!(!Chain::new(links()).unwrap().is_lang_empty());
    assert!(!Chain::new(links().chain([&other])).unwrap().is_lang_empty());
    assert!(
        Chain::new(links().chain([&other, &same]))
            .unwrap()
            .is_lang_empty()
    );
}

/// A transducer with the given levels of its states, whose transitions are numbers of a state, a symbol and a state.
fn transducer(
    levels: &[u32],
    transitions: &[(usize, u32, usize)],
    initial: &[usize],
    finals: &[usize],
) -> Nft {
    let mut automaton = Nfa::with_states(levels.len());

    for &(source, symbol, target) in transitions {
        automaton
            .delta
            .insert(nth_state(source), symbol, nth_state(target));
    }

    automaton
        .initial
        .extend(initial.iter().copied().map(nth_state));

    automaton
        .finals
        .extend(finals.iter().copied().map(nth_state));

    let levels = Levels::new(2, levels.iter().copied().map(Level::new));

    Nft::new(automaton, levels).unwrap()
}

/// There are 2^33 tuples of states before the accepting one.
#[test]
fn chain_with_a_choice_in_every_link() {
    let links = (3..36)
        .map(|own_letter| {
            transducer(
                &[0, 0, 0, 0],
                &[(0, 0, 1), (0, 0, 2), (1, own_letter, 3)],
                &[0],
                &[2, 3],
            )
        })
        .collect::<Vec<_>>();

    assert!(!Chain::new(&links).unwrap().is_lang_empty());

    // Now the last transducer accepts only after a letter that no other one writes.
    let mut links = links;
    links.push(transducer(&[0, 0], &[(0, 36, 1)], &[0], &[1]));
    assert!(Chain::new(&links).unwrap().is_lang_empty());
}

/// A chain without an accepting run, whose transducers can be in more than 20 000 tuples of states.
#[test]
fn chain_with_many_tuples() {
    let cycle = |len: usize| {
        let transitions = (0..len)
            .flat_map(|state| [(state, 0, (state + 1) % len), (state, 1, state)])
            .collect::<Vec<_>>();

        transducer(&vec![0; len], &transitions, &[0], &[0])
    };

    let mut links = [29, 30, 31].map(cycle).to_vec();
    assert!(!Chain::new(&links).unwrap().is_lang_empty());

    links.push(transducer(&[0, 0], &[(0, 0, 0), (0, 2, 1)], &[0], &[1]));
    assert!(Chain::new(&links).unwrap().is_lang_empty());
}

/// The identity on the words of one letter whose length has the given remainder.
fn cycle(period: usize, remainder: usize) -> Nft {
    let transitions = (0..period)
        .map(|state| (state, 0, (state + 1) % period))
        .collect::<Vec<_>>();

    transducer(&vec![0; period], &transitions, &[0], &[remainder])
}

/// Two cycles visit as many pairs of states as the least common multiple of their lengths, here more than 20 000.
#[test]
fn long_cycles() {
    let identity = cycle(1, 0);
    let [even, odd] = [cycle(202, 0), cycle(204, 1)];
    let long = cycle(12_000, 11_999);
    let endless = transducer(&[0; 3], &[(0, 0, 1), (1, 0, 0)], &[0], &[2]);

    let is_empty = |links: &[&Nft]| {
        let chain = Chain::new(links.iter().copied()).unwrap();
        let is_empty = chain.is_lang_empty();
        let composition = chain.compose(ChainMinimization::Automatic);
        assert_eq!(composition.automaton().is_lang_empty(), is_empty);

        is_empty
    };

    assert!(is_empty(&[&even, &odd]));
    assert!(is_empty(&[&identity, &even, &odd]));
    assert!(is_empty(&[&even, &odd, &identity]));
    assert!(is_empty(&[&even, &identity, &odd]));
    assert!(is_empty(&[&long, &endless]));

    assert!(!is_empty(&[&long]));
    assert!(!is_empty(&[&long, &identity]));
    assert!(!is_empty(&[&identity, &long]));
    assert!(!is_empty(&[&identity, &identity, &long]));
    assert!(!is_empty(&[&cycle(201, 200), &cycle(203, 202)]));
    assert!(!is_empty(&[&cycle(201, 200), &identity, &cycle(203, 202)]));

    // The same words, but none of the transducers is deterministic.
    let with_two_starts = |mut nft: Nft| {
        nft.automaton_mut().initial.insert(nth_state(2));
        nft
    };

    let [even, odd] = [(202, 0), (204, 1)].map(|(period, end)| with_two_starts(cycle(period, end)));
    let other_even = with_two_starts(cycle(206, 100));

    assert!(is_empty(&[&even, &odd]));
    assert!(!is_empty(&[&even, &other_even]));
}

/// States from which no final one can be reached, or that no run reaches, do not change the answer.
#[test]
fn useless_states() {
    // The same as `cycle` with a dead end beside every state, an unreachable way to the final state, and `num_unused`
    // states without transitions.
    let cycle = |num_unused: usize, period: usize, remainder: usize| {
        let first = num_unused + 2;
        let [dead_end, unreachable] = [num_unused, num_unused + 1];

        let transitions = (0..period)
            .flat_map(|state| {
                [dead_end, first + (state + 1) % period].map(|target| (first + state, 0, target))
            })
            .chain([(unreachable, 1, first + remainder)])
            .collect::<Vec<_>>();

        transducer(
            &vec![0; first + period],
            &transitions,
            &[first],
            &[first + remainder],
        )
    };

    for num_unused in [0, 1000] {
        for period in [4, 50] {
            let even = cycle(num_unused, period, 0);
            let odd = cycle(num_unused, period + 2, 1);
            let coprime = cycle(num_unused, period + 1, 1);

            assert!(is_empty(&[&even, &odd]));
            assert!(is_empty(&[&even, &coprime, &odd]));
            assert!(!is_empty(&[&even, &coprime]));
            assert!(!is_empty(&[&coprime, &even]));
        }
    }
}

/// Nearly all initial states are dead ends, and the last one is not.
#[test]
fn many_initial_states() {
    const NUM_DEAD_ENDS: usize = 100;

    let link = |letter| {
        let mut link = transducer(
            &[0; NUM_DEAD_ENDS + 2],
            &[(NUM_DEAD_ENDS, letter, NUM_DEAD_ENDS + 1)],
            &[],
            &[NUM_DEAD_ENDS + 1],
        );
        let states = (0..=NUM_DEAD_ENDS).map(nth_state);
        link.automaton_mut().initial.extend(states);

        link
    };

    let [zero, one] = [0, 1].map(link);
    assert!(!is_empty(&[&zero, &zero]));
    assert!(!is_empty(&[&zero, &zero, &zero]));
    assert!(is_empty(&[&zero, &one]));
}

/// Nearly all moves lead to dead ends.
#[test]
fn many_dead_ends() {
    const NUM_UNUSED: usize = 200_000;
    const NUM_DEAD_ENDS: usize = 12_000;

    let first = NUM_UNUSED + NUM_DEAD_ENDS;
    let levels = vec![0; first + 3];

    // The only way to the final state starts after the dead ends and writes the letter 1.
    let transitions = (NUM_UNUSED..first)
        .map(|dead_end| (first, 0, dead_end))
        .chain([(first, 0, first + 1), (first + 1, 1, first + 2)])
        .collect::<Vec<_>>();

    let dead_ends = transducer(&levels, &transitions, &[first], &[first + 2]);
    let zeros = transducer(&[0], &[(0, 0, 0)], &[0], &[0]);
    let all = transducer(&[0], &[(0, 0, 0), (0, 1, 0)], &[0], &[0]);

    assert!(is_empty(&[&dead_ends, &zeros]));
    assert!(is_empty(&[&zeros, &dead_ends, &zeros]));
    assert!(!is_empty(&[&dead_ends, &all]));
    assert!(!is_empty(&[&all, &dead_ends, &all]));
}

/// The composition and the image keep only the states on accepting runs, even if most pairs are dead ends.
#[test]
fn dead_ends_of_compositions() {
    const NUM_DEAD_ENDS: usize = 100;

    // Dead ends come before and after the way to the final state, which starts twice with the letter 0.
    let last = 2 * NUM_DEAD_ENDS + 2;
    let transitions = (1..last)
        .map(|target| (0, 0, target))
        .chain([
            (NUM_DEAD_ENDS, 1, last),
            (NUM_DEAD_ENDS + 1, 1, last),
            (last, 0, 1),
        ])
        .collect::<Vec<_>>();

    let dead_ends = transducer(&vec![0; last + 1], &transitions, &[0], &[last]);
    let all = transducer(&[0], &[(0, 0, 0), (0, 1, 0)], &[0], &[0]);
    let ones = transducer(&[0], &[(0, 1, 0)], &[0], &[0]);

    for links in [[&dead_ends, &all], [&all, &dead_ends]] {
        let chain = Chain::new(links).unwrap();
        let composition = chain.compose(ChainMinimization::Never);

        assert!(composition.clone().trim().is_identity());
        assert_eq!(composition.check_levels(), Ok(()));

        let mut image = chain.apply([A, B]).unwrap();
        assert!(!image.is_lang_empty());
        assert!(image.trim().is_identity());
        assert_eq!(chain.apply([A, A]).unwrap().num_states(), 0);
    }

    for links in [[&dead_ends, &ones], [&ones, &dead_ends]] {
        let composition = Chain::new(links).unwrap().compose(ChainMinimization::Never);
        assert_eq!(composition.num_states(), 0);
        assert_eq!(composition.levels().num_levels(), 2);
    }
}

/// The first transducer writes any letter and goes to any of its states, and the second one reads them all alike.
#[test]
fn repeated_moves() {
    for num_letters in [2, 100] {
        // The state between the tapes comes after the others.
        let writes = [0, 1, 2]
            .into_iter()
            .flat_map(|target| (0..num_letters).map(move |letter| (3, letter, target)))
            .chain((0..3).map(|state| (state, 0, 3)))
            .collect::<Vec<_>>();

        let reads = (0..num_letters)
            .map(|letter| (0, letter, 1))
            .chain([(1, 7, 0)])
            .collect::<Vec<_>>();

        let left = transducer(&[0, 0, 0, 1], &writes, &[0], &[2]);
        let right = transducer(&[0, 1], &reads, &[0], &[0]);
        let chain = Chain::new([&left, &right]).unwrap();

        let word = [A; 2];
        let expected = Nfa::from_word([Symbol::new(7); 2]);
        assert!(are_equivalent(&chain.apply(word).unwrap(), &expected));

        for minimization in MINIMIZATIONS {
            let image = naive_image(&Nfa::from_word(word), &chain.compose(minimization));
            assert!(are_equivalent(&image, &expected));
        }
    }
}

/// A transducer writes many letters without reading, and only then it reads a letter.
#[test]
fn reading_after_writing() {
    let epsilon = Symbol::EPSILON.value();

    // Any word of the letters 0 and 1 to any other one of the same length.
    let letters = [(0, 0, 1), (0, 1, 1), (1, 0, 0), (1, 1, 0)];
    let any = transducer(&[0, 1], &letters, &[0], &[0]);

    let delayed = |num_written: usize, written: u32, read: u32| {
        let last = 2 * num_written;
        let levels = [0, 1]
            .into_iter()
            .cycle()
            .take(last + 3)
            .collect::<Vec<_>>();

        let transitions = (0..last)
            .map(|state| (state, [epsilon, written][state % 2], state + 1))
            .chain([(last, read, last + 1), (last + 1, epsilon, last + 2)])
            .collect::<Vec<_>>();

        transducer(&levels, &transitions, &[0], &[last + 2])
    };

    for num_written in [3, 12_000] {
        assert!(is_empty(&[&any, &delayed(num_written, 0, 2)]));
        assert!(is_empty(&[&any, &delayed(num_written, 2, 0), &any]));
        assert!(is_empty(&[&any, &delayed(num_written, 0, 2), &any]));
        assert!(is_empty(&[
            &any,
            &delayed(1, 0, 0),
            &delayed(num_written, 0, 2)
        ]));

        assert!(!is_empty(&[&any, &delayed(num_written, 0, 1)]));
        assert!(!is_empty(&[&any, &any, &delayed(num_written, 0, 1)]));

        // The last one writes first, then the one in the middle writes what the last one reads.
        assert!(!is_empty(&[
            &any,
            &delayed(1, 0, 1),
            &delayed(num_written, 3, 0)
        ]));
    }
}

#[test]
fn automatic_minimization() {
    const LEN: usize = 20;

    // Many copies of the identity, and the identity on words with a length that LEN divides.
    let copies = (0..LEN)
        .flat_map(|state| [(state, 0, state), (state, 1, state)])
        .collect::<Vec<_>>();

    let all = (0..LEN).collect::<Vec<_>>();
    let copies = transducer(&[0; LEN], &copies, &all, &all);

    let counter = (0..LEN)
        .flat_map(|state| [0, 1].map(|letter| (state, letter, (state + 1) % LEN)))
        .collect::<Vec<_>>();

    let counter = transducer(&[0; LEN], &counter, &[0], &[0]);

    let links = [copies, counter];
    let chain = Chain::new(&links).unwrap();
    let [plain, automatic, minimal] = MINIMIZATIONS.map(|minimization| chain.compose(minimization));

    // Without minimization, every copy has its own counter.
    for composition in [automatic, minimal] {
        assert!(composition.num_states() * 10 < plain.num_states());

        assert!(
            plain
                .automaton()
                .is_equivalent_to_with(composition.automaton(), OVER_SYMBOLS)
        );
    }
}

/// The minimal automaton remembers the last letters, so it has 2^12 times as many states.
#[test]
fn minimization_with_many_states() {
    const LEN: usize = 12;

    // The identity on the words with a certain letter at a distance from the end.
    let transitions = (1..LEN)
        .flat_map(|state| [0, 1].map(|letter| (state, letter, state + 1)))
        .chain([(0, 0, 0), (0, 1, 0), (0, 1, 1)])
        .collect::<Vec<_>>();

    let link = transducer(&[0; LEN + 1], &transitions, &[0], &[LEN]);
    let links = [&link, &link];
    let chain = Chain::new(links).unwrap();
    let plain = chain.compose(ChainMinimization::Never);
    let automatic = chain.compose(ChainMinimization::Automatic);

    assert!(automatic.num_states() <= plain.num_states());

    assert!(
        plain
            .automaton()
            .is_equivalent_to_with(automatic.automaton(), OVER_SYMBOLS)
    );
}

#[test]
fn moves_on_one_tape() {
    let epsilon = Symbol::EPSILON.value();

    // The first transducer reads any number of letters without writing, the second one writes without reading.
    let first = transducer(&[0, 1], &[(0, 0, 1), (1, epsilon, 0)], &[0], &[0]);
    let second = transducer(&[0, 1], &[(0, epsilon, 1), (1, 1, 0)], &[0], &[0]);
    let links = [first, second];
    let chain = Chain::new(&links).unwrap();
    assert!(!chain.is_lang_empty());

    let mut image = chain.apply([A, Symbol::EPSILON]).unwrap();
    image.remove_epsilon(Symbol::EPSILON);
    let expected = transducer(&[0], &[(0, 1, 0)], &[0], &[0]);
    assert!(are_equivalent(&image, expected.automaton()));
    assert!(chain.apply([B]).unwrap().is_lang_empty());
}

/// The order of moves of one transducer alone does not matter, and all orders together have about `LEN^2` pairs of
/// states.
#[test]
fn independent_moves() {
    const LEN: usize = 50;

    let path = |input: u32, output: u32| {
        let levels = [0, 1]
            .into_iter()
            .cycle()
            .take(2 * LEN + 1)
            .collect::<Vec<_>>();

        let transitions = (0..2 * LEN)
            .map(|state| (state, [input, output][state % 2], state + 1))
            .collect::<Vec<_>>();

        transducer(&levels, &transitions, &[0], &[2 * LEN])
    };

    let epsilon = Symbol::EPSILON.value();
    let links = [path(0, epsilon), path(epsilon, 1)];
    let chain = Chain::new(&links).unwrap();
    let composition = chain.compose(ChainMinimization::Never);
    assert!(composition.num_states() < 5 * LEN);

    let image = chain.apply([A; LEN]).unwrap();
    assert!(are_equivalent(&image, &Nfa::from_word([B; LEN])));
}

#[test]
fn one_transducer() {
    // The jump reads the letter 0 twice, and the state 2 reaches no final one.
    let link = transducer(&[0, 0, 1], &[(0, 0, 1), (0, 1, 2)], &[0], &[1]);
    let links = [link];
    let chain = Chain::new(&links).unwrap();

    for minimization in MINIMIZATIONS {
        let composition = chain.compose(minimization);
        assert!(!composition.has_jumps());
        assert!(composition.words().eq([[A; 2]]));
    }
}

#[test]
fn bad_chains() {
    let link = transducer(&[0, 0], &[(0, 0, 1)], &[0], &[1]);
    let one_tape = Nft::from(Nfa::with_states(1));

    let special = [Symbol::DONT_CARE, Symbol::EPSILON].map(|symbol| (0, symbol.value(), 1));
    let dont_care = transducer(&[0, 0], &special, &[0], &[1]);

    let error = |links: &[&Nft]| Chain::new(links.iter().copied()).unwrap_err();
    assert_eq!(error(&[]), ChainError::Empty);
    assert_eq!(error(&[&link, &one_tape]), ChainError::NumTapes);
    assert_eq!(error(&[&link, &dont_care]), ChainError::DontCare);

    let chain = Chain::new(iter::once(&link)).unwrap();
    assert_eq!(
        chain.apply([A, Symbol::DONT_CARE]).unwrap_err(),
        ChainError::DontCareInWord
    );
}
