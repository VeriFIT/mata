//! The subset construction with every macrostate pruned (libmata's `PrunedDeterminizer`).

use super::post_table::{PostTable, Source, auto_block_size};
use super::pruner::{NoPruning, Pruner, SimulationPruner};
use super::sets::{StateSetTable, TransitionBuffer};
use super::symbols::SymbolClasses;
use super::{Chunk, SetBits, chunk_of, intersects, push_state, state_at, words_for};
use crate::{Nfa, State};

/// The DFA under construction: the macrostates (its states) and the DFA.
struct Macrostates {
	table: StateSetTable,
	/// Final NFA states, as a bit vector.
	final_bits: Vec<u64>,
	result: Nfa,
}

impl Macrostates {
	/// DFA state of the macrostate `states` (added if new).
	#[inline]
	fn find_or_add(&mut self, states: &[Chunk]) -> State {
		let hash = self.table.key_of(states);
		let (id, is_new) = self.table.find_or_insert(states, hash);
		if is_new {
			// Macrostate ids are the DFA states (libmata's `add_state(id)`).
			self.result.delta.grow_to(id as usize + 1);
			if intersects(states, &self.final_bits) {
				self.result.final_.insert(id);
			}
		}
		id
	}
}

/// The DFA of `aut` with every macrostate pruned by `pruner`, or nothing after more than `max_macrostates`
/// macrostates. `classes` holds the symbols of every class, of which `aut` uses at least the first; the
/// transitions are written for all of them.
fn run<const TRACK_SUBSETS: bool, P: Pruner>(
	aut: &Nfa,
	classes: &SymbolClasses,
	pruner: &mut P,
	fixed_block_size: u32,
	max_macrostates: usize,
) -> Option<(Nfa, Vec<Vec<State>>)> {
	let mut post = PostTable::new(classes.num_of_classes(), aut.num_states());
	post.set_block_size(if fixed_block_size == 0 {
		1
	} else {
		fixed_block_size
	});
	let mut transitions = TransitionBuffer::new(classes);
	let mut dfa = Macrostates {
		table: StateSetTable::new(),
		final_bits: vec![0; words_for(aut.num_states())],
		result: Nfa::new(),
	};
	for q in &aut.final_ {
		dfa.final_bits[(q / super::WORD_BITS) as usize] |= chunk_of(q).bits;
	}

	let mut initial_states = aut.initial.as_slice().to_vec();
	initial_states.sort_unstable();
	let mut chunks = Vec::new();
	for q in initial_states {
		push_state(&mut chunks, 0, q);
	}
	let initial = dfa.find_or_add(pruner.prune(&chunks));
	dfa.result.initial.insert(initial);

	// Expand the macrostates in the order they are found, up to `max_macrostates`.
	let has_transitions = !aut.delta.is_empty();
	let mut current = 0;
	while has_transitions && current < dfa.table.size() {
		if dfa.table.size() > max_macrostates {
			return None;
		}
		if fixed_block_size == 0 {
			post.set_block_size(auto_block_size(dfa.table.size() as u64));
		}
		// (The macrostate is read before any new macrostate is added.)
		post.set_states(
			dfa.table.chunks(current),
			&mut Source {
				delta: &aut.delta,
				classes,
				numbering: None,
			},
		);
		post.for_each_post(|class_id, targets| {
			transitions.push(class_id, dfa.find_or_add(pruner.prune(targets)));
		});
		transitions.flush(&mut dfa.result.delta, current as State, classes);
		current += 1;
	}
	let subsets = if TRACK_SUBSETS {
		(0..dfa.table.size())
			.map(|id| {
				dfa.table
					.chunks(id)
					.iter()
					.flat_map(|chunk| SetBits(chunk.bits).map(|bit| state_at(chunk.word, bit)))
					.collect()
			})
			.collect()
	} else {
		Vec::new()
	};
	Some((dfa.result, subsets))
}

/// libmata's `determinize_pruned()`: the pruned subset construction, giving up after more than
/// `max_macrostates` macrostates.
pub(super) fn determinize_pruned<const TRACK_SUBSETS: bool>(
	aut: &Nfa,
	classes: &SymbolClasses,
	pruner: &mut SimulationPruner,
	fixed_block_size: u32,
	max_macrostates: usize,
) -> Option<(Nfa, Vec<Vec<State>>)> {
	if pruner.prunes_nothing() {
		// Saves the check of every set.
		return run::<TRACK_SUBSETS, _>(
			aut,
			classes,
			&mut NoPruning,
			fixed_block_size,
			max_macrostates,
		);
	}
	run::<TRACK_SUBSETS, _>(aut, classes, pruner, fixed_block_size, max_macrostates)
}
