//! NFT simulation reduction: libmata's `mata::nft::reduce` with the default parameters (algorithm "simulation"),
//! with its parts `reduce_by_merge_and_simulation` and `reduce_size_by_simulation`.

use crate::ops::simulation::{
	BinaryRelation, StateRenaming, fw_direct_simulation_by_levels,
	identical_successor_classes_with_levels, quotient_by_level_simulation,
};
use crate::{Level, Levels, Nft, SmallStateSet, State, SymbolPost};

/// Forward direct simulation within each level (libmata's `algorithms::compute_relation` for
/// `"relation" = "simulation"`, `"direction" = "forward"`). An entry `(p, q)` means `q` simulates `p`.
///
/// # Panics
///
/// When the levels miss a state (undefined in libmata).
#[must_use]
pub fn compute_relation(aut: &Nft) -> BinaryRelation {
	fw_direct_simulation_by_levels(&aut.aut, &aut.levels.levels)
}

/// libmata's `mata::nft::reduce(aut)` with the default parameters: the quotient of `aut` by its forward direct
/// simulation among states on equal levels, without the transitions subsumed by simulation.
///
/// # Panics
///
/// When the levels miss a state (undefined in libmata).
#[must_use]
pub fn reduce(aut: &Nft) -> Nft {
	reduce_with_renaming(aut).0
}

/// [`reduce`] with the reduced state of every state of `aut` (libmata's `reduce_by_merge_and_simulation`).
///
/// The states with the same level, finality and successors are simulation equivalent and numbered by their
/// smallest states, so the quotient by the simulation of the merged transducer is the quotient of `aut` itself.
///
/// # Panics
///
/// When the levels miss a state (undefined in libmata).
#[must_use]
pub fn reduce_with_renaming(aut: &Nft) -> (Nft, StateRenaming) {
	let num_states = aut.num_states();
	let levels = &aut.levels.levels;
	let class_of = identical_successor_classes_with_levels(&aut.aut, num_states, levels);
	let num_classes = class_of.iter().max().map_or(0, |&max| max as usize + 1);
	if num_classes == num_states {
		return reduce_size_by_simulation(aut);
	}

	let mut merged = Nft::with_states(num_classes, aut.levels.num_levels);
	let mut num_built: State = 0;
	let mut targets: Vec<State> = Vec::new();
	for q in 0..num_states {
		let merged_q = class_of[q];
		if aut.aut.initial.contains(q as State) {
			merged.aut.initial.insert(merged_q);
		}
		// The classes are numbered in the order of their smallest states, so a new class is the next state.
		if merged_q < num_built {
			continue;
		}
		num_built += 1;
		merged.levels.levels[merged_q as usize] = levels[q];
		if aut.aut.final_.contains(q as State) {
			merged.aut.final_.insert(merged_q);
		}
		let merged_post = merged.aut.delta.mutable_state_post(merged_q);
		for symbol_post in aut.aut.delta.state_post(q as State).iter() {
			targets.clear();
			targets.extend(
				symbol_post
					.targets
					.iter()
					.map(|&target| class_of[target as usize]),
			);
			targets.sort_unstable();
			targets.dedup();
			merged_post.push(SymbolPost {
				symbol: symbol_post.symbol,
				targets: SmallStateSet::from_sorted(&targets),
			});
		}
	}

	let (result, merged_renaming) = reduce_size_by_simulation(&merged);
	(result, merged_renaming.compose(&class_of))
}

/// libmata's NFT `reduce_size_by_simulation`: the quotient by the simulation, with the level of each class.
fn reduce_size_by_simulation(aut: &Nft) -> (Nft, StateRenaming) {
	let (quotient, reduced) = quotient_by_level_simulation(&aut.aut, &aut.levels.levels);
	let mut levels: Vec<Level> = vec![0; quotient.num_states()];
	for (&class, &level) in reduced.iter().zip(&aut.levels.levels) {
		levels[class as usize] = level;
	}
	// libmata fills the hash map even when its caller did not request a renaming.
	let renaming = StateRenaming::from_states(reduced.len(), reduced.into_iter());
	(
		Nft {
			aut: quotient,
			levels: Levels {
				levels,
				num_levels: aut.levels.num_levels,
			},
		},
		renaming,
	)
}

#[cfg(test)]
mod tests {
	use super::{Nft, compute_relation, reduce};
	use crate::ops::simulation::SimulationRelation;

	#[test]
	fn identical_successors_do_not_merge_across_levels() {
		let mut nft = Nft::with_states(4, 3);
		nft.levels.set(1, 1);
		nft.levels.set(2, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(3);
		for state in [1, 2] {
			nft.aut.delta.add(0, 1, state);
			nft.aut.delta.add(state, 2, 3);
		}
		let result = reduce(&nft);
		assert_eq!(result.levels.levels, [0, 1, 2, 0]);
		assert!(result.aut.delta.contains(0, 1, 1));
		assert!(result.aut.delta.contains(0, 1, 2));
	}

	#[test]
	fn relation_requires_equal_levels_and_preserves_finality() {
		let mut nft = Nft::with_states(5, 2);
		nft.levels.set(4, 1);
		nft.aut.final_.insert(3);
		nft.aut.add_transition(0, 7, 3);
		nft.aut.add_transition(1, 7, 2);
		let relation = compute_relation(&nft);
		assert_eq!(relation.size(), 5);
		assert!(relation.get(2, 3) && !relation.get(3, 2));
		assert!(relation.get(1, 0) && !relation.get(0, 1));
		assert!(!relation.get(2, 4) && !relation.get(4, 2));
		assert!((0..5).all(|state| relation.get(state, state)));
	}
}
