//! libmata's reductions beyond the default one: `mata::nfa::reduce` with an algorithm and a direction, the
//! backward `algorithms::reduce_simulation`, `algorithms::quotient_by_simulation` restricted to some states, and
//! `algorithms::compute_partition_relation` (`src/nfa/operations.cc`).

mod sat_reduction;

pub use crate::ops::residual::ReductionDirection;
use crate::ops::residual::{ResidualType, reduce_residual};
use crate::ops::simulation::{
	self, BinaryRelation, PartitionRelation, SimulationRelation, StateRenaming,
};
use crate::ops::structural::revert;
use crate::{Nfa, SmallStateSet, State, SymbolPost};
pub use sat_reduction::{
	ExternalSolverNotFound, ParameterMap, ReductionError, reduce_qbf, reduce_sat,
};

/// The reduction algorithm (libmata's `ReductionAlgorithm`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReductionAlgorithm {
	/// The quotient by simulation.
	Simulation,
	/// The canonical residual automaton, its covered states removed after the subset construction.
	ResidualAfter,
	/// The canonical residual automaton, its covered states removed during the subset construction.
	ResidualWith,
}

/// libmata's `mata::nfa::reduce(aut, nullptr, algorithm, direction)`, which is what `reduce(aut, nullptr,
/// params)` selects for `{"algorithm": "simulation" | "residual", "type": ..., "direction": ...}`.
#[must_use]
pub fn reduce(aut: &Nfa, algorithm: ReductionAlgorithm, direction: ReductionDirection) -> Nfa {
	match algorithm {
		ReductionAlgorithm::Simulation => reduce_simulation(aut, direction).0,
		ReductionAlgorithm::ResidualAfter => reduce_residual(aut, ResidualType::After, direction),
		ReductionAlgorithm::ResidualWith => reduce_residual(aut, ResidualType::With, direction),
	}
}

/// libmata's public `mata::nfa::reduce(aut, nullptr, params)` dispatch, including the external
/// `"sat"` and `"qbf"` algorithms.
///
/// # Errors
///
/// Rejects missing or unknown parameters with [`ReductionError::Runtime`], and propagates solver
/// discovery and execution errors from [`reduce_sat`] and [`reduce_qbf`].
pub fn reduce_with(aut: &Nfa, params: &ParameterMap) -> Result<Nfa, ReductionError> {
	let runtime = |message: String| Err(ReductionError::Runtime(message));
	let Some(algorithm) = params.get("algorithm") else {
		return runtime(
			"reduce requires setting the \"algorithm\" key in the \"params\" argument".to_owned(),
		);
	};
	match algorithm.as_str() {
		"simulation" => {
			let direction = params.get("direction").map_or("forward", String::as_str);
			match direction {
				"forward" => Ok(reduce(
					aut,
					ReductionAlgorithm::Simulation,
					ReductionDirection::Forward,
				)),
				"backward" => Ok(reduce(
					aut,
					ReductionAlgorithm::Simulation,
					ReductionDirection::Backward,
				)),
				_ => runtime(format!(
					"reduce received an unknown value of the \"direction\" key: {direction}"
				)),
			}
		}
		"residual" => {
			let Some(residual_type) = params.get("type") else {
				return runtime(
					"reduce requires setting the \"type\" key in the \"params\" argument"
						.to_owned(),
				);
			};
			let Some(direction) = params.get("direction") else {
				return runtime(
					"reduce requires setting the \"direction\" key in the \"params\" argument"
						.to_owned(),
				);
			};
			let direction = match direction.as_str() {
				"forward" => ReductionDirection::Forward,
				"backward" => ReductionDirection::Backward,
				_ => {
					return runtime(format!(
						"reduce received an unknown value of the \"direction\" key: {direction}"
					));
				}
			};
			let residual_type = match residual_type.as_str() {
				"after" => ResidualType::After,
				"with" => ResidualType::With,
				_ => {
					return runtime(format!(
						"reduce received an unknown value of the \"type\" key: {residual_type}"
					));
				}
			};
			Ok(reduce_residual(aut, residual_type, direction))
		}
		"sat" => reduce_sat(
			aut,
			params.get("type").map_or("nfa", String::as_str),
			params.get("solver").map_or("", String::as_str),
			params.get("epsilon").map_or("letter", String::as_str),
		),
		"qbf" => {
			let automaton_type = params.get("type").map_or("nfa", String::as_str);
			if automaton_type != "nfa" {
				return runtime(format!(
					"reduce received an unknown type of automaton for the \"qbf\" algorithm: {automaton_type}"
				));
			}
			reduce_qbf(
				aut,
				params.get("solver").map_or("", String::as_str),
				params.get("epsilon").map_or("letter", String::as_str),
			)
		}
		_ => runtime(format!(
			"reduce received an unknown value of the \"algorithm\" key: {algorithm}"
		)),
	}
}

/// libmata's `algorithms::reduce_simulation(aut, state_renaming, direction)`: backward, the reverse of the
/// forward reduction of the reverse, whose renaming maps the original states, as both reversals keep the state
/// numbers.
#[must_use]
pub fn reduce_simulation(aut: &Nfa, direction: ReductionDirection) -> (Nfa, StateRenaming) {
	match direction {
		ReductionDirection::Forward => simulation::reduce_simulation(aut),
		ReductionDirection::Backward => {
			let (reduced, renaming) = simulation::reduce_simulation(&revert(aut));
			(revert(&reduced), renaming)
		}
	}
}

/// libmata's `BinaryRelation::get_symmetric_quotient_projection`: each state projected onto the smallest state
/// simulation equivalent to it.
#[must_use]
pub fn symmetric_quotient_projection(relation: &BinaryRelation) -> Vec<usize> {
	const UNDEF: usize = usize::MAX;
	let size = relation.size();
	let mut quot_proj = vec![UNDEF; size];
	for row in 0..size {
		if quot_proj[row] != UNDEF {
			continue; // Already in the class of a smaller state.
		}
		quot_proj[row] = row;
		for (col, proj) in quot_proj.iter_mut().enumerate().skip(row + 1) {
			if relation.get(row, col) && relation.get(col, row) {
				*proj = row;
			}
		}
	}
	quot_proj
}

/// The forward direct simulation relation (libmata's `algorithms::compute_relation` with its default,
/// and currently only supported, relation and direction).
#[must_use]
pub fn compute_relation(aut: &Nfa) -> BinaryRelation {
	simulation::fw_direct_simulation(aut)
}

/// libmata's `algorithms::compute_partition_relation(aut)`: the forward direct simulation as the partition and
/// block relation the simulation engine computes.
#[must_use]
pub fn compute_partition_relation(aut: &Nfa) -> PartitionRelation {
	simulation::fw_direct_block_simulation(aut)
}

/// No reduced state: the state is not kept.
pub const NOT_KEPT: State = State::MAX;

/// libmata's `algorithms::quotient_by_simulation(nfa, sim_relation, quot_proj, states, state_renaming)`: the
/// quotient of the states kept by `states` (all if `None`; it must hold every target of a kept state) by the
/// classes of `quot_proj`, numbered in the order of their smallest kept states, each with the transitions of its
/// smallest kept state without the targets simulated by another target. Also returns the reduced state of
/// every state, [`NOT_KEPT`] for the others.
#[must_use]
pub fn quotient_by_simulation<R: SimulationRelation>(
	nfa: &Nfa,
	relation: &R,
	quot_proj: &[usize],
	states: Option<&[bool]>,
) -> (Nfa, Vec<State>) {
	let num_states = nfa.num_states();
	let is_kept = |q: usize| states.is_none_or(|states| states[q]);
	// The kept representative of each class, indexed by the class's smallest state, which may be not kept.
	let mut representative = vec![NOT_KEPT; num_states];
	let mut reduced = vec![NOT_KEPT; num_states];

	let mut result = Nfa::new();
	for q in (0..num_states).filter(|&q| is_kept(q)) {
		let q_repr = &mut representative[quot_proj[q]];
		if *q_repr == NOT_KEPT {
			*q_repr = q as State;
			reduced[q] = result.add_state();
		} else {
			reduced[q] = reduced[*q_repr as usize];
		}
	}

	for q in (0..num_states).filter(|&q| is_kept(q)) {
		let q_class_state = reduced[q];
		if nfa.initial.contains(q as State) {
			result.initial.insert(q_class_state);
		}
		if representative[quot_proj[q]] != q as State {
			continue;
		}
		let q_post = nfa.delta.state_post(q as State);
		let q_class_post = result.delta.mutable_state_post(q_class_state);
		q_class_post.reserve(q_post.len());
		for q_trans in q_post.iter() {
			if let [target] = q_trans.targets.as_slice() {
				debug_assert!(
					is_kept(*target as usize),
					"a target of a kept state is kept"
				);
				q_class_post.push(SymbolPost::single(
					q_trans.symbol,
					reduced[*target as usize],
				));
				continue;
			}
			let mut representatives_of_states_to = SmallStateSet::new();
			for &s in &q_trans.targets {
				debug_assert!(is_kept(s as usize), "a target of a kept state is kept");
				representatives_of_states_to.insert(representative[quot_proj[s as usize]]);
			}
			// The classes of the representatives not simulated by another representative.
			let mut representatives_class_states = SmallStateSet::new();
			for &s in &representatives_of_states_to {
				let is_state_important = representatives_of_states_to
					.iter()
					.all(|&p| s == p || !relation.get(s as usize, p as usize));
				if is_state_important {
					representatives_class_states.insert(reduced[s as usize]);
				}
			}
			q_class_post.push(SymbolPost {
				symbol: q_trans.symbol,
				targets: representatives_class_states,
			});
		}
		if nfa.final_.contains(q as State) {
			result.final_.insert(q_class_state);
		}
	}
	(result, reduced)
}

#[cfg(test)]
mod tests {
	use super::{NOT_KEPT, compute_partition_relation, quotient_by_simulation};
	use crate::Nfa;

	#[test]
	fn quotient_uses_another_representative_if_the_smallest_is_excluded() {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(2);
		aut.final_.insert(0);
		aut.final_.insert(1);
		aut.add_transition(2, 5, 1);
		let relation = compute_partition_relation(&aut);
		let projection = relation.symmetric_quotient_projection();
		let (result, renaming) =
			quotient_by_simulation(&aut, &relation, &projection, Some(&[false, true, true]));

		assert_eq!(renaming, [NOT_KEPT, 0, 1]);
		assert_eq!(result.num_states(), 2);
		assert_eq!(result.initial.as_slice(), [1]);
		assert_eq!(result.final_.as_slice(), [0]);
		assert!(result.delta.contains(1, 5, 0));
		assert_eq!(result.delta.num_transitions(), 1);
	}
}
