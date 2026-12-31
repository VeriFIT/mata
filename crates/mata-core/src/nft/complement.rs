//! Complements, and complete transducers, from which they are made.

use std::collections::BTreeSet;
use std::ops::Range;

use thiserror::Error;

use super::determinize::SubsetDraft;
use super::places::{Places, Walk};
use super::{DontCare, IntervalNft, JumpMode, Levels, Nft, Transducer};
use crate::delta::{Entry, in_order};
use crate::nfa::{UnknownSymbol, check_known};
use crate::{Interval, IntervalSet, Key, Level, LimitExceeded, Limits, Nfa, State, Symbol};

/// The states cannot be the sinks of a transducer, which are one state for every level, in the order of the levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[error("make_complete: there has to be one sink on each level, in the order of the levels")]
pub struct WrongSinks;

/// A subset construction over places whose result accepts where the transducer does not.
struct Construction<'p> {
    places: &'p Places<'p>,
    /// The symbols under which every state of the result has a transition.
    symbols: &'p [Symbol],
    /// A macrostate has its level, written as a state, and then a set of places.
    draft: SubsetDraft,
}

impl<'p> Construction<'p> {
    fn new(places: &'p Places<'p>, symbols: &'p [Symbol]) -> Construction<'p> {
        Construction {
            places,
            symbols,
            draft: SubsetDraft::new(places.levels().num_levels()),
        }
    }

    fn run(mut self, limits: &Limits) -> Result<Nft, LimitExceeded> {
        let places = self.places;

        // A state cannot jump over a level if it reads several symbols from there.
        if self.symbols.len() > 1 {
            let num_levels = places.levels().num_levels();
            limits.check_size(num_levels, num_levels.saturating_mul(self.symbols.len()))?;
        }

        let automaton = &places.nft().automaton;
        let first = self.state_of(&automaton.initial.to_sorted(), Level::ZERO);
        self.draft.nft.automaton.initial.insert(first);

        let used = places.used_symbols();

        // Every state has a transition under each of the needed symbols.
        let symbols = self
            .symbols
            .iter()
            .chain(&used)
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|symbol| (symbol, self.symbols.binary_search(&symbol).is_ok()))
            .collect::<Vec<_>>();

        let mut walk = Walk::new(places);
        let mut read = Vec::new();
        let mut moves = Vec::new();

        while let Some(source) = self.draft.next_open() {
            limits.check_construction(self.draft.nft.num_states(), SubsetDraft::NUM_INITIAL)?;
            let set = &self.draft.macrostate(source)[1..];
            walk.start(set, self.draft.nft.levels.level(source));
            walk.collect_symbols(&used, &mut read);

            let level = walk.level();
            let mut read = read.iter().peekable();

            // All symbols that no place reads itself lead to one state.
            let mut other_target = None;

            for &(symbol, is_needed) in &symbols {
                let is_read = read.next_if_eq(&&symbol).is_some();

                if !is_read && !is_needed {
                    continue;
                }

                if !is_read && let Some(target) = other_target {
                    moves.push((symbol, target));
                    continue;
                }

                let set = walk.after(symbol);

                if set.is_empty() && !is_needed {
                    continue;
                }

                let target = self.target_of(set, level, symbol);
                moves.push((symbol, target));

                if !is_read {
                    other_target = Some(target);
                }
            }

            self.draft
                .nft
                .automaton
                .delta
                .append_all_moves(source, &mut moves);
        }

        Ok(self.draft.nft)
    }

    /// The state of the result for the set on `level` after `symbol`.
    fn target_of(&mut self, set: &[State], level: Level, symbol: Symbol) -> State {
        if self.reads_only(set, symbol) {
            // One jump is enough up to the next level where there is a choice.
            let end = self.places.next_event(set, level);
            self.state_of(&self.places.follow(set, end, |_| true), end)
        } else {
            self.state_of(set, level)
        }
    }

    /// Whether `symbol` is the only one that leads on from a set, and the set has only cursors.
    fn reads_only(&self, set: &[State], symbol: Symbol) -> bool {
        self.symbols.iter().all(|&other| other == symbol)
            && set.iter().all(|&place| {
                self.places
                    .cursor(place)
                    .is_some_and(|(_, other)| other == symbol || self.places.reads_any(other))
            })
    }

    /// The state of the result for a set of places on `level`, which is new if there is none yet.
    fn state_of(&mut self, set: &[State], level: Level) -> State {
        let (state, is_new) = self.draft.state_of(level, |macrostate| {
            macrostate.push(State::from_index(level.index()));
            macrostate.extend_from_slice(set);
        });

        if is_new && level == Level::ZERO && !self.places.is_accepting(set) {
            self.draft.nft.automaton.finals.insert(state);
        }

        state
    }
}

impl Nft {
    /// A transducer for the words over `symbols` that this one rejects.
    ///
    /// A word has the symbols of all tapes in turns, and as many on each. [`EPSILON`](Symbol::EPSILON) is a symbol like
    /// any other here. [`DONT_CARE`](Symbol::DONT_CARE) stands for all of `symbols` and is itself not in the words.
    ///
    /// Every state of the result that a run reaches has a transition under each of `symbols`. If this transducer has an
    /// initial state, the result is deterministic.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// // Pairs of equal words over a and b.
    /// let complement = Nft::identity(b"ab", 2)?.complement(b"ab");
    ///
    /// assert!(complement.accepts([b"ab", b"aa"]));
    /// assert!(!complement.accepts([b"ab", b"ab"]));
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement(&self, symbols: impl IntoIterator<Item: Into<Symbol>>) -> Nft {
        self.complement_with(DontCare::Replace(&in_order(symbols)))
    }

    /// Does the same as [`complement`](Nft::complement) for the words over the symbols that `dont_care` has.
    ///
    /// With [`Keep`](DontCare::Keep), the only symbol is [`DONT_CARE`](Symbol::DONT_CARE), which only transitions under
    /// it read.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn complement_with(&self, dont_care: DontCare<'_>) -> Nft {
        Limits::unlimited(|limits| self.complement_limited(dont_care, limits))
    }

    /// Does the same as [`complement`](Nft::complement), but gives up if the result or a deterministic transducer on
    /// the way exceeds one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn complement_within(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        limits: &Limits,
    ) -> Result<Nft, LimitExceeded> {
        self.complement_limited(DontCare::Replace(&in_order(symbols)), limits)
    }

    /// Does the same for the symbols that [`complement_with`](Nft::complement_with) takes.
    #[doc(hidden)]
    pub fn complement_limited(
        &self,
        dont_care: DontCare<'_>,
        limits: &Limits,
    ) -> Result<Nft, LimitExceeded> {
        let letters = dont_care
            .letters()
            .unwrap_or_else(|| vec![Symbol::DONT_CARE]);

        if self.automaton.initial.is_empty() {
            return Nft::universal(&letters, self.levels.num_levels(), limits);
        }

        if self.is_unwound(dont_care) {
            let mut complement = self.determinize_within(limits)?;
            complement.check_completion(&letters, limits)?;
            complement.complete_with_new_sinks(&letters);
            complement.invert_finals();
            complement.automaton.check_limits(limits)?;

            return Ok(complement);
        }

        let mode = JumpMode::default();
        let places = Places::new(self.read_as(mode), dont_care);

        let complement = Construction::new(&places, &letters).run(limits)?;
        complement.automaton.check_limits(limits)?;

        Ok(complement)
    }

    /// A transducer that accepts every word over `symbols`, also one with more symbols on some tapes than on others.
    fn universal(
        symbols: &[Symbol],
        num_levels: usize,
        limits: &Limits,
    ) -> Result<Nft, LimitExceeded> {
        // With one level, a word without a symbol is the empty one.
        let epsilon = (num_levels > 1).then_some(Symbol::EPSILON);
        let symbols = symbols
            .iter()
            .copied()
            .chain(epsilon)
            .collect::<BTreeSet<_>>();

        limits.check_size(num_levels, num_levels.saturating_mul(symbols.len()))?;

        let mut automaton = Nfa::with_states(num_levels);
        let first = State::from(0);
        automaton.initial.insert(first);
        automaton.finals.insert(first);

        // There is one state on each level.
        for state in automaton.states() {
            let next = State::from_index((state.index() + 1) % num_levels);

            for &symbol in &symbols {
                automaton.delta.insert(state, symbol, next);
            }
        }

        Ok(Nft {
            automaton,
            levels: Levels::new(num_levels, Level::all(num_levels)),
        })
    }

    /// Makes exactly those states on level 0 final that are not final.
    fn invert_finals(&mut self) {
        let finals = self
            .round_starts()
            .filter(|&state| !self.automaton.finals.contains(state))
            .collect();

        self.automaton.finals = finals;
    }
}

impl Nft {
    /// The symbols of all transitions, or only of those from the states on `level`, sorted and each of them once.
    #[must_use]
    pub fn used_symbols(&self, level: Option<Level>) -> Vec<Symbol> {
        let Some(level) = level else {
            return self.automaton.delta.used_keys().to_vec();
        };

        let posts = self.automaton.delta.posts().iter().zip(self.states());

        let symbols = posts
            .filter(|&(_, state)| self.levels.level(state) == level)
            .flat_map(|(post, _)| post.iter().map(Entry::key))
            .collect::<BTreeSet<_>>();

        symbols.into_iter().collect()
    }

    /// Whether every reachable state has a transition under each of `symbols`.
    ///
    /// A transition under [`DONT_CARE`](Symbol::DONT_CARE) counts for all symbols but [`EPSILON`](Symbol::EPSILON).
    ///
    /// # Errors
    ///
    /// [`UnknownSymbol`] if the search meets a transition under a symbol that is neither among `symbols` nor one of
    /// these two.
    pub fn is_complete(
        &self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Result<bool, UnknownSymbol> {
        self.is_complete_over(&in_order(symbols))
    }

    /// Adds transitions to sinks wherever a state has none under one of `symbols`.
    ///
    /// The result is the sinks, or `None` if no state misses a transition. They are new states, one on each level in
    /// the order of the levels, and a sink leads to the one on the next level under all symbols. A transition under
    /// [`DONT_CARE`](Symbol::DONT_CARE) counts for no other symbol here.
    ///
    /// ```
    /// use mata_core::{LevelError, Levels, Nfa, Nft, State};
    ///
    /// let automaton = Nfa {
    ///     delta: [(0, b'a', 1), (1, b'a', 0)].into(),
    ///     initial: [0].into(),
    ///     ..Nfa::new()
    /// };
    ///
    /// let mut nft = Nft::new(automaton, Levels::new(2, [0, 1]))?;
    /// let [sink, inner_sink] = [2, 3].map(State::from);
    /// assert_eq!(nft.make_complete(b"ab"), Some(vec![sink, inner_sink]));
    /// assert_eq!(nft.automaton().delta[0].targets(b'b'), [inner_sink]);
    /// assert_eq!(nft.automaton().delta[inner_sink].targets(b'a'), [sink]);
    /// assert_eq!(nft.is_complete(b"ab"), Ok(true));
    /// assert_eq!(nft.make_complete(b"ab"), None);
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete(
        &mut self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
    ) -> Option<Vec<State>> {
        self.complete_over(&in_order(symbols))
    }

    /// Does the same as [`make_complete`](Nft::make_complete), but changes nothing if the transducer would exceed one
    /// of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn make_complete_within(
        &mut self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        limits: &Limits,
    ) -> Result<Option<Vec<State>>, LimitExceeded> {
        let symbols = in_order(symbols);
        self.check_completion(&symbols, limits)?;

        Ok(self.complete_over(&symbols))
    }

    /// Does the same as [`make_complete`](Nft::make_complete) with states of the transducer as the sinks, and returns
    /// whether a state missed a transition.
    ///
    /// There is one sink for each level, in the order of the levels. They are completed like the other states.
    ///
    /// # Errors
    ///
    /// [`WrongSinks`] if `sinks` are not such states.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete_with(
        &mut self,
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        sinks: impl IntoIterator<Item: Into<State>>,
    ) -> Result<bool, WrongSinks> {
        let sinks = sinks.into_iter().map(Into::into).collect::<Vec<State>>();
        self.complete_with_sinks(&in_order(symbols), &sinks)
    }
}

impl IntervalNft {
    /// The symbols of all transitions, or only of those from the states on `level`.
    #[must_use]
    pub fn used_symbols(&self, level: Option<Level>) -> IntervalSet {
        let posts = self.automaton.delta.posts().iter().zip(self.states());

        posts
            .filter(|&(_, state)| level.is_none_or(|level| self.levels.level(state) == level))
            .flat_map(|(post, _)| post.iter().map(Entry::key))
            .collect()
    }

    /// Whether every reachable state has a transition under each of `symbols`.
    ///
    /// A transition under [`DONT_CARE`](Symbol::DONT_CARE) counts for all symbols but [`EPSILON`](Symbol::EPSILON).
    ///
    /// # Errors
    ///
    /// [`UnknownSymbol`] if the search meets a transition under a symbol that is neither among `symbols` nor one of
    /// these two.
    pub fn is_complete(&self, symbols: &IntervalSet) -> Result<bool, UnknownSymbol> {
        self.is_complete_over(symbols)
    }

    /// Adds transitions to sinks wherever a state has none under one of `symbols`.
    ///
    /// The result is the sinks, or `None` if no state misses a transition. They are new states, one on each level in
    /// the order of the levels, and a sink leads to the one on the next level under all symbols. A transition under
    /// [`DONT_CARE`](Symbol::DONT_CARE) counts for no other symbol here.
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNfa, IntervalNft, IntervalSet, State};
    ///
    /// let mut nfa = IntervalNfa::new();
    /// nfa.delta.insert(0, Interval::try_from('3'..='5')?, 0);
    /// nfa.initial.insert(0);
    ///
    /// let mut nft = IntervalNft::from(nfa);
    /// let symbols = IntervalSet::from([Interval::try_from('0'..='9')?]);
    /// let sink = State::from(1);
    /// assert_eq!(nft.make_complete(&symbols), Some(vec![sink]));
    /// assert_eq!(nft.automaton().delta[0].targets('7'), [sink]);
    /// assert_eq!(nft.is_complete(&symbols), Ok(true));
    /// assert_eq!(nft.make_complete(&symbols), None);
    /// # Ok::<(), mata_core::IntervalError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete(&mut self, symbols: &IntervalSet) -> Option<Vec<State>> {
        self.complete_over(&separate_dont_care(symbols))
    }

    /// Does the same as [`make_complete`](IntervalNft::make_complete), but changes nothing if the transducer would
    /// exceed one of `limits`.
    ///
    /// # Errors
    ///
    /// [`LimitExceeded`] if there would be more states or transitions than `limits` allow.
    pub fn make_complete_within(
        &mut self,
        symbols: &IntervalSet,
        limits: &Limits,
    ) -> Result<Option<Vec<State>>, LimitExceeded> {
        let symbols = separate_dont_care(symbols);
        self.check_completion(&symbols, limits)?;

        Ok(self.complete_over(&symbols))
    }

    /// Does the same as [`make_complete`](IntervalNft::make_complete) with states of the transducer as the sinks, and
    /// returns whether a state missed a transition.
    ///
    /// There is one sink for each level, in the order of the levels. They are completed like the other states.
    ///
    /// # Errors
    ///
    /// [`WrongSinks`] if `sinks` are not such states.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn make_complete_with(
        &mut self,
        symbols: &IntervalSet,
        sinks: impl IntoIterator<Item: Into<State>>,
    ) -> Result<bool, WrongSinks> {
        let sinks = sinks.into_iter().map(Into::into).collect::<Vec<State>>();
        self.complete_with_sinks(&separate_dont_care(symbols), &sinks)
    }
}

impl<K: Key> Transducer<K> {
    /// Whether every reachable state has a transition under each of the sorted `symbols`, or under
    /// [`DONT_CARE`](Symbol::DONT_CARE) for all of them but [`EPSILON`](Symbol::EPSILON).
    fn is_complete_over(&self, symbols: &[K]) -> Result<bool, UnknownSymbol> {
        let needs_epsilon = symbols.last().is_some_and(|key| key.is_epsilon());

        self.automaton.all_reachable_posts(|post| {
            let letters = post
                .iter()
                .map(Entry::key)
                .filter(|key| key.first_symbol() < Symbol::DONT_CARE)
                .map(|key| key.part_below(Symbol::DONT_CARE));

            check_known(letters, symbols)?;

            let is_complete = if post.entry(Symbol::DONT_CARE).is_some() {
                post.has_epsilon() || !needs_epsilon
            } else {
                post.covers(symbols)
            };

            Ok(is_complete)
        })
    }

    /// Adds transitions to new sinks wherever a state has none under one of the sorted `symbols`.
    ///
    /// The result is the sinks, or nothing if no state misses a transition.
    fn complete_over(&mut self, symbols: &[K]) -> Option<Vec<State>> {
        let delta = &self.automaton.delta;
        let mut states = self.automaton.states();
        let is_incomplete = |state: State| !delta[state].covers(symbols);

        states
            .any(is_incomplete)
            .then(|| self.complete_with_new_sinks(symbols))
    }

    /// Adds transitions under the sorted `symbols` where there are none.
    ///
    /// They lead to the sinks in the result, new states with one on each level. The sinks are there even if no
    /// transition leads to them.
    fn complete_with_new_sinks(&mut self, symbols: &[K]) -> Vec<State> {
        let num_states = self.num_states();
        let sinks = Limits::unlimited(|limits| self.add_state_on_each_level(limits));

        if self.complete_states(0..num_states, symbols, &sinks) {
            self.complete_states(num_states..self.num_states(), symbols, &sinks);
        }

        sinks
    }

    /// Adds a state on each level, unless the transducer would exceed one of `limits`. Returns the states in the order
    /// of their levels.
    #[doc(hidden)]
    pub fn add_state_on_each_level(
        &mut self,
        limits: &Limits,
    ) -> Result<Vec<State>, LimitExceeded> {
        let num_levels = self.levels.num_levels();
        self.automaton.check_growth(limits, num_levels, 0)?;

        let states = Level::all(num_levels).map(|level| self.push_state(level));

        Ok(states.collect())
    }

    /// Does the same as [`complete_with_new_sinks`](Transducer::complete_with_new_sinks) with states of the transducer
    /// as the sinks, one for each level, and returns whether a state missed a transition.
    fn complete_with_sinks(&mut self, symbols: &[K], sinks: &[State]) -> Result<bool, WrongSinks> {
        let num_states = self.num_states();
        let levels = sinks
            .iter()
            .map(|&sink| (sink.index() < num_states).then(|| self.levels.level(sink)));

        if levels.eq(Level::all(self.levels.num_levels()).map(Some)) {
            Ok(self.complete_states(0..num_states, symbols, sinks))
        } else {
            Err(WrongSinks)
        }
    }

    /// Checks the size with new sinks and transitions under all of the sorted `symbols`.
    fn check_completion(&self, symbols: &[K], limits: &Limits) -> Result<(), LimitExceeded> {
        if *limits == Limits::NONE {
            return Ok(());
        }

        let delta = &self.automaton.delta;
        let states = self.automaton.states();
        let num_missing = states
            .map(|state| delta[state].missing(symbols).count())
            .sum::<usize>();

        let num_sinks = if num_missing > 0 {
            self.levels.num_levels()
        } else {
            0
        };

        let num_new = num_missing.saturating_add(num_sinks.saturating_mul(symbols.len()));

        self.automaton.check_growth(limits, num_sinks, num_new)
    }

    /// Adds the missing transitions of `states` and returns whether there were some.
    fn complete_states(&mut self, states: Range<usize>, symbols: &[K], sinks: &[State]) -> bool {
        self.automaton.delta.allocate(states.end);

        let posts = &mut self.automaton.delta.posts_mut()[states.clone()];
        let mut is_changed = false;

        for (state, post) in states.zip(posts) {
            let level = self.levels.level(State::from_index(state));
            is_changed |= post.complete(symbols, sinks[self.levels.after(level).index()]);
        }

        is_changed
    }
}

/// The intervals of `symbols`, where one that starts at [`DONT_CARE`](Symbol::DONT_CARE) stays apart.
fn separate_dont_care(symbols: &IntervalSet) -> Vec<Interval> {
    let parts = |interval: &Interval| interval.split_before(Symbol::DONT_CARE);
    symbols.iter().flat_map(parts).collect()
}
