//! Finite transducers, which read a word from each of several tapes and so relate words to each other.
//!
//! An [`Nft`] reads symbols, and an [`IntervalNft`] reads intervals of them. Both are a [`Transducer`]. Its page says
//! how a run goes through the tapes, and lists the [methods by task](Transducer#methods-by-task).
//!
//! The tapes are numbered from 0 by a [`Level`]. With two tapes, tape 0 is often seen as the input and tape 1 as the
//! output.
//!
//! ```
//! use mata_core::nft::Chain;
//! use mata_core::{Nfa, Nft, Symbol};
//!
//! // Reads a and writes b, or reads c and writes c. A single symbol is for both tapes.
//! let mut nft = Nft::empty_word(2)?;
//! nft.insert_transition(0, b"ab", 0)?;
//! nft.insert_transition(0, b"c", 0)?;
//!
//! assert!(nft.accepts([b"ac", b"bc"]));
//! assert!(!nft.accepts([b"ac", b"ac"]));
//!
//! // What it writes for a word.
//! let written = Chain::new([&nft])?.apply(b"aca")?;
//! assert!(written.is_equivalent_to(&Nfa::from_word(b"bcb")));
//!
//! // What it writes for all words of an automaton, here a and cc. The output is tape 1.
//! let inputs = Nfa::from_word(b"a") | &Nfa::from_word(b"cc");
//! let outputs = Nft::from_nfa(&inputs, 2, None)?.compose(&nft)?.project_to([1])?;
//! assert!(outputs.automaton().accepts(b"b"));
//! assert!(outputs.automaton().accepts(b"cc"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod apply;
mod chain;
mod complement;
mod compose;
mod determinize;
mod epsilon;
mod inclusion;
mod insert;
mod intervals;
mod invert;
mod jumps;
mod levels;
mod places;
mod post;
mod product;
mod text;
mod words;

pub use chain::{Chain, ChainError, ChainMinimization};
pub use complement::WrongSinks;
#[doc(hidden)]
pub use compose::{AlignedLevel, Operands, aligned_levels};
pub use compose::{Composition, CompositionError, CompositionNormalization, Side, TransitionLabel};
pub use determinize::Rounds;
pub use insert::InsertError;
pub use intervals::NftPartition;
pub use jumps::DontCare;
#[doc(hidden)]
pub use jumps::{JumpMode, ReadAs};
pub use levels::ProjectionError;
pub use post::{EpsilonClosure, Reached, TapeWords};
pub use product::{EpsilonPairing, ProductOptions};
pub use text::{IntervalNftBuilder, IntervalNftReader, NftBuilder, NftReader};
pub use words::{NftWords, WordsOfLengthsError};

use std::{iter, mem};

pub use mata_types::{LevelError, Levels, UnknownLevel};

use self::insert::to_keys;
use self::levels::LevelGroups;
use crate::delta::{Entry, Post, StateUnion};
use crate::{
    Automaton, Delta, Interval, Key, Level, LimitExceeded, Limits, Nfa, Renaming, State, Symbol,
};

/// A finite automaton that reads several tapes and accepts tuples of words, one word per tape.
///
/// Every state is on a [`Level`], the number of the tape from which its transitions read. A run starts on level 0 and
/// passes through the levels in increasing order. Between two states on level 0 it takes one symbol from each tape, or
/// nothing from a tape that it leaves under [`EPSILON`](Symbol::EPSILON). A transition under
/// [`DONT_CARE`](Symbol::DONT_CARE) reads any one symbol.
///
/// ```text
/// level 0        level 1        level 0
///    p  --- a --->  q  --- b --->  p      reads a from tape 0 and b from tape 1
///    p  ----------- c ---------->  p      a jump, which reads c from both tapes
/// ```
///
/// A transition that passes over levels is a jump. It reads its symbol from its first level and from every level that
/// it passes, so one from level 0 to level 0 reads from all tapes. Under `DONT_CARE`, these can be different symbols.
///
/// These rules hold for the levels of every transducer, and what makes or changes one returns an error otherwise.
/// - There is at least one level and at most [`MAX_LEVELS`](Level::MAX_LEVELS).
/// - Every state has a level, which is below the number of levels.
/// - The initial and the final states are on level 0.
/// - A transition leads to a higher level or to level 0.
///
/// ```
/// use mata_core::{Level, LevelError, Levels, Nfa, Nft};
///
/// // Relates every word over a to the word over b of the same length.
/// let automaton = Nfa {
///     delta: [(0, b'a', 1), (1, b'b', 0)].into(),
///     initial: [0].into(),
///     finals: [0].into(),
/// };
///
/// let nft = Nft::new(automaton.clone(), Levels::new(2, [0, 1]))?;
/// assert_eq!(nft.levels().level(1), Level::new(1));
/// assert!(!nft.has_jumps());
///
/// let error = Nft::new(automaton, Levels::new(2, [1, 0])).unwrap_err();
/// assert_eq!(error.to_string(), "initial state 0 has level 1, expected 0");
/// # Ok::<(), LevelError>(())
/// ```
///
/// # Methods by task
///
/// - Make one from an [automaton](Nft::from_nfa) or a [text](Nft::parse), or start with
///   [`empty_word`](Transducer::empty_word) and add transitions with
///   [`insert_transition`](Transducer::insert_transition). The crate `mata-strings` makes one that replaces a pattern.
/// - Ask it with [`accepts`](Transducer::accepts), [`is_lang_empty`](Transducer::is_lang_empty) and
///   [`words`](Nft::words).
/// - Apply it to a word with a [`Chain`], or to all words of an automaton as the example of the module
///   [`nft`](crate::nft) does.
/// - Run two of them one after the other with [`compose`](Nft::compose).
/// - Change the tapes with [`inverted`](Transducer::inverted), which exchanges them,
///   [`project_to`](Transducer::project_to), which keeps some of them, and
///   [`with_inserted_levels`](Transducer::with_inserted_levels), which adds new ones.
/// - Combine them with [`union`](Transducer::union), [`intersection`](Nft::intersection),
///   [`complement`](Nft::complement) and [`concat`](Transducer::concat).
/// - Compare them with [`is_included_in`](Nft::is_included_in) and [`is_equivalent_to`](Nft::is_equivalent_to).
/// - Change the form with [`determinize`](Nft::determinize), [`minimize`](Nft::minimize),
///   [`remove_epsilon`](Transducer::remove_epsilon), [`trim`](Transducer::trim) and
///   [`reduce_by_simulation`](Nft::reduce_by_simulation).
/// - Print it with `{}` or [`write_mata`](Nft::write_mata) in the `.mata` format, or with
///   [`write_dot`](Nft::write_dot) as a graph.
//
// The C++ API has the same fields in this order and does not enforce the rules.
#[derive(Clone, Debug)]
#[repr(C)]
pub struct Transducer<K: Key = Symbol> {
    automaton: Automaton<K>,
    levels: Levels,
}

impl<K: Key> Transducer<K> {
    /// The transducer with the states and transitions of `automaton` and one of `levels` for each state.
    ///
    /// # Errors
    ///
    /// A [`LevelError`] if the levels break a rule or if a transition leads to a missing state.
    pub fn new(automaton: Automaton<K>, levels: Levels) -> Result<Transducer<K>, LevelError> {
        check_targets(&automaton, automaton.states())?;
        Transducer::with_any_targets(automaton, levels)
    }

    /// The transducer with one state that accepts only the empty word on each of `num_levels` tapes.
    ///
    /// # Errors
    ///
    /// [`NoLevels`](LevelError::NoLevels) if `num_levels` is 0, [`TooMany`](LevelError::TooMany) if it is above
    /// [`MAX_LEVELS`](Level::MAX_LEVELS).
    pub fn empty_word(num_levels: usize) -> Result<Transducer<K>, LevelError> {
        let nothing_read = Automaton::universal(iter::empty::<K>());
        Transducer::new(nothing_read, Levels::all_zero(num_levels, 1))
    }

    /// The transducer with the states and the transitions of `nfa`, which reads one symbol from each of `num_levels`
    /// tapes in turns.
    ///
    /// The level of a state is the number of symbols on the way to it, without whole rounds through the tapes. A state
    /// that no run enters is on level 0.
    ///
    /// ```
    /// use mata_core::{Level, LevelError, Nfa, Nft};
    ///
    /// let nft = Nft::from_interleaved(Nfa::from_word(b"abcb"), 2)?;
    /// assert_eq!(**nft.levels(), [0, 1, 0, 1, 0].map(Level::new));
    ///
    /// let error = Nft::from_interleaved(Nfa::from_word(b"a"), 2).unwrap_err();
    /// assert_eq!(error.to_string(), "final state 1 has level 1, expected 0");
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// - [`NoLevels`](LevelError::NoLevels) if `num_levels` is 0, [`TooMany`](LevelError::TooMany) if it is above
    ///   [`MAX_LEVELS`](Level::MAX_LEVELS).
    /// - [`UnknownTarget`](LevelError::UnknownTarget) if a transition leads to a missing state.
    /// - [`Ambiguous`](LevelError::Ambiguous) if two ways to a state give it different levels.
    /// - [`Final`](LevelError::Final) if a run to a final state does not read the same number of symbols from every
    ///   tape.
    pub fn from_interleaved(
        nfa: Automaton<K>,
        num_levels: usize,
    ) -> Result<Transducer<K>, LevelError> {
        if num_levels == 0 {
            return Err(LevelError::NoLevels);
        }

        let mut levels = Levels::all_zero(num_levels, nfa.num_states());
        levels.check_limit()?;
        let mut is_reached = vec![false; nfa.num_states()];
        let mut stack = nfa.initial.to_vec();

        for &state in &stack {
            is_reached[state] = true;
        }

        while let Some(source) = stack.pop() {
            let next = levels.after(levels.level(source));

            for target in nfa.delta[source].successors() {
                if target.index() >= is_reached.len() {
                    return Err(LevelError::UnknownTarget { source, target });
                }

                if !is_reached[target] {
                    is_reached[target] = true;
                    levels.set(target, next);
                    stack.push(target);
                } else if levels.level(target) != next {
                    return Err(LevelError::Ambiguous { state: target });
                }
            }
        }

        if is_reached.contains(&false) {
            let is_unreached = |state: &State| !is_reached[*state];
            check_targets(&nfa, nfa.states().filter(is_unreached))?;
        }

        // All transitions fit the levels now, so only a final state can be on a wrong one.
        let mut finals = nfa.finals.iter().map(|&state| (state, levels.level(state)));

        if let Some((state, level)) = finals.find(|&(_, level)| level != Level::ZERO) {
            return Err(LevelError::Final { state, level });
        }

        Ok(Transducer {
            automaton: nfa,
            levels,
        })
    }

    /// The states and the transitions. Without the levels, they are an automaton that reads the symbols of all tapes in
    /// turns.
    #[must_use]
    pub fn automaton(&self) -> &Automaton<K> {
        &self.automaton
    }

    /// The levels of the states.
    #[must_use]
    pub fn levels(&self) -> &Levels {
        &self.levels
    }

    /// The parts from which [`new`](Transducer::new) makes the transducer again.
    #[must_use]
    pub fn into_parts(self) -> (Automaton<K>, Levels) {
        (self.automaton, self.levels)
    }

    /// The number of states.
    #[inline]
    #[must_use]
    pub fn num_states(&self) -> usize {
        self.automaton.num_states()
    }

    /// The states of the transducer in increasing order.
    pub fn states(&self) -> impl ExactSizeIterator<Item = State> + Clone + use<K> {
        self.automaton.states()
    }

    /// Whether no words are accepted.
    #[must_use]
    pub fn is_lang_empty(&self) -> bool {
        self.automaton.is_lang_empty()
    }

    /// Whether the two transducers have the same transitions, levels, initial and final states with the same numbers.
    #[must_use]
    pub fn is_identical(&self, other: &Transducer<K>) -> bool {
        self.levels == other.levels && self.automaton.is_identical(&other.automaton)
    }

    /// Adds a state without transitions and returns it.
    ///
    /// # Errors
    ///
    /// [`OutOfRange`](LevelError::OutOfRange) if the transducer does not have the level.
    ///
    /// # Panics
    ///
    /// If the transducer has [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_state(&mut self, level: impl Into<Level>) -> Result<State, LevelError> {
        let level = level.into();

        self.levels
            .check(State::from_index(self.num_states()), level)?;

        Ok(self.push_state(level))
    }

    /// Makes `state` initial, and says whether it was not before.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is no such state or if it is not on level 0.
    pub fn insert_initial(&mut self, state: impl Into<State>) -> Result<bool, InsertError> {
        let state = state.into();
        self.check_states(&[state])?;

        match self.levels.level(state) {
            Level::ZERO => Ok(self.automaton.initial.insert(state)),
            level => Err(LevelError::Initial { state, level }.into()),
        }
    }

    /// Makes `state` final, and says whether it was not before.
    ///
    /// # Errors
    ///
    /// An [`InsertError`] if there is no such state or if it is not on level 0.
    pub fn insert_final(&mut self, state: impl Into<State>) -> Result<bool, InsertError> {
        let state = state.into();
        self.check_states(&[state])?;

        match self.levels.level(state) {
            Level::ZERO => Ok(self.automaton.finals.insert(state)),
            level => Err(LevelError::Final { state, level }.into()),
        }
    }

    /// Makes `state` not initial, and says whether it was before.
    pub fn remove_initial(&mut self, state: impl Into<State>) -> bool {
        self.automaton.initial.remove(state)
    }

    /// Makes `state` not final, and says whether it was before.
    pub fn remove_final(&mut self, state: impl Into<State>) -> bool {
        self.automaton.finals.remove(state)
    }

    /// Removes the states that are on no accepting run and returns the new numbers of the others.
    pub fn trim(&mut self) -> Renaming {
        let renaming = self.automaton.trim();
        self.levels.rename(&renaming);

        renaming
    }

    /// Removes the states from which no run reaches a final state and returns the new numbers of the others.
    ///
    /// If all states can be reached, this does the same as [`trim`](Transducer::trim) in less time.
    pub fn trim_reachable(&mut self) -> Renaming {
        let renaming = Renaming::keeping(&self.automaton.terminating_marks(&self.automaton.finals));
        self.automaton.rename(&renaming);
        self.levels.rename(&renaming);

        renaming
    }

    /// Replaces several initial states by one new state, which is also final if an initial state was. A transducer with
    /// at most one initial state stays as it is, unlike with [`add_unified_initial`](Transducer::add_unified_initial).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unify_initial(&mut self) {
        if self.automaton.initial.len() > 1 {
            self.add_unified_initial();
        }
    }

    /// Replaces several final states by one new state, which is also initial if an initial state was final. A
    /// transducer with at most one final state stays as it is, unlike with
    /// [`add_unified_final`](Transducer::add_unified_final).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unify_final(&mut self) {
        if self.automaton.finals.len() > 1 {
            self.add_unified_final();
        }
    }

    /// Adds a state with the transitions of all initial states, which becomes the only initial state. It is new even if
    /// there was just one initial state. [`unify_initial`](Transducer::unify_initial) keeps that one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_unified_initial(&mut self) -> State {
        let state = self.automaton.add_unified_initial();
        self.levels.set(state, Level::ZERO);

        state
    }

    /// Adds a state with transitions from all states that have one to a final state, which becomes the only final
    /// state. It is new even if there was just one final state. [`unify_final`](Transducer::unify_final) keeps that
    /// one.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn add_unified_final(&mut self) -> State {
        let state = self.automaton.add_unified_final();
        self.levels.set(state, Level::ZERO);

        state
    }
}

/// The transducer with one tape that accepts the words of the automaton.
impl<K: Key> From<Automaton<K>> for Transducer<K> {
    fn from(automaton: Automaton<K>) -> Transducer<K> {
        let levels = Levels::all_zero(1, automaton.num_states());
        Transducer { automaton, levels }
    }
}

impl<K: Key> Transducer<K> {
    /// The transducer that accepts the tuples of words of this one and those of `other`.
    ///
    /// The states of `other` follow those of this transducer in the same order. A transducer without an initial or a
    /// final state is left out. [`unite`](Transducer::unite) does the same in place.
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// let nft = Nft::identity(b"a", 2)?;
    /// let union = nft.union(&Nft::identity(b"b", 2)?)?;
    /// assert_eq!(union.num_states(), 4);
    ///
    /// let error = nft.union(&Nft::identity(b"", 3)?).unwrap_err();
    /// assert_eq!(error.to_string(), "the transducers have 2 and 3 levels");
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn union(&self, other: &Transducer<K>) -> Result<Transducer<K>, LevelError> {
        let mut union = self.clone();
        union.unite(other.clone())?;

        Ok(union)
    }

    /// Makes the transducer accept the tuples of words of `other` too.
    ///
    /// The states of `other` follow those of this transducer in the same order. A transducer without an initial or a
    /// final state is left out.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn unite(&mut self, other: Self) -> Result<(), LevelError> {
        self.check_num_levels(&other)?;

        let has_runs =
            |nft: &Self| !nft.automaton.initial.is_empty() && !nft.automaton.finals.is_empty();

        if !has_runs(self) {
            *self = other;
        } else if has_runs(&other) {
            self.append_levels(&other);
            self.automaton.unite(other.automaton);
        }

        Ok(())
    }

    /// The transducer that accepts the tuples of words that consist of a tuple of this one and one of `other`, tape by
    /// tape.
    ///
    /// Its states are those that [`append`](Transducer::append) gives, which does the same in place.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn concat(&self, other: &Transducer<K>) -> Result<Transducer<K>, LevelError> {
        let mut concatenation = self.clone();
        concatenation.append(other.clone())?;

        Ok(concatenation)
    }

    /// The same as [`concat`](Transducer::concat), but with transitions under `epsilon` between the transducers, as
    /// [`append_over`](Transducer::append_over) adds them.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn concat_over(
        &self,
        other: &Transducer<K>,
        epsilon: impl Into<Symbol>,
    ) -> Result<Transducer<K>, LevelError> {
        let mut concatenation = self.clone();
        concatenation.append_over(other.clone(), epsilon)?;

        Ok(concatenation)
    }

    /// Makes the transducer accept the tuples of words that consist of one of its tuples and one of `other`, tape by
    /// tape.
    ///
    /// The states of `other` follow those of this transducer in the same order. Every state that was final takes over
    /// the transitions of the initial states of `other`, and stays final if one of these is final.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn append(&mut self, other: Self) -> Result<(), LevelError> {
        self.check_num_levels(&other)?;
        self.append_levels(&other);
        self.automaton.append(other.automaton);

        Ok(())
    }

    /// Does the same as [`append`](Transducer::append), but connects the transducers by transitions under `epsilon`.
    ///
    /// A path over new states, one on each level after level 0, leads from every state that was final to all initial
    /// states of `other`. If there are many more levels than states, it is a jump that repeats `epsilon` instead. The
    /// final states of the result are those of `other`.
    ///
    /// # Errors
    ///
    /// [`Mismatch`](LevelError::Mismatch) if the transducers have different numbers of levels.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn append_over(
        &mut self,
        other: Self,
        epsilon: impl Into<Symbol>,
    ) -> Result<(), LevelError> {
        self.append_after(other, K::from(epsilon.into()))
    }

    /// Appends `other` after rounds that read `key` from every level.
    fn append_after(&mut self, other: Self, key: K) -> Result<(), LevelError> {
        self.check_num_levels(&other)?;
        self.append_levels(&other);

        let [entered, finals] = self.automaton.append_states(other.automaton);
        let entered = entered.to_sorted();
        let connected = mem::replace(&mut self.automaton.finals, finals);

        if entered.is_empty() {
            return Ok(());
        }

        let num_levels = self.levels.num_levels();
        let has_many_levels = LevelGroups::pay_for(&self.levels, 0);

        for &state in &connected {
            let is_jump = has_many_levels && self.levels.level(state) == Level::ZERO;
            let length = if is_jump { 1 } else { num_levels };
            self.insert_path(state, iter::repeat_n(key, length), &entered);
        }

        Ok(())
    }

    /// The transducer that accepts the tuples of words that consist of `exponent` tuples of this one, tape by tape.
    ///
    /// It has `exponent` copies of this transducer and one more state.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    #[must_use]
    pub fn power(self, exponent: u32) -> Transducer<K> {
        let states = self.automaton.states();
        let copies = (0..exponent).flat_map(|_| states.clone());

        // The state of the empty words comes first, and the copies of this transducer follow one after another.
        let levels = iter::once(Level::ZERO).chain(copies.map(|state| self.levels.level(state)));
        let levels = Levels::new(self.levels.num_levels(), levels);

        Transducer {
            automaton: self.automaton.power(exponent),
            levels,
        }
    }
}

// What the operations and the bindings use besides.
impl<K: Key> Transducer<K> {
    /// Does the same as [`new`](Transducer::new), but does not check that the transitions lead to states of the
    /// automaton.
    fn with_any_targets(
        automaton: Automaton<K>,
        levels: Levels,
    ) -> Result<Transducer<K>, LevelError> {
        if levels.num_levels() == 0 {
            return Err(LevelError::NoLevels);
        }

        if levels.len() != automaton.num_states() {
            return Err(LevelError::Count {
                num_entries: levels.len(),
                num_states: automaton.num_states(),
            });
        }

        let nft = Transducer { automaton, levels };
        nft.check_levels()?;

        Ok(nft)
    }

    /// The transducer with the levels of this one and another automaton with the same states.
    fn with_automaton<L: Key>(&self, automaton: Automaton<L>) -> Transducer<L> {
        Transducer {
            automaton,
            levels: self.levels.clone(),
        }
    }

    /// The transducer with the levels of this one and an automaton whose first states stand for those in `origins`. Its
    /// other states are on level 0.
    #[doc(hidden)]
    #[must_use]
    pub fn with_part(
        &self,
        part: Automaton<K>,
        origins: impl IntoIterator<Item = State>,
    ) -> Transducer<K> {
        let origins = origins.into_iter().map(|state| self.levels.level(state));
        let mut levels = Levels::new(self.levels.num_levels(), origins);
        levels.extend_to(part.num_states());

        Transducer {
            automaton: part,
            levels,
        }
    }

    /// The transducer for the words of this one with every symbol replaced by `key` on the tapes for which `is_kept` is
    /// false.
    ///
    /// [`EPSILON`](Symbol::EPSILON) stays.
    #[must_use]
    pub fn one_letter_transducer(
        &self,
        key: impl Into<K>,
        is_kept: impl Fn(Level) -> bool,
    ) -> Transducer<K> {
        let key = key.into();
        let mut delta = Delta::with_states(self.num_states());
        let mut union = StateUnion::new();

        for state in self.automaton.states() {
            let post = &self.automaton.delta[state];

            if is_kept(self.levels.level(state)) {
                delta.posts_mut()[state].clone_from(post);
                continue;
            }

            // No symbol is greater than the empty one.
            let (epsilon, letters) = match post.split_last() {
                Some((last, letters)) if last.key().is_epsilon() => (Some(last), letters),
                _ => (None, &**post),
            };

            let targets = union.unite(letters.iter().map(Entry::targets));
            let mut one_letter = Post::new();

            if !targets.is_empty() {
                one_letter.push(Entry::from_sorted(key, targets));
            }

            if let Some(epsilon) = epsilon {
                one_letter.merge(epsilon.clone());
            }

            delta.posts_mut()[state] = one_letter;
        }

        self.with_automaton(self.automaton.with_delta(delta))
    }

    /// Whether some run from level 0 back to level 0 may read only `epsilon`.
    ///
    /// It is not certain, as the run found can also start in a state that no run from an initial state enters.
    #[doc(hidden)]
    #[must_use]
    pub fn can_read_only(&self, epsilon: Symbol) -> bool {
        let delta = &self.automaton.delta;
        let mut is_entered = vec![false; self.num_states()];
        let mut stack = self.round_starts().collect::<Vec<_>>();

        while let Some(source) = stack.pop() {
            for &target in delta[source].targets(epsilon) {
                if self.levels.level(target) == Level::ZERO {
                    return true;
                }

                // The C++ API can add transitions to states without a post.
                if let Some(is_entered) = is_entered.get_mut(target.index())
                    && !mem::replace(is_entered, true)
                {
                    stack.push(target);
                }
            }
        }

        false
    }

    /// The states and the transitions for changes that keep the rules for the levels.
    #[doc(hidden)]
    pub fn automaton_mut(&mut self) -> &mut Automaton<K> {
        &mut self.automaton
    }

    /// Adds a state on a level that the transducer has.
    #[doc(hidden)]
    pub fn push_state(&mut self, level: Level) -> State {
        let state = self.automaton.add_state();
        self.levels.set(state, level);

        state
    }

    /// The states on level 0, where rounds through the tapes start.
    fn round_starts(&self) -> impl Iterator<Item = State> {
        self.automaton
            .states()
            .filter(|&state| self.levels.level(state) == Level::ZERO)
    }

    /// Checks the rules for the levels, which only a transducer from the C++ library can break.
    ///
    /// Levels for more states than there are do no harm here.
    ///
    /// # Errors
    ///
    /// A [`LevelError`] that describes the first broken rule.
    #[doc(hidden)]
    pub fn check_levels(&self) -> Result<(), LevelError> {
        if self.levels.len() < self.num_states() {
            return Err(LevelError::Count {
                num_entries: self.levels.len(),
                num_states: self.num_states(),
            });
        }

        self.levels.check_range()?;

        let off_zero = |states: &[State]| {
            states
                .iter()
                .map(|&state| (state, self.levels.level(state)))
                .find(|&(_, level)| level != Level::ZERO)
        };

        if let Some((state, level)) = off_zero(&self.automaton.initial) {
            return Err(LevelError::Initial { state, level });
        }

        if let Some((state, level)) = off_zero(&self.automaton.finals) {
            return Err(LevelError::Final { state, level });
        }

        for (index, post) in self.automaton.delta.posts().iter().enumerate() {
            let source = State::from_index(index);
            let source_level = self.levels.level(source);

            if source_level == Level::ZERO {
                continue;
            }

            for entry in post {
                for &target in entry.targets() {
                    let target_level = self.levels.level(target);

                    if !source_level.can_lead_to(target_level) {
                        return Err(LevelError::Transition {
                            source,
                            source_level,
                            target,
                            target_level,
                        });
                    }
                }
            }
        }

        Ok(())
    }

    /// Lists the levels of the states of `other` after those of this transducer.
    fn append_levels(&mut self, other: &Self) {
        let num_states = self.num_states();
        self.levels
            .append(num_states, &other.levels, other.num_states());
    }

    /// Checks that `other` has as many levels, and not too many.
    fn check_num_levels(&self, other: &Transducer<K>) -> Result<(), LevelError> {
        self.levels.check_limit()?;
        let [left, right] = [self, other].map(|transducer| transducer.levels.num_levels());

        if left == right {
            Ok(())
        } else {
            Err(LevelError::Mismatch { left, right })
        }
    }
}

/// A finite transducer over symbols, see [`Transducer`].
pub type Nft = Transducer<Symbol>;

/// A finite transducer over intervals of symbols, which stands for the one with a transition under every symbol of each
/// interval.
///
/// A jump reads the same symbol of its interval from every level.
///
/// Some methods are only there for an [`Nft`], such as determinization, complements and inclusion.
/// [`to_nft`](Transducer::to_nft) makes one.
pub type IntervalNft = Transducer<Interval>;

impl Nft {
    /// The transducer that relates every word over `symbols` to itself on `num_levels` tapes, without jumps.
    ///
    /// # Errors
    ///
    /// [`NoLevels`](LevelError::NoLevels) if `num_levels` is 0, [`TooMany`](LevelError::TooMany) if it is above
    /// [`MAX_LEVELS`](Level::MAX_LEVELS).
    ///
    /// ```
    /// use mata_core::{LevelError, Nft};
    ///
    /// let nft = Nft::identity(b"ab", 3)?;
    /// assert_eq!(nft.num_states(), 1 + 2 * 2);
    /// assert!(!nft.has_jumps());
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn identity(
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        num_levels: usize,
    ) -> Result<Nft, LevelError> {
        Nft::identity_over(&to_keys(symbols), num_levels)
    }

    fn identity_over(symbols: &[Symbol], num_levels: usize) -> Result<Nft, LevelError> {
        let mut nft = Nft::empty_word(num_levels)?;
        let state = State::from(0);

        for &symbol in symbols {
            nft.insert_path(state, iter::repeat_n(symbol, num_levels), &[state]);
        }

        Ok(nft)
    }

    /// Does the same as [`identity`](Nft::identity), but gives up if the result exceeds one of `limits`.
    ///
    /// A symbol that is among `symbols` twice counts twice.
    ///
    /// # Errors
    ///
    /// The errors of `identity`, and [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions
    /// than `limits` allow.
    pub fn identity_within(
        symbols: impl IntoIterator<Item: Into<Symbol>>,
        num_levels: usize,
        limits: &Limits,
    ) -> Result<Nft, LevelError> {
        let symbols = to_keys::<Symbol>(symbols);
        let num_inner = symbols.len().saturating_mul(num_levels.saturating_sub(1));
        limits.check_size(
            num_inner.saturating_add(1),
            symbols.len().saturating_mul(num_levels),
        )?;

        Nft::identity_over(&symbols, num_levels)
    }

    /// The transducer whose first tape reads the words of `nfa`.
    ///
    /// For each symbol, the other tapes read `next_symbol`, or the same symbol if it is `None`. The same symbol is read
    /// by one jump, and `next_symbol` needs new states on level 1. [`EPSILON`](Symbol::EPSILON) stays one transition if
    /// the other tapes would read nothing either.
    ///
    /// ```
    /// use mata_core::{LevelError, Nfa, Nft, Symbol};
    ///
    /// let [a, b] = b"ab".map(Symbol::from);
    /// let nfa = Nfa::from_word([a]);
    ///
    /// let nft = Nft::from_nfa(&nfa, 3, None)?;
    /// assert_eq!(nft.words().next(), Some(vec![a, a, a]));
    /// assert_eq!(nft.num_states(), 2);
    ///
    /// let nft = Nft::from_nfa(&nfa, 3, Some(b))?;
    /// assert_eq!(nft.words().next(), Some(vec![a, b, b]));
    /// assert_eq!(nft.num_states(), 3);
    /// # Ok::<(), LevelError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`NoLevels`](LevelError::NoLevels) if `num_levels` is 0, [`TooMany`](LevelError::TooMany) if it is above
    /// [`MAX_LEVELS`](Level::MAX_LEVELS).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn from_nfa(
        nfa: &Nfa,
        num_levels: usize,
        next_symbol: Option<Symbol>,
    ) -> Result<Nft, LevelError> {
        Nft::from_nfa_as(
            nfa,
            num_levels,
            next_symbol,
            JumpMode::default(),
            &Limits::NONE,
        )
    }

    /// Does the same as [`from_nfa`](Nft::from_nfa), but gives up if the result would exceed one of `limits`.
    ///
    /// Only in the mode [`RepeatSymbol`](JumpMode::RepeatSymbol), the result has jumps. Otherwise, there is a state on
    /// each level.
    ///
    /// # Errors
    ///
    /// The errors of `from_nfa`, and [`TooLarge`](LevelError::TooLarge) if there would be more states or transitions
    /// than `limits` allow.
    #[doc(hidden)]
    pub fn from_nfa_as(
        nfa: &Nfa,
        num_levels: usize,
        next_symbol: Option<Symbol>,
        mode: JumpMode,
        limits: &Limits,
    ) -> Result<Nft, LevelError> {
        let length = length_of_round(num_levels, next_symbol, mode);
        check_tapes(nfa, next_symbol, length, limits)?;
        let levels = Levels::all_zero(num_levels, nfa.num_states());

        if length <= 1 {
            return Nft::with_any_targets(nfa.clone(), levels);
        }

        let delta = Delta::with_states(nfa.num_states());
        let mut nft = Nft::with_any_targets(nfa.with_delta(delta), levels)?;

        for (source, post) in nfa.delta.posts().iter().enumerate() {
            let mut starts = Post::with_capacity(post.len());

            // The C++ API can leave entries without targets.
            for entry in post.iter().filter(|entry| !entry.targets().is_empty()) {
                let symbol = entry.key();
                let next_symbol = next_symbol.unwrap_or(symbol);

                let num_next = if reads_nothing(symbol, next_symbol) {
                    0
                } else {
                    length - 1
                };

                // The path to all targets is the same up to its last transitions.
                let next_symbols = iter::repeat_n(next_symbol, num_next);
                starts.push(nft.start_path(Level::ZERO, symbol, next_symbols, entry.targets()));
            }

            nft.automaton.delta.posts_mut()[source] = starts;
        }

        Ok(nft)
    }
}

/// Checks that every transition from one of `sources` leads to a state of the automaton.
fn check_targets<K: Key>(
    automaton: &Automaton<K>,
    sources: impl Iterator<Item = State>,
) -> Result<(), LevelError> {
    let num_states = automaton.num_states();

    for source in sources {
        // The targets are sorted.
        let post = &automaton.delta[source];
        let mut last_targets = post.iter().filter_map(|entry| entry.targets().last());

        if let Some(&target) = last_targets.find(|target| target.index() >= num_states) {
            return Err(LevelError::UnknownTarget { source, target });
        }
    }

    Ok(())
}

/// The number of transitions that read from all levels in a row in place of one of an automaton.
fn length_of_round(num_levels: usize, next_symbol: Option<Symbol>, mode: JumpMode) -> usize {
    match (mode, next_symbol) {
        (JumpMode::RepeatSymbol, None) => 1,
        (JumpMode::RepeatSymbol, Some(_)) => num_levels.min(2),
        _ => num_levels,
    }
}

/// Whether a transition under `symbol` stays one if the other tapes read `next_symbol`.
fn reads_nothing(symbol: Symbol, next_symbol: Symbol) -> bool {
    symbol.is_epsilon() && next_symbol.is_epsilon()
}

/// Checks the size of a transducer that reads each transition of `nfa` on a path of `length` transitions. Those under
/// one symbol from one state share all but the last one.
fn check_tapes(
    nfa: &Nfa,
    next_symbol: Option<Symbol>,
    length: usize,
    limits: &Limits,
) -> Result<(), LimitExceeded> {
    if *limits == Limits::NONE {
        return Ok(());
    }

    let num_paths = nfa
        .delta
        .posts()
        .iter()
        .flatten()
        .map(Entry::key)
        .filter(|&symbol| !reads_nothing(symbol, next_symbol.unwrap_or(symbol)))
        .count();

    let num_new = num_paths.saturating_mul(length.saturating_sub(1));

    nfa.check_growth(limits, num_new, num_new)
}

#[cfg(test)]
mod tests {
    use std::mem::offset_of;

    use super::*;

    fn has_known_layout<K: Key>() -> bool {
        const WORD: usize = size_of::<usize>();

        offset_of!(Transducer<K>, automaton) == 0
            && offset_of!(Transducer<K>, levels) == 21 * WORD
            && size_of::<Transducer<K>>() == 25 * WORD
    }

    #[test]
    fn layout() {
        assert!(has_known_layout::<Symbol>());
        assert!(has_known_layout::<Interval>());
    }
}
