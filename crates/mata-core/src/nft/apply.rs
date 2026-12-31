//! The words that a transducer relates to a given one.
//!
//! A run is at a pair of a state and a position in the word. The pairs from which it can still be accepted are found
//! from the end of the word, as one bit each. The result has the other tape of the runs through these pairs.

use std::mem;

use mata_types::collections::bits::{self, WORD_BITS};
use mata_types::ids::OptionalState;

use super::{Levels, Nft};
use crate::delta::{Entry, Post};
use crate::{Delta, Level, Nfa, SparseSet, State, Symbol};

/// The least length of a word for a search of its own.
const MIN_LEN: usize = 4096;

/// With fewer pairs of a state and a position in the word, reverting the transitions does not pay.
const MIN_PLACES: usize = 1 << 21;

/// The bits for all pairs of a state and a position in the word take less than 64 MiB.
const MAX_PLACES: usize = 1 << 29;

/// The states at one position of the word and their numbers in the result.
struct Row {
    states: Vec<State>,
    /// The number for each state that is here.
    numbers: Vec<OptionalState>,
}

impl Row {
    fn new(num_states: usize) -> Row {
        Row {
            states: Vec::new(),
            numbers: vec![OptionalState::NONE; num_states],
        }
    }

    /// The state of the result for a state, a new one after those of `posts` if there is none.
    #[inline]
    fn state_of(&mut self, state: State, posts: &mut Vec<Post>) -> State {
        if let Some(number) = self.numbers[state].get() {
            return number;
        }

        let number = State::from_index(posts.len());
        self.numbers[state] = number.into();
        posts.push(Post::new());
        self.states.push(state);

        number
    }

    fn clear(&mut self) {
        for state in self.states.drain(..) {
            self.numbers[state] = OptionalState::NONE;
        }
    }
}

/// A transducer that reads a word from one of its two tapes.
struct Reader<'a> {
    nft: &'a Nft,
    word: &'a [Symbol],
    /// The level that reads the word.
    level: Level,
}

impl Reader<'_> {
    /// The transducer for the words that the other tape can have.
    fn image(&self) -> Nft {
        self.runs(&self.live())
    }

    /// A bit for each pair of a position in the word and a state, set if an accepting run can go on from there. The
    /// states of one position lie together.
    fn live(&self) -> Vec<u64> {
        let num_states = self.nft.num_states();
        let num_places = (self.word.len() + 1) * num_states;
        let reverted = self.nft.automaton.delta.reverted(num_states);
        let mut live = vec![0; num_places.div_ceil(WORD_BITS)];

        let mut mark = |position: usize, state: State, states: &mut Vec<State>| {
            let place = position * num_states + state.index();

            if bits::insert(&mut live, place) {
                states.push(state);
            }
        };

        let mut states = Vec::new();
        let mut states_before = Vec::new();

        for &state in &self.nft.automaton.finals {
            mark(self.word.len(), state, &mut states);
        }

        for position in (0..=self.word.len()).rev() {
            let mut num_done = 0;

            while let Some(&state) = states.get(num_done) {
                num_done += 1;
                let post = &reverted[state];

                if self.nft.levels.level(state) == self.level {
                    for entry in post {
                        for &source in entry.targets() {
                            mark(position, source, &mut states);
                        }
                    }
                } else {
                    if position > 0 {
                        for &source in post.targets(self.word[position - 1]) {
                            mark(position - 1, source, &mut states_before);
                        }
                    }

                    for &source in post.epsilon_targets() {
                        mark(position, source, &mut states);
                    }
                }
            }

            states.clear();
            mem::swap(&mut states, &mut states_before);

            if states.is_empty() {
                break;
            }
        }

        live
    }

    /// The transducer of the runs that stay in the `live` pairs.
    fn runs(&self, live: &[u64]) -> Nft {
        let nft = self.nft;
        let num_states = nft.num_states();
        let is_live = |position: usize, state: State| {
            bits::is_set(live, position * num_states + state.index())
        };

        let mut posts = Vec::new();
        let mut initial = SparseSet::new();
        let mut finals = SparseSet::new();
        let mut row = Row::new(num_states);
        let mut next_row = Row::new(num_states);
        let mut new_post = Post::new();
        let mut targets = Vec::new();
        let mut position = 0;

        for &state in &nft.automaton.initial {
            if is_live(0, state) {
                initial.insert(row.state_of(state, &mut posts));
            }
        }

        while !row.states.is_empty() {
            let mut num_done = 0;

            while let Some(&state) = row.states.get(num_done) {
                num_done += 1;
                let number = row.state_of(state, &mut posts);
                let post = &nft.automaton.delta[state];

                if position == self.word.len() && nft.automaton.finals.contains(state) {
                    finals.insert(number);
                }

                if nft.levels.level(state) == self.level {
                    if let Some(&symbol) = self.word.get(position) {
                        for &target in post.targets(symbol) {
                            if is_live(position + 1, target) {
                                targets.push(next_row.state_of(target, &mut posts));
                            }
                        }
                    }

                    for &target in post.epsilon_targets() {
                        if is_live(position, target) {
                            targets.push(row.state_of(target, &mut posts));
                        }
                    }

                    push_entry(&mut new_post, Symbol::EPSILON, &mut targets);
                } else {
                    for entry in post {
                        for &target in entry.targets() {
                            if is_live(position, target) {
                                targets.push(row.state_of(target, &mut posts));
                            }
                        }

                        push_entry(&mut new_post, entry.key(), &mut targets);
                    }
                }

                posts[number].append_all(&mut new_post);
            }

            row.clear();
            mem::swap(&mut row, &mut next_row);
            position += 1;
        }

        let levels = Levels::all_zero(1, posts.len());

        Nft {
            automaton: Nfa {
                delta: Delta::from_posts(posts),
                initial,
                finals,
            },
            levels,
        }
    }
}

impl Nft {
    /// A transducer with one tape for the words that this one with two tapes relates to a long `word` on the tape
    /// `level`.
    ///
    /// It has the transitions of all accepting runs, with [`EPSILON`](Symbol::EPSILON) where they read `word`. There is
    /// no result if a composition with an automaton for the word is the better way. This is so for short words and if
    /// there are jumps other than under `EPSILON`, transitions under [`DONT_CARE`](Symbol::DONT_CARE), or one of these
    /// two symbols in the word.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[doc(hidden)]
    #[must_use]
    pub fn apply_long_word(&self, word: &[Symbol], level: Level) -> Option<Nft> {
        let reader = Reader {
            nft: self,
            word,
            level,
        };

        self.can_apply(word, level).then(|| reader.image())
    }

    fn can_apply(&self, word: &[Symbol], level: Level) -> bool {
        let num_states = self.num_states();

        let has_good_size = num_states > 0
            && word.len() >= MIN_LEN
            && word.len() >= num_states
            && num_states >= MIN_PLACES / word.len()
            && word.len() < MAX_PLACES / num_states;

        let is_letter = |&symbol: &Symbol| symbol < Symbol::DONT_CARE;

        has_good_size
            && self.levels.num_levels() == 2
            && level.index() < 2
            && word.iter().all(is_letter)
            && self.check_levels().is_ok()
            && self.automaton.delta.transitions().all(|t| {
                let [source, target] = [t.source, t.target].map(|state| self.levels.level(state));
                t.symbol != Symbol::DONT_CARE && (source != target || t.symbol.is_epsilon())
            })
    }
}

/// Moves `targets` into a new last entry of `post`, unless there are none.
fn push_entry(post: &mut Post, symbol: Symbol, targets: &mut Vec<State>) {
    if !targets.is_empty() {
        targets.sort_unstable();
        post.push(Entry::from_sorted(symbol, targets));
        targets.clear();
    }
}

#[cfg(test)]
mod tests {
    use rand::rngs::Xoshiro256PlusPlus;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::nft::TapeWords;

    const LETTERS: [Symbol; 2] = [Symbol::new(0), Symbol::new(1)];

    /// A transducer without jumps, except for some under `EPSILON`.
    fn random_nft(rng: &mut Xoshiro256PlusPlus) -> Nft {
        let num_states = rng.random_range(1..8);
        let mut automaton = Nfa::with_states(num_states);

        let levels = (0..num_states)
            .map(|_| Level::new(rng.random_range(0..2)))
            .collect::<Vec<_>>();

        for _ in 0..rng.random_range(0..4 * num_states) {
            let [source, target] = [(); 2].map(|()| rng.random_range(0..num_states));
            let is_epsilon = rng.random_ratio(1, 3);

            let symbol = if is_epsilon {
                Symbol::EPSILON
            } else {
                LETTERS[rng.random_range(0..2)]
            };

            let can_be_added =
                levels[source] != levels[target] || (is_epsilon && levels[source] == Level::ZERO);

            if can_be_added {
                let [source, target] = [source, target].map(State::from_index);
                automaton.delta.insert(source, symbol, target);
            }
        }

        for states in [&mut automaton.initial, &mut automaton.finals] {
            for _ in 0..2 {
                let state = rng.random_range(0..num_states);

                if levels[state] == Level::ZERO {
                    states.insert(State::from_index(state));
                }
            }
        }

        Nft::new(automaton, Levels::new(2, levels)).unwrap()
    }

    fn random_word(rng: &mut Xoshiro256PlusPlus, len: usize) -> Vec<Symbol> {
        (0..len).map(|_| LETTERS[rng.random_range(0..2)]).collect()
    }

    #[test]
    fn images_of_words() {
        for seed in 0..2000 {
            let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
            let nft = random_nft(&mut rng);
            let len = rng.random_range(0..5);
            let word = random_word(&mut rng, len);

            for (level, other) in [(0, 1), (1, 0)] {
                let [level, other] = [level, other].map(Level::new);

                let reader = Reader {
                    nft: &nft,
                    word: &word,
                    level,
                };

                let image = reader.image();
                assert_eq!(image.levels.num_levels(), 1);
                assert_eq!(image.check_levels(), Ok(()));

                // All states are on accepting runs.
                let mut trimmed = image.clone();
                trimmed.trim();
                assert_eq!(trimmed.num_states(), image.num_states());

                for _ in 0..10 {
                    let len = rng.random_range(0..5);
                    let output = random_word(&mut rng, len);

                    let words = TapeWords::new()
                        .with_word(level, &word)
                        .with_word(other, &output);

                    assert_eq!(image.accepts([&output]), nft.accepts_with(&words));
                }
            }
        }
    }

    /// A ring of states on level 0 that reads the letters in turns from the first tape, and writes a letter of its own
    /// from each state to the second one.
    fn ring(num_pairs: u16) -> Nft {
        let mut automaton = Nfa::new();

        for source in 0..num_pairs {
            let inner = State::from(num_pairs + source);
            let target = State::from((source + 1) % num_pairs);
            let input = LETTERS[usize::from(source) % 2];

            automaton.delta.insert(State::from(source), input, inner);
            automaton.delta.insert(inner, output(source), target);
        }

        automaton.initial.insert(State::from(0));
        automaton.finals.insert(State::from(100));
        let levels = (0..2 * num_pairs).map(|state| Level::new(u32::from(state >= num_pairs)));

        Nft::new(automaton, Levels::new(2, levels)).unwrap()
    }

    fn output(source: u16) -> Symbol {
        Symbol::from(10 + u32::from(source))
    }

    fn word_for_ring(len: usize) -> Vec<Symbol> {
        LETTERS.into_iter().cycle().take(len).collect()
    }

    #[test]
    fn image_of_a_long_word() {
        let nft = ring(260);
        let len = 16 * 260 + 100;
        let image = nft
            .apply_long_word(&word_for_ring(len), Level::ZERO)
            .unwrap();

        assert_eq!(image.levels().num_levels(), 1);

        let words = image.words().collect::<Vec<_>>();

        let expected = (0..260)
            .cycle()
            .take(len)
            .flat_map(|source| [Symbol::EPSILON, output(source)])
            .collect::<Vec<_>>();

        assert_eq!(words, [expected]);

        // The run ends in a state that is not final.
        let image = nft
            .apply_long_word(&word_for_ring(len + 1), Level::ZERO)
            .unwrap();

        assert_eq!(image.num_states(), 0);
        assert!(image.automaton().initial.is_empty());
    }

    #[test]
    fn left_to_a_composition() {
        let nft = ring(300);
        let input = word_for_ring(MIN_LEN);
        let is_applied =
            |nft: &Nft, word: &[Symbol]| nft.apply_long_word(word, Level::ZERO).is_some();
        assert!(is_applied(&nft, &input));

        // There is no such level.
        assert!(nft.apply_long_word(&input, Level::new(2)).is_none());

        // The word is too short, or there are too few pairs of a state and a position.
        assert!(!is_applied(&nft, &input[1..]));
        assert!(!is_applied(&ring(200), &input));

        for symbol in [Symbol::DONT_CARE, Symbol::EPSILON] {
            let mut input = input.clone();
            input[7] = symbol;
            assert!(!is_applied(&nft, &input));
        }

        for (symbol, target) in [(Symbol::DONT_CARE, 300), (LETTERS[0], 1)] {
            let mut automaton = nft.automaton().clone();
            automaton
                .delta
                .insert(State::from(0), symbol, State::from(target));

            let nft = Nft::new(automaton, nft.levels().clone()).unwrap();
            assert!(!is_applied(&nft, &input));
        }
    }
}
