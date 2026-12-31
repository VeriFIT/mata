//! Composition on any number of common levels, with jumps.
//!
//! A round leads from level 0 back to level 0. The `Schedule` puts the levels of both operands into one order for a
//! round, and its entries are called positions. At a position either one operand reads, or both read a common level. An
//! operand can also wait on level 0 for a whole round while the other one moves.
//!
//! A state of the result stands for a pair of places, one of each operand, and for a layer. The layer says which
//! position comes next and which operands move. A place is a state or a cursor, which stands for the jumps of one entry
//! while they are on their way.
//!
//! `GeneralComposer` builds the result, and `JointRounds` says how the two operands read a round together. `Runs`
//! passes over levels without a choice in one step, which pays if jumps are long.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::{mem, slice};

use mata_types::collections::pair_table::PairTable;
use mata_types::collections::slices::Buckets;
use rustc_hash::FxHashMap;

use super::operand::signature;
use super::schedule::{Operands, Schedule};
use super::{Composition, CompositionError, compose_in_groups};
use crate::delta::{Common, Entry, Post};
use crate::nft::{JumpMode, Levels, Nft, ReadAs};
use crate::{Delta, Level, LimitExceeded, Limits, Nfa, SparseSet, State, Symbol};

/// The layers of the start of a round, the usual one and the one after the right operand has moved alone.
const NUM_START_LAYERS: usize = 2;

/// The places of both operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Pair {
    left: State,
    right: State,
}

/// The places of both operands before a position of the schedule, or at the end of a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Stop {
    pair: Pair,
    position: usize,
}

/// The entries that the operands read at cursors.
#[derive(Default)]
struct Buffers {
    left: Option<Entry>,
    right: Option<Entry>,
}

/// What an operand can do from one of its places up to the end of the round.
#[derive(Clone, Copy, Debug)]
struct Facts {
    flags: u8,
    /// The [`signature`] of all symbols that a run to the end of the round can read from the next common level.
    symbols: u64,
}

impl Facts {
    /// It can end its round after reading `EPSILON` from the next common level.
    const AGREES_ON_EPSILON: u8 = 1;

    /// It can end its round.
    const CAN_FINISH: u8 = 2;

    /// It can end its round reading `EPSILON` from all common levels that are left.
    const CAN_FINISH_ALONE: u8 = 4;

    const AFTER_ROUND: Facts = Facts {
        flags: Facts::CAN_FINISH | Facts::CAN_FINISH_ALONE,
        symbols: 0,
    };

    /// The facts about a cursor, which is not looked at.
    const UNKNOWN: Facts = Facts {
        flags: Facts::AGREES_ON_EPSILON | Facts::CAN_FINISH | Facts::CAN_FINISH_ALONE,
        symbols: u64::MAX,
    };
}

/// The facts about the states of an operand.
#[derive(Clone, Debug)]
struct Lookahead {
    flags: Vec<u8>,
    symbols: Vec<u64>,
}

impl Lookahead {
    /// Looks ahead in an operand from whose levels `common_levels` the other one reads too.
    fn new(nft: &Nft, common_levels: impl Iterator<Item = Level>, mode: JumpMode) -> Lookahead {
        let levels = nft.levels();
        let num_levels = levels.num_levels();
        let num_states = nft.num_states();

        // The first common level from each level on, or the number of levels.
        let mut next_common = vec![num_levels; num_levels + 1];

        for level in common_levels {
            next_common[level.index()] = level.index();
        }

        for level in (0..num_levels).rev() {
            next_common[level] = next_common[level].min(next_common[level + 1]);
        }

        let states = nft.automaton().states();
        let states = states.map(|state| (levels.level(state).index(), state));
        let states_by_level = Buckets::from_items(num_levels, states);

        let mut lookahead = Lookahead {
            flags: vec![0; num_states],
            symbols: vec![0; num_states],
        };

        // A transition leads to a higher level or ends the round, so the facts about its target are known.
        for level in (0..num_levels).rev() {
            let reads_common = next_common[level] == level;
            let later_common = next_common[level + 1];

            for &state in states_by_level.get(level) {
                let mut flags = 0;
                let mut symbols = 0;

                for entry in &nft.automaton().delta[state] {
                    let later_symbol = mode.symbol_after(entry.key());

                    // What a transition reads from the next common level if it reads this one.
                    let common_symbol = if reads_common {
                        entry.key()
                    } else {
                        later_symbol
                    };

                    for &target in entry.targets() {
                        let end = levels.end(levels.level(target));

                        let after = if end == num_levels {
                            Facts::AFTER_ROUND
                        } else {
                            lookahead.facts(target)
                        };

                        let reads_later_common = later_common < end;
                        flags |= after.flags & Facts::CAN_FINISH;

                        if (!reads_common || matches_epsilon(entry.key()))
                            && (!reads_later_common || matches_epsilon(later_symbol))
                        {
                            flags |= after.flags & Facts::CAN_FINISH_ALONE;
                        }

                        if !reads_common && !reads_later_common {
                            flags |= after.flags & Facts::AGREES_ON_EPSILON;
                            symbols |= after.symbols;
                        } else if after.flags & Facts::CAN_FINISH != 0 {
                            symbols |= signature(common_symbol);

                            if matches_epsilon(common_symbol) {
                                flags |= Facts::AGREES_ON_EPSILON;
                            }
                        }
                    }
                }

                lookahead.flags[state] = flags;
                lookahead.symbols[state] = symbols;
            }
        }

        lookahead
    }

    #[inline]
    fn flags(&self, place: State) -> u8 {
        self.flags
            .get(place.index())
            .copied()
            .unwrap_or(Facts::UNKNOWN.flags)
    }

    #[inline]
    fn symbols(&self, place: State) -> u64 {
        self.symbols
            .get(place.index())
            .copied()
            .unwrap_or(Facts::UNKNOWN.symbols)
    }

    fn facts(&self, place: State) -> Facts {
        Facts {
            flags: self.flags(place),
            symbols: self.symbols(place),
        }
    }

    /// Whether the operand can end its round from `place`.
    #[inline]
    fn can_finish(&self, place: State) -> bool {
        self.flags(place) & Facts::CAN_FINISH != 0
    }

    /// Whether the operand can end its round from `place` while the other one waits.
    #[inline]
    fn can_finish_alone(&self, place: State) -> bool {
        self.flags(place) & Facts::CAN_FINISH_ALONE != 0
    }

    /// Whether two operands seem to read the same from their next common level. A yes may be wrong.
    #[inline]
    fn may_agree(&self, place: State, other: &Lookahead, other_place: State) -> bool {
        self.flags(place) & other.flags(other_place) & Facts::AGREES_ON_EPSILON != 0
            || self.symbols(place) & other.symbols(other_place) != 0
    }
}

/// An operand of the composition, which is at one of its places.
///
/// A place is a state or a cursor. A cursor stands for the inside of the jumps in one entry of a state, up to the
/// target of the longest one, and its number comes after those of the states. On every level that it reads, it goes to
/// the targets on the next level and stays if some are further.
struct GeneralOperand<'a> {
    nft: &'a Nft,
    mode: JumpMode,
    lookahead: Lookahead,
    /// The entry of each cursor.
    jumps: Vec<&'a Entry>,
    /// How each state reads its level, with a cursor in place of the targets that are further, or nothing without
    /// jumps.
    starts: Vec<Cow<'a, Post>>,
    /// The most positions that a jump passes from the first one that it reads to the last one.
    max_jump_span: usize,
    /// The position on which each level is read.
    positions: Vec<usize>,
}

impl<'a> GeneralOperand<'a> {
    /// The operand `side` of a composition.
    fn new(
        ReadAs { nft, mode }: ReadAs<'a>,
        side: Operands,
        schedule: &Schedule,
    ) -> GeneralOperand<'a> {
        let is_read = |readers: Operands| readers == side || readers == Operands::Both;
        let level = |position: usize| {
            let position = &schedule.positions[position];

            if side.has_left() {
                position.left
            } else {
                position.right
            }
        };

        let common_levels = (0..schedule.len())
            .filter(|&position| schedule.positions[position].readers == Operands::Both)
            .map(level);

        let mut operand = GeneralOperand {
            nft,
            mode,
            lookahead: Lookahead::new(nft, common_levels, mode),
            jumps: Vec::new(),
            starts: Vec::new(),
            max_jump_span: 0,
            positions: (0..schedule.len())
                .filter(|&position| is_read(schedule.positions[position].readers))
                .collect(),
        };

        if nft.has_jumps() {
            operand.collect_jumps();
        }

        operand
    }

    fn collect_jumps(&mut self) {
        let levels = self.nft.levels();

        for state in self.nft.automaton().states() {
            let level = levels.level(state);
            let post = &self.nft.automaton().delta[state];
            let is_far = |&target: &State| !levels.are_adjacent(level, levels.level(target));
            let has_jump = |entry: &Entry| entry.targets().iter().any(is_far);

            if !post.iter().any(has_jump) {
                self.starts.push(Cow::Borrowed(post));
                continue;
            }

            let start = post
                .iter()
                .map(|entry| {
                    if !has_jump(entry) {
                        return entry.clone();
                    }

                    let cursor = State::from_index(self.num_places());
                    self.jumps.push(entry);

                    let ends = entry.targets().iter().map(|&target| self.end(target));
                    let last_level = ends.max().expect("a jump has a target") - 1;
                    let span = self.positions[last_level] - self.positions[level.index()] + 1;
                    self.max_jump_span = self.max_jump_span.max(span);

                    self.read_jump(entry, entry.key(), level, cursor)
                })
                .collect();

            self.starts.push(Cow::Owned(start));
        }
    }

    /// The number of places.
    fn num_places(&self) -> usize {
        self.nft.num_states() + self.jumps.len()
    }

    /// The level after the last one that a transition to `target` reads.
    fn end(&self, target: State) -> usize {
        let levels = self.nft.levels();
        levels.end(levels.level(target))
    }

    /// The entry with the jumps of a cursor, or nothing for a state.
    #[inline]
    fn jump(&self, place: State) -> Option<&'a Entry> {
        let cursor = place.index().checked_sub(self.nft.num_states())?;
        Some(self.jumps[cursor])
    }

    /// The entries with which the operand reads `level` from `place`. The one of a cursor is made in the buffer.
    #[inline]
    fn read<'b>(
        &'b self,
        place: State,
        level: Level,
        buffer: &'b mut Option<Entry>,
    ) -> &'b [Entry] {
        if self.jumps.is_empty() {
            &self.nft.automaton().delta[place]
        } else if let Some(entry) = self.jump(place) {
            let symbol = self.mode.symbol_after(entry.key());
            slice::from_ref(buffer.insert(self.read_jump(entry, symbol, level, place)))
        } else {
            &self.starts[place]
        }
    }

    /// The transitions under `symbol` from `level` to the next one inside the jumps of an entry with the given cursor.
    fn read_jump(&self, entry: &Entry, symbol: Symbol, level: Level, cursor: State) -> Entry {
        let next_level = level.index() + 1;
        let mut read = Entry::new(symbol);
        let mut is_inside = false;

        for &target in entry.targets() {
            let end = self.end(target);
            is_inside |= end > next_level;

            if end == next_level {
                read.push(target);
            }
        }

        if is_inside {
            read.push(cursor);
        }

        read
    }

    /// The position from which the operand, whose next level is `level`, may do anything else than stay at `place`.
    fn next_change(&self, place: State, level: Level) -> usize {
        let last_level = self.jump(place).map_or(level.index(), |entry| {
            let end = entry
                .targets()
                .iter()
                .map(|&target| self.end(target))
                .filter(|&end| end > level.index())
                .min();

            end.expect("a cursor is before a target") - 1
        });

        self.positions[last_level]
    }

    /// The symbol that the operand reads at a cursor.
    fn cursor_symbol(&self, place: State) -> Symbol {
        let entry = self.jump(place).expect("the place is a cursor");
        self.mode.symbol_after(entry.key())
    }

    /// The symbol that the operand reads from `level` at `place` if it is easy to see that it has one way to go at
    /// most.
    fn only_symbol(&self, place: State, level: Level) -> Option<Symbol> {
        let Some(entry) = self.jump(place) else {
            return match &*self.nft.automaton().delta[place] {
                [entry] if entry.targets().len() == 1 => Some(entry.key()),
                _ => None,
            };
        };

        let is_next = |&target| self.end(target) == level.index() + 1;

        (entry.targets().len() == 1 || !entry.targets().iter().any(is_next))
            .then(|| self.mode.symbol_after(entry.key()))
    }

    /// Whether it is easy to see that the operand has one way to go at most when the other one reads `symbol`.
    fn matches_once(&self, place: State, symbol: Symbol) -> bool {
        if self.jump(place).is_some() || symbol == Symbol::DONT_CARE {
            return false;
        }

        let post = &self.nft.automaton().delta[place];

        post.targets(symbol).len() + post.targets(Symbol::DONT_CARE).len() <= 1
    }
}

/// How the operands read a round together, or one of them while the other one waits on level 0.
struct JointRounds<'a> {
    left: GeneralOperand<'a>,
    right: GeneralOperand<'a>,
    schedule: Schedule,
}

impl<'a> JointRounds<'a> {
    fn new(left: ReadAs<'a>, right: &'a Nft, composition: Composition<'_>) -> JointRounds<'a> {
        let num_levels = [left.nft, right].map(|nft| nft.levels.num_levels());
        let schedule = Schedule::new(num_levels, composition);

        JointRounds {
            left: GeneralOperand::new(left, Operands::Left, &schedule),
            right: GeneralOperand::new(right.read_as(left.mode), Operands::Right, &schedule),
            schedule,
        }
    }

    /// The number of layers, which tell apart the states of the result with the same places.
    ///
    /// After those of the start of a round, there is one for each other level of the result and the operands that move.
    fn num_layers(&self) -> usize {
        NUM_START_LAYERS + Operands::ALL.len() * (self.schedule.kept.len() - 1)
    }

    /// Whether the round of `movers` can still end from places that they have reached before `position`, or has ended
    /// if there is none.
    #[inline]
    fn can_finish(&self, pair: Pair, position: usize, movers: Operands) -> bool {
        let Some(position) = self.schedule.positions.get(position) else {
            return true;
        };

        let left = &self.left.lookahead;
        let right = &self.right.lookahead;

        match movers {
            Operands::Both if position.is_common_ahead => {
                left.may_agree(pair.left, right, pair.right)
            }
            Operands::Both => {
                (!position.is_left_ahead || left.can_finish(pair.left))
                    && (!position.is_right_ahead || right.can_finish(pair.right))
            }
            Operands::Left => !position.is_left_ahead || left.can_finish_alone(pair.left),
            Operands::Right => !position.is_right_ahead || right.can_finish_alone(pair.right),
        }
    }

    /// Calls `visit` with each symbol that the result reads at `position` while `movers` move, and with each pair of
    /// places after it. The answer is whether the pair counts.
    ///
    /// For two entries that match, the last pairs are left out if more than `most_pairs` of them count.
    #[inline]
    fn read(
        &self,
        pair: Pair,
        position: usize,
        movers: Operands,
        most_pairs: usize,
        buffers: &mut Buffers,
        mut visit: impl FnMut(Symbol, Pair) -> bool,
    ) {
        let position = &self.schedule.positions[position];
        let read_left = |buffer| self.left.read(pair.left, position.left, buffer);
        let read_right = |buffer| self.right.read(pair.right, position.right, buffer);

        match (position.readers, movers) {
            (Operands::Left, Operands::Right) | (Operands::Right, Operands::Left) => {
                visit(Symbol::EPSILON, pair);
            }
            (Operands::Left, _) => {
                for entry in read_left(&mut buffers.left) {
                    for &left in entry.targets() {
                        visit(entry.key(), Pair { left, ..pair });
                    }
                }
            }
            (Operands::Right, _) => {
                for entry in read_right(&mut buffers.right) {
                    for &right in entry.targets() {
                        visit(entry.key(), Pair { right, ..pair });
                    }
                }
            }
            (Operands::Both, Operands::Left) => {
                for entry in entries_for_waiting(read_left(&mut buffers.left)) {
                    for &left in entry.targets() {
                        visit(Symbol::EPSILON, Pair { left, ..pair });
                    }
                }
            }
            (Operands::Both, Operands::Right) => {
                for entry in entries_for_waiting(read_right(&mut buffers.right)) {
                    for &right in entry.targets() {
                        visit(Symbol::EPSILON, Pair { right, ..pair });
                    }
                }
            }
            (Operands::Both, Operands::Both) => {
                let left = read_left(&mut buffers.left);
                let right = read_right(&mut buffers.right);

                read_together(left, right, |symbol, lefts, rights| {
                    let mut num_pairs = 0;

                    for &left in lefts {
                        for &right in rights {
                            num_pairs += usize::from(visit(symbol, Pair { left, right }));
                        }

                        if num_pairs > most_pairs {
                            break;
                        }
                    }
                });
            }
        }
    }
}

/// What is easy to see about the ways to read a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outlook {
    /// There is none.
    Dead,
    /// There is at most one, under this symbol.
    Single(Symbol),
    /// There may be several.
    Several,
}

/// What is known about a level without reading it.
impl JointRounds<'_> {
    /// What reading the level at a stop can give, from the places alone.
    fn outlook(&self, stop: Stop, movers: Operands) -> Outlook {
        let position = &self.schedule.positions[stop.position];

        let left_symbol = || self.left.only_symbol(stop.pair.left, position.left);
        let right_symbol = || self.right.only_symbol(stop.pair.right, position.right);

        let single = |symbol: Option<Symbol>| symbol.map_or(Outlook::Several, Outlook::Single);

        match (position.readers, movers) {
            (Operands::Left, Operands::Right) | (Operands::Right, Operands::Left) => {
                Outlook::Single(Symbol::EPSILON)
            }
            (Operands::Left, _) => single(left_symbol()),
            (Operands::Right, _) => single(right_symbol()),
            (Operands::Both, Operands::Left) => single(left_symbol().map(|_| Symbol::EPSILON)),
            (Operands::Both, Operands::Right) => single(right_symbol().map(|_| Symbol::EPSILON)),
            (Operands::Both, Operands::Both) => match (left_symbol(), right_symbol()) {
                (Some(left), Some(right)) => {
                    common_symbol(left, right).map_or(Outlook::Dead, Outlook::Single)
                }
                (Some(symbol), None) if self.right.matches_once(stop.pair.right, symbol) => {
                    Outlook::Single(symbol)
                }
                (None, Some(symbol)) if self.left.matches_once(stop.pair.left, symbol) => {
                    Outlook::Single(symbol)
                }
                _ => Outlook::Several,
            },
        }
    }

    /// The symbol that the result has on a level that `readers` read while they stay at their cursors.
    fn cursor_symbol(&self, pair: Pair, readers: Operands, movers: Operands) -> Option<Symbol> {
        let left = || self.left.cursor_symbol(pair.left);
        let right = || self.right.cursor_symbol(pair.right);

        match (readers, movers) {
            (Operands::Left, Operands::Right) | (Operands::Right, Operands::Left) => {
                Some(Symbol::EPSILON)
            }
            (Operands::Left, _) => Some(left()),
            (Operands::Right, _) => Some(right()),
            (Operands::Both, Operands::Left) => common_symbol(left(), Symbol::EPSILON),
            (Operands::Both, Operands::Right) => common_symbol(Symbol::EPSILON, right()),
            (Operands::Both, Operands::Both) => common_symbol(left(), right()),
        }
    }

    /// The first position from the stop on where one of `movers` may do anything else than stay at its cursor or wait
    /// for its next level, or nothing if the operands cannot read the levels up to there.
    fn next_change(&self, stop: Stop, movers: Operands) -> Option<usize> {
        let position = &self.schedule.positions[stop.position];
        let mut change = self.schedule.len();

        if movers.has_left() && position.is_left_ahead {
            change = self.left.next_change(stop.pair.left, position.left);
        }

        if movers.has_right() && position.is_right_ahead {
            change = change.min(self.right.next_change(stop.pair.right, position.right));
        }

        Operands::ALL
            .into_iter()
            .filter(|&readers| self.schedule.next_read_by(readers, stop.position) < change)
            .all(|readers| self.cursor_symbol(stop.pair, readers, movers).is_some())
            .then_some(change)
    }

    /// The first level of the result from the stop on, but before `end`, that does not have `symbol` while the places
    /// stay the same, or `end`.
    fn next_other_symbol(&self, stop: Stop, end: usize, movers: Operands, symbol: Symbol) -> usize {
        Operands::ALL
            .into_iter()
            .map(|readers| (readers, self.schedule.next_read_by(readers, stop.position)))
            .filter(|&(readers, first)| {
                first < end
                    && self.schedule.is_kept(first)
                    && self.cursor_symbol(stop.pair, readers, movers) != Some(symbol)
            })
            .map(|(_, first)| first)
            .min()
            .unwrap_or(end)
    }
}

/// The states of the result for the places of the operands in each layer.
enum States {
    /// The rows are for the place of the left operand and the layer, and the columns for the place of the right one.
    Table {
        states: PairTable,
        num_layers: usize,
    },
    /// The same if there are more rows than numbers of states.
    Hashed(FxHashMap<(Pair, u32), State>),
}

impl States {
    fn new(rounds: &JointRounds<'_>) -> States {
        let num_layers = rounds.num_layers();
        let num_rows = rounds.left.num_places().checked_mul(num_layers);

        match num_rows.filter(|&num_rows| State::can_number(num_rows)) {
            Some(num_rows) => States::Table {
                states: PairTable::new(num_rows, rounds.right.num_places()),
                num_layers,
            },
            None => States::Hashed(FxHashMap::default()),
        }
    }

    /// The state for places in a layer, which becomes `new` if they have none.
    #[inline]
    fn get_or_insert(&mut self, pair: Pair, layer: u32, new: State) -> State {
        match self {
            States::Table { states, num_layers } => {
                let row = State::from_index(pair.left.index() * *num_layers + layer as usize);
                states.get_or_insert_with(row, pair.right, || new)
            }
            States::Hashed(states) => *states.entry((pair, layer)).or_insert(new),
        }
    }
}

/// Where a run starts and what it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Start {
    symbol: Symbol,
    stop: Stop,
    movers: Operands,
}

/// Where the runs end that have been followed.
///
/// A run goes through many levels without a choice, so it becomes one transition or is passed in one step.
#[derive(Debug)]
struct Runs {
    /// For each start the end of the run, or nothing if the run cannot go on to the end of the round.
    ends: FxHashMap<Start, Option<Stop>>,
    /// The starts of the runs that are a part of the one that is followed.
    passed: Vec<Start>,
}

impl Runs {
    /// The least span of a jump for which runs are followed. Shorter runs are read faster level by level.
    const MIN_JUMP_SPAN: usize = 16;

    /// Nothing if all jumps are short.
    fn new(rounds: &JointRounds<'_>) -> Option<Runs> {
        let max_span = rounds.left.max_jump_span.max(rounds.right.max_jump_span);

        (max_span >= Runs::MIN_JUMP_SPAN).then(|| Runs {
            ends: FxHashMap::default(),
            passed: Vec::new(),
        })
    }
}

/// A state of the result that stands for the places of the operands.
#[derive(Clone, Copy, Debug)]
struct Configuration {
    state: State,
    pair: Pair,
    layer: u32,
}

/// The composition while it is built.
///
/// The states are numbered in the order in which they are found, and their transitions are found in the same order.
struct GeneralComposer<'a> {
    rounds: JointRounds<'a>,
    mode: JumpMode,
    /// Whether an operand that moves alone reads only `EPSILON`. The order of such rounds does not matter, so the left
    /// operand does not move alone after the right one has.
    are_lone_rounds_ordered: bool,
    states: States,
    /// The configurations whose turn has not come yet.
    queue: VecDeque<Configuration>,
    posts: Vec<Post>,
    levels: Vec<Level>,
    finals: SparseSet,
    /// The transitions of the state whose turn it is.
    moves: Vec<(Symbol, State)>,
    /// The symbol on the last level of the result and the places after each way to read the levels so far.
    steps: Vec<(Symbol, Pair)>,
    next_steps: Vec<(Symbol, Pair)>,
    buffers: Buffers,
    /// Nothing if following runs would not pay off.
    runs: Option<Runs>,
    /// With more states, the result is too large.
    most_states: usize,
}

impl<'a> GeneralComposer<'a> {
    fn new(
        left: ReadAs<'a>,
        right: &'a Nft,
        composition: Composition<'_>,
        most_states: usize,
    ) -> GeneralComposer<'a> {
        let rounds = JointRounds::new(left, right, composition);

        GeneralComposer {
            mode: left.mode,
            are_lone_rounds_ordered: rounds
                .schedule
                .positions
                .iter()
                .all(|position| position.readers == Operands::Both),
            states: States::new(&rounds),
            queue: VecDeque::new(),
            posts: Vec::new(),
            levels: Vec::new(),
            finals: SparseSet::new(),
            moves: Vec::new(),
            steps: Vec::new(),
            next_steps: Vec::new(),
            buffers: Buffers::default(),
            runs: Runs::new(&rounds),
            rounds,
            most_states,
        }
    }

    fn compose(mut self, limits: &Limits) -> Result<Nft, LimitExceeded> {
        let left = self.rounds.left.nft;
        let right = self.rounds.right.nft;

        let is_final = |pair: Pair| {
            left.automaton.finals.contains(pair.left) && right.automaton.finals.contains(pair.right)
        };

        let mut initial = SparseSet::new();

        for &left in &left.automaton.initial {
            for &right in &right.automaton.initial {
                initial.insert(self.state_of(Pair { left, right }, 0, Level::ZERO));
            }
        }

        while let Some(configuration) = self.queue.pop_front() {
            limits.check_construction(self.levels.len(), initial.len())?;

            if (configuration.layer as usize) < NUM_START_LAYERS && is_final(configuration.pair) {
                self.finals.insert(configuration.state);
            }

            self.expand(configuration);
        }

        Ok(Nft {
            automaton: Nfa {
                delta: Delta::from_posts(self.posts),
                initial,
                finals: self.finals,
            },
            levels: Levels::new(self.rounds.schedule.kept.len(), self.levels),
        })
    }

    /// The state for places in a layer, a new one on `level` if they have none.
    fn state_of(&mut self, pair: Pair, layer: usize, level: Level) -> State {
        let layer = u32::try_from(layer).expect("the levels have 32-bit numbers");
        let new = State::from_index(self.levels.len());
        let state = self.states.get_or_insert(pair, layer, new);

        if state == new {
            self.add_state(level);
            self.queue.push_back(Configuration { state, pair, layer });
        }

        state
    }

    /// Adds a state without transitions.
    fn add_state(&mut self, level: Level) -> State {
        let state = State::from_index(self.levels.len());
        self.levels.push(level);
        self.posts.push(Post::new());

        state
    }

    /// The state for a stop in a round of `movers`, which is before a level of the result or at the end of the round.
    fn state_at(&mut self, stop: Stop, movers: Operands) -> State {
        let Some(position) = self.rounds.schedule.positions.get(stop.position) else {
            let left_can_move = || self.rounds.left.lookahead.can_finish_alone(stop.pair.left);

            let has_right_moved_alone =
                self.are_lone_rounds_ordered && movers == Operands::Right && left_can_move();

            return self.state_of(stop.pair, has_right_moved_alone.into(), Level::ZERO);
        };

        let level = position.result.expect("the position is kept");
        let layer = NUM_START_LAYERS + Operands::ALL.len() * (level.index() - 1) + movers as usize;

        self.state_of(stop.pair, layer, level)
    }

    /// Finds the transitions of a state.
    fn expand(&mut self, configuration: Configuration) {
        let layer = configuration.layer as usize;

        if let Some(inner_layer) = layer.checked_sub(NUM_START_LAYERS) {
            let num_operands = Operands::ALL.len();
            let position = self.rounds.schedule.kept[inner_layer / num_operands + 1];
            let movers = Operands::ALL[inner_layer % num_operands];

            if self.runs.is_some() {
                self.read_inside(configuration.state, configuration.pair, position, movers);
            } else {
                self.read(configuration.pair, position, movers);
            }
        } else {
            if self
                .rounds
                .can_finish(configuration.pair, 0, Operands::Both)
            {
                self.read(configuration.pair, 0, Operands::Both);
            }

            let has_right_moved_alone = layer == 1;

            if !has_right_moved_alone
                && self
                    .rounds
                    .can_finish(configuration.pair, 0, Operands::Left)
            {
                self.read(configuration.pair, 0, Operands::Left);
            }

            if self
                .rounds
                .can_finish(configuration.pair, 0, Operands::Right)
            {
                self.read(configuration.pair, 0, Operands::Right);
            }
        }

        if !self.moves.is_empty() {
            self.moves.sort_unstable();
            self.posts[configuration.state] = Post::from_sorted_moves(&self.moves);
            self.moves.clear();
        }
    }

    /// Finds the transitions from `pair` that read the first level of the result from `position` on.
    ///
    /// They pass over the levels before and after it that are projected out. The same steps are merged after each
    /// level, as the number of ways through these levels can be exponential.
    fn read(&mut self, pair: Pair, mut position: usize, movers: Operands) {
        let end = self.rounds.schedule.len();
        let mut has_symbol = false;
        self.steps.clear();
        self.steps.push((Symbol::EPSILON, pair));

        while position < end && !self.steps.is_empty() {
            let is_kept = self.rounds.schedule.is_kept(position);

            if is_kept && has_symbol {
                break;
            }

            has_symbol |= is_kept;

            let is_last =
                position + 1 == end || (has_symbol && self.rounds.schedule.is_kept(position + 1));

            // The pairs after the last level are different states, so with more of them the result is too large.
            let most_pairs = if is_last && self.runs.is_none() {
                self.most_states
            } else {
                usize::MAX
            };

            self.next_steps.clear();

            for &(symbol, pair) in &self.steps {
                self.rounds.read(
                    pair,
                    position,
                    movers,
                    most_pairs,
                    &mut self.buffers,
                    |read, pair| {
                        let can_finish = self.rounds.can_finish(pair, position + 1, movers);

                        if can_finish {
                            self.next_steps
                                .push((if is_kept { read } else { symbol }, pair));
                        }

                        can_finish
                    },
                );
            }

            self.next_steps.sort_unstable();
            self.next_steps.dedup();
            mem::swap(&mut self.steps, &mut self.next_steps);
            position += 1;
        }

        let steps = mem::take(&mut self.steps);

        for &(symbol, pair) in &steps {
            if let Some(stop) = self.follow_move(symbol, Stop { pair, position }, movers) {
                let target = self.state_at(stop, movers);
                self.moves.push((symbol, target));
            }
        }

        self.steps = steps;
    }
}

/// Runs, which pass over the levels without a choice in one step.
impl GeneralComposer<'_> {
    /// Where a transition under `symbol` leads that has reached a stop.
    ///
    /// If runs are followed, it is a jump over all levels where it reads what the operands do and where they have no
    /// choice. It is nothing if they cannot go on to the end of the round.
    #[inline]
    fn follow_move(&mut self, symbol: Symbol, stop: Stop, movers: Operands) -> Option<Stop> {
        if self.runs.is_none()
            || self.mode == JumpMode::NoJump
            || stop.position == self.rounds.schedule.len()
        {
            Some(stop)
        } else {
            self.follow_run(self.mode.symbol_after(symbol), stop, movers)
        }
    }

    /// Where a run ends that reads `symbol` on all levels of the result from a stop before one of them.
    fn follow_run(&mut self, symbol: Symbol, start: Stop, movers: Operands) -> Option<Stop> {
        // Most moves reach states with a choice, for which the map would be slower.
        if self.rounds.outlook(start, movers) == Outlook::Several
            && self.rounds.next_change(start, movers) == Some(start.position)
        {
            return Some(start);
        }

        let mut runs = self.runs.take()?;
        runs.passed.clear();
        let end = self.end_of_run(symbol, start, movers, &mut runs);

        for &passed in &runs.passed {
            // Another run can reach a level after the end, which is projected out, from a stop of its own.
            if end.is_none_or(|end| passed.stop.position <= end.position) {
                runs.ends.insert(passed, end);
            }
        }

        self.runs = Some(runs);

        end
    }

    fn end_of_run(
        &mut self,
        symbol: Symbol,
        start: Stop,
        movers: Operands,
        runs: &mut Runs,
    ) -> Option<Stop> {
        let mut here = start;
        // The last stop before a level of the result.
        let mut stop = start;

        while here.position < self.rounds.schedule.len() {
            let passed = Start {
                symbol,
                stop: here,
                movers,
            };

            if let Some(&end) = runs.ends.get(&passed) {
                return end;
            }

            runs.passed.push(passed);
            let change = self.rounds.next_change(here, movers)?;

            if change > here.position {
                let other_symbol = self.rounds.next_other_symbol(here, change, movers, symbol);

                if other_symbol < change {
                    return Some(Stop {
                        position: other_symbol,
                        ..here
                    });
                }

                if let Some(position) = self.last_kept(here.position, change) {
                    stop = Stop { position, ..here };
                }

                here.position = change;

                continue;
            }

            let is_kept = self.rounds.schedule.is_kept(here.position);

            if is_kept {
                stop = here;
            }

            match self.rounds.outlook(here, movers) {
                Outlook::Dead => return None,
                Outlook::Several => return Some(stop),
                Outlook::Single(read) if is_kept && read != symbol => return Some(stop),
                Outlook::Single(_) => here = self.only_next_stop(here, movers)?,
            }
        }

        Some(here)
    }

    /// The last level of the result among the positions from `start` to before `end`.
    fn last_kept(&self, start: usize, end: usize) -> Option<usize> {
        (start..end)
            .rev()
            .find(|&position| self.rounds.schedule.is_kept(position))
    }

    /// The stop after the only way to read the level at a stop, if there is one that can go on to the end of the round.
    fn only_next_stop(&mut self, stop: Stop, movers: Operands) -> Option<Stop> {
        let position = stop.position + 1;
        let mut next = None;

        self.rounds.read(
            stop.pair,
            stop.position,
            movers,
            usize::MAX,
            &mut self.buffers,
            |_, pair| {
                let can_finish = self.rounds.can_finish(pair, position, movers);

                if can_finish {
                    next = Some(Stop { pair, position });
                }

                can_finish
            },
        );

        next
    }

    /// Finds the transitions of a state inside a round while runs are followed.
    ///
    /// The places can stay the same for many levels. The way through these levels has no choice, so it gets states of
    /// its own that stand for no places, one for each transition.
    fn read_inside(&mut self, mut state: State, pair: Pair, position: usize, movers: Operands) {
        let mut here = Stop { pair, position };

        let Some(end) = self.end_of_stretch(here, movers) else {
            return;
        };

        if end == position {
            self.read(pair, position, movers);
            return;
        }

        loop {
            let readers = self.rounds.schedule.positions[here.position].readers;

            let symbol = self
                .rounds
                .cursor_symbol(pair, readers, movers)
                .expect("the stretch can be read");

            here.position = self.rounds.schedule.next_kept(here.position + 1);

            let Some(stop) = self.follow_move(symbol, here, movers) else {
                return;
            };

            let is_at_end = stop.position >= end;

            let target = if is_at_end {
                self.state_at(stop, movers)
            } else {
                let level = self.rounds.schedule.positions[stop.position].result;
                self.add_state(level.expect("a run stops before a level of the result"))
            };

            self.posts[state] = Post::from_entry(Entry::with_target(symbol, target));

            if is_at_end {
                return;
            }

            state = target;
            here = stop;
        }
    }

    /// The last position that is a level of the result, or the end of the round, up to which the operands stay at their
    /// places. It is nothing if they cannot read the levels up to there.
    fn end_of_stretch(&self, start: Stop, movers: Operands) -> Option<usize> {
        let change = self.rounds.next_change(start, movers)?;

        if change == self.rounds.schedule.len() || self.rounds.schedule.is_kept(change) {
            Some(change)
        } else {
            self.last_kept(start.position, change)
        }
    }
}

impl ReadAs<'_> {
    /// The composition of [`compose_with`](Nft::compose_with), whatever the two transducers are.
    ///
    /// With one common level and without jumps and `DONT_CARE`, `compose_with` takes a faster way.
    ///
    /// # Errors
    ///
    /// The errors of `compose_with`, and [`TooLarge`](CompositionError::TooLarge) if there would be more states or
    /// transitions than `limits` allow. A jump is no error in any mode.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_general(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, CompositionError> {
        self.nft.check_composition(other, composition)?;

        let compose = |left: ReadAs<'_>, right: &Nft, composition: Composition<'_>| {
            let most_states = limits.most_states(left.nft.check_initial_pairs(right, limits)?);
            GeneralComposer::new(left, right, composition, most_states).compose(limits)
        };

        let mut composed = compose_in_groups(self, other, composition, limits, compose)?;

        if composition.trims() {
            composed.trim();
        }

        Ok(composed)
    }
}

/// The entries that match the `EPSILON` of an operand that waits.
fn entries_for_waiting(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    // These two are the greatest symbols.
    entries
        .iter()
        .rev()
        .take_while(|entry| matches_epsilon(entry.key()))
}

/// Calls `visit` with the targets of each two entries that match and the symbol that both of them read, which is
/// `DONT_CARE` only if both entries have it.
#[inline]
fn read_together<'a>(
    left: &'a [Entry],
    right: &'a [Entry],
    mut visit: impl FnMut(Symbol, &[State], &[State]),
) {
    let dont_care = |entries: &'a [Entry]| {
        // Only `EPSILON` is greater.
        entries
            .iter()
            .rev()
            .take(2)
            .find(|entry| entry.key() == Symbol::DONT_CARE)
    };

    if let Some(dont_care) = dont_care(left) {
        for entry in right {
            visit(entry.key(), dont_care.targets(), entry.targets());
        }
    }

    if let Some(dont_care) = dont_care(right) {
        for entry in left {
            if entry.key() != Symbol::DONT_CARE {
                visit(entry.key(), entry.targets(), dont_care.targets());
            }
        }
    }

    for (left, right) in Common::new(left, right) {
        if left.key() != Symbol::DONT_CARE {
            visit(left.key(), left.targets(), right.targets());
        }
    }
}

/// The symbol that two operands read together from a common level, if theirs match.
fn common_symbol(left: Symbol, right: Symbol) -> Option<Symbol> {
    if left == Symbol::DONT_CARE {
        Some(right)
    } else {
        (right == Symbol::DONT_CARE || left == right).then_some(left)
    }
}

/// Whether the symbol can be read from a common level while the other operand waits there.
#[inline]
fn matches_epsilon(symbol: Symbol) -> bool {
    matches!(symbol, Symbol::EPSILON | Symbol::DONT_CARE)
}
