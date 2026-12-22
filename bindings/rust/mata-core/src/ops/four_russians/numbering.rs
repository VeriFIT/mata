//! Numbering of the NFA states inside a construction, and its renumbering for locality.

use super::post_table::for_each_block_pattern;
use super::sets::StateSetTable;
use super::{Chunk, NO_STATE, SetBits, WORD_BITS, chunk_of, state_at, words_for};
use crate::State;

/// Numbering of the NFA states inside a construction.
///
/// A state gets the next number when it is first met, so states that occur together get close numbers.
/// This improves the locality of reference in the subset construction and puts a set of states in fewer
/// words. The renumbering by frequency ([`StateNumbering::permute`]) pays off most in long constructions.
pub(super) struct StateNumbering {
	/// Per outer state: its inner number, or `UNNUMBERED` if it has none yet.
	inner_of: Vec<State>,
	/// Per inner number: its outer state.
	outer_of: Vec<State>,
}

impl StateNumbering {
	const UNNUMBERED: State = State::MAX;

	pub(super) fn new(num_of_states: usize) -> Self {
		StateNumbering {
			inner_of: vec![Self::UNNUMBERED; num_of_states],
			outer_of: Vec::new(),
		}
	}

	pub(super) fn num_of_states(&self) -> usize {
		self.inner_of.len()
	}

	pub(super) fn num_of_numbered(&self) -> usize {
		self.outer_of.len()
	}

	/// Number of the state `q`, given on first use.
	#[inline]
	pub(super) fn number(&mut self, q: State) -> State {
		let inner = &mut self.inner_of[q as usize];
		if *inner == Self::UNNUMBERED {
			*inner = self.outer_of.len() as State;
			self.outer_of.push(q);
		}
		*inner
	}

	#[inline]
	pub(super) fn outer(&self, inner: State) -> State {
		self.outer_of[inner as usize]
	}

	/// Renumbers: the state numbered `order[i]` gets the number `i`.
	pub(super) fn permute(&mut self, order: &[State]) {
		let outer_of: Vec<State> = order
			.iter()
			.map(|&old| self.outer_of[old as usize])
			.collect();
		for (inner, &outer) in outer_of.iter().enumerate() {
			self.inner_of[outer as usize] = inner as State;
		}
		self.outer_of = outer_of;
	}
}

/// Every `stride`-th set of a [`StateSetTable`].
pub(super) struct SetSample<'a> {
	pub(super) sets: &'a StateSetTable,
	pub(super) stride: usize,
}

impl SetSample<'_> {
	pub(super) fn size(&self) -> usize {
		self.sets.size().div_ceil(self.stride)
	}

	fn for_each_set(&self, mut f: impl FnMut(&[Chunk])) {
		for id in (0..self.sets.size()).step_by(self.stride) {
			f(self.sets.chunks(id));
		}
	}
}

/// Bit vector that collects a set of states in any order and gives it out as chunks.
struct DenseWords {
	bits: Vec<u64>,
	touched: Vec<u64>,
}

impl DenseWords {
	fn new(num_of_states: usize) -> Self {
		DenseWords {
			bits: vec![0; words_for(num_of_states)],
			touched: Vec::new(),
		}
	}

	#[inline]
	fn add(&mut self, chunk: Chunk) {
		let bits = &mut self.bits[chunk.word as usize];
		if *bits == 0 {
			self.touched.push(chunk.word);
		}
		*bits |= chunk.bits;
	}

	/// Calls `f` on the non-zero words (in any order) and clears them.
	fn take_each(&mut self, mut f: impl FnMut(Chunk)) {
		for &word in &self.touched {
			let bits = &mut self.bits[word as usize];
			f(Chunk { bits: *bits, word });
			*bits = 0;
		}
		self.touched.clear();
	}

	/// Appends the non-zero words to `out` in order and clears them.
	fn take_sorted(&mut self, out: &mut Vec<Chunk>) {
		self.touched.sort_unstable();
		self.take_each(|chunk| out.push(chunk));
	}
}

/// Calls `f(number[q])` for every state `q` of `states`.
#[inline]
fn for_each_renumbered(states: &[Chunk], number: &[State], mut f: impl FnMut(State)) {
	for chunk in states {
		for bit in SetBits(chunk.bits) {
			f(number[state_at(chunk.word, bit) as usize]);
		}
	}
}

/// Chunks plus block patterns of the sets of `sample`: an estimate of their work.
pub(super) fn locality_cost(sample: &SetSample<'_>, block_size: u32) -> usize {
	let mut cost = 0;
	sample.for_each_set(|states| {
		for &chunk in states {
			cost += 1;
			for_each_block_pattern(chunk, block_size, |_| cost += 1);
		}
	});
	cost
}

/// [`locality_cost`] with every state `q` renumbered to `number[q]`.
fn renumbered_locality_cost(
	sample: &SetSample<'_>,
	block_size: u32,
	number: &[State],
	num_of_numbers: usize,
) -> usize {
	let mut cost = 0;
	let mut words = DenseWords::new(num_of_numbers);
	sample.for_each_set(|states| {
		// One bit per block, so the popcount of a word is its number of patterns.
		for_each_renumbered(states, number, |q| {
			words.add(Chunk {
				bits: 1u64 << ((q % WORD_BITS) / block_size),
				word: u64::from(q / WORD_BITS),
			});
		});
		words.take_each(|chunk| cost += 1 + chunk.bits.count_ones() as usize);
	});
	cost
}

/// Lower bound of [`locality_cost`] over all numberings.
pub(super) fn minimal_locality_cost(sample: &SetSample<'_>, block_size: u32) -> usize {
	let mut cost = 0;
	sample.for_each_set(|states| {
		let num_of_states: usize = states
			.iter()
			.map(|chunk| chunk.bits.count_ones() as usize)
			.sum();
		cost += num_of_states.div_ceil(WORD_BITS as usize)
			+ num_of_states.div_ceil(block_size as usize);
	});
	cost
}

/// States of the sets of `sample`, the most frequent first (ties: the first seen first).
fn order_by_frequency(sample: &SetSample<'_>, num_of_states: usize) -> Vec<State> {
	let mut frequency = vec![0u32; num_of_states];
	let mut order = Vec::new();
	sample.for_each_set(|states| {
		for chunk in states {
			for bit in SetBits(chunk.bits) {
				let q = state_at(chunk.word, bit);
				let count = &mut frequency[q as usize];
				if *count == 0 {
					order.push(q);
				}
				*count += 1;
			}
		}
	});
	// Stable, as libmata's std::ranges::stable_sort.
	order.sort_by(|&lhs, &rhs| frequency[rhs as usize].cmp(&frequency[lhs as usize]));
	order
}

/// A permutation of the state numbers for renumbering the states of a [`StateSetTable`] to improve locality
/// of the sets.
pub(super) struct Reordering {
	old_of: Vec<State>,
	new_of: Vec<State>,
}

impl Reordering {
	/// Renumbering by frequency in `sample` of the `num_of_states` numbered states: the states of the sample
	/// get the numbers 0, 1, ..., the other states the next numbers.
	pub(super) fn by_frequency(sample: &SetSample<'_>, num_of_states: usize) -> Self {
		let mut old_of = order_by_frequency(sample, num_of_states);
		let mut new_of = vec![NO_STATE; num_of_states];
		for (new, &old) in old_of.iter().enumerate() {
			new_of[old as usize] = new as State;
		}
		for (old, new) in new_of.iter_mut().enumerate() {
			if *new == NO_STATE {
				*new = old_of.len() as State;
				old_of.push(old as State);
			}
		}
		Reordering { old_of, new_of }
	}

	/// Old number of each new number.
	pub(super) fn order(&self) -> &[State] {
		&self.old_of
	}

	/// [`locality_cost`] of `sample` after the renumbering.
	pub(super) fn locality_cost(&self, sample: &SetSample<'_>, block_size: u32) -> usize {
		renumbered_locality_cost(sample, block_size, &self.new_of, self.new_of.len())
	}

	/// `sets` with renumbered states (same ids).
	pub(super) fn renumber(&self, sets: &StateSetTable) -> StateSetTable {
		let num_of_chunks = (0..sets.size()).map(|id| sets.chunks(id).len()).sum(); // An estimate.
		let mut renumbered = StateSetTable::new();
		renumbered.reserve(sets.size(), num_of_chunks);
		let mut chunks = Vec::new();
		let mut words = DenseWords::new(self.new_of.len());
		// Renumber each set in id order; its chunks are sorted by word again.
		for id in 0..sets.size() {
			for_each_renumbered(sets.chunks(id), &self.new_of, |q| words.add(chunk_of(q)));
			chunks.clear();
			words.take_sorted(&mut chunks);
			let hash = renumbered.key_of(&chunks);
			renumbered.find_or_insert(&chunks, hash); // Distinct sets stay distinct: same id.
		}
		renumbered
	}
}
