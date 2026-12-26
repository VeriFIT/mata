use crate::{SparseSet, State};

use super::SegmentAutomaton;

/// The states reachable from given states of a segment, kept until the next walk (libmata's `Reachability`).
///
/// Segments keep the state numbering of the whole automaton, so the next walk clears only the marks of the last.
#[derive(Default)]
pub(super) struct Reachability {
	marked: Vec<bool>,
	reached: Vec<State>,
}

impl Reachability {
	/// Walks `aut` from `starts` and returns the number of states reached.
	pub(super) fn walk<A: SegmentAutomaton>(&mut self, aut: &A, starts: &[State]) -> usize {
		let Self { marked, reached } = self;
		for state in reached.drain(..) {
			marked[state as usize] = false;
		}
		if marked.len() < aut.num_states() {
			marked.resize(aut.num_states(), false);
		}
		let mut claim = |reached: &mut Vec<State>, state: State| {
			if !std::mem::replace(&mut marked[state as usize], true) {
				reached.push(state);
			}
		};
		for &start in starts {
			claim(reached, start);
		}
		let mut head = 0;
		while let Some(&state) = reached.get(head) {
			head += 1;
			aut.for_each_post(state, |_, _, targets| {
				for &target in targets {
					claim(reached, target);
				}
			});
		}
		reached.len()
	}

	/// Whether the last walk reached `state`.
	pub(super) fn contains(&self, state: State) -> bool {
		self.marked[state as usize]
	}
}

/// `trim_between(None, {final})` for one final state at a time of the same segment (libmata's `FinalTrimmer`).
///
/// The forward reachability and the predecessor index do not depend on the final state and are computed once. Each
/// call walks back only from its final state, so it costs the size of the result, not of the whole automaton.
pub(super) struct FinalTrimmer {
	reachable: Vec<bool>,
	/// The sources of the edges into state `q` are `sources[offsets[q]..offsets[q + 1]]`, reachable ones only.
	offsets: Vec<usize>,
	sources: Vec<State>,
	/// The states the last call kept, ascending.
	kept: Vec<State>,
	/// Their new IDs, `State::MAX` for the other states.
	renaming: Vec<State>,
}

impl FinalTrimmer {
	pub(super) fn new<A: SegmentAutomaton>(aut: &A) -> Self {
		let num_states = aut.num_states();
		let mut reachable = vec![false; num_states];
		let mut order = Vec::with_capacity(num_states);
		for state in aut.initial() {
			reachable[state as usize] = true;
			order.push(state);
		}
		let mut offsets = vec![0; num_states + 1];
		let mut head = 0;
		while let Some(&state) = order.get(head) {
			head += 1;
			aut.for_each_post(state, |_, _, targets| {
				for &target in targets {
					offsets[target as usize + 1] += 1;
					if !std::mem::replace(&mut reachable[target as usize], true) {
						order.push(target);
					}
				}
			});
		}
		// Degrees into write cursors; filling advances each cursor to the end of its row.
		let mut total = 0;
		for offset in &mut offsets[1..] {
			total += std::mem::replace(offset, total);
		}
		let mut sources = vec![0; total];
		for &source in &order {
			aut.for_each_post(source, |_, _, targets| {
				for &target in targets {
					let cursor = &mut offsets[target as usize + 1];
					sources[*cursor] = source;
					*cursor += 1;
				}
			});
		}
		Self {
			reachable,
			offsets,
			sources,
			kept: Vec::new(),
			renaming: vec![State::MAX; num_states],
		}
	}

	/// Trims `aut`, the automaton this trimmer was built from, to the final state `fin`.
	pub(super) fn trim<A: SegmentAutomaton>(&mut self, aut: &A, fin: State) -> A {
		let Self {
			reachable,
			offsets,
			sources,
			kept,
			renaming,
		} = self;
		for state in kept.drain(..) {
			renaming[state as usize] = State::MAX;
		}
		if !reachable[fin as usize] {
			return A::default();
		}
		// Any ID marks a kept state until all of them are known.
		renaming[fin as usize] = 0;
		kept.push(fin);
		let mut head = 0;
		while let Some(&state) = kept.get(head) {
			head += 1;
			let state = state as usize;
			for &source in &sources[offsets[state]..offsets[state + 1]] {
				if renaming[source as usize] == State::MAX {
					renaming[source as usize] = 0;
					kept.push(source);
				}
			}
		}
		kept.sort_unstable();
		for (renamed, &state) in kept.iter().enumerate() {
			renaming[state as usize] = renamed as State;
		}

		// In the order `trim` leaves them: the last state moves into the place of a removed one.
		let mut initial = aut.initial().as_slice().to_vec();
		let mut next = 0;
		while let Some(state) = initial.get_mut(next) {
			*state = renaming[*state as usize];
			if *state == State::MAX {
				initial.swap_remove(next);
			} else {
				next += 1;
			}
		}
		let initial: SparseSet = initial.into_iter().collect();
		let final_ = [renaming[fin as usize]].into_iter().collect();
		let mut trimmed = A::with_endpoints(kept.len(), initial, final_);
		let mut renamed_targets = Vec::new();
		for (renamed, &state) in kept.iter().enumerate() {
			aut.for_each_post(state, |lo, hi, targets| {
				renamed_targets.clear();
				renamed_targets.extend(
					targets
						.iter()
						.map(|&target| renaming[target as usize])
						.filter(|&target| target != State::MAX),
				);
				trimmed.append_post(renamed as State, lo, hi, &renamed_targets);
			});
		}
		trimmed
	}

	/// The states the last call kept, ascending: the state `q` of its result is `kept()[q]`.
	pub(super) fn kept(&self) -> &[State] {
		&self.kept
	}

	/// The new ID of each state in the result of the last call, `State::MAX` for a removed state.
	pub(super) fn renaming(&self) -> &[State] {
		&self.renaming
	}
}
