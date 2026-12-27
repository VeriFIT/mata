//! NFT reduction: libmata's `mata::nft::reduce` by simulation (algorithm "simulation", the default), with its parts
//! `reduce_by_merge_and_simulation` and `reduce_size_by_simulation`, and by bisimulation (algorithms "bisimulation"
//! and "bisimulation-once").

use std::collections::HashMap;
use std::ops::Range;

use crate::ops::simulation::{
	BinaryRelation, StateRenaming, fw_direct_simulation_by_levels,
	identical_successor_classes_with_levels, quotient_by_level_simulation,
};
use crate::{Level, Levels, Nft, SmallStateSet, State, Symbol, SymbolPost};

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

/// Which side of the transitions a bisimulation reads (libmata's `BisimulationDirection`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BisimulationDirection {
	Forward,
	Backward,
}

/// Partition of the states into blocks, numbered in the order of their smallest states.
struct Blocks {
	block_of: Vec<State>,
	num_of_blocks: usize,
}

/// The `(symbol, neighbour)` pairs each state's signature reads, and the states whose signatures read each state.
struct Neighbours {
	edge_offsets: Vec<usize>,
	edges: Vec<(Symbol, State)>,
	reader_offsets: Vec<usize>,
	readers: Vec<State>,
}

impl Neighbours {
	fn new(aut: &Nft, direction: BisimulationDirection) -> Self {
		let num_states = aut.num_states();
		let moves = || {
			aut.aut.delta.transitions().map(|transition| {
				let (owner, neighbour) = match direction {
					BisimulationDirection::Forward => (transition.source, transition.target),
					BisimulationDirection::Backward => (transition.target, transition.source),
				};
				(owner as usize, transition.symbol, neighbour as usize)
			})
		};
		let mut edge_offsets = vec![0usize; num_states + 1];
		let mut reader_offsets = vec![0usize; num_states + 1];
		for (owner, _, neighbour) in moves() {
			edge_offsets[owner + 1] += 1;
			reader_offsets[neighbour + 1] += 1;
		}
		for index in 0..num_states {
			edge_offsets[index + 1] += edge_offsets[index];
			reader_offsets[index + 1] += reader_offsets[index];
		}
		let mut edges = vec![(0, 0); edge_offsets[num_states]];
		let mut readers = vec![0; reader_offsets[num_states]];
		for (owner, symbol, neighbour) in moves() {
			edges[edge_offsets[owner]] = (symbol, neighbour as State);
			edge_offsets[owner] += 1;
			readers[reader_offsets[neighbour]] = owner as State;
			reader_offsets[neighbour] += 1;
		}
		// Filling moved every offset to the end of its range, which is the start of the next one.
		for offsets in [&mut edge_offsets, &mut reader_offsets] {
			offsets.copy_within(..num_states, 1);
			offsets[0] = 0;
		}
		Neighbours {
			edge_offsets,
			edges,
			reader_offsets,
			readers,
		}
	}

	fn edges_of(&self, state: State) -> &[(Symbol, State)] {
		&self.edges[self.edge_offsets[state as usize]..self.edge_offsets[state as usize + 1]]
	}

	fn readers_of(&self, state: State) -> &[State] {
		&self.readers[self.reader_offsets[state as usize]..self.reader_offsets[state as usize + 1]]
	}
}

/// A recomputed state of one refinement round.
struct Dirty {
	block: State, // Of the state; blocks only change after the round's records are sorted.
	hash: u64,
	state: State,
	signature: Range<usize>, // In the round's signatures.
}

/// The per-distance-layer tables of the seeded partition: the block of each level at the current distance.
struct DistanceSeeding {
	block_of_level: Vec<State>,
	block_of_high_level: HashMap<Level, State>,
	levels_at_distance: Vec<Level>,
	direct_levels: usize,
}

impl DistanceSeeding {
	/// Resets the levels of the previous layer for the next one.
	fn start_distance(&mut self) {
		for &level in &self.levels_at_distance {
			if (level as usize) < self.direct_levels {
				self.block_of_level[level as usize] = State::MAX;
			} else {
				self.block_of_high_level.insert(level, State::MAX);
			}
		}
		self.levels_at_distance.clear();
	}

	/// Adds `state` on `level` to the block of the level, or creates it.
	///
	/// # Panics
	///
	/// When `state` has no level, or its level is outside the declared range.
	fn add_state(
		&mut self,
		aut: &Nft,
		block_of: &mut [State],
		block_size: &mut Vec<usize>,
		state: State,
	) {
		assert!(
			(state as usize) < aut.levels.levels.len(),
			"bisimulation: state {state} has no level"
		);
		let level = aut.levels.levels[state as usize];
		assert!(
			(level as usize) < aut.levels.num_levels,
			"bisimulation: state {state} has level {level} outside the declared range"
		);
		let block = if (level as usize) < self.direct_levels {
			&mut self.block_of_level[level as usize]
		} else {
			self.block_of_high_level.entry(level).or_insert(State::MAX)
		};
		if *block == State::MAX {
			self.levels_at_distance.push(level);
			*block = block_size.len() as State;
			block_size.push(0);
		}
		block_of[state as usize] = *block;
		block_size[*block as usize] += 1;
	}
}

/// The partition under refinement, with the buffers of one round.
struct Refinement {
	block_of: Vec<State>,
	block_size: Vec<usize>,
	/// Invariant: the states not being recomputed have the signature of their block, kept in an append-only arena.
	block_signature: Vec<Range<usize>>,
	block_signature_arena: Vec<(Symbol, State)>,
	/// The signatures of the round's dirty states, back to back.
	signatures: Vec<(Symbol, State)>,
	hashed: Vec<Dirty>,
	/// Equal signatures in a block: (first index in the run, size).
	groups: Vec<(usize, usize)>,
	group_of: Vec<usize>,
	new_block: Vec<State>,
}

impl Refinement {
	/// The partition by level and by the distance to the final states (forward) or from the initial states
	/// (backward).
	fn new(aut: &Nft, direction: BisimulationDirection, neighbours: &Neighbours) -> Self {
		let flagged = match direction {
			BisimulationDirection::Forward => &aut.aut.final_,
			BisimulationDirection::Backward => &aut.aut.initial,
		};
		let num_states = aut.num_states();
		// Bisimilar states have equal distances: a shortest path of one is matched by a path of the other. The
		// refinement would find the distances itself, but at the cost of a round per step.
		let mut block_of = vec![State::MAX; num_states];
		// The declared number of levels can be far above the number of states, so only levels below the latter get a
		// table entry. The rare higher levels go through a map.
		let direct_levels = aut.levels.num_levels.min(num_states);
		let mut seed = DistanceSeeding {
			block_of_level: vec![State::MAX; direct_levels], // Of the current distance.
			block_of_high_level: HashMap::new(),
			levels_at_distance: Vec::new(),
			direct_levels,
		};
		let mut block_size: Vec<usize> = Vec::new();
		let mut frontier: Vec<State> = flagged.iter().collect();
		let mut next_frontier: Vec<State> = Vec::new();
		for &state in &frontier {
			seed.add_state(aut, &mut block_of, &mut block_size, state);
		}
		while !frontier.is_empty() {
			seed.start_distance();
			next_frontier.clear();
			for &state in &frontier {
				for &next in neighbours.readers_of(state) {
					if block_of[next as usize] != State::MAX {
						continue;
					}
					seed.add_state(aut, &mut block_of, &mut block_size, next);
					next_frontier.push(next);
				}
			}
			std::mem::swap(&mut frontier, &mut next_frontier);
		}
		// The states with no path share the infinite distance.
		for state in 0..num_states as State {
			if block_of[state as usize] == State::MAX {
				seed.add_state(aut, &mut block_of, &mut block_size, state);
			}
		}
		Refinement {
			block_of,
			block_signature: vec![0..0; block_size.len()],
			block_size,
			block_signature_arena: Vec::new(),
			signatures: Vec::new(),
			hashed: Vec::new(),
			groups: Vec::new(),
			group_of: Vec::new(),
			new_block: Vec::new(),
		}
	}

	/// Recomputes the signatures of the `dirty` states and makes those of one block adjacent, sorted by hash.
	fn sign(&mut self, neighbours: &Neighbours, dirty: &[State]) {
		self.signatures.clear();
		self.hashed.clear();
		for &state in dirty {
			let block = self.block_of[state as usize];
			// A singleton block cannot split, and only its own split reads its signature.
			if self.block_size[block as usize] == 1 {
				continue;
			}
			let begin = self.signatures.len();
			for &(symbol, neighbour) in neighbours.edges_of(state) {
				self.signatures
					.push((symbol, self.block_of[neighbour as usize]));
			}
			self.signatures[begin..].sort_unstable();
			let mut end = begin;
			for read in begin..self.signatures.len() {
				if end == begin || self.signatures[end - 1] != self.signatures[read] {
					self.signatures[end] = self.signatures[read];
					end += 1;
				}
			}
			self.signatures.truncate(end);
			let mut hash = (end - begin) as u64;
			for &(symbol, block) in &self.signatures[begin..] {
				let packed = (u64::from(symbol) << 32) | u64::from(block);
				hash = crate::hash::hash_mix(
					hash.wrapping_add(0x9e37_79b9_7f4a_7c15)
						.wrapping_add(packed),
				);
			}
			self.hashed.push(Dirty {
				block,
				hash,
				state,
				signature: begin..end,
			});
		}
		self.hashed
			.sort_unstable_by_key(|entry| (entry.block, entry.hash));
	}

	/// The signature of the round's record at `index`.
	fn signature_of(&self, index: usize) -> &[(Symbol, State)] {
		&self.signatures[self.hashed[index].signature.clone()]
	}

	/// Makes the signature of the round's record at `index` the one of `block`.
	fn store_block_signature(&mut self, block: usize, index: usize) {
		let begin = self.block_signature_arena.len();
		self.block_signature_arena
			.extend_from_slice(&self.signatures[self.hashed[index].signature.clone()]);
		self.block_signature[block] = begin..self.block_signature_arena.len();
	}

	/// Groups the records of one block, at `run`, by their signatures.
	fn group_run(&mut self, run: Range<usize>) {
		self.groups.clear();
		self.group_of.clear();
		let start = run.start;
		for i in run {
			let mut group = self.groups.len();
			// Equal hashes are adjacent: search back over the groups of the same hash only.
			for candidate in (0..self.groups.len()).rev() {
				let first = start + self.groups[candidate].0;
				if self.hashed[first].hash != self.hashed[i].hash {
					break;
				}
				if self.signature_of(first) == self.signature_of(i) {
					group = candidate;
					break;
				}
			}
			if group == self.groups.len() {
				self.groups.push((i - start, 0));
			}
			self.groups[group].1 += 1;
			self.group_of.push(group);
		}
	}

	/// The group of `run` that keeps `block`: the one with the signature of the clean states, if any, or, without
	/// clean states, the largest one.
	fn keeper(&mut self, run: &Range<usize>, block: usize) -> Option<usize> {
		if run.len() < self.block_size[block] {
			let clean = &self.block_signature_arena[self.block_signature[block].clone()];
			return self
				.groups
				.iter()
				.position(|&(first, _)| self.signature_of(run.start + first) == clean);
		}
		let mut keeper = 0;
		for candidate in 1..self.groups.len() {
			if self.groups[candidate].1 > self.groups[keeper].1 {
				keeper = candidate;
			}
		}
		self.store_block_signature(block, run.start + self.groups[keeper].0);
		Some(keeper)
	}

	/// Splits the block of the records at `run` by their signatures and adds the readers of the moved states to
	/// `next_dirty`.
	fn split_run(
		&mut self,
		run: Range<usize>,
		neighbours: &Neighbours,
		next_dirty: &mut Vec<State>,
	) {
		let block = self.hashed[run.start].block;
		self.group_run(run.clone());
		let keeper = self.keeper(&run, block as usize);
		self.new_block.clear();
		for candidate in 0..self.groups.len() {
			if Some(candidate) == keeper {
				self.new_block.push(block);
				continue;
			}
			let created = self.block_size.len();
			self.new_block.push(created as State);
			self.block_size.push(0);
			self.block_signature.push(0..0);
			self.store_block_signature(created, run.start + self.groups[candidate].0);
		}
		for (entry, &group) in self.hashed[run].iter().zip(&self.group_of) {
			let target = self.new_block[group];
			if target == block {
				continue;
			}
			self.block_size[block as usize] -= 1;
			self.block_size[target as usize] += 1;
			self.block_of[entry.state as usize] = target;
			next_dirty.extend_from_slice(neighbours.readers_of(entry.state));
		}
	}

	/// The blocks, renumbered in the order of their smallest states.
	fn into_blocks(mut self) -> Blocks {
		let mut renumbered = vec![State::MAX; self.block_size.len()];
		let mut num_of_blocks = 0;
		for block in &mut self.block_of {
			let old = *block as usize;
			if renumbered[old] == State::MAX {
				renumbered[old] = num_of_blocks;
				num_of_blocks += 1;
			}
			*block = renumbered[old];
		}
		Blocks {
			block_of: self.block_of,
			num_of_blocks: num_of_blocks as usize,
		}
	}
}

/// libmata's NFT `coarsest_bisimulation`: the coarsest bisimulation in `direction` that keeps states on different
/// levels apart, refining signatures from the partition by level and by the distance to the final states (forward) or
/// from the initial states (backward).
///
/// Every round recomputes only the states one of whose neighbours moved to another block; a block keeps the states
/// with its old signature.
fn coarsest_bisimulation(aut: &Nft, direction: BisimulationDirection) -> Blocks {
	let num_states = aut.num_states();
	let neighbours = Neighbours::new(aut, direction);
	let mut refinement = Refinement::new(aut, direction, &neighbours);
	let mut dirty: Vec<State> = (0..num_states as State).collect();
	let mut is_dirty = vec![true; num_states];
	let mut next_dirty: Vec<State> = Vec::new();
	while !dirty.is_empty() {
		refinement.sign(&neighbours, &dirty);
		next_dirty.clear();
		let mut begin = 0;
		while begin < refinement.hashed.len() {
			let block = refinement.hashed[begin].block;
			let len = refinement.hashed[begin..]
				.iter()
				.take_while(|entry| entry.block == block)
				.count();
			refinement.split_run(begin..begin + len, &neighbours, &mut next_dirty);
			begin += len;
		}
		for &state in &dirty {
			is_dirty[state as usize] = false;
		}
		dirty.clear();
		for &state in &next_dirty {
			if !is_dirty[state as usize] {
				is_dirty[state as usize] = true;
				dirty.push(state);
			}
		}
	}
	refinement.into_blocks()
}

/// libmata's NFT `quotient_by_bisimulation`: the quotient of `aut` by its coarsest bisimulation `blocks`.
///
/// A block has the transitions of all its members. Forward bisimilar states have the same `(symbol, target block)`
/// pairs, so the first member of a block has them all; backward bisimilar ones need the union.
fn quotient_by_bisimulation(aut: &Nft, blocks: &Blocks, direction: BisimulationDirection) -> Nft {
	let num_states = aut.num_states();
	let mut result = Nft::with_states(0, aut.levels.num_levels);
	// Blocks are numbered by their smallest states, so the first member of each block comes in block order.
	for state in 0..num_states {
		if blocks.block_of[state] as usize == result.num_states() {
			result.add_state_with_level(aut.levels.levels[state]);
		}
	}
	let mut member_offsets = vec![0usize; blocks.num_of_blocks + 1];
	for state in 0..num_states {
		member_offsets[blocks.block_of[state] as usize + 1] += 1;
	}
	for block in 0..blocks.num_of_blocks {
		member_offsets[block + 1] += member_offsets[block];
	}
	let mut members = vec![0u32; num_states];
	let mut cursor = member_offsets.clone();
	for (state, &block) in blocks.block_of.iter().enumerate().take(num_states) {
		members[cursor[block as usize]] = state as State;
		cursor[block as usize] += 1;
	}

	let mut moves: Vec<(u32, u32)> = Vec::new();
	let mut targets: Vec<State> = Vec::new();
	for block in 0..blocks.num_of_blocks {
		let post = result.aut.delta.mutable_state_post(block as State);
		if direction == BisimulationDirection::Forward {
			// The representative's posts are already sorted by symbol; only mapped targets need deduplication.
			let representative = members[member_offsets[block]];
			for symbol_post in aut.aut.delta.state_post(representative).iter() {
				targets.clear();
				for &target in &symbol_post.targets {
					targets.push(blocks.block_of[target as usize]);
				}
				targets.sort_unstable();
				targets.dedup();
				post.push(SymbolPost {
					symbol: symbol_post.symbol,
					targets: SmallStateSet::from_sorted(&targets),
				});
			}
			continue;
		}
		moves.clear();
		for &member in &members[member_offsets[block]..member_offsets[block + 1]] {
			for symbol_post in aut.aut.delta.state_post(member).iter() {
				for &target in &symbol_post.targets {
					moves.push((symbol_post.symbol, blocks.block_of[target as usize]));
				}
			}
		}
		moves.sort_unstable();
		moves.dedup();
		let mut index = 0;
		while index < moves.len() {
			let symbol = moves[index].0;
			targets.clear();
			while index < moves.len() && moves[index].0 == symbol {
				targets.push(moves[index].1);
				index += 1;
			}
			post.push(SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(&targets),
			});
		}
	}
	for state in &aut.aut.initial {
		result.aut.initial.insert(blocks.block_of[state as usize]);
	}
	for state in &aut.aut.final_ {
		result.aut.final_.insert(blocks.block_of[state as usize]);
	}
	result
}

/// libmata's `mata::nft::reduce` with algorithm `"bisimulation"`: alternate forward and backward bisimulation
/// quotients until neither merges states. `max_directions == 2` (`"bisimulation-once"`, used by Full composition)
/// starts backward and runs one round of each.
///
/// # Panics
///
/// When a state has no level, or a level outside the declared number of levels.
#[must_use]
pub fn reduce_by_bisimulation(aut: &Nft, max_directions: usize) -> Nft {
	reduce_by_bisimulation_with_renaming(aut, max_directions).0
}

/// [`reduce_by_bisimulation`] with the reduced state of every state of `aut`, composed over the rounds.
///
/// # Panics
///
/// See [`reduce_by_bisimulation`].
#[must_use]
pub fn reduce_by_bisimulation_with_renaming(
	aut: &Nft,
	max_directions: usize,
) -> (Nft, StateRenaming) {
	let mut renaming: Vec<State> = (0..aut.num_states() as State).collect();
	let mut reduced: Option<Nft> = None;
	let mut current = aut;
	let mut direction = if max_directions == 2 {
		BisimulationDirection::Backward
	} else {
		BisimulationDirection::Forward
	};
	let mut num_of_stable_directions = 0;
	let mut directions = 0;
	while num_of_stable_directions < 2 && directions < max_directions {
		let blocks = coarsest_bisimulation(current, direction);
		if blocks.num_of_blocks == current.num_states() {
			num_of_stable_directions += 1;
		} else {
			let quotient = quotient_by_bisimulation(current, &blocks, direction);
			current = reduced.insert(quotient);
			for state in &mut renaming {
				*state = blocks.block_of[*state as usize];
			}
			num_of_stable_directions = 1;
		}
		direction = if direction == BisimulationDirection::Forward {
			BisimulationDirection::Backward
		} else {
			BisimulationDirection::Forward
		};
		directions += 1;
	}
	(
		reduced.unwrap_or_else(|| aut.clone()),
		StateRenaming::from_states(renaming.len(), renaming.into_iter()),
	)
}

#[cfg(test)]
mod tests {
	use super::{Nft, compute_relation, reduce, reduce_by_bisimulation};
	use crate::ops::simulation::SimulationRelation;
	use crate::{Level, State};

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

	/// The `max_directions` of libmata's `"bisimulation"` and `"bisimulation-once"`.
	const BISIMULATIONS: [usize; 2] = [usize::MAX, 2];

	#[test]
	#[should_panic(expected = "state 0 has level 3 outside the declared range")]
	fn bisimulation_rejects_a_level_outside_the_declared_range() {
		let mut nft = Nft::with_states(1, 2);
		nft.levels.levels[0] = 3;
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		let _ = reduce_by_bisimulation(&nft, 2);
	}

	#[test]
	#[should_panic(expected = "state 1 has no level")]
	fn bisimulation_rejects_a_state_without_a_level() {
		let mut nft = Nft::with_states(2, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.delta.add(0, 1, 1);
		nft.levels.levels.truncate(1);
		let _ = reduce_by_bisimulation(&nft, 2);
	}

	#[test]
	fn bisimulation_keeps_levels_above_the_number_of_states_apart() {
		const HIGH: Level = 99_999_998;
		// States 1 and 2 are bisimilar; state 3 differs from them only in its level.
		let mut nft = Nft::with_states(5, 100_000_000);
		for (state, level) in [(1, HIGH), (2, HIGH), (3, HIGH + 1)] {
			nft.levels.set(state, level);
			nft.aut.delta.add(0, 1, state);
			nft.aut.delta.add(state, 2, 4);
		}
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(4);
		for max_directions in BISIMULATIONS {
			let reduced = reduce_by_bisimulation(&nft, max_directions);
			assert_eq!(reduced.levels.levels, [0, HIGH, HIGH + 1, 0]);
		}
	}

	#[test]
	fn bisimulation_keeps_a_chain_through_many_levels() {
		const NUM_LEVELS: State = 10_000;
		let mut nft = Nft::with_states(NUM_LEVELS as usize + 1, NUM_LEVELS as usize);
		for state in 0..NUM_LEVELS {
			nft.levels.set(state, state);
			nft.aut.delta.add(state, 1, state + 1);
		}
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(NUM_LEVELS);
		assert_eq!(reduce_by_bisimulation(&nft, 2).levels, nft.levels);
	}

	#[test]
	fn bisimulation_merges_unreachable_and_useless_states() {
		// No path reaches states 2 and 3 or leaves them, so both have the infinite distance.
		let mut nft = Nft::with_states(4, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.delta.add(0, 1, 1);
		for max_directions in BISIMULATIONS {
			assert_eq!(reduce_by_bisimulation(&nft, max_directions).num_states(), 3);
		}
		assert_eq!(
			reduce_by_bisimulation(&Nft::with_states(0, 1), 2).num_states(),
			0
		);
	}
}
