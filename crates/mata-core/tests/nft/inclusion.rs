//! Inclusion, equivalence and universality.

use mata_core::nfa::Epsilon;
use mata_core::nft::DontCare;
use mata_core::{Level, LevelError, Levels, Limits, Nfa, Nft, Run, State, Symbol, Transition};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::complement::are_complements;
use super::{A, B, C};
use crate::naive::{self, OVER_SYMBOLS};
use crate::{nth_state, random};

pub(super) const SEEDS: u64 = 300;

/// What `DONT_CARE` stands for. The random transducers read the symbols A and B, both special ones and no others.
pub(super) const LISTS_OF_LETTERS: [DontCare<'static>; 7] = [
    DontCare::Keep,
    DontCare::Replace(&[]),
    DontCare::Replace(&[A]),
    DontCare::Replace(&[A, B]),
    DontCare::Replace(&[A, B, C]),
    DontCare::Replace(&[A, B, C, Symbol::DONT_CARE]),
    DontCare::Replace(&[A, C, Symbol::EPSILON]),
];

/// The symbols of words that a transducer has to accept or to reject.
pub(super) const ALPHABETS: [&[Symbol]; 6] = [
    &[],
    &[A],
    &[A, B],
    &[A, B, C],
    &[A, B, Symbol::DONT_CARE],
    &[A, B, Symbol::EPSILON],
];

/// A transducer with several transitions from most states, which accepts some words in most cases.
pub(super) fn dense(rng: &mut Xoshiro256PlusPlus, num_levels: usize) -> Nft {
    let num_states = rng.random_range(2..8);
    let max_level = u32::try_from(num_levels).unwrap();

    // Half of the states are on level 0, and the first one is always there.
    let levels = (0..num_states)
        .map(|state| match state % 2 {
            0 => Level::ZERO,
            _ => Level::new(rng.random_range(0..max_level)),
        })
        .collect::<Vec<_>>();

    let mut automaton = Nfa::with_states(num_states);
    automaton.initial.insert(0);

    for source in automaton.states() {
        let targets = automaton
            .states()
            .filter(|target| levels[source].can_lead_to(levels[*target]))
            .collect::<Vec<_>>();

        for symbol in [A, B, Symbol::DONT_CARE, Symbol::EPSILON] {
            for _ in 0..rng.random_range(0..3) {
                let target = targets[rng.random_range(0..targets.len())];
                automaton.delta.insert(source, symbol, target);
            }
        }

        if levels[source] == Level::ZERO && rng.random_bool(0.5) {
            automaton.finals.insert(source);
        }
    }

    Nft::new(automaton, Levels::new(num_levels, levels)).unwrap()
}

/// Random transducers with some numbers of levels, small ones and large ones.
pub(super) fn transducers(seeds: u64) -> impl Iterator<Item = Nft> {
    [1, 2, 3, 12].into_iter().flat_map(move |num_levels| {
        (0..seeds).map(move |seed| {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);

            if seed % 2 == 0 {
                random::nft(&mut rng, num_levels)
            } else {
                dense(&mut rng, num_levels)
            }
        })
    })
}

/// The automaton that reads the symbols of all tapes in turns.
pub(super) fn flat(nft: &Nft, dont_care: DontCare<'_>) -> Nfa {
    let mut unwound = nft.clone();
    unwound.unwind_jumps(dont_care);

    unwound.into_parts().0
}

/// A union with a random transducer, where a few transitions of `nft` are missing.
fn variation(nft: &Nft, seed: u64) -> Nft {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
    let other = random::nft(&mut rng, nft.levels().num_levels());
    let (mut automaton, levels) = nft.clone().into_parts();

    for t in nft.automaton().delta.transitions() {
        if rng.random_bool(0.05) {
            automaton.delta.remove(t.source, t.symbol, t.target);
        }
    }

    other.union(&Nft::new(automaton, levels).unwrap()).unwrap()
}

/// Whether a run follows the transitions of `nft` from an initial to a final state.
fn is_accepting_run(nft: &Nft, run: &Run<Option<State>>, dont_care: DontCare<'_>) -> bool {
    let automaton = nft.automaton();
    let num_levels = nft.levels().num_levels();

    let reads = |symbol: Symbol, letter: Symbol| match dont_care {
        DontCare::Replace(letters) if symbol == Symbol::DONT_CARE => {
            letter != Symbol::DONT_CARE && letters.contains(&letter)
        }
        _ => symbol == letter,
    };

    let states = (0..)
        .zip(&run.path)
        .filter_map(|(position, &state)| Some((position, state?)))
        .collect::<Vec<_>>();

    let has_transition = |(start, source): (usize, State), (end, target): (usize, State)| {
        let letters = run.word[start..end].iter();

        automaton.delta[source].iter().any(|entry| {
            entry.targets().contains(&target)
                && letters.clone().all(|&letter| reads(entry.key(), letter))
        })
    };

    run.path.len() == run.word.len() + 1
        && run.path[0].is_some_and(|state| automaton.initial.contains(state))
        && run.path[run.word.len()].is_some_and(|state| automaton.finals.contains(state))
        && states
            .iter()
            .all(|&(position, state)| nft.levels().level(state).index() == position % num_levels)
        && states
            .array_windows()
            .all(|&[source, target]| has_transition(source, target))
}

#[test]
fn random_inclusions() {
    let mut num_included = 0;
    let mut num_inside = 0;

    for (seed, left) in (0..).zip(transducers(SEEDS)) {
        let right = variation(&left, seed);

        for dont_care in LISTS_OF_LETTERS {
            let [flat_left, flat_right] = [&left, &right].map(|nft| flat(nft, dont_care));
            let is_included = flat_left.is_included_in_with(&flat_right, OVER_SYMBOLS);
            let is_equivalent =
                is_included && flat_right.is_included_in_with(&flat_left, OVER_SYMBOLS);

            let run = left.find_run_not_in_with(&right, dont_care).unwrap();

            assert_eq!(
                left.find_word_not_in_with(&right, dont_care),
                Ok(run.as_ref().map(|run| run.word.clone()))
            );
            assert_eq!(left.is_included_in_with(&right, dont_care), Ok(is_included));
            assert_eq!(
                left.is_equivalent_to_with(&right, dont_care),
                Ok(is_equivalent)
            );
            assert_eq!(left.is_equivalent_to_with(&left, dont_care), Ok(true));
            assert_eq!(run.is_none(), is_included);
            num_included += usize::from(is_included && !flat_left.is_lang_empty());

            if let Some(run) = run {
                assert!(is_accepting_run(&left, &run, dont_care));
                assert!(naive::accepts(&flat_left, &run.word, Epsilon::Symbol));
                assert!(!naive::accepts(&flat_right, &run.word, Epsilon::Symbol));
                num_inside += usize::from(run.path.contains(&None));
            }
        }
    }

    assert!(num_included > 500, "{num_included}");
    assert!(num_inside > 500, "{num_inside}");
}

/// The random transducers name the symbols A and B, so C and D have the same runs.
#[test]
fn inclusions_over_all_symbols() {
    const D: Symbol = Symbol::new(3);
    let dont_care = DontCare::Replace(&[A, B, C, D]);
    let mut num_different = 0;

    for (seed, left) in (0..).zip(transducers(SEEDS)) {
        let right = variation(&left, seed);
        let expected = left.is_included_in_with(&right, dont_care).unwrap();

        assert_eq!(left.is_included_in(&right), Ok(expected));
        assert_eq!(
            left.is_equivalent_to(&right),
            left.is_equivalent_to_with(&right, dont_care)
        );

        let run = left.find_run_not_in(&right).unwrap();
        let word = left.find_word_not_in(&right).unwrap();
        assert_eq!(run.is_none(), expected);
        assert_eq!(run.as_ref().map(|run| &run.word), word.as_ref());

        if let Some(run) = run {
            assert!(is_accepting_run(&left, &run, dont_care));

            let rejecting = flat(&right, dont_care);
            assert!(!naive::accepts(&rejecting, &run.word, Epsilon::Symbol));
        }

        // Without another symbol, `DONT_CARE` can read less.
        let named = left.is_included_in_with(&right, DontCare::Replace(&[A, B]));
        num_different += usize::from(named != Ok(expected));
    }

    assert!(num_different > 0);
}

/// A jump under `DONT_CARE` reads any two symbols, like two transitions under it.
#[test]
fn any_two_symbols() {
    let start = State::from(0);
    let nft = |rounds: &[[Symbol; 2]]| {
        let mut nft = Nft::empty_word(2).unwrap();

        for round in rounds {
            nft.insert_transition(start, round, start).unwrap();
        }

        nft
    };

    let split = nft(&[[Symbol::DONT_CARE; 2]]);
    let named = nft(&[[A, A], [A, B], [B, A], [B, B]]);
    let mut jump = Nft::empty_word(2).unwrap();
    jump.insert_transition(start, [Symbol::DONT_CARE], start)
        .unwrap();

    assert_eq!(jump.is_equivalent_to(&split), Ok(true));
    assert_eq!(named.is_included_in(&jump), Ok(true));
    assert_eq!(jump.is_included_in(&named), Ok(false));

    let word = jump.find_word_not_in(&named).unwrap().unwrap();
    assert!(word.contains(&C));
}

#[test]
fn different_numbers_of_levels() {
    let [one, two] =
        [1, 2].map(|num_levels| Nft::new(Nfa::new(), Levels::empty(num_levels)).unwrap());

    let error = LevelError::Mismatch { left: 1, right: 2 };
    assert_eq!(error.to_string(), "the transducers have 1 and 2 levels");
    assert_eq!(one.is_included_in(&two), Err(error));
    assert_eq!(one.find_word_not_in(&two), Err(error));
    assert_eq!(one.is_equivalent_to(&two), Err(error));
    assert_eq!(one.is_included_in_with(&two, DontCare::Keep), Err(error));
    assert_eq!(one.find_word_not_in_with(&two, DontCare::Keep), Err(error));
    assert_eq!(one.find_run_not_in(&two), Err(error));
    assert_eq!(one.is_equivalent_to_with(&two, DontCare::Keep), Err(error));
}

/// Only one of the 40 initial states of the bigger transducer has a transition.
#[test]
fn many_states_without_transitions() {
    let loops = |num_states: u16, num_loops: u16, symbol| {
        let mut nfa = Nfa::new();
        nfa.initial = (0..num_states).map(State::from).collect();
        nfa.finals = nfa.initial.clone();

        for state in (0..num_loops).map(State::from) {
            nfa.delta.insert(state, symbol, state);
        }

        let levels = Levels::new(1, (0..num_states).map(|_| Level::ZERO));

        Nft::new(nfa, levels).unwrap()
    };

    let smaller = loops(2, 2, Symbol::DONT_CARE);
    let bigger = loops(40, 1, A);

    assert_eq!(
        smaller.is_included_in_with(&bigger, DontCare::Replace(&[A])),
        Ok(true)
    );
}

/// The symbols that are read, which are not all of them if `DONT_CARE` is among them.
pub(super) fn letters_of(symbols: &[Symbol]) -> Vec<Symbol> {
    symbols
        .iter()
        .copied()
        .filter(|&symbol| symbol != Symbol::DONT_CARE)
        .collect()
}

/// An automaton for all words over `letters` whose lengths are multiples of `num_levels`.
fn all_rounds(letters: &[Symbol], num_levels: usize) -> Nfa {
    let mut automaton = Nfa::with_states(num_levels);
    automaton.initial.insert(0);
    automaton.finals.insert(0);

    for state in automaton.states() {
        let next = nth_state((state.index() + 1) % num_levels);

        for &letter in letters {
            automaton.delta.insert(state, letter, next);
        }
    }

    automaton
}

#[test]
fn random_universality() {
    let mut num_universal = 0;

    for (seed, nft) in (0..).zip(transducers(SEEDS / 3)) {
        for symbols in ALPHABETS {
            let complement = nft.complement(symbols);
            let letters = letters_of(symbols);
            let everything = all_rounds(&letters, nft.levels().num_levels());

            // The union with the complement accepts all words, unless a transition is missing.
            for nft in [
                &nft,
                &nft.union(&complement).unwrap(),
                &variation(&complement, seed),
            ] {
                let flat_nft = flat(nft, DontCare::Replace(symbols));
                let is_universal = everything.is_included_in_with(&flat_nft, OVER_SYMBOLS);
                let word = nft.find_rejected_word(symbols);
                assert_eq!(word.is_none(), is_universal);
                assert_eq!(nft.is_universal(symbols), is_universal);
                num_universal += usize::from(is_universal);

                if let Some(word) = word {
                    assert!(word.len().is_multiple_of(nft.levels().num_levels()));
                    assert!(word.iter().all(|symbol| letters.contains(symbol)));
                    assert!(!naive::accepts(&flat_nft, &word, Epsilon::Symbol));
                }
            }

            assert!(nft.union(&complement).unwrap().is_universal(symbols));
        }
    }

    assert!(num_universal > 500);
}

/// With `DONT_CARE` as the only symbol, a word is given by its length, and only `EPSILON` is no letter.
#[test]
fn one_unknown_letter() {
    const UNKNOWN: &[Symbol] = &[Symbol::DONT_CARE];

    for nft in transducers(SEEDS) {
        let num_levels = nft.levels().num_levels();
        let unwound = flat(&nft, DontCare::Keep);

        // All other symbols read the letter too.
        let mut reading = unwound.clone();
        let transitions = unwound.delta.transitions();
        reading.delta = transitions
            .filter(|t| !t.symbol.is_epsilon())
            .map(|t| Transition::new(t.source, Symbol::DONT_CARE, t.target))
            .collect();

        let everything = all_rounds(UNKNOWN, num_levels);
        let word = nft.find_rejected_word(UNKNOWN);
        assert_eq!(word.is_none(), naive::is_included(&everything, &reading));

        if let Some(word) = word {
            assert!(word.len().is_multiple_of(num_levels));
            assert!(word.iter().all(|symbol| UNKNOWN.contains(symbol)));
            assert!(!naive::accepts(&reading, &word, Epsilon::Symbol));
        }

        // Here `DONT_CARE` is a letter like any other.
        let complement = nft.complement_with(DontCare::Keep);
        let rejecting = flat(&complement, DontCare::Keep);
        assert!(are_complements(&unwound, &rejecting, UNKNOWN, num_levels));

        for state in &complement.automaton().reachable_states() {
            let post = &complement.automaton().delta[state];
            assert!(post.entry(Symbol::DONT_CARE).is_some());
        }
    }
}

/// A jump needs no state for each of its levels.
#[test]
fn long_jumps() {
    const NUM_LEVELS: usize = 100_000;

    let state = State::from(0);
    let nft = |symbols: &[Symbol]| {
        let mut automaton = Nfa::new();
        automaton.initial.insert(state);
        automaton.finals.insert(state);

        for &symbol in symbols {
            automaton.delta.insert(state, symbol, state);
        }

        Nft::new(automaton, Levels::new(NUM_LEVELS, [Level::ZERO])).unwrap()
    };

    let any = nft(&[Symbol::DONT_CARE]);
    let same = nft(&[A, B]);
    assert!(any.is_universal([A, B]));
    assert!(any.is_universal(b""));
    assert_eq!(
        any.find_rejected_word_within([A, B], &Limits::NONE),
        Ok(None)
    );
    assert!(same.is_universal([A]));

    let word = same.find_rejected_word([A, B]).unwrap();
    assert_eq!(word.len(), NUM_LEVELS);
    assert!(word.contains(&A) && word.contains(&B));

    assert!(nft(&[A]).complement([A]).num_states() < 10);
}

/// All words are accepted but those that start with A and go on with another letter.
#[test]
fn jump_that_repeats_a_letter() {
    let [start, middle] = [0, 1].map(State::from);
    let mut automaton = Nfa::with_states(2);
    automaton.initial.insert(start);
    automaton.finals.insert(start);
    automaton.delta.insert(start, A, start);
    automaton.delta.insert(start, B, middle);
    automaton.delta.insert(middle, Symbol::DONT_CARE, start);

    let levels = Levels::new(4, [0, 1]);
    let nft = Nft::new(automaton, levels).unwrap();
    let word = nft.find_rejected_word([A, B]).unwrap();
    assert_eq!(word[0], A);
    assert!(word.contains(&B));
    assert!(nft.is_universal([A]));
}
