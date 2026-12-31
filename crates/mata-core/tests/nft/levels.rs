//! Transducers with other levels, compared with the words of the original ones.

use std::collections::BTreeSet;
use std::slice;

use mata_core::nft::{DontCare, ProjectionError};
use mata_core::{Level, Levels, Nfa, Nft, State, Symbol, Word};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::{A, LETTERS, transducer};
use crate::{naive, random};

const SEEDS: u64 = 300;

/// What the runs of at most two rounds through the levels read, level by level.
fn words(nft: &Nft) -> BTreeSet<Word> {
    naive::level_words(nft, &LETTERS, 2)
}

/// The levels below `num_levels` whose bit is set in `mask`.
fn members(mask: u32, num_levels: usize) -> Vec<Level> {
    (0..)
        .take(num_levels)
        .filter(|level| mask >> level & 1 == 1)
        .map(Level::new)
        .collect()
}

#[test]
fn projection_of_random_transducers() {
    for num_levels in 2..4 {
        for nft in random::nfts(SEEDS, num_levels) {
            let all = words(&nft);

            for mask in 1..(1 << num_levels) - 1 {
                let kept = members(mask, num_levels);
                let removed = members(!mask, num_levels);
                let result = nft.project_to(&kept).unwrap();

                let expected: BTreeSet<Word> = all
                    .iter()
                    .map(|word| {
                        word.chunks(num_levels)
                            .flat_map(|row| kept.iter().map(|level| row[level.index()]))
                            .collect()
                    })
                    .collect();

                assert_eq!(words(&result), expected);
                assert_eq!(result.levels().num_levels(), kept.len());
                assert_eq!(result.check_levels(), Ok(()));
                assert_eq!(
                    result.automaton().useful_states().len(),
                    result.num_states()
                );

                let same = nft.project_out(&removed).unwrap();
                assert!(same.is_identical(&result));
            }
        }
    }
}

#[test]
fn projection_to_all_levels() {
    for nft in random::nfts(SEEDS, 3) {
        let all = [2, 0, 1].map(Level::new);
        assert!(nft.project_to(all).unwrap().is_identical(&nft));
    }
}

#[test]
fn projection_errors() {
    let nft = Nft::new(Nfa::new(), Levels::empty(2)).unwrap();
    let [zero, one, two] = [0, 1, 2].map(Level::new);

    assert_eq!(
        nft.project_out(&Levels::empty(0)).unwrap_err(),
        ProjectionError::NoLevels
    );
    assert_eq!(
        nft.project_out([one, zero, one]).unwrap_err(),
        ProjectionError::AllLevels
    );
    assert_eq!(
        nft.project_to(&Levels::empty(0)).unwrap_err(),
        ProjectionError::AllLevels
    );

    for error in [
        nft.project_out([zero, two]),
        nft.project_to([zero, one, two]),
    ] {
        assert_eq!(
            error.unwrap_err().to_string(),
            "there is no level 2 among 2 levels"
        );
    }
}

/// Every letter leads from both states on level 0 to the second one, through a state of its own.
#[test]
fn size_of_a_projection() {
    let num_letters = 50;
    let [start, last] = [0, 1].map(State::from);
    let mut automaton = Nfa::new();
    automaton.initial.insert(start);
    automaton.finals.insert(last);

    for (letter, inner) in
        (0..num_letters).map(|letter| (Symbol::from(u32::from(letter)), letter + 2))
    {
        let inner = State::from(inner);
        automaton.delta.insert(start, letter, inner);
        automaton.delta.insert(last, letter, inner);
        automaton.delta.insert(inner, letter, last);
    }

    let levels = automaton
        .states()
        .map(|state| Level::new(u32::from(state > last)));

    let levels = Levels::new(2, levels.collect::<Vec<_>>());
    let nft = Nft::new(automaton, levels).unwrap();

    for level in [0, 1].map(Level::new) {
        let result = nft.project_to([level]).unwrap();
        let num_transitions = result.automaton().delta.num_transitions();
        assert!(result.num_states() <= 2);
        assert!(num_transitions <= 2 * usize::from(num_letters));
    }
}

/// `word` with every choice of letters on the new levels.
fn widened(word: &[Symbol], is_new: &[bool]) -> Vec<Word> {
    let num_old_levels = is_new.iter().filter(|&&is_new| !is_new).count();
    let mut words = vec![Word::new()];

    for row in word.chunks(num_old_levels) {
        let mut old = row.iter();

        for &is_new in is_new {
            let read = if is_new {
                &LETTERS[..]
            } else {
                old.next().map_or(&[][..], slice::from_ref)
            };

            words = naive::longer_words(&words, read);
        }
    }

    words
}

#[test]
fn insertion_into_random_transducers() {
    for (num_levels, num_new) in [(1, 1), (1, 2), (2, 1), (2, 2), (3, 1)] {
        let num_rounds = if num_levels + num_new < 4 { 2 } else { 1 };
        let num_all: usize = num_levels + num_new;

        let masks: Vec<u32> = (0..1 << num_all)
            .filter(|mask: &u32| mask.count_ones() as usize == num_new)
            .collect();

        for (seed, nft) in random::nfts(SEEDS, num_levels).enumerate() {
            let new_levels = members(masks[seed % masks.len()], num_all);

            let is_new: Vec<bool> = (0..)
                .take(num_all)
                .map(|level| new_levels.contains(&Level::new(level)))
                .collect();

            let result = nft.with_inserted_levels(&new_levels).unwrap();

            let words = |nft| naive::level_words(nft, &LETTERS, num_rounds);

            let expected: BTreeSet<Word> = words(&nft)
                .iter()
                .flat_map(|word| widened(word, &is_new))
                .collect();

            assert_eq!(words(&result), expected);
            assert_eq!(result.levels().num_levels(), num_all);
            assert_eq!(result.check_levels(), Ok(()));
        }
    }
}

#[test]
fn insertion_errors() {
    let nft = random::nft(&mut Xoshiro256PlusPlus::seed_from_u64(1), 2);
    let insert = |levels: &[u32]| {
        let levels = levels.iter().copied().map(Level::new).collect::<Vec<_>>();
        nft.with_inserted_levels(&levels)
    };

    assert!(insert(&[]).unwrap().is_identical(&nft));
    assert!(
        insert(&[2, 2])
            .unwrap()
            .is_identical(&insert(&[2]).unwrap())
    );

    assert_eq!(
        insert(&[1, 4]).unwrap_err().to_string(),
        "there is no level 4 among 4 levels"
    );
}

#[test]
fn jumps_to_inserted_levels() {
    let nft = Nft::from(Nfa::from_word([A]));
    let result = nft.with_inserted_levels([1, 2, 3]).unwrap();

    assert_eq!(result.levels().num_levels(), 4);
    assert!(
        result
            .words()
            .eq([[A, Symbol::DONT_CARE, Symbol::DONT_CARE, Symbol::DONT_CARE]])
    );

    // One jump reads all of the new levels.
    assert!(result.num_states() <= 3);
}

#[test]
fn inversion_of_random_transducers() {
    for num_levels in 1..4 {
        for nft in random::nfts(SEEDS, num_levels) {
            let expected: BTreeSet<Word> = words(&nft)
                .iter()
                .map(|word| {
                    word.chunks(num_levels)
                        .flat_map(|row| row.iter().rev())
                        .copied()
                        .collect()
                })
                .collect();

            let result = nft.inverted();
            assert_eq!(words(&result), expected);
            assert_eq!(result.levels().num_levels(), num_levels);
            assert_eq!(result.check_levels(), Ok(()));
        }
    }
}

#[test]
fn size_of_an_inversion() {
    let transitions = LETTERS
        .into_iter()
        .flat_map(|letter| [(0, letter, 3), (3, letter, 1), (3, letter, 2)])
        .collect::<Vec<_>>();

    let result = transducer(2, &[0, 0, 0, 1], &transitions, 1).inverted();

    // The three states on level 0, and one for each letter.
    assert!(result.num_states() <= 3 + LETTERS.len());
}

#[test]
fn reversion_of_random_transducers() {
    for num_levels in 1..4 {
        for nft in random::nfts(SEEDS, num_levels) {
            let expected: BTreeSet<Word> = words(&nft)
                .iter()
                .map(|word| word.iter().rev().copied().collect())
                .collect();

            let result = nft.reverted();
            assert_eq!(words(&result), expected);
            assert_eq!(result.check_levels(), Ok(()));
            assert!(result.reverted().is_identical(&nft));
        }
    }
}

#[test]
fn keys_without_targets() {
    let rng = &mut Xoshiro256PlusPlus::seed_from_u64(0);

    for mut nft in random::nfts(SEEDS, 2) {
        random::take_targets(rng, &mut nft.automaton_mut().delta);

        let mut expected = nft.clone();
        expected.automaton_mut().delta.drop_empty_entries();
        let level = Level::new(rng.random_range(0..3));

        let insert = |nft: &Nft| nft.with_inserted_level(level).unwrap();
        assert_eq!(words(&insert(&nft)), words(&insert(&expected)));

        let project = |nft: &Nft| nft.project_to([1]).unwrap();
        assert_eq!(words(&project(&nft)), words(&project(&expected)));

        assert_eq!(words(&nft.inverted()), words(&expected.inverted()));

        let add_tape = |nft: &Nft| Nft::from_nfa(nft.automaton(), 2, Some(A)).unwrap();
        assert_eq!(words(&add_tape(&nft)), words(&add_tape(&expected)));

        for nft in [&mut nft, &mut expected] {
            nft.unwind_jumps(DontCare::Replace(&LETTERS));
        }

        assert_eq!(words(&nft), words(&expected));
    }
}
