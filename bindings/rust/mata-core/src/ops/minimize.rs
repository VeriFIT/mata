//! Hopcroft's minimization of a trimmed DFA (libmata's `algorithms::minimize_hopcroft`) and the quotient by the
//! bisimulation it computes (the bisimulation path of libmata's `algorithms::reduce_simulation`).
//!
//! Both build on libmata's `RefinablePartition` and `refine_by_hopcroft` (`src/nfa/operations.cc`), ported with the
//! same layout and split order, which determine the numbering of the results.

use std::fmt;

use hashbrown::HashTable;

use crate::hash::hash_mix;
use crate::{Delta, Nfa, State, StatePost, Symbol, SymbolPost};

/// An element of a [`RefinablePartition`]: a state, or the index of a transition in the flattened delta.
pub trait Element: Copy + Eq {
	/// The "no next element" sentinel, the largest value of the type.
	const NO_MORE_ELEMENTS: Self;
	/// The element as an index.
	fn index(self) -> usize;
}

impl Element for u32 {
	const NO_MORE_ELEMENTS: Self = u32::MAX;
	#[inline]
	fn index(self) -> usize {
		self as usize
	}
}

impl Element for usize {
	const NO_MORE_ELEMENTS: Self = usize::MAX;
	#[inline]
	fn index(self) -> usize {
		self
	}
}

/// Where an element is: the index of its set and its location in the elements vector.
#[derive(Clone, Copy, Debug, Default)]
struct ElementInfo {
	set: usize,
	location: usize,
}

/// Indices into the elements vector: the first element of a set, the element after its marked elements, and the
/// element after its last element.
#[derive(Clone, Copy, Debug, Default)]
struct SetBounds {
	first: usize,
	mid: usize,
	end: usize,
}

/// libmata's `RefinablePartition<T>`: a partition of elements stored contiguously per set, with marking and
/// splitting by the marks.
#[derive(Clone, Debug)]
pub struct RefinablePartition<T> {
	/// The number of sets in the partition.
	pub num_sets: usize,
	/// All elements, those of a set contiguous.
	elems: Vec<T>,
	/// The set and the location of each element.
	info: Vec<ElementInfo>,
	/// The bounds of each set.
	bounds: Vec<SetBounds>,
}

impl<T: Element> RefinablePartition<T> {
	/// The index of the set of `e`.
	#[must_use]
	#[inline]
	pub fn set_of(&self, e: T) -> usize {
		self.info[e.index()].set
	}

	/// The number of elements across all sets.
	#[must_use]
	#[inline]
	pub fn size(&self) -> usize {
		self.elems.len()
	}

	/// The number of elements of the set `s`.
	#[must_use]
	#[inline]
	pub fn size_of_set(&self, s: usize) -> usize {
		self.bounds[s].end - self.bounds[s].first
	}

	/// The first element of the set `s`.
	#[must_use]
	#[inline]
	pub fn get_first(&self, s: usize) -> T {
		self.elems[self.bounds[s].first]
	}

	/// The element after `e` in its set, or [`Element::NO_MORE_ELEMENTS`].
	#[must_use]
	#[inline]
	pub fn get_next(&self, e: T) -> T {
		let e_info = self.info[e.index()];
		if e_info.location + 1 >= self.bounds[e_info.set].end {
			return T::NO_MORE_ELEMENTS;
		}
		self.elems[e_info.location + 1]
	}

	/// Marks `e`, moving it to the marked first part of its set.
	#[inline]
	pub fn mark(&mut self, e: T) {
		let e_info = self.info[e.index()];
		let e_set_mid = &mut self.bounds[e_info.set].mid;
		let e_loc = e_info.location;
		if e_loc >= *e_set_mid {
			let mid = *e_set_mid;
			let moved = self.elems[mid];
			self.elems[e_loc] = moved;
			self.info[moved.index()].location = e_loc;
			self.elems[mid] = e;
			self.info[e.index()].location = mid;
			*e_set_mid += 1;
		}
	}

	/// Whether the set `s` has no marked element.
	#[must_use]
	#[inline]
	pub fn has_no_marks(&self, s: usize) -> bool {
		self.bounds[s].mid == self.bounds[s].first
	}

	/// Splits the set `s` into its unmarked elements, which keep the index `s`, and its marked elements, which get
	/// a new index, returned; `None` when all or no elements are marked. Clears the marks.
	pub fn split(&mut self, s: usize) -> Option<usize> {
		let s_bounds = &mut self.bounds[s];
		if s_bounds.mid == s_bounds.end {
			s_bounds.mid = s_bounds.first;
		}
		if s_bounds.mid == s_bounds.first {
			return None;
		}
		let marked = SetBounds {
			first: s_bounds.first,
			mid: s_bounds.first,
			end: s_bounds.mid,
		};
		s_bounds.first = s_bounds.mid;
		let new_set = self.num_sets;
		self.bounds[new_set] = marked;
		for &e in &self.elems[marked.first..marked.end] {
			self.info[e.index()].set = new_set;
		}
		self.num_sets += 1;
		Some(new_set)
	}
}

impl RefinablePartition<State> {
	/// The partition of the states `0..num_states` into one set.
	#[must_use]
	pub fn of_states(num_states: usize) -> Self {
		let mut bounds = vec![SetBounds::default(); num_states];
		if let Some(first) = bounds.first_mut() {
			*first = SetBounds {
				first: 0,
				mid: 0,
				end: num_states,
			};
		}
		RefinablePartition {
			num_sets: 1,
			elems: (0..num_states as State).collect(),
			info: (0..num_states)
				.map(|e| ElementInfo {
					set: 0,
					location: e,
				})
				.collect(),
			bounds,
		}
	}
}

impl RefinablePartition<usize> {
	/// The partition of the transitions of `delta`, by their indices in the flattened delta, into one set per
	/// symbol, the sets numbered in the order the symbols first occur and filled from the back (libmata's
	/// counting sort).
	///
	/// # Panics
	///
	/// Never: the second pass looks up only symbols the first pass counted.
	#[must_use]
	pub fn of_transitions(delta: &Delta) -> Self {
		let mut num_sets = 0;
		let mut num_transitions = 0;
		let mut counts: Vec<usize> = Vec::new();
		// libmata's `std::unordered_map<Symbol, size_t>`, used for lookups only.
		let mut symbol_map: HashTable<(Symbol, usize)> = HashTable::new();
		let hash = |symbol: Symbol| hash_mix(u64::from(symbol));
		for state_post in delta.posts() {
			for symbol_post in state_post.iter() {
				let count = symbol_post.targets.len();
				if count == 0 {
					continue;
				}
				let symbol = symbol_post.symbol;
				if let Some(&(_, index)) = symbol_map.find(hash(symbol), |&(s, _)| s == symbol) {
					counts[index] += count;
				} else {
					symbol_map.insert_unique(hash(symbol), (symbol, num_sets), |&(s, _)| hash(s));
					num_sets += 1;
					counts.push(count);
				}
				num_transitions += count;
			}
		}

		let mut elems = vec![0; num_transitions];
		let mut info = vec![ElementInfo::default(); num_transitions];
		let mut bounds = vec![SetBounds::default(); num_transitions];
		let mut first = 0;
		for (set_bounds, &count) in bounds.iter_mut().zip(&counts) {
			*set_bounds = SetBounds {
				first,
				mid: first + count,
				end: first + count,
			};
			first += count;
		}

		// Fill the sets from the back; `mid`, decremented before use, is the next location.
		let mut trans_idx = 0;
		for state_post in delta.posts() {
			for symbol_post in state_post.iter() {
				if symbol_post.targets.is_empty() {
					continue;
				}
				let symbol = symbol_post.symbol;
				let &(_, a_idx) = symbol_map
					.find(hash(symbol), |&(s, _)| s == symbol)
					.expect("counted symbol");
				let a_bounds = &mut bounds[a_idx];
				for _ in 0..symbol_post.targets.len() {
					a_bounds.mid -= 1;
					let trans_loc = a_bounds.mid;
					elems[trans_loc] = trans_idx;
					info[trans_idx] = ElementInfo {
						set: a_idx,
						location: trans_loc,
					};
					trans_idx += 1;
				}
			}
		}

		RefinablePartition {
			num_sets,
			elems,
			info,
			bounds,
		}
	}

	/// The partition of transition indices into nonempty groups, preserving group order.
	pub(crate) fn of_groups(groups: Vec<Vec<usize>>) -> Self {
		let num_transitions = groups.iter().map(Vec::len).sum();
		let mut elems = Vec::with_capacity(num_transitions);
		let mut info = vec![ElementInfo::default(); num_transitions];
		let mut bounds = vec![SetBounds::default(); num_transitions];
		let mut num_sets = 0;
		for group in groups {
			if group.is_empty() {
				continue;
			}
			let first = elems.len();
			for transition in group.into_iter().rev() {
				info[transition] = ElementInfo {
					set: num_sets,
					location: elems.len(),
				};
				elems.push(transition);
			}
			bounds[num_sets] = SetBounds {
				first,
				mid: first,
				end: elems.len(),
			};
			num_sets += 1;
		}
		Self {
			num_sets,
			elems,
			info,
			bounds,
		}
	}
}

/// Hopcroft refinement over a supplied partition of flattened transitions (libmata's `refine_by_hopcroft`).
/// `trans_source_map` and `incoming_trans_idxs` use the same transition indices as the groups.
#[must_use]
pub(crate) fn refine_by_hopcroft_with_partition(
	num_states: usize,
	final_: &crate::SparseSet,
	mut trp: RefinablePartition<usize>,
	trans_source_map: &[State],
	incoming_trans_idxs: &[Vec<usize>],
) -> RefinablePartition<State> {
	let mut brp = RefinablePartition::of_states(num_states);
	let mut unready_splitters: Vec<usize> = Vec::new();
	let mut touched_blocks: Vec<usize> = Vec::new();
	let mut touched_splitters: Vec<usize> = Vec::new();

	// Splits the block `b` by its marked states and the splitters by the new blocks.
	let mut split_block = |brp: &mut RefinablePartition<State>,
	                       trp: &mut RefinablePartition<usize>,
	                       unready_splitters: &mut Vec<usize>,
	                       b: usize| {
		let Some(mut b_prime) = brp.split(b) else {
			return;
		};
		// It suffices to work with the smaller block.
		if brp.size_of_set(b) < brp.size_of_set(b_prime) {
			b_prime = b;
		}
		let mut q = brp.get_first(b_prime);
		while q != State::NO_MORE_ELEMENTS {
			for &trans_index in &incoming_trans_idxs[q as usize] {
				let splitter_idx = trp.set_of(trans_index);
				if trp.has_no_marks(splitter_idx) {
					touched_splitters.push(splitter_idx);
				}
				trp.mark(trans_index);
			}
			q = brp.get_next(q);
		}
		while let Some(splitter_idx) = touched_splitters.pop() {
			if let Some(splitter_prime) = trp.split(splitter_idx) {
				unready_splitters.push(splitter_prime);
			}
		}
	};

	unready_splitters.extend(0..trp.num_sets);

	// The first refinement separates the final states.
	for q in final_ {
		brp.mark(q);
	}
	split_block(&mut brp, &mut trp, &mut unready_splitters, 0);

	while let Some(splitter_idx) = unready_splitters.pop() {
		// Mark the sources of the transitions of the splitter.
		let mut trans_index = trp.get_first(splitter_idx);
		while trans_index != usize::NO_MORE_ELEMENTS {
			let q = trans_source_map[trans_index];
			let b_prime = brp.set_of(q);
			if brp.has_no_marks(b_prime) {
				touched_blocks.push(b_prime);
			}
			brp.mark(q);
			trans_index = trp.get_next(trans_index);
		}
		while let Some(b) = touched_blocks.pop() {
			split_block(&mut brp, &mut trp, &mut unready_splitters, b);
		}
	}
	brp
}

/// The coarsest partition of a deterministic automaton's states by Hopcroft refinement.
#[must_use]
pub fn refine_by_hopcroft(aut: &Nfa) -> RefinablePartition<State> {
	let trp = RefinablePartition::of_transitions(&aut.delta);
	let mut trans_source_map: Vec<State> = vec![0; trp.size()];
	let mut incoming_trans_idxs: Vec<Vec<usize>> = vec![Vec::new(); aut.num_states()];
	for (trans_idx, transition) in aut.delta.transitions().enumerate() {
		trans_source_map[trans_idx] = transition.source;
		incoming_trans_idxs[transition.target as usize].push(trans_idx);
	}
	refine_by_hopcroft_with_partition(
		aut.num_states(),
		&aut.final_,
		trp,
		&trans_source_map,
		&incoming_trans_idxs,
	)
}

/// The input of [`minimize_hopcroft`] is not deterministic (libmata throws `std::invalid_argument`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NondeterministicInput;

impl fmt::Display for NondeterministicInput {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(
			"mata::nfa::algorithms::minimize_hopcroft() requires a deterministic automaton; the refinement keeps one target per symbol post, so a nondeterministic input yields a different language. Call minimize_hopcroft_nondet(), use minimize() with algorithm=\"auto\" or \"hopcroft_nondet\", or determinize() and trim() the automaton first."
		)
	}
}

impl std::error::Error for NondeterministicInput {}

/// The minimal DFA of the trimmed DFA `dfa_trimmed`, its states the blocks of [`refine_by_hopcroft`] (libmata's
/// `algorithms::minimize_hopcroft`).
///
/// # Errors
///
/// [`NondeterministicInput`] when `dfa_trimmed` is not deterministic: several initial states, or, with a
/// transition, no single initial state or a symbol post without exactly one target.
pub fn minimize_hopcroft(dfa_trimmed: &Nfa) -> Result<Nfa, NondeterministicInput> {
	if dfa_trimmed.delta.is_empty() {
		// No symbol post to refine: the language follows from the initial and final states.
		if dfa_trimmed.initial.len() > 1 {
			return Err(NondeterministicInput);
		}
		return Ok(dfa_trimmed.clone());
	}
	if !dfa_trimmed.is_deterministic() {
		return Err(NondeterministicInput);
	}

	let brp = refine_by_hopcroft(dfa_trimmed);

	let mut result = Nfa::with_states(brp.num_sets);
	result
		.initial
		.insert(brp.set_of(dfa_trimmed.initial.as_slice()[0]) as State);
	for block_idx in 0..brp.num_sets {
		let q = brp.get_first(block_idx);
		if dfa_trimmed.final_.contains(q) {
			result.final_.insert(block_idx as State);
		}
		let mut_state_post = result.delta.mutable_state_post(block_idx as State);
		for symbol_post in dfa_trimmed.delta.state_post(q).iter() {
			debug_assert_eq!(symbol_post.targets.len(), 1);
			let target = brp.set_of(symbol_post.targets[0]) as State;
			mut_state_post.push(SymbolPost::single(symbol_post.symbol, target));
		}
	}
	Ok(result)
}

/// Whether every symbol post of `aut` has exactly one target and `aut` has a transition (libmata's
/// `has_one_target_posts`, the precondition of [`quotient_by_bisimulation`]).
#[must_use]
pub fn has_one_target_posts(aut: &Nfa) -> bool {
	let mut has_transition = false;
	for state_post in aut.delta.posts() {
		for symbol_post in state_post.iter() {
			if symbol_post.targets.len() != 1 {
				return false;
			}
			has_transition = true;
		}
	}
	has_transition
}

/// The quotient of `aut` by the bisimulation, the classes numbered in the order of their smallest states, and the
/// renaming of the states of `aut` to the classes (libmata's `quotient_by_bisimulation`).
///
/// Requires [`has_one_target_posts`]`(aut)`.
#[must_use]
pub fn quotient_by_bisimulation(aut: &Nfa) -> (Nfa, Vec<State>) {
	const UNSEEN: State = State::MAX;
	let brp = refine_by_hopcroft(aut);
	let num_states = aut.num_states();
	let mut reduced_of_block = vec![UNSEEN; brp.num_sets];
	let mut reduced: Vec<State> = Vec::with_capacity(num_states);
	let mut result = Nfa::new();
	for q in 0..num_states as State {
		let reduced_q = &mut reduced_of_block[brp.set_of(q)];
		if *reduced_q == UNSEEN {
			*reduced_q = result.add_state();
		}
		reduced.push(*reduced_q);
	}

	let mut is_built = vec![false; brp.num_sets];
	for q in 0..num_states as State {
		let reduced_q = reduced[q as usize];
		if aut.initial.contains(q) {
			result.initial.insert(reduced_q);
		}
		if is_built[reduced_q as usize] {
			continue;
		}
		is_built[reduced_q as usize] = true;
		if aut.final_.contains(q) {
			result.final_.insert(reduced_q);
		}
		let q_post = aut.delta.state_post(q);
		let reduced_post: &mut StatePost = result.delta.mutable_state_post(reduced_q);
		reduced_post.reserve(q_post.len());
		for symbol_post in q_post.iter() {
			reduced_post.push(SymbolPost::single(
				symbol_post.symbol,
				reduced[symbol_post.targets[0] as usize],
			));
		}
	}
	// The renaming of libmata's `StateRenaming` map, `q` to `reduced[q]` for every state.
	(result, reduced)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn dfa(
		num_states: usize,
		initial: State,
		finals: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nfa {
		let mut aut = Nfa::with_states(num_states);
		aut.initial.insert(initial);
		for &q in finals {
			aut.final_.insert(q);
		}
		for &(source, symbol, target) in transitions {
			aut.add_transition(source, symbol, target);
		}
		aut
	}

	#[test]
	fn transition_free_automaton_is_copied() {
		let aut = dfa(3, 1, &[1], &[]);
		let result = minimize_hopcroft(&aut).expect("deterministic");
		assert_eq!(result.num_states(), 3);
		assert_eq!(result.initial.as_slice(), &[1]);
		assert_eq!(result.final_.as_slice(), &[1]);
	}

	#[test]
	fn nondeterministic_input_is_rejected() {
		let mut aut = dfa(2, 0, &[1], &[(0, 0, 1)]);
		aut.add_transition(0, 0, 0);
		assert!(matches!(
			minimize_hopcroft(&aut),
			Err(NondeterministicInput)
		));
		let mut two_initial = dfa(2, 0, &[1], &[]);
		two_initial.initial.insert(1);
		assert!(matches!(
			minimize_hopcroft(&two_initial),
			Err(NondeterministicInput)
		));
	}

	#[test]
	fn equivalent_states_merge() {
		// a(a|b): states 1 and 2 are equivalent, as are the finals 3 and 4.
		let aut = dfa(
			5,
			0,
			&[3, 4],
			&[
				(0, 0, 1),
				(0, 1, 2),
				(1, 0, 3),
				(1, 1, 4),
				(2, 0, 3),
				(2, 1, 4),
			],
		);
		let result = minimize_hopcroft(&aut).expect("deterministic");
		assert_eq!(result.num_states(), 3);
		assert_eq!(result.delta.num_transitions(), 4);
		assert_eq!(result.final_.len(), 1);

		assert!(has_one_target_posts(&aut));
		let (quotient, renaming) = quotient_by_bisimulation(&aut);
		assert_eq!(quotient.num_states(), 3);
		assert_eq!(renaming, vec![0, 1, 1, 2, 2]);
		assert_eq!(quotient.initial.as_slice(), &[0]);
		assert_eq!(quotient.final_.as_slice(), &[2]);
	}

	#[test]
	fn one_target_posts_need_a_transition() {
		assert!(!has_one_target_posts(&Nfa::with_states(2)));
	}
}
