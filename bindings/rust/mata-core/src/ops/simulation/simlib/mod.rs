//! Forward direct simulation through simlib's explicit LTS and partition-refinement engine.

mod counter;
mod engine;
mod relation;
mod remove_lists;
mod smart_set;

use counter::CounterPool;
use relation::Mask;
pub use relation::{BinaryRelation, PartitionRelation};
use smart_set::SmartSet;

use std::ops::Index;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use crate::hash::hash_mix;
use crate::{Level, Nfa, State, Symbol};

const NONE: usize = usize::MAX;

struct StateLists<T> {
	starts: Vec<usize>,
	values: Vec<T>,
}

impl<T> StateLists<T> {
	fn from_vecs(lists: Vec<Vec<State>>, map: impl FnMut(State) -> T) -> Self {
		let mut starts = Vec::with_capacity(lists.len() + 1);
		starts.push(0);
		for list in &lists {
			starts.push(starts.last().expect("a zero offset") + list.len());
		}
		let mut values = Vec::with_capacity(*starts.last().expect("a zero offset"));
		values.extend(lists.into_iter().flatten().map(map));
		Self { starts, values }
	}
}

impl<T> Index<usize> for StateLists<T> {
	type Output = [T];

	fn index(&self, index: usize) -> &[T] {
		// SAFETY: labels have one start offset per LTS state plus a sentinel, and callers index by an LTS state.
		unsafe {
			let start = *self.starts.get_unchecked(index);
			let end = *self.starts.get_unchecked(index + 1);
			self.values.get_unchecked(start..end)
		}
	}
}

#[derive(Default)]
struct LabelBuilder {
	post: Vec<Vec<State>>,
	pre: Vec<Vec<State>>,
}

#[derive(Clone, Copy)]
struct Predecessor {
	state: State,
	counter_key: u32,
}

struct Label {
	post: StateLists<State>,
	pre: StateLists<Predecessor>,
	first_counter_slot: usize,
}

/// The transition lists indexed by label and state, and the incoming labels of each state.
struct ExplicitLts {
	labels: Vec<Label>,
	incoming: Vec<SmartSet>,
	states: usize,
}

impl ExplicitLts {
	fn new(aut: &Nfa) -> Self {
		let mut labels: Vec<LabelBuilder> = Vec::new();
		let mut symbols: HashTable<(Symbol, usize)> = HashTable::new();
		let states = aut.num_states();
		for edge in aut.delta.transitions() {
			// Simlib numbers labels by first occurrence, in the flattened transition order.
			let index = match symbols.entry(
				hash_mix(u64::from(edge.symbol)),
				|&(s, _)| s == edge.symbol,
				|&(s, _)| hash_mix(u64::from(s)),
			) {
				Entry::Occupied(entry) => entry.get().1,
				Entry::Vacant(entry) => {
					let index = labels.len();
					entry.insert((edge.symbol, index));
					labels.push(LabelBuilder::default());
					index
				}
			};
			let LabelBuilder { post, pre } = &mut labels[index];
			let (source, target) = (edge.source as usize, edge.target as usize);
			if post.len() <= source {
				post.resize_with(source + 1, Vec::new);
			}
			if pre.len() <= target {
				pre.resize_with(target + 1, Vec::new);
			}
			post[source].push(edge.target);
			pre[target].push(edge.source);
		}
		let mut incoming: Vec<_> = (0..states)
			.map(|_| SmartSet::with_range(labels.len()))
			.collect();
		let pool = CounterPool::new(states);
		let mut keys = vec![0; states];
		let mut slot = 0;
		let labels = labels
			.into_iter()
			.enumerate()
			.map(|(a, mut label)| {
				label.post.resize_with(states, Vec::new);
				label.pre.resize_with(states, Vec::new);
				let first_counter_slot = slot;
				// Use the same state order as delta1, including when a label spans counter rows.
				for (q, post) in label.post.iter().enumerate() {
					if !post.is_empty() {
						keys[q] = u32::try_from(pool.key_of(slot))
							.expect("simulation counter key exceeds 32 bits");
						slot += 1;
					}
				}
				for (labels, pre) in incoming.iter_mut().zip(&label.pre) {
					labels.init(a, pre.len());
				}
				Label {
					post: StateLists::from_vecs(label.post, std::convert::identity),
					pre: StateLists::from_vecs(label.pre, |state| Predecessor {
						state,
						counter_key: keys[state as usize],
					}),
					first_counter_slot,
				}
			})
			.collect();
		Self {
			labels,
			incoming,
			states,
		}
	}

	fn delta1(&self) -> Vec<SmartSet> {
		self.labels
			.iter()
			.map(|label| {
				let mut set = SmartSet::with_range(self.states);
				for q in 0..self.states {
					set.init(q, label.post[q].len());
				}
				set
			})
			.collect()
	}
}

/// The initial partition is nonfinal/final. Only a final block cannot be simulated by a nonfinal one.
fn initial_relation(aut: &Nfa) -> (Vec<Vec<usize>>, BinaryRelation) {
	let (mut nonfinal, mut final_) = (Vec::new(), Vec::new());
	for q in 0..aut.num_states() {
		if aut.final_.contains(q as State) {
			final_.push(q);
		} else {
			nonfinal.push(q);
		}
	}
	let mut blocks = Vec::new();
	if !nonfinal.is_empty() {
		blocks.push(nonfinal);
	}
	if !final_.is_empty() {
		blocks.push(final_);
	}
	let mut relation = BinaryRelation::new(blocks.len());
	for b in 0..blocks.len() {
		relation.set(b, b);
	}
	if blocks.len() == 2 {
		relation.set(0, 1);
	}
	(blocks, relation)
}

/// Forward direct simulation in `algorithms::compute_relation` form, using bit rows where they are expected to win.
#[must_use]
pub fn fw_direct_simulation(aut: &Nfa) -> BinaryRelation {
	if super::computes_bit_row_simulation(aut) {
		let relation = super::bit_row_fw_direct_simulation(aut);
		return BinaryRelation::from_bit_rows(aut.num_states(), relation.rows());
	}
	let lts = ExplicitLts::new(aut);
	let (partition, relation) = initial_relation(aut);
	if lts.states == 0 {
		return BinaryRelation::new(0);
	}
	let mut engine = engine::SimulationEngine::new(&lts, &partition, &relation);
	engine.run();
	engine.binary_result()
}

/// libmata's `algorithms::compute_partition_relation` for forward direct simulation.
#[must_use]
pub fn fw_direct_block_simulation(aut: &Nfa) -> PartitionRelation {
	let lts = ExplicitLts::new(aut);
	let (partition, relation) = initial_relation(aut);
	if lts.states == 0 {
		return PartitionRelation::new(Vec::new());
	}
	let mut engine = engine::SimulationEngine::new(&lts, &partition, &relation);
	engine.run();
	engine.partition_result()
}

/// libmata's `compute_fw_direct_simulation<PartitionRelation>` for a transducer whose states have `levels`: the
/// initial partition is by (level, finality), its blocks numbered in the order of their first states, and a block
/// may be simulated only by a block on its level that is final if it is.
///
/// # Panics
///
/// When `levels` is shorter than the states.
pub(super) fn fw_direct_block_simulation_by_levels(
	aut: &Nfa,
	levels: &[Level],
) -> PartitionRelation {
	let lts = ExplicitLts::new(aut);
	if lts.states == 0 {
		return PartitionRelation::new(Vec::new());
	}
	let (partition, relation) = initial_relation_by_levels(aut, levels);
	let mut engine = engine::SimulationEngine::new(&lts, &partition, &relation);
	engine.run();
	engine.partition_result()
}

pub(super) fn fw_direct_simulation_by_levels(aut: &Nfa, levels: &[Level]) -> BinaryRelation {
	if aut.num_states() == 0 {
		return BinaryRelation::new(0);
	}
	// Sparse NFT inputs can still need repeated refinement of large, dense simulator rows.
	if aut.num_states() <= super::bit_row::MAX_STATES {
		let relation = super::bit_row_fw_direct_simulation_with_levels(aut, levels);
		return BinaryRelation::from_bit_rows(aut.num_states(), relation.rows());
	}
	let lts = ExplicitLts::new(aut);
	let (partition, relation) = initial_relation_by_levels(aut, levels);
	let mut engine = engine::SimulationEngine::new(&lts, &partition, &relation);
	engine.run();
	engine.binary_result()
}

fn initial_relation_by_levels(aut: &Nfa, levels: &[Level]) -> (Vec<Vec<usize>>, BinaryRelation) {
	// One block per occupied (level, final) pair; the engine rejects empty blocks.
	let mut block_of = std::collections::BTreeMap::new();
	let mut partition: Vec<Vec<usize>> = Vec::new();
	for (q, &level) in levels[..aut.num_states()].iter().enumerate() {
		let key = (level, aut.final_.contains(q as State));
		let block = *block_of.entry(key).or_insert_with(|| {
			partition.push(Vec::new());
			partition.len() - 1
		});
		partition[block].push(q);
	}
	let mut relation = BinaryRelation::new(partition.len());
	for (&(level, is_final), &block) in &block_of {
		relation.set(block, block);
		if !is_final && let Some(&final_block) = block_of.get(&(level, true)) {
			relation.set(block, final_block);
		}
	}
	(partition, relation)
}
