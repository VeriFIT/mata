//! Operations on words by automata and transducers, for the automata library Mata.
//!
//! - [`replace`] has transducers that replace the matches of a pattern in one word or in all words of a language.
//! - [`noodles`] splits equations between words into simpler ones, for solvers of constraints over strings.
//!
//! In the example, a filter removes every `ab` from its input. Can its output still have one?
//!
//! ```
//! use mata_core::nft::Chain;
//! use mata_strings::replace::{ReplaceMode, Replacer};
//!
//! let filter = Replacer::new(b"ab", ReplaceMode::All).replace(b"ab", b"")?;
//!
//! // The language of all outputs.
//! let outputs = filter.project_to([1])?;
//! assert!(outputs.automaton().accepts(b"ab"));
//!
//! // One comes from the input aabb.
//! let output = Chain::new([&filter])?.apply(b"aabb")?;
//! assert!(output.accepts(b"ab"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The automata and transducers are those of the crate [`mata_core`]. The numbers of their states can change with the
//! next version, but not from one run to the next. An equation can have very many noodles, so they come one by one from
//! an iterator.
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

pub mod noodles;
pub mod replace;

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
