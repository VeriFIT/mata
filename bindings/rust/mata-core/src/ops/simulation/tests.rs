use super::{
	SimulationRelation, bit_row_fw_direct_simulation, computes_bit_row_simulation,
	fw_direct_block_simulation, fw_direct_simulation, identical_successor_classes, quotient_by,
	reduce, reduce_bisimulation, reduce_simulation,
};
use crate::delta::Transition;
use crate::ops::reduce::symmetric_quotient_projection;
use crate::{Nfa, State};

fn nfa(
	num_states: usize,
	initial: &[State],
	final_: &[State],
	transitions: &[(State, u32, State)],
) -> Nfa {
	let mut aut = Nfa::with_states(num_states);
	for &q in initial {
		aut.initial.insert(q);
	}
	for &q in final_ {
		aut.final_.insert(q);
	}
	for &(source, symbol, target) in transitions {
		aut.add_transition(source, symbol, target);
	}
	aut
}

fn transitions(aut: &Nfa) -> Vec<(State, u32, State)> {
	aut.delta
		.transitions()
		.map(
			|Transition {
			     source,
			     symbol,
			     target,
			 }| (source, symbol, target),
		)
		.collect()
}

/// 2 simulates 1: it has the a-transition of 1 and a b-transition more.
fn subsumed_target() -> Nfa {
	nfa(
		4,
		&[0],
		&[3],
		&[(0, 0, 1), (0, 0, 2), (1, 0, 3), (2, 0, 3), (2, 1, 3)],
	)
}

#[test]
fn empty_automaton() {
	let reduced = reduce(&Nfa::new());
	assert_eq!(reduced.num_states(), 0);
	assert!(reduced.initial.is_empty() && reduced.final_.is_empty());
}

#[test]
fn bisimulation_reduction_merges_equivalent_cycles() {
	let empty = reduce_bisimulation(Nfa::new());
	assert_eq!(empty.num_states(), 0);

	let aut = nfa(2, &[0, 1], &[0, 1], &[(0, 0, 0), (1, 0, 1)]);
	let quotient = reduce_bisimulation(aut.clone());
	assert_eq!(quotient.num_states(), 1);
	assert!(crate::ops::inclusion::are_equivalent(&aut, &quotient));
}

#[test]
fn bisimulation_reduction_keeps_subsumed_targets() {
	let aut = subsumed_target();
	let simulation = reduce(&aut);
	let quotient = reduce_bisimulation(aut.clone());
	assert!(crate::ops::inclusion::are_equivalent(&aut, &quotient));
	assert!(quotient.delta.num_transitions() > simulation.delta.num_transitions());
}

#[test]
fn simulation_relation() {
	let relation = bit_row_fw_direct_simulation(&subsumed_target());
	let simulators = |p: usize| -> Vec<usize> { (0..4).filter(|&q| relation.get(p, q)).collect() };
	assert_eq!(simulators(0), [0]);
	assert_eq!(simulators(1), [1, 2]);
	assert_eq!(simulators(2), [2]);
	assert_eq!(simulators(3), [3]);
}

#[test]
fn simlib_simulation_refines_across_relation_words() {
	let mut aut = Nfa::with_states(71);
	aut.final_.insert(70);
	for q in 0..70 {
		aut.add_transition(q, 0, q + 1);
	}
	aut.add_transition(70, 0, 70);
	let relation = fw_direct_simulation(&aut);
	assert_eq!(relation.size(), 71);
	for p in 0..71 {
		for q in 0..71 {
			// A simulator may reach the final loop earlier, but not later.
			assert_eq!(relation.get(p, q), p <= q, "{p}, {q}");
		}
	}
}

#[test]
fn simlib_simulation_agrees_with_bit_rows_across_labels() {
	let mut aut = Nfa::with_states(72);
	aut.final_.insert(71);
	for q in 0..71 {
		aut.add_transition(q, 9, q + 1);
		if q % 3 == 0 {
			aut.add_transition(q, 2, q);
			aut.add_transition(q, 2, q + 1);
		}
		if q % 5 == 0 {
			aut.add_transition(q, 7, 71);
		}
	}
	aut.add_transition(71, 9, 71);

	let blocks = fw_direct_block_simulation(&aut);
	let bit_rows = bit_row_fw_direct_simulation(&aut);
	for p in 0..aut.num_states() {
		for q in 0..aut.num_states() {
			assert_eq!(blocks.get(p, q), bit_rows.get(p, q), "({p}, {q})");
		}
	}
}

#[test]
fn dense_automata_take_bit_rows_from_twelve_symbols() {
	const NUM_STATES: State = 300;
	for num_symbols in [11, 12] {
		let mut aut = Nfa::with_states(NUM_STATES as usize);
		for q in 0..NUM_STATES {
			if q % 7 == 0 {
				aut.final_.insert(q);
			}
			for symbol in 0..num_symbols {
				if (q + symbol) % 5 != 0 {
					aut.add_transition(q, symbol, (q * 3 + symbol) % NUM_STATES);
					aut.add_transition(q, symbol, (q + symbol * symbol) % NUM_STATES);
				}
			}
		}

		assert_eq!(computes_bit_row_simulation(&aut), num_symbols == 12);
		let relation = fw_direct_simulation(&aut);
		let blocks = fw_direct_block_simulation(&aut);
		for p in 0..aut.num_states() {
			for q in 0..aut.num_states() {
				assert_eq!(relation.get(p, q), blocks.get(p, q), "({p}, {q})");
			}
		}
	}
}

#[test]
fn simulation_quotient_renames_all_original_states() {
	let aut = nfa(
		6,
		&[0, 1],
		&[4, 5],
		&[(0, 0, 2), (1, 0, 3), (2, 0, 4), (3, 0, 5)],
	);
	let (reduced, renaming) = reduce_simulation(&aut);
	let expected = [0, 0, 1, 1, 2, 2];
	for (q, target) in expected.into_iter().enumerate() {
		assert_eq!(renaming.get(q as State), Some(target));
	}
	assert_eq!(renaming.get(6), None);
	assert_eq!(transitions(&reduced), [(0, 0, 1), (1, 0, 2)]);
}

#[test]
fn subsumed_targets_are_dropped() {
	let reduced = reduce(&subsumed_target());
	assert_eq!(reduced.num_states(), 4);
	assert_eq!(reduced.initial.as_slice(), [0]);
	assert_eq!(reduced.final_.as_slice(), [3]);
	assert_eq!(
		transitions(&reduced),
		[(0, 0, 2), (1, 0, 3), (2, 0, 3), (2, 1, 3)]
	);
}

#[test]
fn no_initial_states() {
	let mut aut = subsumed_target();
	aut.initial.clear();
	let reduced = reduce(&aut);
	assert!(reduced.initial.is_empty());
	assert_eq!(
		transitions(&reduced),
		[(0, 0, 2), (1, 0, 3), (2, 0, 3), (2, 1, 3)]
	);
}

#[test]
fn identical_successors_merge_through_the_worklist() {
	// Two copies of a chain: the first round merges only their ends.
	let aut = nfa(
		6,
		&[0, 1],
		&[4, 5],
		&[(0, 0, 2), (1, 0, 3), (2, 0, 4), (3, 0, 5)],
	);
	assert_eq!(identical_successor_classes(&aut, 6), [0, 0, 1, 1, 2, 2]);
	let reduced = reduce(&aut);
	assert_eq!(reduced.num_states(), 3);
	assert_eq!(reduced.initial.as_slice(), [0]);
	assert_eq!(reduced.final_.as_slice(), [2]);
	assert_eq!(transitions(&reduced), [(0, 0, 1), (1, 0, 2)]);
}

#[test]
fn mutually_similar_states_are_merged() {
	// 1 and 2 simulate each other, but are no identical successors: each loops on itself.
	let aut = nfa(
		3,
		&[0],
		&[1, 2],
		&[(0, 0, 1), (0, 0, 2), (0, 1, 0), (1, 0, 1), (2, 0, 2)],
	);
	assert_eq!(identical_successor_classes(&aut, 3), [0, 1, 2]);
	let reduced = reduce(&aut);
	assert_eq!(reduced.num_states(), 2);
	assert_eq!(reduced.final_.as_slice(), [1]);
	assert_eq!(transitions(&reduced), [(0, 0, 1), (0, 1, 0), (1, 0, 1)]);
}

#[test]
fn bisimilar_copies_give_the_quotient_by_the_simulation() {
	// Large enough for the bisimulation before the simulation; copied cycles do not have identical successors.
	const PART_SIZE: State = 1200;
	let mut seed: u64 = 13;
	let mut random = |bound: u64| {
		seed = seed
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		(seed >> 33) % bound
	};
	for iteration in 0..3 {
		let mut aut = Nfa::with_states(2 * PART_SIZE as usize);
		aut.initial.insert(0);
		aut.initial.insert(PART_SIZE);
		for state in 0..PART_SIZE {
			if random(5) == 0 {
				aut.final_.insert(state);
				aut.final_.insert(state + PART_SIZE);
			}
			for symbol in 0..3 {
				// One symbol post in about fifty has two targets.
				for _ in 0..if random(50) == 0 { 2 } else { 1 } {
					let target = random(u64::from(PART_SIZE)) as State;
					aut.add_transition(state, symbol, target);
					aut.add_transition(state + PART_SIZE, symbol, target + PART_SIZE);
				}
			}
		}

		assert!(aut.num_states() * aut.delta.num_transitions() >= super::MIN_BISIMULATION_COST);
		let relation = fw_direct_simulation(&aut);
		let projection = symmetric_quotient_projection(&relation);
		let (expected, expected_renaming) = quotient_by(&aut, &relation, &projection);
		let (reduced, renaming) = reduce_simulation(&aut);
		assert_eq!(transitions(&reduced), transitions(&expected), "{iteration}");
		assert_eq!(reduced.initial.as_slice(), expected.initial.as_slice());
		assert_eq!(reduced.final_.as_slice(), expected.final_.as_slice());
		assert!(reduced.num_states() <= PART_SIZE as usize);
		for (state, &expected_state) in expected_renaming.iter().enumerate() {
			assert_eq!(renaming.get(state as State), Some(expected_state));
		}
	}
}
