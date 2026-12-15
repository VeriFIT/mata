//! Decision procedures for logics whose models are encoded as words, on top of
//! [`mata_lazy`].
//!
//! A [`Logic`] builds formulas out of atoms, which are automata over bits, with
//! `and`, `or`, `not`, `exists` and `forall`, and decides them lazily. A formula
//! is a [`Formula`](mata_lazy::Formula) term of the engine with one tape per
//! free variable, and a query explores only what its answer needs. The atoms
//! and the [`Padding`] choose the encoding, and so the logic. Natural numbers or
//! finite sets (WS1S) pad with zeros, and integers in two's complement
//! (Presburger arithmetic, LIA) repeat the sign.
//!
//! The front end [`ws1s`] parses and decides formulas of WS1S, and [`lia`]
//! builds and decides formulas of linear integer arithmetic. This crate is pure
//! Rust. `mata` re-exports it as its module `logic`.

mod closure;
mod error;
pub mod lia;
mod logic;
mod model;
mod options;
pub mod ws1s;

pub use error::Error;
pub use logic::{Logic, ONE, Padding, Prop, Var, ZERO};
pub use model::Model;
pub use options::Options;

/// The deepest nesting of connectives and quantifiers in a formula of a front
/// end. The engine recurses once per level of a term, and a WebAssembly stack
/// cannot grow.
pub(crate) const MAX_DEPTH: u32 = 1000;
