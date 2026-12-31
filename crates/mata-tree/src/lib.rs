//! Tree automata and tree transducers.
//!
//! These automata read trees such as `f(a, g(a))`. A [`Tree`] has a symbol at each node. The rank of a symbol is the
//! number of children of its nodes, and a [`RankedAlphabet`] has the ranks of the symbols of an automaton.
//!
//! A tree automaton [`Ta`] reads a tree from the leaves to the root. By a rule `f(p, q) -> r`, a node with the symbol
//! `f` gets the state `r` if its children have the states `p` and `q`. The rules without children start at the leaves,
//! so there are no initial states. The automaton accepts a tree if its root can get a final state.
//!
//! ```
//! use mata_tree::{RankError, Rule, Ta, Tree};
//! use mata_core::State;
//!
//! // The trees over the binary f and the leaves a and b that have an a.
//! let [none, some] = [0, 1].map(State::from);
//!
//! let mut automaton = Ta::new();
//! automaton.insert(Rule::leaf('a', some))?;
//! automaton.insert(Rule::leaf('b', none))?;
//! automaton.insert(Rule::new('f', &[none, none], none))?;
//!
//! for children in [[none, some], [some, none], [some, some]] {
//!     automaton.insert(Rule::new('f', &children, some))?;
//! }
//!
//! automaton.insert_final(some);
//!
//! let [only_b, both] = ['b', 'a'].map(|leaf| Tree::new('f', [Tree::leaf('b'), Tree::leaf(leaf)]));
//! assert!(!automaton.accepts(&only_b));
//! assert!(automaton.accepts(&both));
//! assert_eq!(automaton.find_tree(), Some(Tree::leaf('a')));
//! # Ok::<(), RankError>(())
//! ```
//!
//! A [`TreeTransducer`] has rules `f(p, q) -> g : r`, which also write a symbol at each node. It keeps the shape of a
//! tree, so a rule reads and writes symbols of the same rank.
//!
//! Symbols have no special meaning here, not even [`EPSILON`](mata_core::Symbol::EPSILON).
//!
//! The types for states, symbols and limits come from the crate [`mata_core`], and [`TreeReader`] reads the same
//! `.mata` format. As there, a method whose name ends in `_within` takes [`Limits`](mata_core::Limits), since its
//! result can be much larger than the automata that it is made of.
//!
//! There is no complement and no minimization of tree automata yet. [`is_included_in`](Ta::is_included_in) compares
//! languages without a complement, and [`reduce_by_composed_simulation`](Ta::reduce_by_composed_simulation) makes an
//! automaton smaller.
//!
//! # Features
//!
//! - `state64` numbers states with 64 bits instead of 32. It needs a target with 64 bits.

#![forbid(unsafe_code)]

mod automaton;
mod determinize;
mod inclusion;
mod product;
mod reduce;
mod rules;
mod text;
mod tree;

pub use automaton::{Ta, TreeAutomaton, TreeTransducer};
#[doc(hidden)]
pub use rules::have_distinct_left_sides;
pub use rules::{Label, Rule, SymbolPair, TrackAlphabets};
#[doc(hidden)]
pub use text::TreeBuilder;
pub use text::{TreeFormat, TreeParseError, TreeReader};
pub use tree::{DisplayTree, NotATree, RankError, RankedAlphabet, RankedSymbol, Tree};

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
