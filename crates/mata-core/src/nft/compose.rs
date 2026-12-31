//! Composition of two transducers.
//!
//! The modules are the ways to do it, and the functions here take the first one that relates the words they promise:
//!
//! - `fast` for one common level,
//! - `identities` for transducers that copy the symbols of large intervals from one tape to the other,
//! - `general` for any number of common levels.
//!
//! If there are many more levels than states, `fast` and `general` get transducers with one level for each group of
//! levels.

mod draft;
mod fast;
mod general;
mod identities;
mod operand;
mod schedule;

use std::fmt::{self, Debug};
use std::slice;

use thiserror::Error;

use self::fast::{FastComposer, compose_in_turns};
use self::operand::Operand;
use self::schedule::Schedule;
pub use self::schedule::{AlignedLevel, Operands, aligned_levels};
use super::levels::{LevelGroups, check_limit, sum_of_levels};
use super::{
    EpsilonPairing, IntervalNft, JumpMode, LevelError, Nft, ProductOptions, ReadAs, Transducer,
};
use crate::delta::{Entry, IntervalPostBuilder, Post};
use crate::{Interval, Key, KeyGroups, Level, LimitExceeded, Limits, State, Symbol};

/// What a composition does with its result after the construction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompositionNormalization {
    /// Nothing, except that states on no accepting run are removed if the result does not have the common levels. This
    /// is the default.
    #[default]
    None,
    /// The same, and the states that stand for no pair of states are merged or removed where this is easy.
    ///
    /// The composition adds such states for the levels that one transducer has to read under
    /// [`EPSILON`](Symbol::EPSILON) while the other one waits.
    Generated,
    /// The states that are on no accepting run are removed.
    ///
    /// Without jumps, the composition also tries to start from the final states, as this can build far fewer states.
    Trim,
}

/// How two transducers are composed.
///
/// ```
/// use mata_core::Level;
/// use mata_core::nft::Composition;
///
/// // By default, the right transducer reads what the left one writes, and the result does not have this level.
/// let composition = Composition::default();
/// assert_eq!(composition.left_levels, [Level::new(1)]);
/// assert_eq!(composition.right_levels, [Level::ZERO]);
/// assert!(!composition.keeps_levels);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Composition<'a> {
    /// The levels of the left transducer that both read together, in increasing order.
    pub left_levels: &'a [Level],
    /// The level of the right transducer for each of them, in increasing order too.
    pub right_levels: &'a [Level],
    /// Whether the result reads these common levels too. Off by default.
    pub keeps_levels: bool,
    /// What happens to the result after its construction.
    pub normalization: CompositionNormalization,
}

impl<'a> Composition<'a> {
    /// The composition on the given common levels, as many of the left transducer as of the right one. The result does
    /// not have them.
    #[must_use]
    pub fn new(left_levels: &'a [Level], right_levels: &'a [Level]) -> Composition<'a> {
        Composition {
            left_levels,
            right_levels,
            keeps_levels: false,
            normalization: CompositionNormalization::default(),
        }
    }

    /// The common level of the left transducer and the one of the right transducer, if there is only one.
    fn only_levels(self) -> Option<[Level; 2]> {
        match (self.left_levels, self.right_levels) {
            (&[left], &[right]) => Some([left, right]),
            _ => None,
        }
    }

    /// Whether the result only has states on accepting runs.
    fn trims(self) -> bool {
        !self.keeps_levels || self.normalization == CompositionNormalization::Trim
    }
}

/// The right transducer reads on level 0 what the left one writes on level 1.
impl Default for Composition<'_> {
    fn default() -> Self {
        Composition::new(const { &[Level::new(1)] }, &[Level::ZERO])
    }
}

/// One of two composed transducers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The first one, called lhs in messages.
    Left,
    /// The second one, called rhs in messages.
    Right,
}

impl fmt::Display for Side {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Side::Left => "lhs",
            Side::Right => "rhs",
        })
    }
}

impl Side {
    fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    /// Puts what belongs to this side and what belongs to the other one into the order left and right, or back.
    #[inline]
    fn order<T>(self, first: T, second: T) -> (T, T) {
        match self {
            Side::Left => (first, second),
            Side::Right => (second, first),
        }
    }
}

/// The label of a transition in a message.
//
// The C++ API passes the messages on, which print intervals with a comma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransitionLabel {
    /// The label of a transition over symbols.
    Symbol(Symbol),
    /// The label of a transition over intervals.
    Interval(Interval),
}

impl From<Symbol> for TransitionLabel {
    fn from(symbol: Symbol) -> TransitionLabel {
        TransitionLabel::Symbol(symbol)
    }
}

impl From<Interval> for TransitionLabel {
    fn from(interval: Interval) -> TransitionLabel {
        TransitionLabel::Interval(interval)
    }
}

/// Prints `97` or `[97,122]`.
impl fmt::Display for TransitionLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransitionLabel::Symbol(symbol) => write!(f, "{}", symbol.value()),
            TransitionLabel::Interval(interval) => write!(
                f,
                "[{},{}]",
                interval.start().value(),
                interval.end().value()
            ),
        }
    }
}

/// Why two transducers cannot be composed.
//
// The C++ API passes the messages on, where the transducers are called lhs and rhs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum CompositionError {
    /// There are no common levels, or not equally many for the two transducers.
    #[error(
        "requires a non-empty pair of synchronization level vectors of the same size: got sizes {left} and {right}."
    )]
    NumSynchronized {
        /// The number of common levels given for the left transducer.
        left: usize,
        /// The number of common levels given for the right transducer.
        right: usize,
    },
    /// The common levels of a transducer are not in increasing order.
    #[error("the {side} synchronization levels must be strictly increasing.")]
    Order {
        /// The transducer.
        side: Side,
    },
    /// A transducer does not have a common level.
    #[error(
        "synchronization level {level} is out of range for the {side} NFT with {num_levels} levels."
    )]
    OutOfRange {
        /// The transducer.
        side: Side,
        /// The common level.
        level: Level,
        /// The number of its levels.
        num_levels: usize,
    },
    /// The result would have no levels.
    #[error(
        "composing {left} and {right} levels on {num_synchronized} synchronization level(s){} leaves no levels.",
        if *.keeps_levels { "" } else { " projected out" }
    )]
    NoLevels {
        /// The number of levels of the left transducer.
        left: usize,
        /// The number of levels of the right transducer.
        right: usize,
        /// The number of common levels.
        num_synchronized: usize,
        /// Whether the result has the common levels.
        keeps_levels: bool,
    },
    /// A transducer has a jump where the composition reads none, as for the noodles of a transducer over symbols
    /// in the crate `mata-strings`.
    #[error(
        "the {side} transition {} -{label}-> {} from level {source_level} to level {target_level} is a jump, which \
         this composition does not read: a transition goes to the next level, or is an EPSILON transition from level 0 \
         to level 0.",
        .source.index(),
        .target.index()
    )]
    Jump {
        /// The transducer.
        side: Side,
        /// The state that the transition leaves.
        // A raw name, as `thiserror` takes a field `source` for the cause of the error.
        r#source: State,
        /// The level of that state.
        source_level: Level,
        /// The label.
        label: TransitionLabel,
        /// The state that the transition enters.
        target: State,
        /// The level of that state.
        target_level: Level,
    },
    /// A transition leads to a level that is neither higher nor 0.
    #[error(
        "the transition {} -{}-> {} goes from level {source_level} back to level {target_level}.",
        .source.index(),
        .symbol.value(),
        .target.index()
    )]
    Backwards {
        /// The state that the transition leaves.
        r#source: State,
        /// The level of that state.
        source_level: Level,
        /// The first symbol of the label.
        symbol: Symbol,
        /// The state that the transition enters.
        target: State,
        /// The level of that state.
        target_level: Level,
    },
    /// The composition would exceed one of the [`Limits`], which only an operation that takes them finds.
    #[error(transparent)]
    TooLarge(#[from] LimitExceeded),
    /// The levels of a transducer break a rule.
    #[error(transparent)]
    Level(#[from] LevelError),
}

impl<K: Key> Transducer<K> {
    /// Fails unless the two transducers can be composed on these levels.
    ///
    /// # Errors
    ///
    /// A [`CompositionError`] if there are no levels or not equally many for both transducers, if they are not in
    /// increasing order, if a transducer does not have one of them, or if the result would have no levels or more than
    /// [`MAX_LEVELS`](Level::MAX_LEVELS).
    #[doc(hidden)]
    pub fn check_composition(
        &self,
        other: &Transducer<K>,
        composition: Composition<'_>,
    ) -> Result<(), CompositionError> {
        check_levels(
            [self, other].map(|nft| nft.levels.num_levels()),
            composition,
        )
    }
}

impl Nft {
    /// The transducer that relates what this one reads with what `other` writes for the same word between them.
    ///
    /// The word is on level 1 of this transducer and on level 0 of `other`. This is
    /// [`compose_with`](Nft::compose_with) for the default [`Composition`].
    ///
    /// ```
    /// use mata_core::Nft;
    /// use mata_core::nft::InsertError;
    ///
    /// // Relates the words over the first symbol to the words over the second one of the same length.
    /// let replace = |symbols: &[u8; 2]| {
    ///     let mut nft = Nft::empty_word(2)?;
    ///     nft.insert_transition(0, symbols, 0)?;
    ///
    ///     Ok::<Nft, InsertError>(nft)
    /// };
    ///
    /// let composed = replace(b"ab")?.compose(&replace(b"bc")?)?;
    /// assert!(composed.is_equivalent_to(&replace(b"ac")?)?);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`compose_with`](Nft::compose_with).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose(&self, other: &Nft) -> Result<Nft, CompositionError> {
        self.compose_with(other, Composition::default())
    }

    /// The transducer that relates the words of this one, the left one, with those of `other`, the right one, that
    /// agree on the common levels.
    ///
    /// Before each pair of common levels, the result has the levels of the left transducer up to there and then those
    /// of the right one, and after the last pair the rest in the same order. It has the common levels too if
    /// [`keeps_levels`](Composition::keeps_levels).
    ///
    /// On a common level, [`DONT_CARE`](Symbol::DONT_CARE) matches every symbol of the other transducer and also
    /// [`EPSILON`](Symbol::EPSILON). A transducer can wait for a round through the levels of the other one if this one
    /// reads `EPSILON` or `DONT_CARE` from all common levels. The result has `EPSILON` on the levels of the one that
    /// waits.
    ///
    /// The result has a jump only if one of the transducers has one. If it does not have the common levels, all its
    /// states are on accepting runs.
    ///
    /// ```
    /// use mata_core::nft::{Composition, InsertError};
    /// use mata_core::{Level, Nft};
    ///
    /// // Reads the symbols on its tapes together, any number of times.
    /// let repeat = |symbols: &[u8]| {
    ///     let mut nft = Nft::empty_word(symbols.len())?;
    ///     nft.insert_transition(0, symbols, 0)?;
    ///
    ///     Ok::<Nft, InsertError>(nft)
    /// };
    ///
    /// // The first and the last tape of the left transducer have the same words as the two of the right one.
    /// let left_levels = [0, 2].map(Level::new);
    /// let right_levels = [0, 1].map(Level::new);
    /// let mut composition = Composition::new(&left_levels, &right_levels);
    /// let composed = repeat(b"abc")?.compose_with(&repeat(b"ac")?, composition)?;
    /// assert!(composed.is_equivalent_to(&repeat(b"b")?)?);
    ///
    /// composition.keeps_levels = true;
    /// let composed = repeat(b"abc")?.compose_with(&repeat(b"ac")?, composition)?;
    /// assert!(composed.is_equivalent_to(&repeat(b"abc")?)?);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CompositionError`] if there are no common levels or not equally many for both transducers, if they are not
    /// in increasing order, if a transducer does not have one of them, or if the result would have no levels or more
    /// than [`MAX_LEVELS`](Level::MAX_LEVELS).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_with(
        &self,
        other: &Nft,
        composition: Composition<'_>,
    ) -> Result<Nft, CompositionError> {
        self.read_as(JumpMode::default())
            .compose_in_any_way(other, composition, &Limits::NONE)
    }

    /// Does the same as [`compose`](Nft::compose), but gives up if the result exceeds one of `limits`.
    ///
    /// The limits also hold for what the composition builds on the way, even for states that are on no accepting run.
    ///
    /// # Errors
    ///
    /// The errors of [`compose_with`](Nft::compose_with), and [`TooLarge`](CompositionError::TooLarge) if there would
    /// be more states or transitions than `limits` allow.
    pub fn compose_within(&self, other: &Nft, limits: &Limits) -> Result<Nft, CompositionError> {
        let nft = self.read_as(JumpMode::default());
        let composed = nft.compose_in_any_way(other, Composition::default(), limits)?;
        composed.automaton.check_limits(limits)?;

        Ok(composed)
    }
}

impl IntervalNft {
    /// The transducer that relates what this one reads with what `other` writes for the same word between them.
    ///
    /// The word is on level 1 of this transducer and on level 0 of `other`. This is
    /// [`compose_with`](IntervalNft::compose_with) for the default [`Composition`].
    ///
    /// ```
    /// use mata_core::{Interval, IntervalNft};
    ///
    /// // Relates the words over `input` to the words over `output` of the same length.
    /// let replace = |input: [u32; 2], output: [u32; 2]| {
    ///     let [input, output] = [input, output].map(|[start, end]| Interval::new(start, end));
    ///     let mut nft = IntervalNft::empty_word(2)?;
    ///     nft.insert_transition(0, [input?, output?], 0)?;
    ///
    ///     Ok::<IntervalNft, Box<dyn std::error::Error>>(nft)
    /// };
    ///
    /// let composed = replace([10, 19], [20, 29])?.compose(&replace([25, 99], [0, 9])?)?;
    /// assert!(composed.is_identical(&replace([10, 19], [0, 9])?));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`compose_with`](IntervalNft::compose_with).
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose(&self, other: &IntervalNft) -> Result<IntervalNft, CompositionError> {
        self.compose_with(other, Composition::default())
    }

    /// The transducer that relates the words of this one with those of `other` that agree on the common levels.
    ///
    /// It relates the same words as [`compose_with`](Nft::compose_with) of transducers over symbols, but can have other
    /// states.
    ///
    /// Transducers with jumps or with [`DONT_CARE`](Symbol::DONT_CARE) are composed symbol by symbol, and so are all on
    /// several common levels. This takes long if their intervals are large. Jumps that copy symbols from one tape to
    /// the other are an exception and often need no such step.
    ///
    /// # Errors
    ///
    /// The errors of [`compose_with`](Nft::compose_with) of transducers over symbols.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_with(
        &self,
        other: &IntervalNft,
        composition: Composition<'_>,
    ) -> Result<IntervalNft, CompositionError> {
        self.read_as(JumpMode::default())
            .compose_in_any_way(other, composition, &Limits::NONE)
    }

    /// Does the same as [`compose`](IntervalNft::compose), but gives up if the result exceeds one of `limits`.
    ///
    /// The limits also hold for what the composition builds on the way, even for states that are on no accepting run
    /// and for the transitions of transducers that are composed symbol by symbol.
    ///
    /// # Errors
    ///
    /// The errors of [`compose_with`](IntervalNft::compose_with), and [`TooLarge`](CompositionError::TooLarge) if there
    /// would be more states or transitions than `limits` allow.
    pub fn compose_within(
        &self,
        other: &IntervalNft,
        limits: &Limits,
    ) -> Result<IntervalNft, CompositionError> {
        let nft = self.read_as(JumpMode::default());
        let composed = nft.compose_in_any_way(other, Composition::default(), limits)?;
        composed.automaton.check_limits(limits)?;

        Ok(composed)
    }
}

impl ReadAs<'_> {
    /// The composition of [`compose_with`](Nft::compose_with), which gives up at one of `limits`.
    fn compose_in_any_way(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, CompositionError> {
        match self.compose_alike(other, composition, limits)? {
            Some(composed) => Ok(composed),
            None => self.compose_general(other, composition, limits),
        }
    }

    /// The composition where [`DONT_CARE`](Symbol::DONT_CARE) on the common level does not match
    /// [`EPSILON`](Symbol::EPSILON).
    ///
    /// If there are several common levels, this is [`compose_with`](Nft::compose_with).
    ///
    /// # Errors
    ///
    /// The errors of `compose_with`. With one common level and [`NoJump`](JumpMode::NoJump), a jump is an error too,
    /// unless it is under `EPSILON` from level 0 to level 0.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_on_level(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, CompositionError> {
        self.nft.check_composition(other, composition)?;

        if composition.only_levels().is_none() {
            return self.compose_general(other, composition, limits);
        }

        let left_has_jumps = check_transitions(self.nft, Side::Left, self.mode)?;
        let right_has_jumps = check_transitions(other, Side::Right, self.mode)?;

        let compose = |left: ReadAs<'_>, right: &Nft, composition: Composition<'_>| {
            if left_has_jumps || right_has_jumps {
                left.compose_with_jumps(right, composition, limits)
            } else {
                compose_without_jumps(left.nft, right, composition, limits)
            }
        };

        Ok(compose_in_groups(
            self,
            other,
            composition,
            limits,
            compose,
        )?)
    }

    /// The composition by [`compose_on_level`](ReadAs::compose_on_level), or `None` if
    /// [`compose_general`](ReadAs::compose_general) can relate other words or if there are several common levels.
    ///
    /// The two agree on transducers without jumps and without `DONT_CARE`. The one here is faster. In the mode
    /// [`NoJump`](JumpMode::NoJump), there always is a result for one common level, and `DONT_CARE` does not match
    /// `EPSILON` in it.
    ///
    /// # Errors
    ///
    /// The errors of `compose_on_level`.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_alike(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Option<Nft>, CompositionError> {
        self.nft.check_composition(other, composition)?;

        if composition.only_levels().is_none() {
            return Ok(None);
        }

        if self.mode == JumpMode::NoJump {
            return self.compose_on_level(other, composition, limits).map(Some);
        }

        let are_read_alike = is_read_alike(self.nft, Side::Left, self.mode)
            && is_read_alike(other, Side::Right, self.mode);

        if !are_read_alike {
            return Ok(None);
        }

        let composed = compose_in_groups(
            self,
            other,
            composition,
            limits,
            |left, right, composition| compose_without_jumps(left.nft, right, composition, limits),
        )?;

        Ok(Some(composed))
    }

    /// The composition on one level of each transducer, which can have jumps in this mode.
    fn compose_with_jumps(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, LimitExceeded> {
        let most_states = limits.most_states(self.nft.check_initial_pairs(other, limits)?);

        let operands = [
            self.with_cuts(composition.left_levels[0]),
            other
                .read_as(self.mode)
                .with_cuts(composition.right_levels[0]),
        ];

        FastComposer::new(
            operands.each_ref().map(Operand::from),
            composition,
            self.mode,
            most_states,
        )
        .compose(limits)
    }

    /// The composition as a product of copies of the two transducers that have all levels of both.
    ///
    /// It is slower and larger than [`compose_general`](ReadAs::compose_general). Both relate the same words.
    ///
    /// A transducer reads `DONT_CARE` from the levels that only the other one has. For the rounds in which it waits,
    /// every state on level 0 gets a loop that reads `EPSILON` from its own levels.
    ///
    /// # Errors
    ///
    /// The errors of [`compose_general`](ReadAs::compose_general).
    ///
    /// # Panics
    ///
    /// If the result or one of the copies has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_padded(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, CompositionError> {
        self.nft.check_composition(other, composition)?;

        let compose = |left: ReadAs<'_>, right: &Nft, composition: Composition<'_>| {
            left.compose_as_product(right, composition, limits)
        };

        Ok(compose_in_groups(
            self,
            other,
            composition,
            limits,
            compose,
        )?)
    }

    fn compose_as_product(
        self,
        other: &Nft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Nft, LimitExceeded> {
        let num_levels = [self.nft, other].map(|nft| nft.levels.num_levels());
        let schedule = Schedule::new(num_levels, composition);

        let read_by = |readers: Operands| {
            let levels = (0..).map(Level::new).zip(&schedule.positions);

            levels
                .filter(|(_, position)| position.readers == readers)
                .map(|(level, _)| level)
                .collect::<Vec<_>>()
        };

        let (left, first_left_loop) = self.nft.padded(&read_by(Operands::Right), self.mode);
        let (right, first_right_loop) = other.padded(&read_by(Operands::Left), self.mode);

        let options = ProductOptions {
            epsilon: EpsilonPairing::OwnOrDontCare,
            first_auxiliary: Some([first_left_loop, first_right_loop]),
        };

        let mut composed = left
            .pair_final_states(&right, self.mode, options, limits)?
            .automaton;

        if composition.trims() {
            composed.trim();
        }

        if !composition.keeps_levels {
            composed = composed
                .read_as(self.mode)
                .project_out(&read_by(Operands::Both))
                .expect("the result has other levels than the common ones");
        }

        Ok(composed)
    }
}

impl ReadAs<'_, Interval> {
    /// The composition of [`compose_with`](IntervalNft::compose_with), which gives up at one of `limits`.
    #[doc(hidden)]
    pub fn compose_in_any_way(
        self,
        other: &IntervalNft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<IntervalNft, CompositionError> {
        if let Some(composed) = self.compose_alike(other, composition, limits)? {
            return Ok(composed);
        }

        if self.mode == JumpMode::RepeatSymbol
            && let Some(composed) = self.nft.compose_identities(other, composition, limits)?
        {
            return Ok(composed);
        }

        let composed = self
            .nft
            .to_nft_within(limits)?
            .read_as(self.mode)
            .compose_general(&other.to_nft_within(limits)?, composition, limits)?;

        Ok((&composed).into())
    }

    /// It relates the same words as [`compose_on_level`](ReadAs::compose_on_level) of transducers over symbols, but can
    /// have other states.
    ///
    /// Transducers with jumps are composed symbol by symbol. `DONT_CARE` stands for any symbol only if an interval
    /// starts with it.
    ///
    /// # Errors
    ///
    /// The errors of [`compose_on_level`](ReadAs::compose_on_level) of transducers over symbols.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_on_level(
        self,
        other: &IntervalNft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<IntervalNft, CompositionError> {
        self.nft.check_composition(other, composition)?;

        let has_jumps =
            self.mode != JumpMode::NoJump && (self.nft.has_jumps() || other.has_jumps());

        if has_jumps || composition.only_levels().is_none() {
            let composed = self
                .nft
                .to_nft_within(limits)?
                .read_as(self.mode)
                .compose_on_level(&other.to_nft_within(limits)?, composition, limits)?;

            return Ok((&composed).into());
        }

        check_transitions(self.nft, Side::Left, JumpMode::NoJump)?;
        check_transitions(other, Side::Right, JumpMode::NoJump)?;

        let composed = compose_in_groups(
            self,
            other,
            composition,
            limits,
            |left, right, composition| compose_from_start(left.nft, right, composition, limits),
        )?;

        Ok(composed)
    }

    /// Whether to compose on one level of each transducer. The result relates the same words as the general
    /// composition, except in the mode `NoJump`, where `DONT_CARE` does not match `EPSILON`.
    ///
    /// In the other modes, this needs transducers without jumps and without `DONT_CARE`, which can end an interval only
    /// if the composition does not go symbol by symbol.
    fn is_composed_alike(self, other: &IntervalNft) -> bool {
        if self.mode == JumpMode::NoJump {
            return true;
        }

        let nfts = [self.nft, other];
        let has_dont_care = |nft: &&IntervalNft| {
            let mut posts = nft.automaton.delta.posts().iter();
            posts.any(|post| post.entry(Symbol::DONT_CARE).is_some())
        };

        is_read_alike(self.nft, Side::Left, self.mode)
            && is_read_alike(other, Side::Right, self.mode)
            && (!nfts.iter().any(has_dont_care) || have_wide_intervals(nfts))
    }

    /// The composition by [`compose_on_level`](ReadAs::compose_on_level), or `None` if the general one can relate
    /// other words or if there are several common levels.
    ///
    /// In the mode [`NoJump`](JumpMode::NoJump), there always is a result for one common level, and `DONT_CARE` does
    /// not match `EPSILON` in it. The composition goes symbol by symbol if most intervals have a single one, as this is
    /// faster.
    ///
    /// # Errors
    ///
    /// The errors of `compose_on_level`.
    ///
    /// # Panics
    ///
    /// If the result has more than [`MAX_STATES`](State::MAX_STATES) states.
    pub fn compose_alike(
        self,
        other: &IntervalNft,
        composition: Composition<'_>,
        limits: &Limits,
    ) -> Result<Option<IntervalNft>, CompositionError> {
        self.nft.check_composition(other, composition)?;

        if composition.only_levels().is_none() || !self.is_composed_alike(other) {
            return Ok(None);
        }

        if !have_wide_intervals([self.nft, other]) {
            let composed = self
                .nft
                .to_nft_within(limits)?
                .read_as(self.mode)
                .compose_alike(&other.to_nft_within(limits)?, composition, limits)?;

            return Ok(composed.map(|composed| (&composed).into()));
        }

        let without_jumps = self.nft.read_as(JumpMode::NoJump);

        without_jumps
            .compose_on_level(other, composition, limits)
            .map(Some)
    }
}

/// Transitions of one state that come one after the other.
trait Moves<K: Key>: Default + Debug {
    fn insert(&mut self, key: K, target: State);

    fn insert_entry(&mut self, entry: Entry<K>);

    /// Moves all transitions to `post`.
    fn move_to(&mut self, post: &mut Post<K>);
}

/// What the transitions of composed transducers are labelled with.
trait CompositionKey: Key + Into<TransitionLabel> {
    /// The transitions of the state that is expanded.
    type Moves: Moves<Self>;

    /// The memory of `for_each_group`.
    type Groups<'a>: Default + Debug;

    /// The entries of `post` whose keys have a symbol in common with this one.
    fn overlapping(self, post: &Post<Self>) -> &[Entry<Self>];

    /// Calls `visit` with all entries of `posts` in the order in which they are collected fastest. If it gets several
    /// at once, they have the given key.
    fn for_each_group<'a>(
        groups: &mut Self::Groups<'a>,
        posts: impl Iterator<Item = &'a Post<Self>>,
        visit: impl FnMut(Self, &[&'a Entry<Self>]),
    );
}

/// The composition of two transducers without jumps on one level of each.
fn compose_without_jumps(
    left: &Nft,
    right: &Nft,
    composition: Composition<'_>,
    limits: &Limits,
) -> Result<Nft, LimitExceeded> {
    if composition.normalization == CompositionNormalization::Trim {
        compose_in_turns(left, right, composition, limits)
    } else {
        compose_from_start(left, right, composition, limits)
    }
}

/// The same, which starts from the initial states.
fn compose_from_start<K: CompositionKey>(
    left: &Transducer<K>,
    right: &Transducer<K>,
    composition: Composition<'_>,
    limits: &Limits,
) -> Result<Transducer<K>, LimitExceeded> {
    let most_states = limits.most_states(left.check_initial_pairs(right, limits)?);

    FastComposer::new(
        [left, right].map(Operand::from),
        composition,
        JumpMode::NoJump,
        most_states,
    )
    .compose(limits)
}

/// The composition that `compose` builds, for transducers and levels that have been checked.
///
/// If one of the transducers has so many levels that a step for each of them would cost much, `compose` gets
/// transducers with one level for each group of levels, where each common level is a group of its own. Then the levels
/// of its result are split again. Without jumps, each of them gets a state, unless the composition would exceed one of
/// `limits`.
#[inline]
fn compose_in_groups<K: Key>(
    left: ReadAs<'_, K>,
    right: &Transducer<K>,
    composition: Composition<'_>,
    limits: &Limits,
    compose: impl FnOnce(
        ReadAs<'_, K>,
        &Transducer<K>,
        Composition<'_>,
    ) -> Result<Transducer<K>, LimitExceeded>,
) -> Result<Transducer<K>, LimitExceeded> {
    let num_common = composition.left_levels.len();

    let pay = [left.nft, right]
        .iter()
        .any(|nft| LevelGroups::pay_for(&nft.levels, num_common));

    if !pay {
        return compose(left, right, composition);
    }

    let left_groups = LevelGroups::new(&left.nft.levels, composition.left_levels);
    let right_groups = LevelGroups::new(&right.levels, composition.right_levels);

    let merged = Composition {
        left_levels: &left_groups.groups(composition.left_levels),
        right_levels: &right_groups.groups(composition.right_levels),
        ..composition
    };

    let merged_left = left_groups.merge_levels(left.nft);
    let merged_right = right_groups.merge_levels(right);
    let composed = compose(merged_left.read_as(left.mode), &merged_right, merged)?;

    let num_groups = [&left_groups, &right_groups].map(|groups| groups.starts().len());
    let mut starts = Vec::new();
    let mut num_levels = 0;

    for position in Schedule::new(num_groups, merged).positions {
        if position.result.is_some() {
            starts.push(Level::from_index(num_levels));

            num_levels += match position.readers {
                Operands::Both => 1,
                Operands::Left => group_len(&left_groups, left.nft, position.left),
                Operands::Right => group_len(&right_groups, right, position.right),
            };
        }
    }

    let mut composed = composed.with_new_levels(num_levels, &starts);

    if left.mode == JumpMode::NoJump {
        composed.unwind_within(JumpMode::RepeatSymbol, limits)?;
    }

    Ok(composed)
}

/// The number of levels of the transducer in `group`.
fn group_len<K: Key>(groups: &LevelGroups, nft: &Transducer<K>, group: Level) -> usize {
    let starts = &groups.starts()[group.index()..];
    let end = starts
        .get(1)
        .map_or(nft.levels.num_levels(), |level| level.index());

    end - starts[0].index()
}

impl Nft {
    /// The transducer with new levels and loops for the rounds in which it waits, and the first state inside of a loop.
    fn padded(&self, new_levels: &[Level], mode: JumpMode) -> (Nft, State) {
        let insert_levels = |nft: &Nft| {
            nft.read_as(mode)
                .with_inserted_levels(new_levels)
                .expect("the new levels are below the number of all levels")
        };

        let mut padded = if mode == JumpMode::AppendDontCares {
            // The copy gets a state on every old level, also inside of jumps.
            insert_levels(&self.read_as(mode).unwound())
        } else {
            insert_levels(self)
        };

        let mut waiting = vec![Symbol::EPSILON; padded.levels.num_levels()];

        for level in new_levels {
            waiting[level.index()] = Symbol::DONT_CARE;
        }

        let first_inner = State::from_index(padded.num_states());

        for state in padded.round_starts().collect::<Vec<_>>() {
            padded
                .insert_word(state, &waiting, state)
                .expect("a round leads from level 0 to level 0");
        }

        (padded, first_inner)
    }
}

/// Checks everything but the states and transitions of a composition of transducers with these numbers of levels.
fn check_levels(
    [num_left, num_right]: [usize; 2],
    composition: Composition<'_>,
) -> Result<(), CompositionError> {
    let num_common = composition.left_levels.len();

    if num_common == 0 || num_common != composition.right_levels.len() {
        return Err(CompositionError::NumSynchronized {
            left: num_common,
            right: composition.right_levels.len(),
        });
    }

    for (side, num_levels, levels) in [
        (Side::Left, num_left, composition.left_levels),
        (Side::Right, num_right, composition.right_levels),
    ] {
        if !levels.is_sorted_by(|a, b| a < b) {
            return Err(CompositionError::Order { side });
        }

        if let Some(&level) = levels.last()
            && level.index() >= num_levels
        {
            return Err(CompositionError::OutOfRange {
                side,
                level,
                num_levels,
            });
        }
    }

    check_limit(num_left)?;
    check_limit(num_right)?;

    // If the common levels stay, the left transducer has them.
    let left_kept = if composition.keeps_levels {
        num_left
    } else {
        num_left - num_common
    };

    if sum_of_levels(left_kept, num_right - num_common)? == 0 {
        return Err(CompositionError::NoLevels {
            left: num_left,
            right: num_right,
            num_synchronized: num_common,
            keeps_levels: composition.keeps_levels,
        });
    }

    Ok(())
}

/// Checks the levels of the initial states and those that the transitions connect, and returns whether there are jumps
/// other than those under `EPSILON` from level 0 to level 0. In the mode without jumps, these are an error.
fn check_transitions<K: CompositionKey>(
    nft: &Transducer<K>,
    side: Side,
    mode: JumpMode,
) -> Result<bool, CompositionError> {
    for &state in &nft.automaton.initial {
        let level = nft.levels.level(state);

        if level != Level::ZERO {
            return Err(LevelError::Initial { state, level }.into());
        }
    }

    let mut has_jumps = false;

    for (index, post) in nft.automaton.delta.posts().iter().enumerate() {
        has_jumps |= check_post(nft, side, index, post, mode)?;
    }

    Ok(has_jumps)
}

/// The same for the transitions of the state with the number `index`.
#[inline]
fn check_post<K: CompositionKey>(
    nft: &Transducer<K>,
    side: Side,
    index: usize,
    post: &Post<K>,
    mode: JumpMode,
) -> Result<bool, CompositionError> {
    if post.is_empty() {
        return Ok(false);
    }

    let source = State::from_index(index);
    let source_level = nft.levels.level(source);
    nft.levels.check(source, source_level)?;
    let next_level = source_level.after(1, nft.levels.num_levels());
    let mut has_jumps = false;

    for entry in post {
        let symbol = entry.key().first_symbol();
        let may_skip_round = symbol == Symbol::EPSILON && source_level == Level::ZERO;

        for &target in entry.targets() {
            let target_level = nft.levels.level(target);

            if target_level == next_level || (may_skip_round && target_level == Level::ZERO) {
                continue;
            }

            has_jumps = true;
            nft.levels.check(target, target_level)?;

            if mode == JumpMode::NoJump {
                return Err(CompositionError::Jump {
                    side,
                    source,
                    source_level,
                    label: entry.key().into(),
                    target,
                    target_level,
                });
            }

            if !source_level.can_lead_to(target_level) {
                return Err(CompositionError::Backwards {
                    source,
                    source_level,
                    symbol,
                    target,
                    target_level,
                });
            }
        }
    }

    Ok(has_jumps)
}

/// Whether the composition without jumps relates the same words as the general one in this `mode`, for a transducer
/// with these transitions.
///
/// There must be no jumps other than those under `EPSILON` from level 0 to level 0, and no `DONT_CARE`, which the two
/// match in different ways. `EPSILON` is left to the general composition if jumps append `DONT_CARE` or if there is one
/// level.
fn is_read_alike<K: CompositionKey>(nft: &Transducer<K>, side: Side, mode: JumpMode) -> bool {
    let may_have_epsilon = mode != JumpMode::AppendDontCares && nft.levels.num_levels() > 1;
    let is_at_start = |&state: &State| nft.levels.level(state) == Level::ZERO;

    nft.automaton.initial.iter().all(is_at_start)
        && nft
            .automaton
            .delta
            .posts()
            .iter()
            .enumerate()
            .all(|(state, post)| {
                post.dont_care_targets().is_empty()
                    && (may_have_epsilon || post.epsilon_targets().is_empty())
                    && check_post(nft, side, state, post, JumpMode::NoJump).is_ok()
            })
}

/// Whether the transitions of the transducers have at least two symbols on average.
fn have_wide_intervals(nfts: [&IntervalNft; 2]) -> bool {
    let mut num_transitions = 0;
    let mut num_symbols = 0;

    for entry in nfts
        .iter()
        .flat_map(|nft| nft.automaton.delta.posts())
        .flat_map(|post| post.iter())
    {
        let num_targets = entry.targets().len() as u128;
        num_transitions += num_targets;
        num_symbols += num_targets * u128::from(entry.key().num_symbols());
    }

    num_transitions > 0 && num_symbols >= 2 * num_transitions
}

impl CompositionKey for Symbol {
    type Moves = Post;

    type Groups<'a> = KeyGroups<'a>;

    #[inline]
    fn overlapping(self, post: &Post) -> &[Entry] {
        post.entry(self).map_or(&[], slice::from_ref)
    }

    #[inline]
    fn for_each_group<'a>(
        groups: &mut KeyGroups<'a>,
        posts: impl Iterator<Item = &'a Post>,
        mut visit: impl FnMut(Symbol, &[&'a Entry]),
    ) {
        groups.start(posts);

        while let Some((symbol, entries)) = groups.next_group() {
            visit(symbol, entries);
        }
    }
}

impl Moves<Symbol> for Post {
    #[inline]
    fn insert(&mut self, symbol: Symbol, target: State) {
        Post::insert(self, symbol, target);
    }

    #[inline]
    fn insert_entry(&mut self, entry: Entry) {
        self.push_or_merge(entry);
    }

    #[inline]
    fn move_to(&mut self, post: &mut Post) {
        post.append_all(self);
    }
}

impl CompositionKey for Interval {
    type Moves = IntervalPostBuilder;

    type Groups<'a> = ();

    fn overlapping(self, post: &Post<Interval>) -> &[Entry<Interval>] {
        &post[post.overlapping(self)]
    }

    fn for_each_group<'a>(
        (): &mut (),
        posts: impl Iterator<Item = &'a Post<Interval>>,
        mut visit: impl FnMut(Interval, &[&'a Entry<Interval>]),
    ) {
        for entry in posts.flat_map(|post| post.iter()) {
            visit(entry.key(), &[entry]);
        }
    }
}

impl Moves<Interval> for IntervalPostBuilder {
    #[inline]
    fn insert(&mut self, interval: Interval, target: State) {
        IntervalPostBuilder::insert(self, interval, target);
    }

    fn insert_entry(&mut self, entry: Entry<Interval>) {
        self.insert_all(entry.key(), entry.targets());
    }

    fn move_to(&mut self, post: &mut Post<Interval>) {
        if !self.is_empty() {
            self.insert_post(post);
            *post = self.build();
        }
    }
}
