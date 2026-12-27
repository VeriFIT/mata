//! libmata's `algorithms::reduce_residual_with`: the subset construction that removes a state as soon as its
//! macrostate is the union of the macrostates of other states (`check_covered_and_covering`,
//! `remove_covered_state`, `Predecessors`).

use super::{StdSubsetMap, intersects, is_subset};
use crate::hash::hash_range;
use crate::sync_iter::SyncIter;
use crate::{Delta, Nfa, State, Symbol, SymbolPost};

/// Incoming transitions `(source, symbol)` of each state of the result, recorded when a transition is added.
/// A removed transition leaves its entry behind, so users check the delta (libmata's `Predecessors`).
#[derive(Debug, Default)]
struct Predecessors {
	predecessors: Vec<Vec<(State, Symbol)>>,
}

impl Predecessors {
	fn add(&mut self, nfa: &mut Nfa, source: State, symbol: Symbol, target: State) {
		nfa.delta.add(source, symbol, target);
		self.record(source, symbol, target);
	}

	fn record(&mut self, source: State, symbol: Symbol, target: State) {
		let target = target as usize;
		if target >= self.predecessors.len() {
			self.predecessors.resize_with(target + 1, Vec::new);
		}
		self.predecessors[target].push((source, symbol));
	}

	/// The transitions to `target` present in `nfa`, each once; forgets the recorded entries.
	fn take_transitions_to(&mut self, nfa: &Nfa, target: State) -> Vec<(State, Symbol)> {
		let Some(recorded) = self.predecessors.get_mut(target as usize) else {
			return Vec::new();
		};
		let mut transitions = std::mem::take(recorded);
		transitions.sort_unstable();
		transitions.dedup();
		transitions.retain(|&(source, symbol)| nfa.delta.contains(source, symbol, target));
		transitions
	}
}

/// libmata's `Delta::remove(source, symbol, target)` of a present transition: the symbol post goes when empty.
fn remove_transition(delta: &mut Delta, source: State, symbol: Symbol, target: State) {
	if source as usize >= delta.num_states() {
		return;
	}
	let post = delta.mutable_state_post(source);
	let index = post
		.search(symbol)
		.expect("removed transitions are present");
	post[index].targets.remove(target);
	if post[index].targets.is_empty() {
		post.remove(index);
	}
}

/// Inserts `state` into the sorted set `set`.
fn insert_state(set: &mut Vec<State>, state: State) {
	if let Err(index) = set.binary_search(&state) {
		set.insert(index, state);
	}
}

/// Removes `state` from the sorted set `set`; returns whether it was there.
fn remove_state(set: &mut Vec<State>, state: State) -> bool {
	match set.binary_search(&state) {
		Ok(index) => {
			set.remove(index);
			true
		}
		Err(_) => false,
	}
}

/// Inserts the sorted set `src` into the sorted set `dst`.
fn insert_states(dst: &mut Vec<State>, src: &[State], scratch: &mut Vec<State>) {
	if src.is_empty() {
		return;
	}
	if dst.last().is_none_or(|&last| last < src[0]) {
		dst.extend_from_slice(src);
		return;
	}
	scratch.clear();
	scratch.reserve(dst.len() + src.len());
	let (mut i, mut j) = (0, 0);
	while i < dst.len() && j < src.len() {
		match dst[i].cmp(&src[j]) {
			std::cmp::Ordering::Less => {
				scratch.push(dst[i]);
				i += 1;
			}
			std::cmp::Ordering::Greater => {
				scratch.push(src[j]);
				j += 1;
			}
			std::cmp::Ordering::Equal => {
				scratch.push(dst[i]);
				i += 1;
				j += 1;
			}
		}
	}
	scratch.extend_from_slice(&dst[i..]);
	scratch.extend_from_slice(&src[j..]);
	std::mem::swap(dst, scratch);
}

/// The construction state of [`reduce_residual_with`].
struct ResidualWith {
	result: Nfa,
	/// The macrostates of the states not covered.
	subset_map: StdSubsetMap,
	/// The macrostates of the covered states, for redirecting new transitions.
	covered: StdSubsetMap,
	/// The union of the macrostates covering each result state.
	covering_states: Vec<Vec<State>>,
	/// The result states covering each result state.
	covering_indexes: Vec<Vec<State>>,
	predecessors: Predecessors,
	scratch: Vec<State>,
}

impl ResidualWith {
	/// libmata's `remove_covered_state`: removes `remove`, replacing it by its covering states.
	fn remove_covered_state(&mut self, remove: State) {
		let covering_set = &self.covering_indexes[remove as usize];
		let result = &mut self.result;
		// Remove all transitions from the covered state.
		result.delta.mutable_state_post(remove).clear();
		// Redirect the transitions to the covered state to the covering set instead.
		for (source, symbol) in self.predecessors.take_transitions_to(result, remove) {
			for &switch_target in covering_set {
				self.predecessors.add(result, source, symbol, switch_target);
			}
			remove_transition(&mut result.delta, source, symbol, remove);
		}
		result.final_.remove(remove);
		if result.initial.contains(remove) {
			result.initial.remove(remove);
			for &new_init in covering_set {
				result.initial.insert(new_init);
			}
		}
	}

	/// libmata's `check_covered_and_covering` for the new result state `target_res` of macrostate `targets`:
	/// records which known macrostates cover it and which it helps cover, and removes those now covered.
	fn check_covered_and_covering(&mut self, target_res: State, targets: &[State]) {
		self.covering_states.push(Vec::new());
		self.covering_indexes.push(Vec::new());
		let target_index = target_res as usize;
		let mut node = self.subset_map.first();
		while let Some(current) = node {
			let key = self.subset_map.key(current);
			let state = self.subset_map.value(current) as usize;
			if is_subset(key, targets) {
				insert_states(
					&mut self.covering_states[target_index],
					key,
					&mut self.scratch,
				);
				insert_state(&mut self.covering_indexes[target_index], state as State);
			} else if is_subset(targets, key) {
				insert_states(&mut self.covering_states[state], targets, &mut self.scratch);
				insert_state(&mut self.covering_indexes[state], target_res);
				// An existing state that has just become fully covered.
				if key == self.covering_states[state] {
					self.replace_covered_in_covering_sets(state);
					self.remove_covered_state(state as State);
					node = self.subset_map.after(current);
					let (key, hash, value) = self.subset_map.extract(current);
					self.covered.insert_new(key, hash, value);
					continue;
				}
			}
			node = self.subset_map.after(current);
		}
	}

	/// A covered state in the covering set of the newly covered `erase_state` is replaced by its covering set,
	/// and so is `erase_state` in the covering sets of the covered states.
	fn replace_covered_in_covering_sets(&mut self, erase_state: usize) {
		let mut node = self.covered.first();
		while let Some(current) = node {
			let state = self.covered.value(current) as usize;
			let indexes = &mut self.covering_indexes;
			if remove_state(&mut indexes[state], erase_state as State) {
				let erased = std::mem::take(&mut indexes[erase_state]);
				insert_states(&mut indexes[state], &erased, &mut self.scratch);
				indexes[erase_state] = erased;
			}
			if remove_state(&mut indexes[erase_state], state as State) {
				let other = std::mem::take(&mut indexes[state]);
				insert_states(&mut indexes[erase_state], &other, &mut self.scratch);
				indexes[state] = other;
			}
			node = self.covered.after(current);
		}
	}
}

/// libmata's `algorithms::reduce_residual_with(nfa)`: the subset construction of `nfa` in which a state whose
/// macrostate is the union of the macrostates of other states is replaced by those states.
#[must_use]
pub fn reduce_residual_with(nfa: &Nfa) -> Nfa {
	let mut st = ResidualWith {
		result: Nfa::new(),
		subset_map: StdSubsetMap::new(),
		covered: StdSubsetMap::new(),
		covering_states: Vec::new(),
		covering_indexes: Vec::new(),
		predecessors: Predecessors::default(),
		scratch: Vec::new(),
	};

	let mut initials_orig = nfa.initial.as_slice().to_vec();
	initials_orig.sort_unstable();
	let initial_res = st.result.add_state();
	st.result.initial.insert(initial_res);
	if intersects(&nfa.final_, &initials_orig) {
		st.result.final_.insert(initial_res);
	}
	let initial_hash = hash_range(&initials_orig);
	st.subset_map
		.insert_new(initials_orig.clone(), initial_hash, initial_res);
	st.covering_states.push(Vec::new());
	st.covering_indexes.push(Vec::new());
	// Assuming all target sets are non-empty.
	let mut worklist: Vec<(State, Vec<State>, u64)> =
		vec![(initial_res, initials_orig, initial_hash)];
	if nfa.delta.is_empty() {
		return st.result;
	}

	let mut sync = SyncIter::new();
	while let Some((state_res, states_orig, orig_hash)) = worklist.pop() {
		if states_orig.is_empty() {
			break;
		}
		sync.reset();
		for &q in &states_orig {
			sync.push(nfa.delta.state_post(q));
		}
		while sync.advance() {
			let current_symbol = sync.symbol();
			let targets = sync.unify_targets();
			let hash = hash_range(&targets);
			let (target_res, add) = if let Some(node) = st.subset_map.find(&targets, hash) {
				(st.subset_map.value(node), true)
			} else if let Some(node) = st.covered.find(&targets, hash) {
				(st.covered.value(node), false)
			} else {
				let target_res = st.result.add_state();
				st.check_covered_and_covering(target_res, &targets);
				if targets == st.covering_states[target_res as usize] {
					st.covered.insert_new(targets, hash, target_res);
					(target_res, false)
				} else {
					// Not covered.
					if intersects(&nfa.final_, &targets) {
						st.result.final_.insert(target_res);
					}
					st.subset_map.insert_new(targets.clone(), hash, target_res);
					worklist.push((target_res, targets, hash));
					(target_res, true)
				}
			};

			if st.covered.contains(&states_orig, orig_hash) {
				continue; // The source state has just been covered: no transitions from it.
			}
			if add {
				let post = st.result.delta.mutable_state_post(state_res);
				if let Err(index) = post.search(current_symbol) {
					post.insert(index, SymbolPost::single(current_symbol, target_res));
				}
				st.predecessors
					.record(state_res, current_symbol, target_res);
			} else {
				for &switch_target in &st.covering_indexes[target_res as usize] {
					st.predecessors
						.add(&mut st.result, state_res, current_symbol, switch_target);
				}
			}
		}
	}
	st.result
}
