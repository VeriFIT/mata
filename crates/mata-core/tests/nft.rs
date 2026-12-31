//! Transducers with their constructors, small changes, unions and concatenations.

mod chain;
mod complement;
mod compose;
mod determinize;
mod epsilon;
mod inclusion;
mod insert;
mod intervals;
mod jumps;
mod levels;
mod limits;
mod many_levels;
mod post;
mod product;
mod text;
mod words;

use std::collections::BTreeSet;
use std::{assert_matches, iter};

use mata_core::nft::{
    AlignedLevel, Composition, CompositionError, DontCare, InsertError, Operands, aligned_levels,
};
use mata_core::{
    Automaton, Key, Level, LevelError, Levels, LimitExceeded, Limits, Nfa, Nft, State, StateSet,
    Symbol, Transducer, Transition, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IteratorRandom;
use rand::{RngExt, SeedableRng};

use crate::{naive, nth_state, random};

const SEEDS: u64 = 100;

const A: Symbol = Symbol::new(0);
const B: Symbol = Symbol::new(1);
const C: Symbol = Symbol::new(2);

/// The letters of the random transducers and one more.
const LETTERS: [Symbol; 3] = [A, B, C];

/// A transducer whose runs start in the first state and end in the state `last`.
fn transducer<K: Key>(
    num_levels: usize,
    levels: &[u32],
    transitions: &[(u16, K, u16)],
    last: u16,
) -> Transducer<K> {
    let mut automaton = Automaton::with_states(levels.len());
    automaton
        .delta
        .extend(transitions.iter().copied().map(Transition::from));

    automaton.initial.insert(0);
    automaton.finals.insert(last);

    Transducer::new(automaton, self::levels(num_levels, levels)).unwrap()
}

/// Some of the states on level 0.
fn random_starts<K: Key>(rng: &mut Xoshiro256PlusPlus, nft: &Transducer<K>) -> StateSet {
    nft.states()
        .filter(|&state| nft.levels().level(state) == Level::ZERO && rng.random_bool(0.5))
        .collect()
}

fn transducers() -> impl Iterator<Item = Nft> {
    (1..4).flat_map(|num_levels| random::nfts(SEEDS, num_levels))
}

/// Checks that both read the same in two rounds through the levels. A third one would take long.
fn assert_same_words(left: &Nft, right: &Nft) {
    let words = |nft| naive::level_words(nft, &LETTERS, 2);
    assert_eq!(words(left), words(right));
}

fn automaton(transitions: &[(u16, u16)], initial: u16, last: u16) -> Nfa {
    let mut automaton = Nfa::new();

    for &(source, target) in transitions {
        automaton.delta.insert(source, 0_u32, target);
    }

    automaton.initial.insert(initial);
    automaton.finals.insert(last);

    automaton
}

fn levels(num_levels: usize, levels: &[u32]) -> Levels {
    Levels::new(num_levels, levels.iter().copied().map(Level::new))
}

#[test]
fn emptiness() {
    let mut num_empty = 0;

    for nft in transducers() {
        assert!(nft.states().map(State::index).eq(0..nft.num_states()));

        let mut trimmed = nft.clone();
        trimmed.trim();
        assert_eq!(nft.is_lang_empty(), trimmed.states().len() == 0);
        num_empty += usize::from(nft.is_lang_empty());
    }

    assert!((1..300).contains(&num_empty));
}

#[test]
fn bad_levels() {
    let error = |transitions: &[(u16, u16)], initial, last, levels| {
        Nft::new(automaton(transitions, initial, last), levels).unwrap_err()
    };

    let path = [(0, 1), (1, 2)];
    assert!(Nft::new(automaton(&path, 0, 2), levels(2, &[0, 1, 0])).is_ok());

    assert_eq!(error(&path, 0, 2, levels(0, &[])), LevelError::NoLevels);
    assert_eq!(
        Nft::new(Nfa::new(), levels(0, &[])).unwrap_err(),
        LevelError::NoLevels
    );

    for (found, message) in [
        (
            error(&path, 0, 2, levels(2, &[0, 1])),
            "the level vector has 2 entries for 3 states",
        ),
        (
            error(&path, 0, 2, levels(2, &[0, 1, 0, 0])),
            "the level vector has 4 entries for 3 states",
        ),
        (
            error(&path, 0, 2, levels(2, &[0, 2, 7])),
            "state 1 has level 2 outside [0, 2)",
        ),
        (
            error(&path, 1, 1, levels(2, &[0, 1, 0])),
            "initial state 1 has level 1, expected 0",
        ),
        (
            error(&path, 0, 1, levels(2, &[0, 1, 0])),
            "final state 1 has level 1, expected 0",
        ),
        (
            error(&[(0, 1), (1, 1)], 0, 0, levels(3, &[0, 1])),
            "the transition 1 -> 1 leads from level 1 to level 1; a transition out of an inner state must reach a \
             strictly higher level or level 0",
        ),
        (
            error(&[(0, 1), (1, 2)], 0, 0, levels(3, &[0, 2, 1])),
            "the transition 1 -> 2 leads from level 2 to level 1; a transition out of an inner state must reach a \
             strictly higher level or level 0",
        ),
    ] {
        assert_eq!(found.to_string(), message);
    }
}

/// A transducer that reads the same letter from all tapes.
fn letter_on_all_levels(num_levels: usize) -> Result<Nft, LevelError> {
    Nft::new(automaton(&[(0, 1)], 0, 1), levels(num_levels, &[0, 0]))
}

#[test]
fn most_levels() {
    let mut nft = letter_on_all_levels(Level::MAX_LEVELS).unwrap();
    let last = Level::new(u32::try_from(Level::MAX_LEVELS - 1).unwrap());

    let projection = nft.project_to([last]).unwrap();
    let words = projection.words_up_to(2).collect::<Vec<_>>();

    assert_eq!(words, [[Symbol::new(0)]]);

    // There would be a state on each level.
    let max_states = 1000;
    let limits = Limits::new().max_states(max_states);
    let unwound = nft.unwind_jumps_within(DontCare::Keep, &limits);
    assert_eq!(unwound, Err(LimitExceeded::States { max_states }));
}

// Elsewhere no number is above the limit.
#[cfg(target_pointer_width = "64")]
#[test]
fn too_many_levels() {
    let num_levels = Level::MAX_LEVELS + 1;
    let too_many = LevelError::TooMany { num_levels };
    let nfa = automaton(&[(0, 1)], 0, 1);

    for result in [
        letter_on_all_levels(num_levels),
        Nft::empty_word(num_levels),
        Nft::identity(LETTERS, num_levels),
        Nft::from_nfa(&nfa, num_levels, None),
        Nft::from_nfa(&nfa, num_levels, Some(Symbol::new(1))),
        Nft::from_interleaved(automaton(&[], 0, 0), num_levels),
    ] {
        assert_eq!(result.unwrap_err(), too_many);
    }

    assert_eq!(
        too_many.to_string(),
        "a transducer can have at most 4294967295 levels, not 4294967296"
    );
}

#[test]
fn too_many_levels_together() {
    let nft = letter_on_all_levels(Level::MAX_LEVELS).unwrap();
    let new_levels = [0, 1].map(Level::new);

    for new_levels in [&new_levels[..1], &new_levels] {
        let error = nft.with_inserted_levels(new_levels).unwrap_err();

        assert_matches!(error, LevelError::TooMany { .. });
    }

    // The composition has all levels of the first one and the other two of the second one.
    let other = letter_on_all_levels(3).unwrap();
    let common = [Level::ZERO];
    let mut composition = Composition::new(&common, &common);
    composition.keeps_levels = true;

    for (left, right) in [(&nft, &other), (&other, &nft), (&nft, &nft)] {
        let error = left.check_composition(right, composition).unwrap_err();

        assert_matches!(
            error,
            CompositionError::Level(LevelError::TooMany { .. }),
            "{error}"
        );
    }

    let num_levels = usize::MAX;
    let too_many = LevelError::TooMany { num_levels };

    for operands in [[num_levels, 2], [2, num_levels]] {
        let error = aligned_levels(operands, &common, &common).unwrap_err();
        assert_eq!(error, too_many.into());
    }

    let other = letter_on_all_levels(2).unwrap();
    composition.keeps_levels = false;
    assert_eq!(nft.check_composition(&other, composition), Ok(()));
}

#[test]
fn states_without_a_level() {
    let mut nft = letter_on_all_levels(2).unwrap();
    let num_states = nft.num_states();
    nft.automaton_mut().add_state();

    assert_eq!(
        nft.check_levels(),
        Err(LevelError::Count {
            num_entries: num_states,
            num_states: num_states + 1
        })
    );
}

/// Before each pair of common levels, the left transducer reads its other levels and then the right one does.
#[test]
fn steps_of_a_composition() -> Result<(), CompositionError> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);

    for _ in 0..500 {
        let num_levels = [(); 2].map(|()| rng.random_range(1..8));
        let num_common = rng.random_range(1..=num_levels[0].min(num_levels[1]));

        let common = num_levels.map(|num_levels| {
            let mut levels = (0..num_levels).sample(&mut rng, num_common);
            levels.sort_unstable();

            levels
        });

        let [left, right] = common.each_ref().map(|levels| {
            levels
                .iter()
                .copied()
                .map(Level::from_index)
                .collect::<Vec<_>>()
        });

        let mut expected = Vec::new();
        let mut next = [0, 0];
        let ends = iter::zip(common[0].iter().copied(), common[1].iter().copied());

        for (index, end) in ends.chain([(num_levels[0], num_levels[1])]).enumerate() {
            while next[0] < end.0 {
                expected.push((Operands::Left, next));
                next[0] += 1;
            }

            while next[1] < end.1 {
                expected.push((Operands::Right, next));
                next[1] += 1;
            }

            if index < num_common {
                expected.push((Operands::Both, next));
                next = next.map(|level| level + 1);
            }
        }

        let level = |side: usize, next: usize| {
            if next < num_levels[side] {
                Level::from_index(next)
            } else {
                Level::ZERO
            }
        };

        let steps = aligned_levels(num_levels, &left, &right)?;
        let expected = expected
            .into_iter()
            .map(|(readers, [left, right])| AlignedLevel {
                readers,
                left: level(0, left),
                right: level(1, right),
            });

        assert!(steps.into_iter().eq(expected));
    }

    Ok(())
}

#[test]
fn missing_targets() {
    let mut automaton = automaton(&[(0, 1)], 0, 1);
    let [source, target] = [1, 5].map(State::from);
    automaton.delta.post_mut(source).insert(0_u32, target);

    let error = LevelError::UnknownTarget { source, target };
    let result = Nft::new(automaton.clone(), levels(1, &[0, 0]));
    assert_eq!(result.unwrap_err(), error);
    let result = Nft::from_interleaved(automaton.clone(), 1);
    assert_eq!(result.unwrap_err(), error);

    // No run reaches the state.
    automaton.initial.clear();
    let result = Nft::from_interleaved(automaton, 1);
    assert_eq!(result.unwrap_err(), error);

    assert_eq!(
        error.to_string(),
        "a transition leads from state 1 to state 5, which does not exist"
    );
}

#[test]
fn initial_and_final_states() {
    let mut nft = Nft::new(Nfa::new(), levels(2, &[])).unwrap();
    let start = nft.add_state(Level::ZERO).unwrap();
    let inner = nft.add_state(1).unwrap();
    let unknown = InsertError::UnknownState {
        state: State::from(2),
    };

    assert_eq!(nft.insert_initial(start), Ok(true));
    assert_eq!(nft.insert_initial(start), Ok(false));
    assert_eq!(nft.insert_initial(2), Err(unknown.clone()));
    assert_eq!(
        nft.insert_initial(inner).unwrap_err().to_string(),
        "initial state 1 has level 1, expected 0"
    );

    assert_eq!(nft.insert_final(start), Ok(true));
    assert_eq!(nft.insert_final(start), Ok(false));
    assert_eq!(nft.insert_final(2), Err(unknown));
    assert_eq!(
        nft.insert_final(inner).unwrap_err().to_string(),
        "final state 1 has level 1, expected 0"
    );

    let mut expected = Nft::empty_word(2).unwrap();
    expected.add_state(1).unwrap();
    assert!(nft.is_identical(&expected));

    assert!(nft.remove_initial(start));
    assert!(!nft.remove_initial(start));
    assert!(!nft.remove_final(2));
    assert!(nft.is_lang_empty());

    assert!(nft.remove_final(start));
    assert!(!nft.remove_final(start));
    assert_eq!(nft.num_states(), 2);
}

#[test]
fn new_states() {
    let mut nft = Nft::new(Nfa::new(), levels(2, &[])).unwrap();
    assert_eq!(nft.add_state(1), Ok(State::from(0)));
    assert_eq!(nft.add_state(Level::ZERO), Ok(State::from(1)));

    assert_eq!(
        nft.add_state(2).unwrap_err().to_string(),
        "state 2 has level 2 outside [0, 2)"
    );

    assert_eq!(nft.num_states(), 2);
    assert_eq!(nft.levels(), &levels(2, &[1, 0]));
}

#[test]
fn parts() {
    for nft in transducers() {
        let (automaton, levels) = nft.clone().into_parts();
        assert_eq!(levels.len(), automaton.num_states());
        assert!(Nft::new(automaton, levels).unwrap().is_identical(&nft));
    }
}

#[test]
fn identical_transducers() {
    let nft = Nft::new(automaton(&[(0, 1)], 0, 0), levels(3, &[0, 1])).unwrap();
    assert!(nft.is_identical(&nft.clone()));

    for other in [
        Nft::new(automaton(&[(0, 1)], 0, 0), levels(3, &[0, 2])),
        Nft::new(automaton(&[(0, 1)], 0, 0), levels(2, &[0, 1])),
        Nft::new(automaton(&[(0, 1), (0, 0)], 0, 0), levels(3, &[0, 1])),
    ] {
        assert!(!nft.is_identical(&other.unwrap()));
    }
}

#[test]
fn automata_with_one_tape() {
    for seed in 0..SEEDS {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let nft = Nft::from(nfa.clone());
        assert!(nft.automaton().is_identical(&nfa));
        assert_eq!(
            nft.levels(),
            &Levels::new(1, nfa.states().map(|_| Level::ZERO))
        );
        assert_eq!(nft.check_levels(), Ok(()));
        assert!(!nft.has_jumps());
    }
}

#[test]
fn trimmed() {
    for nft in transducers() {
        let mut trimmed = nft.clone();
        let renaming = trimmed.trim();
        let mut coreachable = nft.clone();
        let coreachable_renaming = coreachable.trim_reachable();

        let mut expected = nft.automaton().clone();
        assert_eq!(renaming, expected.trim());
        assert!(trimmed.automaton().is_identical(&expected));

        // Trimming what stays in both cases leads to the same transducer.
        assert_eq!(
            coreachable_renaming.then(&coreachable.trim()).as_ref(),
            Some(&renaming)
        );
        assert!(coreachable.is_identical(&trimmed));

        assert_eq!(trimmed.levels().len(), trimmed.num_states());
        assert_eq!(trimmed.check_levels(), Ok(()));
        assert_same_words(&trimmed, &nft);

        for (old, new) in &renaming {
            assert_eq!(trimmed.levels().level(new), nft.levels().level(old));
        }
    }
}

#[test]
fn coreachable_states() {
    // The state 0 reaches the final state, no run reaches it, and the state 3 reaches nothing.
    let automaton = automaton(&[(0, 1), (1, 2), (2, 3)], 2, 2);
    let mut nft = Nft::new(automaton, levels(3, &[0, 1, 0, 2])).unwrap();
    let renaming = nft.trim_reachable();

    assert_eq!(renaming.num_new_states(), 3);
    assert_eq!(renaming.get(3), None);
    assert_eq!(nft.levels(), &levels(3, &[0, 1, 0]));
    assert_eq!(nft.automaton().delta.num_transitions(), 2);
}

#[test]
fn unified_states() {
    for nft in transducers() {
        let new = nth_state(nft.num_states());

        let mut initial = nft.clone();
        assert_eq!(initial.add_unified_initial(), new);
        assert_eq!(*initial.automaton().initial, [new]);

        let mut finals = nft.clone();
        assert_eq!(finals.add_unified_final(), new);
        assert_eq!(*finals.automaton().finals, [new]);

        for unified in [&initial, &finals] {
            assert_eq!(unified.levels().len(), nft.num_states() + 1);
            assert_eq!(unified.check_levels(), Ok(()));
            assert_same_words(unified, &nft);
        }

        // One state stays as it is, and so does none.
        let mut unified = nft.clone();
        unified.unify_initial();
        let has_several = nft.automaton().initial.len() > 1;
        assert!(unified.is_identical(if has_several { &initial } else { &nft }));

        let mut unified = nft.clone();
        unified.unify_final();
        let has_several = nft.automaton().finals.len() > 1;
        assert!(unified.is_identical(if has_several { &finals } else { &nft }));
    }
}

#[test]
fn identities() {
    for num_levels in 1..4 {
        let empty = Nft::empty_word(num_levels).unwrap();
        assert_eq!(
            naive::level_words(&empty, &LETTERS, 2),
            BTreeSet::from([Word::new()])
        );

        let identity = Nft::identity(LETTERS, num_levels).unwrap();
        assert_eq!(identity.check_levels(), Ok(()));
        assert!(!identity.has_jumps());

        let repeat = |word: &Word| {
            word.iter()
                .flat_map(|&symbol| iter::repeat_n(symbol, num_levels))
                .collect::<Word>()
        };

        let words = naive::all_words(&LETTERS, 2);
        assert_eq!(
            naive::level_words(&identity, &LETTERS, 2),
            words.iter().map(repeat).collect()
        );
    }

    let error = Nft::empty_word(0).unwrap_err();
    assert_eq!(error, LevelError::NoLevels);
    let error = Nft::identity(LETTERS, 0).unwrap_err();
    assert_eq!(error, LevelError::NoLevels);
}

/// What `from_nfa` should read, given the symbols that the runs of the automaton read.
fn on_all_levels(
    words: &BTreeSet<Word>,
    num_levels: usize,
    next_symbol: Option<Symbol>,
) -> BTreeSet<Word> {
    let row = |symbol: Symbol| {
        let next_symbol = next_symbol.unwrap_or(symbol);
        iter::once(symbol).chain(iter::repeat_n(next_symbol, num_levels - 1))
    };

    words
        .iter()
        .map(|word| word.iter().copied().flat_map(row).collect())
        .collect()
}

#[test]
fn automata_on_the_first_tape() {
    for seed in 0..100 {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));
        let mut nfa = naive::with_epsilon(&nfa);

        // The last state can be one without transitions.
        if seed % 2 == 0 {
            nfa.finals.insert(nth_state(nfa.num_states()));
        }

        let words = naive::level_words(&Nft::from(nfa.clone()), &LETTERS, 2);

        for num_levels in 1..4 {
            for next_symbol in [None, Some(C), Some(Symbol::EPSILON)] {
                let expected = on_all_levels(&words, num_levels, next_symbol);

                let nft = Nft::from_nfa(&nfa, num_levels, next_symbol).unwrap();

                assert_eq!(nft.check_levels(), Ok(()));
                assert_eq!(nft.automaton().initial, nfa.initial);
                assert_eq!(nft.automaton().finals, nfa.finals);
                assert_eq!(naive::level_words(&nft, &LETTERS, 2), expected);

                // With jumps, a state needs at most one new state for each of its symbols.
                let moves = nfa.delta.transitions().map(|t| (t.source, t.symbol));
                let max_new = match next_symbol {
                    Some(_) if num_levels > 1 => moves.collect::<BTreeSet<_>>().len(),
                    _ => 0,
                };

                assert!(nft.num_states() <= nfa.num_states() + max_new);
            }
        }
    }

    let error = Nft::from_nfa(&Nfa::new(), 0, None).unwrap_err();
    assert_eq!(error, LevelError::NoLevels);
}

/// The levels on which runs enter each state.
fn entered_levels(nfa: &Nfa, num_levels: usize) -> BTreeSet<(State, usize)> {
    let mut entered = nfa
        .initial
        .iter()
        .map(|&state| (state, 0))
        .collect::<BTreeSet<_>>();

    loop {
        let next = nfa
            .delta
            .transitions()
            .flat_map(|t| (0..num_levels).map(move |level| (t, level)))
            .filter(|(t, level)| entered.contains(&(t.source, *level)))
            .map(|(t, level)| (t.target, (level + 1) % num_levels))
            .collect::<Vec<_>>();

        let len = entered.len();
        entered.extend(next);

        if entered.len() == len {
            return entered;
        }
    }
}

#[test]
fn interleaved_automata() {
    let mut num_valid = 0;

    for seed in 0..1000 {
        let nfa = random::nfa(&mut Xoshiro256PlusPlus::seed_from_u64(seed));

        for num_levels in 1..4 {
            let entered = entered_levels(&nfa, num_levels);
            let states = entered.iter().map(|&(state, _)| state);
            let has_levels = states.collect::<BTreeSet<_>>().len() == entered.len();
            let ends_at_zero = entered
                .iter()
                .all(|&(state, level)| level == 0 || !nfa.finals.contains(state));

            match Nft::from_interleaved(nfa.clone(), num_levels) {
                Ok(nft) => {
                    assert!(has_levels && ends_at_zero);
                    assert!(nft.automaton().is_identical(&nfa));
                    assert!(!nft.has_jumps() || num_levels > 1);
                    num_valid += usize::from(num_levels > 1);

                    for &(state, level) in &entered {
                        assert_eq!(nft.levels().level(state).index(), level);
                    }
                }
                Err(LevelError::Ambiguous { .. }) => assert!(!has_levels),
                Err(_) => assert!(has_levels && !ends_at_zero),
            }
        }
    }

    assert!((200..1800).contains(&num_valid), "{num_valid}");

    assert_matches!(
        Nft::from_interleaved(Nfa::new(), 0).unwrap_err(),
        LevelError::NoLevels
    );
}

/// Without jumps, the levels of the states on runs follow from the transitions.
#[test]
fn interleaved_transducers() {
    for mut nft in inclusion::transducers(300) {
        nft.unwind_jumps(DontCare::Keep);
        nft.trim();
        let num_levels = nft.levels().num_levels();
        let again = Nft::from_interleaved(nft.automaton().clone(), num_levels).unwrap();
        assert!(again.is_identical(&nft));
    }
}

#[test]
fn one_letter() {
    let letter = Symbol::new(7);

    for nft in transducers() {
        for kept in 0..4 {
            let is_kept = |level: Level| level.index() == kept;
            let one_letter = nft.one_letter_transducer(letter, is_kept);

            let expected = nft
                .automaton()
                .delta
                .transitions()
                .map(|t| {
                    let stays = is_kept(nft.levels().level(t.source)) || t.symbol.is_epsilon();
                    Transition::new(t.source, if stays { t.symbol } else { letter }, t.target)
                })
                .collect::<BTreeSet<_>>();

            let delta = &one_letter.automaton().delta;
            assert!(delta.transitions().eq(expected));
            assert_eq!(one_letter.automaton().initial, nft.automaton().initial);
            assert_eq!(one_letter.automaton().finals, nft.automaton().finals);
            assert_eq!(one_letter.levels(), nft.levels());
        }
    }
}

#[test]
fn letters_that_become_epsilon() {
    let [p, q, r] = [0, 1, 2].map(State::from);
    let mut nfa = Nfa::new();
    nfa.delta.insert(p, A, r);
    nfa.delta.insert(p, Symbol::EPSILON, q);
    let nft = Nft::new(nfa, Levels::new(1, [Level::ZERO; 3])).unwrap();

    let one_letter = nft.one_letter_transducer(Symbol::EPSILON, |_| false);
    let post = &one_letter.automaton().delta[p];
    assert_eq!(post.targets(Symbol::EPSILON), [q, r]);
    assert_eq!(post.num_transitions(), 2);
}

#[test]
fn levels_by_distance() {
    let error = |transitions, num_levels| {
        Nft::from_interleaved(automaton(transitions, 0, 1), num_levels).unwrap_err()
    };

    let path = [(0, 2), (2, 1)];
    assert!(Nft::from_interleaved(automaton(&path, 0, 1), 2).is_ok());
    assert_eq!(error(&path, 0), LevelError::NoLevels);

    let final_state = LevelError::Final {
        state: State::from(1),
        level: Level::new(2),
    };
    assert_eq!(error(&path, 3), final_state);

    let ambiguous = error(&[(0, 2), (2, 1), (0, 1)], 2);
    assert_eq!(
        ambiguous,
        LevelError::Ambiguous {
            state: State::from(1)
        }
    );
    assert_eq!(
        ambiguous.to_string(),
        "state 1 is reached on more than one level"
    );

    // The state in the middle is also an initial one.
    let mut two_starts = automaton(&path, 0, 1);
    two_starts.initial.insert(2);
    let error = Nft::from_interleaved(two_starts, 2).unwrap_err();
    assert_eq!(
        error,
        LevelError::Ambiguous {
            state: State::from(2)
        }
    );
}

/// A symbol that connects transducers and is not among the letters.
const EPSILON: Symbol = Symbol::new(9);

fn pairs() -> impl Iterator<Item = [Nft; 2]> {
    (1..4).flat_map(|num_levels| {
        (0..100).map(move |seed| {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
            [(); 2].map(|()| random::nft(&mut rng, num_levels))
        })
    })
}

fn short_words(nft: &Nft, max_rows: usize) -> BTreeSet<Word> {
    naive::level_words(nft, &LETTERS[..2], max_rows)
}

/// The words `left + middle + right` with at most `max_len` symbols.
fn joined(
    left: &BTreeSet<Word>,
    middle: &[Symbol],
    right: &BTreeSet<Word>,
    max_len: usize,
) -> BTreeSet<Word> {
    left.iter()
        .flat_map(|left| {
            right
                .iter()
                .map(move |right| [left.as_slice(), middle, right].concat())
        })
        .filter(|word| word.len() <= max_len)
        .collect()
}

#[test]
fn united() {
    for [left, right] in pairs() {
        let union = left.union(&right).unwrap();
        let mut united = left.clone();
        united.unite(right.clone()).unwrap();
        assert!(union.is_identical(&united));
        assert_eq!(united.check_levels(), Ok(()));
        assert_eq!(united.levels().len(), united.num_states());

        let expected = &short_words(&left, 2) | &short_words(&right, 2);
        assert_eq!(short_words(&united, 2), expected);
    }
}

#[test]
fn concatenated() {
    for [left, right] in pairs() {
        let num_levels = left.levels().num_levels();
        let num_states = left.num_states();

        let mut joint = left.clone();
        joint.append(right.clone()).unwrap();
        assert!(left.concat(&right).unwrap().is_identical(&joint));
        assert_eq!(joint.num_states(), num_states + right.num_states());

        let expected = joined(
            &short_words(&left, 2),
            &[],
            &short_words(&right, 2),
            2 * num_levels,
        );
        assert_eq!(short_words(&joint, 2), expected);

        let mut connected = left.clone();
        connected.append_over(right.clone(), EPSILON).unwrap();
        let concatenation = left.concat_over(&right, EPSILON).unwrap();
        assert!(concatenation.is_identical(&connected));

        let num_new = if right.automaton().initial.is_empty() {
            0
        } else {
            left.automaton().finals.len() * (num_levels - 1)
        };

        assert_eq!(connected.num_states(), joint.num_states() + num_new);

        let middle = vec![EPSILON; num_levels];
        let expected = joined(
            &short_words(&left, 2),
            &middle,
            &short_words(&right, 2),
            2 * num_levels,
        );
        assert_eq!(short_words(&connected, 2), expected);

        for result in [&joint, &connected] {
            assert_eq!(result.check_levels(), Ok(()));
            assert_eq!(result.levels().len(), result.num_states());

            for state in right.automaton().states() {
                let shifted = nth_state(num_states + state.index());
                assert_eq!(result.levels().level(shifted), right.levels().level(state));
            }
        }
    }
}

#[test]
fn powers() {
    for [nft, _] in pairs() {
        let num_levels = nft.levels().num_levels();
        let mut expected = BTreeSet::from([Word::new()]);

        for exponent in 0..5 {
            let power = nft.clone().power(exponent);
            assert_eq!(power.check_levels(), Ok(()));
            assert_eq!(power.levels().num_levels(), num_levels);
            assert_eq!(power.levels().len(), power.num_states());
            assert_eq!(short_words(&power, 2), expected);

            expected = joined(&expected, &[], &short_words(&nft, 2), 2 * num_levels);
        }
    }
}

/// Whether symbols `epsilon` lead from a state on level 0 to another one or to itself.
fn has_run(nft: &Nft, epsilon: Symbol) -> bool {
    let is_zero = |state: &State| nft.levels().level(*state) == Level::ZERO;
    let zeros = nft.automaton().states().filter(is_zero);
    let first = naive::step(nft.automaton(), &zeros.collect(), epsilon);

    naive::closure(nft.automaton(), first, &[epsilon])
        .iter()
        .any(is_zero)
}

#[test]
fn runs_over_epsilon() {
    let mut num_runs = 0;

    for [nft, _] in pairs() {
        for epsilon in [A, Symbol::EPSILON, EPSILON] {
            assert_eq!(nft.can_read_only(epsilon), has_run(&nft, epsilon));
            num_runs += usize::from(nft.can_read_only(epsilon));
        }
    }

    assert!((100..500).contains(&num_runs), "{num_runs}");
}

#[test]
fn different_numbers_of_levels() {
    let [two, three] = [2, 3].map(|num_levels| {
        let levels = Levels::new(num_levels, [Level::ZERO]);
        Nft::new(Nfa::universal([A]), levels).unwrap()
    });

    let error = LevelError::Mismatch { left: 2, right: 3 };
    assert_eq!(two.union(&three).unwrap_err(), error);
    assert_eq!(two.concat(&three).unwrap_err(), error);
    assert_eq!(two.concat_over(&three, EPSILON).unwrap_err(), error);

    let error = Err(error);
    let mut nft = two.clone();
    assert_eq!(nft.unite(three.clone()), error);
    assert_eq!(nft.append(three.clone()), error);
    assert_eq!(nft.append_over(three, EPSILON), error);
    assert!(nft.is_identical(&two));
}
