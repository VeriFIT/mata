//! Composition of transducers that copy symbols from one tape to the other.
//!
//! A composition that follows each copied symbol by itself does not fit into memory if the intervals are large.

use rustc_hash::FxHashMap;

use super::draft::Draft;
use super::{Composition, CompositionError};
use crate::delta::Post;
use crate::nft::{IntervalNft, JumpMode, NftPartition};
use crate::{Interval, Key, Level, LimitExceeded, Limits, State, Symbol};

/// Where the levels of two transducers are, of which the second one reads the common level first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    /// The first one has a level before it, and the second one can have one after it.
    Chain,
    /// The second one has a level after it, and the first one can have one too.
    Parallel,
}

/// Where a transducer is after the first level of a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Inside {
    /// In a state on level 1.
    At(State),
    /// In a round that reads only `EPSILON` and ends in the state, as a jump or because the transducer waits there.
    Skipping(State),
    /// The first transducer waits in the state, so the second one has to read this round.
    Waiting(State),
}

/// What a state of the result stands for.
///
/// Every path to a state leads to the same place, so what comes after it does not depend on what was read before it.
/// Only a jump whose first symbol is read apart from its second one has to remember its interval, and this can happen
/// only if the common level disappears.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// Both are in states on level 0.
    Start(State, State),
    /// The second one has not started the round.
    First(Inside, State),
    /// The first one has finished the round.
    Second(State, Inside),
    Both(Inside, Inside),
    /// The first one has finished the round, and the second one goes to its state under the symbols that its jump has
    /// read from the common level.
    Copy(State, State, Interval),
}

/// Where a transducer is after it has read the common level first in a round.
#[derive(Clone, Copy, Debug)]
enum After {
    Inside(Inside),
    /// It has finished the round, or its jump reads the same symbol from the level that is left.
    Done(State),
}

/// The composition while it is built.
///
/// In a round of the result, both transducers read a round with the same symbol on the common level, or one of them
/// reads a round with `EPSILON` there while the other one waits. A jump reads one symbol from both levels, so it
/// becomes a jump of the result under the symbols that the common level allows.
struct IdentityComposer<'a> {
    first: &'a IntervalNft,
    second: &'a IntervalNft,
    order: Order,
    keeps_levels: bool,
    draft: Draft<Interval>,
    states: FxHashMap<Place, State>,
    /// The states without transitions so far.
    stack: Vec<(State, Place)>,
    num_initial: usize,
    limits: &'a Limits,
}

impl<'a> IdentityComposer<'a> {
    fn new(
        first: &'a IntervalNft,
        second: &'a IntervalNft,
        order: Order,
        composition: Composition<'_>,
        limits: &'a Limits,
    ) -> Result<IdentityComposer<'a>, LimitExceeded> {
        let num_removed = if composition.keeps_levels { 1 } else { 2 };
        let num_levels = first.levels.num_levels() + second.levels.num_levels() - num_removed;

        Ok(IdentityComposer {
            first,
            second,
            order,
            keeps_levels: composition.keeps_levels,
            draft: Draft::new(num_levels, JumpMode::RepeatSymbol, None),
            states: FxHashMap::default(),
            stack: Vec::new(),
            num_initial: first.check_initial_pairs(second, limits)?,
            limits,
        })
    }

    fn compose(mut self) -> Result<IntervalNft, LimitExceeded> {
        for &first in &self.first.automaton.initial {
            for &second in &self.second.automaton.initial {
                let state = self.state_of(Place::Start(first, second))?;
                self.draft.initial.insert(state);
            }
        }

        while let Some((state, place)) = self.stack.pop() {
            self.expand(place)?;
            self.draft.flush(state);
        }

        let (nft, _) = self.draft.finish();

        Ok(nft)
    }

    /// Collects the transitions from a place.
    fn expand(&mut self, place: Place) -> Result<(), LimitExceeded> {
        match place {
            Place::Start(first, second) if self.order == Order::Chain => {
                self.start_chain(first, second)
            }
            Place::Start(first, second) => self.start_parallel(first, second),
            Place::First(inside, second) => self.join_chain(inside, second),
            Place::Second(first, inside) => second_half(self.second, inside)
                .try_for_each(|(interval, end)| self.add_move(interval, Place::Start(first, end))),
            Place::Both(inside, second) => {
                second_half(self.first, inside).try_for_each(|(interval, end)| {
                    self.add_move(interval, Place::Second(end, second))
                })
            }
            Place::Copy(first, second, interval) => {
                self.add_move(interval, Place::Start(first, second))
            }
        }
    }

    /// Lets the first transducer read the level before the common one.
    fn start_chain(&mut self, first: State, second: State) -> Result<(), LimitExceeded> {
        let post = &self.first.automaton.delta[first];
        let second_post = &self.second.automaton.delta[second];

        for (interval, target) in post.moves() {
            if self.first.levels.level(target) != Level::ZERO {
                self.add_move(interval, Place::First(Inside::At(target), second))?;
            } else if interval.is_epsilon() {
                self.add_move(interval, Place::First(Inside::Skipping(target), second))?;
            } else {
                // The jump reads the common level too.
                for entry in &second_post[second_post.overlapping(interval)] {
                    let shared = entry.key().shared_with(interval);

                    for &second in entry.targets() {
                        let place = if self.second.levels.level(second) == Level::ZERO {
                            Place::Start(target, second)
                        } else {
                            Place::Second(target, Inside::At(second))
                        };

                        self.add_move(shared, place)?;
                    }
                }
            }
        }

        if !second_post.epsilon_targets().is_empty() {
            let place = Place::First(Inside::Waiting(first), second);
            self.add_move(Interval::EPSILON, place)?;
        }

        Ok(())
    }

    /// Lets both read the common level after the first transducer has read the level before it.
    fn join_chain(&mut self, inside: Inside, second: State) -> Result<(), LimitExceeded> {
        let second_post = &self.second.automaton.delta[second];

        match inside {
            Inside::At(state) => {
                let post = &self.first.automaton.delta[state];

                for (interval, first, second) in shared_moves(post, second_post) {
                    self.end_chain(interval, first, second)?;
                }

                for &first in post.epsilon_targets() {
                    self.skip_second(first, second)?;
                }
            }
            Inside::Skipping(first) | Inside::Waiting(first) => {
                for &target in second_post.epsilon_targets() {
                    self.end_chain(Interval::EPSILON, first, target)?;
                }

                if inside == Inside::Skipping(first) {
                    self.skip_second(first, second)?;
                }
            }
        }

        Ok(())
    }

    /// Collects what follows after both have read `interval` from the common level and the second transducer has gone
    /// to the state `second`.
    fn end_chain(
        &mut self,
        interval: Interval,
        first: State,
        second: State,
    ) -> Result<(), LimitExceeded> {
        if self.second.levels.level(second) == Level::ZERO {
            if interval.is_epsilon() {
                self.skip_second(first, second)
            } else {
                // A jump reads the same symbol from the level after the common one.
                self.add_move(interval, Place::Start(first, second))
            }
        } else if self.keeps_levels {
            self.add_move(interval, Place::Second(first, Inside::At(second)))
        } else {
            self.second.automaton.delta[second]
                .moves()
                .try_for_each(|(interval, end)| self.add_move(interval, Place::Start(first, end)))
        }
    }

    /// Collects the end of a round in which the second transducer reads `EPSILON` from all its levels, as a jump or
    /// because it waits.
    fn skip_second(&mut self, first: State, second: State) -> Result<(), LimitExceeded> {
        let place = if self.keeps_levels && self.second.levels.num_levels() == 2 {
            Place::Second(first, Inside::Skipping(second))
        } else {
            Place::Start(first, second)
        };

        self.add_move(Interval::EPSILON, place)
    }

    /// Lets both read the common level, which is the first one of both.
    fn start_parallel(&mut self, first: State, second: State) -> Result<(), LimitExceeded> {
        let post = &self.first.automaton.delta[first];
        let second_post = &self.second.automaton.delta[second];

        for (interval, first, second) in shared_moves(post, second_post) {
            let first = after(self.first, interval, first);
            let second = after(self.second, interval, second);
            self.end_parallel(interval, first, second)?;
        }

        let waiting = if self.first.levels.num_levels() == 2 {
            After::Inside(Inside::Skipping(first))
        } else {
            After::Done(first)
        };

        for &target in second_post.epsilon_targets() {
            let second = after(self.second, Interval::EPSILON, target);
            self.end_parallel(Interval::EPSILON, waiting, second)?;
        }

        for &target in post.epsilon_targets() {
            let first = after(self.first, Interval::EPSILON, target);
            let second = After::Inside(Inside::Skipping(second));
            self.end_parallel(Interval::EPSILON, first, second)?;
        }

        Ok(())
    }

    /// Collects what follows after both have read `interval` from the common level.
    fn end_parallel(
        &mut self,
        interval: Interval,
        first: After,
        second: After,
    ) -> Result<(), LimitExceeded> {
        match (first, second) {
            (After::Done(first), After::Done(second)) => {
                self.add_move(interval, Place::Start(first, second))
            }
            (After::Done(first), After::Inside(second)) => {
                self.add_move(interval, Place::Second(first, second))
            }
            (After::Inside(first), After::Inside(second)) if self.keeps_levels => {
                self.add_move(interval, Place::Both(first, second))
            }
            (After::Inside(first), second) => {
                second_half(self.first, first).try_for_each(|(free, end)| {
                    let place = match second {
                        After::Inside(second) => Place::Second(end, second),
                        After::Done(second) => Place::Copy(end, second, interval),
                    };

                    self.add_move(free, place)
                })
            }
        }
    }

    /// Collects a transition to the state for `place`, a new one if there is none and the limits allow it.
    fn add_move(&mut self, interval: Interval, place: Place) -> Result<(), LimitExceeded> {
        let target = self.state_of(place)?;
        self.draft.add_move(interval, target);

        Ok(())
    }

    fn state_of(&mut self, place: Place) -> Result<State, LimitExceeded> {
        if let Some(&state) = self.states.get(&place) {
            return Ok(state);
        }

        let level = match place {
            Place::Start(..) => Level::ZERO,
            Place::First(..) | Place::Both(..) => Level::new(1),
            Place::Second(..) | Place::Copy(..) => Level::from_index(self.draft.num_levels() - 1),
        };

        let state = self.draft.add_state(level);
        self.limits
            .check_construction(self.draft.num_states(), self.num_initial)?;

        self.states.insert(place, state);
        self.stack.push((state, place));

        if let Place::Start(first, second) = place
            && self.first.automaton.finals.contains(first)
            && self.second.automaton.finals.contains(second)
        {
            self.draft.finals.insert(state);
        }

        Ok(state)
    }
}

impl IntervalNft {
    /// The composition on one level of each transducer, if one of them has jumps that copy a symbol and both have one
    /// or two levels.
    ///
    /// It relates the same words as [`compose_with`](IntervalNft::compose_with), but it does not look at the symbols
    /// of an interval one by one. All states of the result are on accepting runs.
    ///
    /// There is no result
    /// - if there are several common levels,
    /// - if neither transducer has a jump under other symbols than [`EPSILON`](Symbol::EPSILON),
    /// - if a transducer has more than two levels or [`DONT_CARE`](Symbol::DONT_CARE) at the start of an interval,
    /// - if both have two levels and the second ones are the common ones,
    /// - if both have two levels, the first ones are the common ones and kept, and the right transducer has such a
    ///   jump.
    ///
    /// # Errors
    ///
    /// A [`CompositionError`] if a transducer does not have the common level, if the result would have no levels, or if
    /// there would be more states or transitions than `limits` allow.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[doc(hidden)]
    pub fn compose_identities(
        &self,
        other: &IntervalNft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Option<IntervalNft>, CompositionError> {
        self.check_composition(other, composition)?;

        let Some(levels) = composition.only_levels() else {
            return Ok(None);
        };

        if !is_simple(self) || !is_simple(other) || !(copies_symbols(self) || copies_symbols(other))
        {
            return Ok(None);
        }

        let has_two_levels = |nft: &IntervalNft| nft.levels.num_levels() == 2;
        let common_levels = levels.map(Level::index);

        // The levels of the result stay in order if the transducers change their places, as only one of them has a
        // level before the common one or after it.
        let (first, second, order) = match common_levels {
            [1, 0] => (self, other, Order::Chain),
            [0, 1] => (other, self, Order::Chain),
            [0, 0] if has_two_levels(other) => (self, other, Order::Parallel),
            [0, 0] if has_two_levels(self) => (other, self, Order::Parallel),
            _ => return Ok(None),
        };

        let is_apart = order == Order::Parallel
            && composition.keeps_levels
            && has_two_levels(first)
            && copies_symbols(second);

        if is_apart {
            return Ok(None);
        }

        // A result with one level has no room for the places inside of a round, so it loses the common level only in
        // the end.
        let has_one_level = !composition.keeps_levels
            && first.levels.num_levels() + second.levels.num_levels() == 3;
        let composition = Composition {
            keeps_levels: composition.keeps_levels || has_one_level,
            ..composition
        };

        let mut nft =
            IdentityComposer::new(first, second, order, composition, limits)?.compose()?;

        if has_one_level {
            let common_level = match order {
                Order::Chain => Level::new(1),
                Order::Parallel => Level::ZERO,
            };

            nft = without_level(&nft, common_level);
        }

        nft.trim();

        Ok(Some(nft))
    }
}

/// The transducer without `level`.
fn without_level(nft: &IntervalNft, level: Level) -> IntervalNft {
    let labels = nft.automaton.delta.used_keys().iter().copied();
    let partition = labels.collect::<NftPartition>();
    let projected = partition.to_nft(nft).project_out([level]);
    let projected = projected.expect("another level is left");

    partition
        .from_nft(&projected)
        .expect("a projection adds no letters")
}

/// Whether the transducer has one level, or two levels and no transition from the second one to itself, and `DONT_CARE`
/// starts no interval.
fn is_simple(nft: &IntervalNft) -> bool {
    let num_levels = nft.levels.num_levels();
    let level_of = |state: State| nft.levels.level(state).index();
    let posts = nft.automaton.delta.posts().iter().enumerate();

    (1..=2).contains(&num_levels)
        && posts
            .filter(|(_, post)| !post.is_empty())
            .all(|(source, post)| {
                let source_level = level_of(State::from_index(source));

                source_level < num_levels
                    && post.iter().all(|entry| {
                        entry.key().start() != Symbol::DONT_CARE
                            && entry.targets().iter().all(|&target| {
                                level_of(target) < num_levels
                                    && (source_level, level_of(target)) != (1, 1)
                            })
                    })
            })
}

/// Whether the transducer has a jump under other symbols than `EPSILON`.
fn copies_symbols(nft: &IntervalNft) -> bool {
    let is_at_start = |state| nft.levels.level(state) == Level::ZERO;

    nft.levels.num_levels() == 2
        && nft
            .automaton
            .delta
            .transitions()
            .any(|t| is_at_start(t.source) && is_at_start(t.target) && !t.symbol.is_epsilon())
}

/// What a transducer reads from its second level, and the states on level 0 that it goes to.
fn second_half(nft: &IntervalNft, inside: Inside) -> impl Iterator<Item = (Interval, State)> {
    let (state, end) = match inside {
        Inside::At(state) => (Some(state), None),
        Inside::Skipping(end) | Inside::Waiting(end) => (None, Some(end)),
    };

    let moves = state
        .into_iter()
        .flat_map(|state| nft.automaton.delta[state].moves());

    moves.chain(end.map(|end| (Interval::EPSILON, end)))
}

/// Where a transducer is after a transition under `interval` to `target` from level 0.
fn after(nft: &IntervalNft, interval: Interval, target: State) -> After {
    if nft.levels.level(target) != Level::ZERO {
        After::Inside(Inside::At(target))
    } else if interval.is_epsilon() && nft.levels.num_levels() == 2 {
        After::Inside(Inside::Skipping(target))
    } else {
        After::Done(target)
    }
}

/// The transitions of two states that can be taken together, as the symbols that both read and the two targets.
fn shared_moves<'a>(
    first: &'a Post<Interval>,
    second: &'a Post<Interval>,
) -> impl Iterator<Item = (Interval, State, State)> {
    first.common(second).flat_map(|(first, second)| {
        let shared = first.key().shared_with(second.key());

        first.targets().iter().flat_map(move |&first| {
            second
                .targets()
                .iter()
                .map(move |&second| (shared, first, second))
        })
    })
}
