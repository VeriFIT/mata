//! Forward simulations of labelled transition systems.
//!
//! A state simulates another one if it can do all that the other one can, step by step. For every transition from `p`
//! to `r`, a state `q` that simulates `p` has one with the same label to a state that simulates `r`. The caller says
//! which states may be related at all. In an automaton, only a final state may simulate a final one. States that
//! simulate each other can then be merged, which keeps the language.
//!
//! ```
//! use mata_types::State;
//! use mata_simulation::{Lts, Relation};
//!
//! let lts = Lts::new(4, [(0, 'a', 2), (1, 'a', 2), (1, 'b', 2), (3, 'a', 2)]);
//!
//! // The state 2 is final, and only a final state may simulate it.
//! let simulation = lts.simulation(|state| state == State::from(2));
//!
//! // The state 1 has the transition of the state 0 and one more.
//! assert!(simulation.get(0, 1));
//! assert!(!simulation.get(1, 0));
//!
//! // The states 0 and 3 simulate each other, so they can be merged into the smaller one.
//! assert_eq!(simulation.symmetric_quotient_projection(), [0, 1, 2, 0]);
//! ```
//!
//! - An [`Lts`] is made from the transitions. The states and labels are the types `State` and `Symbol` of the crate
//!   `mata-types`.
//! - [`simulation`](Lts::simulation) takes a key of each state, which says which states may be related at all. Its
//!   result, a [`Simulation`], has the form in which it was computed.
//! - A [`Relation`] answers whether two states are related. A [`BinaryRelation`] has a bit for every pair of states. A
//!   [`PartitionRelation`] has a partition of the states and a relation on its blocks.
//! - [`block_simulation`](Lts::block_simulation) always gives a [`PartitionRelation`], which takes far less memory for
//!   many states.
//!
//! # Algorithms
//!
//! [`simulation`](Lts::simulation) picks one of two algorithms by the numbers of states, labels and transitions. The
//! first refines a row of bits per state, a word at a time. The second refines a partition of the states and a relation
//! on its blocks, so its memory does not grow with the square of the number of states. It is the algorithm for labelled
//! systems of Holik and Simacek, "Optimizing an LTS-Simulation Algorithm" (2010), which follows Ranzato and Tapparo
//! (LICS 2007).
//!
//! The simulations of automata, and the reductions that merge their states, are in the crate `mata-core`.
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

mod bit_rows;
mod lts;
mod pairs;
mod refinement;
mod relation;

pub use lts::Lts;
#[doc(hidden)]
pub use pairs::PairRelation;
#[doc(hidden)]
pub use relation::ClassRows;
pub use relation::{BinaryRelation, EquivalenceClasses, PartitionRelation, Relation, Simulation};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
