//! Simlib's direct-simulation engine.

use std::collections::VecDeque;
use std::ops::{Index, IndexMut};

use super::counter::{CounterPool, SharedCounter};
use super::relation::{Cursor, SplittingRelation};
use super::remove_lists::RemoveLists;
use super::{BinaryRelation, ExplicitLts, Mask, NONE, PartitionRelation, SmartSet};

#[derive(Clone, Copy, Default)]
struct StateElem {
	block: u32,
	next: u32,
	prev: u32,
}

fn link(index: &mut [StateElem], lhs: usize, rhs: usize) {
	index[lhs].next = rhs as u32;
	index[rhs].prev = lhs as u32;
}

fn members(index: &[StateElem], head: usize) -> impl Iterator<Item = usize> + '_ {
	std::iter::successors(Some(head), move |&q| {
		let next = index[q].next as usize;
		(next != head).then_some(next)
	})
}

struct Block {
	head: usize,
	size: usize,
	remove: Vec<usize>,
	counter: SharedCounter,
	inset: SmartSet,
	tmp: Vec<usize>,
}

impl Block {
	fn empty(lts: &ExplicitLts, head: usize, size: usize) -> Self {
		Self {
			head,
			size,
			inset: SmartSet::with_range(lts.labels.len()),
			remove: vec![NONE; lts.labels.len()],
			counter: SharedCounter::default(),
			tmp: Vec::new(),
		}
	}

	fn new(
		lts: &ExplicitLts,
		index: &mut [StateElem],
		id: usize,
		head: usize,
		size: usize,
	) -> Self {
		let mut result = Self::empty(lts, head, size);
		let mut q = head;
		loop {
			for a in lts.incoming[q].iter() {
				result.inset.add(a);
			}
			index[q].block = id as u32;
			q = index[q].next as usize;
			if q == head {
				break;
			}
		}
		result
	}

	fn from_split(
		lts: &ExplicitLts,
		index: &mut [StateElem],
		id: usize,
		head: usize,
		size: usize,
		parent: &mut Self,
	) -> Self {
		let mut result = Self::empty(lts, head, size);
		let mut q = head;
		loop {
			for a in lts.incoming[q].iter() {
				parent.inset.remove(a);
				result.inset.add(a);
			}
			index[q].block = id as u32;
			q = index[q].next as usize;
			if q == head {
				break;
			}
		}
		result
	}

	/// Moves the marked states from this block's circular list to the new block's list.
	fn try_split(&mut self, index: &mut [StateElem]) -> Option<(usize, usize)> {
		if self.tmp.len() == self.size {
			self.tmp.clear();
			return None;
		}
		let last = self.tmp.pop().expect("marked state in a modified block");
		self.head = index[last].next as usize;
		link(index, index[last].prev as usize, index[last].next as usize);
		let mut elem = last;
		for &state in &self.tmp {
			self.head = index[state].next as usize;
			link(
				index,
				index[state].prev as usize,
				index[state].next as usize,
			);
			link(index, elem, state);
			elem = state;
		}
		link(index, elem, last);
		let size = self.tmp.len() + 1;
		self.tmp.clear();
		self.size -= size;
		Some((last, size))
	}
}

#[derive(Default)]
struct Blocks {
	items: Vec<Block>,
	len: usize,
}

impl Blocks {
	fn push(&mut self, block: Block) {
		self.items.push(block);
		self.len += 1;
	}

	fn pair(&mut self, lhs: usize, rhs: usize) -> (&mut Block, &Block) {
		let [lhs, rhs] = self
			.items
			.get_disjoint_mut([lhs, rhs])
			.expect("distinct blocks");
		(lhs, rhs)
	}
}

impl Index<usize> for Blocks {
	type Output = Block;

	fn index(&self, index: usize) -> &Block {
		&self.items[index]
	}
}

impl IndexMut<usize> for Blocks {
	fn index_mut(&mut self, index: usize) -> &mut Block {
		&mut self.items[index]
	}
}

pub(super) struct SimulationEngine<'a> {
	lts: &'a ExplicitLts,
	pool: CounterPool,
	lists: RemoveLists,
	blocks: Blocks,
	relation: SplittingRelation,
	index: Vec<StateElem>,
	queue: VecDeque<(usize, usize)>,
	key: Vec<usize>,
	label_map: Vec<(usize, usize)>,
	pre_mask: Mask,
	modified_mask: Mask,
	remove_mask: Mask,
	pre_list: Vec<usize>,
	removed_blocks: Vec<usize>,
	modified_blocks: Vec<usize>,
}

impl<'a> SimulationEngine<'a> {
	pub(super) fn new(
		lts: &'a ExplicitLts,
		partition: &[Vec<usize>],
		relation: &BinaryRelation,
	) -> Self {
		let pool = CounterPool::new(lts.states);
		let delta1 = lts.delta1();
		let mut key = vec![NONE; lts.labels.len() * lts.states];
		let mut label_map = Vec::with_capacity(lts.labels.len());
		let mut slot = 0;
		for (a, set) in delta1.iter().enumerate() {
			let row_size = pool.row_size();
			debug_assert!(set.len() > 0);
			label_map.push((slot / row_size, (slot + set.len() - 1) / row_size + 1));
			for q in set.iter() {
				key[a * lts.states + q] = pool.key_of(slot);
				slot += 1;
			}
		}
		let mut index = vec![StateElem::default(); lts.states];
		let mut blocks = Blocks::default();
		for (b, states) in partition.iter().enumerate() {
			let head = *states.last().expect("nonempty partition block");
			let mut prev = head;
			for &q in states {
				link(&mut index, prev, q);
				prev = q;
			}
			blocks.push(Block::new(lts, &mut index, b, head, states.len()));
		}
		let mut engine = Self {
			lts,
			pool,
			lists: RemoveLists::default(),
			blocks,
			index,
			key,
			label_map,
			relation: SplittingRelation::new(lts.states, &relation.build_index()),
			queue: VecDeque::new(),
			pre_mask: Mask::default(),
			modified_mask: Mask::default(),
			remove_mask: Mask::default(),
			pre_list: Vec::new(),
			removed_blocks: Vec::new(),
			modified_blocks: Vec::new(),
		};
		// Simlib first refines the partition by all labels with successors, then prunes the relation and
		// initializes counters and pending removals.
		for set in &delta1 {
			engine.fast_split(set);
		}
		engine.prune_relation(&delta1);
		engine.initialize_counters(&delta1);
		engine
	}

	fn mark_blocks(
		blocks: &mut Blocks,
		index: &[StateElem],
		mask: &mut Mask,
		modified: &mut Vec<usize>,
		remove: impl Iterator<Item = usize>,
	) {
		modified.clear();
		mask.grow(blocks.len);
		for q in remove {
			let b = index[q].block as usize;
			blocks[b].tmp.push(q);
			if !mask.get(b) {
				mask.set(b, true);
				modified.push(b);
			}
		}
		for &b in &*modified {
			mask.set(b, false);
		}
	}

	fn fast_split(&mut self, remove: &SmartSet) {
		Self::mark_blocks(
			&mut self.blocks,
			&self.index,
			&mut self.modified_mask,
			&mut self.modified_blocks,
			remove.iter(),
		);
		for &b in &self.modified_blocks {
			if let Some((head, size)) = self.blocks[b].try_split(&mut self.index) {
				let child = self.blocks.len;
				let block = Block::from_split(
					self.lts,
					&mut self.index,
					child,
					head,
					size,
					&mut self.blocks[b],
				);
				self.blocks.push(block);
				self.relation.split(b);
			}
		}
	}

	fn split(&mut self, remove: usize) {
		Self::mark_blocks(
			&mut self.blocks,
			&self.index,
			&mut self.modified_mask,
			&mut self.modified_blocks,
			self.lists.iter(remove),
		);
		for &b in &self.modified_blocks {
			let mut removed = b;
			if let Some((head, size)) = self.blocks[b].try_split(&mut self.index) {
				let child = self.blocks.len;
				let parent = &mut self.blocks[b];
				let mut block =
					Block::from_split(self.lts, &mut self.index, child, head, size, parent);
				self.relation.split(b);
				block.counter =
					parent
						.counter
						.copy_labels(&mut self.pool, &block.inset, &self.label_map);
				for a in block.inset.iter() {
					let list = parent.remove[a];
					if list != NONE {
						// Process the copy before the child can split again.
						self.queue.push_front((child, a));
						block.remove[a] = self.lists.share(list);
					}
				}
				self.blocks.push(block);
				removed = child;
			}
			self.remove_mask.set(removed, true);
			self.removed_blocks.push(removed);
		}
	}

	fn prune_relation(&mut self, delta1: &[SmartSet]) {
		let mut pre = vec![Vec::new(); self.blocks.len];
		let mut no_pre = vec![Mask::new(self.blocks.len); self.lts.labels.len()];
		for (b, labels) in pre.iter_mut().enumerate() {
			for q in members(&self.index, self.blocks[b].head) {
				for (a, set) in delta1.iter().enumerate() {
					if set.contains(q) {
						labels.push(a);
					} else {
						no_pre[a].set(b, true);
					}
				}
			}
		}
		for (b, labels) in pre.iter().enumerate() {
			for &a in labels {
				let mut cursor = Cursor::default();
				while let Some(col) = cursor.next(self.relation.row(b)) {
					if no_pre[a].get(col) {
						self.relation.erase_row(&cursor, b, col);
					}
				}
			}
		}
	}

	fn initialize_counters(&mut self, delta1: &[SmartSet]) {
		let mut unmatched = SmartSet::default();
		for b in 0..self.blocks.len {
			let row = self.relation.row(b);
			let mut related = Mask::new(self.blocks.len);
			let mut cursor = Cursor::default();
			while let Some(col) = cursor.next(row) {
				related.set(col, true);
			}
			let mut counter = SharedCounter::default();
			counter.resize(
				self.blocks[b]
					.inset
					.iter()
					.map(|a| self.label_map[a].1)
					.max()
					.unwrap_or(0),
			);
			// The inset is fixed during initialization. Updating the block's counters and remove entries
			// need not borrow its member list.
			let inset = std::mem::take(&mut self.blocks[b].inset);
			for a in inset.iter() {
				let label = &self.lts.labels[a];
				for q in delta1[a].iter() {
					let count = label.post[q]
						.iter()
						.filter(|&&r| related.get(self.index[r as usize].block as usize))
						.count();
					if count != 0 {
						counter.set(&mut self.pool, self.key[a * self.lts.states + q], count);
					}
				}
				unmatched.assign_flat(&delta1[a]);
				let mut cursor = Cursor::default();
				while let Some(col) = cursor.next(row) {
					for r in members(&self.index, self.blocks[col].head) {
						for &q in &label.pre[r] {
							unmatched.remove(q as usize);
						}
					}
				}
				if unmatched.len() != 0 {
					self.blocks[b].remove[a] = self.lists.initial(unmatched.iter().collect());
					self.queue.push_back((b, a));
				}
			}
			counter.init(&mut self.pool);
			self.blocks[b].counter = counter;
			self.blocks[b].inset = inset;
		}
	}

	fn build_pre(&mut self, block: usize, label: usize) {
		self.pre_mask.grow(self.blocks.len);
		self.pre_list.clear();
		for q in members(&self.index, self.blocks[block].head) {
			for &p in &self.lts.labels[label].pre[q] {
				let b = self.index[p as usize].block as usize;
				if !self.pre_mask.get(b) {
					self.pre_mask.set(b, true);
					self.pre_list.push(b);
				}
			}
		}
	}

	/// After erasing (b1, b2), decrement the counts in b1 of b2's predecessors.
	fn propagate_erase(&mut self, b1: usize, b2: usize) {
		let (source, target) = self.blocks.pair(b1, b2);
		let (small, large) = if source.inset.len() < target.inset.len() {
			(&source.inset, &target.inset)
		} else {
			(&target.inset, &source.inset)
		};
		for a in small.iter() {
			if !large.contains(a) {
				continue;
			}
			let keys = &self.key[a * self.lts.states..][..self.lts.states];
			let pre = &self.lts.labels[a].pre;
			let mut q = target.head;
			loop {
				for &p in &pre[q] {
					let p = p as usize;
					// SAFETY: every predecessor in the LTS is a state, and `keys` has one slot per state.
					let key = unsafe { *keys.get_unchecked(p) };
					if source.counter.decr(&mut self.pool, key) == 0
						&& self.lists.append(&mut source.remove[a], p)
					{
						self.queue.push_back((b1, a));
					}
				}
				q = self.index[q].next as usize;
				if q == target.head {
					break;
				}
			}
		}
	}

	fn process_remove(&mut self, block: usize, label: usize) {
		let remove = std::mem::replace(&mut self.blocks[block].remove[label], NONE);
		debug_assert_ne!(remove, NONE);
		self.removed_blocks.clear();
		self.remove_mask.grow(self.lts.states);
		self.build_pre(block, label);
		self.split(remove);
		self.lists.release(remove);

		let rows: usize = self
			.pre_list
			.iter()
			.map(|&b| self.relation.row_size(b))
			.sum();
		let columns: usize = self
			.removed_blocks
			.iter()
			.map(|&b| self.relation.column_size(b))
			.sum();
		if columns < rows {
			self.pre_mask.grow(self.blocks.len);
			for i in 0..self.removed_blocks.len() {
				let b2 = self.removed_blocks[i];
				let mut cursor = Cursor::default();
				while let Some(b1) = cursor.next(self.relation.column(b2)) {
					if self.pre_mask.get(b1) {
						self.relation.erase_column(&cursor, b1, b2);
						self.propagate_erase(b1, b2);
					}
				}
			}
		} else {
			for i in 0..self.pre_list.len() {
				let b1 = self.pre_list[i];
				let mut cursor = Cursor::default();
				while let Some(b2) = cursor.next(self.relation.row(b1)) {
					if self.remove_mask.get(b2) {
						self.relation.erase_row(&cursor, b1, b2);
						self.propagate_erase(b1, b2);
					}
				}
			}
		}
		for &b in &self.removed_blocks {
			self.remove_mask.set(b, false);
		}
		for &b in &self.pre_list {
			self.pre_mask.set(b, false);
		}
	}

	pub(super) fn run(&mut self) {
		while let Some((block, label)) = self.queue.pop_front() {
			self.process_remove(block, label);
		}
	}

	pub(super) fn binary_result(&self) -> BinaryRelation {
		let mut relation = BinaryRelation::new(self.lts.states);
		let blocks: Vec<Vec<usize>> = (0..self.blocks.len)
			.map(|b| members(&self.index, self.blocks[b].head).collect())
			.collect();
		for (b, row) in self.relation.rows().enumerate() {
			for col in row {
				for &r in &blocks[b] {
					for &s in &blocks[col] {
						relation.set(r, s);
					}
				}
			}
		}
		relation
	}

	pub(super) fn partition_result(&self) -> PartitionRelation {
		let mut block_of = vec![0; self.lts.states];
		for b in 0..self.blocks.len {
			for q in members(&self.index, self.blocks[b].head) {
				block_of[q] = b;
			}
		}
		let mut relation = PartitionRelation::new(block_of);
		for row in self.relation.rows() {
			relation.add_row(row);
		}
		relation
	}
}
