//! Inserting tapes into a transducer and projecting them out.
//!
//! The other operations use the [`LevelGroups`] too. The type `Levels` is in the crate `mata-types`.

use std::collections::BTreeSet;
use std::iter;

use mata_types::ids::OptionalState;
use thiserror::Error;

use super::{JumpMode, LevelError, Levels, ReadAs, Transducer, UnknownLevel};
use crate::delta::{Entry, Post, PostBuilder};
use crate::{
    Automaton, Delta, Interval, Key, Level, LimitExceeded, Limits, Run, SparseSet, State, Symbol,
};

/// Why a transducer cannot lose levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum ProjectionError {
    /// There is no level to project out.
    #[error("there is no level to project out")]
    NoLevels,
    /// No level would stay.
    #[error("Cannot project out all levels of the NFT.")]
    AllLevels,
    /// The transducer does not have one of the levels.
    #[error(transparent)]
    UnknownLevel(#[from] UnknownLevel),
}

impl<K: Key> Transducer<K> {
    /// The transducer with more tapes, from which it reads any one symbol in every round through the levels.
    ///
    /// The `new_levels` are numbers of levels of the result. The old levels take the other numbers in their old order,
    /// so after [`project_out`](Transducer::project_out) of the same levels, the transducer accepts the old tuples.
    ///
    /// A jump over a new level becomes a path. If the path reads the symbol of the jump again after such a level, there
    /// is a path for every symbol of an interval, as several transitions under an interval can read different symbols.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft};
    ///
    /// // Accepts the word a, and then relates it to every word of one symbol.
    /// let nft = Nft::from(Nfa::from_word(b"a"));
    /// let nft = nft.with_inserted_levels([1])?;
    /// assert!(nft.accepts([b"a", b"b"]));
    /// assert!(!nft.accepts([b"b", b"b"]));
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - [`TooMany`](LevelError::TooMany) if there are more than [`MAX_LEVELS`](Level::MAX_LEVELS) old and new levels.
    /// - [`Unknown`](LevelError::Unknown) if one of the `new_levels` is not below the number of old and new levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn with_inserted_levels(
        &self,
        new_levels: impl IntoIterator<Item: Into<Level>>,
    ) -> Result<Transducer<K>, LevelError> {
        self.read_as(JumpMode::default())
            .with_inserted_levels(&to_levels(new_levels))
    }

    /// The transducer with the new tape `new_level`, from which it reads any one symbol in every round.
    ///
    /// The old levels from there on get the next number. If `new_level` is above the number of old levels, the levels
    /// in between are new too.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// let nft = Nft::identity(b"a", 2)?;
    /// assert_eq!(nft.with_inserted_level(0)?.levels().num_levels(), 3);
    /// assert_eq!(nft.with_inserted_level(6)?.levels().num_levels(), 7);
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`TooMany`](LevelError::TooMany) if there are more than [`MAX_LEVELS`](Level::MAX_LEVELS) old and new levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn with_inserted_level(
        &self,
        new_level: impl Into<Level>,
    ) -> Result<Transducer<K>, LevelError> {
        self.read_as(JumpMode::default())
            .with_inserted_level(new_level.into())
    }

    /// The transducer that reads only the other tapes.
    ///
    /// It accepts the tuples of this one without the words of the given `levels`, and the levels that stay are numbered
    /// anew from 0 on. All its states are on accepting runs.
    ///
    /// ```
    /// use mata_core::{Nfa, Nft};
    ///
    /// // Relates a to b.
    /// let nft = Nft::from_interleaved(Nfa::from_word(b"ab"), 2)?;
    ///
    /// let output = nft.project_out([0])?;
    /// assert_eq!(output.levels().num_levels(), 1);
    /// assert!(output.automaton().accepts(b"b"));
    /// assert!(!output.automaton().accepts(b"a"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`ProjectionError`] if there are no `levels`, if none would stay, or if one of them does not exist.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn project_out(
        &self,
        levels: impl IntoIterator<Item: Into<Level>>,
    ) -> Result<Transducer<K>, ProjectionError> {
        self.read_as(JumpMode::default())
            .project_out(&to_levels(levels))
    }

    /// The transducer that reads only the tapes of the given `levels`, in their old order.
    ///
    /// This does the same as [`project_out`](Transducer::project_out) of the other levels. If there are none, the
    /// result is a copy of this transducer.
    ///
    /// ```
    /// use mata_core::{Nfa, Nft};
    ///
    /// // Relates a to b.
    /// let nft = Nft::from_interleaved(Nfa::from_word(b"ab"), 2)?;
    ///
    /// let input = nft.project_to([0])?;
    /// assert_eq!(input.levels().num_levels(), 1);
    /// assert!(input.automaton().accepts(b"a"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`ProjectionError`] if there are no `levels` or if one of them does not exist.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn project_to(
        &self,
        levels: impl IntoIterator<Item: Into<Level>>,
    ) -> Result<Transducer<K>, ProjectionError> {
        self.read_as(JumpMode::default())
            .project_to(&to_levels(levels))
    }
}

struct Insertion<K: Key> {
    mode: JumpMode,
    /// For every level of the result, whether it is new.
    is_new: Vec<bool>,
    /// For every level of the result, the first old one after it, or the number of levels if there is none.
    next_old: Vec<usize>,
    posts: Vec<Post<K>>,
    levels: Levels,
    /// The targets of one entry, here to save allocations.
    targets: Vec<State>,
    /// The transitions of one state, here for the same reason.
    moves: Vec<(K, State)>,
    builder: K::Builder,
}

impl<K: Key> Insertion<K> {
    fn new(ReadAs { nft, mode }: ReadAs<'_, K>, is_new: Vec<bool>) -> Insertion<K> {
        let num_levels = is_new.len();
        let mut next_old = vec![num_levels; num_levels];

        for level in (1..num_levels).rev() {
            next_old[level - 1] = if is_new[level] {
                next_old[level]
            } else {
                level
            };
        }

        let mut numbers = (0..)
            .zip(&is_new)
            .filter(|&(_, &is_new)| !is_new)
            .map(|(level, _)| Level::new(level))
            .collect::<Vec<_>>();

        // Runs still start and end on level 0.
        numbers[0] = Level::ZERO;
        let old_levels = nft.levels.iter().map(|level| numbers[level.index()]);
        let mut levels = Levels::new(num_levels, old_levels);
        levels.extend_to(nft.num_states());

        Insertion {
            mode,
            is_new,
            next_old,
            posts: vec![Post::new(); nft.num_states()],
            levels,
            targets: Vec::new(),
            moves: Vec::new(),
            builder: K::Builder::default(),
        }
    }

    /// The transducer with the new levels.
    //
    // As a part of its caller, the loop would be slower.
    #[inline(never)]
    fn run(mut self, nft: &Transducer<K>) -> Transducer<K> {
        for (source, post) in nft.automaton.delta.posts().iter().enumerate() {
            self.insert_into(State::from_index(source), post);
        }

        Transducer {
            automaton: nft.automaton.with_delta(Delta::from_posts(self.posts)),
            levels: self.levels,
        }
    }

    /// Gives the state `source` its transitions in `post`, which read from the new levels too.
    fn insert_into(&mut self, mut source: State, post: &Post<K>) {
        // The C++ API can leave entries without targets.
        if post.successors().next().is_none() {
            return;
        }

        let mut level = self.levels.level(source).index();

        // Before the first old level, all transitions read the same.
        if self.is_new[level] {
            level = self.next_old[level];
            let inner = self.add_state(level, Post::new());
            self.posts[source] = single(Symbol::DONT_CARE.into(), inner);
            source = inner;
        }

        if post
            .moves()
            .any(|(key, target)| self.is_split(level, key, target))
        {
            self.posts[source] = self.split_intervals(level, post);
            return;
        }

        let mut inserted = Post::with_capacity(post.len());

        for entry in post {
            for &target in entry.targets() {
                let next = self.push_path(level, entry.key(), target);
                self.targets.push(next);
            }

            if !self.targets.is_empty() {
                self.targets.sort_unstable();
                inserted.push(Entry::from_sorted(entry.key(), &self.targets));
                self.targets.clear();
            }
        }

        self.posts[source] = inserted;
    }

    /// The post for the transitions in `post` from an old `level`, with a path for each symbol of an interval that a
    /// path has to read more than once.
    fn split_intervals(&mut self, level: usize, post: &Post<K>) -> Post<K> {
        for (key, target) in post.moves() {
            if self.is_split(level, key, target) {
                for symbol in Interval::between(key.first_symbol(), key.last_symbol()).symbols() {
                    let next = self.push_path(level, symbol.into(), target);
                    self.moves.push((symbol.into(), next));
                }
            } else {
                let next = self.push_path(level, key, target);
                self.moves.push((key, next));
            }
        }

        self.moves.sort_unstable();
        let split = self.builder.build_sorted(&self.moves);
        self.moves.clear();

        split
    }

    /// Whether a transition under `key` from an old `level` to `target` becomes a path for each symbol of `key`, since
    /// a path would read the symbol more than once.
    fn is_split(&self, level: usize, key: K, target: State) -> bool {
        key.first_symbol() < key.last_symbol()
            && self.mode != JumpMode::AppendDontCares
            && self.next_old[level] < self.levels.end(self.levels.level(target))
    }

    /// Adds the states between a transition under `key` from an old `level` and `target`, if it needs any, and returns
    /// the first one or else the target.
    fn push_path(&mut self, level: usize, key: K, target: State) -> State {
        let end = self.levels.end(self.levels.level(target));
        let mut level = self.next_level(level, key);

        if level >= end {
            return target;
        }

        let first = State::from_index(self.posts.len());

        while level < end {
            let next_level = self.next_level(level, key);

            let next = if next_level < end {
                State::from_index(self.posts.len() + 1)
            } else {
                target
            };

            let read = if self.is_new[level] {
                Symbol::DONT_CARE.into()
            } else {
                self.mode.symbol_after(key)
            };

            self.add_state(level, single(read, next));
            level = next_level;
        }

        first
    }

    /// The highest level to which one transition from `level` can lead if it stands for a jump under `key` and for any
    /// symbols on the new levels.
    fn next_level(&self, level: usize, key: K) -> usize {
        let reads_any_after =
            self.is_new[level] || self.mode == JumpMode::AppendDontCares && !key.is_epsilon();

        if reads_any_after {
            self.next_old[level]
        } else {
            level + 1
        }
    }

    fn add_state(&mut self, level: usize, post: Post<K>) -> State {
        let state = State::from_index(self.posts.len());
        self.levels.set(state, Level::from_index(level));
        self.posts.push(post);

        state
    }
}

/// The states that a run reaches from one state while it reads only from levels that go.
struct Closure {
    /// For every state the last one that had it in its closure.
    last_source: Vec<OptionalState>,
    stack: Vec<State>,
    /// The states of the closure on levels that stay.
    kept: Vec<State>,
}

/// Where the states of a level go.
#[derive(Clone, Copy, Debug)]
struct Destination {
    /// The first level from this one on that stays, or the number of levels if there is none.
    next_kept: usize,
    /// The new number of that level, or level 0 if there is none.
    level: Level,
}

impl Destination {
    fn of_levels(is_kept: &[bool]) -> Vec<Destination> {
        let kept = (0..is_kept.len()).filter(|&level| is_kept[level]);
        let mut destinations = Vec::with_capacity(is_kept.len());

        for (next_kept, level) in kept.zip((0..).map(Level::new)) {
            destinations.resize(next_kept + 1, Destination { next_kept, level });
        }

        let end = Destination {
            next_kept: is_kept.len(),
            level: Level::ZERO,
        };
        destinations.resize(is_kept.len(), end);

        destinations
    }
}

/// Builds the result from the initial states on, so all its states are on accepting runs.
///
/// A state on a level that goes takes the transitions of the states that it reaches while a run reads only from such
/// levels.
struct Projection<'a, K: Key> {
    nft: &'a Transducer<K>,
    mode: JumpMode,
    /// For every old level where its states go.
    destinations: Vec<Destination>,
    /// For every old state whether a run from it reaches a final one.
    is_useful: Vec<bool>,
    closure: Closure,
    /// For every old state the new one that accepts the same, if there is one so far.
    new_states: Vec<OptionalState>,
    /// The new states without a post, and where their moves start.
    stack: Vec<(State, usize)>,
    /// The moves of these states, with old targets.
    moves: Vec<(K, State)>,
    posts: Vec<Post<K>>,
    levels: Levels,
    finals: SparseSet,
}

impl<'a, K: Key> Projection<'a, K> {
    fn new(ReadAs { nft, mode }: ReadAs<'a, K>, is_kept: &[bool]) -> Projection<'a, K> {
        let num_kept = is_kept.iter().filter(|&&is_kept| is_kept).count();

        Projection {
            nft,
            mode,
            destinations: Destination::of_levels(is_kept),
            is_useful: nft.automaton.terminating_marks(&nft.automaton.finals),
            closure: Closure {
                last_source: vec![OptionalState::NONE; nft.num_states()],
                stack: Vec::new(),
                kept: Vec::new(),
            },
            new_states: vec![OptionalState::NONE; nft.num_states()],
            stack: Vec::new(),
            moves: Vec::new(),
            posts: Vec::new(),
            levels: Levels::empty(num_kept),
            finals: SparseSet::new(),
        }
    }

    fn run(mut self) -> Transducer<K> {
        let mut initial = SparseSet::new();

        for &state in &self.nft.automaton.initial {
            if self.is_useful[state] {
                initial.insert(self.state_of(state));
            }
        }

        let mut moves = Vec::new();
        let mut builder = K::Builder::default();

        while let Some((state, first_move)) = self.stack.pop() {
            moves.clear();
            moves.extend(self.moves.drain(first_move..));

            for (_, target) in &mut moves {
                *target = self.state_of(*target);
            }

            moves.sort_unstable();
            self.posts[state] = builder.build_sorted(&moves);
        }

        Transducer {
            automaton: Automaton {
                delta: Delta::from_posts(self.posts),
                initial,
                finals: self.finals,
            },
            levels: self.levels,
        }
    }

    /// The new state that accepts the same as the useful state `state`.
    fn state_of(&mut self, state: State) -> State {
        if let Some(new_state) = self.new_states[state].get() {
            return new_state;
        }

        let first_move = self.moves.len();
        let is_final = self.find_closure(state);

        let new_state = match self.closure.kept[..] {
            // Otherwise a state with many transitions to states that all lead back to it would have many copies.
            [kept]
                if kept != state
                    && self.moves.len() == first_move
                    && self.nft.automaton.finals.contains(kept) == is_final =>
            {
                self.state_of(kept)
            }
            _ => self.add_state(state, first_move, is_final),
        };

        self.new_states[state] = new_state.into();

        new_state
    }

    /// Finds the closure of `source`, which is only the state itself if its level stays, and says whether it has a
    /// final state. The transitions that leave it from a level that goes read from a level that stays and become moves.
    fn find_closure(&mut self, source: State) -> bool {
        let automaton = &self.nft.automaton;
        let levels = &self.nft.levels;
        let mark = OptionalState::from(source);
        let mut has_final = false;

        self.closure.kept.clear();
        self.closure.last_source[source] = mark;
        self.closure.stack.push(source);

        while let Some(state) = self.closure.stack.pop() {
            has_final |= automaton.finals.contains(state);
            let level = levels.level(state).index();
            let next_kept = self.destinations[level].next_kept;

            if next_kept == level {
                self.closure.kept.push(state);
                continue;
            }

            for entry in &automaton.delta[state] {
                for &target in entry.targets() {
                    if !self.is_useful[target] {
                        continue;
                    }

                    if levels.end(levels.level(target)) > next_kept {
                        let key = self.mode.symbol_after(entry.key());
                        self.moves.push((key, target));
                    } else if self.closure.last_source[target] != mark {
                        self.closure.last_source[target] = mark;
                        self.closure.stack.push(target);
                    }
                }
            }
        }

        has_final
    }

    /// Adds the state for the old one of the current closure, whose moves from `first_move` on are followed by the
    /// transitions of the states on levels that stay.
    fn add_state(&mut self, state: State, first_move: usize, is_final: bool) -> State {
        for &kept in &self.closure.kept {
            let level = self.nft.levels.level(kept);

            // The C++ API can make transitions that lead to the same or to a lower level. They read nothing and do not
            // stay.
            let moves = self.nft.automaton.delta[kept]
                .moves()
                .filter(|&(_, target)| {
                    self.is_useful[target] && level.can_lead_to(self.nft.levels.level(target))
                });

            self.moves.extend(moves);
        }

        let new_state = State::from_index(self.posts.len());
        let level = self.nft.levels.level(state);
        self.posts.push(Post::new());
        self.levels.push(self.destinations[level.index()].level);
        self.stack.push((new_state, first_move));

        if is_final {
            self.finals.insert(new_state);
        }

        new_state
    }
}

/// With fewer levels, groups do not pay.
const MIN_LEVELS: usize = 64;

/// The levels of a transducer in groups of levels in a row.
///
/// Level 0, the levels of states and those that an operation names are groups of their own, and all levels between two
/// of these are one group. A transition reads from all levels of a group or from none, and only what it reads from the
/// level of its source can differ from the rest. So one level can stand for a group.
///
/// Operations that keep something for each level or take a step for each level run on a transducer that has one level
/// for each group if there are many more levels than states.
pub(super) struct LevelGroups {
    /// The first level of each group, sorted.
    starts: Vec<Level>,
}

impl LevelGroups {
    /// Whether a transducer with `levels` has so many of them that groups pay in an operation that names `num_named`
    /// levels.
    ///
    /// They do not pay a second time for the transducer with one level for each group.
    #[inline]
    pub(super) fn pay_for(levels: &Levels, num_named: usize) -> bool {
        let max_groups = 1 + 2 * (levels.len() + num_named);
        levels.num_levels() >= MIN_LEVELS + max_groups
    }

    /// The groups of [`new`](LevelGroups::new) if they pay.
    #[inline]
    pub(super) fn of_many(levels: &Levels, named: &[Level]) -> Option<LevelGroups> {
        LevelGroups::pay_for(levels, named.len()).then(|| LevelGroups::new(levels, named))
    }

    /// The groups for a transducer with `levels` and an operation that names the levels `named`.
    pub(super) fn new(levels: &Levels, named: &[Level]) -> LevelGroups {
        let used = levels.iter().chain(named).copied();
        let used = used.flat_map(|level| [level, levels.after(level)]);
        // The C++ API can leave states on levels that there are not.
        let used = used.filter(|level| level.index() < levels.num_levels());
        let mut starts = [Level::ZERO].into_iter().chain(used).collect::<Vec<_>>();
        starts.sort_unstable();
        starts.dedup();

        LevelGroups { starts }
    }

    /// The first level of each group, sorted.
    pub(super) fn starts(&self) -> &[Level] {
        &self.starts
    }

    /// The level that stands for the group of `level`.
    fn group(&self, level: Level) -> Level {
        Level::from_index(self.starts.partition_point(|&start| start <= level) - 1)
    }

    /// The same for each of `levels`.
    pub(super) fn groups(&self, levels: &[Level]) -> Vec<Level> {
        levels.iter().map(|&level| self.group(level)).collect()
    }

    /// The transducer with one level for each group.
    pub(super) fn merge_levels<K: Key>(&self, nft: &Transducer<K>) -> Transducer<K> {
        let levels = nft.levels.iter().map(|&level| self.group(level));
        let levels = Levels::new(self.starts.len(), levels);

        Transducer {
            automaton: nft.automaton.clone(),
            levels,
        }
    }

    /// The run of a transducer with `num_levels` levels that reads from each level of a group what `run` reads from the
    /// one that stands for it, unless its word is longer than a path within `limits`.
    pub(super) fn split_run(
        &self,
        run: &Run<Option<State>>,
        num_levels: usize,
        limits: &Limits,
    ) -> Result<Run<Option<State>>, LimitExceeded> {
        let ends = self.starts.iter().skip(1).map(|level| level.index());
        let ends = ends.chain([num_levels]);
        let starts = self.starts.iter().map(|level| level.index());
        let lens = starts.zip(ends).map(|(start, end)| end - start);
        let lens = lens.cycle().take(run.word.len());

        let len = lens.clone().fold(0, usize::saturating_add);
        limits.check_word(len)?;

        let word = run.word.iter().zip(lens.clone());
        let word = word.flat_map(|(&symbol, len)| iter::repeat_n(symbol, len));

        // Only jumps pass the levels of a group after its first one.
        let states = run.path.iter().zip(lens.chain([1]));
        let path =
            states.flat_map(|(&state, len)| iter::once(state).chain(iter::repeat_n(None, len - 1)));

        Ok(Run {
            word: word.collect(),
            path: path.collect(),
        })
    }
}

impl<K: Key> ReadAs<'_, K> {
    /// Does the same as [`with_inserted_levels`](Transducer::with_inserted_levels) for jumps that read what the mode
    /// says.
    ///
    /// # Errors
    ///
    /// The errors of `with_inserted_levels`.
    pub fn with_inserted_levels(self, new_levels: &[Level]) -> Result<Transducer<K>, LevelError> {
        if new_levels.is_empty() {
            return Ok(self.nft.clone());
        }

        let sorted_levels = sorted(new_levels);
        let num_levels = sum_of_levels(self.nft.levels.num_levels(), sorted_levels.len())?;
        check_known(new_levels, num_levels)?;

        if LevelGroups::pay_for(&self.nft.levels, new_levels.len()) {
            return self.insert_among_many(&sorted_levels);
        }

        let is_new = marked(new_levels, num_levels);

        Ok(Insertion::new(self, is_new).run(self.nft))
    }

    /// Does the same as [`with_inserted_level`](Transducer::with_inserted_level) for jumps that read what the mode
    /// says.
    ///
    /// # Errors
    ///
    /// The errors of `with_inserted_level`.
    pub fn with_inserted_level(self, new_level: Level) -> Result<Transducer<K>, LevelError> {
        let num_old_levels = self.nft.levels.num_levels();
        let num_levels = sum_of_levels(num_old_levels.max(new_level.index()), 1)?;

        let inserted_level = Level::from_index(new_level.index().min(num_old_levels));
        let mut inserted = self.with_inserted_levels(&[inserted_level])?;

        // The transitions from the last level read the same from all new ones.
        inserted.levels.set_num_levels(num_levels);

        Ok(inserted)
    }

    /// Does the same as [`with_inserted_levels`](ReadAs::with_inserted_levels) with sorted levels for a transducer with
    /// many more levels than states.
    fn insert_among_many(self, new_levels: &[Level]) -> Result<Transducer<K>, LevelError> {
        let num_old_levels = self.nft.levels.num_levels();

        // The old level that comes after each new one, or the number of old levels if there is none.
        let next_old = (0..)
            .zip(new_levels)
            .map(|(num_new, level)| Level::from_index(level.index() - num_new))
            .collect::<Vec<_>>();

        let num_followed = next_old.partition_point(|level| level.index() < num_old_levels);
        let groups = LevelGroups::new(&self.nft.levels, &next_old[..num_followed]);

        let old_levels = groups.starts().iter().map(|&start| {
            let num_new_before = next_old.partition_point(|&next| next <= start);
            Level::from_index(start.index() + num_new_before)
        });

        let mut levels = new_levels
            .iter()
            .copied()
            .chain(old_levels)
            .collect::<Vec<_>>();

        levels.sort_unstable();

        let new_groups = new_levels
            .iter()
            .map(|level| Level::from_index(levels.partition_point(|other| other < level)))
            .collect::<Vec<_>>();

        let inserted = groups
            .merge_levels(self.nft)
            .read_as(self.mode)
            .with_inserted_levels(&new_groups)?;

        Ok(inserted.with_new_levels(num_old_levels + new_levels.len(), &levels))
    }

    /// Does the same as [`project_out`](Transducer::project_out) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `project_out`.
    pub fn project_out(self, levels: &[Level]) -> Result<Transducer<K>, ProjectionError> {
        let num_levels = self.nft.levels.num_levels();
        check_known(levels, num_levels)?;

        if levels.is_empty() {
            return Err(ProjectionError::NoLevels);
        }

        if let Some(groups) = LevelGroups::of_many(&self.nft.levels, levels) {
            let projection = groups
                .merge_levels(self.nft)
                .read_as(self.mode)
                .project_out(&groups.groups(levels))?;

            let removed = sorted(levels);
            let kept = groups.starts().iter().filter_map(|&start| {
                let num_removed = removed.binary_search(&start).err()?;
                Some(Level::from_index(start.index() - num_removed))
            });

            let num_kept = num_levels - removed.len();

            return Ok(projection.with_new_levels(num_kept, &kept.collect::<Vec<_>>()));
        }

        let is_removed = marked(levels, num_levels).into_iter();
        let is_kept = is_removed.map(|is_removed| !is_removed);

        self.keep_levels(&is_kept.collect::<Vec<_>>())
    }

    /// Does the same as [`project_to`](Transducer::project_to) for jumps that read what the mode says.
    ///
    /// # Errors
    ///
    /// The errors of `project_to`.
    pub fn project_to(self, levels: &[Level]) -> Result<Transducer<K>, ProjectionError> {
        check_known(levels, self.nft.levels.num_levels())?;

        // The levels between those that stay are gone, so each group that stays has its new level.
        if let Some(groups) = LevelGroups::of_many(&self.nft.levels, levels) {
            return groups
                .merge_levels(self.nft)
                .read_as(self.mode)
                .project_to(&groups.groups(levels));
        }

        let is_kept = marked(levels, self.nft.levels.num_levels());

        if is_kept.contains(&false) {
            self.keep_levels(&is_kept)
        } else {
            Ok(self.nft.clone())
        }
    }

    fn keep_levels(self, is_kept: &[bool]) -> Result<Transducer<K>, ProjectionError> {
        if is_kept.contains(&true) {
            Ok(Projection::new(self, is_kept).run())
        } else {
            Err(ProjectionError::AllLevels)
        }
    }
}

/// The post with one transition.
fn single<K: Key>(key: K, target: State) -> Post<K> {
    Post::from_entry(Entry::with_target(key, target))
}

impl<K: Key> Transducer<K> {
    /// The transducer with `num_levels` levels and each state on the one that `new_levels` has for its level.
    pub(super) fn with_new_levels(self, num_levels: usize, new_levels: &[Level]) -> Transducer<K> {
        let levels = self.levels.iter().map(|level| new_levels[level.index()]);
        let levels = Levels::new(num_levels, levels);

        Transducer {
            automaton: self.automaton,
            levels,
        }
    }
}

fn to_levels(levels: impl IntoIterator<Item: Into<Level>>) -> Vec<Level> {
    levels.into_iter().map(Into::into).collect()
}

/// Checks that each of `levels` is below `num_levels`.
fn check_known(levels: &[Level], num_levels: usize) -> Result<(), UnknownLevel> {
    match levels.iter().find(|level| level.index() >= num_levels) {
        Some(&level) => Err(UnknownLevel { level, num_levels }),
        None => Ok(()),
    }
}

/// The levels in increasing order, each of them once.
fn sorted(levels: &[Level]) -> Vec<Level> {
    let levels = levels.iter().copied().collect::<BTreeSet<_>>();
    levels.into_iter().collect()
}

/// For every level below `num_levels`, whether it is one of `levels`.
fn marked(levels: &[Level], num_levels: usize) -> Vec<bool> {
    let mut marks = vec![false; num_levels];

    for level in levels {
        marks[level.index()] = true;
    }

    marks
}

/// Checks that `num_levels` levels are not too many for a transducer.
#[inline]
pub(super) fn check_limit(num_levels: usize) -> Result<(), LevelError> {
    Levels::empty(num_levels).check_limit()
}

/// The sum of two numbers of levels, unless it is too large for a transducer.
pub(super) fn sum_of_levels(num_levels: usize, num_others: usize) -> Result<usize, LevelError> {
    // A sum above 32 bits can be too large for `usize` too.
    let num_levels = num_levels
        .checked_add(num_others)
        .ok_or(LevelError::TooMany {
            num_levels: usize::MAX,
        })?;

    check_limit(num_levels)?;

    Ok(num_levels)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::*;

    const NUM_LEVELS: usize = 1000;

    fn groups(levels: &[u32], named: &[u32]) -> Vec<u32> {
        let levels = Levels::new(NUM_LEVELS, levels.iter().copied().map(Level::new));
        let named = named.iter().copied().map(Level::new).collect::<Vec<_>>();
        let groups = LevelGroups::of_many(&levels, &named).unwrap();

        for (index, &start) in groups.starts().iter().enumerate() {
            assert_eq!(groups.group(start), Level::from_index(index));
        }

        let grouped = Levels::new(groups.starts().len(), groups.groups(&levels));
        assert!(LevelGroups::of_many(&grouped, &groups.groups(&named)).is_none());

        groups.starts().iter().copied().map(u32::from).collect()
    }

    #[test]
    fn starts_of_groups() {
        assert_eq!(groups(&[], &[]), [0]);
        assert_eq!(groups(&[0, 0], &[]), [0, 1]);
        assert_eq!(groups(&[0, 7, 8], &[20]), [0, 1, 7, 8, 9, 20, 21]);
        assert_eq!(groups(&[7], &[999]), [0, 7, 8, 999]);

        let levels = Levels::new(NUM_LEVELS, [0, 7]);
        let groups = LevelGroups::new(&levels, &[]);
        assert_eq!(
            groups.groups(&[1, 6, 7, 8, 999].map(Level::new)),
            [1, 1, 2, 3, 3].map(Level::new)
        );
    }

    #[test]
    fn sums_of_levels() {
        assert_eq!(sum_of_levels(2, 3), Ok(5));
        assert_eq!(
            sum_of_levels(Level::MAX_LEVELS - 1, 1),
            Ok(Level::MAX_LEVELS)
        );

        for (num_levels, num_others) in [
            (Level::MAX_LEVELS, 1),
            (1, Level::MAX_LEVELS),
            (usize::MAX, usize::MAX),
        ] {
            let error = sum_of_levels(num_levels, num_others).unwrap_err();
            assert_matches!(error, LevelError::TooMany { .. });
        }
    }
}
