//! Minimization, simulation/residual reduction and exact reductions on interval NFAs.

use std::collections::HashMap;

use crate::nfaintv::{AlphabetPartition, NfaIntv};
use crate::ops::determinize::{DeterminizationAlgorithm, DeterminizationReduction};
use crate::ops::simulation::{
	BinaryRelation, PartitionRelation, SimulationRelation, StateRenaming,
};
use crate::ops::{
	composite, minimize as explicit_minimize, reduce as explicit_reduce, residual, simulation,
};
use crate::{Level, SmallStateSet, State, Symbol};

pub use crate::ops::composite::MinimizeAlgorithm;
pub use crate::ops::minimize::NondeterministicInput;
pub use crate::ops::reduce::{ParameterMap, ReductionAlgorithm, ReductionError};
pub use crate::ops::residual::{ReductionDirection, ResidualType};

fn partition(aut: &NfaIntv) -> AlphabetPartition {
	AlphabetPartition::new(&[aut], &[])
}

fn map(aut: &NfaIntv, operation: impl FnOnce(&crate::Nfa) -> crate::Nfa) -> NfaIntv {
	let partition = partition(aut);
	partition.from_nfa(&operation(&partition.to_nfa(aut)))
}

fn hopcroft_partition(aut: &NfaIntv) -> explicit_minimize::RefinablePartition<State> {
	let partition = partition(aut);
	let mut groups = Vec::new();
	let mut group_of = HashMap::<Symbol, usize>::new();
	let mut sources = Vec::new();
	let mut incoming = vec![Vec::new(); aut.num_states()];
	for (source, post) in aut.delta.posts().iter().enumerate() {
		for entry in post {
			let target = entry.targets[0];
			let (lo, hi) = partition.numbers(entry.interval);
			for number in lo..=hi {
				let group = *group_of.entry(number).or_insert_with(|| {
					groups.push(Vec::new());
					groups.len() - 1
				});
				let transition = sources.len();
				sources.push(source as State);
				incoming[target as usize].push(transition);
				groups[group].push(transition);
			}
		}
	}
	let transitions = explicit_minimize::RefinablePartition::of_groups(groups);
	explicit_minimize::refine_by_hopcroft_with_partition(
		aut.num_states(),
		&aut.final_,
		transitions,
		&sources,
		&incoming,
	)
}

/// Whether a deterministic interval automaton is trimmed and Hopcroft finds no equivalent state pair.
pub(super) fn is_minimal(aut: &NfaIntv) -> bool {
	if !aut.is_deterministic() {
		return false;
	}
	if aut.final_.is_empty() {
		return aut.num_states() == 1 && aut.delta.num_transitions() == 0;
	}
	if !aut.get_useful_states().into_iter().all(|useful| useful) {
		return false;
	}
	if aut.delta.is_empty() {
		return true;
	}

	hopcroft_partition(aut).num_sets == aut.num_states()
}

/// Two reversal/determinization rounds on the native interval representation.
#[must_use]
pub fn minimize_brzozowski(aut: &NfaIntv) -> NfaIntv {
	let first = super::determinize(
		&super::revert(aut),
		DeterminizationAlgorithm::FourRussians,
		DeterminizationReduction::None,
	);
	super::determinize(
		&super::revert(&first),
		DeterminizationAlgorithm::FourRussians,
		DeterminizationReduction::None,
	)
}

/// Direct Hopcroft minimization of a trimmed deterministic automaton.
///
/// # Errors
/// When the input is not deterministic.
pub fn minimize_hopcroft(aut: &NfaIntv) -> Result<NfaIntv, NondeterministicInput> {
	if aut.delta.is_empty() {
		if aut.initial.len() > 1 {
			return Err(NondeterministicInput);
		}
		return Ok(aut.clone());
	}
	if !aut.is_deterministic() {
		return Err(NondeterministicInput);
	}
	let partition = hopcroft_partition(aut);
	let mut result = NfaIntv::with_states(partition.num_sets);
	result
		.initial
		.insert(partition.set_of(aut.initial.as_slice()[0]) as State);
	for block in 0..partition.num_sets {
		let representative = partition.get_first(block);
		if aut.final_.contains(representative) {
			result.final_.insert(block as State);
		}
		for entry in &aut.delta[representative] {
			let target = partition.set_of(entry.targets[0]) as State;
			result
				.delta
				.mutable_post(block as State)
				.append(entry.interval, SmallStateSet::single(target));
		}
	}
	Ok(result)
}

fn trimmed_with_initial(mut aut: NfaIntv) -> NfaIntv {
	aut.trim();
	if aut.initial.is_empty() {
		let initial = aut.add_state();
		aut.initial.insert(initial);
	}
	aut
}

fn minimize_normalized(deterministic: NfaIntv) -> NfaIntv {
	let deterministic = trimmed_with_initial(deterministic);
	if deterministic.final_.is_empty() {
		return deterministic;
	}
	minimize_hopcroft(&deterministic).expect("determinized input")
}

/// Hopcroft minimization after trimming and determinizing as needed.
#[must_use]
pub fn minimize_hopcroft_nondet(aut: &NfaIntv) -> NfaIntv {
	if aut.is_deterministic() {
		return minimize_normalized(aut.clone());
	}
	map(aut, composite::minimize_hopcroft_nondet)
}

/// Minimization with the default automatic algorithm.
#[must_use]
pub fn minimize_auto(aut: &NfaIntv) -> NfaIntv {
	minimize_hopcroft_nondet(aut)
}

/// Minimization with the selected algorithm.
///
/// # Errors
/// When direct Hopcroft receives a nondeterministic automaton.
pub fn minimize(
	aut: &NfaIntv,
	algorithm: MinimizeAlgorithm,
) -> Result<NfaIntv, NondeterministicInput> {
	match algorithm {
		MinimizeAlgorithm::Auto | MinimizeAlgorithm::HopcroftNondet => {
			Ok(minimize_hopcroft_nondet(aut))
		}
		MinimizeAlgorithm::Hopcroft => minimize_hopcroft(aut),
		MinimizeAlgorithm::Brzozowski => Ok(map(aut, composite::minimize_brzozowski)),
	}
}

/// Bounded minimization treating epsilon as the empty word.
///
/// # Errors
/// When direct Hopcroft receives a nondeterministic automaton.
pub fn minimize_within(
	aut: &NfaIntv,
	algorithm: MinimizeAlgorithm,
	max_states: usize,
) -> Result<Option<NfaIntv>, NondeterministicInput> {
	if max_states == 0 && algorithm != MinimizeAlgorithm::Hopcroft {
		return Ok(None);
	}
	// Explicit epsilon removal borrows epsilon-free input; shrinking would change bounded state counts.
	let has_epsilon = aut
		.delta
		.posts()
		.iter()
		.any(|post| post.find(crate::EPSILON).is_some());
	let input = if has_epsilon {
		super::remove_epsilon(aut, crate::EPSILON)
	} else {
		aut.clone()
	};
	let result = match algorithm {
		MinimizeAlgorithm::Hopcroft => minimize_hopcroft(&input)?,
		MinimizeAlgorithm::Auto | MinimizeAlgorithm::HopcroftNondet if input.is_deterministic() => {
			minimize_normalized(input)
		}
		_ => {
			let partition = partition(&input);
			return composite::minimize_within(&partition.to_nfa(&input), algorithm, max_states)
				.map(|result| result.map(|result| partition.from_nfa(&result)));
		}
	};
	Ok((result.num_states() <= max_states).then_some(result))
}

/// Reduction by simulation or a residual construction.
#[must_use]
pub fn reduce(
	aut: &NfaIntv,
	algorithm: ReductionAlgorithm,
	direction: ReductionDirection,
) -> NfaIntv {
	map(aut, |aut| {
		explicit_reduce::reduce(aut, algorithm, direction)
	})
}

/// Full parameter-map reduction dispatch, including external SAT and QBF solvers.
///
/// # Errors
/// For invalid parameters or solver discovery/execution failures.
pub fn reduce_with(aut: &NfaIntv, params: &ParameterMap) -> Result<NfaIntv, ReductionError> {
	let partition = partition(aut);
	explicit_reduce::reduce_with(&partition.to_nfa(aut), params)
		.map(|result| partition.from_nfa(&result))
}

/// Simulation reduction and the original-to-reduced state mapping.
#[must_use]
pub fn reduce_simulation(aut: &NfaIntv, direction: ReductionDirection) -> (NfaIntv, StateRenaming) {
	let partition = partition(aut);
	let (result, renaming) = explicit_reduce::reduce_simulation(&partition.to_nfa(aut), direction);
	(partition.from_nfa(&result), renaming)
}

/// Computes the forward direct simulation relation.
#[must_use]
pub fn compute_relation(aut: &NfaIntv) -> BinaryRelation {
	explicit_reduce::compute_relation(&partition(aut).to_nfa(aut))
}

/// Computes forward direct simulation as blocks and a block relation.
#[must_use]
pub fn compute_partition_relation(aut: &NfaIntv) -> PartitionRelation {
	explicit_reduce::compute_partition_relation(&partition(aut).to_nfa(aut))
}

/// Quotient by a supplied simulation relation, optionally restricted to selected states.
#[must_use]
pub fn quotient_by_simulation<R: SimulationRelation>(
	aut: &NfaIntv,
	relation: &R,
	quot_proj: &[usize],
	states: Option<&[bool]>,
) -> (NfaIntv, Vec<State>) {
	let partition = partition(aut);
	let (result, renaming) = explicit_reduce::quotient_by_simulation(
		&partition.to_nfa(aut),
		relation,
		quot_proj,
		states,
	);
	(partition.from_nfa(&result), renaming)
}

/// Residual reduction with the selected construction and direction.
#[must_use]
pub fn reduce_residual(
	aut: &NfaIntv,
	kind: ResidualType,
	direction: ReductionDirection,
) -> NfaIntv {
	map(aut, |aut| residual::reduce_residual(aut, kind, direction))
}

/// Residual reduction removing covered states during determinization.
#[must_use]
pub fn reduce_residual_with(aut: &NfaIntv) -> NfaIntv {
	map(aut, residual::reduce_residual_with)
}

/// Residual reduction removing covered states after determinization.
#[must_use]
pub fn reduce_residual_after(aut: &NfaIntv) -> NfaIntv {
	map(aut, residual::reduce_residual_after)
}

/// Exact SAT reduction.
///
/// # Errors
/// For invalid options or solver discovery/execution failures.
pub fn reduce_sat(
	aut: &NfaIntv,
	automaton_type: &str,
	solver: &str,
	epsilon: &str,
) -> Result<NfaIntv, ReductionError> {
	let partition = partition(aut);
	explicit_reduce::reduce_sat(&partition.to_nfa(aut), automaton_type, solver, epsilon)
		.map(|result| partition.from_nfa(&result))
}

/// Exact QBF reduction.
///
/// # Errors
/// For invalid options or solver discovery/execution failures.
pub fn reduce_qbf(aut: &NfaIntv, solver: &str, epsilon: &str) -> Result<NfaIntv, ReductionError> {
	let partition = partition(aut);
	explicit_reduce::reduce_qbf(&partition.to_nfa(aut), solver, epsilon)
		.map(|result| partition.from_nfa(&result))
}

/// Classes of states with identical finality, levels and successor classes.
#[must_use]
pub fn identical_successor_classes(
	aut: &NfaIntv,
	num_states: usize,
	levels: &[Level],
) -> Vec<State> {
	simulation::identical_successor_classes_with_levels(
		&partition(aut).to_nfa(aut),
		num_states,
		levels,
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::EPSILON;
	use crate::nfaintv::Interval;

	#[test]
	fn automatic_minimization_normalizes_empty_languages() {
		let mut aut = NfaIntv::with_states(3);
		aut.initial.insert(2);
		let minimized = minimize_auto(&aut);
		assert_eq!(minimized.num_states(), 1);
		assert_eq!(minimized.initial.as_slice(), &[0]);
		assert!(minimized.final_.is_empty());
		assert_eq!(minimized.delta.num_transitions(), 0);
	}

	#[test]
	fn bounded_hopcroft_keeps_unused_states_without_epsilon() {
		let aut = NfaIntv::with_states(1);
		assert!(
			minimize_within(&aut, MinimizeAlgorithm::Hopcroft, 0)
				.unwrap()
				.is_none()
		);
		let minimized = minimize_within(&aut, MinimizeAlgorithm::Hopcroft, 1)
			.unwrap()
			.unwrap();
		assert_eq!(minimized.num_states(), 1);
	}

	#[test]
	fn brzozowski_dispatch_keeps_explicit_numbering() {
		let mut aut = NfaIntv::with_states(6);
		aut.initial.insert(5);
		aut.final_.insert(0);
		for (source, symbol, target) in [
			(5, 5, 3),
			(5, 6, 4),
			(3, 3, 1),
			(4, 4, 2),
			(1, 1, 0),
			(2, 2, 0),
		] {
			aut.add_transition(source, Interval::singleton(symbol), target);
		}
		let expected = map(&aut, composite::minimize_brzozowski);
		let actual = minimize(&aut, MinimizeAlgorithm::Brzozowski).unwrap();
		assert_eq!(actual.print_to_mata(), expected.print_to_mata());
	}

	#[test]
	fn bounded_minimization_checks_limits_and_epsilon_semantics() {
		let mut aut = NfaIntv::with_states(4);
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.final_.insert(3);
		aut.add_transition(0, Interval::singleton(1), 1);
		aut.add_transition(0, Interval::singleton(EPSILON), 1);
		aut.add_transition(1, Interval::singleton(1), 2);
		aut.add_transition(1, Interval::singleton(1), 3);

		for algorithm in [
			MinimizeAlgorithm::Auto,
			MinimizeAlgorithm::HopcroftNondet,
			MinimizeAlgorithm::Brzozowski,
		] {
			assert!(minimize_within(&aut, algorithm, 0).unwrap().is_none());
			assert!(minimize_within(&aut, algorithm, 1).unwrap().is_none());
			let minimized = minimize_within(&aut, algorithm, 3).unwrap().unwrap();
			assert_eq!(minimized.num_states(), 3);
			assert_eq!(minimized.get_word(None), Some(vec![1]));
			assert!(minimized.is_in_lang(&[1], false));
			assert!(minimized.is_in_lang(&[1, 1], false));
			assert!(!minimized.is_in_lang(&[1, 1, 1], false));
		}
		assert!(minimize_within(&aut, MinimizeAlgorithm::Hopcroft, 3).is_err());
		assert_eq!(
			minimize_within(&NfaIntv::default(), MinimizeAlgorithm::Hopcroft, 0)
				.unwrap()
				.unwrap()
				.num_states(),
			0
		);
	}
}
