//! Language inclusion by bisimulation up to congruence (HKC, Bonchi and Pous, POPL 2013): libmata's
//! `algorithms::is_included_hkc` (`src/nfa/hkc.cc`), with or without a counterexample.
//!
//! The check explores pairs of macrostates of the on-the-fly determinizations of its operands and skips a pair
//! that lies in the congruence closure of the pairs stored so far. States that cannot reach a final state are
//! dropped from every macrostate.

use super::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use super::{Step, UNREACHED, distances_to_final};
use crate::sync_iter::SyncIter;
use crate::{Nfa, Run, State};

/// A pair (X ∪ Y, Y) of a macrostate X of the smaller automaton and Y of the bigger one.
struct InclusionPair {
	smaller_set: Vec<State>,
	bigger_set: Vec<State>,
	/// The states of `smaller_set` whose processed antichain still holds this pair. Once there is none, smaller
	/// pairs cover every state of `smaller_set`, so the pair is in their congruence closure and is not expanded.
	live_entries: usize,
}

impl Macrostate for InclusionPair {
	#[inline]
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

/// Drops states accepting no word and finds the minimum distance among the survivors in the same pass.
fn drop_useless(set: &mut Vec<State>, distances: &[State]) -> State {
	let mut minimum = UNREACHED;
	set.retain(|&state| {
		let distance = distances[state as usize];
		minimum = minimum.min(distance);
		distance != UNREACHED
	});
	minimum
}

/// The first state of the sorted, non-empty `set` closest to a final state (libmata's `closest_to_final`).
fn closest_to_final(set: &[State], distances: &[State]) -> State {
	let mut closest = set[0];
	for &state in &set[1..] {
		if distances[state as usize] < distances[closest as usize] {
			closest = state;
		}
	}
	closest
}

/// An accepting run of `nfa`: the symbols of the steps that lead to `node`, followed by a shortest word accepted
/// from its macrostate (libmata's `accepting_run`). A macrostate is the post of its parent over the symbol of its
/// step minus useless states, so some state of the parent reads that symbol into the current state.
fn accepting_run(
	nfa: &Nfa,
	distances: &[State],
	pairs: &[InclusionPair],
	steps: &[Step],
	mut node: usize,
) -> Run {
	let mut state = closest_to_final(&pairs[node].smaller_set, distances);
	let suffix = nfa.get_shortest_accepting_run_from_state(state, distances);
	let mut word = Vec::new();
	let mut path = vec![state];
	while steps[node].parent != node {
		let step = steps[node];
		state = *pairs[step.parent]
			.smaller_set
			.iter()
			.find(|&&source| nfa.delta.contains(source, step.symbol, state))
			.expect("a parent state reads the step into the macrostate");
		word.push(step.symbol);
		path.push(state);
		node = step.parent;
	}
	word.reverse();
	path.reverse();
	word.extend(suffix.word);
	// The suffix starts in the last state of the path.
	path.extend(&suffix.path[1..]);
	Run { word, path }
}

/// The search of [`is_included_hkc`]; with `RECORD`, it also records how each pair was reached and, on failure,
/// stores the failing pair last.
struct Hkc<'a, const RECORD: bool> {
	distances_smaller: &'a [State],
	distances_bigger: &'a [State],
	pairs: Vec<InclusionPair>,
	worklist: Vec<usize>,
	/// The pairs stored for each state `x` of the smaller automaton: `(X ∪ Y, Y)` is in the congruence closure
	/// of the stored pairs iff every `x ∈ X` lies in `X_i` of a stored `(X_i ∪ Y_i, Y_i)` with `Y_i ⊆ Y`, which
	/// is the antichain subsumption of `(x, Y)`.
	processed: Vec<ProcessedAntichain>,
	uncovered: Vec<State>,
	/// How each pair was reached, indexed like `pairs`; empty unless `RECORD`.
	steps: Vec<Step>,
	/// How the pair being visited was reached; set by the caller of `visit` only when `RECORD`, so that the
	/// boolean search passes nothing more.
	reached_by: Step,
}

impl<const RECORD: bool> Hkc<'_, RECORD> {
	/// Stores and schedules the pair (X ∪ Y, Y), reached by `reached_by`, unless it is in the congruence closure;
	/// false if it shows that inclusion does not hold.
	fn visit(&mut self, mut smaller_set: Vec<State>, mut bigger_set: Vec<State>) -> bool {
		let distance_smaller = drop_useless(&mut smaller_set, self.distances_smaller);
		if distance_smaller == UNREACHED {
			return true;
		}
		let distance_bigger = drop_useless(&mut bigger_set, self.distances_bigger);
		// A shortest word accepted from X that is shorter than any accepted from Y is accepted from X ∪ Y only.
		if distance_smaller < distance_bigger {
			if RECORD {
				self.pairs.push(InclusionPair {
					smaller_set,
					bigger_set: Vec::new(),
					live_entries: 0,
				});
				self.steps.push(self.reached_by);
			}
			return false;
		}

		let signature = macrostate_signature(&bigger_set);
		self.uncovered.clear();
		for &state in &smaller_set {
			if !self.processed[state as usize].subsumes(&self.pairs, &bigger_set, signature) {
				self.uncovered.push(state);
			}
		}
		if self.uncovered.is_empty() {
			return true;
		}

		// Only the uncovered states get an entry. Their antichains do not hold the new pair yet, so pruning them
		//  before storing it prunes the same pairs as libmata's pruning after.
		for &state in &self.uncovered {
			self.processed[state as usize].prune(
				&mut self.pairs,
				&bigger_set,
				signature,
				|pruned| {
					pruned.live_entries -= 1;
				},
			);
		}
		let pair_idx = self.pairs.len();
		self.pairs.push(InclusionPair {
			smaller_set,
			bigger_set,
			live_entries: self.uncovered.len(),
		});
		for &state in &self.uncovered {
			self.processed[state as usize].insert(&self.pairs, pair_idx, signature);
		}
		if RECORD {
			self.steps.push(self.reached_by);
		}
		self.worklist.push(pair_idx);
		true
	}
}

/// Whether the language of `smaller` is included in the language of `bigger`: libmata's
/// `algorithms::is_included_hkc(smaller, bigger)`, which reads epsilon as an ordinary symbol.
#[must_use]
pub fn is_included_hkc(smaller: &Nfa, bigger: &Nfa) -> bool {
	let distances_smaller = distances_to_final(smaller);
	let distances_bigger = distances_to_final(bigger);
	search::<false>(smaller, bigger, &distances_smaller, &distances_bigger).1
}

/// A counterexample run of HKC inclusion through `smaller`'s states, or `None` when included: libmata's
/// `algorithms::is_included_hkc(smaller, bigger, nullptr, &cex)`, which reads epsilon as an ordinary symbol.
#[must_use]
pub fn is_included_hkc_with_witness(smaller: &Nfa, bigger: &Nfa) -> Option<Run> {
	let distances_smaller = distances_to_final(smaller);
	let distances_bigger = distances_to_final(bigger);
	let (hkc, included) = search::<true>(smaller, bigger, &distances_smaller, &distances_bigger);
	(!included).then(|| {
		accepting_run(
			smaller,
			&distances_smaller,
			&hkc.pairs,
			&hkc.steps,
			hkc.pairs.len() - 1,
		)
	})
}

/// The HKC search and whether it proved inclusion; on failure with `RECORD`, the failing pair is the last one.
fn search<'a, const RECORD: bool>(
	smaller: &Nfa,
	bigger: &Nfa,
	distances_smaller: &'a [State],
	distances_bigger: &'a [State],
) -> (Hkc<'a, RECORD>, bool) {
	let mut hkc = Hkc::<RECORD> {
		distances_smaller,
		distances_bigger,
		pairs: Vec::new(),
		worklist: Vec::new(),
		processed: (0..smaller.num_states())
			.map(|_| ProcessedAntichain::default())
			.collect(),
		uncovered: Vec::new(),
		steps: Vec::new(),
		// The initial pair is its own parent.
		reached_by: Step {
			parent: 0,
			symbol: 0,
		},
	};
	let mut initial_smaller = smaller.initial.as_slice().to_vec();
	initial_smaller.sort_unstable();
	let mut initial_bigger = bigger.initial.as_slice().to_vec();
	initial_bigger.sort_unstable();
	if !hkc.visit(initial_smaller, initial_bigger) {
		return (hkc, false);
	}

	let mut smaller_iterator = SyncIter::new();
	let mut bigger_iterator = SyncIter::new();
	while let Some(pair_idx) = hkc.worklist.pop() {
		let pair = &hkc.pairs[pair_idx];
		if pair.live_entries == 0 {
			continue;
		}
		smaller_iterator.reset();
		bigger_iterator.reset();
		for &state in &pair.smaller_set {
			smaller_iterator.push(smaller.delta.state_post(state));
		}
		for &state in &pair.bigger_set {
			bigger_iterator.push(bigger.delta.state_post(state));
		}
		// A symbol that X cannot read leads to (Y', Y'), which is trivially in the closure.
		while smaller_iterator.advance() {
			let symbol = smaller_iterator.symbol();
			let bigger_succ = if bigger_iterator.synchronize_with(symbol) {
				bigger_iterator.unify_targets()
			} else {
				Vec::new()
			};
			if RECORD {
				hkc.reached_by = Step {
					parent: pair_idx,
					symbol,
				};
			}
			if !hkc.visit(smaller_iterator.unify_targets(), bigger_succ) {
				return (hkc, false);
			}
		}
	}
	(hkc, true)
}
