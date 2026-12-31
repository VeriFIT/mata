//! Finite automata and transducers for verification and string solving. This is the library Mata in Rust.
//!
//! Does every word that matches one regular expression also match another one?
//!
//! ```
//! use mata::regex;
//!
//! let a = regex::parse("(a|b)*abb")?;
//! let b = regex::parse("(a|b)*b")?;
//! assert!(a.is_included_in(&b));
//!
//! // The other way round, there is a word that only the second one matches.
//! let word = b.find_word_not_in(&a).expect("there is one");
//! assert!(b.accepts(&word) && !a.accepts(&word));
//!
//! // The smallest deterministic automaton for the first one.
//! assert_eq!(a.minimize().num_states(), 4);
//! # Ok::<(), regex::RegexError>(())
//! ```
//!
//! # What is where
//!
//! This crate has no code of its own. It has the crates of Mata under one name and in versions that fit together.
//!
//! The root of the crate has all of `mata-core`, the automata and transducers with their operations. The front page of
//! [that crate](mata_core) explains states, symbols, the forms of an operation, and errors.
//!
//! - [`Nfa`] is an automaton over symbols, and [`IntervalNfa`] one over intervals of symbols. The module [`nfa`] has
//!   the options and errors of their operations.
//! - [`Nft`] and [`IntervalNft`] are transducers, which read several words at once. The module [`nft`] has the rest.
//! - [`Alphabet`] gives names to symbols, and [`parser`] reads the `.mata` format.
//! - [`mintermization`] makes symbols for transitions that have formulas over bits, with the binary decision diagrams of
//!   [`bdd`].
//! - [`simulation`] compares the states of any labelled transition system.
//!
//! The other crates are modules.
//!
//! | Module | Contents | Crate |
//! |---|---|---|
//! | [`regex`] | Regular expressions as automata and back | `mata-regex` |
//! | [`strings`] | Replacements in words and languages, noodles of string equations | `mata-strings` |
//! | [`tree`] | Tree automata and tree transducers | `mata-tree` |
//! | [`sat_minimization`] | The smallest automaton for a language, by a SAT or QBF solver | `mata-sat-minimization` |
//! | `lazy` | Emptiness of combinations of automata and transducers, without building them | `mata-lazy` |
//! | `logic` | Decision procedures for logics, on top of `lazy` | `mata-logic` |
//!
//! A program that needs only some of them can depend on their crates instead. The types are the same ones.
//!
//! # Features
//!
//! - `lazy` (default) adds the module `lazy`. The automata and transducers of this crate are leaves of its formulas.
//! - `logic` (default) adds the module `logic`, and `lazy` with it.
//! - `serde` serializes automata, alphabets and the types in them.
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![cfg_attr(docsrs, feature(doc_cfg))]
#![forbid(unsafe_code)]

#[doc(inline)]
pub use mata_core::*;
#[cfg(feature = "lazy")]
pub use mata_lazy as lazy;
#[cfg(feature = "logic")]
pub use mata_logic as logic;
pub use mata_regex as regex;
pub use mata_sat_minimization as sat_minimization;
pub use mata_strings as strings;
pub use mata_tree as tree;

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
