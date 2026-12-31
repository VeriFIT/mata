//! Composition on one common level of each transducer.
//!
//! `FastComposer` builds the result, one pair of places after the other, and `compose_in_turns` does so from both ends.

use std::collections::VecDeque;

use mata_types::LimitReached;
use mata_types::collections::pair_table::PairTable;
use rustc_hash::FxHashMap;

use super::draft::{Draft, Generated, normalize};
use super::operand::{Ahead, Operand, Reader};
use super::{Composition, CompositionKey, CompositionNormalization, Side};
use crate::delta::{Entry, Post};
use crate::nft::{JumpMode, Nft, Transducer};
use crate::{Key, Level, LimitExceeded, Limits, SparseSet, State, Symbol};

/// The states that each direction may build in its first turn. Most compositions need fewer.
const FIRST_TURN: usize = 1 << 16;

/// Which transducer may read a round alone, while the other one stays in its state.
///
/// The rounds that the two read alone commute, so a composition that tries all orders builds a grid of states for a
/// single tuple of words. The one order kept here is the left transducer first, and after a round of the right one the
/// left one has to wait for a round that they read together. This is the sequencing filter for the composition with
/// epsilon transitions (Mohri, Weighted Automata Algorithms, <https://cs.nyu.edu/~mohri/pub/nway.pdf>; Allauzen,
/// Riley, Schalkwyk, Filters for Efficient Composition of Weighted Finite-State Transducers,
/// <https://doi.org/10.1007/978-3-642-18098-9_4>).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Alone {
    Any,
    /// Only the right one, which has just read a round alone.
    Right,
}

/// A round that `reader` reads alone, while the other transducer waits in a state on level 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Round {
    reader: Side,
    waiting: State,
    /// What may happen after the round.
    next: Alone,
}

/// A point inside of a round of `reader`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Inside {
    round: Round,
    place: State,
    level: Level,
}

/// The states inside of rounds that one transducer reads alone.
#[derive(Debug, Default)]
struct Waiting {
    states: FxHashMap<Inside, State>,
    /// The states of the current round whose transitions are missing, each with the place of the reading transducer.
    reached: Vec<(State, State)>,
}

/// A pair of places and its state in the result.
#[derive(Clone, Copy, Debug)]
struct Pair {
    left: State,
    right: State,
    state: State,
    alone: Alone,
}

/// The pairs that were found so far.
#[derive(Debug)]
struct Pairs<'a, K: CompositionKey> {
    left_finals: &'a SparseSet,
    right_finals: &'a SparseSet,
    states: PairTable,
    /// The states for [`Right`](Alone::Right). Most compositions have none.
    states_after_right: FxHashMap<(State, State), State>,
    /// The pairs that are not expanded. They come out breadth-first, so pairs on the same levels follow each other.
    queue: VecDeque<Pair>,
    draft: Draft<K>,
    /// With more states, no more pairs of several places are added, as the result is too large.
    most_states: usize,
}

impl<'a, K: CompositionKey> Pairs<'a, K> {
    /// The pairs of initial states.
    fn new(
        left: Operand<'a, K>,
        right: Operand<'a, K>,
        draft: Draft<K>,
        most_states: usize,
    ) -> Pairs<'a, K> {
        let mut pairs = Pairs {
            left_finals: &left.nft.automaton.finals,
            right_finals: &right.nft.automaton.finals,
            states: PairTable::new(left.num_places(), right.num_places()),
            states_after_right: FxHashMap::default(),
            queue: VecDeque::new(),
            draft,
            most_states,
        };

        for &left in &left.nft.automaton.initial {
            for &right in &right.nft.automaton.initial {
                let state = pairs.state_of(left, right, Level::ZERO, Alone::Any);
                pairs.draft.initial.insert(state);
            }
        }

        pairs
    }

    /// Whether all pairs are expanded and none was left out.
    fn is_complete(&self) -> bool {
        self.queue.is_empty() && self.draft.num_states() <= self.most_states
    }

    /// The state for a pair, a new one on `level` if it has none.
    ///
    /// Only pairs on level 0 differ by `alone`.
    fn state_of(&mut self, left: State, right: State, level: Level, alone: Alone) -> State {
        self.state_or(left, right, level, alone, |new| new)
    }

    /// The same, but a pair without a state gets the one that `choose` returns, which can be that of another pair. The
    /// argument of `choose` is the new one.
    #[inline]
    fn state_or(
        &mut self,
        left: State,
        right: State,
        level: Level,
        alone: Alone,
        choose: impl FnOnce(State) -> State,
    ) -> State {
        debug_assert!(level == Level::ZERO || alone == Alone::Any);

        let new = self.draft.next_state();

        let state = match alone {
            Alone::Any => self
                .states
                .get_or_insert_with(left, right, move || choose(new)),
            Alone::Right => *self
                .states_after_right
                .entry((left, right))
                .or_insert_with(move || choose(new)),
        };

        if state == new {
            let pair = Pair {
                left,
                right,
                state,
                alone,
            };

            self.add(pair, level);
        }

        state
    }

    /// Adds a new pair and its state.
    fn add(&mut self, pair: Pair, level: Level) {
        self.draft.add_state(level);
        self.queue.push_back(pair);

        if level == Level::ZERO
            && self.left_finals.contains(pair.left)
            && self.right_finals.contains(pair.right)
        {
            self.draft.finals.insert(pair.state);
        }
    }

    /// Adds to the targets of the next entry the states on `level` for the pairs of `mover`, a place that belongs to
    /// `side`, and each place in `others`.
    #[inline]
    fn add_states(&mut self, side: Side, mover: State, others: &[State], level: Level) {
        if self.draft.num_states() > self.most_states {
            return;
        }

        for &other in others {
            let (left, right) = side.order(mover, other);
            let state = self.state_of(left, right, level, Alone::Any);
            self.draft.targets.push(state);
        }
    }
}

/// The states of pairs that others can share, see [`Shared`](RoundEnds::Shared).
#[derive(Debug)]
struct SharedEnds {
    /// A right state with the same transitions for each one.
    representatives: Vec<State>,
    /// The states that a single `p` and `r` determine, which most of them do.
    by_pair: PairTable,
    by_pairs: FxHashMap<Vec<(State, State)>, State>,
    /// All `p` and `r` for the next state.
    pairs: Vec<(State, State)>,
}

impl SharedEnds {
    /// The size of the result from which on states are shared.
    ///
    /// A smaller result shares few of them, and finding these takes longer than building it.
    const MIN_STATES: usize = 1 << 12;

    /// The most pairs of targets that are collected for a state. With more of them, it is not shared.
    ///
    /// Two lists of targets have as many pairs as the product of their lengths, even if the result has few states.
    const MAX_PAIRS: usize = 1 << 16;

    /// Nothing if too few states of the right transducer have the same transitions.
    fn new<K: Key>(readers: &[Reader<'_, K>; 2]) -> Option<SharedEnds> {
        let [left, right] = readers.each_ref().map(|reader| reader.operand);
        let mut first_with = FxHashMap::default();
        let mut num_single = 0;

        let representatives = State::first(right.num_places())
            .map(|place| {
                if let [entry] = &**right.post(place)
                    && let &[target] = entry.targets()
                    && right.level(place) != Level::ZERO
                {
                    num_single += 1;
                    *first_with.entry((target, entry.key())).or_insert(place)
                } else {
                    place
                }
            })
            .collect();

        (first_with.len() * 3 < num_single * 2).then(|| SharedEnds {
            representatives,
            by_pair: PairTable::new(left.num_places(), right.num_places()),
            by_pairs: FxHashMap::default(),
            pairs: Vec::new(),
        })
    }

    /// The state for the pair of two places with these transitions, which is `new` if no pair before had the same ones.
    fn state_of<K: CompositionKey>(
        &mut self,
        left: &Post<K>,
        right: &Post<K>,
        new: State,
    ) -> State {
        // Such a pair can read more symbols than the two have in common.
        if !left.dont_care_targets().is_empty() || !right.dont_care_targets().is_empty() {
            return new;
        }

        self.pairs.clear();

        for left in left.letters() {
            for right in left.key().overlapping(right) {
                for &r in right.targets() {
                    let r = self.representatives[r];

                    for &p in left.targets() {
                        self.pairs.push((p, r));
                    }

                    if self.pairs.len() > SharedEnds::MAX_PAIRS {
                        return new;
                    }
                }
            }
        }

        if self.pairs.len() > 1 {
            self.pairs.sort_unstable();
            self.pairs.dedup();
        }

        if let &[(p, r)] = self.pairs.as_slice() {
            self.by_pair.get_or_insert_with(p, r, || new)
        } else if let Some(&state) = self.by_pairs.get(&self.pairs) {
            state
        } else {
            self.by_pairs.insert(self.pairs.clone(), new);
            new
        }
    }
}

/// How pairs before the last level of a round get their states.
///
/// Pairs can share a state if the two transducers have two levels each, and the common level is the output of the left
/// one and the input of the right one and disappears. A pair of a left state on level 1 and a right state on level 0
/// only reads the common level then. If the left one goes to `p` and the right one to `r` under the same symbol, the
/// state of the pair can go wherever `r` can go. So all such `p` and `r` determine its transitions, and any state with
/// the same transitions as `r` can stand for it.
///
/// If the right transducer replaces words, most of its states on level 1 have the same transitions as others, and the
/// result would get a state for nearly every transition otherwise.
#[derive(Debug)]
enum RoundEnds {
    /// Every pair has its own state.
    Separate,
    /// The same as long as the result is small.
    SeparateAtFirst,
    Shared(SharedEnds),
}

impl RoundEnds {
    fn new<K: CompositionKey>(
        [left, right]: &[Reader<'_, K>; 2],
        composition: Composition<'_>,
    ) -> RoundEnds {
        let can_share = !composition.keeps_levels
            && (left.num_before(), left.num_after()) == (1, 0)
            && (right.num_before(), right.num_after()) == (0, 1);

        if can_share {
            RoundEnds::SeparateAtFirst
        } else {
            RoundEnds::Separate
        }
    }

    /// The state for a pair on the common levels of both transducers.
    fn state_of<K: CompositionKey>(
        &mut self,
        readers: &[Reader<'_, K>; 2],
        pairs: &mut Pairs<'_, K>,
        left: State,
        right: State,
        level: Level,
    ) -> State {
        if matches!(self, RoundEnds::SeparateAtFirst)
            && pairs.draft.num_states() >= SharedEnds::MIN_STATES
        {
            *self = SharedEnds::new(readers).map_or(RoundEnds::Separate, RoundEnds::Shared);
        }

        let [left_reader, right_reader] = readers;

        pairs.state_or(left, right, level, Alone::Any, move |new| match self {
            RoundEnds::Shared(ends) => {
                let left = left_reader.operand.post(left);
                let right = right_reader.operand.post(right);

                ends.state_of(left, right, new)
            }
            RoundEnds::Separate | RoundEnds::SeparateAtFirst => new,
        })
    }
}

/// A composition that can stop between two pairs.
///
/// In a round, the levels of the result come from the left transducer before the common level, the right one before it,
/// the common level if it is kept, the left one after it and the right one after it.
#[derive(Debug)]
pub(super) struct FastComposer<'a, K: CompositionKey> {
    /// In the order of [`Side`].
    readers: [Reader<'a, K>; 2],
    keeps_levels: bool,
    trims: bool,
    mode: JumpMode,
    /// Whether [`Alone`] matters, which takes two transducers that can read a round alone.
    is_ordered: bool,
    pairs: Pairs<'a, K>,
    round_ends: RoundEnds,
    waiting: Waiting,
    groups: K::Groups<'a>,
}

impl<'a, K: CompositionKey> FastComposer<'a, K> {
    /// The start of a composition on one level of each transducer. They have been checked, and no jump reads this level
    /// and others.
    ///
    /// It can stop anywhere once it has more than `most_states` states.
    pub(super) fn new(
        [left, right]: [Operand<'a, K>; 2],
        composition: Composition<'_>,
        mode: JumpMode,
        most_states: usize,
    ) -> FastComposer<'a, K> {
        let num_removed = if composition.keeps_levels { 1 } else { 2 };

        let draft = Draft::new(
            left.num_levels() + right.num_levels() - num_removed,
            mode,
            (composition.normalization == CompositionNormalization::Generated)
                .then(Generated::default),
        );

        let pairs = Pairs::new(left, right, draft, most_states);

        let readers = [
            Reader::new(left, composition.left_levels[0]),
            Reader::new(right, composition.right_levels[0]),
        ];

        FastComposer {
            round_ends: RoundEnds::new(&readers, composition),
            is_ordered: readers.iter().all(Reader::can_go_alone),
            readers,
            keeps_levels: composition.keeps_levels,
            trims: composition.trims(),
            mode,
            pairs,
            waiting: Waiting::default(),
            groups: Default::default(),
        }
    }

    /// The complete result, unless it exceeds one of `limits`.
    pub(super) fn compose(mut self, limits: &Limits) -> Result<Transducer<K>, LimitExceeded> {
        // The result has more states than the limits allow then.
        if self.run(self.pairs.most_states).is_err() {
            let draft = &self.pairs.draft;
            limits.check_construction(draft.num_states(), draft.initial.len())?;
        }

        Ok(self.finish())
    }

    /// Goes on until the result is complete, unless it has more than `max_states` states before.
    fn run(&mut self, max_states: usize) -> Result<(), LimitReached> {
        while self.pairs.draft.num_states() <= max_states {
            let Some(pair) = self.pairs.queue.pop_front() else {
                return Ok(());
            };

            self.expand(pair);
        }

        if self.pairs.is_complete() {
            Ok(())
        } else {
            Err(LimitReached)
        }
    }

    #[inline]
    fn reader(&self, side: Side) -> &Reader<'a, K> {
        &self.readers[side as usize]
    }

    #[inline]
    fn reader_mut(&mut self, side: Side) -> &mut Reader<'a, K> {
        &mut self.readers[side as usize]
    }

    /// Whether a transition of `mover` to its common level ends the round if the other one is on that level too.
    ///
    /// This holds if the common level disappears and is the last one of both.
    fn ends_round_at_common_level(&self, mover: Side) -> bool {
        let [left, right] = &self.readers;

        !self.keeps_levels
            && left.num_after() == 0
            && right.num_after() == 0
            && (mover == Side::Right || right.num_before() == 0)
    }

    /// Adds the transitions of the state for `pair`.
    fn expand(&mut self, pair: Pair) {
        let [left, right] = &self.readers;
        let left_level = left.operand.level(pair.left);
        let right_level = right.operand.level(pair.right);
        let is_left_at_common_level = left_level == left.common_level;
        let is_right_at_common_level = right_level == right.common_level;
        let starts_round = left_level == Level::ZERO && right_level == Level::ZERO;

        if starts_round && !self.start_round(pair) {
            return;
        }

        // A transducer on level 0 that is not at the start has finished the round.
        let mover = if !is_left_at_common_level && (left_level != Level::ZERO || starts_round) {
            Some(Side::Left)
        } else if !is_right_at_common_level {
            Some(Side::Right)
        } else {
            None
        };

        match mover {
            Some(mover) => self.copy(pair, mover),
            None => self.read_together(pair),
        }
    }

    /// Adds the rounds that one transducer reads alone from `pair`. Returns whether the two can read one together.
    fn start_round(&mut self, pair: Pair) -> bool {
        let left = self.reader_mut(Side::Left).ahead(pair.left);
        let right = self.reader_mut(Side::Right).ahead(pair.right);
        let after_right = self.after_right_alone(pair, left);
        self.skip_rounds(pair, after_right);

        if right.has_epsilon
            && let Some(alone) = after_right
        {
            self.read_alone(pair, Side::Right, alone);
        }

        if left.has_epsilon && pair.alone == Alone::Any {
            self.read_alone(pair, Side::Left, Alone::Any);
        }

        left.may_share_symbol(right)
    }

    /// What may happen after the right transducer has read a round alone from `pair`, or nothing if it may not do so.
    #[inline]
    fn after_right_alone(&self, pair: Pair, left: Ahead) -> Option<Alone> {
        if !self.is_ordered || pair.alone == Alone::Right {
            return Some(pair.alone);
        }

        let operand = self.reader(Side::Left).operand;

        // The left one could never move again otherwise.
        let can_wait = left.has_symbol() || operand.nft.automaton.finals.contains(pair.left);
        let can_go = left.has_epsilon || operand.after_skipped_round(pair.left).next().is_some();

        can_wait.then_some(if can_go { Alone::Right } else { Alone::Any })
    }

    /// Adds the transitions under `EPSILON` that pass over a whole round of one transducer.
    fn skip_rounds(&mut self, pair: Pair, after_right: Option<Alone>) {
        // A round that leads back to the pair reads nothing.
        let lefts = self
            .reader(Side::Left)
            .operand
            .after_skipped_round(pair.left)
            .filter(|&target| pair.alone == Alone::Any && target != pair.left);

        let rights = self
            .reader(Side::Right)
            .operand
            .after_skipped_round(pair.right)
            .filter(|&target| after_right.is_some() && target != pair.right);

        if lefts.clone().next().is_none() && rights.clone().next().is_none() {
            return;
        }

        let num_between = self.pairs.draft.num_levels() - 1;
        let last = self.pairs.draft.add_path(pair.state, num_between);

        for left in lefts {
            let target = self
                .pairs
                .state_of(left, pair.right, Level::ZERO, Alone::Any);

            self.pairs.draft.targets.push(target);
        }

        for right in rights {
            let alone = after_right.unwrap_or(Alone::Any);
            let target = self.pairs.state_of(pair.left, right, Level::ZERO, alone);
            self.pairs.draft.targets.push(target);
        }

        self.pairs.draft.connect(last, 0);
    }

    /// Copies the transitions of the transducer `mover`, while the other one stays in its place.
    fn copy(&mut self, pair: Pair, mover: Side) {
        let (place, other) = mover.order(pair.left, pair.right);
        let operand = self.reader(mover).operand;
        let common_level = self.reader(mover).common_level;
        let source_level = operand.level(place);
        let level = self.pairs.draft.level(pair.state);

        let is_other_at_common_level = self.reader(mover.other()).operand.level(other)
            == self.reader(mover.other()).common_level;
        let ends_round = is_other_at_common_level && self.ends_round_at_common_level(mover);
        let other_ahead = self.reader_mut(mover.other()).ahead(other);

        for entry in operand.post(place) {
            for &target in entry.targets() {
                let target_level = operand.level(target);

                if operand.skips_round(source_level, entry.key().first_symbol(), target_level) {
                    continue;
                }

                let is_before_common_level =
                    target_level != Level::ZERO && target_level <= common_level;

                // Until this one passes the common level, the other one has not passed it either.
                if is_before_common_level
                    && !self
                        .reader_mut(mover)
                        .ahead(target)
                        .may_share_symbol(other_ahead)
                {
                    continue;
                }

                let (left, right) = mover.order(target, other);

                if ends_round && target_level == common_level && is_before_common_level {
                    self.end_round(left, right);
                    continue;
                }

                let level = self
                    .pairs
                    .draft
                    .level_after(level, operand.num_read(source_level, target_level));

                let state = if level == Level::ZERO {
                    self.pairs.state_of(left, right, level, Alone::Any)
                } else {
                    self.round_ends
                        .state_of(&self.readers, &mut self.pairs, left, right, level)
                };

                self.pairs.draft.targets.push(state);
            }

            self.pairs.draft.collect(pair.state, entry.key());
        }

        self.pairs.draft.flush(pair.state);
    }

    /// Lets both read the common level, which ends the round, as a part of a transition under another symbol.
    //
    // As a part of `copy`, it would slow down the transitions that end no round.
    #[inline(never)]
    fn end_round(&mut self, left: State, right: State) {
        let left = self.reader(Side::Left).operand.post(left);
        let right = self.reader(Side::Right).operand.post(right);

        for_each_match(left, right, |_, lefts, rights| {
            for &left in lefts {
                self.pairs.add_states(Side::Left, left, rights, Level::ZERO);
            }
        });
    }

    /// Lets both read the common level.
    fn read_together(&mut self, pair: Pair) {
        let left = self.reader(Side::Left).operand.post(pair.left);
        let right = self.reader(Side::Right).operand.post(pair.right);

        if self.keeps_levels {
            let level = self.pairs.draft.level(pair.state);
            let level = self.pairs.draft.level_after(level, 1);

            for_each_match(left, right, |key, lefts, rights| {
                for &left in lefts {
                    self.pairs.add_states(Side::Left, left, rights, level);
                }

                self.pairs.draft.collect(pair.state, key);
            });
        } else if self.reader(Side::Left).num_after() > 0 {
            for_each_match(left, right, |_, lefts, rights| {
                self.pass_common_level(pair.state, Side::Left, lefts, rights);
            });
        } else {
            for_each_match(left, right, |_, lefts, rights| {
                self.pass_common_level(pair.state, Side::Right, rights, lefts);
            });
        }

        self.pairs.draft.flush(pair.state);
    }

    /// Copies the transitions of all `movers`, which are places of `mover` after the common level, to `source`, while
    /// the other transducer is in one of `others`.
    ///
    /// So the common level disappears.
    fn pass_common_level(
        &mut self,
        source: State,
        mover: Side,
        movers: &'a [State],
        others: &'a [State],
    ) {
        let operand = self.reader(mover).operand;
        let first_level = Level::from_index(self.reader(mover).common_level.index() + 1);
        let level = self.pairs.draft.level(source);
        let num_levels = self.pairs.draft.num_levels();

        let level_of = |target| {
            let num_read = operand.num_read(first_level, operand.level(target));
            level.after(num_read, num_levels)
        };

        // The post of a single one has every symbol once.
        if let &[place] = movers {
            for entry in operand.post(place) {
                for &target in entry.targets() {
                    let level = level_of(target);
                    self.pairs.add_states(mover, target, others, level);
                }

                self.pairs.draft.collect(source, entry.key());
            }

            return;
        }

        let posts = movers.iter().map(|&place| operand.post(place));

        CompositionKey::for_each_group(&mut self.groups, posts, |key: K, entries| {
            for &target in entries.iter().flat_map(|entry| entry.targets()) {
                let level = level_of(target);
                self.pairs.add_states(mover, target, others, level);
            }

            self.pairs.draft.collect(source, key);
        });
    }

    /// The complete result.
    fn finish(self) -> Transducer<K> {
        let (mut nft, generated) = self.pairs.draft.finish();

        if let Some(generated) = generated {
            normalize(&mut nft, generated, self.mode, self.trims);
        } else if self.trims {
            // Every state is built because a transition leads to it.
            nft.trim_reachable();
        }

        nft
    }
}

/// Rounds that one transducer reads alone.
impl<K: CompositionKey> FastComposer<'_, K> {
    /// Adds the rounds in which `reader` has `EPSILON` on its common level, while the other transducer waits.
    ///
    /// On the levels of the waiting transducer, the result reads `EPSILON`.
    fn read_alone(&mut self, pair: Pair, reader: Side, next: Alone) {
        let (first_place, waiting) = reader.order(pair.left, pair.right);
        let operand = self.reader(reader).operand;
        let round = Round {
            reader,
            waiting,
            next,
        };

        if operand.num_levels() == 1 {
            let num_between = self.pairs.draft.num_levels() - 1;
            let last = self.pairs.draft.add_path(pair.state, num_between);

            for &target in operand.post(first_place).epsilon_targets() {
                let state = self.after_round(round, target);
                self.pairs.draft.targets.push(state);
            }

            self.pairs.draft.connect(last, 0);

            return;
        }

        // The levels of the left transducer come first.
        let num_before = match reader {
            Side::Left => 0,
            Side::Right => self.reader(Side::Left).num_before(),
        };

        let first = self.pairs.draft.add_path(pair.state, num_before);
        self.waiting.reached.clear();
        self.waiting.reached.push((first, first_place));
        let mut num_done = 0;

        while let Some(&(source, place)) = self.waiting.reached.get(num_done) {
            let level = operand.level(place);
            let is_at_end = level == Level::ZERO && num_done > 0;

            if is_at_end {
                let state = self.after_round(round, place);
                self.pairs.draft.connect_levels(source, state);
            } else if level == self.reader(reader).common_level {
                self.pass_common_level_alone(round, source, place);
            } else {
                self.copy_alone(round, source, place);
            }

            num_done += 1;
        }
    }

    /// Replaces the `EPSILON` that `place` reads on the common level by one on every level of the result that is left
    /// out so far.
    fn pass_common_level_alone(&mut self, round: Round, source: State, place: State) {
        let reader = self.reader(round.reader);
        let other = self.reader(round.reader.other());
        let operand = reader.operand;
        let level = operand.level(place);
        let is_last = reader.num_after() == 0;

        let num_before = match round.reader {
            Side::Left => other.num_before(),
            Side::Right => 0,
        };

        let num_after = match round.reader {
            Side::Left if !is_last => 0,
            _ => other.num_after(),
        };

        let num_read = num_before + usize::from(self.keeps_levels) + num_after;
        let source_level = self.pairs.draft.level(source);

        for &target in operand.post(place).epsilon_targets() {
            if operand.skips_round(level, Symbol::EPSILON, operand.level(target)) {
                continue;
            }

            if is_last {
                let state = self.after_round(round, target);
                self.pairs.draft.targets.push(state);
            } else if num_read == 0 {
                self.waiting.reached.push((source, target));
            } else {
                let level = self.pairs.draft.level_after(source_level, num_read);
                let state = self.inside_round(round, target, level);
                self.pairs.draft.targets.push(state);
            }
        }

        self.pairs.draft.connect(source, num_read.saturating_sub(1));
    }

    /// Copies the transitions of `place`, which is not on the common level.
    fn copy_alone(&mut self, round: Round, source: State, place: State) {
        let operand = self.reader(round.reader).operand;
        let common_level = self.reader(round.reader).common_level;
        let ends_round = self.ends_round_at_common_level(round.reader);
        let source_level = operand.level(place);
        let level = self.pairs.draft.level(source);

        for entry in operand.post(place) {
            for &target in entry.targets() {
                let target_level = operand.level(target);

                if operand.skips_round(source_level, entry.key().first_symbol(), target_level) {
                    continue;
                }

                let is_before_common_level =
                    target_level != Level::ZERO && target_level <= common_level;

                if is_before_common_level
                    && !self.reader_mut(round.reader).ahead(target).has_epsilon
                {
                    continue;
                }

                if ends_round && is_before_common_level && target_level == common_level {
                    for &target in operand.post(target).epsilon_targets() {
                        let state = self.after_round(round, target);
                        self.pairs.draft.targets.push(state);
                    }

                    continue;
                }

                let level = self
                    .pairs
                    .draft
                    .level_after(level, operand.num_read(source_level, target_level));

                let state = if level == Level::ZERO {
                    self.after_round(round, target)
                } else {
                    self.inside_round(round, target, level)
                };

                self.pairs.draft.targets.push(state);
            }

            self.pairs.draft.collect(source, entry.key());
        }

        self.pairs.draft.flush(source);
    }

    /// The state of the pair that `round` leads to when its reader ends in `place`.
    fn after_round(&mut self, round: Round, place: State) -> State {
        let (left, right) = round.reader.order(place, round.waiting);
        self.pairs.state_of(left, right, Level::ZERO, round.next)
    }

    /// The state on `level` inside of `round` when its reader is in `place`.
    fn inside_round(&mut self, round: Round, place: State, level: Level) -> State {
        let inside = Inside {
            round,
            place,
            level,
        };

        *self.waiting.states.entry(inside).or_insert_with(|| {
            let state = self.pairs.draft.add_generated_state(level);
            self.waiting.reached.push((state, place));

            state
        })
    }
}

/// The composition of two transducers without jumps on one level of each, reduced to the states on accepting runs.
///
/// The composition of the reverted transducers is the reverted composition, if the two change their places. It builds
/// the states from which a final state can be reached, and the direct one builds those that an initial state reaches.
/// Either way, the states on accepting runs are the same, but one direction can build many times more of the others. As
/// only building them tells which one, the two directions take turns, each twice as long as the one before.
pub(super) fn compose_in_turns(
    left: &Nft,
    right: &Nft,
    composition: Composition<'_>,
    limits: &Limits,
) -> Result<Nft, LimitExceeded> {
    let num_initial = left.check_initial_pairs(right, limits)?;
    let most_states = limits.most_states(num_initial);
    let mut max_states = FIRST_TURN.min(most_states);
    let mode = JumpMode::NoJump;

    let start = || {
        FastComposer::new(
            [left, right].map(Operand::from),
            composition,
            mode,
            most_states,
        )
    };

    let mut forward = start();

    if forward.run(max_states).is_ok() {
        return Ok(forward.finish());
    }

    // The next turn is faster in the memory that this frees.
    drop(forward);
    let reverted_nfts = [right, left].map(reverted);

    let reverted_composition = Composition {
        left_levels: &[opposite(right, composition.right_levels[0])],
        right_levels: &[opposite(left, composition.left_levels[0])],
        ..composition
    };

    let mut backward = FastComposer::new(
        reverted_nfts.each_ref().map(Operand::from),
        reverted_composition,
        mode,
        most_states,
    );

    if backward.run(max_states).is_ok() {
        return Ok(reverted(&backward.finish()));
    }

    let mut forward = start();

    loop {
        max_states = max_states.saturating_mul(2).min(most_states);

        if forward.run(max_states).is_ok() {
            return Ok(forward.finish());
        }

        if backward.run(max_states).is_ok() {
            return Ok(reverted(&backward.finish()));
        }

        // The last turn has more states than the limits allow in both directions.
        limits.check_construction(forward.pairs.draft.num_states(), num_initial)?;
    }
}

/// The [reverted](Nft::reverted) transducer, whose initial states are all on level 0.
fn reverted(nft: &Nft) -> Nft {
    let mut reverted = nft.reverted();

    // Only the C++ API can make such states final, and no run ends there.
    reverted
        .automaton
        .initial
        .retain(|state| nft.levels.level(state) == Level::ZERO);

    reverted
}

/// The level of the reverted transducer that reads the tape of `level`.
fn opposite(nft: &Nft, level: Level) -> Level {
    Level::from_index(nft.levels.num_levels() - 1 - level.index())
}

/// Calls `combine` with the targets that two posts have under every key that both can read.
///
/// `DONT_CARE` in one of them stands for every symbol but `EPSILON`. Transitions under `EPSILON` are left out.
#[inline]
fn for_each_match<'a, K: Key>(
    left: &'a Post<K>,
    right: &'a Post<K>,
    mut combine: impl FnMut(K, &'a [State], &'a [State]),
) {
    let stands_for_any = |entry: &Entry<K>| entry.key().first_symbol() == Symbol::DONT_CARE;

    for (left, right) in left.common(right) {
        if left.key().first_symbol() == Symbol::EPSILON {
            break;
        }

        if stands_for_any(left) == stands_for_any(right) {
            let key = left.key().shared_with(right.key());
            combine(key, left.targets(), right.targets());
        }
    }

    let any = left.dont_care_targets();

    if !any.is_empty() {
        for entry in right.letters() {
            combine(entry.key(), any, entry.targets());
        }
    }

    let any = right.dont_care_targets();

    if !any.is_empty() {
        for entry in left.letters() {
            combine(entry.key(), entry.targets(), any);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Nfa;

    #[test]
    fn shared_states() {
        let [a, b] = b"ab".map(Symbol::from);
        let states: [State; 5] = [0, 1, 2, 3, 4].map(State::from);
        let mut nfa = Nfa::new();

        // The states 0 and 1 differ in the last target only, and the states 2 and 3 not at all.
        for (source, symbol, targets) in [
            (0, a, [0, 1, 2]),
            (1, a, [0, 1, 3]),
            (2, b, [0, 1, 4]),
            (3, b, [0, 1, 4]),
        ] {
            for target in targets {
                nfa.delta.insert(states[source], symbol, states[target]);
            }
        }

        let mut right = Nfa::new();
        for symbol in [a, b] {
            right.delta.insert(states[0], symbol, states[0]);
        }

        let mut ends = SharedEnds {
            representatives: states.to_vec(),
            by_pair: PairTable::new(states.len(), states.len()),
            by_pairs: FxHashMap::default(),
            pairs: Vec::new(),
        };

        let found = [0, 1, 2, 3].map(|left| {
            ends.state_of(
                &nfa.delta[states[left]],
                &right.delta[states[0]],
                states[left],
            )
        });

        assert_eq!(found, [states[0], states[1], states[2], states[2]]);
    }
}
