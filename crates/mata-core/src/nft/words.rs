//! Accepted words, and words that go through all tapes in turns.
//!
//! The iterators over accepted words run a depth-first search over the prefixes of words. Words of given lengths come
//! from a search over [`CountedPlaces`], which are pairs of a state and the number of symbols read from every tape.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::iter::FusedIterator;
use std::{iter, slice};

use rustc_hash::FxHashSet;
use thiserror::Error;

use super::insert::{to_keys, to_words};
use super::{JumpMode, Nft, ReadAs, Transducer};
use crate::{Key, LimitExceeded, Limits, State, Symbol, Word};

/// Why the search for words of given lengths cannot start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum WordsOfLengthsError {
    /// The number of lengths is not that of the levels.
    #[error("lengths must have one entry per level")]
    Count,
    /// The transducer has a jump.
    #[error("jump transitions are not supported")]
    Jump,
    /// There are too many ways to read words that are not longer.
    #[error("the lengths span too many configurations")]
    TooLong,
}

/// A run that can be inside of a jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PartialRun {
    /// The state to which the last transition leads.
    state: State,
    /// The number of symbols that this transition has yet to read.
    num_left: usize,
    num_transitions: usize,
}

/// The words that a transducer accepts.
///
/// [`words`](Nft::words), [`words_up_to`](Nft::words_up_to) and [`sorted_words_up_to`](Nft::sorted_words_up_to) return
/// it.
//
// A depth-first search over the sets of runs that spell the prefixes. Runs from which no final state is within reach
// are left out, so every branch ends with a word.
#[derive(Clone, Debug)]
pub struct NftWords<'a> {
    nft: &'a Nft,
    mode: JumpMode,
    /// The least number of symbols between each state and a final one, if there is a way.
    distances: Vec<Option<usize>>,
    max_transitions: usize,
    /// The length of the longest words that are wanted.
    max_len: usize,
    has_longer: bool,
    /// The length of the words in this search, or none if one search returns the words of all lengths.
    len: Option<usize>,
    /// The least length that a run needs which is too long for this search.
    next_len: Option<usize>,
    /// Whether the search has not looked at the empty word yet.
    is_new: bool,
    has_met_jump: bool,
    /// The word of the current search node.
    word: Word,
    /// The runs that spell `word`.
    runs: Vec<PartialRun>,
    /// The runs that spell one symbol more than a prefix of `word`, those with the least symbol last.
    branches: Vec<(Symbol, PartialRun)>,
    /// Where the branches after each prefix of `word` start.
    starts: Vec<usize>,
    /// The branches after `word`, before they are sorted.
    next: Vec<(Symbol, PartialRun)>,
}

impl<'a> NftWords<'a> {
    fn new(
        ReadAs { nft, mode }: ReadAs<'a>,
        len: Option<usize>,
        max_transitions: usize,
    ) -> NftWords<'a> {
        NftWords {
            nft,
            mode,
            distances: distances_to_final(nft),
            max_transitions,
            max_len: usize::MAX,
            has_longer: false,
            len,
            next_len: None,
            is_new: true,
            has_met_jump: false,
            word: Word::new(),
            runs: Vec::new(),
            branches: Vec::new(),
            starts: Vec::new(),
            next: Vec::new(),
        }
    }

    /// Leaves out the words with more than `max_len` symbols. By default, none is left out.
    ///
    /// Every word but the empty one has a symbol for each level at least.
    #[must_use]
    pub fn max_len(mut self, max_len: usize) -> NftWords<'a> {
        self.max_len = max_len;
        self
    }

    /// Whether a word was left out because it is longer than [`max_len`](NftWords::max_len).
    ///
    /// Before the iterator has ended, the answer `false` can be wrong.
    #[must_use]
    pub fn has_longer(&self) -> bool {
        self.has_longer
    }

    /// Does the same as [`next`](Iterator::next), but borrows the word, which saves a copy.
    pub fn next_word(&mut self) -> Option<&[Symbol]> {
        while !self.advance() {
            let next_len = self.next_len.take()?;

            if next_len > self.max_len {
                self.has_longer = true;
                return None;
            }

            self.len = Some(next_len);
            self.is_new = true;
        }

        Some(&self.word)
    }

    /// Whether the words ended because a run came to a jump in the mode [`NoJump`](JumpMode::NoJump).
    ///
    /// There can be more words then.
    #[doc(hidden)]
    #[must_use]
    pub fn has_met_jump(&self) -> bool {
        self.has_met_jump
    }

    /// Goes to the next word of this search and says whether there is one.
    fn advance(&mut self) -> bool {
        if self.is_new {
            self.is_new = false;
            self.word.clear();
            self.runs.clear();

            for &state in &self.nft.automaton.initial {
                let run = PartialRun {
                    state,
                    num_left: 0,
                    num_transitions: 0,
                };

                if self.can_finish(&run, 0) {
                    self.runs.push(run);
                }
            }

            if self.enter() {
                return true;
            }
        }

        while let Some(&start) = self.starts.last() {
            self.word.truncate(self.starts.len() - 1);

            if let Some(&(symbol, _)) = self.branches[start..].last() {
                let first = start + self.branches[start..].partition_point(|next| next.0 > symbol);
                self.runs.clear();
                self.runs
                    .extend(self.branches.drain(first..).map(|(_, run)| run));

                self.word.push(symbol);

                if self.enter() {
                    return true;
                }
            } else {
                self.starts.pop();
            }
        }

        false
    }

    /// Opens the branches after `word` and says whether `word` is one to return.
    fn enter(&mut self) -> bool {
        let mut is_accepted = false;

        for run in 0..self.runs.len() {
            is_accepted |= self.extend(self.runs[run]);
        }

        if self.has_met_jump {
            self.next_len = None;
            self.starts.clear();

            return false;
        }

        // Of the runs that differ only in the number of transitions, the shortest one can go on in all ways.
        self.next
            .sort_unstable_by_key(|&(symbol, run)| (Reverse(symbol), run));

        self.next
            .dedup_by_key(|&mut (symbol, run)| (symbol, run.state, run.num_left));

        self.starts.push(self.branches.len());
        self.branches.append(&mut self.next);

        is_accepted && self.len.is_none_or(|len| len == self.word.len())
    }

    /// Adds the branches of a run that spells `word`, and says whether the run is accepting.
    fn extend(&mut self, run: PartialRun) -> bool {
        if let Some(num_left) = run.num_left.checked_sub(1)
            && let Some(&symbol) = self.word.last()
        {
            let next = PartialRun { num_left, ..run };
            self.next.push((self.mode.symbol_after(symbol), next));

            return false;
        }

        let nft = self.nft;
        let is_full = self.len == Some(self.word.len());

        if run.num_transitions < self.max_transitions {
            let level = nft.levels.level(run.state);

            for entry in &nft.automaton.delta[run.state] {
                for &target in entry.targets() {
                    if self.mode == JumpMode::NoJump {
                        if is_full {
                            // The search for longer words comes to the jumps from here.
                            if self.distances[target].is_some() {
                                self.put_off(self.word.len() + 1);
                            }
                        } else if !nft.levels.are_adjacent(level, nft.levels.level(target)) {
                            self.has_met_jump = true;
                            return false;
                        }
                    }

                    let next = PartialRun {
                        state: target,
                        num_left: nft.levels.num_passed(level, nft.levels.level(target)),
                        num_transitions: run.num_transitions + 1,
                    };

                    if self.can_finish(&next, self.word.len() + 1) {
                        self.next.push((entry.key(), next));
                    }
                }
            }
        }

        nft.automaton.finals.contains(run.state)
    }

    /// Whether a run that has read `num_read` symbols can go on to a final state within the limits.
    fn can_finish(&mut self, run: &PartialRun, num_read: usize) -> bool {
        let Some(distance) = self.distances[run.state] else {
            return false;
        };

        if distance > 0 && run.num_transitions >= self.max_transitions {
            return false;
        }

        let len = num_read
            .saturating_add(run.num_left)
            .saturating_add(distance);

        let is_within = len <= self.len.unwrap_or(self.max_len);

        if !is_within {
            self.put_off(len);
        }

        is_within
    }

    /// Leaves a run that needs `len` symbols to a later search.
    fn put_off(&mut self, len: usize) {
        self.next_len = Some(self.next_len.map_or(len, |next_len| next_len.min(len)));
    }
}

impl Iterator for NftWords<'_> {
    type Item = Word;

    fn next(&mut self) -> Option<Word> {
        self.next_word().map(<[Symbol]>::to_vec)
    }
}

impl FusedIterator for NftWords<'_> {}

/// A state with the number of symbols that were read from every tape, all in one number.
type CountedPlace = usize;

/// A place on the way of the search.
struct Visit<I> {
    place: CountedPlace,
    /// The symbol of the last transition.
    symbol: Symbol,
    /// The transitions that are left.
    steps: I,
}

impl<I> Visit<I> {
    fn new(place: CountedPlace, steps: I) -> Visit<I> {
        Visit {
            place,
            symbol: Symbol::EPSILON,
            steps,
        }
    }
}

/// The places that a search can be at. What can still be read depends on nothing else.
struct CountedPlaces<'a> {
    nft: &'a Nft,
    lengths: &'a [usize],
    /// What one more symbol from each level adds to the number of a place.
    strides: Vec<usize>,
    /// The number of places for each state.
    num_counts: usize,
}

impl<'a> CountedPlaces<'a> {
    fn new(nft: &'a Nft, lengths: &'a [usize]) -> Option<CountedPlaces<'a>> {
        let mut num_counts = 1_usize;
        let mut strides = Vec::with_capacity(lengths.len());

        for length in lengths {
            strides.push(num_counts);
            num_counts = num_counts.checked_mul(length.checked_add(1)?)?;
        }

        // The last place has a number.
        nft.num_states().checked_mul(num_counts)?;

        Some(CountedPlaces {
            nft,
            lengths,
            strides,
            num_counts,
        })
    }

    fn state(&self, place: CountedPlace) -> State {
        State::from_index(place / self.num_counts)
    }

    fn level(&self, place: CountedPlace) -> usize {
        self.nft.levels.level(self.state(place)).index()
    }

    /// Whether an accepting run with words of the right lengths ends at `place`.
    fn is_goal(&self, place: CountedPlace) -> bool {
        place % self.num_counts == self.num_counts - 1
            && self.nft.automaton.finals.contains(self.state(place))
    }

    /// Searches depth-first, so that a goal is found after about as many steps as it has symbols.
    fn find_words(&self) -> Option<Vec<Word>> {
        let starts = self.nft.automaton.initial.iter();
        let starts = starts.map(|state| state.index() * self.num_counts);

        if starts.clone().any(|place| self.is_goal(place)) {
            return Some(vec![Word::new(); self.lengths.len()]);
        }

        let mut visited = starts.clone().collect::<FxHashSet<_>>();

        starts
            .rev()
            .find_map(|start| self.find_words_from(start, &mut visited))
    }

    /// Goes on with a search from `start`, where it has been already.
    fn find_words_from(
        &self,
        start: CountedPlace,
        visited: &mut FxHashSet<CountedPlace>,
    ) -> Option<Vec<Word>> {
        let mut path = vec![Visit::new(start, self.steps_from(start))];

        while let Some(visit) = path.last_mut() {
            let Some((symbol, next)) = visit.steps.next() else {
                path.pop();
                continue;
            };

            visit.symbol = symbol;

            if !visited.insert(next) {
                continue;
            }

            if self.is_goal(next) {
                return Some(self.words_on(&path));
            }

            path.push(Visit::new(next, self.steps_from(next)));
        }

        None
    }

    /// The transitions from `place`, each as its symbol and the place after it.
    fn steps_from(&self, place: CountedPlace) -> impl Iterator<Item = (Symbol, CountedPlace)> {
        let post = &self.nft.automaton.delta[self.state(place)];
        let level = self.level(place);
        let counts = place % self.num_counts;
        let count = counts / self.strides[level] % (self.lengths[level] + 1);

        // A word that is long enough stays as it is.
        let entries = if count == self.lengths[level] {
            post.entry(Symbol::EPSILON).map_or(&[][..], slice::from_ref)
        } else {
            post
        };

        entries.iter().flat_map(move |entry| {
            let symbol = entry.key();

            let added = if symbol.is_epsilon() {
                0
            } else {
                self.strides[level]
            };

            let targets = entry.targets().iter();

            targets.map(move |target| (symbol, target.index() * self.num_counts + counts + added))
        })
    }

    /// The words that the last transitions of the visits on a path read.
    fn words_on<I>(&self, path: &[Visit<I>]) -> Vec<Word> {
        let mut words = vec![Word::new(); self.lengths.len()];

        for visit in path {
            if !visit.symbol.is_epsilon() {
                words[self.level(visit.place)].push(visit.symbol);
            }
        }

        words
    }
}

impl Nft {
    /// The accepted words, the shorter ones first and those of one length in the order of their symbols.
    ///
    /// A word has the symbols of all tapes in the order in which they are read, so a jump gives one for each of its
    /// levels. Each word comes once, whatever the number of its runs. [`EPSILON`](Symbol::EPSILON) and
    /// [`DONT_CARE`](Symbol::DONT_CARE) stand in the words as they are. The iterator ends if there are finitely many
    /// words.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft, Symbol};
    ///
    /// // Pairs of equal words over a.
    /// let a = Symbol::from('a');
    /// let nft = Nft::identity([a], 2)?;
    ///
    /// let words = nft.words().take(3).collect::<Vec<_>>();
    /// assert_eq!(words, [vec![], vec![a; 2], vec![a; 4]]);
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn words(&self) -> NftWords<'_> {
        self.words_up_to(usize::MAX)
    }

    /// The words of the runs with at most `max_transitions` transitions in the order of [`words`](Nft::words).
    ///
    /// A jump is one transition, although it reads several symbols. Every length that words can have takes its own
    /// search, which goes through the prefixes of the words again.
    ///
    /// The number of words can be exponential in `max_transitions`.
    #[must_use]
    pub fn words_up_to(&self, max_transitions: usize) -> NftWords<'_> {
        self.read_as(JumpMode::default())
            .words_up_to(max_transitions)
    }

    /// The words of the runs with at most `max_transitions` transitions in the order of a dictionary, so every word
    /// comes right after its prefixes.
    ///
    /// The bound should be small, because the search goes down to it before it finds a word. A loop under the least
    /// symbol keeps it busy for as many transitions.
    #[must_use]
    pub fn sorted_words_up_to(&self, max_transitions: usize) -> NftWords<'_> {
        self.read_as(JumpMode::default())
            .sorted_words_up_to(max_transitions)
    }

    /// An accepted tuple of words in which the word of each tape has the length that `lengths` gives for its level.
    ///
    /// The result is `None` if no accepted tuple has these lengths. [`EPSILON`](Symbol::EPSILON) adds nothing to a
    /// word, and [`DONT_CARE`](Symbol::DONT_CARE) stays in it as it is.
    ///
    /// The search can come to every state on level 0 with every combination of shorter lengths, so for long words on
    /// several tapes it takes long.
    ///
    /// ```
    /// use mata_core::{Nfa, Nft, Symbol};
    ///
    /// // Relates every word over a to the word over b of the same length.
    /// let [a, b] = b"ab".map(Symbol::from);
    /// let automaton = Nfa {
    ///     delta: [(0, a, 1), (1, b, 0)].into(),
    ///     initial: [0].into(),
    ///     finals: [0].into(),
    /// };
    /// let nft = Nft::from_interleaved(automaton, 2)?;
    ///
    /// assert_eq!(nft.find_words_of_lengths(&[2, 2])?, Some(vec![vec![a, a], vec![b, b]]));
    /// assert_eq!(nft.find_words_of_lengths(&[2, 1])?, None);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`WordsOfLengthsError`] if there is not one length for each level, if the transducer has a jump, or if the
    /// product of the lengths and the number of states is too large.
    pub fn find_words_of_lengths(
        &self,
        lengths: &[usize],
    ) -> Result<Option<Vec<Word>>, WordsOfLengthsError> {
        if lengths.len() != self.levels.num_levels() {
            return Err(WordsOfLengthsError::Count);
        }

        if self.has_jumps() {
            return Err(WordsOfLengthsError::Jump);
        }

        if self.automaton.initial.is_empty() || self.automaton.finals.is_empty() {
            return Ok(None);
        }

        let places = CountedPlaces::new(self, lengths).ok_or(WordsOfLengthsError::TooLong)?;

        Ok(places.find_words())
    }
}

impl<K: Key> Transducer<K> {
    /// The word that a run along the states of `path` reads, with the least symbol for every step.
    ///
    /// It has the symbols of all tapes in the order in which they are read. There is no word if two neighbours on the
    /// path have no transition between them.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft, Symbol, Word};
    ///
    /// let nft = Nft::from_interleaved(Nfa::from_word(b"ab"), 2)?;
    /// assert_eq!(nft.word_for_path([0, 1, 2]), Some(Word::from(b"ab".map(Symbol::from))));
    /// assert_eq!(nft.word_for_path([1, 0]), None);
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn word_for_path(&self, path: impl IntoIterator<Item: Into<State>>) -> Option<Word> {
        let path = path.into_iter().map(Into::into).collect::<Vec<State>>();
        let symbols = self.automaton.word_for_path(&path)?;

        Some(self.repeated(&path, symbols))
    }

    /// Does the same as [`word_for_path`](Transducer::word_for_path), but gives up if the word is longer than a path
    /// within `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the word is longer.
    pub fn word_for_path_within(
        &self,
        path: impl IntoIterator<Item: Into<State>>,
        limits: &Limits,
    ) -> Result<Option<Word>, LimitExceeded> {
        let path = path.into_iter().map(Into::into).collect::<Vec<State>>();

        let Some(symbols) = self.automaton.word_for_path(&path) else {
            return Ok(None);
        };

        limits.check_word(self.nums_read(&path).fold(0, usize::saturating_add))?;

        Ok(Some(self.repeated(&path, symbols)))
    }

    /// The word that has each of `symbols` as often as the transition for it along `path` reads it.
    fn repeated(&self, path: &[State], symbols: Word) -> Word {
        self.nums_read(path)
            .zip(symbols)
            .flat_map(|(num_read, symbol)| iter::repeat_n(symbol, num_read))
            .collect()
    }

    /// The numbers of levels that the transitions along `path` read from.
    fn nums_read(&self, path: &[State]) -> impl Iterator<Item = usize> {
        path.array_windows().map(|step| {
            let [source, target] = step.map(|state| self.levels.level(state));
            self.levels.num_passed(source, target) + 1
        })
    }

    /// The word of each tape, where `word` has one symbol of every tape after the other in each round.
    ///
    /// The result is `None` if the last round is not complete.
    #[must_use]
    pub fn split_word(&self, word: impl IntoIterator<Item: Into<Symbol>>) -> Option<Vec<Word>> {
        self.split_symbols(&to_keys(word))
    }

    fn split_symbols(&self, word: &[Symbol]) -> Option<Vec<Word>> {
        let num_levels = self.levels.num_levels();

        if !word.len().is_multiple_of(num_levels) {
            return None;
        }

        let words = (0..num_levels)
            .map(|level| {
                word.iter()
                    .copied()
                    .skip(level)
                    .step_by(num_levels)
                    .collect()
            })
            .collect();

        Some(words)
    }

    /// Does the same as [`split_word`](Transducer::split_word), but gives up if there are more tapes than symbols on a
    /// path within `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there are more tapes.
    pub fn split_word_within(
        &self,
        word: impl IntoIterator<Item: Into<Symbol>>,
        limits: &Limits,
    ) -> Result<Option<Vec<Word>>, LimitExceeded> {
        limits.check_word(self.levels.num_levels())?;
        Ok(self.split_word(word))
    }

    /// The word that takes one symbol of every tape after the other in each round, the opposite of
    /// [`split_word`](Transducer::split_word).
    ///
    /// A word that is shorter than others goes on with [`EPSILON`](Symbol::EPSILON). The result is `None` unless there
    /// is one word for each tape.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft, Symbol};
    ///
    /// // Only the number of tapes matters.
    /// let nft = Nft::empty_word(2)?;
    /// let [a, b, c] = b"abc".map(Symbol::from);
    ///
    /// let word = [a, c, b, Symbol::EPSILON];
    /// assert_eq!(nft.join_words(["ab".chars(), "c".chars()]), Some(word.to_vec()));
    /// assert_eq!(nft.split_word(word), Some(vec![vec![a, b], vec![c, Symbol::EPSILON]]));
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn join_words(
        &self,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<Symbol>>>,
    ) -> Option<Word> {
        Limits::unlimited(|limits| self.join_words_within(words, limits))
    }

    /// Does the same as [`join_words`](Transducer::join_words), but gives up if the word is longer than a path within
    /// `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if the word is longer.
    pub fn join_words_within(
        &self,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<Symbol>>>,
        limits: &Limits,
    ) -> Result<Option<Word>, LimitExceeded> {
        self.join_symbols(&to_words(words), limits)
    }

    fn join_symbols(
        &self,
        words: &[Vec<Symbol>],
        limits: &Limits,
    ) -> Result<Option<Word>, LimitExceeded> {
        let num_rounds = words.iter().map(Vec::len).max().unwrap_or(0);
        limits.check_word(num_rounds.saturating_mul(words.len()))?;

        if words.len() != self.levels.num_levels() {
            return Ok(None);
        }

        let word = (0..num_rounds)
            .flat_map(|round| {
                words
                    .iter()
                    .map(move |word| word.get(round).copied().unwrap_or(Symbol::EPSILON))
            })
            .collect();

        Ok(Some(word))
    }
}

impl<'a> ReadAs<'a> {
    /// The words of [`words_up_to`](Nft::words_up_to). In the mode [`NoJump`](JumpMode::NoJump) they end once a run
    /// comes to a jump.
    #[must_use]
    pub fn words_up_to(self, max_transitions: usize) -> NftWords<'a> {
        NftWords::new(self, Some(0), max_transitions)
    }

    /// The words of [`sorted_words_up_to`](Nft::sorted_words_up_to), which end like those of
    /// [`words_up_to`](ReadAs::words_up_to).
    #[must_use]
    pub fn sorted_words_up_to(self, max_transitions: usize) -> NftWords<'a> {
        NftWords::new(self, None, max_transitions)
    }
}

/// The least number of symbols that lead from each state to a final one, if there is a way.
//
// The C++ API can leave states on levels that there are not, so counting rounds through the levels would be wrong.
fn distances_to_final(nft: &Nft) -> Vec<Option<usize>> {
    let predecessors = nft.automaton.predecessors();
    let mut distances: Vec<Option<usize>> = vec![None; nft.num_states()];
    let mut heap = BinaryHeap::new();

    for &state in &nft.automaton.finals {
        distances[state] = Some(0);
        heap.push(Reverse((0, state)));
    }

    while let Some(Reverse((distance, state))) = heap.pop() {
        if distances[state] != Some(distance) {
            continue;
        }

        let level = nft.levels.level(state);

        for &source in predecessors.of(state) {
            let num_passed = nft.levels.num_passed(nft.levels.level(source), level);
            let distance = distance.saturating_add(1).saturating_add(num_passed);

            if distances[source].is_none_or(|old| distance < old) {
                distances[source] = Some(distance);
                heap.push(Reverse((distance, source)));
            }
        }
    }

    distances
}
