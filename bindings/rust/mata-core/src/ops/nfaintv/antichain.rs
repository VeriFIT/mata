//! Antichain inclusion and equivalence directly over interval posts.

use std::borrow::Cow;

use crate::nfaintv::{Delta, IntervalPostEntry, NfaIntv};
use crate::ops::inclusion::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use crate::{Run, State, Symbol};

const UNREACHED: State = State::MAX;

fn sorted(states: &crate::SparseSet) -> Vec<State> {
	let mut states = states.as_slice().to_vec();
	states.sort_unstable();
	states
}

fn are_disjoint(initial: &crate::SparseSet, final_: &crate::SparseSet) -> bool {
	!initial.iter().any(|state| final_.contains(state))
}

#[derive(Clone, Copy)]
struct Overlap<'a> {
	lo: Symbol,
	hi: Symbol,
	targets: &'a crate::SmallStateSet,
}

pub(crate) struct Piece {
	pub(crate) lo: Symbol,
	pub(crate) bigger_succ: Vec<State>,
}

pub(crate) struct MacrostateSuccessors<'a> {
	delta: &'a Delta,
	distances_bigger: &'a [State],
	posts: Vec<&'a [IntervalPostEntry]>,
	cursors: Vec<usize>,
	overlaps: Vec<Overlap<'a>>,
	starts: Vec<Symbol>,
	active_overlaps: Vec<usize>,
	active: Vec<&'a crate::SmallStateSet>,
	words: Vec<u64>,
	succ: Vec<State>,
	pieces: Vec<Piece>,
}

impl<'a> MacrostateSuccessors<'a> {
	pub(crate) fn new(delta: &'a Delta, distances_bigger: &'a [State]) -> Self {
		Self {
			delta,
			distances_bigger,
			posts: Vec::new(),
			cursors: Vec::new(),
			overlaps: Vec::new(),
			starts: Vec::new(),
			active_overlaps: Vec::new(),
			active: Vec::new(),
			words: Vec::new(),
			succ: Vec::new(),
			pieces: Vec::new(),
		}
	}

	pub(crate) fn reset(&mut self, macrostate: &[State]) {
		self.posts.clear();
		for &state in macrostate {
			let entries = self.delta[state].entries();
			if !entries.is_empty() {
				self.posts.push(entries);
			}
		}
		self.cursors.clear();
		self.cursors.resize(self.posts.len(), 0);
	}

	pub(crate) fn pieces(&mut self, entry: &IntervalPostEntry) -> &mut [Piece] {
		self.pieces.clear();
		self.overlaps.clear();
		let mut whole = true;
		for (post, entries) in self.posts.iter().enumerate() {
			let cursor = &mut self.cursors[post];
			while *cursor < entries.len() && entries[*cursor].interval.hi < entry.interval.lo {
				*cursor += 1;
			}
			for overlapping in &entries[*cursor..] {
				if overlapping.interval.lo > entry.interval.hi {
					break;
				}
				self.overlaps.push(Overlap {
					lo: overlapping.interval.lo.max(entry.interval.lo),
					hi: overlapping.interval.hi.min(entry.interval.hi),
					targets: &overlapping.targets,
				});
				whole = whole
					&& overlapping.interval.lo <= entry.interval.lo
					&& entry.interval.hi <= overlapping.interval.hi;
			}
		}
		if whole {
			self.active.clear();
			self.active
				.extend(self.overlaps.iter().map(|overlap| overlap.targets));
			self.add_piece(entry.interval.lo);
			return &mut self.pieces;
		}

		self.starts.clear();
		self.starts.push(entry.interval.lo);
		for overlap in &self.overlaps {
			self.starts.push(overlap.lo);
			if overlap.hi < entry.interval.hi {
				self.starts.push(overlap.hi + 1);
			}
		}
		self.starts.sort_unstable();
		self.starts.dedup();
		self.overlaps.sort_unstable_by_key(|overlap| overlap.lo);
		self.active_overlaps.clear();
		let mut next = 0;
		for start_index in 0..self.starts.len() {
			let start = self.starts[start_index];
			self.active_overlaps
				.retain(|&index| self.overlaps[index].hi >= start);
			while next < self.overlaps.len() && self.overlaps[next].lo <= start {
				self.active_overlaps.push(next);
				next += 1;
			}
			self.active.clear();
			self.active.extend(
				self.active_overlaps
					.iter()
					.map(|&index| self.overlaps[index].targets),
			);
			self.add_piece(start);
		}
		&mut self.pieces
	}

	fn add_piece(&mut self, lo: Symbol) {
		self.unite_useful_targets();
		if self
			.pieces
			.last()
			.is_some_and(|piece| piece.bigger_succ == self.succ)
		{
			return;
		}
		self.pieces.push(Piece {
			lo,
			bigger_succ: self.succ.clone(),
		});
	}

	fn unite_useful_targets(&mut self) {
		self.succ.clear();
		if self.active.len() == 1 {
			self.succ.extend_from_slice(self.active[0]);
		} else if self.active.len() == 2 {
			self.succ = crate::sync_iter::merge(self.active[0], self.active[1]);
		} else if self.active.len() > 2 {
			let num_of_targets = self.active.iter().map(|targets| targets.len()).sum();
			let min_target = self
				.active
				.iter()
				.map(|targets| targets[0])
				.min()
				.expect("active targets");
			let max_target = self
				.active
				.iter()
				.map(|targets| targets[targets.len() - 1])
				.max()
				.expect("active targets");
			let first_word = (min_target / 64) as usize;
			let num_words = (max_target / 64) as usize - first_word + 1;
			if num_words <= num_of_targets {
				self.words.clear();
				self.words.resize(num_words, 0);
				for &targets in &self.active {
					for &target in targets {
						self.words[(target / 64) as usize - first_word] |= 1u64 << (target % 64);
					}
				}
				for (index, &word) in self.words.iter().enumerate() {
					let base = ((first_word + index) * 64) as State;
					for bit in 0..64 {
						if word & (1u64 << bit) != 0 {
							self.succ.push(base + bit);
						}
					}
				}
			} else {
				for &targets in &self.active {
					self.succ.extend_from_slice(targets);
				}
				self.succ.sort_unstable();
				self.succ.dedup();
			}
		}
		self.succ
			.retain(|&state| self.distances_bigger[state as usize] != UNREACHED);
	}
}

struct InclusionNode {
	smaller_state: State,
	bigger_set: Vec<State>,
	dominated: bool,
}

impl Macrostate for InclusionNode {
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

#[derive(Clone, Copy)]
struct Step {
	parent: usize,
	symbol: Symbol,
}

fn trace_back(nodes: &[InclusionNode], steps: &[Step], node_idx: usize, cex: &mut Run) {
	let mut current = node_idx;
	while steps[current].parent != current {
		cex.word.push(steps[current].symbol);
		current = steps[current].parent;
		cex.path.push(nodes[current].smaller_state);
	}
	cex.word.reverse();
	cex.path.reverse();
}

type InitialSearch = (
	Vec<InclusionNode>,
	Vec<Step>,
	Vec<usize>,
	Vec<ProcessedAntichain>,
);

fn initialize_nodes<const RECORD: bool>(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	distances_smaller: &[State],
	distances_bigger: &[State],
) -> Result<InitialSearch, State> {
	let mut nodes = Vec::new();
	let mut steps = Vec::new();
	let mut worklist = Vec::new();
	let mut processed = vec![ProcessedAntichain::default(); smaller.num_states()];
	for state in &smaller.initial {
		if smaller.final_.contains(state) && are_disjoint(&bigger.initial, &bigger.final_) {
			return Err(state);
		}
		if distances_smaller[state as usize] == UNREACHED {
			continue;
		}
		let mut bigger_set = sorted(&bigger.initial);
		bigger_set.retain(|&state| distances_bigger[state as usize] != UNREACHED);
		let signature = macrostate_signature(&bigger_set);
		let node_idx = nodes.len();
		nodes.push(InclusionNode {
			smaller_state: state,
			bigger_set,
			dominated: false,
		});
		if RECORD {
			steps.push(Step {
				parent: node_idx,
				symbol: 0,
			});
		}
		worklist.push(node_idx);
		processed[state as usize].insert(&nodes, node_idx, signature);
	}
	Ok((nodes, steps, worklist, processed))
}

fn is_included<const DOMINATE: bool, const RECORD: bool>(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	distances_smaller: &[State],
	distances_bigger: &[State],
	mut cex: Option<&mut Run>,
) -> bool {
	if let Some(cex) = cex.as_deref_mut() {
		cex.word.clear();
		cex.path.clear();
	}
	let (mut nodes, mut steps, mut worklist, mut processed) =
		match initialize_nodes::<RECORD>(smaller, bigger, distances_smaller, distances_bigger) {
			Ok(initial) => initial,
			Err(state) => {
				if RECORD {
					cex.as_deref_mut().expect("a witness").path = vec![state];
				}
				return false;
			}
		};
	let min_dst = |set: &[State]| {
		set.iter()
			.map(|&state| distances_bigger[state as usize])
			.min()
			.unwrap_or(UNREACHED)
	};

	let mut successors = MacrostateSuccessors::new(&bigger.delta, distances_bigger);
	while let Some(node_idx) = worklist.pop() {
		if nodes[node_idx].dominated {
			continue;
		}
		let smaller_state = nodes[node_idx].smaller_state;
		let smaller_post = &smaller.delta[smaller_state];
		successors.reset(&nodes[node_idx].bigger_set);

		for smaller_entry in smaller_post {
			for piece in successors.pieces(smaller_entry) {
				let bigger_succ = &mut piece.bigger_succ;
				let bigger_succ_min_dst = min_dst(bigger_succ);
				let bigger_succ_signature = macrostate_signature(bigger_succ);
				for (target_index, &smaller_succ) in smaller_entry.targets.iter().enumerate() {
					let smaller_succ_dst = distances_smaller[smaller_succ as usize];
					if smaller_succ_dst == UNREACHED {
						continue;
					}
					if smaller_succ_dst < bigger_succ_min_dst {
						if RECORD {
							let cex = cex.as_deref_mut().expect("a witness");
							cex.word.push(piece.lo);
							cex.path.push(smaller_state);
							trace_back(&nodes, &steps, node_idx, cex);
							let run = smaller.get_shortest_accepting_run_from_state(
								smaller_succ,
								distances_smaller,
							);
							cex.word.extend(run.word);
							cex.path.extend(run.path);
						}
						return false;
					}
					let processed = &mut processed[smaller_succ as usize];
					let seen = if DOMINATE {
						processed.subsumes(&nodes, bigger_succ, bigger_succ_signature)
					} else {
						processed.contains_exact(&nodes, bigger_succ, bigger_succ_signature)
					};
					if seen {
						continue;
					}
					if DOMINATE {
						processed.prune(&mut nodes, bigger_succ, bigger_succ_signature, |node| {
							node.dominated = true;
						});
					}
					let succ_idx = nodes.len();
					let last_target = target_index + 1 == smaller_entry.targets.len();
					nodes.push(InclusionNode {
						smaller_state: smaller_succ,
						bigger_set: if last_target {
							std::mem::take(bigger_succ)
						} else {
							bigger_succ.clone()
						},
						dominated: false,
					});
					if RECORD {
						steps.push(Step {
							parent: node_idx,
							symbol: piece.lo,
						});
					}
					processed.insert(&nodes, succ_idx, bigger_succ_signature);
					worklist.push(succ_idx);
				}
			}
		}
	}
	true
}

pub(crate) fn is_included_antichains(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	cex: Option<&mut Run>,
) -> bool {
	let distances_smaller = super::structural::distances_to_final(
		&smaller.delta,
		smaller.num_states(),
		&smaller.final_,
	);
	let distances_bigger =
		super::structural::distances_to_final(&bigger.delta, bigger.num_states(), &bigger.final_);
	if cex.is_some() {
		is_included::<true, true>(smaller, bigger, &distances_smaller, &distances_bigger, cex)
	} else {
		is_included::<true, false>(smaller, bigger, &distances_smaller, &distances_bigger, None)
	}
}

pub(crate) fn restricted_operands<'a>(
	smaller: &'a NfaIntv,
	bigger: &'a NfaIntv,
	alphabet: &[crate::nfaintv::Interval],
) -> (Cow<'a, NfaIntv>, Cow<'a, NfaIntv>) {
	let alphabet = (!alphabet.is_empty()).then(|| super::normalize_intervals(alphabet.to_vec()));
	let restrict = |aut: &'a NfaIntv| {
		if let Some(alphabet) = &alphabet {
			let mut restricted = aut.clone();
			super::restrict_to(&mut restricted, alphabet);
			Cow::Owned(restricted)
		} else {
			Cow::Borrowed(aut)
		}
	};
	(restrict(smaller), restrict(bigger))
}

pub(crate) fn is_included_naive(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	alphabet: &[crate::nfaintv::Interval],
	cex: Option<&mut Run>,
) -> bool {
	let (smaller, bigger) = restricted_operands(smaller, bigger, alphabet);
	let distances_smaller = super::structural::distances_to_final(
		&smaller.delta,
		smaller.num_states(),
		&smaller.final_,
	);
	let distances_bigger =
		super::structural::distances_to_final(&bigger.delta, bigger.num_states(), &bigger.final_);
	if cex.is_some() {
		is_included::<false, true>(
			&smaller,
			&bigger,
			&distances_smaller,
			&distances_bigger,
			cex,
		)
	} else {
		is_included::<false, false>(
			&smaller,
			&bigger,
			&distances_smaller,
			&distances_bigger,
			None,
		)
	}
}

pub(crate) fn are_equivalent_naive(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	alphabet: &[crate::nfaintv::Interval],
	mut cex: Option<&mut Run>,
) -> bool {
	if cex.is_some() {
		is_included_naive(lhs, rhs, alphabet, cex.as_deref_mut())
			&& is_included_naive(rhs, lhs, alphabet, cex)
	} else {
		is_included_naive(lhs, rhs, alphabet, None) && is_included_naive(rhs, lhs, alphabet, None)
	}
}

pub(crate) fn are_equivalent_antichains(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	mut cex: Option<&mut Run>,
) -> bool {
	let distances_lhs =
		super::structural::distances_to_final(&lhs.delta, lhs.num_states(), &lhs.final_);
	let distances_rhs =
		super::structural::distances_to_final(&rhs.delta, rhs.num_states(), &rhs.final_);
	if cex.is_some() {
		is_included::<true, true>(lhs, rhs, &distances_lhs, &distances_rhs, cex.as_deref_mut())
			&& is_included::<true, true>(rhs, lhs, &distances_rhs, &distances_lhs, cex)
	} else {
		is_included::<true, false>(lhs, rhs, &distances_lhs, &distances_rhs, None)
			&& is_included::<true, false>(rhs, lhs, &distances_rhs, &distances_lhs, None)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::nfaintv::Interval;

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
	fn inclusion_witness_replays_from_initial_to_final() {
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
		assert!(!is_included_antichains(
			&smaller,
			&bigger,
			Some(&mut witness)
		));
		assert_eq!(witness.word, [1, 2]);
		assert_eq!(witness.path, [0, 1, 2]);
		assert!(replays(&smaller, &witness));
		assert!(!bigger.is_in_lang(&witness.word, false));
	}

	#[test]
	fn naive_inclusion_deduplicates_cycles_and_keeps_epsilon() {
		let mut smaller = NfaIntv::with_states(2);
		smaller.initial.insert(0);
		smaller.final_.insert(1);
		smaller.add_transition(0, Interval::singleton(1), 0);
		smaller.add_transition(0, Interval::singleton(1), 1);
		let mut bigger = NfaIntv::with_states(1);
		bigger.initial.insert(0);
		bigger.final_.insert(0);
		bigger.add_transition(0, Interval::singleton(1), 0);
		assert!(is_included_naive(&smaller, &bigger, &[], None));

		let mut epsilon_smaller = NfaIntv::with_states(2);
		epsilon_smaller.initial.insert(0);
		epsilon_smaller.final_.insert(1);
		epsilon_smaller.add_transition(0, Interval::singleton(crate::EPSILON), 1);
		let epsilon_bigger = NfaIntv::with_states(1);
		let mut witness = Run::default();
		assert!(!is_included_naive(
			&epsilon_smaller,
			&epsilon_bigger,
			&[],
			Some(&mut witness)
		));
		assert_eq!(witness.word, [crate::EPSILON]);
		assert_eq!(witness.path, [0, 1]);
	}

	#[test]
	fn naive_inclusion_respects_the_requested_alphabet() {
		let mut smaller = NfaIntv::with_states(2);
		smaller.initial.insert(0);
		smaller.final_.insert(1);
		smaller.add_transition(0, Interval::singleton(1), 1);
		smaller.add_transition(0, Interval::singleton(2), 1);
		let mut bigger = NfaIntv::with_states(2);
		bigger.initial.insert(0);
		bigger.final_.insert(1);
		bigger.add_transition(0, Interval::singleton(1), 1);

		assert!(is_included_naive(
			&smaller,
			&bigger,
			&[Interval::singleton(1)],
			None
		));
		assert!(!is_included_naive(&smaller, &bigger, &[], None));
	}

	#[test]
	fn naive_equivalence_restricts_both_directions_and_returns_reverse_witness() {
		let mut lhs = NfaIntv::with_states(2);
		lhs.initial.insert(0);
		lhs.final_.insert(1);
		lhs.add_transition(0, Interval::singleton(1), 1);
		let mut rhs = lhs.clone();
		rhs.add_transition(0, Interval::singleton(2), 1);

		assert!(are_equivalent_naive(
			&lhs,
			&rhs,
			&[Interval::singleton(1)],
			None
		));
		let mut witness = Run::default();
		assert!(!are_equivalent_naive(&lhs, &rhs, &[], Some(&mut witness)));
		assert_eq!(witness.word, [2]);
		assert_eq!(witness.path, [0, 1]);
	}
}
