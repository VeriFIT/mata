//! Simulation reduction: libmata's default `mata::nfa::reduce` (algorithm "simulation", direction forward), with
//! its parts `algorithms::reduce_simulation`, `algorithms::identical_successor_classes`, the quotient by a
//! simulation, and the forward direct simulation on bit rows or through simlib.

mod bit_row;
mod simlib;

use bit_row::bit_row_fw_direct_simulation_with_levels;
pub use bit_row::{BitRowRelation, bit_row_fw_direct_simulation, computes_bit_row_simulation};
use hashbrown::HashTable;
pub use simlib::{
	BinaryRelation, PartitionRelation, fw_direct_block_simulation, fw_direct_simulation,
};

pub(crate) fn fw_direct_simulation_by_levels(aut: &Nfa, levels: &[Level]) -> BinaryRelation {
	simlib::fw_direct_simulation_by_levels(aut, levels)
}

use crate::ops::four_russians::bisimulation;
use crate::ops::minimize::{has_one_target_posts, quotient_by_bisimulation};
use crate::{Level, Nfa, SmallStateSet, State, StatePost, SymbolPost};

/// A simulation relation: `get(p, q)` is whether `q` simulates `p`.
pub trait SimulationRelation {
	/// Whether `q` simulates `p`.
	fn get(&self, p: usize, q: usize) -> bool;
}

/// The mapping from original states to reduced states.
#[derive(Debug)]
pub struct StateRenaming(HashTable<(State, State)>);

impl StateRenaming {
	fn hash(state: State) -> u64 {
		crate::hash::hash_mix(u64::from(state))
	}

	pub(crate) fn from_states(size: usize, reduced: impl Iterator<Item = State>) -> Self {
		let mut map = HashTable::with_capacity(size);
		for (q, target) in reduced.enumerate() {
			let q = q as State;
			map.insert_unique(Self::hash(q), (q, target), |&(s, _)| Self::hash(s));
		}
		Self(map)
	}

	/// The reduced state of `q`, if it was in the original automaton.
	#[must_use]
	pub fn get(&self, q: State) -> Option<State> {
		self.0
			.find(Self::hash(q), |&(s, _)| s == q)
			.map(|&(_, r)| r)
	}

	pub(crate) fn compose(&self, class_of: &[State]) -> Self {
		Self::from_states(
			class_of.len(),
			class_of
				.iter()
				.map(|&class| self.get(class).expect("merged state")),
		)
	}
}

/// libmata's `mata::nfa::reduce(aut)` with the default parameters: the quotient of `aut` by its forward direct
/// simulation, without the transitions subsumed by simulation.
#[must_use]
pub fn reduce(aut: &Nfa) -> Nfa {
	reduce_simulation(aut).0
}

/// Quotient by forward bisimulation, keeping transitions that only simulation would subsume.
pub(crate) fn reduce_bisimulation(mut aut: Nfa) -> Nfa {
	let num_states = aut.num_states();
	if num_states == 0 {
		return aut;
	}
	let class_of = identical_successor_classes(&aut, num_states);
	let num_classes = class_of.iter().max().map_or(0, |&max| max as usize + 1);
	if num_classes < num_states {
		aut = merge_classes(&aut, &class_of, num_classes);
	}
	let blocks = bisimulation(&aut, usize::MAX).expect("the work is not limited");
	let num_blocks = blocks.first_state.len();
	if num_blocks == aut.num_states() {
		aut
	} else {
		merge_classes(&aut, &blocks.block_of, num_blocks)
	}
}

/// Automata whose simulation costs fewer state-transition pairs are reduced without bisimulation first. libmata
/// starts at 2^20, where the bisimulation still costs more than it saves here.
const MIN_BISIMULATION_COST: usize = 1 << 24;
/// Bisimulation is skipped once one symbol post in this many has several targets: it merges little beyond
/// identical successors there, while it pays off on mostly deterministic automata.
const MIN_POSTS_PER_NONDETERMINISTIC_POST: usize = 20;
/// Transitions per transition and state that bisimulation may read before it gives up.
const BISIMULATION_WORK_FACTOR: usize = 8;

/// libmata's `algorithms::reduce_simulation` in the forward direction: the reduced automaton and the reduced
/// state of every state of `aut`.
#[must_use]
pub fn reduce_simulation(aut: &Nfa) -> (Nfa, StateRenaming) {
	// The simulation costs the product of the numbers of states and transitions, so the classes of states with
	//  identical successors, often half of an automaton built by a union or a loop, are merged first.
	let num_states = aut.num_states();
	let class_of = identical_successor_classes(aut, num_states);
	let num_classes = class_of.iter().max().map_or(0, |&max| max as usize + 1);
	if num_classes == num_states {
		return reduce_by_simulation(aut);
	}
	reduce_merged(aut, &class_of, num_classes, reduce_by_simulation)
}

/// `reduce` of the quotient of `aut` by `class_of`, classes of simulation equivalent states numbered by their
/// smallest states: the quotient by the simulation of the merged automaton is the quotient of `aut` itself, with
/// the same numbering.
fn reduce_merged(
	aut: &Nfa,
	class_of: &[State],
	num_classes: usize,
	reduce: impl FnOnce(&Nfa) -> (Nfa, StateRenaming),
) -> (Nfa, StateRenaming) {
	let (result, merged_renaming) = reduce(&merge_classes(aut, class_of, num_classes));
	(result, merged_renaming.compose(class_of))
}

/// The quotient of `aut` by `class_of`, whose classes are numbered by their smallest states.
fn merge_classes(aut: &Nfa, class_of: &[State], num_classes: usize) -> Nfa {
	let mut merged = Nfa::with_states(num_classes);
	let mut is_built = vec![false; num_classes];
	let mut targets: Vec<State> = Vec::new();
	for (q, &merged_q) in class_of.iter().enumerate() {
		if aut.initial.contains(q as State) {
			merged.initial.insert(merged_q);
		}
		if is_built[merged_q as usize] {
			continue;
		}
		is_built[merged_q as usize] = true;
		if aut.final_.contains(q as State) {
			merged.final_.insert(merged_q);
		}
		let post = aut.delta.state_post(q as State);
		let merged_post = merged.delta.mutable_state_post(merged_q);
		for symbol_post in post.iter() {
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
	merged
}

/// The quotient by the simulation, computed by the cheapest of libmata's methods for `aut`.
fn reduce_by_simulation(aut: &Nfa) -> (Nfa, StateRenaming) {
	// Hopcroft's refinement gives the same quotient when every symbol post has one target.
	if has_one_target_posts(aut) {
		return with_renaming(quotient_by_bisimulation(aut));
	}
	// Bisimilar states are simulation equivalent, and the coarsest bisimulation also merges states whose
	//  successors differ up to bisimilar targets, in a few rounds on mostly deterministic automata, such as
	//  unions of regular expressions, whose simulation costs far more.
	let num_states = aut.num_states();
	let num_transitions = aut.delta.num_transitions();
	if num_states.saturating_mul(num_transitions) >= MIN_BISIMULATION_COST {
		let mut num_posts = 0;
		let mut num_nondeterministic_posts = 0;
		for symbol_post in aut.delta.posts().iter().flat_map(|post| post.iter()) {
			num_posts += 1;
			num_nondeterministic_posts += usize::from(symbol_post.targets.len() > 1);
		}
		if num_nondeterministic_posts * MIN_POSTS_PER_NONDETERMINISTIC_POST < num_posts
			&& let Some(blocks) = bisimulation(
				aut,
				BISIMULATION_WORK_FACTOR * (num_transitions + num_states),
			)
			&& blocks.first_state.len() < num_states
		{
			return reduce_merged(aut, &blocks.block_of, blocks.first_state.len(), simulate);
		}
	}
	simulate(aut)
}

/// The quotient by the simulation relation, computed on bit rows or through simlib.
fn simulate(aut: &Nfa) -> (Nfa, StateRenaming) {
	with_renaming(if computes_bit_row_simulation(aut) {
		let relation = bit_row_fw_direct_simulation(aut);
		let quot_proj = relation.symmetric_quotient_projection();
		quotient_by(aut, &relation, &quot_proj)
	} else {
		let relation = simlib::fw_direct_block_simulation(aut);
		let quot_proj = relation.symmetric_quotient_projection();
		quotient_by(aut, &relation, &quot_proj)
	})
}

fn with_renaming((result, reduced): (Nfa, Vec<State>)) -> (Nfa, StateRenaming) {
	// libmata fills the hash map even when its caller did not request a renaming.
	let renaming = StateRenaming::from_states(reduced.len(), reduced.into_iter());
	(result, renaming)
}

/// libmata's `quotient_by` with all states kept: the classes of `quot_proj` (each state's class as the smallest
/// state of the class) numbered in the order of their smallest states, each with the transitions of its smallest
/// state, of which the targets simulated by another target are dropped.
pub fn quotient_by<R: SimulationRelation>(
	aut: &Nfa,
	relation: &R,
	quot_proj: &[usize],
) -> (Nfa, Vec<State>) {
	const NONE: State = State::MAX;
	let num_states = aut.num_states();
	// The representative of each class, indexed by the class's smallest state.
	let mut representative = vec![NONE; num_states];
	// The reduced state of each state.
	let mut reduced = vec![NONE; num_states];

	let mut result = Nfa::new();
	for q in 0..num_states {
		let q_repr = &mut representative[quot_proj[q]];
		if *q_repr == NONE {
			*q_repr = q as State;
			reduced[q] = result.add_state();
		} else {
			reduced[q] = reduced[*q_repr as usize];
		}
	}

	for q in 0..num_states {
		let q_class_state = reduced[q];
		if aut.initial.contains(q as State) {
			result.initial.insert(q_class_state);
		}
		if representative[quot_proj[q]] != q as State {
			continue;
		}
		let q_post = aut.delta.state_post(q as State);
		let q_class_post = result.delta.mutable_state_post(q_class_state);
		q_class_post.reserve(q_post.len());
		for q_trans in q_post.iter() {
			let mut representatives_of_states_to = SmallStateSet::new();
			for &s in &q_trans.targets {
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
		if aut.final_.contains(q as State) {
			result.final_.insert(q_class_state);
		}
	}
	(result, reduced)
}

/// One step of the hash of a signature in [`identical_successor_classes`]: one multiply per value.
#[inline]
fn hash_step(accum: u64, value: u64) -> u64 {
	(accum ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

/// libmata's `HASH_SEED`.
const HASH_SEED: u64 = 0xcbf2_9ce4_8422_2325;

/// libmata's `algorithms::identical_successor_classes` (without levels): the coarsest classes of states that are
/// all final or all not and whose state posts are equal up to the classes of their targets, numbered in the
/// order of their smallest states. `num_states` is the number of states to classify.
#[must_use]
pub fn identical_successor_classes(aut: &Nfa, num_states: usize) -> Vec<State> {
	identical_successor_classes_with_levels(aut, num_states, &[])
}

/// [`identical_successor_classes`] for a transducer whose states have `levels` (libmata's
/// `algorithms::identical_successor_classes(aut, num_of_states, levels)`): the states of a class also share their
/// level. A state past `levels` is on level 0.
#[must_use]
#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
pub fn identical_successor_classes_with_levels(
	aut: &Nfa,
	num_states: usize,
	levels: &[Level],
) -> Vec<State> {
	use crate::hash::hash_mix;
	const NO_STATE: State = State::MAX;

	let posts = aut.delta.posts();
	let post_of = |q: State| -> &StatePost { aut.delta.state_post(q) };
	let level_of = |q: State| -> Level { levels.get(q as usize).copied().unwrap_or(0) };
	let mut class_of: Vec<State> = vec![0; num_states];

	// In the first round every state is its own class, so the state posts themselves are compared.
	let first_hash = |q: State| -> u64 {
		let mut accum = hash_step(
			hash_step(HASH_SEED, u64::from(aut.final_.contains(q))),
			u64::from(level_of(q)),
		);
		for symbol_post in post_of(q).iter() {
			accum = hash_step(accum, u64::from(symbol_post.symbol));
			for &target in &symbol_post.targets {
				accum = hash_step(accum, u64::from(target));
			}
		}
		hash_mix(accum)
	};
	let num_classes = {
		let mut first_of_class: HashTable<State> = HashTable::with_capacity(num_states);
		let mut num_classes: usize = 0;
		for q in 0..num_states as State {
			let hash = first_hash(q);
			let entry = first_of_class.entry(
				hash,
				|&other| {
					aut.final_.contains(q) == aut.final_.contains(other)
						&& level_of(q) == level_of(other)
						&& post_of(q) == post_of(other)
				},
				|&other| first_hash(other),
			);
			match entry {
				hashbrown::hash_table::Entry::Occupied(first) => {
					class_of[q as usize] = class_of[*first.get() as usize];
				}
				hashbrown::hash_table::Entry::Vacant(vacant) => {
					vacant.insert(q);
					class_of[q as usize] = num_classes as State;
					num_classes += 1;
				}
			}
		}
		num_classes
	};
	if num_classes == num_states {
		return class_of;
	}

	// Later merges come from a worklist; a class is absorbed into the larger one.
	let mut pred_begin = vec![0usize; num_states + 1];
	for post in posts.iter().take(num_states) {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				pred_begin[target as usize + 1] += 1;
			}
		}
	}
	for i in 1..=num_states {
		pred_begin[i] += pred_begin[i - 1];
	}
	let mut preds: Vec<State> = vec![0; pred_begin[num_states]];
	{
		let mut pred_end = pred_begin[..num_states].to_vec();
		for (q, post) in posts.iter().enumerate().take(num_states) {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					preds[pred_end[target as usize]] = q as State;
					pred_end[target as usize] += 1;
				}
			}
		}
	}

	// The states of each class are linked through next_member.
	let mut next_member = vec![NO_STATE; num_states];
	let mut first_member = vec![NO_STATE; num_classes];
	let mut last_member: Vec<State> = vec![0; num_classes];
	let mut class_size = vec![0usize; num_classes];
	for (q, &class) in class_of.iter().enumerate() {
		let cls = class as usize;
		if first_member[cls] == NO_STATE {
			first_member[cls] = q as State;
		} else {
			next_member[last_member[cls] as usize] = q as State;
		}
		last_member[cls] = q as State;
		class_size[cls] += 1;
	}

	// The signature of a class: the finality, the level, then for each symbol post the symbol, the number of
	//  target classes and the sorted target classes.
	let mut signature: Vec<Vec<State>> = vec![Vec::new(); num_classes];
	let mut targets: Vec<State> = Vec::new();
	let signature_hash = |sig: &[State]| -> u64 {
		let mut accum = HASH_SEED;
		for &value in sig {
			accum = hash_step(accum, u64::from(value));
		}
		hash_mix(accum)
	};
	let mut class_of_signature: HashTable<State> = HashTable::with_capacity(num_classes);

	let mut is_hashed = vec![false; num_classes];
	let mut is_queued = vec![true; num_classes];
	let mut worklist: Vec<State> = (0..num_classes as State).collect();
	while let Some(cls) = worklist.pop() {
		let cls_index = cls as usize;
		is_queued[cls_index] = false;
		if class_size[cls_index] == 0 {
			continue; // Absorbed.
		}
		if is_hashed[cls_index] {
			let hash = signature_hash(&signature[cls_index]);
			if let Ok(entry) = class_of_signature.find_entry(hash, |&other| other == cls) {
				entry.remove();
			}
		}
		// Computes the signature of `cls`.
		{
			let mut sig = std::mem::take(&mut signature[cls_index]);
			sig.clear();
			let q = first_member[cls_index];
			sig.push(State::from(aut.final_.contains(q)));
			sig.push(level_of(q));
			for symbol_post in post_of(q).iter() {
				targets.clear();
				targets.extend(
					symbol_post
						.targets
						.iter()
						.map(|&target| class_of[target as usize]),
				);
				targets.sort_unstable();
				targets.dedup();
				sig.push(symbol_post.symbol);
				sig.push(targets.len() as State);
				sig.extend_from_slice(&targets);
			}
			signature[cls_index] = sig;
		}
		let hash = signature_hash(&signature[cls_index]);
		let found = class_of_signature
			.find(hash, |&other| {
				signature[other as usize] == signature[cls_index]
			})
			.copied();
		let Some(same_signature) = found else {
			class_of_signature.insert_unique(hash, cls, |&other| {
				signature_hash(&signature[other as usize])
			});
			is_hashed[cls_index] = true;
			continue;
		};

		let (mut kept, mut absorbed) = (same_signature, cls);
		if class_size[absorbed as usize] > class_size[kept as usize] {
			std::mem::swap(&mut kept, &mut absorbed);
			// The kept class replaces the absorbed one in the table, under the same signature.
			if let Ok(entry) = class_of_signature.find_entry(hash, |&other| other == absorbed) {
				entry.remove();
			}
			class_of_signature.insert_unique(hash, kept, |&other| {
				signature_hash(&signature[other as usize])
			});
		}
		let (kept_index, absorbed_index) = (kept as usize, absorbed as usize);
		is_hashed[kept_index] = true;
		is_hashed[absorbed_index] = false;
		signature[absorbed_index] = Vec::new();
		let mut q = first_member[absorbed_index];
		while q != NO_STATE {
			class_of[q as usize] = kept;
			q = next_member[q as usize];
		}
		// Relabel first, so that a predecessor inside the absorbed class queues the kept one.
		let mut q = first_member[absorbed_index];
		while q != NO_STATE {
			for &pred in &preds[pred_begin[q as usize]..pred_begin[q as usize + 1]] {
				let pred_class = class_of[pred as usize] as usize;
				if !is_queued[pred_class] {
					is_queued[pred_class] = true;
					worklist.push(pred_class as State);
				}
			}
			q = next_member[q as usize];
		}
		next_member[last_member[kept_index] as usize] = first_member[absorbed_index];
		last_member[kept_index] = last_member[absorbed_index];
		class_size[kept_index] += class_size[absorbed_index];
		class_size[absorbed_index] = 0;
	}

	// Renumber the classes in the order of their smallest states.
	let mut number_of: Vec<State> = vec![NO_STATE; num_classes];
	let mut next_number: State = 0;
	for class in &mut class_of {
		let number = &mut number_of[*class as usize];
		if *number == NO_STATE {
			*number = next_number;
			next_number += 1;
		}
		*class = *number;
	}
	class_of
}

/// The quotient of a transducer `aut` with state `levels` by its forward direct simulation, in which a state is
/// simulated only by states on its level, final ones only by final ones (libmata's NFT `reduce_size_by_simulation`
/// without the levels of the result): bit rows where they are expected to win, simlib otherwise. Also the reduced
/// state of every state.
///
/// # Panics
///
/// When `levels` is shorter than the states.
#[must_use]
pub(crate) fn quotient_by_level_simulation(aut: &Nfa, levels: &[Level]) -> (Nfa, Vec<State>) {
	if computes_bit_row_simulation(aut) {
		let relation = bit_row_fw_direct_simulation_with_levels(aut, levels);
		let quot_proj = relation.symmetric_quotient_projection();
		quotient_by(aut, &relation, &quot_proj)
	} else {
		let relation = simlib::fw_direct_block_simulation_by_levels(aut, levels);
		let quot_proj = relation.symmetric_quotient_projection();
		quotient_by(aut, &relation, &quot_proj)
	}
}

#[cfg(test)]
mod tests;
