//! The reductions of the subset construction (libmata's `determinize_reduced()`): the automaton is trimmed,
//! restricted to one symbol per symbol class, and quotiented by its bisimulation (and, with the simulation,
//! by mutual simulation), and every macrostate is pruned of the states another of its states simulates.

use super::pruned::determinize_pruned;
use super::pruner::{Pruner, SimulationPruner};
use super::symbols::{SymbolClasses, for_each_symbol_post};
use super::{Chunk, SetBits, push_state, state_at, to_id, words_for};
use crate::hash::hash_mix;
use crate::ops::determinize::{DeterminizationReduction, determinize_classical_pruned};
use crate::ops::simulation::{
	SimulationRelation, bit_row_fw_direct_simulation, computes_bit_row_simulation,
	fw_direct_simulation,
};
use crate::{Nfa, SmallStateSet, State, SymbolPost};

const NO_STATE: State = State::MAX;

/// The useful states of `aut`, renumbered in increasing order, with the transitions between them.
fn useful_part(aut: &Nfa, useful: &[bool]) -> (Nfa, Vec<State>) {
	let mut renamed = vec![NO_STATE; aut.num_states()];
	let mut original: Vec<State> = Vec::new();
	// Number the useful states in increasing order.
	for (q, _) in useful
		.iter()
		.enumerate()
		.filter(|&(_, &is_useful)| is_useful)
	{
		renamed[q] = original.len() as State;
		original.push(q as State);
	}
	let mut result = Nfa::with_states(original.len());
	let mut targets: Vec<State> = Vec::new();
	// Copy the transitions between useful states.
	for (q, &original_q) in original.iter().enumerate() {
		let state_post = result.delta.mutable_state_post(q as State);
		for symbol_post in aut.delta.state_post(original_q).iter() {
			targets.clear();
			// (Increasing.)
			targets.extend(
				symbol_post
					.targets
					.iter()
					.map(|&target| renamed[target as usize])
					.filter(|&target| target != NO_STATE),
			);
			if !targets.is_empty() {
				state_post.push(SymbolPost {
					symbol: symbol_post.symbol,
					targets: SmallStateSet::from_sorted(&targets),
				});
			}
		}
	}
	for q in &aut.initial {
		if renamed[q as usize] != NO_STATE {
			result.initial.insert(renamed[q as usize]);
		}
	}
	for q in &aut.final_ {
		if renamed[q as usize] != NO_STATE {
			result.final_.insert(renamed[q as usize]);
		}
	}
	(result, original)
}

/// `aut` with only the transitions under the first symbol of each class (same bisimulation and simulation).
fn restrict_to_class_representatives(aut: &Nfa, classes: &SymbolClasses) -> Nfa {
	let mut restricted = Nfa::with_states(aut.num_states());
	restricted.initial = aut.initial.clone();
	restricted.final_ = aut.final_.clone();
	for q in 0..aut.num_states() as State {
		let restricted_post = restricted.delta.mutable_state_post(q);
		for_each_symbol_post(
			aut.delta.state_post(q),
			classes.symbols(),
			|symbol, targets| {
				if classes.members(classes.class_of(symbol))[0] == symbol {
					restricted_post.push(SymbolPost {
						symbol: classes.symbol(symbol),
						targets: SmallStateSet::from_sorted(targets),
					});
				}
			},
		);
	}
	restricted
}

/// `aut`, which has transitions only under the first symbol of each class, with them under every symbol of
/// the class.
fn expand_class_representatives(aut: &Nfa, classes: &SymbolClasses) -> Nfa {
	let mut expanded = Nfa::with_states(aut.num_states());
	expanded.initial = aut.initial.clone();
	expanded.final_ = aut.final_.clone();
	let symbols = classes.symbols();
	let mut symbol_posts: Vec<SymbolPost> = Vec::new();
	for q in 0..aut.num_states() as State {
		symbol_posts.clear();
		for symbol_post in aut.delta.state_post(q).iter() {
			let representative =
				symbols.partition_point(|&symbol| symbol < symbol_post.symbol) as u32;
			for &symbol in classes.members(classes.class_of(representative)) {
				symbol_posts.push(SymbolPost {
					symbol: classes.symbol(symbol),
					targets: symbol_post.targets.clone(),
				});
			}
		}
		symbol_posts.sort_unstable_by_key(|symbol_post| symbol_post.symbol);
		expanded
			.delta
			.mutable_state_post(q)
			.extend(symbol_posts.drain(..));
	}
	expanded
}

/// Partition of the states into blocks, numbered by their smallest states.
pub(in crate::ops) struct Blocks {
	pub(in crate::ops) block_of: Vec<State>,
	/// The smallest state of every block.
	pub(in crate::ops) first_state: Vec<State>,
}

/// The hash of a signature (libmata's `hash_range` of 64-bit values).
fn hash_signature(signature: &[u64]) -> u64 {
	signature.iter().fold(0xcbf2_9ce4_8422_2325, |acc, &value| {
		hash_mix(acc.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(value))
	})
}

/// The predecessors of every state, as offsets into one list (by target, sources increasing).
fn predecessors(aut: &Nfa) -> (Vec<usize>, Vec<State>) {
	let num_of_states = aut.num_states();
	let mut offsets = vec![0usize; num_of_states + 1];
	for post in aut.delta.posts() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				offsets[target as usize + 1] += 1;
			}
		}
	}
	for q in 0..num_of_states {
		offsets[q + 1] += offsets[q];
	}
	let mut cursor = offsets.clone();
	let mut sources = vec![0; offsets[num_of_states]];
	for (q, post) in aut.delta.posts().iter().enumerate() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				sources[cursor[target as usize]] = q as State;
				cursor[target as usize] += 1;
			}
		}
	}
	(offsets, sources)
}

/// The state of [`bisimulation`]'s refinement.
struct Refinement<'a> {
	aut: &'a Nfa,
	predecessor_offsets: Vec<usize>,
	predecessors: Vec<State>,
	block_of: Vec<State>,
	block_size: Vec<usize>,
	/// Invariant: clean states have the signature of their block.
	block_signature: Vec<Vec<u64>>,
	signature: Vec<Vec<u64>>,
	/// Of equal signatures in a block: (first index in the run, size).
	groups: Vec<(usize, usize)>,
	group_of: Vec<usize>,
	new_block: Vec<State>,
	next_dirty: Vec<State>,
	/// Per block: the last symbol post that added it (to add each block once).
	block_stamp: Vec<u64>,
	stamp: u64,
}

impl Refinement<'_> {
	/// Computes the signature of `q`: its (symbol, target block) pairs, each once, sorted by symbol post.
	fn compute_signature(&mut self, q: State) -> u64 {
		let state_signature = &mut self.signature[q as usize];
		state_signature.clear();
		for symbol_post in self.aut.delta.state_post(q).iter() {
			let first = state_signature.len();
			self.stamp += 1;
			for &target in &symbol_post.targets {
				let block = self.block_of[target as usize];
				if self.block_stamp[block as usize] == self.stamp {
					continue;
				}
				self.block_stamp[block as usize] = self.stamp;
				state_signature.push((u64::from(symbol_post.symbol) << 32) | u64::from(block));
			}
			state_signature[first..].sort_unstable();
		}
		hash_signature(state_signature)
	}

	/// Groups the states of `run` (dirty states of one block, equal hashes adjacent) by equal signatures.
	fn group(&mut self, run: &[(u64, State)]) {
		self.groups.clear();
		self.group_of.resize(run.len(), 0);
		for (i, &(hash, q)) in run.iter().enumerate() {
			let mut group = self.groups.len();
			for candidate in (0..self.groups.len()).rev() {
				let (first, _) = self.groups[candidate];
				if run[first].0 != hash {
					break;
				}
				if self.signature[run[first].1 as usize] == self.signature[q as usize] {
					group = candidate;
					break;
				}
			}
			if group == self.groups.len() {
				self.groups.push((i, 0));
			}
			self.groups[group].1 += 1;
			self.group_of[i] = group;
		}
	}

	/// Splits the block of the dirty states in `run` by their signatures.
	fn split_block(&mut self, run: &[(u64, State)]) {
		let block = self.block_of[run[0].1 as usize];
		self.group(run);
		let signature_of =
			|this: &Self, group: usize| -> usize { run[this.groups[group].0].1 as usize };
		// The group with the signature of the clean states keeps the block; without clean states, the largest
		// group.
		let mut keeper = self.groups.len();
		if run.len() < self.block_size[block as usize] {
			for candidate in 0..self.groups.len() {
				if self.signature[signature_of(self, candidate)]
					== self.block_signature[block as usize]
				{
					keeper = candidate;
				}
			}
		} else {
			keeper = 0;
			for candidate in 1..self.groups.len() {
				if self.groups[candidate].1 > self.groups[keeper].1 {
					keeper = candidate;
				}
			}
			self.block_signature[block as usize] =
				self.signature[signature_of(self, keeper)].clone();
		}
		self.new_block.clear();
		self.new_block.resize(self.groups.len(), block);
		// Every group but the keeper gets a new block.
		for candidate in 0..self.groups.len() {
			if candidate == keeper {
				continue;
			}
			self.new_block[candidate] = to_id(self.block_size.len());
			self.block_size.push(0);
			self.block_signature
				.push(self.signature[signature_of(self, candidate)].clone());
		}
		// Move the states to their new blocks; their predecessors become dirty.
		for (i, &(_, q)) in run.iter().enumerate() {
			let target_block = self.new_block[self.group_of[i]];
			if target_block == block {
				continue;
			}
			self.block_size[block as usize] -= 1;
			self.block_size[target_block as usize] += 1;
			self.block_of[q as usize] = target_block;
			let predecessors = &self.predecessors
				[self.predecessor_offsets[q as usize]..self.predecessor_offsets[q as usize + 1]];
			self.next_dirty.extend_from_slice(predecessors);
		}
	}
}

/// Coarsest forward bisimulation of `aut`, by refining signatures; each round recomputes only the states
/// whose successors moved. `None` once the signatures have read more than `max_work` transitions.
pub(in crate::ops) fn bisimulation(aut: &Nfa, max_work: usize) -> Option<Blocks> {
	let num_of_states = aut.num_states();
	let (predecessor_offsets, predecessors) = predecessors(aut);
	let mut block_of = vec![0; num_of_states];
	for q in &aut.final_ {
		block_of[q as usize] = 1;
	}
	let mut refinement = Refinement {
		aut,
		predecessor_offsets,
		predecessors,
		block_of,
		block_size: vec![num_of_states - aut.final_.len(), aut.final_.len()],
		block_signature: vec![Vec::new(); 2],
		signature: vec![Vec::new(); num_of_states],
		groups: Vec::new(),
		group_of: Vec::new(),
		new_block: Vec::new(),
		next_dirty: Vec::new(),
		block_stamp: vec![0; num_of_states + 2],
		stamp: 0,
	};
	let mut dirty: Vec<State> = (0..num_of_states as State).collect();
	let mut is_dirty = vec![true; num_of_states];
	// (hash of the signature, state) of the dirty states.
	let mut hashed: Vec<(u64, State)> = Vec::new();

	// Split the blocks of the dirty states until no state is dirty.
	let mut work = 0;
	while !dirty.is_empty() {
		hashed.clear();
		for &q in &dirty {
			work += aut
				.delta
				.state_post(q)
				.iter()
				.map(|post| post.targets.len())
				.sum::<usize>();
			hashed.push((refinement.compute_signature(q), q));
		}
		if work > max_work {
			return None;
		}
		// The dirty states of a block become adjacent, sorted by hash.
		hashed.sort_unstable_by_key(|&(hash, q)| (refinement.block_of[q as usize], hash));
		refinement.next_dirty.clear();
		// The runs are found before their blocks split (as libmata's lazy `chunk_by` finds each run before
		// splitting it, and a split moves only the states of its own run).
		let mut start = 0;
		while start < hashed.len() {
			let block = refinement.block_of[hashed[start].1 as usize];
			let end = start
				+ hashed[start..]
					.iter()
					.position(|&(_, q)| refinement.block_of[q as usize] != block)
					.unwrap_or(hashed.len() - start);
			refinement.split_block(&hashed[start..end]);
			start = end;
		}
		for &q in &dirty {
			is_dirty[q as usize] = false;
		}
		dirty.clear();
		for &q in &refinement.next_dirty {
			if !is_dirty[q as usize] {
				is_dirty[q as usize] = true;
				dirty.push(q);
			}
		}
	}

	// Number the blocks by their smallest states.
	let mut blocks = Blocks {
		block_of: vec![0; num_of_states],
		first_state: Vec::new(),
	};
	let mut renumbered = vec![NO_STATE; refinement.block_size.len()];
	for q in 0..num_of_states {
		let block = &mut renumbered[refinement.block_of[q] as usize];
		if *block == NO_STATE {
			*block = to_id(blocks.first_state.len());
			blocks.first_state.push(q as State);
		}
		blocks.block_of[q] = *block;
	}
	Some(blocks)
}

/// `aut` with each block merged into one state, which has the transitions of its first state.
fn block_automaton(aut: &Nfa, blocks: &Blocks) -> Nfa {
	let num_of_blocks = blocks.first_state.len();
	let mut result = Nfa::with_states(num_of_blocks);
	let mut targets: Vec<State> = Vec::new();
	for (block, &first_state) in blocks.first_state.iter().enumerate() {
		let post = result.delta.mutable_state_post(block as State);
		for symbol_post in aut.delta.state_post(first_state).iter() {
			targets.clear();
			targets.extend(
				symbol_post
					.targets
					.iter()
					.map(|&target| blocks.block_of[target as usize]),
			);
			targets.sort_unstable();
			targets.dedup();
			post.push(SymbolPost {
				symbol: symbol_post.symbol,
				targets: SmallStateSet::from_sorted(&targets),
			});
		}
	}
	for q in &aut.initial {
		result.initial.insert(blocks.block_of[q as usize]);
	}
	for q in &aut.final_ {
		result.final_.insert(blocks.block_of[q as usize]);
	}
	result
}

/// Per state `q` of an automaton: the states that simulate `q` (`q` included), in increasing order, as
/// offsets into one list.
struct Simulators {
	offsets: Vec<usize>,
	states: Vec<State>,
}

impl Simulators {
	fn with_capacity(num_of_states: usize, num_of_pairs: usize) -> Self {
		let mut offsets = Vec::with_capacity(num_of_states + 1);
		offsets.push(0);
		Simulators {
			offsets,
			states: Vec::with_capacity(num_of_pairs),
		}
	}

	/// Ends the simulators of the next state.
	fn end_state(&mut self) {
		self.offsets.push(self.states.len());
	}

	fn of(&self, q: State) -> &[State] {
		&self.states[self.offsets[q as usize]..self.offsets[q as usize + 1]]
	}
}

/// Simulators of the states of `aut` by the forward simulation (libmata's `compute_relation()` and
/// `build_index()`).
fn simulators(aut: &Nfa) -> Simulators {
	let num_of_states = aut.num_states();
	let mut simulators = Simulators::with_capacity(num_of_states, num_of_states);
	if computes_bit_row_simulation(aut) {
		// The rows are the same relation, read directly.
		let relation = bit_row_fw_direct_simulation(aut);
		let num_of_words = words_for(num_of_states);
		for row in relation.rows().chunks_exact(num_of_words) {
			for (word, &bits) in row.iter().enumerate() {
				simulators.states.extend(
					SetBits(bits)
						.map(|bit| state_at(word as u64, bit))
						.take_while(|&p| (p as usize) < num_of_states),
				);
			}
			simulators.end_state();
		}
		return simulators;
	}
	let relation = fw_direct_simulation(aut);
	for q in 0..num_of_states {
		simulators
			.states
			.extend((0..num_of_states as State).filter(|&p| relation.get(q, p as usize)));
		simulators.end_state();
	}
	simulators
}

/// The number of distinct symbols of the posts of `aut`, empty posts included (libmata's
/// `get_used_symbols().size()`).
fn num_of_used_symbols(aut: &Nfa) -> usize {
	let mut symbols: Vec<u32> = aut
		.delta
		.posts()
		.iter()
		.flat_map(|post| post.iter().map(|symbol_post| symbol_post.symbol))
		.collect();
	symbols.sort_unstable();
	symbols.dedup();
	symbols.len()
}

/// Simulators from universal states only (O(m)): they simulate every state. A state is universal if it is
/// final and has a universal successor under every symbol.
fn universal_simulators(aut: &Nfa) -> Simulators {
	let num_of_states = aut.num_states();
	let num_of_symbols = num_of_used_symbols(aut);
	let mut is_universal = vec![false; num_of_states];
	for q in &aut.final_ {
		is_universal[q as usize] = true;
	}
	let mut universal: Vec<State> = aut.final_.iter().collect();
	// Drop the candidates without a universal successor under some symbol, until none is dropped.
	let mut changed = true;
	while changed {
		changed = false;
		universal.retain(|&q| {
			let num_of_covered = aut
				.delta
				.state_post(q)
				.iter()
				.filter(|symbol_post| {
					symbol_post
						.targets
						.iter()
						.any(|&target| is_universal[target as usize])
				})
				.count();
			if num_of_covered == num_of_symbols {
				return true;
			}
			is_universal[q as usize] = false;
			changed = true;
			false
		});
	}
	universal.sort_unstable();

	// Each state is simulated by itself and by the first universal state; universal states are equivalent.
	let mut simulators =
		Simulators::with_capacity(num_of_states, 2 * num_of_states + universal.len());
	for q in 0..num_of_states as State {
		match universal.first() {
			None => simulators.states.push(q),
			Some(&first) if q == first => simulators.states.extend_from_slice(&universal),
			Some(&first) => {
				simulators.states.push(q.min(first));
				simulators.states.push(q.max(first));
			}
		}
		simulators.end_state();
	}
	simulators
}

/// Automaton reduced for [`determinize_reduced`], with its pruner.
pub(super) struct ReducedAutomaton {
	/// Transitions only under the first symbol of each class.
	pub(super) aut: Nfa,
	pub(super) classes: SymbolClasses,
	pub(super) pruner: SimulationPruner,
	/// Per reduced state, its representative's original ID; empty when no map was requested.
	original: Vec<State>,
}

/// Classes of blocks that simulate each other, numbered by their smallest blocks (heads): the class of every
/// block, and the heads.
fn mutual_simulation_classes(
	simulators: &Simulators,
	num_of_blocks: usize,
) -> (Vec<State>, Vec<State>) {
	let mut class_of = vec![NO_STATE; num_of_blocks];
	let mut heads: Vec<State> = Vec::new();
	for block in 0..num_of_blocks as State {
		if class_of[block as usize] != NO_STATE {
			continue;
		}
		class_of[block as usize] = to_id(heads.len());
		heads.push(block);
		for &other in simulators.of(block) {
			if other > block && simulators.of(other).binary_search(&block).is_ok() {
				class_of[other as usize] = class_of[block as usize];
			}
		}
	}
	(class_of, heads)
}

/// Reduces `aut` for [`determinize_reduced`]: trims it, keeps one symbol per class, merges bisimilar states
/// (and, with `Simulation`, states that simulate each other), and builds the pruner.
fn reduce_for_determinization<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	reduction: DeterminizationReduction,
) -> ReducedAutomaton {
	// The trimmed automaton (a copy only if some state is useless).
	let useful = aut.get_useful_states();
	let trimmed = (!useful.iter().all(|&is_useful| is_useful)).then(|| useful_part(aut, &useful));
	let trimmed_aut = trimmed.as_ref().map_or(aut, |(aut, _)| aut);

	let classes = SymbolClasses::new(&trimmed_aut.delta, true);
	let restricted = (!classes.all_singletons())
		.then(|| restrict_to_class_representatives(trimmed_aut, &classes));
	let compressed = restricted.as_ref().unwrap_or(trimmed_aut);
	let blocks = bisimulation(compressed, usize::MAX).expect("the work is not limited");
	let num_of_blocks = blocks.first_state.len();

	// Simulators of every block.
	let block_aut = block_automaton(compressed, &blocks);
	let simulators_of = if reduction == DeterminizationReduction::Simulation && num_of_blocks > 0 {
		simulators(&block_aut)
	} else {
		universal_simulators(&block_aut)
	};
	let (class_of, heads) = mutual_simulation_classes(&simulators_of, num_of_blocks);
	let num_of_classes = heads.len();

	// A class dominates another iff its head simulates the other head.
	let (class_of_block, head_of, simulators_of_block) = (&class_of, &heads, &simulators_of);
	let mut pruner = SimulationPruner::new(num_of_classes, move |class_id| {
		let (class_of, heads) = (class_of_block, head_of);
		simulators_of_block
			.of(heads[class_id as usize])
			.iter()
			.filter(move |&&block| {
				let block_class = class_of[block as usize];
				heads[block_class as usize] == block && block_class != class_id
			})
			.map(move |&block| class_of[block as usize])
	});

	// The quotient: each class gets the pruned transitions of the first state of its head.
	let mut result = Nfa::with_states(num_of_classes);
	let class_of_state = |q: State| class_of[blocks.block_of[q as usize] as usize];
	let mut original = if TRACK_SUBSETS {
		Vec::with_capacity(num_of_classes)
	} else {
		Vec::new()
	};
	let mut target_classes: Vec<State> = Vec::new();
	let mut targets: Vec<Chunk> = Vec::new();
	for (class_id, &head) in heads.iter().enumerate() {
		let representative = blocks.first_state[head as usize];
		if TRACK_SUBSETS {
			original.push(trimmed.as_ref().map_or(representative, |(_, states)| {
				states[representative as usize]
			}));
		}
		let post = result.delta.mutable_state_post(class_id as State);
		for symbol_post in compressed.delta.state_post(representative).iter() {
			target_classes.clear();
			target_classes.extend(
				symbol_post
					.targets
					.iter()
					.map(|&target| class_of_state(target)),
			);
			target_classes.sort_unstable();
			targets.clear();
			for &target_class in &target_classes {
				push_state(&mut targets, 0, target_class);
			}
			target_classes.clear();
			for chunk in pruner.prune(&targets) {
				target_classes.extend(SetBits(chunk.bits).map(|bit| state_at(chunk.word, bit)));
			}
			post.push(SymbolPost {
				symbol: symbol_post.symbol,
				targets: SmallStateSet::from_sorted(&target_classes),
			});
		}
	}
	for q in &compressed.initial {
		result.initial.insert(class_of_state(q));
	}
	for q in &compressed.final_ {
		result.final_.insert(class_of_state(q));
	}
	ReducedAutomaton {
		aut: result,
		classes,
		pruner,
		original,
	}
}

/// Scales the estimated cost of the simulation to macrostates (calibrated on nfa-bench).
const ADAPTIVE_BUDGET_FACTOR: f64 = 0.1;
const ADAPTIVE_MIN_BUDGET: usize = 1_000;
/// Keeps the budget in the range of `usize` when it has 32 bits.
const ADAPTIVE_MAX_BUDGET: f64 = 1e9;
const NO_LIMIT: usize = usize::MAX;

/// `n` as the nearest `f64` (exact below 2^53), as libmata's `static_cast<double>`.
fn to_f64(n: usize) -> f64 {
	let n = n as u64;
	f64::from((n >> 32) as u32) * 4_294_967_296.0 + f64::from(n as u32)
}

/// Determinizes `aut` with `reduction` by `construct(reduced, max_macrostates)`, which gives up after more
/// than `max_macrostates` macrostates.
fn determinize_reduced<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	reduction: DeterminizationReduction,
	construct: impl Fn(&mut ReducedAutomaton, usize) -> Option<(Nfa, Vec<Vec<State>>)>,
) -> (Nfa, Vec<Vec<State>>) {
	let run = |reduced: &mut ReducedAutomaton, limit| {
		let (dfa, mut subsets) = construct(reduced, limit)?;
		for state in subsets.iter_mut().flatten() {
			*state = reduced.original[*state as usize];
		}
		Some((dfa, subsets))
	};
	if reduction != DeterminizationReduction::Adaptive {
		let mut reduced = reduce_for_determinization::<TRACK_SUBSETS>(aut, reduction);
		return run(&mut reduced, NO_LIMIT).expect("no limit");
	}
	// Like ski rental: use the cheap reduction until it has cost about as much as the simulation.
	let mut cheap =
		reduce_for_determinization::<TRACK_SUBSETS>(aut, DeterminizationReduction::Bisimulation);
	// The budget in macrostates: about what the simulation would cost.
	let num_of_states = to_f64(cheap.aut.num_states());
	let num_of_transitions = to_f64(cheap.aut.delta.num_transitions());
	let simulation_cost =
		num_of_transitions * num_of_transitions.sqrt() + num_of_states * num_of_states;
	// At least 1: the reduction of an empty language has no states and no symbol classes.
	let macrostate_cost =
		to_f64(cheap.classes.num_of_classes() + words_for(cheap.aut.num_states())).max(1.0);
	let scaled_cost =
		(ADAPTIVE_BUDGET_FACTOR * simulation_cost / macrostate_cost).min(ADAPTIVE_MAX_BUDGET);
	// Truncated, as libmata's `static_cast<size_t>`.
	let budget =
		usize::try_from(scaled_cost as i64).expect("a non-negative cost") + ADAPTIVE_MIN_BUDGET;
	if let Some(result) = run(&mut cheap, budget) {
		return result;
	}
	let mut reduced =
		reduce_for_determinization::<TRACK_SUBSETS>(aut, DeterminizationReduction::Simulation);
	run(&mut reduced, NO_LIMIT).expect("no limit")
}

/// libmata's `determinize_four_russians(aut, {block_size, reduction})` with a reduction.
pub(in crate::ops) fn determinize_reduced_four_russians<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	reduction: DeterminizationReduction,
	block_size: u32,
) -> (Nfa, Vec<Vec<State>>) {
	// The construction writes the transitions for all symbols of a class.
	determinize_reduced::<TRACK_SUBSETS>(aut, reduction, |reduced, max_macrostates| {
		determinize_pruned::<TRACK_SUBSETS>(
			&reduced.aut,
			&reduced.classes,
			&mut reduced.pruner,
			block_size,
			max_macrostates,
		)
	})
}

/// libmata's `determinize_classical(aut, nullptr, std::nullopt, nullptr, reduction)` with a reduction.
pub(in crate::ops) fn determinize_reduced_classically<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	reduction: DeterminizationReduction,
) -> (Nfa, Vec<Vec<State>>) {
	determinize_reduced::<TRACK_SUBSETS>(aut, reduction, |reduced, max_macrostates| {
		let expanded = (!reduced.classes.all_singletons())
			.then(|| expand_class_representatives(&reduced.aut, &reduced.classes));
		let aut = expanded.as_ref().unwrap_or(&reduced.aut);
		let pruner = &mut reduced.pruner;
		let any_dominated = !pruner.prunes_nothing();
		determinize_classical_pruned::<TRACK_SUBSETS>(
			aut,
			|macrostate| {
				if any_dominated {
					pruner.prune_set(macrostate);
				}
			},
			max_macrostates,
		)
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::determinize::{determinize_classical, determinize_classical_reduced};
	use crate::ops::four_russians::tests::{isomorphic, random_nfa};
	use crate::ops::four_russians::{FourRussiansOptions, determinize_four_russians_with};
	use crate::ops::inclusion::are_equivalent;

	const REDUCTIONS: [DeterminizationReduction; 3] = [
		DeterminizationReduction::Bisimulation,
		DeterminizationReduction::Simulation,
		DeterminizationReduction::Adaptive,
	];

	#[test]
	fn subset_maps_retain_original_state_ids_after_trimming_and_merging() {
		use crate::ops::determinize::{DeterminizationAlgorithm, determinize_with_subset_map};

		let mut aut = Nfa::with_states(7);
		aut.initial.insert(2);
		aut.final_.insert(4);
		aut.final_.insert(5);
		aut.add_transition(2, 1, 4);
		aut.add_transition(2, 1, 5);
		aut.add_transition(2, 2, 1);
		for algorithm in [
			DeterminizationAlgorithm::Classical,
			DeterminizationAlgorithm::FourRussians,
		] {
			for reduction in REDUCTIONS {
				let (dfa, subsets) =
					determinize_with_subset_map(&aut, algorithm, reduction, Some(&[1]));
				assert_eq!(subsets, [vec![2], vec![4]]);
				assert!(dfa.is_in_lang(&[1], false));
				assert!(!dfa.is_in_lang(&[2], false));
				let (dfa, subsets) =
					determinize_with_subset_map(&aut, algorithm, reduction, Some(&[]));
				assert_eq!(subsets, [Vec::<State>::new()]);
				assert!(dfa.is_lang_empty());
			}
		}
	}

	#[test]
	fn reduced_dfas_keep_the_language() {
		for (num_states, num_symbols, num_transitions, seed) in [
			(12, 2, 30, 1),
			(40, 3, 90, 7),
			(64, 5, 200, 11),
			(150, 2, 330, 3),
			(300, 40, 1200, 5),
		] {
			let aut = random_nfa(num_states, num_symbols, num_transitions, seed);
			let dfa = determinize_classical(&aut);
			for reduction in REDUCTIONS {
				let classical = determinize_classical_reduced(&aut, reduction);
				assert!(classical.is_deterministic(), "seed {seed}, {reduction:?}");
				assert!(
					classical.num_states() <= dfa.num_states(),
					"seed {seed}, {reduction:?}"
				);
				assert!(
					are_equivalent(&classical, &dfa),
					"seed {seed}, {reduction:?}"
				);
				for block_size in [0, 1, 64] {
					let four_russians = determinize_four_russians_with(
						&aut,
						&FourRussiansOptions {
							block_size,
							reduction,
						},
					);
					// The same DFA up to the numbering, as libmata documents.
					assert!(
						isomorphic(&four_russians, &classical),
						"seed {seed}, {reduction:?}"
					);
				}
			}
		}
	}

	#[test]
	fn simulation_prunes_simulated_states() {
		// 1 accepts a*, 2 only the empty word: 1 simulates 2, so {1, 2} is pruned to {1}.
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.final_.insert(2);
		aut.add_transition(0, 0, 1);
		aut.add_transition(0, 0, 2);
		aut.add_transition(1, 0, 1);
		let unreduced = determinize_classical(&aut);
		assert_eq!(unreduced.num_states(), 3);
		let reduced = determinize_classical_reduced(&aut, DeterminizationReduction::Simulation);
		assert_eq!(reduced.num_states(), 2);
		assert!(are_equivalent(&reduced, &unreduced));
	}

	#[test]
	fn bisimulation_is_the_coarsest() {
		// 1 and 2 loop to each other over a, and are both final: bisimilar.
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.final_.insert(2);
		aut.add_transition(0, 0, 1);
		aut.add_transition(1, 0, 2);
		aut.add_transition(2, 0, 1);
		assert!(bisimulation(&aut, 2).is_none());
		let blocks = bisimulation(&aut, usize::MAX).unwrap();
		assert_eq!(blocks.block_of, [0, 1, 1]);
		assert_eq!(blocks.first_state, [0, 1]);
	}

	#[test]
	fn empty_language_gives_one_state() {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.add_transition(0, 0, 1);
		for reduction in REDUCTIONS {
			let result = determinize_four_russians_with(
				&aut,
				&FourRussiansOptions {
					block_size: 0,
					reduction,
				},
			);
			assert_eq!(result.num_states(), 1, "{reduction:?}");
			assert!(result.final_.is_empty() && result.delta.is_empty());
		}
	}
}
