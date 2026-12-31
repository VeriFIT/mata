//! The operations for equations over words, and the transducers that replace.

mod equation;
mod naive;
mod noodles;
mod random;
mod replace;
mod segment;
mod transducer;

use mata_core::nfa::{Epsilon, InclusionAlgorithm, InclusionOptions};
use mata_core::{Interval, Nfa, State};
use mata_strings::noodles::{Noodles, TransducerNoodles};

/// The comparison of automata in which `EPSILON` is a symbol like the others.
const OVER_SYMBOLS: InclusionOptions = InclusionOptions {
    algorithm: InclusionAlgorithm::Antichains,
    epsilon: Epsilon::Symbol,
};

const fn is_send<T: Send>() {}

/// Another thread can go on with a search. This compiles only if it holds.
const _: () = {
    is_send::<Noodles<Nfa>>();
    is_send::<TransducerNoodles>();
};

/// The state with number `index`.
fn nth_state(index: usize) -> State {
    State::new(index).unwrap()
}

fn interval(start: u32, end: u32) -> Interval {
    Interval::new(start, end).unwrap()
}
