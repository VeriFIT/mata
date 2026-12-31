//! Words, transitions and identities that are added to transducers, against paths that are added one by one.

use std::assert_matches;

use mata_core::alphabet::Numbers;
use mata_core::nfa::EmptyWord;
use mata_core::nft::InsertError;
use mata_core::{
    Alphabet, AlphabetError, Level, LevelError, Levels, Nfa, Nft, State, StateSet, Symbol, Word,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use super::{A, B};
use crate::{nth_state, random};

const SEEDS: u64 = 1000;
const SYMBOLS: [Symbol; 4] = [A, B, Symbol::EPSILON, Symbol::DONT_CARE];

/// The parts of a transducer, to which paths are added without any checks.
struct Parts {
    automaton: Nfa,
    levels: Vec<Level>,
    num_levels: usize,
}

impl Parts {
    fn new(nft: &Nft) -> Parts {
        let (automaton, levels) = nft.clone().into_parts();

        Parts {
            automaton,
            levels: levels.to_vec(),
            num_levels: levels.num_levels(),
        }
    }

    fn add_state(&mut self, level: usize) -> State {
        self.levels.push(Level::from_index(level % self.num_levels));
        self.automaton.add_state()
    }

    /// Adds a transition for each symbol, each from the level after the previous one.
    fn add_path(&mut self, source: State, symbols: &[Symbol], target: State) {
        let level = self.levels[source].index();
        let mut states = vec![source];

        for index in 1..symbols.len() {
            states.push(self.add_state(level + index));
        }

        states.push(target);

        for (&[source, target], &symbol) in states.array_windows().zip(symbols) {
            self.automaton.delta.insert(source, symbol, target);
        }
    }

    fn build(self) -> Result<Nft, LevelError> {
        Nft::new(self.automaton, Levels::new(self.num_levels, self.levels))
    }
}

/// Where a transition leads. A new state is described only by its level and what follows it.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Old(State),
    New(Level, Vec<(Symbol, Place)>),
}

/// The transitions of `state`, where the states from the number `num_old` on are new.
fn places_after(nft: &Nft, state: State, num_old: usize) -> Vec<(Symbol, Place)> {
    let place = |target: State| {
        if target.index() < num_old {
            Place::Old(target)
        } else {
            Place::New(
                nft.levels().level(target),
                places_after(nft, target, num_old),
            )
        }
    };

    let moves = nft.automaton().delta[state].moves();
    let mut places = moves
        .map(|(symbol, target)| (symbol, place(target)))
        .collect::<Vec<_>>();

    places.sort_unstable();

    places
}

/// Checks that the transducers differ at most in the order of their states after the first `num_old` ones.
#[track_caller]
pub(super) fn assert_same_paths(found: &Nft, expected: &Nft, num_old: usize) {
    let [found_size, expected_size] =
        [found, expected].map(|nft| (nft.num_states(), nft.automaton().delta.num_transitions()));

    assert_eq!(found_size, expected_size);
    assert_eq!(found.check_levels(), Ok(()));
    assert_eq!(found.automaton().initial, expected.automaton().initial);
    assert_eq!(found.automaton().finals, expected.automaton().finals);

    for state in (0..num_old).map(nth_state) {
        assert_eq!(found.levels().level(state), expected.levels().level(state));

        let [found, expected] = [found, expected].map(|nft| places_after(nft, state, num_old));
        assert_eq!(found, expected);
    }
}

/// Whether `end` is a new state after which nothing follows.
fn is_new_end(nft: &Nft, end: State, num_old: usize) -> bool {
    end.index() >= num_old && nft.automaton().delta[end].is_empty()
}

/// A transducer with one of its states.
fn random_place(rng: &mut Xoshiro256PlusPlus) -> Option<(Nft, State)> {
    let num_levels = rng.random_range(1..5);
    let nft = random::nft(rng, num_levels);
    let states = nft.automaton().states().collect::<Vec<_>>();
    let state = *states.choose(rng)?;

    Some((nft, state))
}

/// A state on the level of `state`, or none.
fn random_target(rng: &mut Xoshiro256PlusPlus, nft: &Nft, state: State) -> Option<State> {
    let level = nft.levels().level(state);
    let states = nft
        .automaton()
        .states()
        .filter(|&other| nft.levels().level(other) == level)
        .collect::<Vec<_>>();

    rng.random::<bool>().then(|| *states.choose(rng).unwrap())
}

#[test]
fn words() {
    let mut num_inserted = 0;
    let mut num_refused = 0;

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, source)) = random_place(&mut rng) else {
            continue;
        };

        let word = random::word(&mut rng, &SYMBOLS, 6);
        let target = random_target(&mut rng, &nft, source);
        let level = nft.levels().level(source);
        let num_before = nft.automaton().delta.num_transitions();
        let mut inserted = nft.clone();
        let result = match target {
            Some(target) => inserted.insert_word(source, &word, target).map(|()| target),
            None => inserted.add_word(source, &word),
        };

        let delta = &inserted.automaton().delta;
        assert_eq!(delta.num_transitions(), delta.transitions().count());
        assert!(delta.num_transitions() >= num_before);

        if word.is_empty() {
            assert_eq!(result, Err(InsertError::EmptyWord(EmptyWord)));
            assert!(inserted.is_identical(&nft));

            continue;
        }

        let mut parts = Parts::new(&nft);
        let end = target.unwrap_or_else(|| parts.add_state(level.index()));
        parts.add_path(source, &word, end);

        if let Ok(expected) = parts.build() {
            let end = result.unwrap();
            assert!(target.is_some() || is_new_end(&inserted, end, nft.num_states()));
            assert_same_paths(&inserted, &expected, nft.num_states());
            num_inserted += 1;
        } else {
            let length = word.len();
            assert_eq!(result, Err(InsertError::WordLength { length, level }));
            assert!(inserted.is_identical(&nft));
            num_refused += 1;
        }
    }

    assert!(num_inserted > 300 && num_refused > 100);
}

#[test]
fn transitions() {
    let mut num_inserted = 0;
    let mut num_refused = [0; 2];

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, source)) = random_place(&mut rng) else {
            continue;
        };

        let states = nft.states().collect::<Vec<_>>();
        let target = *states.choose(&mut rng).unwrap();
        let word = random::word(&mut rng, &SYMBOLS, 4);
        let [level, end] = [source, target].map(|state| nft.levels().level(state).index());
        let num_levels = nft.levels().num_levels();
        let end = if end == 0 { num_levels } else { end };

        let mut inserted = nft.clone();
        let result = inserted.insert_transition(source, &word, target);

        if end <= level {
            let error = result.unwrap_err();
            assert_matches!(error, InsertError::Level(LevelError::Transition { .. }));
            assert!(inserted.is_identical(&nft));
            num_refused[1] += 1;
        } else if word.is_empty() || word.len() > end - level {
            let error = InsertError::SymbolCount {
                num_symbols: word.len(),
                num_levels: end - level,
            };

            assert_eq!(result, Err(error));
            assert!(inserted.is_identical(&nft));
            num_refused[0] += 1;
        } else {
            let mut parts = Parts::new(&nft);
            parts.add_path(source, &word, target);
            assert_eq!(result, Ok(()));
            assert_same_paths(&inserted, &parts.build().unwrap(), nft.num_states());
            num_inserted += 1;
        }
    }

    assert!(num_inserted > 200, "{num_inserted}");
    assert!(num_refused.iter().all(|&num| num > 50), "{num_refused:?}");
}

#[test]
fn words_by_levels() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, source)) = random_place(&mut rng) else {
            continue;
        };

        let num_levels = nft.levels().num_levels();
        let first = nft.levels().level(source).index();
        let words = (0..num_levels)
            .map(|_| random::word(&mut rng, &SYMBOLS, 2))
            .collect::<Vec<_>>();

        let target = random_target(&mut rng, &nft, source);
        let mut inserted = nft.clone();

        let result = match target {
            Some(target) => inserted
                .insert_words(source, &words, target)
                .map(|()| target),
            None => inserted.add_words(source, &words),
        };

        let num_rows = words.iter().map(Word::len).max().unwrap();

        if num_rows == 0 && num_levels == 1 {
            assert_eq!(result, Err(InsertError::EmptyWord(EmptyWord)));
            continue;
        }

        // The runs take a symbol from each level in turns, so the words are the columns.
        let mut symbols = Vec::new();

        for row in 0..num_rows {
            for level in (first..num_levels).chain(0..first) {
                let symbol = words[level].get(row).copied();
                symbols.push(symbol.unwrap_or(Symbol::EPSILON));
            }
        }

        if num_rows == 0 {
            let len = if first == 0 { 2 } else { num_levels };
            symbols = vec![Symbol::EPSILON; len];
        }

        let mut parts = Parts::new(&nft);
        let end = target.unwrap_or_else(|| parts.add_state(first));
        parts.add_path(source, &symbols, end);
        let end = result.unwrap();
        assert!(target.is_some() || is_new_end(&inserted, end, nft.num_states()));
        assert_same_paths(&inserted, &parts.build().unwrap(), nft.num_states());
    }
}

#[test]
fn identities() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, state)) = random_place(&mut rng) else {
            continue;
        };

        let symbols = random::word(&mut rng, &SYMBOLS, 3);
        let num_levels = nft.levels().num_levels();

        // From another level, a jump would have to pass over the last one.
        let num_steps = match nft.levels().level(state) {
            Level::ZERO => 1,
            _ => num_levels,
        };

        let mut parts = Parts::new(&nft);

        for &symbol in &symbols {
            parts.add_path(state, &vec![symbol; num_steps], state);
        }

        let mut inserted = nft.clone();
        inserted.insert_identity(state, &symbols).unwrap();
        assert_same_paths(&inserted, &parts.build().unwrap(), nft.num_states());
    }
}

#[test]
fn transitions_of_a_length() {
    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, source)) = random_place(&mut rng) else {
            continue;
        };

        let num_levels = nft.levels().num_levels();
        let level = nft.levels().level(source);
        let symbol = *SYMBOLS.choose(&mut rng).unwrap();
        let length = rng.random_range(0..=num_levels);

        let mut inserted = nft.clone();
        let result = inserted.add_transition_of_length(source, symbol, length);

        if level.index() + length > num_levels {
            let error = InsertError::TooLong {
                length,
                level,
                num_levels,
            };
            assert_eq!(result, Err(error));
            assert!(inserted.is_identical(&nft));

            continue;
        }

        let mut parts = Parts::new(&nft);
        let mut end = source;

        if length > 0 {
            end = parts.add_state(level.index() + length);
            parts.add_path(source, &[symbol], end);
        }

        assert_eq!(result, Ok(end));
        assert!(inserted.is_identical(&parts.build().unwrap()));
    }
}

#[test]
fn transitions_to_several_states() {
    let mut num_refused = 0;

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let Some((nft, source)) = random_place(&mut rng) else {
            continue;
        };

        let symbol = *SYMBOLS.choose(&mut rng).unwrap();
        let targets = (0..rng.random_range(1..4))
            .map(|_| random::state(&mut rng, nft.num_states()))
            .collect::<Vec<_>>();

        let level = nft.levels().level(source);
        let target_level = nft.levels().level(targets[0]);
        let is_shared = targets
            .iter()
            .all(|&target| nft.levels().level(target) == target_level);

        let mut inserted = nft.clone();
        let result = inserted.insert_transitions(source, symbol, &targets);

        if !is_shared || !level.can_lead_to(target_level) {
            let is_expected = match result.unwrap_err() {
                InsertError::DifferentLevels => !is_shared,
                InsertError::Level(LevelError::Transition { .. }) => is_shared,
                _ => false,
            };

            assert!(is_expected && inserted.is_identical(&nft));
            num_refused += 1;

            continue;
        }

        let mut parts = Parts::new(&nft);

        for &target in &targets {
            parts.add_path(source, &[symbol], target);
        }

        assert_eq!(result, Ok(()));
        assert!(inserted.is_identical(&parts.build().unwrap()));
    }

    assert!(num_refused > 100);
}

#[test]
fn named_transitions() {
    let mut alphabets = [["a", "b", "c"], ["a", "c", "b"], ["a", "b", "c"]]
        .map(|names| Alphabet::from_names(names).unwrap());

    for seed in 0..SEEDS {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let nft = random::nft(&mut rng, 3);
        if nft.num_states() == 0 {
            continue;
        }

        let [source, target] = [(); 2].map(|()| random::state(&mut rng, nft.num_states()));
        let [level, target_level] = [source, target].map(|state| nft.levels().level(state));
        let name = *["a", "b"].choose(&mut rng).unwrap();
        let mut inserted = nft.clone();
        let result = inserted.insert_named_transition(source, name, target, &mut alphabets[..]);

        if !level.can_lead_to(target_level) {
            assert_matches!(
                result,
                Err(InsertError::Level(LevelError::Transition { .. }))
            );
            assert!(inserted.is_identical(&nft));

            continue;
        }

        let end = match target_level {
            Level::ZERO => 3,
            level => level.index(),
        };

        let symbols = if name == "a" { [0; 3] } else { [1, 2, 1] };
        let symbols = &symbols.map(Symbol::new)[level.index()..end];
        let is_jump = symbols.iter().all(|symbol| *symbol == symbols[0]);
        let mut parts = Parts::new(&nft);
        parts.add_path(
            source,
            if is_jump { &symbols[..1] } else { symbols },
            target,
        );
        assert_eq!(result, Ok(()));
        assert!(inserted.is_identical(&parts.build().unwrap()));
    }

    let mut nft = Nft::empty_word(3).unwrap();
    let state = State::from(0);
    let error = nft.insert_named_transition(state, "d", state, &mut Numbers);
    assert_matches!(error, Err(InsertError::Alphabet(_)));

    let error = nft.insert_named_transition(state, "a", state, &mut alphabets[..2]);
    let level = Level::new(2);
    assert_eq!(error, Err(AlphabetError::MissingLevel { level }.into()));
    assert!(nft.is_identical(&Nft::empty_word(3).unwrap()));
}

#[test]
fn unknown_states() {
    let nft = Nft::empty_word(2).unwrap();
    let [known, unknown] = [0, 1].map(State::from);
    let error = InsertError::UnknownState {
        state: State::from(1),
    };
    let mut inserted = nft.clone();

    for (source, target) in [(unknown, known), (known, unknown)] {
        let result = inserted.insert_word(source, [A], target);
        assert_eq!(result, Err(error.clone()));
        let result = inserted.insert_transition(source, [A], target);
        assert_eq!(result, Err(error.clone()));
        let result = inserted.insert_words(source, [[A], [A]], target);
        assert_eq!(result, Err(error.clone()));
        let result = inserted.insert_transitions(source, A, [target]);
        assert_eq!(result, Err(error.clone()));
        let mut alphabet = Alphabet::from_names(["a"]).unwrap();
        let result = inserted.insert_named_transition(source, "a", target, &mut alphabet);
        assert_eq!(result, Err(error.clone()));
    }

    let result = inserted.insert_identity(unknown, [A]);
    assert_eq!(result, Err(error.clone()));
    let result = inserted.add_transition_of_length(unknown, A, 0);
    assert_eq!(result, Err(error.clone()));
    let result = inserted.add_word(unknown, [A]);
    assert_eq!(result, Err(error.clone()));
    let result = inserted.add_words(unknown, [[A], [A]]);
    assert_eq!(result, Err(error));

    let result = inserted.insert_transitions(known, A, &StateSet::default());
    assert_eq!(result, Err(InsertError::NoTarget));
    assert!(inserted.is_identical(&nft));
}

#[test]
fn other_errors() {
    let mut nft = Nft::empty_word(3).unwrap();
    let start = State::from(0);
    let inner = nft.add_state(1).unwrap();

    assert_eq!(
        nft.insert_word(start, [A], inner),
        Err(InsertError::DifferentLevels)
    );

    for (words, num_words) in [(vec![[A]; 2], 2), (vec![[A]; 4], 4), (vec![], 0)] {
        let error = InsertError::WordCount {
            num_words,
            num_levels: 3,
        };
        assert_eq!(nft.add_words(start, &words), Err(error));
    }

    for (error, message) in [
        (
            nft.add_word(start, b"").unwrap_err(),
            "insert_word: the word is empty",
        ),
        (
            nft.add_word(inner, [A]).unwrap_err(),
            "a word of length 1 does not lead back to level 1",
        ),
        (
            nft.add_transition_of_length(inner, A, 3).unwrap_err(),
            "a transition of length 3 from level 1 passes over the last of 3 levels",
        ),
        (
            InsertError::UnknownState {
                state: State::from(7),
            },
            "there is no state 7",
        ),
        (
            InsertError::WordCount {
                num_words: 1,
                num_levels: 2,
            },
            "there are 1 words for 2 levels",
        ),
    ] {
        assert_eq!(error.to_string(), message);
    }
}
