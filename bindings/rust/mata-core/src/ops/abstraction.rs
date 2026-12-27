//! Abstractions of abstract regular model checking: the finite-length abstraction (libmata's
//! `collapse_by_length`, Moore refinement for a bounded number of rounds) and the predicate abstraction
//! (`collapse_by_predicates` of `src/nfa/predicate-abstraction.cc`).
//!
//! Both orient the input (reverted for the backward direction), trim and determinize it, collapse the states
//! of the DFA into blocks numbered in the order of their smallest states, and return the trimmed quotient,
//! reverted back for the backward direction.

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use super::four_russians::determinize_four_russians;
use super::inclusion::used_symbols;
use super::structural::revert;
use crate::hash::{equal_sequences, hash_mix, hash_range};
use crate::{Nfa, State};

/// Which languages of the states [`collapse_by_length`] compares (libmata's `"languages"` parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Languages {
	/// The accepted words up to the length.
	Words,
	/// The traces, every word that has a run, up to the length.
	Traces,
}

/// Which way the abstractions read the words (libmata's `"direction"` parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
	/// Languages of suffixes: the states as they are.
	Forward,
	/// Languages of prefixes: the states of the reverted automaton.
	Backward,
}

/// Which states of the predicates [`collapse_by_predicates`] fingerprints with (libmata's `"granularity"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Granularity {
	/// Every state of a predicate sharing a suffix with the state of the DFA.
	States,
	/// Only the initial states of the predicates: their whole languages.
	Languages,
}

/// The automaton of the empty language with one non-final initial state.
fn empty_language() -> Nfa {
	let mut aut = Nfa::with_states(1);
	aut.initial.insert(0);
	aut
}

/// The oriented, trimmed `aut` determinized and trimmed, or `None` for the empty language; with `all_final`,
/// every state of the trimmed automaton is made final first.
fn oriented_dfa(aut: &Nfa, direction: Direction, all_final: bool) -> Option<Nfa> {
	let mut input = match direction {
		Direction::Forward => aut.clone(),
		Direction::Backward => revert(aut),
	};
	input.trim();
	if all_final {
		for state in 0..input.num_states() as State {
			input.final_.insert(state);
		}
	}
	let mut dfa = if input.is_deterministic() {
		input
	} else {
		determinize_four_russians(&input)
	};
	dfa.trim();
	(dfa.num_states() != 0).then_some(dfa)
}

/// The trimmed quotient of `dfa` by the blocks `block` of its states, reverted back for `Backward`.
fn quotient(dfa: &Nfa, block: &[State], num_blocks: usize, direction: Direction) -> Nfa {
	let mut quotient = Nfa::with_states(num_blocks);
	for state in &dfa.initial {
		quotient.initial.insert(block[state as usize]);
	}
	for state in &dfa.final_ {
		quotient.final_.insert(block[state as usize]);
	}
	for (source, post) in dfa.delta.posts().iter().enumerate() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				quotient
					.delta
					.add(block[source], symbol_post.symbol, block[target as usize]);
			}
		}
	}
	quotient.trim();
	match direction {
		Direction::Forward => quotient,
		Direction::Backward => revert(&quotient),
	}
}

/// Numbers sequences of states in the order they are first seen (libmata's `std::map` renumbering, whose
/// values are the map's size at insertion).
struct Renumbering {
	/// The sequences, back to back; the sequence of block `b` is `rows[starts[b]..starts[b + 1]]`.
	rows: Vec<u32>,
	starts: Vec<usize>,
	table: HashTable<(State, u64)>,
}

impl Renumbering {
	fn new() -> Self {
		Renumbering {
			rows: Vec::new(),
			starts: vec![0],
			table: HashTable::new(),
		}
	}

	fn clear(&mut self) {
		self.rows.clear();
		self.starts.truncate(1);
		self.table.clear();
	}

	fn len(&self) -> usize {
		self.starts.len() - 1
	}

	/// The block of the sequence pushed to `rows` since the last call: a new block if unseen, otherwise the
	/// old one, the sequence then popped again.
	fn number_pushed(&mut self) -> State {
		let start = self.starts[self.starts.len() - 1];
		let sequence = &self.rows[start..];
		let hash = hash_range(sequence);
		let (rows, starts) = (&self.rows, &self.starts);
		match self.table.entry(
			hash,
			|&(block, h)| {
				h == hash && rows[starts[block as usize]..starts[block as usize + 1]] == *sequence
			},
			|&(_, h)| h,
		) {
			Entry::Occupied(entry) => {
				let block = entry.get().0;
				self.rows.truncate(start);
				block
			}
			Entry::Vacant(entry) => {
				let block = (starts.len() - 1) as State;
				entry.insert((block, hash));
				self.starts.push(self.rows.len());
				block
			}
		}
	}
}

/// The finite-length abstraction `α_n`: the DFA of `aut` with states merged when they accept the same words
/// (or traces) up to `length`, by at most `length` rounds of Moore's refinement (libmata's
/// `collapse_by_length`).
#[must_use]
pub fn collapse_by_length(
	aut: &Nfa,
	length: usize,
	languages: Languages,
	direction: Direction,
) -> Nfa {
	let Some(mut dfa) = oriented_dfa(aut, direction, languages == Languages::Traces) else {
		return empty_language();
	};
	// Moore's rounds compare bounded languages exactly only on a complete DFA.
	let symbols = used_symbols(&dfa.delta);
	dfa.make_complete(&symbols, None);
	let num_states = dfa.num_states();

	// After round k, two states share a block iff their languages up to length k are equal.
	let mut block: Vec<State> = vec![0; num_states];
	let split_by_finality = !dfa.final_.is_empty() && dfa.final_.len() != num_states;
	if split_by_finality {
		for state in &dfa.final_ {
			block[state as usize] = 1;
		}
	}
	let mut num_blocks = if split_by_finality { 2 } else { 1 };
	let mut renumbering = Renumbering::new();
	let mut refined: Vec<State> = vec![0; num_states];
	for _ in 0..length {
		renumbering.clear();
		// The signature of a state: its block, then (symbol, block of the target) for each symbol post.
		for (state, refined_block) in refined.iter_mut().enumerate() {
			renumbering.rows.push(block[state]);
			for symbol_post in dfa.delta.state_post(state as State).iter() {
				renumbering.rows.push(symbol_post.symbol);
				renumbering
					.rows
					.push(block[symbol_post.targets[0] as usize]);
			}
			*refined_block = renumbering.number_pushed();
		}
		std::mem::swap(&mut block, &mut refined);
		if renumbering.len() == num_blocks {
			break; // Stable: more rounds split nothing.
		}
		num_blocks = renumbering.len();
	}
	quotient(&dfa, &block, num_blocks, direction)
}

/// The hash of a fingerprint.
fn hash_fingerprint(fingerprint: &[usize]) -> u64 {
	fingerprint
		.iter()
		.fold(0xcbf2_9ce4_8422_2325, |acc: u64, &index| {
			hash_mix(
				acc.wrapping_add(0x9e37_79b9_7f4a_7c15)
					.wrapping_add(index as u64),
			)
		})
}

/// The fingerprints of the states of the oriented `dfa`: the (offset) states of the predicates, or with
/// [`Granularity::Languages`] only their initial states, that read a common suffix with the state into a
/// final state of both.
fn fingerprints(
	dfa: &Nfa,
	predicates: &[&Nfa],
	granularity: Granularity,
	direction: Direction,
) -> Vec<Vec<usize>> {
	// Predecessors of the oriented DFA certify common suffixes.
	let subject_predecessors = revert(dfa);
	let num_states = dfa.num_states();
	let mut fingerprints: Vec<Vec<usize>> = vec![Vec::new(); num_states];
	let mut offset = 0usize;
	let mut visited: Vec<u64> = Vec::new();
	let mut worklist: Vec<usize> = Vec::new();
	for &predicate in predicates {
		// Reversal preserves state numbers. The backward direction orients the predicate for prefixes and
		// steps back over its original transitions; the forward direction the other way around.
		let reversed_predicate = revert(predicate);
		let (oriented, predecessors) = match direction {
			Direction::Forward => (predicate, &reversed_predicate),
			Direction::Backward => (&reversed_predicate, predicate),
		};
		let num_predicate_states = oriented.num_states();
		let next_offset = offset
			.checked_add(num_predicate_states)
			.expect("predicate state index overflow");
		if num_predicate_states != 0 {
			visited.clear();
			let num_pairs = num_states
				.checked_mul(num_predicate_states)
				.expect("product state index overflow");
			visited.resize(num_pairs.div_ceil(64), 0);
			let mut discover = |subject: State,
			                    predicate_state: State,
			                    worklist: &mut Vec<usize>| {
				let pair = subject as usize * num_predicate_states + predicate_state as usize;
				let (word, bit) = (pair / 64, 1u64 << (pair % 64));
				if visited[word] & bit != 0 {
					return;
				}
				visited[word] |= bit;
				worklist.push(pair);
				if granularity == Granularity::States || oriented.initial.contains(predicate_state)
				{
					fingerprints[subject as usize].push(offset + predicate_state as usize);
				}
			};
			for subject_final in &subject_predecessors.initial {
				for predicate_final in &predecessors.initial {
					discover(subject_final, predicate_final, &mut worklist);
				}
			}
			while let Some(pair) = worklist.pop() {
				let subject = (pair / num_predicate_states) as State;
				let predicate_state = (pair % num_predicate_states) as State;
				let subject_post = subject_predecessors.delta.state_post(subject);
				let predicate_post = predecessors.delta.state_post(predicate_state);
				let (mut at_subject, mut at_predicate) = (0, 0);
				while at_subject < subject_post.len() && at_predicate < predicate_post.len() {
					let (subject_symbol_post, predicate_symbol_post) =
						(&subject_post[at_subject], &predicate_post[at_predicate]);
					if subject_symbol_post.symbol < predicate_symbol_post.symbol {
						at_subject += 1;
						continue;
					}
					if predicate_symbol_post.symbol < subject_symbol_post.symbol {
						at_predicate += 1;
						continue;
					}
					for &subject_predecessor in &subject_symbol_post.targets {
						for &predicate_predecessor in &predicate_symbol_post.targets {
							discover(subject_predecessor, predicate_predecessor, &mut worklist);
						}
					}
					at_subject += 1;
					at_predicate += 1;
				}
			}
		}
		offset = next_offset;
	}
	fingerprints
}

/// The predicate abstraction: the DFA of `aut` with states merged when the same states of `predicates` read a
/// common suffix with them into final states of both (libmata's `collapse_by_predicates`).
///
/// # Panics
/// If the cumulative predicate state indices or the indices of a product with a predicate overflow.
#[must_use]
pub fn collapse_by_predicates(
	aut: &Nfa,
	predicates: &[&Nfa],
	granularity: Granularity,
	direction: Direction,
) -> Nfa {
	let Some(dfa) = oriented_dfa(aut, direction, false) else {
		return empty_language();
	};
	let mut fingerprints = fingerprints(&dfa, predicates, granularity, direction);
	let mut renumbering: HashTable<(State, u64)> = HashTable::new();
	// The first state of each block, whose fingerprint stands for the block.
	let mut representatives: Vec<usize> = Vec::new();
	let mut block: Vec<State> = vec![0; fingerprints.len()];
	for state in 0..fingerprints.len() {
		let fingerprint = &mut fingerprints[state];
		fingerprint.sort_unstable();
		fingerprint.dedup();
		let hash = hash_fingerprint(fingerprint);
		let fingerprints = &fingerprints;
		block[state] = match renumbering.entry(
			hash,
			|&(block, h)| {
				h == hash
					&& equal_sequences(
						&fingerprints[representatives[block as usize]],
						&fingerprints[state],
					)
			},
			|&(_, h)| h,
		) {
			Entry::Occupied(entry) => entry.get().0,
			Entry::Vacant(entry) => {
				let new = representatives.len() as State;
				representatives.push(state);
				entry.insert((new, hash));
				new
			}
		};
	}
	quotient(&dfa, &block, representatives.len(), direction)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Symbol;

	fn word(letters: &[Symbol]) -> Nfa {
		let mut aut = Nfa::with_states(letters.len() + 1);
		aut.initial.insert(0);
		aut.final_.insert(letters.len() as State);
		for (state, &symbol) in letters.iter().enumerate() {
			aut.add_transition(state as State, symbol, state as State + 1);
		}
		aut
	}

	fn accepts(aut: &Nfa, letters: &[Symbol]) -> bool {
		let mut states = aut.initial.clone();
		for &symbol in letters {
			states = states
				.iter()
				.filter_map(|state| aut.delta.state_post(state).find(symbol))
				.flat_map(|post| post.targets.iter().copied())
				.collect();
		}
		states.iter().any(|state| aut.final_.contains(state))
	}

	#[test]
	fn length_one_merges_states_accepting_no_short_words() {
		let aut = word(&[0, 0, 0, 0]);
		let abstraction = collapse_by_length(&aut, 1, Languages::Words, Direction::Forward);
		assert_eq!(abstraction.num_states(), 3);
		assert!(accepts(&abstraction, &[0, 0]));
		assert!(!accepts(&abstraction, &[0]));
	}

	#[test]
	fn backward_traces_keep_suffixes_not_prefixes() {
		let aut = word(&[0, 1]);
		let abstraction = collapse_by_length(&aut, 2, Languages::Traces, Direction::Backward);
		assert!(accepts(&abstraction, &[1]));
		assert!(!accepts(&abstraction, &[0]));
	}

	#[test]
	fn predicate_states_distinguish_more_than_the_whole_language() {
		let ab = word(&[0, 1]);
		let states = collapse_by_predicates(&ab, &[&ab], Granularity::States, Direction::Forward);
		let languages =
			collapse_by_predicates(&ab, &[&ab], Granularity::Languages, Direction::Forward);
		assert!(accepts(&states, &[0, 1]));
		assert!(accepts(&languages, &[0]));
		assert!(!accepts(&states, &[0]));
	}
}
