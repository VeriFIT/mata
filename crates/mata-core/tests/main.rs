//! The transitions of automata, the searches in their graph, the operations on automata and their text format.

mod bdd;
mod complement;
mod delta;
mod determinize;
mod epsilon;
mod inclusion;
mod intervals;
mod minimize;
mod mintermization;
mod naive;
mod nfa;
mod nft;
mod ops;
mod product;
mod random;
mod reachability;
mod reduce;
mod residual;
mod run;
#[cfg(feature = "serde")]
mod serde;
mod text;
mod utf8;
mod words;

use mata_core::{Interval, State};

/// The state with number `index`.
fn nth_state(index: usize) -> State {
    State::new(index).unwrap()
}

fn interval(start: u32, end: u32) -> Interval {
    Interval::new(start, end).unwrap()
}
