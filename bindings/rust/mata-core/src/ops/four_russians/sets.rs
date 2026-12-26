//! The table of sets of states (macrostates), and the buffer of the transitions of the DFA.

use super::symbols::SymbolClasses;
use super::{Chunk, ClassId, GOLDEN, NO_ID, NO_STATE, sort_cost, to_id};
use crate::hash::hash_mix;
use crate::{Delta, State, Symbol, SymbolPost};

/// libmata's `mata::utils::HASH_SEED` (64-bit).
const HASH_SEED: u64 = 0xcbf2_9ce4_8422_2325;

/// A slot of [`StateSetTable`]: an id and its hash, so that most probes need not read the sets.
#[derive(Clone, Copy)]
struct Slot {
	/// `NO_ID` if the slot is empty.
	id: u32,
	hash: u32,
}

/// Sets of states, numbered in the order they are added.
///
/// Stored in one vector and found through a hash table of their ids, for speed.
pub(super) struct StateSetTable {
	chunks: Vec<Chunk>,
	/// Set `i` is `chunks[offsets[i]..offsets[i + 1]]`.
	offsets: Vec<usize>,
	/// A power of two.
	table: Vec<Slot>,
}

impl StateSetTable {
	const INITIAL_SLOTS: usize = 64;
	const EMPTY_SLOT: Slot = Slot { id: NO_ID, hash: 0 };

	pub(super) fn new() -> Self {
		StateSetTable {
			chunks: Vec::new(),
			offsets: vec![0],
			table: vec![Self::EMPTY_SLOT; Self::INITIAL_SLOTS],
		}
	}

	#[inline]
	pub(super) fn size(&self) -> usize {
		self.offsets.len() - 1
	}

	/// Memory of the hash table, in bytes.
	pub(super) fn table_bytes(&self) -> usize {
		self.table.len() * size_of::<Slot>()
	}

	/// The set `id`.
	#[inline]
	pub(super) fn chunks(&self, id: usize) -> &[Chunk] {
		&self.chunks[self.offsets[id]..self.offsets[id + 1]]
	}

	pub(super) fn reserve(&mut self, num_of_sets: usize, num_of_chunks: usize) {
		self.chunks.reserve(num_of_chunks);
		self.offsets.reserve(num_of_sets);
		if 2 * num_of_sets > self.table.len() {
			self.rehash((2 * num_of_sets).next_power_of_two());
		}
	}

	/// Hash of `states`. It also prefetches its slot.
	// The prefetching body that uses `self` exists only on x86_64; keep the lint there.
	#[cfg_attr(not(target_arch = "x86_64"), allow(clippy::unused_self))]
	#[inline]
	pub(super) fn key_of(&self, states: &[Chunk]) -> u32 {
		// Hash the states, in two independent chains of multiplications for speed.
		let mut bits_hash = (states.len() as u64).wrapping_mul(GOLDEN);
		let mut words_hash = HASH_SEED;
		for chunk in states {
			bits_hash = (bits_hash.rotate_left(23) ^ chunk.bits).wrapping_mul(GOLDEN);
			words_hash = (words_hash.rotate_left(23) ^ chunk.word).wrapping_mul(GOLDEN);
		}
		let hash = hash_mix(bits_hash ^ words_hash.rotate_left(32)) as u32;

		// The slot is likely a cache miss: fetch it now, so the miss overlaps with the work before its lookup.
		#[cfg(target_arch = "x86_64")]
		{
			use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
			let slot = self
				.table
				.as_ptr()
				.wrapping_add(hash as usize & (self.table.len() - 1));
			// SAFETY: a prefetch is only a hint; it does not fault even on an invalid address.
			unsafe { _mm_prefetch::<_MM_HINT_T0>(slot.cast()) };
		}
		hash
	}

	/// Id of `states` of hash `hash` (by [`StateSetTable::key_of`]), and whether it is new.
	#[inline]
	pub(super) fn find_or_insert(&mut self, states: &[Chunk], hash: u32) -> (u32, bool) {
		let slot_mask = self.table.len() - 1;
		let mut slot = hash as usize & slot_mask;
		// Linear probing, until the set or an empty slot.
		loop {
			let found = self.table[slot];
			if found.id == NO_ID {
				break;
			}
			if found.hash == hash && self.chunks(found.id as usize) == states {
				return (found.id, false);
			}
			slot = (slot + 1) & slot_mask;
		}

		let id = to_id(self.size());
		self.chunks.extend_from_slice(states);
		self.offsets.push(self.chunks.len());
		self.table[slot] = Slot { id, hash };
		if 2 * self.size() > self.table.len() {
			self.rehash(2 * self.table.len());
		}
		(id, true)
	}

	fn rehash(&mut self, num_of_slots: usize) {
		let old_table = std::mem::replace(&mut self.table, vec![Self::EMPTY_SLOT; num_of_slots]);
		let slot_mask = num_of_slots - 1;
		for entry in old_table {
			if entry.id == NO_ID {
				continue;
			}
			let mut slot = entry.hash as usize & slot_mask;
			while self.table[slot].id != NO_ID {
				slot = (slot + 1) & slot_mask;
			}
			self.table[slot] = entry;
		}
	}
}

/// Transitions of one state, collected by class and written to a [`Delta`] by symbol.
pub(super) struct TransitionBuffer {
	pending: Vec<(ClassId, State)>,
	/// Scratch of `append_expanded()`.
	expanded: Vec<(Symbol, State)>,
	/// Scratch of `append_expanded()`; `NO_STATE`: no transition.
	target_of_class: Vec<State>,
}

impl TransitionBuffer {
	pub(super) fn new(classes: &SymbolClasses) -> Self {
		TransitionBuffer {
			pending: Vec::new(),
			expanded: Vec::new(),
			target_of_class: vec![NO_STATE; classes.num_of_classes()],
		}
	}

	/// Adds a transition under `class_id` (classes in increasing order).
	#[inline]
	pub(super) fn push(&mut self, class_id: ClassId, target: State) {
		self.pending.push((class_id, target));
	}

	/// Appends the collected transitions of `source` to `delta`, and empties the buffer.
	pub(super) fn flush(&mut self, delta: &mut Delta, source: State, classes: &SymbolClasses) {
		if self.pending.is_empty() {
			return;
		}
		let state_post = delta.mutable_state_post(source);
		if classes.all_singletons() {
			// Class i is the symbol with index i.
			state_post.reserve(self.pending.len());
			state_post.extend(
				self.pending.iter().map(|&(class_id, target)| {
					SymbolPost::single(classes.symbol(class_id), target)
				}),
			);
		} else {
			self.append_expanded(state_post, classes);
		}
		self.pending.clear();
	}

	/// Appends the transitions, expanded to symbols, in symbol order: by a sort or by a scan of all symbols,
	/// whichever is cheaper.
	fn append_expanded(&mut self, state_post: &mut Vec<SymbolPost>, classes: &SymbolClasses) {
		let num_of_expanded: usize = self
			.pending
			.iter()
			.map(|&(class_id, _)| classes.members(class_id).len())
			.sum();
		state_post.reserve(num_of_expanded);

		if sort_cost(num_of_expanded) <= classes.num_of_symbols() {
			self.expanded.clear();
			// Expand every class to its symbols, then sort by symbol.
			for &(class_id, target) in &self.pending {
				self.expanded.extend(
					classes
						.members(class_id)
						.iter()
						.map(|&index| (classes.symbol(index), target)),
				);
			}
			self.expanded.sort_unstable();
			state_post.extend(
				self.expanded
					.iter()
					.map(|&(symbol, target)| SymbolPost::single(symbol, target)),
			);
			return;
		}

		// Mark the target of each class, take the symbols in order, then clear the marks.
		for &(class_id, target) in &self.pending {
			self.target_of_class[class_id as usize] = target;
		}
		for (index, &symbol) in classes.symbols().iter().enumerate() {
			let target = self.target_of_class[classes.class_of(index as u32) as usize];
			if target != NO_STATE {
				state_post.push(SymbolPost::single(symbol, target));
			}
		}
		for &(class_id, _) in &self.pending {
			self.target_of_class[class_id as usize] = NO_STATE;
		}
	}
}
