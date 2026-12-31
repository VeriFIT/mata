//! States, symbols, alphabets and the other basic types that the crates of the automata library Mata share.
//!
//! ```
//! use mata_types::{Alphabet, AlphabetError, IntervalSet, Symbol};
//!
//! // An alphabet numbers its names from 0 on.
//! let mut alphabet = Alphabet::from_names(["a", "b"])?;
//! let c = alphabet.insert_name("c")?;
//! assert_eq!(c, Symbol::new(2));
//! assert_eq!(alphabet.name(c), Some("c"));
//!
//! // The symbols that are not in the alphabet.
//! let known = alphabet.symbols().collect::<IntervalSet>();
//! assert!(known.complement().iter().all(|interval| interval.start() > c));
//! # Ok::<(), AlphabetError>(())
//! ```
//!
//! - A [`State`], a [`Symbol`] and a [`Level`] are numbers, each of a type of its own. A [`Word`] is a list of symbols,
//!   and a [`Run`] has the states on the way, too.
//! - [`alphabet`] gives names to symbols.
//! - An [`Interval`] has all symbols from one to another. An [`IntervalSet`] is a set of symbols that is made of
//!   intervals.
//! - A [`StateSet`] is a set of states that an operation returns. A [`SparseSet`] is one to add to and to remove from.
//! - A [`Renaming`] says what became of the states when some were merged or removed.
//! - [`Distances`] say how far each state is from others, such as the final ones.
//! - [`Levels`] say which tape each state of a transducer reads next.
//! - [`Limits`] stop an operation whose result grows too large.
//!
//! Functions take everything that becomes one of these types by itself. A number such as 0 is a state or a level, a
//! letter such as `b'a'` or `'a'` is a symbol or an interval, and a text is a `&str`, a [`String`] or any other type that
//! has one.
//!
//! The operations on automata are in the crate `mata-core`, which has all these types, too.
//!
//! # Features
//!
//! - `serde` serializes a [`State`], a [`Symbol`], an [`Interval`] and an [`Alphabet`].
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

mod interval;
mod levels;
mod limits;
mod renaming;

pub mod alphabet;
#[doc(hidden)]
pub mod collections;
#[doc(hidden)]
pub mod ids;

#[doc(inline)]
pub use alphabet::{Alphabet, AlphabetError};
pub use collections::{SparseSet, StateSet, StateSetIter};
pub use ids::{Distances, Run, State, Symbol, TooManyStates, Word};
pub use interval::{Interval, IntervalError, IntervalSet};
pub use levels::{Level, LevelError, Levels, UnknownLevel};
#[doc(hidden)]
pub use limits::LimitReached;
pub use limits::{LimitExceeded, Limits};
pub use renaming::{Renaming, RenamingIter};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
