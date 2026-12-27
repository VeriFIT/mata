//! Residual reduction: libmata's `algorithms::reduce_residual` with its two constructions,
//! `algorithms::reduce_residual_with` (covering states removed during the subset construction) and
//! `algorithms::reduce_residual_after` (removed after it), from `src/nfa/operations.cc`.
//!
//! `reduce_residual_with` iterates libmata's `std::unordered_map`s, whose order decides which states cover which, so
//! its maps are `StdSubsetMap`s that reproduce libstdc++'s iteration order. `reduce_residual_after` reads libmata's
//! `SubsetMap`, which iterates in insertion order.

mod after;
mod std_map;
mod with;

pub use after::reduce_residual_after;
use std_map::StdSubsetMap;
pub use with::reduce_residual_with;

use crate::Nfa;
use crate::ops::four_russians::determinize_four_russians;
use crate::ops::structural::revert;

/// When the covered states are removed (libmata's `type` parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResidualType {
	/// During the last subset construction (`"with"`).
	With,
	/// After the last subset construction (`"after"`).
	After,
}

/// The direction of a reduction (libmata's `ReductionDirection`, or the `direction` parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReductionDirection {
	/// Forward: the canonical residual automaton, or the forward simulation.
	Forward,
	/// Backward: the reverse of the reduction of the reverse.
	Backward,
}

/// libmata's `algorithms::reduce_residual(nfa, state_renaming, type, direction)`: the canonical residual
/// automaton of `nfa` (of its reverse, reverted back, for [`ReductionDirection::Backward`]), trimmed.
#[must_use]
pub fn reduce_residual(nfa: &Nfa, kind: ResidualType, direction: ReductionDirection) -> Nfa {
	// The forward residual automaton comes from a backward determinization, the backward one from a forward
	//  one: the first two reversals of the latter cancel out.
	let back_determinized = match direction {
		ReductionDirection::Forward => revert(&determinize_four_russians(&revert(nfa))),
		ReductionDirection::Backward => revert(&determinize_four_russians(nfa)),
	};
	let mut result = match kind {
		ResidualType::With => reduce_residual_with(&back_determinized),
		ResidualType::After => reduce_residual_after(&back_determinized),
	};
	if direction == ReductionDirection::Backward {
		result = revert(&result);
	}
	result.trim();
	result
}

/// Whether the sorted set `smaller` is a subset of the sorted set `bigger` (`OrdVector::is_subset_of`).
fn is_subset(smaller: &[crate::State], bigger: &[crate::State]) -> bool {
	if smaller.len() > bigger.len() {
		return false;
	}
	let mut j = 0;
	for &state in smaller {
		while j < bigger.len() && bigger[j] < state {
			j += 1;
		}
		if j == bigger.len() || bigger[j] != state {
			return false;
		}
		j += 1;
	}
	true
}

/// Whether some of the `states` is final (`final.intersects_with(states)`).
fn intersects(final_: &crate::SparseSet, states: &[crate::State]) -> bool {
	states.iter().any(|&state| final_.contains(state))
}
