//! libmata's forward direct simulation on bit rows (`mata::simulation::bit_row_fw_direct_simulation`)
//! and its relation type `BitRowRelation`.

use std::collections::BTreeMap;

use super::SimulationRelation;
use crate::ops::inclusion::used_symbols;
use crate::{Level, Nfa, State};

/// One mask per occupied level, indexed by the level rows of the states.
fn level_masks(levels: &[Level], num_states: usize, num_words: usize) -> (Vec<usize>, Vec<u64>) {
	if levels.is_empty() {
		return (Vec::new(), Vec::new());
	}
	let mut indices = BTreeMap::new();
	let mut rows = Vec::with_capacity(num_states);
	for &level in &levels[..num_states] {
		let next = indices.len();
		rows.push(*indices.entry(level).or_insert(next));
	}
	let mut masks = vec![0; indices.len() * num_words];
	for (q, &row) in rows.iter().enumerate() {
		set_bit(&mut masks[row * num_words..(row + 1) * num_words], q);
	}
	(rows, masks)
}

/// Above this size, bit-row simulation is limited to sparse inputs to bound its quadratic cost.
pub(super) const MAX_STATES: usize = 256;
/// Sparse simulation is bounded to 2 MiB of simulator rows.
const MAX_SPARSE_WORDS: usize = 1 << 18;
/// The largest average out-degree of a sparse input.
const SPARSE_DEGREE: usize = 4;
/// The a-predecessor rows are kept for every symbol and state when they take at most this many words, or are at
/// most [`DENSE_ROWS_PER_TARGET`] times as many as the a-targets.
const DENSE_WORDS: usize = 1 << 15;
/// See [`DENSE_WORDS`].
const DENSE_ROWS_PER_TARGET: usize = 4;
/// Beyond the sparse budgets, a small alphabet gives the rows few states to prune from: the measured automata with
/// fewer symbols lose to the simulation engine.
const MIN_DENSE_SYMBOLS: usize = 12;
/// Bounds the rows of the symbols: every state takes the conjunction with one per symbol it reads.
const MAX_DENSE_SYMBOL_WORDS: usize = 1 << 16;
/// Dense simulation is bounded to 8 MiB of simulator rows.
const MAX_DENSE_WORDS: usize = 1 << 20;
/// Bounds the conjunctions of a refinement round, one row per transition.
const MAX_DENSE_TRANSITION_WORDS: usize = 1 << 24;

/// A relation on states as rows of bits: bit `q` of row `p` is whether `q` simulates `p`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BitRowRelation {
	num_states: usize,
	num_words: usize,
	rows: Vec<u64>,
}

impl BitRowRelation {
	/// The rows, `num_words = ceil(num_states / 64)` words per state, row-major.
	#[must_use]
	pub fn rows(&self) -> &[u64] {
		&self.rows
	}

	/// The class of every state under the symmetric part of the relation, as the smallest state of the class
	/// (libmata's `get_symmetric_quotient_projection`, on the set bits of the rows only).
	#[must_use]
	pub fn symmetric_quotient_projection(&self) -> Vec<usize> {
		const NO_PROJECTION: usize = usize::MAX;
		let mut quot_proj = vec![NO_PROJECTION; self.num_states];
		for p in 0..self.num_states {
			if quot_proj[p] != NO_PROJECTION {
				continue;
			}
			quot_proj[p] = p;
			let first_word = (p + 1) / 64;
			let row = &self.rows[p * self.num_words..(p + 1) * self.num_words];
			for (word, &row_word) in row.iter().enumerate().skip(first_word) {
				let mut bits = row_word;
				if word == first_word {
					bits &= !0u64 << ((p + 1) % 64);
				}
				while bits != 0 {
					let q = word * 64 + bits.trailing_zeros() as usize;
					if self.get(q, p) {
						quot_proj[q] = p;
					}
					bits &= bits - 1;
				}
			}
		}
		quot_proj
	}
}

impl SimulationRelation for BitRowRelation {
	#[inline]
	fn get(&self, p: usize, q: usize) -> bool {
		(self.rows[p * self.num_words + q / 64] >> (q % 64)) & 1 != 0
	}
}

/// libmata's `simulation::computes_bit_row_simulation`: whether [`bit_row_fw_direct_simulation`] is expected to
/// be faster than the simulation engine on `aut`.
#[must_use]
pub fn computes_bit_row_simulation(aut: &Nfa) -> bool {
	let num_states = aut.num_states();
	if num_states <= MAX_STATES {
		return true;
	}
	let words_per_row = num_states.div_ceil(64);
	let num_words = num_states * words_per_row;
	// Counting the transitions and the symbols reads all posts, so the budgets known without them go first.
	if num_words > MAX_DENSE_WORDS {
		return false;
	}
	let num_transitions = aut.delta.num_transitions();
	if num_words <= MAX_SPARSE_WORDS && num_transitions <= SPARSE_DEGREE * num_states {
		return true;
	}
	num_transitions * words_per_row <= MAX_DENSE_TRANSITION_WORDS
		&& (MIN_DENSE_SYMBOLS..=MAX_DENSE_SYMBOL_WORDS / words_per_row)
			.contains(&used_symbols(&aut.delta).len())
}

#[inline]
fn set_bit(row: &mut [u64], q: usize) {
	row[q / 64] |= 1u64 << (q % 64);
}

#[inline]
fn has_other_simulator(row: &[u64], p: usize) -> bool {
	let self_word = p / 64;
	let self_bit = 1u64 << (p % 64);
	row.iter()
		.enumerate()
		.any(|(w, &word)| word != if w == self_word { self_bit } else { 0 })
}

/// What the refinement shares between its dense and sparse indexing of the a-predecessor rows.
struct Refinement<'a> {
	aut: &'a Nfa,
	num_states: usize,
	num_words: usize,
	predecessors: &'a [Vec<State>],
	symbol_indices: &'a [Vec<usize>],
	a_targets: &'a [u64],
	num_target_rows: usize,
	simulators: &'a mut [u64],
	simulators_version: &'a mut [u32],
}

impl Refinement<'_> {
	/// Fills the a-predecessor rows and refines the simulators to the greatest fixpoint. `row_index` gives the
	/// row of the a-predecessors of the state at the bit `bit` of the word `word` of the row `symbol_row` of
	/// `a_targets`.
	#[allow(clippy::too_many_lines, reason = "one closure in libmata")]
	fn refine(self, row_index: impl Fn(usize, usize, usize) -> usize, num_rows: usize) {
		let Refinement {
			aut,
			num_states,
			num_words,
			predecessors,
			symbol_indices,
			a_targets,
			num_target_rows,
			simulators,
			simulators_version,
		} = self;
		let mut a_predecessors = vec![0u64; num_rows * num_words];
		for (q, indices) in symbol_indices.iter().enumerate() {
			let mut symbol_index = indices.iter();
			for symbol_post in aut.delta.state_post(q as State).iter() {
				if symbol_post.targets.is_empty() {
					continue;
				}
				let symbol_row = *symbol_index
					.next()
					.expect("an index per non-empty symbol post");
				for &target in &symbol_post.targets {
					let target = target as usize;
					let index = row_index(symbol_row, target / 64, target % 64);
					set_bit(
						&mut a_predecessors[index * num_words..(index + 1) * num_words],
						q,
					);
				}
			}
		}
		// Index nonzero words of sparse predecessor rows. A full row uses the contiguous OR instead.
		let mut predecessor_word_begin = vec![0usize; num_rows + 1];
		let mut predecessor_words: Vec<State> = Vec::new();
		if num_words > 1 {
			predecessor_words.reserve(num_target_rows);
			for index in 0..num_rows {
				let begin = predecessor_words.len();
				let predecessors_row = &a_predecessors[index * num_words..(index + 1) * num_words];
				for (w, &word) in predecessors_row.iter().enumerate() {
					if word != 0 {
						predecessor_words.push(w as State);
					}
				}
				if predecessor_words.len() - begin == num_words {
					predecessor_words.truncate(begin);
				}
				predecessor_word_begin[index + 1] = predecessor_words.len();
			}
		}

		// Only the row of a state whose successor lost a simulator can lose a simulator.
		let mut to_check: Vec<State> = (0..num_states as State).collect();
		let mut is_to_check = vec![true; num_states];
		let mut row = vec![0u64; num_words];
		// The row of an a-target t holds the a-predecessors of the simulators of t, computed when the simulators
		//  of t had the version in matching_version.
		let mut matching_rows = vec![0u64; num_rows * num_words];
		let mut matching_version = vec![0u32; num_rows];
		while let Some(p) = to_check.pop() {
			let p = p as usize;
			is_to_check[p] = false;
			if simulators_version[p] == 0 {
				continue;
			}
			row.copy_from_slice(&simulators[p * num_words..(p + 1) * num_words]);
			let mut symbol_index = symbol_indices[p].iter();
			for symbol_post in aut.delta.state_post(p as State).iter() {
				if symbol_post.targets.is_empty() {
					continue;
				}
				let symbol_row = *symbol_index
					.next()
					.expect("an index per non-empty symbol post");
				let a_targets_row =
					&a_targets[symbol_row * num_words..(symbol_row + 1) * num_words];
				for &target in &symbol_post.targets {
					let target = target as usize;
					let target_index = row_index(symbol_row, target / 64, target % 64);
					let target_version = simulators_version[target];
					let range = target_index * num_words..(target_index + 1) * num_words;
					let matching: &[u64] = if target_version == 0 {
						&a_predecessors[range]
					} else {
						let matching = &mut matching_rows[range];
						if matching_version[target_index] != target_version {
							matching_version[target_index] = target_version;
							let target_row =
								&simulators[target * num_words..(target + 1) * num_words];
							matching.fill(0);
							for (word, (&simulators_word, &a_targets_word)) in
								target_row.iter().zip(a_targets_row).enumerate()
							{
								// Only the simulators of the target that are a-targets have a-predecessors.
								let mut bits = simulators_word & a_targets_word;
								while bits != 0 {
									let index =
										row_index(symbol_row, word, bits.trailing_zeros() as usize);
									debug_assert!(index < num_rows);
									// SAFETY: `row_index` maps an a-target to one of the `num_rows` rows, and the
									//  predecessor words of a row lie in `predecessor_words` and below `num_words`.
									unsafe {
										let a_predecessors_row = a_predecessors.get_unchecked(
											index * num_words..(index + 1) * num_words,
										);
										let begin = *predecessor_word_begin.get_unchecked(index);
										let end = *predecessor_word_begin.get_unchecked(index + 1);
										if begin == end {
											for (m, &a) in
												matching.iter_mut().zip(a_predecessors_row)
											{
												*m |= a;
											}
										} else {
											for &w in predecessor_words.get_unchecked(begin..end) {
												let w = w as usize;
												debug_assert!(w < num_words);
												*matching.get_unchecked_mut(w) |=
													*a_predecessors_row.get_unchecked(w);
											}
										}
									}
									bits &= bits - 1;
								}
							}
						}
						matching
					};
					for (r, &m) in row.iter_mut().zip(matching) {
						*r &= m;
					}
				}
			}
			let p_row = &mut simulators[p * num_words..(p + 1) * num_words];
			if row != *p_row {
				p_row.copy_from_slice(&row);
				simulators_version[p] = if has_other_simulator(&row, p) {
					simulators_version[p] + 1
				} else {
					0
				};
				for &predecessor in &predecessors[p] {
					let predecessor = predecessor as usize;
					if simulators_version[predecessor] != 0 && !is_to_check[predecessor] {
						is_to_check[predecessor] = true;
						to_check.push(predecessor as State);
					}
				}
			}
		}
	}
}

/// libmata's `simulation::bit_row_fw_direct_simulation` for an NFA: the forward direct simulation of `aut`, in
/// which a final state is simulated only by final states.
///
/// The greatest fixpoint on a row of bit words per state, refining the whole row of a state at once: `q` can
/// match the transition `p -a-> t` only if `q` is an a-predecessor of a state that simulates `t`.
#[must_use]
pub fn bit_row_fw_direct_simulation(aut: &Nfa) -> BitRowRelation {
	bit_row_fw_direct_simulation_with_levels(aut, &[])
}

/// [`bit_row_fw_direct_simulation`] for a transducer whose states have `levels` (libmata's
/// `simulation::bit_row_fw_direct_simulation(aut, levels)`): a state is simulated only by states on its level.
/// Empty `levels` relate states on any levels.
///
/// # Panics
///
/// When `levels` is nonempty and shorter than the states.
#[must_use]
#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
pub(super) fn bit_row_fw_direct_simulation_with_levels(
	aut: &Nfa,
	levels: &[Level],
) -> BitRowRelation {
	let num_states = aut.num_states();
	let num_words = num_states.div_ceil(64);
	let mut symbols: Vec<u32> = Vec::new();
	for q in 0..num_states {
		for symbol_post in aut.delta.state_post(q as State).iter() {
			// A symbol post without targets is no transition: it neither needs a match nor matches one.
			if !symbol_post.targets.is_empty() {
				symbols.push(symbol_post.symbol);
			}
		}
	}
	symbols.sort_unstable();
	symbols.dedup();
	let index_of = |symbol: u32| symbols.partition_point(|&other| other < symbol);
	// The states with a transition to each state.
	let mut predecessors: Vec<Vec<State>> = vec![Vec::new(); num_states];
	// The index of the symbol of each non-empty symbol post of each state.
	let mut symbol_indices: Vec<Vec<usize>> = vec![Vec::new(); num_states];
	let mut final_states = vec![0u64; num_words];
	// The row index_of(a) holds the states with a transition over a.
	let mut with_symbol = vec![0u64; symbols.len() * num_words];
	// The row index_of(a) holds the states with a transition over a to them.
	let mut a_targets = vec![0u64; symbols.len() * num_words];
	for (q, indices) in symbol_indices.iter_mut().enumerate() {
		if aut.final_.contains(q as State) {
			set_bit(&mut final_states, q);
		}
		let post = aut.delta.state_post(q as State);
		indices.reserve(post.len());
		for symbol_post in post.iter() {
			if symbol_post.targets.is_empty() {
				continue;
			}
			let symbol_index = index_of(symbol_post.symbol);
			indices.push(symbol_index);
			let range = symbol_index * num_words..(symbol_index + 1) * num_words;
			set_bit(&mut with_symbol[range.clone()], q);
			let a_targets_row = &mut a_targets[range];
			for &target in &symbol_post.targets {
				set_bit(a_targets_row, target as usize);
				predecessors[target as usize].push(q as State);
			}
		}
	}
	// The row p holds the states q that simulate p. It starts with the states that are final if p is and have a
	//  transition over every symbol p has one over.
	let mut simulators = vec![0u64; num_states * num_words];
	// A zero version marks a reflexive-only row: it never changes again.
	let mut simulators_version = vec![1u32; num_states];
	let tail_mask = !0u64 >> ((64 - num_states % 64) % 64);
	let (level_rows, level_states) = level_masks(levels, num_states, num_words);
	for p in 0..num_states {
		let row = &mut simulators[p * num_words..(p + 1) * num_words];
		if aut.final_.contains(p as State) {
			row.copy_from_slice(&final_states);
		} else {
			row.fill(!0);
			row[num_words - 1] = tail_mask;
		}
		if let Some(&level_row) = level_rows.get(p) {
			let same_level = &level_states[level_row * num_words..(level_row + 1) * num_words];
			for (r, &w) in row.iter_mut().zip(same_level) {
				*r &= w;
			}
		}
		for &symbol_index in &symbol_indices[p] {
			let with_this_symbol =
				&with_symbol[symbol_index * num_words..(symbol_index + 1) * num_words];
			for (r, &w) in row.iter_mut().zip(with_this_symbol) {
				*r &= w;
			}
		}
		if !has_other_simulator(row, p) {
			simulators_version[p] = 0;
		}
	}

	// Rows of a-predecessors for every symbol and state are indexed directly unless they are many; then only
	//  the a-targets get a row, at most one per transition.
	let num_target_rows: usize = a_targets
		.iter()
		.map(|word| word.count_ones() as usize)
		.sum();
	let refinement = Refinement {
		aut,
		num_states,
		num_words,
		predecessors: &predecessors,
		symbol_indices: &symbol_indices,
		a_targets: &a_targets,
		num_target_rows,
		simulators: &mut simulators,
		simulators_version: &mut simulators_version,
	};
	let num_dense_rows = symbols.len() * num_states;
	if num_dense_rows * num_words <= DENSE_WORDS
		|| num_dense_rows <= DENSE_ROWS_PER_TARGET * num_target_rows
	{
		refinement.refine(
			|symbol_row, word, bit| symbol_row * num_states + word * 64 + bit,
			num_dense_rows,
		);
	} else {
		// The rows of the states in the word w of the row index_of(a) of a_targets start at
		//  first_row[index_of(a) * num_words + w], in the order of the states.
		let mut first_row = vec![0usize; a_targets.len()];
		// The rank of each set bit of a_targets within its word.
		let mut ranks = vec![0u8; a_targets.len() * 64];
		let mut next_row = 0usize;
		for (word, &bits) in a_targets.iter().enumerate() {
			first_row[word] = next_row;
			let mut bits = bits;
			while bits != 0 {
				ranks[word * 64 + bits.trailing_zeros() as usize] =
					(next_row - first_row[word]) as u8;
				next_row += 1;
				bits &= bits - 1;
			}
		}
		refinement.refine(
			|symbol_row, word, bit| {
				let symbol_word = symbol_row * num_words + word;
				debug_assert!(symbol_word < first_row.len() && bit < 64);
				// SAFETY: the refinement asks only for the bits of a-targets, of a symbol row and a word of it.
				unsafe {
					first_row.get_unchecked(symbol_word)
						+ *ranks.get_unchecked(symbol_word * 64 + bit) as usize
				}
			},
			num_target_rows,
		);
	}

	BitRowRelation {
		num_states,
		num_words,
		rows: simulators,
	}
}
