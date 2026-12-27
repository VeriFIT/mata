//! The table of posts of block patterns: posts of sets of states under every symbol class.

use std::cmp::Ordering;

use super::numbering::StateNumbering;
use super::symbols::{SymbolClasses, for_each_symbol_post};
use super::{
	Chunk, ClassId, GOLDEN, NO_ID, WORD_BITS, push_state, sort_cost, state_at, to_id, words_for,
};
use crate::{Delta, State};

/// Largest automatic block size.
const MAX_AUTO_BLOCK_SIZE: u32 = 32;

/// Block size after `num_of_sets` sets: the largest power of two `b <= MAX_AUTO_BLOCK_SIZE` with
/// `b * 2^b <= num_of_sets`.
pub(super) fn auto_block_size(num_of_sets: u64) -> u32 {
	let mut block_size = 1;
	while block_size < MAX_AUTO_BLOCK_SIZE
		&& (u64::from(2 * block_size) << (2 * block_size)) <= num_of_sets
	{
		block_size *= 2;
	}
	block_size
}

/// Calls `f` on every block pattern of `chunk`.
#[inline]
pub(super) fn for_each_block_pattern(chunk: Chunk, block_size: u32, mut f: impl FnMut(Chunk)) {
	let block_mask = if block_size == WORD_BITS {
		!0u64
	} else {
		(1u64 << block_size) - 1
	};
	let mut bits = chunk.bits;
	while bits != 0 {
		// The block starts at the lowest remaining state, rounded down to the block size.
		let block_start = bits.trailing_zeros() & !(block_size - 1);
		let pattern_bits = bits & (block_mask << block_start);
		bits ^= pattern_bits;
		f(Chunk {
			bits: pattern_bits,
			word: chunk.word,
		});
	}
}

type EntryId = u32;

/// Targets under one class: a slice of the chunk pool.
#[derive(Clone, Copy)]
struct TargetList {
	class_id: ClassId,
	num_of_chunks: u32,
	first_chunk: usize,
}

/// Post of a set of states under all classes: target lists sorted by class (a slice of the list pool).
#[derive(Clone, Copy)]
struct Entry {
	first_list: usize,
	num_of_lists: usize,
}

/// Limits of the dense union, which ORs all classes at once into a (class x word) matrix.
const MAX_DENSE_WORDS: usize = 16;
const MAX_DENSE_CELLS: usize = 1 << 14;

fn fits_dense_union(num_of_classes: usize, num_of_words: usize) -> bool {
	num_of_words <= MAX_DENSE_WORDS && num_of_classes * num_of_words <= MAX_DENSE_CELLS
}

/// Non-zero cell of the dense matrix that an entry sets (`index = class * words + word`).
#[derive(Clone, Copy)]
struct Cell {
	bits: u64,
	index: u32,
}

/// Cells of an entry: a slice of the cell pool.
#[derive(Clone, Copy)]
struct CellRun {
	first_cell: usize,
	num_of_cells: usize,
}

/// `first_cell` of an entry without cells.
const NOT_FLAT: usize = usize::MAX;

/// A slot of [`PatternMemo`].
#[derive(Clone, Copy)]
struct PatternSlot {
	pattern: Chunk,
	/// `NO_ID` if the slot is empty.
	value: u32,
}

/// Hash map from block patterns to entry ids.
#[derive(Default)]
struct PatternMemo {
	/// A power of two.
	slots: Vec<PatternSlot>,
	/// The number of slots - 1.
	slot_mask: usize,
	/// 64 - log2(the number of slots).
	slot_shift: u32,
	size: usize,
}

impl PatternMemo {
	const INITIAL_SLOTS: usize = 64;
	const EMPTY_SLOT: PatternSlot = PatternSlot {
		pattern: Chunk { bits: 0, word: 0 },
		value: NO_ID,
	};

	/// Entry id of `pattern`, or `NO_ID` if there is none.
	#[inline]
	fn find(&self, pattern: Chunk) -> u32 {
		if self.slots.is_empty() {
			return NO_ID;
		}
		let mut i = self.home_slot(pattern);
		loop {
			let slot = self.slots[i];
			if slot.value == NO_ID {
				return NO_ID;
			}
			if slot.pattern == pattern {
				return slot.value;
			}
			i = (i + 1) & self.slot_mask;
		}
	}

	/// Adds `pattern`, which is not in the map yet.
	fn insert(&mut self, pattern: Chunk, value: u32) {
		if self.slots.is_empty() {
			self.resize(Self::INITIAL_SLOTS); // Allocated on first use.
		} else if 2 * (self.size + 1) > self.slots.len() {
			self.resize(2 * self.slots.len());
		}
		let mut i = self.home_slot(pattern);
		while self.slots[i].value != NO_ID {
			i = (i + 1) & self.slot_mask;
		}
		self.slots[i] = PatternSlot { pattern, value };
		self.size += 1;
	}

	#[inline]
	fn home_slot(&self, pattern: Chunk) -> usize {
		((pattern.word.wrapping_mul(GOLDEN) ^ pattern.bits).wrapping_mul(GOLDEN) >> self.slot_shift)
			as usize
	}

	fn resize(&mut self, num_of_slots: usize) {
		let old_slots = std::mem::replace(&mut self.slots, vec![Self::EMPTY_SLOT; num_of_slots]);
		self.slot_mask = num_of_slots - 1;
		self.slot_shift = (self.slot_mask as u64).leading_zeros(); // The hash has 64 bits.
		self.size = 0;
		for slot in old_slots {
			if slot.value != NO_ID {
				self.insert(slot.pattern, slot.value);
			}
		}
	}
}

/// Entries (posts under all classes) of single states and of block patterns.
///
/// The entry of a pattern is built from the entries of its two halves when the pattern first occurs.
/// Entries never change, so they share target lists. For the dense union, entries are also kept flat for
/// better locality.
struct EntryTable {
	/// Of a set of states.
	num_of_words: usize,
	flatten: bool,
	/// Scratch for `build_state_entry()`.
	numbered_targets: Vec<State>,
	chunk_pool: Vec<Chunk>,
	list_pool: Vec<TargetList>,
	entries: Vec<Entry>,
	/// Cells of the flat entries.
	cell_pool: Vec<Cell>,
	/// Per entry: its cells.
	cell_runs: Vec<CellRun>,
	/// Per state: its entry, or `NO_ID`.
	state_entry: Vec<EntryId>,
	memo: PatternMemo,
	/// Per class: 1 + the last state that added its list.
	class_stamp: Vec<State>,
}

/// What building an entry reads: the relation, its classes, and the numbering of its states (or `None`: the
/// states of the relation).
pub(super) struct Source<'a> {
	pub(super) delta: &'a Delta,
	pub(super) classes: &'a SymbolClasses,
	pub(super) numbering: Option<&'a mut StateNumbering>,
}

impl EntryTable {
	/// Memory limit of the cells: at most this many cells per list and chunk, plus `MIN_CELL_POOL`.
	const MAX_CELLS_PER_POOL_ITEM: usize = 2;
	const MIN_CELL_POOL: usize = 1 << 12;

	fn new(num_of_classes: usize, num_of_states: usize) -> Self {
		let num_of_words = words_for(num_of_states);
		EntryTable {
			num_of_words,
			flatten: fits_dense_union(num_of_classes, num_of_words),
			numbered_targets: Vec::new(),
			chunk_pool: Vec::new(),
			list_pool: Vec::new(),
			entries: Vec::new(),
			cell_pool: Vec::new(),
			cell_runs: Vec::new(),
			state_entry: vec![NO_ID; num_of_states],
			memo: PatternMemo::default(),
			class_stamp: vec![0; num_of_classes],
		}
	}

	#[inline]
	fn lists(&self, id: EntryId) -> &[TargetList] {
		let entry = self.entries[id as usize];
		&self.list_pool[entry.first_list..entry.first_list + entry.num_of_lists]
	}

	#[inline]
	fn chunks(&self, list: &TargetList) -> &[Chunk] {
		&self.chunk_pool[list.first_chunk..list.first_chunk + list.num_of_chunks as usize]
	}

	/// Cells of the entry `id`; `first_cell` is `NOT_FLAT` if it has none.
	#[inline]
	fn cell_run(&self, id: EntryId) -> CellRun {
		self.cell_runs[id as usize]
	}

	#[inline]
	fn cells(&self, run: CellRun) -> &[Cell] {
		&self.cell_pool[run.first_cell..run.first_cell + run.num_of_cells]
	}

	/// Entry of `pattern`, built when the pattern first occurs.
	#[inline]
	fn entry_of(&mut self, pattern: Chunk, source: &mut Source<'_>) -> EntryId {
		if pattern.bits.is_power_of_two() {
			let q = state_at(pattern.word, pattern.bits.trailing_zeros());
			let entry = self.state_entry[q as usize];
			return if entry == NO_ID {
				self.build_state_entry(q, source)
			} else {
				entry
			};
		}
		let found = self.memo.find(pattern);
		if found == NO_ID {
			self.build_pattern_entry(pattern, source)
		} else {
			found
		}
	}

	fn build_state_entry(&mut self, q: State, source: &mut Source<'_>) -> EntryId {
		let first_list = self.list_pool.len();
		let post = source.delta.state_post(
			source
				.numbering
				.as_ref()
				.map_or(q, |numbering| numbering.outer(q)),
		);
		let classes = source.classes;
		for_each_symbol_post(post, classes.symbols(), |symbol, targets| {
			// The symbols of a class have the same targets: add one list per class.
			let class_id = classes.class_of(symbol);
			let stamp = &mut self.class_stamp[class_id as usize];
			if *stamp == q.wrapping_add(1) {
				return;
			}
			*stamp = q.wrapping_add(1);

			let first_chunk = self.chunk_pool.len();
			if let Some(numbering) = source.numbering.as_deref_mut() {
				if let [target] = targets {
					push_state(&mut self.chunk_pool, first_chunk, numbering.number(*target));
				} else {
					self.numbered_targets.clear();
					self.numbered_targets
						.extend(targets.iter().map(|&target| numbering.number(target)));
					if !self.numbered_targets.is_sorted() {
						self.numbered_targets.sort_unstable();
					}
					for &target in &self.numbered_targets {
						push_state(&mut self.chunk_pool, first_chunk, target);
					}
				}
			} else {
				// The targets of a symbol post increase.
				for &target in targets {
					push_state(&mut self.chunk_pool, first_chunk, target);
				}
			}
			self.list_pool.push(TargetList {
				class_id,
				num_of_chunks: (self.chunk_pool.len() - first_chunk) as u32,
				first_chunk,
			});
		});
		// Sort the lists by class (they come in symbol order).
		let new_lists = &mut self.list_pool[first_list..];
		if !new_lists.is_sorted_by_key(|list| list.class_id) {
			new_lists.sort_unstable_by_key(|list| list.class_id);
		}
		let id = self.add_entry(first_list);
		self.state_entry[q as usize] = id;
		id
	}

	/// Adds the entry made of the lists from `first_list` on, with its cells if entries are flat (unless over
	/// the memory limit).
	fn add_entry(&mut self, first_list: usize) -> EntryId {
		self.entries.push(Entry {
			first_list,
			num_of_lists: self.list_pool.len() - first_list,
		});
		let id = to_id(self.entries.len() - 1);
		if !self.flatten {
			return id;
		}

		let lists = &self.list_pool[first_list..];
		let num_of_cells: usize = lists.iter().map(|list| list.num_of_chunks as usize).sum();
		let max_cells = Self::MAX_CELLS_PER_POOL_ITEM
			* (self.list_pool.len() + self.chunk_pool.len())
			+ Self::MIN_CELL_POOL;
		if self.cell_pool.len() + num_of_cells > max_cells {
			self.cell_runs.push(CellRun {
				first_cell: NOT_FLAT,
				num_of_cells: 0,
			});
			return id;
		}
		let first_cell = self.cell_pool.len();
		// One cell per chunk, in the row of its class.
		for list in lists {
			let row = list.class_id as usize * self.num_of_words;
			let chunks =
				&self.chunk_pool[list.first_chunk..list.first_chunk + list.num_of_chunks as usize];
			self.cell_pool.extend(chunks.iter().map(|chunk| Cell {
				bits: chunk.bits,
				index: (row + chunk.word as usize) as u32,
			}));
		}
		self.cell_runs.push(CellRun {
			first_cell,
			num_of_cells,
		});
		id
	}

	/// Builds the entry of `pattern` (at least two states) from the entries of its halves, and keeps it.
	fn build_pattern_entry(&mut self, pattern: Chunk, source: &mut Source<'_>) -> EntryId {
		// Split in the middle of the smallest aligned block that holds the pattern: the highest bit in which
		// its lowest and highest state differ gives the middle.
		let lowest = pattern.bits.trailing_zeros();
		let highest = WORD_BITS - 1 - pattern.bits.leading_zeros();
		let half_log = u32::BITS - (lowest ^ highest).leading_zeros() - 1;
		let middle = (highest >> half_log) << half_log;
		let low_bits = pattern.bits & ((1u64 << middle) - 1);
		let low = self.entry_of(
			Chunk {
				bits: low_bits,
				word: pattern.word,
			},
			source,
		);
		let high = self.entry_of(
			Chunk {
				bits: pattern.bits ^ low_bits,
				word: pattern.word,
			},
			source,
		);
		let low = self.entries[low as usize];
		let high = self.entries[high as usize];
		// The merges read the pools they append to (by index).
		self.list_pool.reserve(low.num_of_lists + high.num_of_lists);
		let first_list = self.list_pool.len();
		// A class in only one of the halves keeps (shares) its target list.
		let (mut at_low, low_end) = (low.first_list, low.first_list + low.num_of_lists);
		let (mut at_high, high_end) = (high.first_list, high.first_list + high.num_of_lists);
		while at_low < low_end && at_high < high_end {
			let lhs = self.list_pool[at_low];
			let rhs = self.list_pool[at_high];
			match lhs.class_id.cmp(&rhs.class_id) {
				Ordering::Less => {
					self.list_pool.push(lhs);
					at_low += 1;
				}
				Ordering::Greater => {
					self.list_pool.push(rhs);
					at_high += 1;
				}
				Ordering::Equal => {
					let merged = self.merge_lists(lhs, rhs);
					self.list_pool.push(merged);
					at_low += 1;
					at_high += 1;
				}
			}
		}
		self.list_pool.extend_from_within(at_low..low_end);
		self.list_pool.extend_from_within(at_high..high_end);
		let merged = self.add_entry(first_list);
		self.memo.insert(pattern, merged);
		merged
	}

	/// The union of the target lists `lhs` and `rhs` of one class, appended to the chunk pool.
	fn merge_lists(&mut self, lhs: TargetList, rhs: TargetList) -> TargetList {
		let pool = &mut self.chunk_pool;
		pool.reserve(lhs.num_of_chunks as usize + rhs.num_of_chunks as usize);
		let first_chunk = pool.len();
		let (mut at_lhs, lhs_end) = (
			lhs.first_chunk,
			lhs.first_chunk + lhs.num_of_chunks as usize,
		);
		let (mut at_rhs, rhs_end) = (
			rhs.first_chunk,
			rhs.first_chunk + rhs.num_of_chunks as usize,
		);
		while at_lhs < lhs_end && at_rhs < rhs_end {
			let left = pool[at_lhs];
			let right = pool[at_rhs];
			match left.word.cmp(&right.word) {
				Ordering::Less => {
					pool.push(left);
					at_lhs += 1;
				}
				Ordering::Greater => {
					pool.push(right);
					at_rhs += 1;
				}
				Ordering::Equal => {
					pool.push(Chunk {
						bits: left.bits | right.bits,
						word: left.word,
					});
					at_lhs += 1;
					at_rhs += 1;
				}
			}
		}
		pool.extend_from_within(at_lhs..lhs_end);
		pool.extend_from_within(at_rhs..rhs_end);
		TargetList {
			class_id: lhs.class_id,
			num_of_chunks: (pool.len() - first_chunk) as u32,
			first_chunk,
		}
	}
}

/// The union of two sets of chunks, appended to `out`.
fn merge_chunks(lhs: &[Chunk], rhs: &[Chunk], out: &mut Vec<Chunk>) {
	let (mut at_lhs, mut at_rhs) = (0, 0);
	while at_lhs < lhs.len() && at_rhs < rhs.len() {
		let (left, right) = (lhs[at_lhs], rhs[at_rhs]);
		match left.word.cmp(&right.word) {
			Ordering::Less => {
				out.push(left);
				at_lhs += 1;
			}
			Ordering::Greater => {
				out.push(right);
				at_rhs += 1;
			}
			Ordering::Equal => {
				out.push(Chunk {
					bits: left.bits | right.bits,
					word: left.word,
				});
				at_lhs += 1;
				at_rhs += 1;
			}
		}
	}
	out.extend_from_slice(&lhs[at_lhs..]);
	out.extend_from_slice(&rhs[at_rhs..]);
}

/// Unites entries class by class in a dense (class x word) matrix for small automata, in per-class buckets
/// otherwise.
struct SuccessorUnion {
	num_of_classes: usize,
	num_of_words: usize,
	/// Per class: the first link of its bucket, or `NO_ID`. A bucket is a linked list: link `i` holds the
	/// list `link_lists[i]` (an index into the list pool) and continues at `link_next[i]`.
	bucket_head: Vec<u32>,
	link_lists: Vec<usize>,
	link_next: Vec<u32>,
	/// Classes with target lists now.
	touched_classes: Vec<ClassId>,
	/// (class x word) bits, or empty if too large.
	dense_accumulator: Vec<u64>,
	/// All classes, if `dense_accumulator` is used.
	all_classes: Vec<ClassId>,
	/// Per-word bits for buckets of three or more lists.
	word_accumulator: Vec<u64>,
	/// Non-zero words of `word_accumulator`.
	touched_words: Vec<u64>,
	/// Unions of the current posts (reserved up front, so they do not move).
	union_chunks: Vec<Chunk>,
}

impl SuccessorUnion {
	fn new(num_of_classes: usize, num_of_words: usize) -> Self {
		let dense = fits_dense_union(num_of_classes, num_of_words);
		SuccessorUnion {
			num_of_classes,
			num_of_words,
			bucket_head: vec![NO_ID; num_of_classes],
			link_lists: Vec::new(),
			link_next: Vec::new(),
			touched_classes: Vec::new(),
			dense_accumulator: if dense {
				vec![0; num_of_classes * num_of_words]
			} else {
				Vec::new()
			},
			all_classes: if dense {
				(0..num_of_classes as ClassId).collect()
			} else {
				Vec::new()
			},
			word_accumulator: if dense {
				Vec::new()
			} else {
				vec![0; num_of_words]
			},
			touched_words: Vec::new(),
			union_chunks: Vec::new(),
		}
	}

	/// Calls `emit(class_id, targets)` for every post of the union of the entries `entry_ids`, by class. The
	/// targets stay valid until the next call.
	fn for_each_union(
		&mut self,
		entries: &EntryTable,
		entry_ids: &[EntryId],
		mut emit: impl FnMut(ClassId, &[Chunk]),
	) {
		if let [id] = entry_ids {
			// A single entry is the union.
			for list in entries.lists(*id) {
				emit(list.class_id, entries.chunks(list));
			}
			return;
		}
		if self.dense_accumulator.is_empty() {
			self.unite_in_buckets(entries, entry_ids, &mut emit);
			return;
		}
		// The dense union and the flat entries have the same condition: entries are flat here.
		debug_assert!(entries.flatten);
		self.unite_cells(entries, entry_ids, &mut emit);
	}

	/// ORs the target lists of `entry_ids` into the matrix, collecting the touched classes.
	fn unite_lists_densely(&mut self, entries: &EntryTable, entry_ids: &[EntryId]) {
		self.touched_classes.clear();
		for &id in entry_ids {
			for list in entries.lists(id) {
				let head = &mut self.bucket_head[list.class_id as usize];
				if *head == NO_ID {
					*head = 0; // Only marks the class as touched.
					self.touched_classes.push(list.class_id);
				}
				let row = list.class_id as usize * self.num_of_words;
				for chunk in entries.chunks(list) {
					self.dense_accumulator[row + chunk.word as usize] |= chunk.bits;
				}
			}
		}
		self.sort_touched_classes();
	}

	/// The dense union of flat entries: ORs their cells in one loop, or goes list by list if they set few
	/// cells.
	fn unite_cells(
		&mut self,
		entries: &EntryTable,
		entry_ids: &[EntryId],
		emit: &mut impl FnMut(ClassId, &[Chunk]),
	) {
		// An entry without cells counts its lists.
		let mut num_of_cells = 0;
		for &id in entry_ids {
			let run = entries.cell_run(id);
			num_of_cells += if run.first_cell == NOT_FLAT {
				entries.lists(id).len()
			} else {
				run.num_of_cells
			};
		}
		if 2 * num_of_cells < self.dense_accumulator.len() {
			self.unite_lists_densely(entries, entry_ids);
			Self::read_out_rows(
				&self.touched_classes,
				self.num_of_words,
				&mut self.dense_accumulator,
				&mut self.bucket_head,
				&mut self.union_chunks,
				emit,
			);
			return;
		}

		let matrix = &mut self.dense_accumulator[..];
		// OR the cells of each entry, or its lists if it has no cells.
		for &id in entry_ids {
			let run = entries.cell_run(id);
			if run.first_cell == NOT_FLAT {
				for list in entries.lists(id) {
					let row = list.class_id as usize * self.num_of_words;
					for chunk in entries.chunks(list) {
						matrix[row + chunk.word as usize] |= chunk.bits;
					}
				}
			} else {
				for cell in entries.cells(run) {
					matrix[cell.index as usize] |= cell.bits;
				}
			}
		}
		Self::read_out_rows(
			&self.all_classes,
			self.num_of_words,
			&mut self.dense_accumulator,
			&mut self.bucket_head,
			&mut self.union_chunks,
			emit,
		);
	}

	/// Calls `emit` for the non-empty rows of `classes`, and clears all rows.
	fn read_out_rows(
		classes: &[ClassId],
		num_of_words: usize,
		dense_accumulator: &mut [u64],
		bucket_head: &mut [u32],
		union_chunks: &mut Vec<Chunk>,
		emit: &mut impl FnMut(ClassId, &[Chunk]),
	) {
		union_chunks.clear();
		union_chunks.reserve(classes.len() * num_of_words);
		for &class_id in classes {
			bucket_head[class_id as usize] = NO_ID;
			let row_start = class_id as usize * num_of_words;
			let row = &mut dense_accumulator[row_start..row_start + num_of_words];
			let first_chunk = union_chunks.len();
			for (word, bits) in row.iter_mut().enumerate() {
				if *bits != 0 {
					union_chunks.push(Chunk {
						bits: *bits,
						word: word as u64,
					});
					*bits = 0;
				}
			}
			if union_chunks.len() > first_chunk {
				emit(class_id, &union_chunks[first_chunk..]);
			}
		}
	}

	/// Collects the lists in per-class buckets and unites each: one list as it is, two merged, more `ORed` into
	/// `word_accumulator`.
	fn unite_in_buckets(
		&mut self,
		entries: &EntryTable,
		entry_ids: &[EntryId],
		emit: &mut impl FnMut(ClassId, &[Chunk]),
	) {
		self.touched_classes.clear();
		self.link_lists.clear();
		self.link_next.clear();
		let mut num_of_chunks = 0;
		// Put every list into the bucket of its class.
		for &id in entry_ids {
			let entry = entries.entries[id as usize];
			for (index, list) in (entry.first_list..).zip(entries.lists(id)) {
				let head = &mut self.bucket_head[list.class_id as usize];
				if *head == NO_ID {
					self.touched_classes.push(list.class_id);
				}
				self.link_lists.push(index);
				self.link_next.push(*head);
				*head = (self.link_next.len() - 1) as u32;
				num_of_chunks += list.num_of_chunks as usize;
			}
		}
		self.sort_touched_classes();

		self.union_chunks.clear();
		self.union_chunks.reserve(num_of_chunks); // A union has at most the chunks of its lists.
		// Unite each bucket in class order.
		for at in 0..self.touched_classes.len() {
			let class_id = self.touched_classes[at];
			let first = self.bucket_head[class_id as usize];
			self.bucket_head[class_id as usize] = NO_ID;
			let second = self.link_next[first as usize];
			let first_list = &entries.list_pool[self.link_lists[first as usize]];
			if second == NO_ID {
				emit(class_id, entries.chunks(first_list));
			} else if self.link_next[second as usize] == NO_ID {
				let first_chunk = self.union_chunks.len();
				let second_list = &entries.list_pool[self.link_lists[second as usize]];
				merge_chunks(
					entries.chunks(first_list),
					entries.chunks(second_list),
					&mut self.union_chunks,
				);
				emit(class_id, &self.union_chunks[first_chunk..]);
			} else {
				let first_chunk = self.unite_bucket(entries, first);
				emit(class_id, &self.union_chunks[first_chunk..]);
			}
		}
	}

	/// Unites the lists of the bucket starting at the link `first` in `word_accumulator`, appending the union
	/// to `union_chunks`; returns where it starts.
	fn unite_bucket(&mut self, entries: &EntryTable, first: u32) -> usize {
		self.touched_words.clear();
		let mut min_word = u64::MAX;
		let mut max_word = 0;
		// OR the lists into word_accumulator, noting the touched words and their range.
		let mut link = first;
		while link != NO_ID {
			let list = &entries.list_pool[self.link_lists[link as usize]];
			for chunk in entries.chunks(list) {
				let word = &mut self.word_accumulator[chunk.word as usize];
				if *word == 0 {
					self.touched_words.push(chunk.word);
					min_word = min_word.min(chunk.word);
					max_word = max_word.max(chunk.word);
				}
				*word |= chunk.bits;
			}
			link = self.link_next[link as usize];
		}

		// Read the touched words out in order by a scan of their range or by a sort, whichever is cheaper.
		let first_chunk = self.union_chunks.len();
		let num_of_touched = self.touched_words.len();
		let accumulator = &mut self.word_accumulator[..];
		let union_chunks = &mut self.union_chunks;
		let take = |accumulator: &mut [u64], union_chunks: &mut Vec<Chunk>, word: u64| {
			let bits = &mut accumulator[word as usize];
			union_chunks.push(Chunk { bits: *bits, word });
			*bits = 0;
		};
		if (max_word - min_word + 1) as usize <= (8 * num_of_touched).max(sort_cost(num_of_touched))
		{
			for word in min_word..=max_word {
				if accumulator[word as usize] != 0 {
					take(accumulator, union_chunks, word);
				}
			}
		} else {
			self.touched_words.sort_unstable();
			for &word in &self.touched_words {
				take(accumulator, union_chunks, word);
			}
		}
		first_chunk
	}

	/// Sorts `touched_classes`, or rebuilds it by a scan if that is cheaper.
	fn sort_touched_classes(&mut self) {
		if sort_cost(self.touched_classes.len()) <= self.num_of_classes {
			self.touched_classes.sort_unstable();
			return;
		}
		self.touched_classes.clear();
		for (class_id, &head) in self.bucket_head.iter().enumerate() {
			if head != NO_ID {
				self.touched_classes.push(class_id as ClassId);
			}
		}
	}
}

/// Posts of sets of states under every symbol class from a table of block patterns.
///
/// These sets are cut into patterns of `block_size()` states, and the post of each pattern is computed once
/// and kept.
pub(super) struct PostTable {
	entries: EntryTable,
	successors: SuccessorUnion,
	/// Entries of the current set.
	entry_ids: Vec<EntryId>,
	block_size: u32,
}

impl PostTable {
	/// Posts under `num_of_classes` classes of sets of the states below `num_of_states`.
	pub(super) fn new(num_of_classes: usize, num_of_states: usize) -> Self {
		PostTable {
			entries: EntryTable::new(num_of_classes, num_of_states),
			successors: SuccessorUnion::new(num_of_classes, words_for(num_of_states)),
			entry_ids: Vec::new(),
			block_size: 1,
		}
	}

	pub(super) fn block_size(&self) -> u32 {
		self.block_size
	}

	/// Number of entries united by the last call, a measure of its work.
	pub(super) fn num_of_entries(&self) -> usize {
		self.entry_ids.len()
	}

	/// Sets the block size: a power of two up to 64 (1 means no table).
	pub(super) fn set_block_size(&mut self, block_size: u32) {
		self.block_size = block_size;
	}

	/// The first half of libmata's `for_each_post()`: the entry of every block pattern of `states`. (Split
	/// off so that `states` is no longer borrowed during [`PostTable::for_each_post`].)
	#[inline]
	pub(super) fn set_states(&mut self, states: &[Chunk], source: &mut Source<'_>) {
		self.entry_ids.clear();
		for &chunk in states {
			for_each_block_pattern(chunk, self.block_size, |pattern| {
				self.entry_ids.push(self.entries.entry_of(pattern, source));
			});
		}
	}

	/// Calls `emit(class_id, targets)` for every post of the states of the last [`PostTable::set_states`], by
	/// class. The targets are valid until the next call of either.
	#[inline]
	pub(super) fn for_each_post(&mut self, emit: impl FnMut(ClassId, &[Chunk])) {
		self.successors
			.for_each_union(&self.entries, &self.entry_ids, emit);
	}
}
