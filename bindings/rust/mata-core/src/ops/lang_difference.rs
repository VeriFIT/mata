//! The lazy language difference (libmata's `mata::nfa::lang_difference` with its DFA kernel
//! `lang_difference_dfa`) and the naive language checks built on subset constructions
//! (`algorithms::is_included_naive`, `algorithms::is_universal_naive` with `Nfa::get_word_from_complement`).

use std::borrow::Cow;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use super::composite::complement_classical;
use super::inclusion::used_symbols;
use super::product::product_by_impl;
use super::structural::{contains_epsilon, without_epsilon};
use crate::hash::{equal_sequences, hash_mix, hash_range};
use crate::sync_iter::{SyncIter, merge};
use crate::{Nfa, SparseSet, State, SymbolPost};

fn intersects(set: &SparseSet, states: &[State]) -> bool {
	states.iter().any(|&state| set.contains(state))
}

fn sets_intersect(lhs: &SparseSet, rhs: &SparseSet) -> bool {
	lhs.iter().any(|state| rhs.contains(state))
}

/// Distinct sets of states by identifier, in the order they were first interned (libmata's
/// `std::unordered_set<StateSet>`, whose element addresses serve as the identifiers).
struct Interner {
	sets: Vec<Vec<State>>,
	table: HashTable<(u32, u64)>,
}

impl Interner {
	fn new() -> Self {
		Interner {
			sets: Vec::new(),
			table: HashTable::new(),
		}
	}

	/// The identifier of `set`, interning it if new; whether it was new. Only a new set is copied.
	fn intern(&mut self, set: Cow<'_, [State]>) -> (u32, bool) {
		let hash = hash_range(&set);
		let sets = &mut self.sets;
		match self.table.entry(
			hash,
			|&(id, h)| h == hash && equal_sequences(&sets[id as usize], &set),
			|&(_, h)| h,
		) {
			Entry::Occupied(entry) => (entry.get().0, false),
			Entry::Vacant(entry) => {
				let id = sets.len() as u32;
				sets.push(set.into_owned());
				entry.insert((id, hash));
				(id, true)
			}
		}
	}
}

/// A map from pairs of 32-bit keys to states.
struct PairMap(HashTable<(u64, State)>);

impl PairMap {
	fn new() -> Self {
		PairMap(HashTable::new())
	}

	/// The state of `(lhs, rhs)`, mapped to `new()` first if absent; whether it was absent.
	#[inline]
	fn get_or_insert(&mut self, lhs: u32, rhs: u32, new: impl FnOnce() -> State) -> (State, bool) {
		let key = (u64::from(lhs) << 32) | u64::from(rhs);
		match self
			.0
			.entry(hash_mix(key), |&(k, _)| k == key, |&(k, _)| hash_mix(k))
		{
			Entry::Occupied(entry) => (entry.get().1, false),
			Entry::Vacant(entry) => {
				let state = new();
				entry.insert((key, state));
				(state, true)
			}
		}
	}
}

/// The automaton of the words of `included` not in `excluded`, built lazily by a subset construction of both
/// with the complement of `excluded` (libmata's `mata::nfa::lang_difference` without a discovery callback).
/// Macrostates are numbered in the order they are found, from a stack.
#[must_use]
pub fn lang_difference(included: &Nfa, excluded: &Nfa) -> Nfa {
	lang_difference_until(included, excluded, false)
}

/// The lazy language difference, treating epsilon transitions as empty-word moves.
/// Returns `None` if more than `max_states` macrostates would be needed.
#[must_use]
pub fn difference_within(included: &Nfa, excluded: &Nfa, max_states: usize) -> Option<Nfa> {
	if max_states == 0 {
		return None;
	}
	let included = without_epsilon(included);
	let excluded = without_epsilon(excluded);
	let result = lang_difference_with_callback(&included, &excluded, |_, state, _, _| {
		(state as usize) < max_states
	});
	(result.num_states() <= max_states).then_some(result)
}

/// [`lang_difference`] with a callback for each newly discovered state, starting with the initial state.
/// The callback sees the partial automaton after the incoming transition and final-state flag are set.
/// Its two slices are the included and excluded subsets; an empty excluded subset is the complement sink.
/// Returning false stops construction and returns the partial result.
#[must_use]
pub fn lang_difference_with_callback(
	included: &Nfa,
	excluded: &Nfa,
	discover: impl FnMut(&Nfa, State, &[State], &[State]) -> bool,
) -> Nfa {
	lang_difference_impl::<true>(included, excluded, false, discover)
}

/// [`lang_difference`], stopped at the first final macrostate when `stop_at_final` holds (libmata's discovery
/// callback of `get_word_from_lang_difference`).
fn lang_difference_until(included: &Nfa, excluded: &Nfa, stop_at_final: bool) -> Nfa {
	lang_difference_impl::<false>(included, excluded, stop_at_final, |_, _, _, _| true)
}

fn lang_difference_impl<const CALLBACK: bool>(
	included: &Nfa,
	excluded: &Nfa,
	stop_at_final: bool,
	mut discover: impl FnMut(&Nfa, State, &[State], &[State]) -> bool,
) -> Nfa {
	if included.is_deterministic() && excluded.is_deterministic() {
		return lang_difference_dfa::<CALLBACK>(included, excluded, stop_at_final, discover);
	}
	let mut included_sets = Interner::new();
	let mut excluded_sets = Interner::new();
	// libmata interns the empty set, the sink of the complement, first; identifiers are internal, so the
	// order of interning changes nothing here.
	let mut macrostates = PairMap::new();
	let mut worklist: Vec<(u32, u32, State)> = Vec::new();

	let mut result = Nfa::new();
	let new_initial = result.add_state();
	result.initial.insert(new_initial);
	if sets_intersect(&included.final_, &included.initial)
		&& !sets_intersect(&excluded.final_, &excluded.initial)
	{
		result.final_.insert(new_initial);
	}
	let sorted = |set: &SparseSet| {
		let mut states = set.as_slice().to_vec();
		states.sort_unstable();
		Cow::Owned(states)
	};
	let included_initial = included_sets.intern(sorted(&included.initial)).0;
	let excluded_initial = excluded_sets.intern(sorted(&excluded.initial)).0;
	macrostates.get_or_insert(included_initial, excluded_initial, || new_initial);
	worklist.push((included_initial, excluded_initial, new_initial));
	if (stop_at_final && !result.final_.is_empty())
		|| (CALLBACK
			&& !discover(
				&result,
				new_initial,
				&included_sets.sets[included_initial as usize],
				&excluded_sets.sets[excluded_initial as usize],
			)) {
		return result;
	}

	let mut included_iter = SyncIter::new();
	let mut excluded_iter = SyncIter::new();
	while let Some((included_id, excluded_id, macrostate)) = worklist.pop() {
		included_iter.reset();
		excluded_iter.reset();
		for &state in &included_sets.sets[included_id as usize] {
			included_iter.push(included.delta.state_post(state));
		}
		for &state in &excluded_sets.sets[excluded_id as usize] {
			excluded_iter.push(excluded.delta.state_post(state));
		}
		while included_iter.advance() {
			let symbol = included_iter.symbol();
			let included_targets = included_iter.targets();
			let excluded_targets = if excluded_iter.synchronize_with(symbol) {
				excluded_iter.targets()
			} else {
				Cow::Borrowed(&[][..])
			};
			let included_target = included_sets.intern(included_targets).0;
			let excluded_target = excluded_sets.intern(excluded_targets).0;
			let (target, inserted) =
				macrostates.get_or_insert(included_target, excluded_target, || result.add_state());
			// Each macrostate is expanded once, symbol by increasing symbol: its post grows sorted.
			result
				.delta
				.mutable_state_post(macrostate)
				.push(SymbolPost::single(symbol, target));
			if inserted {
				let included_targets = &included_sets.sets[included_target as usize];
				let excluded_targets = &excluded_sets.sets[excluded_target as usize];
				// libmata's condition: the excluded targets are the sink of the complement, or a set without
				// a final state; the sink, empty, has no final state either.
				if intersects(&included.final_, included_targets)
					&& !intersects(&excluded.final_, excluded_targets)
				{
					result.final_.insert(target);
					if stop_at_final {
						return result;
					}
				}
				if CALLBACK && !discover(&result, target, included_targets, excluded_targets) {
					return result;
				}
				worklist.push((included_target, excluded_target, target));
			}
		}
	}
	result
}

/// [`lang_difference`] of two DFAs, keyed on pairs of states (libmata's `lang_difference_dfa`): every subset
/// is a singleton, and a missing excluded transition leads to the sink of the complement.
fn lang_difference_dfa<const CALLBACK: bool>(
	included: &Nfa,
	excluded: &Nfa,
	stop_at_final: bool,
	mut discover: impl FnMut(&Nfa, State, &[State], &[State]) -> bool,
) -> Nfa {
	const EXCLUDED_SINK: State = State::MAX;
	let mut macrostates = PairMap::new();
	let mut worklist: Vec<(State, State, State)> = Vec::new();
	let mut result = Nfa::new();

	let included_initial = included.initial.as_slice()[0];
	let excluded_initial = excluded.initial.as_slice()[0];
	let new_initial = result.add_state();
	result.initial.insert(new_initial);
	if included.final_.contains(included_initial) && !excluded.final_.contains(excluded_initial) {
		result.final_.insert(new_initial);
	}
	macrostates.get_or_insert(included_initial, excluded_initial, || new_initial);
	worklist.push((included_initial, excluded_initial, new_initial));
	if (stop_at_final && !result.final_.is_empty())
		|| (CALLBACK
			&& !discover(
				&result,
				new_initial,
				&[included_initial],
				&[excluded_initial],
			)) {
		return result;
	}

	while let Some((included_state, excluded_state, macrostate)) = worklist.pop() {
		let included_post = included.delta.state_post(included_state);
		let excluded_post = if excluded_state == EXCLUDED_SINK {
			&[][..]
		} else {
			&excluded.delta.state_post(excluded_state)[..]
		};
		let mut post = Vec::with_capacity(if CALLBACK { 0 } else { included_post.len() });
		// Both posts are sorted by symbol: a two-pointer walk emits one move per included symbol.
		let mut at_excluded = 0;
		for included_symbol_post in included_post.iter() {
			let symbol = included_symbol_post.symbol;
			while at_excluded < excluded_post.len() && excluded_post[at_excluded].symbol < symbol {
				at_excluded += 1;
			}
			let excluded_advances =
				at_excluded < excluded_post.len() && excluded_post[at_excluded].symbol == symbol;
			let included_target = included_symbol_post.targets[0];
			let excluded_target = if excluded_advances {
				excluded_post[at_excluded].targets[0]
			} else {
				EXCLUDED_SINK
			};
			let (target, inserted) =
				macrostates.get_or_insert(included_target, excluded_target, || result.add_state());
			let edge = SymbolPost::single(symbol, target);
			if CALLBACK {
				result.delta.mutable_state_post(macrostate).push(edge);
			} else {
				post.push(edge);
			}
			if inserted {
				if included.final_.contains(included_target)
					&& (excluded_target == EXCLUDED_SINK
						|| !excluded.final_.contains(excluded_target))
				{
					result.final_.insert(target);
					if stop_at_final {
						result.delta.mutable_state_post(macrostate).0 = post;
						return result;
					}
				}
				if CALLBACK
					&& !discover(
						&result,
						target,
						std::slice::from_ref(&included_target),
						if excluded_advances {
							std::slice::from_ref(&excluded_target)
						} else {
							&[]
						},
					) {
					return result;
				}
				worklist.push((included_target, excluded_target, target));
			}
			if excluded_advances {
				at_excluded += 1;
			}
		}
		if !CALLBACK {
			result.delta.mutable_state_post(macrostate).0 = post;
		}
	}
	result
}

/// A word accepted by `included` and rejected by `excluded`, or `None` when the languages are included.
/// The lazy difference is stopped at its first final macrostate (libmata's `get_word_from_lang_difference`).
#[must_use]
pub fn get_word_from_lang_difference(included: &Nfa, excluded: &Nfa) -> Option<crate::Word> {
	lang_difference_until(included, excluded, true).get_word(None)
}

/// A counterexample run of naive inclusion, or `None` when included. The run uses `smaller`'s states.
///
/// # Panics
///
/// Never for a valid NFA: the difference witness is readable from its deterministic initial state.
#[must_use]
pub fn is_included_naive_with_witness(smaller: &Nfa, bigger: &Nfa) -> Option<crate::Run> {
	if smaller.final_.is_empty() {
		return None;
	}
	if smaller.is_deterministic() && !contains_epsilon(smaller) && !contains_epsilon(bigger) {
		let word = get_word_from_lang_difference(smaller, bigger)?;
		let mut run = crate::Run {
			word,
			path: vec![smaller.initial.as_slice()[0]],
		};
		for &symbol in &run.word.clone() {
			let state = *run.path.last().expect("initial path");
			let target = smaller
				.delta
				.state_post(state)
				.iter()
				.find(|post| post.symbol == symbol)
				.and_then(|post| post.targets.first())
				.copied()
				.expect("a difference word is readable");
			run.path.push(target);
		}
		return Some(run);
	}
	// A counterexample is a word of `smaller`, so the other letters of `bigger` need no complement.
	let bigger_complement = complement_classical(bigger, &used_symbols(&smaller.delta));
	let (product, pair_map) = product_by_impl(
		smaller,
		&bigger_complement,
		|lhs, rhs| smaller.final_.contains(lhs) && bigger_complement.final_.contains(rhs),
		None,
	);
	let run = product.get_accepting_run()?;
	let smaller_path = run
		.path
		.iter()
		.map(|&state| pair_map.inverted(state).0)
		.collect();
	Some(crate::Run {
		word: run.word,
		path: smaller_path,
	})
}

/// Whether the language of `smaller` is included in that of `bigger`, EPSILON read as a letter (libmata's
/// `algorithms::is_included_naive` without a counterexample).
///
/// A deterministic epsilon-free `smaller` with an epsilon-free `bigger` searches the lazy language difference
/// for a final state; any other input intersects `smaller` with the complement of `bigger` over the letters of
/// `smaller`, which spell every counterexample. libmata also complements over the other letters of `bigger`.
#[must_use]
pub fn is_included_naive(smaller: &Nfa, bigger: &Nfa) -> bool {
	if smaller.final_.is_empty() {
		return true;
	}
	if smaller.is_deterministic() && !contains_epsilon(smaller) && !contains_epsilon(bigger) {
		let letters = merge(&used_symbols(&smaller.delta), &used_symbols(&bigger.delta));
		// Every word over the letters has a run into a final state of such a `bigger`.
		if !bigger.initial.is_empty()
			&& bigger.final_.len() == bigger.num_states()
			&& bigger.is_complete(&letters) == Ok(true)
		{
			return true;
		}
		// libmata reads a word off the difference stopped at its first final state, which it reaches.
		return lang_difference_until(smaller, bigger, true)
			.final_
			.is_empty();
	}

	let bigger_complement = complement_classical(bigger, &used_symbols(&smaller.delta));
	if smaller.initial.is_empty()
		|| bigger_complement.initial.is_empty()
		|| bigger_complement.final_.is_empty()
	{
		return true;
	}
	product_by_impl(
		smaller,
		&bigger_complement,
		|lhs, rhs| smaller.final_.contains(lhs) && bigger_complement.final_.contains(rhs),
		None,
	)
	.0
	.is_lang_empty()
}

/// A rejected word over the sorted, unique `alphabet`, or `None` when `aut` is universal. EPSILON is an ordinary
/// letter (libmata's `Nfa::get_word_from_complement`).
#[must_use]
pub fn get_word_from_complement(aut: &Nfa, alphabet: &[crate::Symbol]) -> Option<crate::Word> {
	if !sets_intersect(&aut.initial, &aut.final_) {
		return Some(Vec::new());
	}
	let mut macrostates = Interner::new();
	let mut initial = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let initial = macrostates.intern(Cow::Owned(initial)).0;
	let mut worklist = vec![initial];
	let mut parents = vec![(initial, 0 as crate::Symbol)];
	let mut iter = SyncIter::new();
	while let Some(macrostate) = worklist.pop() {
		iter.reset();
		for &state in &macrostates.sets[macrostate as usize] {
			iter.push(aut.delta.state_post(state));
		}
		let mut at_letter = 0;
		while iter.advance() {
			let symbol = iter.symbol();
			let Some(&letter) = alphabet.get(at_letter) else {
				break;
			};
			if symbol < letter {
				continue;
			}
			if letter < symbol {
				return Some(witness_word(&parents, macrostate, letter));
			}
			let (target, is_new) = macrostates.intern(iter.targets());
			if is_new {
				parents.push((macrostate, symbol));
				if !intersects(&aut.final_, &macrostates.sets[target as usize]) {
					return Some(witness_word(&parents, macrostate, symbol));
				}
				worklist.push(target);
			}
			at_letter += 1;
		}
		if let Some(&letter) = alphabet.get(at_letter) {
			return Some(witness_word(&parents, macrostate, letter));
		}
	}
	None
}

/// Reads a lazy complement path back from a macrostate, with `symbol` its last transition.
fn witness_word(
	parents: &[(u32, crate::Symbol)],
	mut at: u32,
	symbol: crate::Symbol,
) -> crate::Word {
	let mut word = vec![symbol];
	while parents[at as usize].0 != at {
		word.push(parents[at as usize].1);
		at = parents[at as usize].0;
	}
	word.reverse();
	word
}

/// Whether `aut` accepts every word over the sorted, unique `alphabet`, EPSILON read as a letter (libmata's
/// `algorithms::is_universal_naive` without a counterexample).
///
/// libmata determinizes `aut` and completes it lazily (`Nfa::get_word_from_complement`), stopping at the
/// first macrostate without a final state or the first missing letter, and then reads a word off that
/// partial complement; the word exists exactly when the search stopped, so only the search is done here.
#[must_use]
pub fn is_universal_naive(aut: &Nfa, alphabet: &[crate::Symbol]) -> bool {
	if !sets_intersect(&aut.initial, &aut.final_) {
		return false;
	}
	let mut macrostates = Interner::new();
	let mut initial = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let mut worklist: Vec<u32> = vec![macrostates.intern(Cow::Owned(initial)).0];
	let mut iter = SyncIter::new();
	while let Some(macrostate) = worklist.pop() {
		iter.reset();
		for &state in &macrostates.sets[macrostate as usize] {
			iter.push(aut.delta.state_post(state));
		}
		let mut at_letter = 0;
		while iter.advance() {
			let symbol = iter.symbol();
			let Some(&letter) = alphabet.get(at_letter) else {
				// Symbols past the alphabet are not in the complemented language.
				continue;
			};
			if symbol < letter {
				continue;
			}
			if letter < symbol {
				// A letter without a transition: the sink of the completion accepts.
				return false;
			}
			let (target, is_new) = macrostates.intern(iter.targets());
			if is_new {
				if !intersects(&aut.final_, &macrostates.sets[target as usize]) {
					return false;
				}
				worklist.push(target);
			}
			at_letter += 1;
		}
		if at_letter < alphabet.len() {
			return false;
		}
	}
	true
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::EPSILON;

	fn nfa(
		num_states: usize,
		initial: &[State],
		final_: &[State],
		moves: &[(State, u32, State)],
	) -> Nfa {
		let mut aut = Nfa::with_states(num_states);
		for &state in initial {
			aut.initial.insert(state);
		}
		for &state in final_ {
			aut.final_.insert(state);
		}
		for &(source, symbol, target) in moves {
			aut.add_transition(source, symbol, target);
		}
		aut
	}

	#[test]
	fn difference_of_letters() {
		// {a, b} minus {a}: only b remains.
		let ab = nfa(2, &[0], &[1], &[(0, 1, 1), (0, 2, 1)]);
		let a = nfa(2, &[0], &[1], &[(0, 1, 1)]);
		let difference = lang_difference(&ab, &a);
		assert!(!difference.initial.is_empty());
		assert!(!is_included_naive(&ab, &a));
		assert!(is_included_naive(&a, &ab));
		let finals: Vec<State> = difference.final_.iter().collect();
		assert_eq!(finals.len(), 1);
		assert!(difference.delta.contains(0, 2, finals[0]));
		// A nondeterministic operand takes the general path.
		let ab_nondet = nfa(3, &[0], &[1, 2], &[(0, 1, 1), (0, 1, 2), (0, 2, 1)]);
		assert!(!is_included_naive(&ab_nondet, &a));
		assert!(lang_difference(&ab_nondet, &a).delta.num_transitions() >= 2);
	}

	#[test]
	fn naive_inclusion_ignores_letters_only_the_bigger_language_reads() {
		// Two initial states make the smaller automaton nondeterministic.
		let empty_word = nfa(2, &[0, 1], &[0, 1], &[]);
		let a = nfa(3, &[0, 1], &[2], &[(0, 1, 2), (1, 1, 2)]);
		let b_star = nfa(1, &[0], &[0], &[(0, 2, 0)]);
		let b_plus = nfa(2, &[0], &[1], &[(0, 2, 1), (1, 2, 1)]);
		let b_or_ab = nfa(3, &[0], &[1], &[(0, 1, 1), (0, 1, 2), (0, 2, 1), (2, 2, 1)]);
		let nothing = nfa(2, &[], &[1], &[(0, 2, 1)]);
		for (smaller, bigger, word) in [
			(&empty_word, &b_star, None),
			(&empty_word, &b_plus, Some(vec![])),
			(&empty_word, &nothing, Some(vec![])),
			(&a, &b_or_ab, None),
			(&a, &b_star, Some(vec![1])),
			(&a, &nothing, Some(vec![1])),
		] {
			assert_eq!(is_included_naive(smaller, bigger), word.is_none());
			let witness = is_included_naive_with_witness(smaller, bigger);
			assert_eq!(witness.map(|run| run.word), word);
		}
	}

	#[test]
	fn bounded_difference_preserves_epsilon_language_and_counts_the_initial_state() {
		assert!(difference_within(&Nfa::new(), &Nfa::new(), 0).is_none());
		let lhs = Nfa::from_word(&[EPSILON, 1, 2]);
		let rhs = Nfa::from_word(&[1, EPSILON]);
		assert!(difference_within(&lhs, &rhs, 2).is_none());
		let result = difference_within(&lhs, &rhs, 3).unwrap();
		assert!(result.is_in_lang(&[1, 2], false));
		assert!(!result.is_in_lang(&[1], false));
		assert!(!result.is_in_lang(&[EPSILON, 1, 2], false));
	}

	#[test]
	fn universality() {
		let universal = nfa(1, &[0], &[0], &[(0, 1, 0), (0, 2, 0)]);
		assert!(is_universal_naive(&universal, &[1, 2]));
		assert!(!is_universal_naive(&universal, &[1, 2, 3]));
		let even = nfa(2, &[0], &[0], &[(0, 1, 1), (1, 1, 0)]);
		assert!(!is_universal_naive(&even, &[1]));
	}

	#[test]
	fn witnesses_replay_and_distinguish() {
		let smaller = nfa(3, &[0], &[2], &[(0, 1, 1), (1, 2, 2)]);
		let bigger = nfa(2, &[0], &[1], &[(0, 1, 1)]);
		assert_eq!(
			get_word_from_lang_difference(&smaller, &bigger),
			Some(vec![1, 2])
		);
		assert_eq!(get_word_from_complement(&bigger, &[1, 2]), Some(vec![]));
		let witness = is_included_naive_with_witness(&smaller, &bigger).expect("counterexample");
		assert!(smaller.is_in_lang(&witness.word, false));
		assert!(!bigger.is_in_lang(&witness.word, false));
		assert_eq!(witness.word.len() + 1, witness.path.len());
		assert!(smaller.final_.contains(*witness.path.last().unwrap()));

		let nondet = nfa(3, &[0], &[1, 2], &[(0, 1, 1), (0, 1, 2), (0, 2, 1)]);
		let witness = is_included_naive_with_witness(&nondet, &bigger).expect("counterexample");
		assert!(nondet.is_in_lang(&witness.word, false));
		assert!(!bigger.is_in_lang(&witness.word, false));
	}

	#[test]
	fn discovery_can_stop_on_a_newly_accepting_state_in_both_kernels() {
		let mut lhs = Nfa::from_word(&[1, 2]);
		let rhs = Nfa::from_word(&[3]);
		for nondeterministic in [false, true] {
			if nondeterministic {
				lhs.add_transition(0, 1, 0);
			}
			let result =
				lang_difference_with_callback(&lhs, &rhs, |partial, state, left, right| {
					if state == 0 {
						assert_eq!((left, right), (&[0][..], &[0][..]));
					}
					if partial.final_.contains(state) {
						assert!(partial.is_in_lang(&[1, 2], false));
						assert_eq!(left, &[2]);
						assert_eq!(right, []);
						return false;
					}
					true
				});
			assert!(result.is_in_lang(&[1, 2], false));
			assert!(!result.is_in_lang(&[3], false));
			let stopped = lang_difference_with_callback(&lhs, &rhs, |_, _, _, _| false);
			assert_eq!(stopped.num_states(), 1);
		}
	}
}
