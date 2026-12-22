//! libmata's `algorithms::reduce_residual_after`: the subset construction first, then the removal of the
//! macrostates that are unions of smaller ones, with `ResidualCoverage` and `redirect_covered_states`.

use super::StdSubsetMap;
use crate::ops::four_russians::determinize_four_russians_with_subset_map;
use crate::{Nfa, SmallStateSet, State};

/// libmata's `algorithms::reduce_residual_after(nfa)`: the determinization of `nfa` without the states whose
/// macrostates are unions of smaller macrostates, their transitions redirected to those.
#[must_use]
pub fn reduce_residual_after(nfa: &Nfa) -> Nfa {
	let (mut result, macrostates) = determinize_four_russians_with_subset_map(nfa);
	// libmata fills its `std::unordered_map`; equal sizes keep the order of that map, so it is replayed.
	let num_macrostates = macrostates.len();
	let mut subset_map = StdSubsetMap::new();
	// Only the copy of a deterministic automaton fills the map without reserving it first.
	if !nfa.is_deterministic() {
		subset_map.reserve(num_macrostates);
	}
	for (id, macrostate) in macrostates.into_iter().enumerate() {
		let hash = crate::hash::hash_range(&macrostate);
		subset_map.insert_new(macrostate, hash, id as State);
	}

	// Ordered by size from the largest; equal sizes keep the iteration order of the map.
	let mut order: Vec<u32> = Vec::with_capacity(num_macrostates);
	let mut node = subset_map.first();
	while let Some(current) = node {
		order.push(current);
		node = subset_map.after(current);
	}
	order.sort_by_key(|&node| std::cmp::Reverse(subset_map.key(node).len()));
	let macrostate_sets: Vec<&[State]> = order.iter().map(|&node| subset_map.key(node)).collect();
	let result_states: Vec<State> = order.iter().map(|&node| subset_map.value(node)).collect();

	let covered = ResidualCoverage::new(&macrostate_sets, &result_states, nfa.num_states()).run();
	redirect_covered_states(&covered, &mut result);
	result
}

/// The covered states in removal order, with their covering states.
#[derive(Debug, Default)]
struct CoveredStates {
	order: Vec<State>,
	covering_sets: Vec<Vec<State>>,
}

/// Coverage analysis over the macrostates ordered from the largest (libmata's `ResidualCoverage`).
///
/// A macrostate is covered when it is the union of the uncovered smaller macrostates it contains. Membership in
/// the tested macrostate and in the union so far is marked by stamps over the states of the determinized NFA.
struct ResidualCoverage<'a> {
	macrostates: &'a [&'a [State]],
	result_states: &'a [State],
	covered: Vec<bool>,
	visited: Vec<bool>,
	member_stamp: Vec<usize>,
	union_stamp: Vec<usize>,
	stamp: usize,
	covered_states: CoveredStates,
}

impl<'a> ResidualCoverage<'a> {
	fn new(
		macrostates: &'a [&'a [State]],
		result_states: &'a [State],
		num_nfa_states: usize,
	) -> Self {
		ResidualCoverage {
			macrostates,
			result_states,
			covered: vec![false; macrostates.len()],
			visited: vec![false; macrostates.len()],
			member_stamp: vec![0; num_nfa_states],
			union_stamp: vec![0; num_nfa_states],
			stamp: 0,
			covered_states: CoveredStates::default(),
		}
	}

	fn run(mut self) -> CoveredStates {
		let num_macrostates = self.macrostates.len();
		for i in 0..num_macrostates.saturating_sub(1) {
			if self.macrostates[i].len() == 1 {
				break; // Singletons are never covered.
			}
			if self.visited[i] {
				continue;
			}
			self.visited[i] = true;
			self.try_cover(i, i + 1..num_macrostates);
		}
		self.covered_states
	}

	/// Covers macrostate `index` by its uncovered subsets among `candidates` (ascending indexes after `index`),
	/// first trying to cover each of them by its successors in that list.
	fn try_cover(&mut self, index: usize, candidates: impl Iterator<Item = usize>) {
		let mut covering_indexes = Vec::new();
		if !self.find_covering(index, candidates, &mut covering_indexes) {
			return;
		}
		let covering_size = covering_indexes.len() - 1;
		for k in 0..covering_size {
			let candidate = covering_indexes[k];
			if self.macrostates[candidate].len() == 1 {
				break;
			}
			if self.visited[candidate] {
				continue;
			}
			self.visited[candidate] = true;
			self.try_cover(candidate, covering_indexes[k + 1..].iter().copied());
		}

		let mut covering_set: Vec<State> = covering_indexes
			.iter()
			.filter(|&&covering_index| !self.covered[covering_index])
			.map(|&covering_index| self.result_states[covering_index])
			.collect();
		covering_set.sort_unstable();
		covering_set.dedup();
		self.covered_states.order.push(self.result_states[index]);
		self.covered_states.covering_sets.push(covering_set);
		self.covered[index] = true;
	}

	/// Collects the uncovered `candidates` which are subsets of macrostate `index` into `covering_indexes` and
	/// returns whether their union is the macrostate.
	fn find_covering(
		&mut self,
		index: usize,
		candidates: impl Iterator<Item = usize>,
		covering_indexes: &mut Vec<usize>,
	) -> bool {
		self.stamp += 1;
		let stamp = self.stamp;
		let macrostate = self.macrostates[index];
		for &state in macrostate {
			self.member_stamp[state as usize] = stamp;
		}
		let mut num_united = 0;
		for candidate in candidates {
			if self.covered[candidate] {
				continue;
			}
			let candidate_macrostate = self.macrostates[candidate];
			if !candidate_macrostate
				.iter()
				.all(|&state| self.member_stamp[state as usize] == stamp)
			{
				continue;
			}
			covering_indexes.push(candidate);
			for &state in candidate_macrostate {
				if self.union_stamp[state as usize] != stamp {
					self.union_stamp[state as usize] = stamp;
					num_united += 1;
				}
			}
		}
		num_united == macrostate.len()
	}
}

/// Redirects all transitions and initial states from the covered states to their covering states and drops the
/// covered states' outgoing transitions and finality (libmata's `redirect_covered_states`).
///
/// A covering set holds only states not covered at removal time, so states covered later are resolved first.
fn redirect_covered_states(covered_states: &CoveredStates, nfa: &mut Nfa) {
	const NOT_COVERED: usize = usize::MAX;
	let num_covered = covered_states.order.len();
	if num_covered == 0 {
		return;
	}
	let mut covered_index = vec![NOT_COVERED; nfa.num_states()];
	for (i, &state) in covered_states.order.iter().enumerate() {
		covered_index[state as usize] = i;
	}

	let mut resolved: Vec<Vec<State>> = vec![Vec::new(); num_covered];
	for i in (0..num_covered).rev() {
		let mut set = Vec::new();
		for &covering in &covered_states.covering_sets[i] {
			match covered_index[covering as usize] {
				NOT_COVERED => set.push(covering),
				covering_index => set.extend_from_slice(&resolved[covering_index]),
			}
		}
		set.sort_unstable();
		set.dedup();
		resolved[i] = set;
	}

	let is_covered = |state: State| covered_index[state as usize] != NOT_COVERED;
	let mut targets: Vec<State> = Vec::new();
	for (source, post) in nfa.delta.posts_mut().iter_mut().enumerate() {
		if is_covered(source as State) {
			post.clear();
			continue;
		}
		for symbol_post in post.iter_mut() {
			if !symbol_post.targets.iter().any(|&target| is_covered(target)) {
				continue;
			}
			targets.clear();
			for &target in &symbol_post.targets {
				match covered_index[target as usize] {
					NOT_COVERED => targets.push(target),
					index => targets.extend_from_slice(&resolved[index]),
				}
			}
			targets.sort_unstable();
			targets.dedup();
			symbol_post.targets = SmallStateSet::from_sorted(&targets);
		}
	}

	for (i, &state) in covered_states.order.iter().enumerate() {
		nfa.final_.remove(state);
		if nfa.initial.contains(state) {
			nfa.initial.remove(state);
			for &covering in &covered_states.covering_sets[i] {
				nfa.initial.insert(covering);
			}
		}
	}
}
