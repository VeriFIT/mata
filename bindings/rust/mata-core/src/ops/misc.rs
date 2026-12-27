//! Small operations: unifying the initial or final states (libmata's `Nfa::unify_initial`,
//! `Nfa::unify_final`), the one-letter automaton (`Nfa::get_one_letter_aut`), completeness and minimality
//! (`Nfa::is_complete`, `Nfa::is_minimal`), flatness and symbol queries, DFA conversion, the in-place
//! concatenation and its powers (`Nfa::concatenate`, `concatenate_nth_power`), Brzozowski's complement
//! (`algorithms::complement_brzozowski`), and the union of complete DFAs (`union_det_complete`).

use std::fmt;

use super::composite::{minimize_brzozowski, restrict};
use super::four_russians::determinize_four_russians;
use super::minimize::refine_by_hopcroft;
use super::product::{ProductFinalStateCondition, product};
use super::structural::connect_concatenation;
use crate::sync_iter::SyncIter;
use crate::{EPSILON, Nfa, SmallStateSet, State, StatePost, Symbol, SymbolPost};

/// A transition symbol outside the alphabet given to [`Nfa::is_complete`] (libmata throws
/// `std::runtime_error`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SymbolOutsideAlphabet;

impl fmt::Display for SymbolOutsideAlphabet {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("is_complete: encountered a symbol that is not in the provided alphabet")
	}
}

impl std::error::Error for SymbolOutsideAlphabet {}

/// An operand of [`union_det_complete`] that is not a complete DFA (libmata throws `std::invalid_argument`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotCompleteDfa {
	/// An operand is not deterministic.
	Nondeterministic,
	/// An operand is not complete over its own symbols.
	Incomplete,
}

impl fmt::Display for NotCompleteDfa {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			NotCompleteDfa::Nondeterministic => {
				"union_det_complete requires deterministic automata."
			}
			NotCompleteDfa::Incomplete => "union_det_complete requires complete automata.",
		})
	}
}

impl std::error::Error for NotCompleteDfa {}

impl Nfa {
	/// Replaces several initial states (or any, with `force_new_state`) by one new state with the union of
	/// their transitions (libmata's `Nfa::unify_initial`).
	pub fn unify_initial(&mut self, force_new_state: bool) {
		if !force_new_state && self.initial.len() <= 1 {
			return;
		}
		let is_final = self.initial.iter().any(|state| self.final_.contains(state));
		let new_initial = self.add_state();

		// The synchronized iterator yields the symbols in increasing order, so the new post stays sorted.
		let mut new_post: Vec<SymbolPost> = Vec::new();
		let mut iter = SyncIter::new();
		for state in &self.initial {
			iter.push(self.delta.state_post(state));
		}
		while iter.advance() {
			let symbol = iter.symbol();
			let targets = iter.unify_targets();
			new_post.push(SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(&targets),
			});
		}
		*self.delta.mutable_state_post(new_initial) = StatePost(new_post);

		if is_final {
			self.final_.insert(new_initial);
		}
		self.initial.clear();
		self.initial.insert(new_initial);
	}

	/// Replaces several final states (or any, with `force_new_state`) by one new state that every transition
	/// into a final state also reaches (libmata's `Nfa::unify_final`).
	pub fn unify_final(&mut self, force_new_state: bool) {
		if !force_new_state && self.final_.len() <= 1 {
			return;
		}
		let is_initial = self.final_.iter().any(|state| self.initial.contains(state));
		let new_final = self.add_state();
		let final_ = &self.final_;
		for post in self.delta.posts_mut() {
			for symbol_post in post.iter_mut() {
				if symbol_post
					.targets
					.iter()
					.any(|&target| final_.contains(target))
				{
					// The new state is larger than every state, so the targets stay sorted.
					symbol_post.targets.push_back(new_final);
				}
			}
		}
		if is_initial {
			self.initial.insert(new_final);
		}
		self.final_.clear();
		self.final_.insert(new_final);
	}

	/// The automaton with the states, initial and final states of `self` and every transition relabelled to
	/// `symbol` (libmata's `Nfa::get_one_letter_aut`).
	#[must_use]
	pub fn get_one_letter_aut(&self, symbol: Symbol) -> Nfa {
		let num_states = self.num_states();
		let mut posts: Vec<StatePost> = Vec::with_capacity(num_states);
		// libmata adds the transitions one by one; the targets of a state, sorted and unique, are the same set.
		let mut targets: Vec<State> = Vec::new();
		for post in self.delta.posts() {
			targets.clear();
			for symbol_post in post.iter() {
				targets.extend_from_slice(&symbol_post.targets);
			}
			if targets.is_empty() {
				posts.push(StatePost::new());
				continue;
			}
			if post.len() > 1 {
				targets.sort_unstable();
				targets.dedup();
			}
			posts.push(StatePost(vec![SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(&targets),
			}]));
		}
		posts.resize(num_states, StatePost::new());
		Nfa {
			delta: crate::Delta::from_posts(posts),
			initial: self.initial.clone(),
			final_: self.final_.clone(),
		}
	}

	/// Whether every state reachable from an initial state has a transition over each of the sorted, unique
	/// `symbols` (libmata's `Nfa::is_complete`).
	///
	/// # Errors
	///
	/// [`SymbolOutsideAlphabet`] when a reachable state has a transition over a symbol not in `symbols`; it
	/// takes precedence over a missing symbol of the same state.
	pub fn is_complete(&self, symbols: &[Symbol]) -> Result<bool, SymbolOutsideAlphabet> {
		let mut visited = vec![false; self.num_states()];
		let mut worklist: Vec<State> = Vec::with_capacity(self.initial.len());
		for state in &self.initial {
			worklist.push(state);
			visited[state as usize] = true;
		}
		// Breadth-first, the worklist doubling as the queue.
		let mut head = 0;
		while head < worklist.len() {
			let post = self.delta.state_post(worklist[head]);
			head += 1;
			let mut at_symbol = 0;
			let mut is_symbol_missing = false;
			for symbol_post in post.iter() {
				while at_symbol < symbols.len() && symbols[at_symbol] < symbol_post.symbol {
					is_symbol_missing = true;
					at_symbol += 1;
				}
				if at_symbol == symbols.len() || symbol_post.symbol < symbols[at_symbol] {
					return Err(SymbolOutsideAlphabet);
				}
				for &target in &symbol_post.targets {
					if !visited[target as usize] {
						visited[target as usize] = true;
						worklist.push(target);
					}
				}
				at_symbol += 1;
			}
			if is_symbol_missing || at_symbol != symbols.len() {
				return Ok(false);
			}
		}
		Ok(true)
	}

	/// The symbols on the transitions, sorted and unique (libmata's `Nfa::get_symbols_to_work_with` without an
	/// explicit alphabet).
	#[must_use]
	pub fn get_symbols_to_work_with(&self) -> Vec<Symbol> {
		super::inclusion::used_symbols(&self.delta)
	}

	/// Whether every reachable strongly connected component has at most one internal transition from each of its
	/// states (libmata's `Nfa::is_flat`). Parallel edges count separately.
	#[must_use]
	pub fn is_flat(&self) -> bool {
		const UNVISITED: usize = 0;
		const FINISHED: usize = usize::MAX;

		struct Frame<'a> {
			state: State,
			low: usize,
			posts: &'a [SymbolPost],
			targets: &'a [State],
			has_internal_edge: bool,
		}

		impl Frame<'_> {
			fn next_target(&mut self) -> Option<State> {
				loop {
					if let Some((&target, remaining)) = self.targets.split_first() {
						self.targets = remaining;
						return Some(target);
					}
					let (post, remaining) = self.posts.split_first()?;
					self.posts = remaining;
					self.targets = post.targets.as_slice();
				}
			}
		}

		if self.initial.is_empty() {
			return true;
		}
		let mut indices = vec![UNVISITED; self.num_states()];
		let mut stack = Vec::new();
		let mut frames: Vec<Frame<'_>> = Vec::new();
		let mut next_index = 1;
		let mut discover = |state, indices: &mut [usize], stack: &mut Vec<_>| {
			let index = next_index;
			next_index += 1;
			indices[state as usize] = index;
			stack.push(state);
			Frame {
				state,
				low: index,
				posts: self.delta.state_post(state).as_slice(),
				targets: &[],
				has_internal_edge: false,
			}
		};

		for initial in &self.initial {
			if indices[initial as usize] != UNVISITED {
				continue;
			}
			frames.push(discover(initial, &mut indices, &mut stack));
			while let Some(frame) = frames.last_mut() {
				if let Some(target) = frame.next_target() {
					match indices[target as usize] {
						UNVISITED => frames.push(discover(target, &mut indices, &mut stack)),
						FINISHED => {}
						index => {
							// An active target can reach the current DFS path, so this edge stays in the SCC.
							frame.low = frame.low.min(index);
							if std::mem::replace(&mut frame.has_internal_edge, true) {
								return false;
							}
						}
					}
					continue;
				}

				let (state, low) = (frame.state, frame.low);
				frames.pop();
				if low == indices[state as usize] {
					while let Some(member) = stack.pop() {
						indices[member as usize] = FINISHED;
						if member == state {
							break;
						}
					}
				} else if let Some(parent) = frames.last_mut() {
					// Only a child that stays open shares its parent's component.
					parent.low = parent.low.min(low);
					if std::mem::replace(&mut parent.has_internal_edge, true) {
						return false;
					}
				}
			}
		}
		true
	}

	/// Whether `self` is a minimal DFA: deterministic, trimmed, and Hopcroft merges none of its states
	/// (libmata's `Nfa::is_minimal`).
	#[must_use]
	pub fn is_minimal(&self) -> bool {
		if !self.is_deterministic() {
			return false;
		}
		let num_states = self.num_states();
		if self.final_.is_empty() {
			return num_states == 1 && self.delta.is_empty();
		}
		if num_states == 1 {
			return true;
		}
		if !self.get_useful_states().into_iter().all(|useful| useful) {
			return false;
		}
		refine_by_hopcroft(self).num_sets == num_states
	}

	/// Appends `aut` after `self`: the final states of `self` take over the transitions of the initial states
	/// of `aut` (libmata's in-place `Nfa::concatenate`, which, unlike [`super::structural::concatenate`],
	/// keeps empty operands and epsilon transitions as they are).
	pub fn concatenate(&mut self, aut: &Nfa) {
		let num_states = self.num_states();
		let num_states_aut = aut.num_states();
		self.delta.grow_to(num_states);
		self.delta.append_shifted(&aut.delta, num_states as State);
		self.final_ = connect_concatenation(
			&mut self.delta,
			&self.final_,
			&aut.initial,
			&aut.final_,
			num_states as State,
			num_states + num_states_aut,
		);
	}

	/// Appends a copy of `self` after `self`, as libmata's `Nfa::concatenate` with itself as the operand.
	pub(crate) fn concatenate_with_itself(&mut self) {
		let num_states = self.num_states();
		let offset = num_states as State;
		self.delta.grow_to(num_states);
		// libmata snapshots the grown relation and appends the snapshot; this copies it shifted at once.
		let posts = self.delta.posts_mut();
		posts.reserve_exact(num_states);
		for source in 0..num_states {
			let shifted = posts[source]
				.iter()
				.map(|entry| SymbolPost {
					symbol: entry.symbol,
					targets: entry.targets.shifted(offset),
				})
				.collect();
			posts.push(StatePost(shifted));
		}
		self.final_ = connect_concatenation(
			&mut self.delta,
			&self.final_,
			&self.initial,
			&self.final_,
			offset,
			2 * num_states,
		);
	}
}

/// A deterministic copy of `aut`, unchanged when it is already deterministic (libmata's `as_dfa(const Nfa&)`).
#[must_use]
pub fn as_dfa(aut: &Nfa) -> Nfa {
	if aut.is_deterministic() {
		aut.clone()
	} else {
		determinize_four_russians(aut)
	}
}

/// `aut` itself when deterministic, otherwise its determinization (libmata's `as_dfa(Nfa&&)`).
#[must_use]
pub fn as_dfa_owned(aut: Nfa) -> Nfa {
	if aut.is_deterministic() {
		aut
	} else {
		determinize_four_russians(&aut)
	}
}

/// The automaton of the empty word (libmata's `builder::create_empty_string_nfa`).
fn empty_string_nfa() -> Nfa {
	let mut aut = Nfa::with_states(1);
	aut.initial.insert(0);
	aut.final_.insert(0);
	aut
}

/// `aut` concatenated `power` times with itself, by squaring (libmata's `concatenate_nth_power`).
#[must_use]
pub fn concatenate_nth_power(aut: &Nfa, mut power: u32) -> Nfa {
	let mut result = empty_string_nfa();
	if power == 0 {
		return result;
	}
	let mut base = aut.clone();
	while power > 0 {
		if power & 1 == 1 {
			result.concatenate(&base);
		}
		power >>= 1;
		if power != 0 {
			base.concatenate_with_itself();
		}
	}
	result
}

/// The complement of `aut` over the sorted, unique `symbols` through Brzozowski's minimization (libmata's
/// `algorithms::complement_brzozowski`).
#[must_use]
pub fn complement_brzozowski(aut: &Nfa, symbols: &[Symbol]) -> Nfa {
	finish_brzozowski_complement(minimize_brzozowski(aut), symbols)
}

pub(super) fn finish_brzozowski_complement(mut result: Nfa, symbols: &[Symbol]) -> Nfa {
	restrict(&mut result, symbols);
	// An empty language leaves only the initial state, which serves as the sink.
	let sink = if result.final_.is_empty() {
		result.initial.as_slice().first().copied()
	} else {
		None
	};
	result.complement_deterministic(symbols, sink);
	result
}

fn is_complete_over_used_symbols(aut: &Nfa) -> bool {
	let posts = aut.delta.posts();
	if posts.len() == aut.num_states()
		&& let Some(first) = posts.first()
		&& posts.iter().skip(1).all(|post| {
			post.len() == first.len()
				&& post
					.iter()
					.zip(first.iter())
					.all(|(p, q)| p.symbol == q.symbol)
		}) {
		// All rows have the same alphabet, so both symbol collection and reachability are redundant.
		return true;
	}
	aut.is_complete(&super::inclusion::used_symbols(&aut.delta)) == Ok(true)
}

/// The union of two complete DFAs as their product with the final states of either (libmata's
/// `union_det_complete`); each operand is complete over its own symbols.
///
/// # Errors
///
/// [`NotCompleteDfa`] when an operand is not deterministic or not complete.
pub fn union_det_complete(lhs: &Nfa, rhs: &Nfa) -> Result<Nfa, NotCompleteDfa> {
	if !lhs.is_deterministic() || !rhs.is_deterministic() {
		return Err(NotCompleteDfa::Nondeterministic);
	}
	if !is_complete_over_used_symbols(lhs) || !is_complete_over_used_symbols(rhs) {
		return Err(NotCompleteDfa::Incomplete);
	}
	Ok(product(lhs, rhs, ProductFinalStateCondition::Or, EPSILON))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn nfa(
		num_states: usize,
		initial: &[State],
		final_: &[State],
		moves: &[(State, Symbol, State)],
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
	fn unify_initial_merges_posts() {
		let mut aut = nfa(3, &[0, 1], &[1], &[(0, 1, 2), (1, 1, 0), (1, 2, 2)]);
		aut.unify_initial(false);
		assert_eq!(aut.initial.as_slice(), &[3]);
		assert!(aut.final_.contains(3));
		assert_eq!(
			aut.delta.state_post(3).find(1).unwrap().targets.as_slice(),
			&[0, 2]
		);
		assert_eq!(
			aut.delta.state_post(3).find(2).unwrap().targets.as_slice(),
			&[2]
		);
	}

	#[test]
	fn unify_final_redirects_into_final_states() {
		let mut aut = nfa(3, &[0], &[1, 2], &[(0, 1, 1), (0, 2, 0)]);
		aut.unify_final(false);
		assert_eq!(aut.final_.as_slice(), &[3]);
		assert_eq!(
			aut.delta.state_post(0).find(1).unwrap().targets.as_slice(),
			&[1, 3]
		);
		assert_eq!(
			aut.delta.state_post(0).find(2).unwrap().targets.as_slice(),
			&[0]
		);
	}

	#[test]
	fn completeness_and_foreign_symbols() {
		let aut = nfa(2, &[0], &[1], &[(0, 1, 1), (0, 2, 1), (1, 1, 1), (1, 2, 0)]);
		assert_eq!(aut.is_complete(&[1, 2]), Ok(true));
		assert_eq!(aut.is_complete(&[1, 2, 3]), Ok(false));
		assert_eq!(aut.is_complete(&[2]), Err(SymbolOutsideAlphabet));
	}

	#[test]
	fn minimality() {
		let minimal = nfa(2, &[0], &[1], &[(0, 1, 1)]);
		assert!(minimal.is_minimal());
		let redundant = nfa(3, &[0], &[1, 2], &[(0, 1, 1), (0, 2, 2)]);
		assert!(!redundant.is_minimal());
	}

	#[test]
	fn union_requires_every_used_letter_at_reachable_states() {
		let complete = nfa(2, &[0], &[0], &[(0, 1, 0), (0, 2, 0)]);
		let incomplete = nfa(2, &[0], &[0], &[(0, 1, 0), (1, 2, 1)]);
		assert!(matches!(
			union_det_complete(&complete, &incomplete),
			Err(NotCompleteDfa::Incomplete)
		));
		assert!(union_det_complete(&complete, &complete).is_ok());
	}

	#[test]
	fn flatness_checks_reachable_components_and_parallel_edges() {
		let flat_cycle = nfa(
			5,
			&[0],
			&[2],
			&[(0, 1, 1), (1, 2, 2), (2, 3, 1), (4, 4, 4), (4, 5, 4)],
		);
		assert!(flat_cycle.is_flat());
		let two_internal_edges = nfa(2, &[0], &[1], &[(0, 1, 1), (0, 2, 1), (1, 3, 0)]);
		assert!(!two_internal_edges.is_flat());
		let unreachable_branch = nfa(3, &[0], &[0], &[(1, 1, 2), (1, 2, 2), (2, 3, 1)]);
		assert!(unreachable_branch.is_flat());
	}

	#[test]
	fn flatness_distinguishes_edges_to_open_and_closed_components() {
		let mut aut = nfa(3, &[0], &[], &[(0, 0, 1), (0, 1, 2), (2, 0, 1), (2, 1, 0)]);
		assert!(aut.is_flat());
		aut.add_transition(1, 0, 0);
		assert!(!aut.is_flat());
	}

	#[test]
	fn collects_symbols_including_epsilon() {
		let aut = nfa(
			3,
			&[0],
			&[1],
			&[(0, 9, 1), (1, EPSILON, 2), (2, 3, 0), (2, 9, 0)],
		);
		assert_eq!(aut.get_symbols_to_work_with(), vec![3, 9, EPSILON]);
	}

	#[test]
	fn as_dfa_preserves_deterministic_inputs() {
		let deterministic = nfa(2, &[0], &[1], &[(0, 7, 1)]);
		assert_eq!(
			as_dfa(&deterministic).delta.posts(),
			deterministic.delta.posts()
		);
		assert_eq!(as_dfa_owned(deterministic.clone()).initial.as_slice(), &[0]);
		let nondeterministic = nfa(2, &[0], &[1], &[(0, 7, 0), (0, 7, 1)]);
		assert!(as_dfa(&nondeterministic).is_deterministic());
		assert!(as_dfa_owned(nondeterministic).is_deterministic());
	}

	#[test]
	fn cube_of_a_letter() {
		let letter = nfa(2, &[0], &[1], &[(0, 7, 1)]);
		let cube = concatenate_nth_power(&letter, 3);
		assert_eq!(cube.num_states(), 7);
		assert!(cube.final_.contains(6));
		assert!(cube.delta.contains(0, 7, 2));
		assert!(cube.delta.contains(2, 7, 4));
		assert!(cube.delta.contains(4, 7, 6));
	}
}
