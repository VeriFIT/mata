//! The states that a transducer reaches by reading words.
//!
//! [`Search`] goes over pairs of a state and a place, which says how much of each word was read. As long as all runs
//! read the words in step, [one set of states](Tapes::read_in_step) does instead of the search.

mod positions;

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::ops::{ControlFlow, Range};

use self::positions::{
    FoundPlaces, Place, PlaceNumbers, RankedPlaces, VisitedPlaces, WordIndex, WordPlaces,
};
use super::insert::to_words;
use super::{JumpMode, ReadAs, Transducer};
use crate::delta::{Entry, StateUnion};
use crate::nfa::Frontier;
use crate::{Key, Level, SparseSet, State, StateSet, Symbol};

/// With more levels than that and than twice the words, the words of a transition are searched for.
const MAX_LISTED_LEVELS: usize = 64;

/// Where a transducer may pass rounds in which it reads nothing from the given words.
///
/// A round is the part of a run between two visits of level 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EpsilonClosure {
    /// Neither before the first symbol nor after the last one.
    None,
    /// Before the first symbol.
    Before,
    /// After the last symbol.
    After,
    /// Before the first symbol and after the last one. This is the default.
    #[default]
    BeforeAndAfter,
}

impl EpsilonClosure {
    fn is_before(self) -> bool {
        matches!(
            self,
            EpsilonClosure::Before | EpsilonClosure::BeforeAndAfter
        )
    }

    fn is_after(self) -> bool {
        matches!(self, EpsilonClosure::After | EpsilonClosure::BeforeAndAfter)
    }
}

/// How much of the words has to be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Whole,
    AnyPrefixes,
}

/// The word of one tape.
#[derive(Clone, Copy, Debug)]
struct TapeWord<'a> {
    level: Level,
    symbols: &'a [Symbol],
}

/// Words for some or all tapes of a transducer, and how it reads them.
///
/// From a tape without a word, the transducer may read anything. A symbol [`EPSILON`](Symbol::EPSILON) in a word is
/// read by a transition under `EPSILON`, which can also read nothing. [`DONT_CARE`](Symbol::DONT_CARE) in a word stands
/// for any one symbol except for `EPSILON`.
///
/// [`accepts_with`](super::Nft::accepts_with), [`read_words`](super::Nft::read_words) and
/// [`read_words_until`](super::Nft::read_words_until) take it.
///
/// ```
/// use mata_core::nft::TapeWords;
/// use mata_core::{LevelError, Nft, Symbol};
///
/// // Relates every word over a to itself.
/// let nft = Nft::identity(b"a", 2)?;
/// let [aa, ab] = [b"aa", b"ab"].map(|word| word.map(Symbol::from));
///
/// let words = TapeWords::from_iter([&aa, &ab]);
/// assert!(!nft.accepts_with(&words));
/// assert!(nft.accepts_with(&words.any_prefixes()));
///
/// let words = TapeWords::new().with_word(0, &aa);
/// assert!(nft.accepts_with(&words));
/// # Ok::<(), LevelError>(())
/// ```
#[derive(Clone, Debug, Default)]
pub struct TapeWords<'a> {
    /// The given words, sorted by their levels.
    words: Vec<TapeWord<'a>>,
    closure: EpsilonClosure,
    part: Part,
}

impl<'a> TapeWords<'a> {
    /// No word for any tape.
    #[must_use]
    pub fn new() -> TapeWords<'a> {
        TapeWords::default()
    }

    /// Sets the word of the tape on `level`.
    #[must_use]
    pub fn with_word(mut self, level: impl Into<Level>, word: &'a [Symbol]) -> TapeWords<'a> {
        let level = level.into();

        let word = TapeWord {
            level,
            symbols: word,
        };

        match self.words.binary_search_by_key(&level, |word| word.level) {
            Ok(index) => self.words[index] = word,
            Err(index) => self.words.insert(index, word),
        }

        self
    }

    /// Sets where the transducer may read nothing. By default, this is before the first symbol and after the last one.
    #[must_use]
    pub fn closure(mut self, closure: EpsilonClosure) -> TapeWords<'a> {
        self.closure = closure;
        self
    }

    /// Makes it enough to read a prefix of each word. The prefixes may have different lengths. By default, the
    /// transducer has to read the whole words.
    #[must_use]
    pub fn any_prefixes(mut self) -> TapeWords<'a> {
        self.part = Part::AnyPrefixes;
        self
    }
}

/// The words of the tapes on some levels. If there are several for one level, the last one counts.
impl<'a, L: Into<Level>> FromIterator<(L, &'a [Symbol])> for TapeWords<'a> {
    fn from_iter<I: IntoIterator<Item = (L, &'a [Symbol])>>(words: I) -> TapeWords<'a> {
        let words = words.into_iter();

        let empty = TapeWords {
            words: Vec::with_capacity(words.size_hint().0),
            ..TapeWords::default()
        };

        words.fold(empty, |all, (level, word)| all.with_word(level, word))
    }
}

/// One word for each tape, in the order of the levels.
impl<'a, W: AsRef<[Symbol]> + ?Sized> FromIterator<&'a W> for TapeWords<'a> {
    fn from_iter<I: IntoIterator<Item = &'a W>>(words: I) -> TapeWords<'a> {
        let words = (0..).map(Level::new).zip(words);

        TapeWords {
            words: words
                .map(|(level, word)| TapeWord {
                    level,
                    symbols: word.as_ref(),
                })
                .collect(),
            ..TapeWords::default()
        }
    }
}

/// The states on level 0 that a transducer reaches while it reads words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    /// The states after the words.
    pub ends: StateSet,
    /// The states after any prefixes of the words, which include the words themselves.
    pub passed: StateSet,
}

impl<K: Key> Transducer<K> {
    /// Whether the transducer accepts the words, one for each tape in the order of the levels.
    ///
    /// With more or fewer words than tapes, it does not. [`accepts_with`](Transducer::accepts_with) can leave out words.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// // Relates every word over a and b to itself.
    /// let nft = Nft::identity(b"ab", 2)?;
    /// assert!(nft.accepts([b"ab", b"ab"]));
    /// assert!(!nft.accepts([b"ab", b"ba"]));
    /// assert!(!nft.accepts([b"ab"]));
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn accepts(
        &self,
        words: impl IntoIterator<Item: IntoIterator<Item: Into<Symbol>>>,
    ) -> bool {
        let words = to_words::<Symbol>(words);
        words.len() == self.levels.num_levels() && self.accepts_with(&words.iter().collect())
    }

    /// Whether the transducer accepts the words, or some prefixes of them if
    /// [`any_prefixes`](TapeWords::any_prefixes) are enough.
    ///
    /// Without a word for some tapes, there have to be words for these tapes with which the transducer accepts. The
    /// docs of [`TapeWords`] have an example.
    ///
    /// If several tapes can read [`EPSILON`](Symbol::EPSILON), this can take time for every combination of positions in
    /// their words.
    #[must_use]
    pub fn accepts_with(&self, words: &TapeWords<'_>) -> bool {
        self.read_as(JumpMode::default()).accepts(words)
    }

    /// The states on level 0 in which the transducer can be after it started in one of `states` and read the words, or
    /// some prefixes of them if [`any_prefixes`](TapeWords::any_prefixes) are enough.
    ///
    /// The given states have to be on level 0 too.
    ///
    /// A [`Frontier`] reads words from several sets with less work.
    ///
    /// ```
    /// use mata_core::nft::{EpsilonClosure, TapeWords};
    /// use mata_core::{LevelError, Levels, Nfa, Nft, Symbol};
    ///
    /// // State 0 reads the same word over a from both tapes, and a transition under EPSILON leads to state 1.
    /// let a = Symbol::from(b'a');
    /// let automaton = Nfa {
    ///     delta: [(0, a, 0), (0, Symbol::EPSILON, 1)].into(),
    ///     initial: [0].into(),
    ///     finals: [1].into(),
    /// };
    /// let nft = Nft::new(automaton, Levels::new(2, [0, 0]))?;
    ///
    /// let word = [a, a];
    /// let words = TapeWords::from_iter([&word; 2]);
    /// assert_eq!(nft.read_words([0], &words), [0, 1].into());
    /// assert_eq!(nft.read_words([0], &words.closure(EpsilonClosure::Before)), [0].into());
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn read_words(
        &self,
        states: impl IntoIterator<Item: Into<State>>,
        words: &TapeWords<'_>,
    ) -> StateSet {
        let mut frontier = Frontier::from_iter(states);
        frontier.read_words(self, words);

        StateSet::from(frontier)
    }

    /// Searches for the states of [`read_words`](Transducer::read_words) until `is_enough` holds for one.
    ///
    /// `is_enough` gets every state on level 0 that the transducer can enter, the given ones included, with the number
    /// of symbols read from each of the words in the order of their levels. The search prefers to go on where more
    /// symbols were read. Once `is_enough` holds, the result has the states that the search went on from so far.
    pub fn read_words_until(
        &self,
        states: impl IntoIterator<Item: Into<State>>,
        words: &TapeWords<'_>,
        is_enough: impl FnMut(State, &[usize]) -> bool,
    ) -> Reached {
        self.read_as(JumpMode::default())
            .read_words_until(states, words, is_enough)
    }

    /// The states that the transitions of `states` that can read `symbol` lead to, whatever the levels are.
    ///
    /// A [`Frontier`] takes several steps with less work.
    ///
    /// ```
    /// use mata_core::{LevelError, Levels, Nfa, Nft, Symbol};
    ///
    /// let automaton = Nfa {
    ///     delta: [(0, 'a'.into(), 1), (0, Symbol::DONT_CARE, 2)].into(),
    ///     initial: [0].into(),
    ///     finals: [1, 2].into(),
    /// };
    /// let nft = Nft::new(automaton, Levels::new(2, [0, 0, 0]))?;
    ///
    /// assert_eq!(nft.post([0], b'a'), [1, 2].into());
    /// assert_eq!(nft.post([0], b'b'), [2].into());
    /// # Ok::<(), LevelError>(())
    /// ```
    #[must_use]
    pub fn post(
        &self,
        states: impl IntoIterator<Item: Into<State>>,
        symbol: impl Into<Symbol>,
    ) -> StateSet {
        let mut frontier = Frontier::from_iter(states);
        frontier.read_symbol(self, symbol.into());

        StateSet::from(frontier)
    }
}

/// What ends a search before it has reached everything.
enum Goal<'a> {
    /// Nothing.
    Everything,
    /// A final state after the words or after the prefixes that are enough.
    Accepted,
    /// A state for which this holds, with the positions in all words.
    Chosen(&'a mut dyn FnMut(State, &[usize]) -> bool),
}

/// How far a run has come that reads from one level after the other.
#[derive(Clone, Copy, Debug, Default)]
struct Progress {
    /// The number of times that it has read from all levels.
    num_rounds: usize,
    /// The level that comes next.
    level: Level,
}

impl Progress {
    /// The number of symbols that the run has read from `level`.
    fn num_read(self, level: Level) -> usize {
        self.num_rounds + usize::from(level < self.level)
    }

    /// After one more symbol.
    fn next(self, num_levels: usize) -> Progress {
        match self.level.following().next() {
            Some(level) if level.index() < num_levels => Progress { level, ..self },
            _ => Progress {
                num_rounds: self.num_rounds + 1,
                level: Level::ZERO,
            },
        }
    }
}

/// The states of all runs after they have read the same symbols.
struct Front {
    states: Vec<State>,
    progress: Progress,
}

impl Front {
    /// The states on level 0 that runs start in.
    fn new(states: Vec<State>) -> Front {
        Front {
            states,
            progress: Progress::default(),
        }
    }
}

/// The words, and which of them a transition reads.
struct Tapes<'a, K: Key> {
    nft: &'a Transducer<K>,
    mode: JumpMode,
    options: &'a TapeWords<'a>,
    /// The words in the order of their levels, without those for levels that the transducer does not have.
    words: &'a [TapeWord<'a>],
    /// For every level and the end of them, the number of words for the levels before it. It is empty if there is at
    /// most one word or if there are many levels.
    num_words_before: Vec<usize>,
}

impl<'a, K: Key> Tapes<'a, K> {
    fn new(ReadAs { nft, mode }: ReadAs<'a, K>, options: &'a TapeWords<'a>) -> Tapes<'a, K> {
        let num_levels = nft.levels.num_levels();
        let words = &options.words[..count_before(&options.words, num_levels)];
        let are_listed = words.len() > 1 && num_levels <= MAX_LISTED_LEVELS + 2 * words.len();

        Tapes {
            nft,
            mode,
            options,
            words,
            num_words_before: if are_listed {
                (0..=num_levels)
                    .map(|level| count_before(words, level))
                    .collect()
            } else {
                Vec::new()
            },
        }
    }

    /// The number of words for the levels before `level`.
    #[inline]
    fn words_before(&self, level: usize) -> usize {
        if let [word] = self.words {
            usize::from(word.level.index() < level)
        } else {
            self.num_words_before
                .get(level)
                .copied()
                .unwrap_or_else(|| count_before(self.words, level))
        }
    }

    /// The word for `level` if there is one.
    #[inline]
    fn words_on(&self, level: Level) -> Range<WordIndex> {
        self.words_before(level.index())..self.words_before(level.index() + 1)
    }

    /// The end of the words that a transition to `target` reads.
    #[inline]
    fn words_until(&self, target: State) -> WordIndex {
        let levels = &self.nft.levels;
        self.words_before(levels.end(levels.level(target)))
    }

    /// Whether a transition under a symbol of `key`, which is not `EPSILON`, can read the next symbol in each of the
    /// words `read`. Those from `padded` on belong to levels that it jumps over.
    #[inline]
    fn can_read(
        &self,
        mut key: K,
        mut read: Range<WordIndex>,
        padded: WordIndex,
        positions: &[usize],
    ) -> bool {
        read.all(|word| {
            let is_padding = word >= padded && self.mode == JumpMode::AppendDontCares;

            let Some(&next) = self.words[word].symbols.get(positions[word]) else {
                return false;
            };

            let reads_any = key.last_symbol() == Symbol::DONT_CARE;

            if key.first_symbol() <= next && next <= key.last_symbol() {
                if !reads_any {
                    // The other levels have to read the same symbol.
                    key = next.into();
                }

                return true;
            }

            !next.is_epsilon() && (is_padding || reads_any || next == Symbol::DONT_CARE)
        })
    }

    /// What a transition has to read from the `word` for its level, which is `DONT_CARE` if there is none and `EPSILON`
    /// at the end of the word.
    #[inline]
    fn next_symbol(
        &self,
        word: Range<WordIndex>,
        position: impl FnOnce(WordIndex) -> usize,
    ) -> Symbol {
        if word.is_empty() {
            Symbol::DONT_CARE
        } else {
            self.words[word.start]
                .symbols
                .get(position(word.start))
                .copied()
                .unwrap_or(Symbol::EPSILON)
        }
    }

    /// The positions in all words.
    fn positions(&self, progress: Progress) -> impl Iterator<Item = usize> {
        self.options
            .words
            .iter()
            .map(move |word| progress.num_read(word.level))
    }

    fn is_at_end(&self, progress: Progress) -> bool {
        let lens = self.options.words.iter().map(|word| word.symbols.len());
        progress.level == Level::ZERO && lens.eq(self.positions(progress))
    }

    /// Reads the words from `states` on as long as all runs read them in step, so that one set of states stands for all
    /// of them. A search has to do the rest once a run comes to a jump or to a transition under `EPSILON`.
    fn read_in_step(&self, states: &[State]) -> Front {
        let levels = &self.nft.levels;
        // No run comes to the end of a word for a level that the transducer does not have.
        let has_end = self.words.len() == self.options.words.len();
        let mut union = StateUnion::new();
        let mut sets = Vec::with_capacity(2 * states.len());
        let mut states = states;
        let mut progress = Progress::default();

        while has_end && !states.is_empty() && !self.is_at_end(progress) {
            sets.clear();

            let is_in_step = self.find_targets(states, progress, &mut sets)
                && sets
                    .iter()
                    .copied()
                    .flatten()
                    .all(|&target| levels.are_adjacent(progress.level, levels.level(target)));

            if !is_in_step {
                break;
            }

            // Mostly there is one set, which needs no call.
            states = match sets[..] {
                [set] => set,
                _ => union.unite(sets.iter().copied()),
            };

            progress = progress.next(levels.num_levels());
        }

        Front {
            states: states.to_vec(),
            progress,
        }
    }

    /// Gathers the targets of all transitions that can read what comes next, unless some read `EPSILON`.
    fn find_targets(
        &self,
        states: &[State],
        progress: Progress,
        targets: &mut Vec<&'a [State]>,
    ) -> bool {
        let next = self.next_symbol(self.words_on(progress.level), |_| progress.num_rounds);

        for &state in states {
            let post = &self.nft.automaton.delta[state];

            if post.has_epsilon() {
                return false;
            }

            if next == Symbol::DONT_CARE {
                targets.extend(post.iter().map(Entry::targets));
            } else if !next.is_epsilon() {
                let entries = [next, Symbol::DONT_CARE].map(|symbol| post.entry(symbol));
                targets.extend(entries.into_iter().flatten().map(Entry::targets));
            }
        }

        true
    }

    /// Whether a search from `front` would find nothing more.
    fn is_finished(&self, front: &Front) -> bool {
        let is_word_first = !self.words_on(Level::ZERO).is_empty();

        let is_stuck = |state: &State| {
            let post = &self.nft.automaton.delta[*state];
            post.is_empty() || (is_word_first && !post.has_epsilon())
        };

        front.states.is_empty()
            || (self.is_at_end(front.progress)
                && (!self.options.closure.is_after() || front.states.iter().all(is_stuck)))
    }
}

impl<K: Key> ReadAs<'_, K> {
    /// Does the same as [`accepts`](Transducer::accepts) for jumps that read what the mode says.
    #[must_use]
    pub fn accepts(self, words: &TapeWords<'_>) -> bool {
        let front = Front::new(self.nft.automaton.initial.to_vec());
        search(&Tapes::new(self, words), &front, Goal::Accepted, None).is_stopped
    }

    /// Does the same as [`read_words`](Frontier::read_words) for jumps that read what the mode says.
    pub fn read_words(self, frontier: &mut Frontier, words: &TapeWords<'_>) {
        let tapes = Tapes::new(self, words);

        if words.part == Part::AnyPrefixes {
            let start = Front::new(frontier.to_vec());
            let outcome = search(&tapes, &start, Goal::Everything, Some(SparseSet::new()));
            frontier.start(outcome.passed.iter().flatten());

            return;
        }

        let front = tapes.read_in_step(frontier);

        if tapes.is_finished(&front) {
            frontier.start(&front.states);
        } else {
            frontier.start(&search(&tapes, &front, Goal::Everything, None).ends);
        }
    }

    /// Does the same as [`read_words_until`](Transducer::read_words_until) for jumps that read what the mode says.
    pub fn read_words_until(
        self,
        states: impl IntoIterator<Item: Into<State>>,
        words: &TapeWords<'_>,
        mut is_enough: impl FnMut(State, &[usize]) -> bool,
    ) -> Reached {
        let states = states.into_iter().map(Into::into);
        let start = Front::new(states.collect());
        let goal = Goal::Chosen(&mut is_enough);
        let tapes = Tapes::new(self, words);
        let outcome = search(&tapes, &start, goal, Some(SparseSet::new()));

        Reached {
            ends: outcome.ends.into_iter().collect(),
            passed: outcome.passed.iter().flatten().copied().collect(),
        }
    }
}

impl Frontier {
    /// Replaces the states by those that [`read_words`](Transducer::read_words) finds for them.
    pub fn read_words<K: Key>(&mut self, nft: &Transducer<K>, words: &TapeWords<'_>) {
        nft.read_as(JumpMode::default()).read_words(self, words);
    }

    /// Replaces the states by their [`post`](Transducer::post) under `symbol`.
    pub fn read_symbol<K: Key>(&mut self, nft: &Transducer<K>, symbol: Symbol) {
        let mut targets = Vec::new();

        for &state in &**self {
            let post = &nft.automaton.delta[state];

            if symbol == Symbol::DONT_CARE {
                for entry in post.iter().filter(|entry| !entry.key().is_epsilon()) {
                    targets.extend_from_slice(entry.targets());
                }
            } else {
                targets.extend_from_slice(post.targets(symbol));

                if !symbol.is_epsilon() {
                    targets.extend_from_slice(post.targets(Symbol::DONT_CARE));
                }
            }
        }

        self.start(&targets);
    }
}

/// What a search has found.
struct Outcome {
    /// The states after the words, each of them once.
    ends: Vec<State>,
    /// The states after any prefixes, if they are wanted.
    passed: Option<SparseSet>,
    /// Whether it has reached its goal.
    is_stopped: bool,
}

/// A state that is reached at a place.
#[derive(Clone, Copy, Debug)]
struct Config {
    place: Place,
    state: State,
}

/// A transition under `EPSILON` that has passed some of the words that it can read `EPSILON` from.
#[derive(Clone, Copy, Debug)]
struct Link {
    place: Place,
    /// The next word.
    word: WordIndex,
    target: State,
}

/// Where the search goes on.
struct Source {
    place: Place,
    num_read: usize,
    /// The word for the level of the state if there is one.
    word: Range<WordIndex>,
}

/// An item that is compared by its number only.
#[derive(Debug)]
struct Weighted<T> {
    num_read: usize,
    item: T,
}

impl<T> Ord for Weighted<T> {
    #[inline]
    fn cmp(&self, other: &Weighted<T>) -> Ordering {
        self.num_read.cmp(&other.num_read)
    }
}

impl<T> PartialOrd for Weighted<T> {
    #[inline]
    fn partial_cmp(&self, other: &Weighted<T>) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> PartialEq for Weighted<T> {
    fn eq(&self, other: &Weighted<T>) -> bool {
        self.num_read == other.num_read
    }
}

impl<T> Eq for Weighted<T> {}

/// Items that wait, each with the number of symbols that were read to reach it.
#[derive(Debug)]
enum Worklist<T> {
    /// The last item comes first, and the numbers do not matter.
    Stack(Vec<T>),
    /// The item with the greatest number comes first.
    Heap(BinaryHeap<Weighted<T>>),
}

impl<T> Worklist<T> {
    #[inline]
    fn push(&mut self, item: T, num_read: usize) {
        match self {
            Worklist::Stack(items) => items.push(item),
            Worklist::Heap(items) => items.push(Weighted { num_read, item }),
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<(T, usize)> {
        match self {
            Worklist::Stack(items) => items.pop().map(|item| (item, 0)),
            Worklist::Heap(items) => items.pop().map(|next| (next.item, next.num_read)),
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        match self {
            Worklist::Stack(items) => items.is_empty(),
            Worklist::Heap(items) => items.is_empty(),
        }
    }

    /// The number of the next item.
    #[inline]
    fn most_read(&self) -> Option<usize> {
        match self {
            Worklist::Stack(items) => items.last().map(|_| 0),
            Worklist::Heap(items) => items.peek().map(|next| next.num_read),
        }
    }
}

/// A search over all pairs of a place and a state.
struct Search<'a, K: Key, P: PlaceNumbers> {
    tapes: &'a Tapes<'a, K>,
    places: P,
    /// The positions at the place where the search goes on.
    positions: P::Positions,
    /// The same for the place that is compared with the goal.
    goal_positions: P::Positions,
    visited: VisitedPlaces,
    configs: Worklist<Config>,
    links: Worklist<Link>,
    goal: Goal<'a>,
    ends: Vec<State>,
    passed: Option<SparseSet>,
}

impl<'a, K: Key, P: PlaceNumbers> Search<'a, K, P> {
    fn new(
        tapes: &'a Tapes<'a, K>,
        places: P,
        goal: Goal<'a>,
        passed: Option<SparseSet>,
        front: &Front,
    ) -> Search<'a, K, P> {
        let num_states = front
            .states
            .iter()
            .map(|state| state.index() + 1)
            .fold(tapes.nft.num_states(), usize::max);

        // A goal is near where much has been read.
        let (configs, links) = match goal {
            Goal::Everything => (
                Worklist::Stack(Vec::with_capacity(front.states.len())),
                Worklist::Stack(Vec::new()),
            ),
            Goal::Accepted | Goal::Chosen(_) => (
                Worklist::Heap(BinaryHeap::new()),
                Worklist::Heap(BinaryHeap::new()),
            ),
        };

        Search {
            positions: P::Positions::default(),
            goal_positions: P::Positions::default(),
            visited: VisitedPlaces::new(places.count(), num_states),
            tapes,
            places,
            configs,
            links,
            goal,
            ends: Vec::with_capacity(front.states.len()),
            passed,
        }
    }

    fn run(mut self, front: &Front) -> Outcome {
        let is_stopped = self.search(front).is_break();

        Outcome {
            ends: self.ends,
            passed: self.passed,
            is_stopped,
        }
    }

    /// Goes on until the goal is reached or nothing is left.
    fn search(&mut self, front: &Front) -> ControlFlow<()> {
        let place = self.places.find(self.tapes.positions(front.progress));

        for &state in &front.states {
            self.reach(place, state, 0)?;
        }

        loop {
            if !self.links.is_empty()
                && self.links.most_read() >= self.configs.most_read()
                && let Some((link, num_read)) = self.links.pop()
            {
                self.places.write_positions(link.place, &mut self.positions);
                self.pass_word(link, num_read)?;
            } else if let Some((config, num_read)) = self.configs.pop() {
                self.expand(config, num_read)?;
            } else {
                return ControlFlow::Continue(());
            }
        }
    }

    /// Takes the transitions of a state that can read what comes next.
    fn expand(&mut self, config: Config, num_read: usize) -> ControlFlow<()> {
        let nft = self.tapes.nft;
        let level = nft.levels.level(config.state);

        if level == Level::ZERO {
            if let Some(passed) = &mut self.passed {
                passed.insert(config.state);
            }

            if config.place == self.places.end() {
                self.ends.push(config.state);

                if !self.tapes.options.closure.is_after() {
                    return ControlFlow::Continue(());
                }
            }
        }

        self.places
            .write_positions(config.place, &mut self.positions);

        let source = Source {
            place: config.place,
            num_read,
            word: self.tapes.words_on(level),
        };

        let next = self
            .tapes
            .next_symbol(source.word.clone(), |word| self.positions.as_ref()[word]);

        let post = &nft.automaton.delta[config.state];

        if next == Symbol::DONT_CARE {
            for entry in post {
                self.take(&source, entry)?;
            }

            return ControlFlow::Continue(());
        }

        if let Some(entry) = post.last()
            && entry.key().is_epsilon()
        {
            self.take(&source, entry)?;
        }

        if !next.is_epsilon() {
            for symbol in [next, Symbol::DONT_CARE] {
                if let Some(entry) = post.entry(symbol) {
                    self.take(&source, entry)?;
                }
            }
        }

        ControlFlow::Continue(())
    }

    /// Takes the transitions of an entry, as far as they can read what comes next.
    fn take(&mut self, source: &Source, entry: &Entry<K>) -> ControlFlow<()> {
        let key = entry.key();

        for &target in entry.targets() {
            let end = self.tapes.words_until(target);
            let read = source.word.start..end;

            if key.is_epsilon() {
                let link = Link {
                    place: source.place,
                    word: read.start,
                    target,
                };

                if read.is_empty() {
                    self.arrive(source.place, target, source.num_read)?;
                } else {
                    self.pass_word(link, source.num_read)?;
                }
            } else if self.tapes.can_read(
                key,
                read.clone(),
                source.word.end,
                self.positions.as_ref(),
            ) {
                let num_read = source.num_read + read.len();
                let place = self
                    .places
                    .advance(source.place, self.positions.as_ref(), read);

                self.arrive(place, target, num_read)?;
            }
        }

        ControlFlow::Continue(())
    }

    /// Reads `EPSILON` from the next word of a link if it is there, and also reads nothing from it.
    fn pass_word(&mut self, link: Link, num_read: usize) -> ControlFlow<()> {
        let word = link.word;

        if self.tapes.words[word]
            .symbols
            .get(self.positions.as_ref()[word])
            == Some(&Symbol::EPSILON)
        {
            let place = self
                .places
                .advance(link.place, self.positions.as_ref(), word..word + 1);

            let next = Link {
                place,
                word: word + 1,
                ..link
            };

            self.follow(next, num_read + 1)?;
        }

        let next = Link {
            word: word + 1,
            ..link
        };

        self.follow(next, num_read)
    }

    /// Lets a link wait if there are words left for it, and arrives at its target otherwise.
    fn follow(&mut self, link: Link, num_read: usize) -> ControlFlow<()> {
        if link.word < self.tapes.words_until(link.target) {
            self.links.push(link, num_read);
            ControlFlow::Continue(())
        } else {
            self.arrive(link.place, link.target, num_read)
        }
    }

    /// Reaches the target of a transition, unless this ends a round without a symbol that may not be passed.
    #[inline]
    fn arrive(&mut self, place: Place, state: State, num_read: usize) -> ControlFlow<()> {
        let is_empty_round = !self.tapes.options.closure.is_before()
            && place == Place::default()
            && place != self.places.end()
            && self.tapes.nft.levels.level(state) == Level::ZERO;

        if is_empty_round {
            ControlFlow::Continue(())
        } else {
            self.reach(place, state, num_read)
        }
    }

    #[inline]
    fn reach(&mut self, place: Place, state: State, num_read: usize) -> ControlFlow<()> {
        if self.visited.insert(place, state) {
            let config = Config { place, state };

            if self.is_goal(config) {
                return ControlFlow::Break(());
            }

            self.configs.push(config, num_read);
        }

        ControlFlow::Continue(())
    }

    #[inline]
    fn is_goal(&mut self, config: Config) -> bool {
        let nft = self.tapes.nft;

        match &mut self.goal {
            Goal::Everything => false,
            Goal::Accepted => {
                let is_enough = config.place == self.places.end()
                    || self.tapes.options.part == Part::AnyPrefixes;

                is_enough
                    && nft.levels.level(config.state) == Level::ZERO
                    && nft.automaton.finals.contains(config.state)
            }
            Goal::Chosen(is_enough) => {
                self.places
                    .write_positions(config.place, &mut self.goal_positions);

                is_enough(config.state, self.goal_positions.as_ref())
            }
        }
    }
}

/// Searches from `front`. The states after prefixes go into `passed` if it is there.
fn search<'a, K: Key>(
    tapes: &'a Tapes<'a, K>,
    front: &Front,
    goal: Goal<'a>,
    passed: Option<SparseSet>,
) -> Outcome {
    let words = &tapes.options.words;
    let lens = words.iter().map(|word| word.symbols.len());

    if let [word] = words.as_slice()
        && let Some(places) = WordPlaces::new(word.symbols.len())
    {
        Search::new(tapes, places, goal, passed, front).run(front)
    } else if let Some(places) = RankedPlaces::new(lens.clone()) {
        Search::new(tapes, places, goal, passed, front).run(front)
    } else {
        Search::new(tapes, FoundPlaces::new(lens), goal, passed, front).run(front)
    }
}

/// The number of `words`, which are sorted, for the levels before `level`.
fn count_before(words: &[TapeWord<'_>], level: usize) -> usize {
    words.partition_point(|word| word.level.index() < level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Nfa;
    use crate::nft::Levels;

    #[test]
    fn levels_out_of_range() {
        let a = Symbol::new(0);
        let states = [0, 1, 2].map(State::from);

        for level in [2, 3, 9] {
            for symbol in [a, Symbol::DONT_CARE, Symbol::EPSILON] {
                let mut automaton = Nfa::new();
                automaton.delta.insert(states[0], symbol, states[1]);
                automaton.delta.insert(states[1], a, states[2]);
                automaton.initial.insert(states[0]);
                automaton.finals.insert(states[2]);

                // The callers of the C++ interface can store any level.
                let nft = Transducer {
                    automaton,
                    levels: Levels::new(2, [0, level, 0]),
                };

                let word = [symbol];
                assert!(nft.accepts([&word; 2]));
                assert!(!nft.accepts([&[Symbol::new(1), a]; 2]));

                let common = nft.intersection(&nft).unwrap();
                assert_eq!(common.automaton.num_states(), 3);

                let words = nft.words().take(2);
                assert_eq!(words.count(), 1);
            }
        }
    }
}
