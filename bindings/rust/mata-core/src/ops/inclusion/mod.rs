//! Antichain language checks without counterexamples: inclusion, equivalence and universality
//! (libmata's `src/nfa/inclusion.cc` and `src/nfa/universal.cc` with their default `"antichains"`
//! algorithm).

pub(crate) mod antichain;
mod epsilon;
mod equivalence;
mod hkc;
mod macrostate_posts;

pub use equivalence::{
	InclusionAlgorithm, are_equivalent_epsilon_as_symbol_with,
	are_equivalent_epsilon_as_symbol_witness_with, are_equivalent_with,
	are_equivalent_witness_with, is_included_with, is_included_witness_with,
};
pub use hkc::{is_included_hkc, is_included_hkc_with_witness};

use std::borrow::Cow;

use antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use macrostate_posts::MacrostateSymbolPosts;

use crate::sync_iter::SyncIter;
use crate::{Delta, EPSILON, Nfa, SparseSet, State, Symbol};

/// A state that cannot reach a final state.
const UNREACHED: State = State::MAX;

/// Whether `nfa` has an epsilon transition.
fn contains_epsilon(nfa: &Nfa) -> bool {
	(0..nfa.num_states() as State)
		.any(|state| epsilon::epsilon_post_index(nfa.delta.state_post(state)).is_some())
}

/// `nfa`, or its copy without epsilon transitions when it has some.
fn epsilon_free(nfa: &Nfa) -> Cow<'_, Nfa> {
	if contains_epsilon(nfa) {
		Cow::Owned(epsilon::remove_epsilon(nfa))
	} else {
		Cow::Borrowed(nfa)
	}
}

/// Whether the sets share no state (libmata's `are_disjoint` of two sparse sets).
pub(super) fn are_disjoint(lhs: &SparseSet, rhs: &SparseSet) -> bool {
	let (smaller, bigger) = if lhs.len() > rhs.len() {
		(rhs, lhs)
	} else {
		(lhs, rhs)
	};
	!smaller.iter().any(|state| bigger.contains(state))
}

/// The sorted states of `set` (libmata's `StateSet` built from a `SparseSet`).
fn sorted(set: &SparseSet) -> Vec<State> {
	let mut states = set.as_slice().to_vec();
	states.sort_unstable();
	states
}

/// The length of a shortest path from each state to a final state, or [`UNREACHED`]; one entry more than
/// states (libmata's `distances_to_final`: a backward BFS over a CSR predecessor index).
pub(crate) fn distances_to_final(aut: &Nfa) -> Vec<State> {
	let num_states = aut.num_states();
	let n = num_states.min(aut.delta.num_states());
	let posts = &aut.delta.posts()[..n];
	let mut offsets = vec![0usize; num_states + 1];
	for post in posts {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				offsets[target as usize + 1] += 1;
			}
		}
	}
	let mut total = 0;
	for offset in &mut offsets[1..] {
		let degree = std::mem::replace(offset, total);
		total += degree;
	}
	let mut sources = vec![0 as State; total];
	for (source, post) in posts.iter().enumerate() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let cursor = &mut offsets[target as usize + 1];
				sources[*cursor] = source as State;
				*cursor += 1;
			}
		}
	}

	let mut distances = vec![UNREACHED; num_states + 1];
	let mut queue: Vec<State> = Vec::with_capacity(num_states);
	for target in &aut.final_ {
		distances[target as usize] = 0;
		queue.push(target);
	}
	let mut head = 0;
	while let Some(&target) = queue.get(head) {
		head += 1;
		let target = target as usize;
		for &predecessor in &sources[offsets[target]..offsets[target + 1]] {
			if distances[predecessor as usize] == UNREACHED {
				distances[predecessor as usize] = distances[target] + 1;
				queue.push(predecessor);
			}
		}
	}
	distances
}

/// A pair of a state of the smaller automaton and a macrostate of the bigger one.
struct Node {
	smaller_state: State,
	bigger_set: Vec<State>,
	/// A later node dominates this one: the worklist skips it and its macrostate is released.
	dominated: bool,
}

impl Macrostate for Node {
	#[inline]
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

/// How a node was reached, allocated only for a counterexample query.
#[derive(Clone, Copy)]
struct Step {
	parent: usize,
	symbol: Symbol,
}

/// libmata's static `algorithms::is_included_antichains` with the distances of both automata, without a
/// counterexample.
#[allow(clippy::too_many_lines)]
fn is_included_antichains(
	smaller: &Nfa,
	bigger: &Nfa,
	distances_smaller: &[State],
	distances_bigger: &[State],
	mut cex: Option<&mut crate::Run>,
) -> bool {
	let mut steps = cex.as_ref().map(|_| Vec::<Step>::new());
	let mut nodes: Vec<Node> = Vec::new();
	let mut worklist: Vec<usize> = Vec::new();
	let mut processed: Vec<ProcessedAntichain> =
		vec![ProcessedAntichain::default(); smaller.num_states()];

	let drop_useless_bigger_states =
		|set: &mut Vec<State>| set.retain(|&state| distances_bigger[state as usize] != UNREACHED);
	let min_dst = |set: &[State]| {
		set.iter()
			.map(|&state| distances_bigger[state as usize])
			.min()
			.unwrap_or(UNREACHED)
	};

	for state in &smaller.initial {
		if smaller.final_.contains(state) && are_disjoint(&bigger.initial, &bigger.final_) {
			if let Some(run) = cex {
				run.path.push(state);
			}
			return false;
		}
		if distances_smaller[state as usize] == UNREACHED {
			continue;
		}
		let mut bigger_state_set = sorted(&bigger.initial);
		drop_useless_bigger_states(&mut bigger_state_set);
		let signature = macrostate_signature(&bigger_state_set);
		let node_idx = nodes.len();
		nodes.push(Node {
			smaller_state: state,
			bigger_set: bigger_state_set,
			dominated: false,
		});
		if let Some(steps) = &mut steps {
			steps.push(Step {
				parent: node_idx,
				symbol: 0,
			});
		}
		worklist.push(node_idx);
		processed[state as usize].insert(&nodes, node_idx, signature);
	}

	let mut sync_iter = SyncIter::new();
	// Built once the iterator has done more work over large macrostates than building the rows takes, so that small
	// searches never pay for them.
	let mut rows: Option<MacrostateSymbolPosts<'_>> = None;
	// The threshold counts the transitions, a pass over every post: count them only once the iterator has done as much
	// work as the states alone would cost, so that short searches never pay for it.
	let mut rows_cost = None;
	let mut iterator_work = 0usize;
	while let Some(node_idx) = worklist.pop() {
		if nodes[node_idx].dominated {
			continue;
		}
		let smaller_state = nodes[node_idx].smaller_state;
		let smaller_post = smaller.delta.state_post(smaller_state);

		let bigger_set = &nodes[node_idx].bigger_set;
		if bigger_set.len() >= macrostate_posts::MIN_MACROSTATE && rows.is_none() {
			iterator_work += bigger_set.len() * smaller_post.len();
			if iterator_work >= 4 * bigger.num_states() {
				let cost = *rows_cost.get_or_insert_with(|| {
					4 * (bigger.num_states() + bigger.delta.num_transitions())
				});
				if iterator_work >= cost {
					rows = Some(MacrostateSymbolPosts::new(bigger));
				}
			}
		}
		let by_rows = match &mut rows {
			Some(posts) if posts.serves(bigger_set) => {
				posts.load(bigger_set);
				true
			}
			_ => false,
		};
		if !by_rows {
			sync_iter.reset();
			for &q in bigger_set {
				sync_iter.push(bigger.delta.state_post(q));
			}
		}

		for smaller_move in smaller_post.iter() {
			let mut bigger_succ = if by_rows {
				rows.as_mut()
					.expect("rows are built")
					.post(smaller_move.symbol)
			} else if sync_iter.synchronize_with(smaller_move.symbol) {
				sync_iter.unify_targets()
			} else {
				Vec::new()
			};
			drop_useless_bigger_states(&mut bigger_succ);
			let bigger_succ_min_dst = min_dst(&bigger_succ);
			let bigger_succ_signature = macrostate_signature(&bigger_succ);

			let smaller_targets = smaller_move.targets.as_slice();
			for (target_idx, &smaller_succ) in smaller_targets.iter().enumerate() {
				let smaller_succ_dst = distances_smaller[smaller_succ as usize];
				if smaller_succ_dst == UNREACHED {
					continue;
				}
				// Exactly the final states have distance 0, so this also catches a final smaller_succ whose
				// bigger_succ holds no final state.
				if smaller_succ_dst < bigger_succ_min_dst {
					if let Some(run) = cex.as_deref_mut() {
						run.word.push(smaller_move.symbol);
						run.path.push(smaller_state);
						let mut at = node_idx;
						let steps = steps.as_ref().expect("counterexample steps");
						while steps[at].parent != at {
							run.word.push(steps[at].symbol);
							at = steps[at].parent;
							run.path.push(nodes[at].smaller_state);
						}
						run.word.reverse();
						run.path.reverse();
						let suffix = smaller
							.get_shortest_accepting_run_from_state(smaller_succ, distances_smaller);
						run.word.extend(suffix.word);
						run.path.extend(suffix.path);
					}
					return false;
				}
				let antichain = &mut processed[smaller_succ as usize];
				if antichain.subsumes(&nodes, &bigger_succ, bigger_succ_signature) {
					continue;
				}
				antichain.prune(&mut nodes, &bigger_succ, bigger_succ_signature, |node| {
					node.dominated = true;
					node.bigger_set = Vec::new();
				});
				let succ_idx = nodes.len();
				// The last target of the move is the last reader of bigger_succ.
				let bigger_set = if target_idx + 1 == smaller_targets.len() {
					std::mem::take(&mut bigger_succ)
				} else {
					bigger_succ.clone()
				};
				nodes.push(Node {
					smaller_state: smaller_succ,
					bigger_set,
					dominated: false,
				});
				if let Some(steps) = &mut steps {
					steps.push(Step {
						parent: node_idx,
						symbol: smaller_move.symbol,
					});
				}
				antichain.insert(&nodes, succ_idx, bigger_succ_signature);
				worklist.push(succ_idx);
			}
		}
	}
	true
}

/// Whether the language of `smaller` is included in the language of `bigger`: libmata's
/// `mata::nfa::is_included(smaller, bigger)` with the default `"antichains"` algorithm, epsilon transitions
/// removed first.
#[must_use]
pub fn is_included(smaller: &Nfa, bigger: &Nfa) -> bool {
	let smaller = epsilon_free(smaller);
	let bigger = epsilon_free(bigger);
	let distances_smaller = distances_to_final(&smaller);
	let distances_bigger = distances_to_final(&bigger);
	is_included_antichains(
		&smaller,
		&bigger,
		&distances_smaller,
		&distances_bigger,
		None,
	)
}

/// Whether the language of `smaller` is included in the language of `bigger`, reading epsilon as a letter.
#[must_use]
pub fn is_included_epsilon_as_symbol(smaller: &Nfa, bigger: &Nfa) -> bool {
	let distances_smaller = distances_to_final(smaller);
	let distances_bigger = distances_to_final(bigger);
	is_included_antichains(smaller, bigger, &distances_smaller, &distances_bigger, None)
}

/// Whether `lhs` and `rhs` have the same language, reading epsilon as a letter (antichains).
#[must_use]
pub fn are_equivalent_epsilon_as_symbol(lhs: &Nfa, rhs: &Nfa) -> bool {
	let distances_lhs = distances_to_final(lhs);
	let distances_rhs = distances_to_final(rhs);
	is_included_antichains(lhs, rhs, &distances_lhs, &distances_rhs, None)
		&& is_included_antichains(rhs, lhs, &distances_rhs, &distances_lhs, None)
}

/// Whether `lhs` and `rhs` have the same language: libmata's `mata::nfa::are_equivalent(lhs, rhs)` with the
/// default `"antichains"` algorithm, epsilon transitions removed first.
#[must_use]
pub fn are_equivalent(lhs: &Nfa, rhs: &Nfa) -> bool {
	let lhs = epsilon_free(lhs);
	let rhs = epsilon_free(rhs);
	// Both directions need the distances of both automata; computed once.
	let distances_lhs = distances_to_final(&lhs);
	let distances_rhs = distances_to_final(&rhs);
	is_included_antichains(&lhs, &rhs, &distances_lhs, &distances_rhs, None)
		&& is_included_antichains(&rhs, &lhs, &distances_rhs, &distances_lhs, None)
}

/// Whether `smaller` is included in `bigger`, reading EPSILON as a letter; returns a counterexample run otherwise.
#[must_use]
pub fn is_included_epsilon_as_symbol_with_witness(
	smaller: &Nfa,
	bigger: &Nfa,
) -> Option<crate::Run> {
	let distances_smaller = distances_to_final(smaller);
	let distances_bigger = distances_to_final(bigger);
	let mut run = crate::Run::default();
	(!is_included_antichains(
		smaller,
		bigger,
		&distances_smaller,
		&distances_bigger,
		Some(&mut run),
	))
	.then_some(run)
}

/// Whether `smaller` is included in `bigger` after epsilon removal; returns a counterexample run otherwise.
#[must_use]
pub fn is_included_with_witness(smaller: &Nfa, bigger: &Nfa) -> Option<crate::Run> {
	let smaller = epsilon_free(smaller);
	let bigger = epsilon_free(bigger);
	is_included_epsilon_as_symbol_with_witness(&smaller, &bigger)
}

/// A word in the symmetric difference of `lhs` and `rhs`, reading EPSILON as a letter, or `None` when equivalent.
#[must_use]
pub fn are_equivalent_epsilon_as_symbol_with_witness(lhs: &Nfa, rhs: &Nfa) -> Option<crate::Run> {
	is_included_epsilon_as_symbol_with_witness(lhs, rhs)
		.or_else(|| is_included_epsilon_as_symbol_with_witness(rhs, lhs))
}

/// A word in the symmetric difference after epsilon removal, or `None` when equivalent.
#[must_use]
pub fn are_equivalent_with_witness(lhs: &Nfa, rhs: &Nfa) -> Option<crate::Run> {
	let lhs = epsilon_free(lhs);
	let rhs = epsilon_free(rhs);
	are_equivalent_epsilon_as_symbol_with_witness(&lhs, &rhs)
}

/// A macrostate of the universality check; emptied when dominated.
struct UniversalNode {
	bigger_set: Vec<State>,
}

impl Macrostate for UniversalNode {
	#[inline]
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

/// libmata's `algorithms::is_universal_antichains(aut, alphabet)` over the sorted `alphabet`.
fn is_universal_antichains<const RECORD: bool>(
	aut: &Nfa,
	alphabet: &[Symbol],
	word: &mut crate::Word,
) -> bool {
	if are_disjoint(&aut.initial, &aut.final_) {
		return false;
	}
	let initial_set = sorted(&aut.initial);
	let initial_signature = macrostate_signature(&initial_set);
	let mut nodes = vec![UniversalNode {
		bigger_set: initial_set,
	}];
	let mut worklist = vec![0usize];
	let mut processed = ProcessedAntichain::default();
	processed.insert(&nodes, 0, initial_signature);
	let mut steps = Vec::new();
	if RECORD {
		steps.push(Step {
			parent: 0,
			symbol: 0,
		});
	}

	while let Some(node_idx) = worklist.pop() {
		// Every live macrostate holds a final state and is nonempty; pruning empties it to mark dominance.
		if nodes[node_idx].bigger_set.is_empty() {
			continue;
		}
		// A fresh iterator per node, as in libmata.
		let mut sync_iter = SyncIter::new();
		for &state in &nodes[node_idx].bigger_set {
			sync_iter.push(aut.delta.state_post(state));
		}
		let mut sync_it_advanced = sync_iter.advance();

		for &symbol in alphabet {
			while sync_it_advanced && sync_iter.symbol() < symbol {
				sync_it_advanced = sync_iter.advance();
			}
			let successor = (sync_it_advanced && sync_iter.symbol() == symbol)
				.then(|| sync_iter.unify_targets());
			let Some(succ_set) =
				successor.filter(|succ| succ.iter().any(|&state| aut.final_.contains(state)))
			else {
				if RECORD {
					word.push(symbol);
					let mut at = node_idx;
					while steps[at].parent != at {
						word.push(steps[at].symbol);
						at = steps[at].parent;
					}
					word.reverse();
				}
				return false;
			};
			let succ_signature = macrostate_signature(&succ_set);
			if !processed.subsumes(&nodes, &succ_set, succ_signature) {
				processed.prune(&mut nodes, &succ_set, succ_signature, |node| {
					node.bigger_set = Vec::new();
				});
				let succ_idx = nodes.len();
				nodes.push(UniversalNode {
					bigger_set: succ_set,
				});
				if RECORD {
					steps.push(Step {
						parent: node_idx,
						symbol,
					});
				}
				processed.insert(&nodes, succ_idx, succ_signature);
				worklist.push(succ_idx);
			}
			sync_it_advanced = sync_iter.advance();
		}
	}
	true
}

/// The algorithm used to check NFA universality.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UniversalityAlgorithm {
	/// Antichain-pruned subset construction.
	#[default]
	Antichains,
	/// Unpruned lazy complement search.
	Naive,
}

/// Whether `aut` accepts every word over the sorted `alphabet` using the selected algorithm.
/// Epsilon transitions are removed first, and EPSILON in `alphabet` is ignored.
#[must_use]
pub fn is_universal_with(aut: &Nfa, alphabet: &[Symbol], algorithm: UniversalityAlgorithm) -> bool {
	let aut = epsilon_free(aut);
	let alphabet = universal_alphabet(alphabet);
	match algorithm {
		UniversalityAlgorithm::Antichains => {
			is_universal_antichains::<false>(&aut, alphabet, &mut Vec::new())
		}
		UniversalityAlgorithm::Naive => super::lang_difference::is_universal_naive(&aut, alphabet),
	}
}

/// A counterexample from the selected universality algorithm, or `None` for a universal language.
#[must_use]
pub fn universality_counterexample_with(
	aut: &Nfa,
	alphabet: &[Symbol],
	algorithm: UniversalityAlgorithm,
) -> Option<crate::Word> {
	let aut = epsilon_free(aut);
	let alphabet = universal_alphabet(alphabet);
	match algorithm {
		UniversalityAlgorithm::Antichains => {
			let mut word = Vec::new();
			let universal = is_universal_antichains::<true>(&aut, alphabet, &mut word);
			(!universal).then_some(word)
		}
		UniversalityAlgorithm::Naive => {
			super::lang_difference::get_word_from_complement(&aut, alphabet)
		}
	}
}

/// Whether `aut` accepts every word over the sorted symbols `alphabet`: libmata's
/// `Nfa::is_universal(alphabet)` with the default `"antichains"` algorithm. Epsilon transitions are removed
/// first, and EPSILON in `alphabet` is ignored.
#[must_use]
pub fn is_universal(aut: &Nfa, alphabet: &[Symbol]) -> bool {
	is_universal_with(aut, alphabet, UniversalityAlgorithm::Antichains)
}

/// A word rejected by `aut` over the sorted `alphabet`, or `None` if the language is universal.
/// As in [`is_universal`], epsilon transitions are silent and EPSILON is not part of the alphabet.
#[must_use]
pub fn universality_counterexample(aut: &Nfa, alphabet: &[Symbol]) -> Option<crate::Word> {
	universality_counterexample_with(aut, alphabet, UniversalityAlgorithm::Antichains)
}

fn universal_alphabet(alphabet: &[Symbol]) -> &[Symbol] {
	alphabet.strip_suffix(&[EPSILON]).unwrap_or(alphabet)
}

/// The symbols on the transitions of `delta`, sorted (libmata's uncached `Delta::get_used_symbols_vec`).
#[must_use]
pub fn used_symbols(delta: &Delta) -> Vec<Symbol> {
	let mut symbols: Vec<Symbol> = Vec::new();
	let mut num_distinct = 0;
	let mut incremental = true;
	for post in delta.posts() {
		// Symbols of a post are sorted, so the search starts after the last one found.
		let mut search_from = 0;
		for symbol_post in post.iter() {
			let symbol = symbol_post.symbol;
			if !incremental {
				symbols.push(symbol);
			} else if symbols.last().is_none_or(|&last| last < symbol) {
				if num_distinct == 64 {
					incremental = false;
				} else {
					num_distinct += 1;
				}
				symbols.push(symbol);
			} else if symbols.last() != Some(&symbol) {
				if num_distinct == 64 {
					incremental = false;
					symbols.push(symbol);
				} else {
					let position = lower_bound(&symbols, search_from, symbol);
					search_from = position + 1;
					if symbols.get(position) != Some(&symbol) {
						symbols.insert(position, symbol);
						num_distinct += 1;
					}
				}
			}
		}
	}
	if !incremental {
		symbols.sort_unstable();
		symbols.dedup();
	}
	symbols
}

/// The first position from `first` on whose symbol is not less than `symbol`: libstdc++'s branching
/// `std::lower_bound`. The searches of `used_symbols` follow a pattern that branch prediction learns; a
/// branchless search (`partition_point`) waits on each load instead.
#[inline]
fn lower_bound(symbols: &[Symbol], mut first: usize, symbol: Symbol) -> usize {
	let mut len = symbols.len() - first;
	while len > 0 {
		let half = len >> 1;
		let middle = first + half;
		if symbols[middle] < symbol {
			first = middle + 1;
			len -= half + 1;
		} else {
			len = half;
		}
	}
	first
}

#[cfg(test)]
mod tests {
	use super::{are_equivalent, is_included, is_universal, used_symbols};
	use crate::{EPSILON, Nfa};

	/// The automaton of `a*` over {a = 0}, or of `(a|b)*` when `both`.
	fn star(both: bool) -> Nfa {
		let mut aut = Nfa::with_states(1);
		aut.initial.insert(0);
		aut.final_.insert(0);
		aut.add_transition(0, 0, 0);
		if both {
			aut.add_transition(0, 1, 0);
		}
		aut
	}

	#[test]
	fn empty_automata() {
		let empty = Nfa::new();
		assert!(is_included(&empty, &empty));
		assert!(is_included(&empty, &star(false)));
		assert!(!is_included(&star(false), &empty));
		assert!(are_equivalent(&empty, &Nfa::with_states(3)));
		assert!(!is_universal(&empty, &[]));
	}

	#[test]
	fn stars() {
		assert!(is_included(&star(false), &star(true)));
		assert!(!is_included(&star(true), &star(false)));
		assert!(!are_equivalent(&star(true), &star(false)));
		assert!(is_universal(&star(true), &[0, 1]));
		assert!(!is_universal(&star(false), &[0, 1]));
		assert!(is_universal(&star(false), &[0]));
	}

	#[test]
	fn universality_witness_replays_after_silent_initial_transition() {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.final_.insert(2);
		aut.add_transition(0, EPSILON, 1);
		aut.add_transition(1, 1, 2);
		let alphabet = [1, EPSILON];
		let rejected = super::universality_counterexample(&aut, &alphabet).unwrap();
		assert_eq!(rejected, vec![1, 1]);
		assert!(!aut.is_in_lang(&rejected, true));
		aut.add_transition(2, 1, 2);
		assert_eq!(super::universality_counterexample(&aut, &alphabet), None);
		assert_eq!(
			super::universality_counterexample(&Nfa::new(), &[]),
			Some(vec![])
		);
	}

	#[test]
	fn naive_universality_dispatch_removes_epsilon() {
		let mut aut = Nfa::with_states(2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.add_transition(0, EPSILON, 1);
		assert!(!super::is_universal_with(
			&aut,
			&[1],
			super::UniversalityAlgorithm::Naive
		));
		let witness = super::universality_counterexample_with(
			&aut,
			&[1],
			super::UniversalityAlgorithm::Naive,
		)
		.expect("a rejected word");
		assert!(witness.iter().all(|&symbol| symbol == 1));
		assert!(!aut.is_in_lang(&witness, true));
	}

	#[test]
	fn epsilon_transitions_are_removed() {
		// ε a*: 0 -ε-> 1, 1 -a-> 1, 1 final.
		let mut aut = Nfa::with_states(2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.add_transition(0, EPSILON, 1);
		aut.add_transition(1, 0, 1);
		assert!(are_equivalent(&aut, &star(false)));
		assert_eq!(used_symbols(&aut.delta), vec![0, EPSILON]);
		assert!(is_universal(&aut, &used_symbols(&aut.delta)));
	}

	#[test]
	fn counterexample_replays_in_smaller_and_is_rejected_by_bigger() {
		let mut smaller = Nfa::new();
		smaller.initial.insert(0);
		smaller.final_.insert(2);
		smaller.add_transition(0, 1, 1);
		smaller.add_transition(1, 2, 2);
		let mut bigger = Nfa::new();
		bigger.initial.insert(0);
		bigger.final_.insert(1);
		bigger.add_transition(0, 1, 1);
		let witness = super::is_included_with_witness(&smaller, &bigger).expect("counterexample");
		assert_eq!(witness.word, vec![1, 2]);
		assert_eq!(witness.path, vec![0, 1, 2]);
		assert!(smaller.is_in_lang(&witness.word, false));
		assert!(!bigger.is_in_lang(&witness.word, false));
		let mut star = Nfa::new();
		star.initial.insert(0);
		star.final_.insert(0);
		star.add_transition(0, 1, 0);
		star.add_transition(0, 2, 0);
		assert!(super::is_included_with_witness(&smaller, &star).is_none());
	}
}
