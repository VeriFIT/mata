//! Mata's native C++ core reimplemented in Rust.
//!
//! An experiment in whether a Rust core would be faster than libmata. Every operation is a port of the
//! libmata function named in its documentation: the same algorithm, the same iteration order, and therefore
//! the same result, state numbering included. `mata-core-bench` checks that on the automata-lib-bench corpus
//! and times each port against libmata.
//!
//! The data structures follow libmata's too: [`Nfa`] holds a [`Delta`] of [`StatePost`]s, sorted by symbol,
//! whose target sets are [`SmallStateSet`]s, and its initial and final states are [`SparseSet`]s.

// States are 32-bit, as in libmata's default build (`MATA_STATE_BITS=32`), and index `usize` vectors.
#![allow(clippy::cast_possible_truncation)]

pub mod applications;
pub mod delta;
pub mod flat;
pub mod hash;
pub mod nfa;
pub mod nfaintv;
pub mod nft;
pub mod nftintv;
pub mod ops;
pub mod run;
pub mod small_set;
pub mod sparse_set;
pub mod sync_iter;
pub mod ta;
pub mod utils;

pub use delta::{Delta, StatePost, SymbolPost};
pub use nfa::Nfa;
pub use nfaintv::{Interval, NfaIntv};
pub use nft::{DONT_CARE, JumpMode, Level, LevelOrdering, Levels, Nft};
pub use nftintv::NftIntv;
pub use run::{Run, Word};
pub use small_set::SmallStateSet;
pub use sparse_set::SparseSet;

/// A state of an automaton.
pub type State = u32;
/// A symbol on a transition.
pub type Symbol = u32;
/// The epsilon symbol: the largest symbol, as in libmata.
pub const EPSILON: Symbol = Symbol::MAX;
