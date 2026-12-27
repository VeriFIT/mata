//! Language inclusion by bisimulation up to congruence directly over interval posts.

use crate::nfaintv::{Interval, IntervalPostEntry, NfaIntv};
use crate::ops::inclusion::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use crate::{Run, SmallStateSet, State, Symbol};

use super::antichain::MacrostateSuccessors;
use super::universal::MacrostatePost;

const UNREACHED: State = State::MAX;

struct InclusionPair {
	smaller_set: Vec<State>,
	bigger_set: Vec<State>,
	live_entries: usize,
}

impl Macrostate for InclusionPair {
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

#[derive(Clone, Copy)]
struct Step {
	parent: usize,
	symbol: Symbol,
}

fn drop_useless(set: &mut Vec<State>, distances: &[State]) -> State {
	let mut minimum = UNREACHED;
	set.retain(|&state| {
		let distance = distances[state as usize];
		minimum = minimum.min(distance);
		distance != UNREACHED
	});
	minimum
}

fn closest_to_final(set: &[State], distances: &[State]) -> State {
	let mut closest = set[0];
	for &state in &set[1..] {
		if distances[state as usize] < distances[closest as usize] {
			closest = state;
		}
	}
	closest
}

fn accepting_run(
	aut: &NfaIntv,
	distances: &[State],
	pairs: &[InclusionPair],
	steps: &[Step],
	mut node: usize,
) -> Run {
	let mut state = closest_to_final(&pairs[node].smaller_set, distances);
	let suffix = aut.get_shortest_accepting_run_from_state(state, distances);
	let mut word = Vec::new();
	let mut path = vec![state];
	while steps[node].parent != node {
		let step = steps[node];
		state = *pairs[step.parent]
			.smaller_set
			.iter()
			.find(|&&source| aut.delta.contains(source, step.symbol, state))
			.expect("a parent state reads the step into the macrostate");
		word.push(step.symbol);
		path.push(state);
		node = step.parent;
	}
	word.reverse();
	path.reverse();
	word.extend(suffix.word);
	path.extend(&suffix.path[1..]);
	Run { word, path }
}

struct Hkc<'a, const RECORD: bool> {
	distances_smaller: &'a [State],
	distances_bigger: &'a [State],
	pairs: Vec<InclusionPair>,
	worklist: Vec<usize>,
	processed: Vec<ProcessedAntichain>,
	uncovered: Vec<State>,
	steps: Vec<Step>,
	reached_by: Step,
}

impl<const RECORD: bool> Hkc<'_, RECORD> {
	fn visit(&mut self, mut smaller_set: Vec<State>, mut bigger_set: Vec<State>) -> bool {
		let distance_smaller = drop_useless(&mut smaller_set, self.distances_smaller);
		if distance_smaller == UNREACHED {
			return true;
		}
		let distance_bigger = drop_useless(&mut bigger_set, self.distances_bigger);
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
		for &state in &self.uncovered {
			self.processed[state as usize].prune(
				&mut self.pairs,
				&bigger_set,
				signature,
				|pruned| pruned.live_entries -= 1,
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

fn search<'a, const RECORD: bool>(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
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

	let mut post = MacrostatePost::default();
	let mut successors = MacrostateSuccessors::new(&bigger.delta, distances_bigger);
	while let Some(pair_idx) = hkc.worklist.pop() {
		{
			let pair = &hkc.pairs[pair_idx];
			if pair.live_entries == 0 {
				continue;
			}
			post.prepare(&smaller.delta, &pair.smaller_set);
			successors.reset(&pair.bigger_set);
		}
		let completed = post.for_each_piece(|interval, smaller_targets| {
			let entry = IntervalPostEntry {
				interval,
				targets: SmallStateSet::from_sorted(&smaller_targets),
			};
			for piece in successors.pieces(&entry) {
				if RECORD {
					hkc.reached_by = Step {
						parent: pair_idx,
						symbol: piece.lo,
					};
				}
				if !hkc.visit(smaller_targets.clone(), piece.bigger_succ.clone()) {
					return false;
				}
			}
			true
		});
		if !completed {
			return (hkc, false);
		}
	}
	(hkc, true)
}

pub(crate) fn is_included_hkc(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	_alphabet: &[Interval],
	cex: Option<&mut Run>,
) -> bool {
	let distances_smaller = super::structural::distances_to_final(
		&smaller.delta,
		smaller.num_states(),
		&smaller.final_,
	);
	let distances_bigger =
		super::structural::distances_to_final(&bigger.delta, bigger.num_states(), &bigger.final_);
	if let Some(cex) = cex {
		cex.word.clear();
		cex.path.clear();
		let (hkc, included) =
			search::<true>(smaller, bigger, &distances_smaller, &distances_bigger);
		if !included {
			*cex = accepting_run(
				smaller,
				&distances_smaller,
				&hkc.pairs,
				&hkc.steps,
				hkc.pairs.len() - 1,
			);
		}
		included
	} else {
		search::<false>(smaller, bigger, &distances_smaller, &distances_bigger).1
	}
}

pub(crate) fn are_equivalent_hkc(lhs: &NfaIntv, rhs: &NfaIntv, mut cex: Option<&mut Run>) -> bool {
	if cex.is_some() {
		is_included_hkc(lhs, rhs, &[], cex.as_deref_mut()) && is_included_hkc(rhs, lhs, &[], cex)
	} else {
		is_included_hkc(lhs, rhs, &[], None) && is_included_hkc(rhs, lhs, &[], None)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn replays(aut: &NfaIntv, run: &Run) -> bool {
		run.path.len() == run.word.len() + 1
			&& aut.initial.contains(run.path[0])
			&& aut.final_.contains(*run.path.last().unwrap())
			&& run
				.word
				.iter()
				.zip(run.path.windows(2))
				.all(|(&symbol, step)| aut.delta.contains(step[0], symbol, step[1]))
	}

	#[test]
	fn hkc_witness_replays_and_alphabet_is_ignored() {
		let mut smaller = NfaIntv::with_states(3);
		smaller.initial.insert(0);
		smaller.final_.insert(2);
		smaller.add_transition(0, Interval::singleton(1), 1);
		smaller.add_transition(1, Interval::singleton(2), 2);
		let mut bigger = NfaIntv::with_states(2);
		bigger.initial.insert(0);
		bigger.final_.insert(1);
		bigger.add_transition(0, Interval::singleton(1), 1);
		let mut witness = Run::default();
		assert!(!is_included_hkc(&smaller, &bigger, &[], Some(&mut witness)));
		assert_eq!(witness.word, [1, 2]);
		assert_eq!(witness.path, [0, 1, 2]);
		assert!(replays(&smaller, &witness));

		assert!(!is_included_hkc(
			&smaller,
			&bigger,
			&[Interval::singleton(1)],
			None
		));
	}

	#[test]
	fn epsilon_sweep_terminates_and_public_dispatch_removes_epsilon() {
		let mut smaller = NfaIntv::with_states(3);
		smaller.initial.insert(0);
		smaller.initial.insert(1);
		smaller.final_.insert(2);
		smaller.add_transition(0, Interval::singleton(crate::EPSILON), 2);
		smaller.add_transition(1, Interval::singleton(crate::EPSILON), 2);
		let mut bigger = NfaIntv::with_states(2);
		bigger.initial.insert(0);
		bigger.final_.insert(1);
		bigger.add_transition(0, Interval::singleton(crate::EPSILON), 1);
		assert!(is_included_hkc(&smaller, &bigger, &[], None));

		let mut epsilon_smaller = NfaIntv::with_states(2);
		epsilon_smaller.initial.insert(0);
		epsilon_smaller.final_.insert(1);
		epsilon_smaller.add_transition(0, Interval::singleton(crate::EPSILON), 1);
		let mut epsilon_bigger = NfaIntv::with_states(1);
		epsilon_bigger.initial.insert(0);
		epsilon_bigger.final_.insert(0);
		for algorithm in [
			crate::ops::inclusion::InclusionAlgorithm::Naive,
			crate::ops::inclusion::InclusionAlgorithm::Hkc,
		] {
			assert!(super::super::inclusion::is_included(
				&epsilon_smaller,
				&epsilon_bigger,
				&[],
				algorithm
			));
		}
		for algorithm in [
			crate::ops::inclusion::InclusionAlgorithm::Naive,
			crate::ops::inclusion::InclusionAlgorithm::Hkc,
		] {
			assert!(super::super::inclusion::are_equivalent(
				&epsilon_smaller,
				&epsilon_bigger,
				&[],
				algorithm
			));
			assert!(!super::super::inclusion::are_equivalent_epsilon_as_symbol(
				&epsilon_smaller,
				&epsilon_bigger,
				&[],
				algorithm
			));
		}
	}

	#[test]
	fn hkc_equivalence_returns_reverse_witness() {
		let mut lhs = NfaIntv::with_states(2);
		lhs.initial.insert(0);
		lhs.final_.insert(1);
		lhs.add_transition(0, Interval::singleton(1), 1);
		let mut rhs = lhs.clone();
		rhs.add_transition(0, Interval::singleton(2), 1);
		let mut witness = Run::default();
		assert!(!are_equivalent_hkc(&lhs, &rhs, Some(&mut witness)));
		assert_eq!(witness.word, [2]);
		assert_eq!(witness.path, [0, 1]);
	}
}
