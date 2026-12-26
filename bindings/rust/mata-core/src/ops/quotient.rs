//! Left and right quotients of a language by another (libmata's `left_quotient` and `right_quotient` of
//! `src/nfa/language-quotient.cc`).
//!
//! Both explore pairs (state of the word automaton, state of `nfa`) of the product without building it: the
//! left quotient forward from the initial states of `nfa` over the prefixes, the right quotient backward from
//! its final states over the reverted suffixes.

use std::collections::VecDeque;

use hashbrown::HashTable;

use super::structural::revert;
use crate::hash::hash_mix;
use crate::{Nfa, SparseSet, State, StatePost, Symbol, SymbolPost};

/// The pairs of the traversal: which are visited, and which wait to be expanded, in batches per state of
/// `nfa`.
trait PairStore {
	fn new(words_num_states: usize, nfa_num_states: usize) -> Self;
	/// Marks the pair visited and pending; returns whether it was not visited before.
	fn visit(&mut self, words_state: State, nfa_state: State) -> bool;
	/// Takes the pending pairs of one state of `nfa`, their states of the word automaton into `batch`;
	/// returns the state, or `None` when no pair is pending.
	fn take_batch(&mut self, batch: &mut Vec<State>) -> Option<State>;
}

/// Two bit rows per state of `nfa`, a bit per state of the word automaton: the visited pairs, then the pending
/// ones (libmata's `BitMatrixPairStore`). A state of `nfa` is queued once per batch, first in first out.
struct BitMatrixPairStore {
	row_words: usize,
	/// Zeroed lazily by the allocator: rows of states of `nfa` never reached cost nothing.
	bits: Vec<u64>,
	queued: Vec<bool>,
	worklist: VecDeque<State>,
}

impl BitMatrixPairStore {
	fn words_per_row(words_num_states: usize) -> usize {
		words_num_states.div_ceil(64)
	}

	fn num_bytes(words_num_states: usize, nfa_num_states: usize) -> usize {
		nfa_num_states
			.saturating_mul(2 * Self::words_per_row(words_num_states))
			.saturating_mul(size_of::<u64>())
	}
}

impl PairStore for BitMatrixPairStore {
	fn new(words_num_states: usize, nfa_num_states: usize) -> Self {
		let row_words = Self::words_per_row(words_num_states);
		BitMatrixPairStore {
			row_words,
			bits: vec![0; nfa_num_states * 2 * row_words],
			queued: vec![false; nfa_num_states],
			worklist: VecDeque::new(),
		}
	}

	#[inline]
	fn visit(&mut self, words_state: State, nfa_state: State) -> bool {
		let visited = nfa_state as usize * 2 * self.row_words + words_state as usize / 64;
		let bit = 1u64 << (words_state % 64);
		if self.bits[visited] & bit != 0 {
			return false;
		}
		self.bits[visited] |= bit;
		self.bits[visited + self.row_words] |= bit;
		let queued = &mut self.queued[nfa_state as usize];
		if !*queued {
			*queued = true;
			self.worklist.push_back(nfa_state);
		}
		true
	}

	#[inline]
	fn take_batch(&mut self, batch: &mut Vec<State>) -> Option<State> {
		let nfa_state = self.worklist.pop_front()?;
		self.queued[nfa_state as usize] = false;
		batch.clear();
		let pending = (nfa_state as usize * 2 + 1) * self.row_words;
		for (word, bits) in self.bits[pending..pending + self.row_words]
			.iter_mut()
			.enumerate()
		{
			let mut bits = std::mem::take(bits);
			while bits != 0 {
				batch.push((word * 64) as State + bits.trailing_zeros());
				bits &= bits - 1;
			}
		}
		Some(nfa_state)
	}
}

/// The pairs in a hash table and the pending ones on a stack, for automata too large for the bit matrix
/// (libmata's `HashPairStore`).
struct HashPairStore {
	visited: HashTable<u64>,
	pending: Vec<(State, State)>,
}

impl PairStore for HashPairStore {
	fn new(_: usize, _: usize) -> Self {
		HashPairStore {
			visited: HashTable::new(),
			pending: Vec::new(),
		}
	}

	fn visit(&mut self, words_state: State, nfa_state: State) -> bool {
		let key = (u64::from(words_state) << 32) | u64::from(nfa_state);
		let hash = hash_mix(key);
		if self.visited.find(hash, |&k| k == key).is_some() {
			return false;
		}
		self.visited.insert_unique(hash, key, |&k| hash_mix(k));
		self.pending.push((words_state, nfa_state));
		true
	}

	fn take_batch(&mut self, batch: &mut Vec<State>) -> Option<State> {
		let &(_, nfa_state) = self.pending.last()?;
		batch.clear();
		while let Some(&(words_state, state)) = self.pending.last()
			&& state == nfa_state
		{
			batch.push(words_state);
			self.pending.pop();
		}
		Some(nfa_state)
	}
}

/// The bit matrix is used while it takes at most this many bytes, the hash table otherwise.
const MAX_BIT_MATRIX_BYTES: usize = 200_000_000;

/// The index of the first epsilon symbol post: epsilons sort after every normal symbol.
#[inline]
fn first_epsilon_index(post: &[SymbolPost], first_epsilon: Symbol) -> usize {
	post.iter()
		.rposition(|entry| entry.symbol < first_epsilon)
		.map_or(0, |index| index + 1)
}

/// What the traversal reads of the word automaton.
struct Words<'a> {
	aut: &'a Nfa,
	useful: Vec<bool>,
	first_epsilon: Symbol,
}

/// The pair store and the states of `nfa` paired with a final state of the word automaton.
struct Explorer<'a, S> {
	pairs: S,
	result: SparseSet,
	words_final: &'a SparseSet,
}

impl<S: PairStore> Explorer<'_, S> {
	// A closure here stayed outlined and cost a third of the traversal.
	#[inline]
	fn visit(&mut self, words_state: State, nfa_state: State) {
		if self.pairs.visit(words_state, nfa_state) && self.words_final.contains(words_state) {
			self.result.insert(nfa_state);
		}
	}
}

/// How `nfa` moves from the state of a batch of pairs.
trait NfaMoves {
	fn expand<S: PairStore>(
		&self,
		nfa_state: State,
		batch: &[State],
		words: &Words<'_>,
		explorer: &mut Explorer<'_, S>,
	);
}

/// `nfa` along its transitions (libmata's `ForwardMoves`).
struct ForwardMoves<'a>(&'a Nfa);

impl NfaMoves for ForwardMoves<'_> {
	fn expand<S: PairStore>(
		&self,
		nfa_source: State,
		batch: &[State],
		words: &Words<'_>,
		explorer: &mut Explorer<'_, S>,
	) {
		let nfa_post: &StatePost = self.0.delta.state_post(nfa_source);
		let nfa_epsilon = first_epsilon_index(nfa_post, words.first_epsilon);
		// Epsilons move one side only.
		for epsilon_post in &nfa_post[nfa_epsilon..] {
			for &nfa_target in &epsilon_post.targets {
				for &words_source in batch {
					explorer.visit(words_source, nfa_target);
				}
			}
		}
		let nfa_post = &nfa_post[..nfa_epsilon];
		for &words_source in batch {
			let words_post = words.aut.delta.state_post(words_source);
			let words_post = &words_post[..first_epsilon_index(words_post, words.first_epsilon)];
			// Shared symbols: a two-pointer merge over both sorted posts.
			let (mut at_words, mut at_nfa) = (0, 0);
			while at_words < words_post.len() && at_nfa < nfa_post.len() {
				let (words_symbol_post, nfa_symbol_post) =
					(&words_post[at_words], &nfa_post[at_nfa]);
				if words_symbol_post.symbol < nfa_symbol_post.symbol {
					at_words += 1;
					continue;
				}
				if nfa_symbol_post.symbol < words_symbol_post.symbol {
					at_nfa += 1;
					continue;
				}
				for &words_target in &words_symbol_post.targets {
					if !words.useful[words_target as usize] {
						continue;
					}
					for &nfa_target in &nfa_symbol_post.targets {
						explorer.visit(words_target, nfa_target);
					}
				}
				at_words += 1;
				at_nfa += 1;
			}
		}
	}
}

/// `std::sort`'s permutation of equivalent moves is observable in the quotient's `SparseSet` insertion order.
/// Keep the libstdc++ introsort behavior rather than Rust's different unstable-sort tie permutation.
const INTROSORT_THRESHOLD: usize = 16;

fn unguarded_linear_insert(moves: &mut [(Symbol, State)], mut last: usize) {
	let value = moves[last];
	while value.0 < moves[last - 1].0 {
		moves[last] = moves[last - 1];
		last -= 1;
	}
	moves[last] = value;
}

fn insertion_sort(moves: &mut [(Symbol, State)]) {
	for i in 1..moves.len() {
		if moves[i].0 < moves[0].0 {
			let value = moves[i];
			moves[..=i].rotate_right(1);
			moves[0] = value;
		} else {
			unguarded_linear_insert(moves, i);
		}
	}
}

fn move_median_to_first(moves: &mut [(Symbol, State)], a: usize, b: usize, c: usize) {
	let median = if moves[a].0 < moves[b].0 {
		if moves[b].0 < moves[c].0 {
			b
		} else if moves[a].0 < moves[c].0 {
			c
		} else {
			a
		}
	} else if moves[a].0 < moves[c].0 {
		a
	} else if moves[b].0 < moves[c].0 {
		c
	} else {
		b
	};
	moves.swap(0, median);
}

fn unguarded_partition_pivot(moves: &mut [(Symbol, State)]) -> usize {
	let mid = moves.len() / 2;
	move_median_to_first(moves, 1, mid, moves.len() - 1);
	let pivot = moves[0].0;
	let mut first = 1;
	let mut last = moves.len();
	loop {
		while moves[first].0 < pivot {
			first += 1;
		}
		last -= 1;
		while pivot < moves[last].0 {
			last -= 1;
		}
		if first >= last {
			return first;
		}
		moves.swap(first, last);
		first += 1;
	}
}

fn push_heap(moves: &mut [(Symbol, State)], mut hole: usize, top: usize, value: (Symbol, State)) {
	while hole > top {
		let parent = (hole - 1) / 2;
		if moves[parent].0 >= value.0 {
			break;
		}
		moves[hole] = moves[parent];
		hole = parent;
	}
	moves[hole] = value;
}

fn adjust_heap(moves: &mut [(Symbol, State)], mut hole: usize, value: (Symbol, State)) {
	let top = hole;
	let len = moves.len();
	let mut second_child = hole;
	while second_child < (len - 1) / 2 {
		second_child = 2 * (second_child + 1);
		if moves[second_child].0 < moves[second_child - 1].0 {
			second_child -= 1;
		}
		moves[hole] = moves[second_child];
		hole = second_child;
	}
	if len.is_multiple_of(2) && second_child == (len - 2) / 2 {
		second_child = 2 * (second_child + 1);
		moves[hole] = moves[second_child - 1];
		hole = second_child - 1;
	}
	push_heap(moves, hole, top, value);
}

fn heap_sort(moves: &mut [(Symbol, State)]) {
	if moves.len() < 2 {
		return;
	}
	let mut parent = (moves.len() - 2) / 2;
	loop {
		let value = moves[parent];
		adjust_heap(moves, parent, value);
		if parent == 0 {
			break;
		}
		parent -= 1;
	}
	for end in (1..moves.len()).rev() {
		let value = moves[end];
		moves[end] = moves[0];
		adjust_heap(&mut moves[..end], 0, value);
	}
}

fn introsort_loop(mut moves: &mut [(Symbol, State)], mut depth_limit: usize) {
	while moves.len() > INTROSORT_THRESHOLD {
		if depth_limit == 0 {
			heap_sort(moves);
			return;
		}
		depth_limit -= 1;
		let cut = unguarded_partition_pivot(moves);
		introsort_loop(&mut moves[cut..], depth_limit);
		moves = &mut moves[..cut];
	}
}

fn libstdcpp_sort(moves: &mut [(Symbol, State)]) {
	if moves.is_empty() {
		return;
	}
	let depth_limit = 2 * (usize::BITS - 1 - moves.len().leading_zeros()) as usize;
	introsort_loop(moves, depth_limit);
	if moves.len() > INTROSORT_THRESHOLD {
		insertion_sort(&mut moves[..INTROSORT_THRESHOLD]);
		for i in INTROSORT_THRESHOLD..moves.len() {
			unguarded_linear_insert(moves, i);
		}
	} else {
		insertion_sort(moves);
	}
}

/// `nfa` against its transitions, over a flat index of the predecessors of every state, sorted by symbol
/// (libmata's `BackwardMoves`).
struct BackwardMoves {
	/// The predecessors of a state are the moves from its offset up to the offset of the next state.
	offsets: Vec<usize>,
	/// (symbol, source) of every transition, grouped by target.
	moves: Vec<(Symbol, State)>,
}

impl BackwardMoves {
	fn new(nfa: &Nfa) -> Self {
		let mut offsets = vec![0usize; nfa.num_states() + 1];
		let posts = nfa.delta.posts();
		for post in posts {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					offsets[target as usize + 1] += 1;
				}
			}
		}
		for state in 1..offsets.len() {
			offsets[state] += offsets[state - 1];
		}
		let mut moves = vec![(0, 0); offsets[offsets.len() - 1]];
		let mut next_move = offsets[..offsets.len() - 1].to_vec();
		for (source, post) in posts.iter().enumerate() {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					let at = &mut next_move[target as usize];
					moves[*at] = (symbol_post.symbol, source as State);
					*at += 1;
				}
			}
		}
		// The equivalent-move permutation determines the quotient's observable final-state insertion order.
		for row in offsets.windows(2) {
			libstdcpp_sort(&mut moves[row[0]..row[1]]);
		}
		BackwardMoves { offsets, moves }
	}
}

impl NfaMoves for BackwardMoves {
	fn expand<S: PairStore>(
		&self,
		nfa_target: State,
		batch: &[State],
		words: &Words<'_>,
		explorer: &mut Explorer<'_, S>,
	) {
		let moves =
			&self.moves[self.offsets[nfa_target as usize]..self.offsets[nfa_target as usize + 1]];
		// Epsilon moves sort last, so splitting them off keeps the visiting order.
		let (symbol_moves, epsilon_moves) =
			moves.split_at(moves.partition_point(|&(symbol, _)| symbol < words.first_epsilon));
		for &words_source in batch {
			let words_post = words.aut.delta.state_post(words_source);
			let mut rest = &words_post[..first_epsilon_index(words_post, words.first_epsilon)];
			for &(symbol, nfa_source) in symbol_moves {
				while let [first, tail @ ..] = rest
					&& first.symbol < symbol
				{
					rest = tail;
				}
				let Some(words_symbol_post) = rest.first() else {
					break;
				};
				if words_symbol_post.symbol != symbol {
					continue;
				}
				for &words_target in &words_symbol_post.targets {
					if words.useful[words_target as usize] {
						explorer.visit(words_target, nfa_source);
					}
				}
			}
			// Epsilons move one side only.
			for &(_, nfa_source) in epsilon_moves {
				explorer.visit(words_source, nfa_source);
			}
		}
	}
}

/// The states of `nfa` paired with a final state of the word automaton in the pairs reachable from the
/// pairs of its initial states and the states `nfa_start` (libmata's `explore_pairs`).
fn explore_pairs_with<S: PairStore>(
	nfa_moves: &impl NfaMoves,
	nfa_num_states: usize,
	nfa_start: &SparseSet,
	words: &Words<'_>,
) -> SparseSet {
	let mut explorer = Explorer {
		pairs: S::new(words.aut.num_states(), nfa_num_states),
		result: SparseSet::new(),
		words_final: &words.aut.final_,
	};

	for words_initial in &words.aut.initial {
		if !words.useful[words_initial as usize] {
			continue;
		}
		for nfa_start_state in nfa_start {
			explorer.visit(words_initial, nfa_start_state);
		}
	}

	let mut batch: Vec<State> = Vec::new();
	while let Some(nfa_state) = explorer.pairs.take_batch(&mut batch) {
		for &words_source in &batch {
			let words_post = words.aut.delta.state_post(words_source);
			for epsilon_post in &words_post[first_epsilon_index(words_post, words.first_epsilon)..]
			{
				for &words_target in &epsilon_post.targets {
					if words.useful[words_target as usize] {
						explorer.visit(words_target, nfa_state);
					}
				}
			}
		}
		nfa_moves.expand(nfa_state, &batch, words, &mut explorer);
	}
	explorer.result
}

fn explore_pairs(
	nfa_moves: &impl NfaMoves,
	nfa_num_states: usize,
	nfa_start: &SparseSet,
	words: &Nfa,
	first_epsilon: Symbol,
) -> SparseSet {
	let words_num_states = words.num_states();
	if nfa_num_states == 0 || words_num_states == 0 {
		return SparseSet::new();
	}
	let words = Words {
		aut: words,
		useful: words.get_useful_states(),
		first_epsilon,
	};
	if BitMatrixPairStore::num_bytes(words_num_states, nfa_num_states) <= MAX_BIT_MATRIX_BYTES {
		explore_pairs_with::<BitMatrixPairStore>(nfa_moves, nfa_num_states, nfa_start, &words)
	} else {
		explore_pairs_with::<HashPairStore>(nfa_moves, nfa_num_states, nfa_start, &words)
	}
}

/// The language of `nfa` with a word of `prefixes` removed from the front of each word: `nfa` started from
/// the states it reaches by reading a word of `prefixes` (libmata's `left_quotient`). Symbols from
/// `first_epsilon` up are epsilons: each moves one automaton only.
#[must_use]
pub fn left_quotient(nfa: &Nfa, prefixes: &Nfa, first_epsilon: Symbol) -> Nfa {
	let initial = explore_pairs(
		&ForwardMoves(nfa),
		nfa.num_states(),
		&nfa.initial,
		prefixes,
		first_epsilon,
	);
	Nfa {
		delta: nfa.delta.clone(),
		initial,
		final_: nfa.final_.clone(),
	}
}

/// The language of `nfa` with a word of `suffixes` removed from the end of each word: `nfa` accepting in the
/// states from which it accepts a word of `suffixes` (libmata's `right_quotient`). Symbols from
/// `first_epsilon` up are epsilons: each moves one automaton only.
#[must_use]
pub fn right_quotient(nfa: &Nfa, suffixes: &Nfa, first_epsilon: Symbol) -> Nfa {
	// Reverting the usually small suffixes is cheap; `nfa` moves backward over its predecessor index.
	let final_ = explore_pairs(
		&BackwardMoves::new(nfa),
		nfa.num_states(),
		&nfa.final_,
		&revert(suffixes),
		first_epsilon,
	);
	Nfa {
		delta: nfa.delta.clone(),
		initial: nfa.initial.clone(),
		final_,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::EPSILON;

	fn word(symbols: &[Symbol]) -> Nfa {
		let mut aut = Nfa::with_states(symbols.len() + 1);
		aut.initial.insert(0);
		aut.final_.insert(symbols.len() as State);
		for (state, &symbol) in symbols.iter().enumerate() {
			aut.add_transition(state as State, symbol, state as State + 1);
		}
		aut
	}

	#[test]
	fn quotients_of_a_word() {
		let abc = word(&[1, 2, 3]);
		let left = left_quotient(&abc, &word(&[1]), EPSILON);
		assert_eq!(left.initial.as_slice(), &[1]);
		let right = right_quotient(&abc, &word(&[2, 3]), EPSILON);
		assert_eq!(right.final_.as_slice(), &[1]);
		let none = left_quotient(&abc, &word(&[2]), EPSILON);
		assert!(none.initial.is_empty());
	}

	#[test]
	fn both_pair_stores_find_the_same_states() {
		let mut aut = word(&[1, 1, 2, 1]);
		aut.add_transition(2, EPSILON, 0);
		let prefixes = word(&[1, 1]);
		let words = Words {
			aut: &prefixes,
			useful: prefixes.get_useful_states(),
			first_epsilon: EPSILON,
		};
		let moves = ForwardMoves(&aut);
		let mut bits = explore_pairs_with::<BitMatrixPairStore>(
			&moves,
			aut.num_states(),
			&aut.initial,
			&words,
		);
		let mut hash =
			explore_pairs_with::<HashPairStore>(&moves, aut.num_states(), &aut.initial, &words);
		bits.sort();
		hash.sort();
		assert_eq!(bits.as_slice(), &[0, 2]);
		assert_eq!(hash.as_slice(), &[0, 2]);
	}
}
