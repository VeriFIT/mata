//! Pruning of macrostates by a domination between their states (libmata's `SimulationPruner`).

use super::{Chunk, SetBits, chunk_of, intersects, push_state, state_at, words_for};
use crate::State;

/// What the pruned subset construction does to every macrostate.
pub(super) trait Pruner {
	/// `states` without its dominated states: `states` itself if nothing changes, otherwise valid until the
	/// next call.
	fn prune<'a>(&'a mut self, states: &'a [Chunk]) -> &'a [Chunk];
}

/// Simply disables pruning (libmata's `NoPruning`).
pub(super) struct NoPruning;

impl Pruner for NoPruning {
	#[inline]
	fn prune<'a>(&'a mut self, states: &'a [Chunk]) -> &'a [Chunk] {
		states
	}
}

/// Removes from a set of states the states that another state of the set dominates. Pruned macrostates still
/// give a DFA for the same language (van Glabbeek and Ploeger, 2008).
pub(super) struct SimulationPruner {
	/// States with a dominator.
	dominated: Vec<u64>,
	/// Dominators of `q` are `dominator_chunks[dominator_offsets[q]..dominator_offsets[q + 1]]`.
	dominator_offsets: Vec<usize>,
	dominator_chunks: Vec<Chunk>,
	/// The set being pruned; all zero between calls.
	members: Vec<u64>,
	pruned: Vec<Chunk>,
	/// The set of states being pruned by [`SimulationPruner::prune_set`].
	set_chunks: Vec<Chunk>,
}

impl SimulationPruner {
	/// Pruning by the dominators `dominators_of(q)` (in increasing order) of every state `q`.
	///
	/// Domination must be a strict partial order, and `p` may dominate `q` only if `L(q)` is a subset of
	/// `L(p)`.
	pub(super) fn new<I: IntoIterator<Item = State>>(
		num_of_states: usize,
		mut dominators_of: impl FnMut(State) -> I,
	) -> Self {
		let mut pruner = SimulationPruner {
			dominated: vec![0; words_for(num_of_states)],
			dominator_offsets: Vec::with_capacity(num_of_states + 1),
			dominator_chunks: Vec::new(),
			members: vec![0; words_for(num_of_states)],
			pruned: Vec::new(),
			set_chunks: Vec::new(),
		};
		pruner.dominator_offsets.push(0);
		// The dominators of each state; a state with some is dominated.
		for q in 0..num_of_states as State {
			let first = pruner.dominator_chunks.len();
			for p in dominators_of(q) {
				push_state(&mut pruner.dominator_chunks, first, p);
			}
			if pruner.dominator_chunks.len() > first {
				pruner.dominated[(q / super::WORD_BITS) as usize] |= chunk_of(q).bits;
			}
			pruner.dominator_offsets.push(pruner.dominator_chunks.len());
		}
		pruner
	}

	pub(super) fn prunes_nothing(&self) -> bool {
		self.dominated.iter().all(|&bits| bits == 0)
	}

	/// Removes the dominated states from the increasing `states`.
	pub(super) fn prune_set(&mut self, states: &mut Vec<State>) {
		self.set_chunks.clear();
		for &q in states.iter() {
			push_state(&mut self.set_chunks, 0, q);
		}
		if !intersects(&self.set_chunks, &self.dominated) {
			return;
		}
		let set_chunks = std::mem::take(&mut self.set_chunks);
		states.clear();
		for chunk in self.prune_candidates(&set_chunks) {
			states.extend(SetBits(chunk.bits).map(|bit| state_at(chunk.word, bit)));
		}
		self.set_chunks = set_chunks;
	}

	fn dominators(&self, q: State) -> &[Chunk] {
		&self.dominator_chunks
			[self.dominator_offsets[q as usize]..self.dominator_offsets[q as usize + 1]]
	}

	fn prune_candidates(&mut self, states: &[Chunk]) -> &[Chunk] {
		for chunk in states {
			self.members[chunk.word as usize] = chunk.bits;
		}
		self.pruned.clear();
		// Keep the states without a dominator in the set (marked in `members`).
		for chunk in states {
			let mut bits = chunk.bits;
			// Domination is transitive, so checking against the whole set is enough.
			for bit in SetBits(chunk.bits & self.dominated[chunk.word as usize]) {
				if intersects(self.dominators(state_at(chunk.word, bit)), &self.members) {
					bits &= !(1u64 << bit);
				}
			}
			if bits != 0 {
				self.pruned.push(Chunk {
					bits,
					word: chunk.word,
				});
			}
		}
		for chunk in states {
			self.members[chunk.word as usize] = 0;
		}
		&self.pruned
	}
}

impl Pruner for SimulationPruner {
	#[inline]
	fn prune<'a>(&'a mut self, states: &'a [Chunk]) -> &'a [Chunk] {
		// Most sets have no state with a dominator.
		if intersects(states, &self.dominated) {
			self.prune_candidates(states)
		} else {
			states
		}
	}
}
