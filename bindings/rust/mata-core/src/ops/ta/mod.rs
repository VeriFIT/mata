//! Language operations on ranked bottom-up tree automata and tree transducers.

mod abstraction;
pub mod builder;
mod inclusion;
mod printer;
mod product;
mod simulation;
mod structural;
pub mod transducer_builder;

pub use abstraction::{collapse_by_height, collapse_by_predicates};
pub use inclusion::{inclusion_counterexample, is_included};
pub use product::intersection;
pub use simulation::{
	Relation, SimulationDirection, compute_simulation, reduce_by_composed_simulation,
	reduce_by_simulation,
};

#[cfg(test)]
mod tests;
