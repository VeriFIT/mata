//! Structural interval-NFT operations: union, concatenation, reversal, epsilon removal and completion.

use crate::nfaintv::{Delta, Interval};
use crate::nft::DEFAULT_LEVEL;
use crate::nftintv::NftIntv;
use crate::ops::nfaintv::structural::connect_concatenation;
use crate::{EPSILON, Level, Levels, SmallStateSet, SparseSet, State, Symbol};

use super::partition::{AlphabetPartition, JumpClasses};

/// Structural nondeterministic union of two interval NFTs.
#[must_use]
pub fn union_nondet(lhs: &NftIntv, rhs: &NftIntv) -> NftIntv {
	let mut result = lhs.clone();
	result.unite_nondet_with(rhs);
	result
}

/// Nondeterministic union consuming the left operand.
#[must_use]
pub fn union_nondet_move(mut lhs: NftIntv, rhs: NftIntv) -> NftIntv {
	lhs.unite_nondet_with_move(rhs);
	lhs
}

impl NftIntv {
	/// Appends `other` structurally without adding epsilon transitions.
	///
	/// # Panics
	/// When the combined state count exceeds `State::MAX`.
	pub fn unite_nondet_with(&mut self, other: &NftIntv) {
		if self.final_.is_empty() || self.initial.is_empty() {
			self.clone_from(other);
			return;
		}
		if other.final_.is_empty() || other.initial.is_empty() {
			return;
		}
		let num_states = self.num_states();
		let other_states = other.num_states();
		let total = num_states
			.checked_add(other_states)
			.expect("state space exhausted");
		assert!(total <= State::MAX as usize, "state space exhausted");
		let offset = num_states as State;
		self.delta.append_shifted(&other.delta, offset);
		self.initial.append_shifted(&other.initial, offset, total);
		self.final_.append_shifted(&other.final_, offset, total);
		self.levels.num_levels = self.levels.num_levels.max(other.levels.num_levels);
		append_levels(self, num_states, other, other_states);
	}

	/// Appends a consumed transducer, reusing its interval posts.
	///
	/// # Panics
	/// When the combined state count exceeds `State::MAX`.
	pub fn unite_nondet_with_move(&mut self, other: NftIntv) {
		if self.final_.is_empty() || self.initial.is_empty() {
			*self = other;
			return;
		}
		if other.final_.is_empty() || other.initial.is_empty() {
			return;
		}
		let num_states = self.num_states();
		let other_states = other.num_states();
		let total = num_states
			.checked_add(other_states)
			.expect("state space exhausted");
		assert!(total <= State::MAX as usize, "state space exhausted");
		let offset = num_states as State;
		self.levels.num_levels = self.levels.num_levels.max(other.levels.num_levels);
		append_levels(self, num_states, &other, other_states);
		self.delta.append_shifted_move(other.delta, offset);
		self.initial.append_shifted(&other.initial, offset, total);
		self.final_.append_shifted(&other.final_, offset, total);
	}

	/// Concatenates `other` after this transducer, reusing this transducer's storage.
	pub fn concatenate(&mut self, other: &NftIntv) {
		*self = concatenate_eps_consuming(std::mem::take(self), other, EPSILON, false).0;
	}

	/// Concatenates a consumed transducer after this one.
	pub fn concatenate_move(&mut self, other: NftIntv) {
		let result = concatenate_eps_consuming(std::mem::take(self), &other, EPSILON, false).0;
		drop(other);
		*self = result;
	}

	/// Removes safe transitions over `epsilon` in place.
	pub fn remove_epsilon(&mut self, epsilon: Symbol) {
		*self = remove_epsilon(self, epsilon);
	}

	/// Keeps transitions from `levels_to_keep` and abstracts other non-epsilon labels.
	#[must_use]
	pub fn get_one_letter_aut(
		&self,
		levels_to_keep: &[Level],
		abstract_interval: Interval,
	) -> NftIntv {
		let mut result = NftIntv {
			delta: Delta::with_states(self.num_states()),
			initial: self.initial.clone(),
			final_: self.final_.clone(),
			levels: self.levels.clone(),
		};
		for (source, post) in self.delta.posts().iter().enumerate() {
			if levels_to_keep.contains(&self.levels.levels[source]) {
				result.delta.posts_mut()[source].clone_from(post);
				continue;
			}
			let mut targets = Vec::new();
			let mut epsilon: Option<SmallStateSet> = None;
			for entry in post {
				if entry.interval.is_epsilon() {
					epsilon = Some(entry.targets.clone());
				} else {
					targets.extend_from_slice(&entry.targets);
				}
			}
			targets.sort_unstable();
			targets.dedup();
			for target in targets {
				result.delta.add(source as State, abstract_interval, target);
			}
			if let Some(targets) = epsilon {
				for &target in &targets {
					result
						.delta
						.add(source as State, Interval::singleton(EPSILON), target);
				}
			}
		}
		result
	}
}

fn append_levels(result: &mut NftIntv, offset: usize, other: &NftIntv, other_states: usize) {
	result.levels.levels.resize(offset, 0);
	result.levels.levels.extend((0..other_states).map(|state| {
		other
			.levels
			.levels
			.get(state)
			.copied()
			.unwrap_or(DEFAULT_LEVEL)
	}));
}

/// Concatenates two interval NFTs without retaining connector epsilons.
#[must_use]
pub fn concatenate(lhs: &NftIntv, rhs: &NftIntv) -> NftIntv {
	concatenate_eps(lhs, rhs, EPSILON, false)
}

/// Concatenates through `epsilon`, optionally retaining one connector run per level.
#[must_use]
pub fn concatenate_eps(
	lhs: &NftIntv,
	rhs: &NftIntv,
	epsilon: Symbol,
	use_epsilon: bool,
) -> NftIntv {
	concatenate_eps_with_renamings(lhs, rhs, epsilon, use_epsilon).0
}

/// Concatenates and returns both original-to-result state renamings.
#[must_use]
pub fn concatenate_with_renamings(
	lhs: &NftIntv,
	rhs: &NftIntv,
	use_epsilon: bool,
) -> (NftIntv, Vec<State>, Vec<State>) {
	let (result, lhs_renaming, rhs_renaming) =
		concatenate_eps_with_renamings(lhs, rhs, EPSILON, use_epsilon);
	(result, lhs_renaming, rhs_renaming)
}

fn concatenation_is_empty(lhs: &NftIntv, rhs: &NftIntv) -> bool {
	lhs.num_states() == 0
		|| rhs.num_states() == 0
		|| lhs.initial.is_empty()
		|| lhs.final_.is_empty()
		|| rhs.initial.is_empty()
		|| rhs.final_.is_empty()
}

/// Whether an epsilon-labelled path can complete a round.
fn may_have_epsilon_run(aut: &NftIntv, epsilon: Symbol) -> bool {
	let num_states = aut.num_states();
	let mut visited = vec![false; num_states];
	let mut stack = Vec::new();
	for state in 0..num_states as State {
		if aut.levels.get(state) != 0 {
			continue;
		}
		stack.push(state);
		while let Some(source) = stack.pop() {
			let Some(targets) = aut.delta[source].find(epsilon) else {
				continue;
			};
			for &target in targets {
				if aut.levels.get(target) == 0 {
					return true;
				}
				if !visited[target as usize] {
					visited[target as usize] = true;
					stack.push(target);
				}
			}
		}
	}
	false
}

fn add_initial_targets(
	delta: &mut Delta,
	state: State,
	epsilon_interval: Interval,
	initial_targets: &SmallStateSet,
) {
	let post = delta.mutable_post(state);
	if post
		.entries()
		.last()
		.is_none_or(|entry| entry.interval.hi < epsilon_interval.lo)
	{
		post.append(epsilon_interval, initial_targets.clone());
	} else {
		for &target in initial_targets {
			delta.add(state, epsilon_interval, target);
		}
	}
}

/// Concatenates with one controlled LHS move, preserving the right operand.
fn concatenate_eps_consuming(
	mut lhs: NftIntv,
	rhs: &NftIntv,
	epsilon: Symbol,
	use_epsilon: bool,
) -> (NftIntv, Vec<State>, Vec<State>) {
	assert_eq!(lhs.levels.num_levels, rhs.levels.num_levels);
	let num_levels = lhs.levels.num_levels;
	let lhs_states = lhs.num_states();
	let rhs_states = rhs.num_states();
	let total = lhs_states.checked_add(rhs_states).expect("too many states");
	assert!(State::try_from(total).is_ok(), "too many states");
	let offset = lhs_states as State;
	let lhs_renaming = (0..offset).collect();
	let rhs_renaming = (offset..total as State).collect();
	if concatenation_is_empty(&lhs, rhs) {
		return (NftIntv::new(num_levels), lhs_renaming, rhs_renaming);
	}

	let lhs_final = std::mem::take(&mut lhs.final_);
	let mut result = NftIntv {
		delta: lhs.delta,
		initial: lhs.initial,
		final_: SparseSet::new(),
		levels: lhs.levels,
	};
	result.delta.append_shifted(&rhs.delta, offset);
	append_levels(&mut result, lhs_states, rhs, rhs_states);
	result.add_state_at(total as State - 1);

	if !use_epsilon
		&& lhs_final.iter().all(|state| result.levels.get(state) == 0)
		&& rhs
			.initial
			.iter()
			.all(|state| result.levels.get(offset + state) == 0)
		&& !may_have_epsilon_run(&result, epsilon)
	{
		result.final_ = connect_concatenation(
			&mut result.delta,
			&lhs_final,
			&rhs.initial,
			&rhs.final_,
			offset,
			total,
		);
		return (result, lhs_renaming, rhs_renaming);
	}

	let mut shifted_rhs_initials: Vec<State> =
		rhs.initial.iter().map(|state| offset + state).collect();
	shifted_rhs_initials.sort_unstable();
	let initial_targets = SmallStateSet::from_sorted(&shifted_rhs_initials);
	let epsilon_interval = Interval::singleton(epsilon);
	for lhs_final_state in &lhs_final {
		let mut source = lhs_final_state;
		let mut level = result.levels.get(source);
		for _ in 1..num_levels {
			level = result.levels.next_level_after(level);
			let inner_state = result.add_state_with_level(level);
			result.delta.add(source, epsilon_interval, inner_state);
			source = inner_state;
		}
		add_initial_targets(
			&mut result.delta,
			source,
			epsilon_interval,
			&initial_targets,
		);
	}
	result.final_ = lhs_final;
	result.final_.clear();
	for state in &rhs.final_ {
		result.final_.insert(offset + state);
	}
	if !use_epsilon {
		result.remove_epsilon(epsilon);
	}
	(result, lhs_renaming, rhs_renaming)
}

/// Custom-epsilon concatenation with both state renamings.
///
/// # Panics
/// When the operands have different numbers of levels.
#[must_use]
pub fn concatenate_eps_with_renamings(
	lhs: &NftIntv,
	rhs: &NftIntv,
	epsilon: Symbol,
	use_epsilon: bool,
) -> (NftIntv, Vec<State>, Vec<State>) {
	concatenate_eps_consuming(lhs.clone(), rhs, epsilon, use_epsilon)
}

/// The `power`-fold concatenation of `aut` by squaring.
#[must_use]
pub fn concatenate_nth_power(aut: &NftIntv, mut power: u32) -> NftIntv {
	let mut result = super::builder::create_empty_string_nft(aut.levels.num_levels);
	let mut base = aut.clone();
	while power > 0 {
		if power & 1 != 0 {
			result.concatenate(&base);
		}
		power >>= 1;
		if power != 0 {
			base.concatenate_move(base.clone());
		}
	}
	result
}

/// Reverses every interval transition and swaps endpoints, preserving NFT tape mapping.
#[must_use]
pub fn revert(aut: &NftIntv) -> NftIntv {
	let num_states = aut.num_states();
	let num_levels = aut.levels.num_levels;
	let levels = if num_levels == 0 {
		Levels::new(0)
	} else {
		Levels {
			levels: (0..num_states)
				.map(|state| {
					((num_levels
						- aut
							.levels
							.levels
							.get(state)
							.copied()
							.unwrap_or(DEFAULT_LEVEL) as usize)
						% num_levels) as Level
				})
				.collect(),
			num_levels,
		}
	};
	NftIntv {
		delta: aut.delta.reverted(num_states),
		initial: aut.final_.clone(),
		final_: aut.initial.clone(),
		levels,
	}
}

/// Removes safe simple transitions over `epsilon` without enumerating intervals.
#[must_use]
pub fn remove_epsilon(aut: &NftIntv, epsilon: Symbol) -> NftIntv {
	let partition =
		AlphabetPartition::new(&[aut], &[Interval::singleton(epsilon)], JumpClasses::Labels);
	let mut numbered = partition.to_nft(aut);
	numbered.remove_epsilon(partition.number(epsilon));
	partition.from_nft(&numbered)
}

/// Returns a trimmed copy.
#[must_use]
pub fn trim(aut: &NftIntv) -> NftIntv {
	let mut result = aut.clone();
	result.trim();
	result
}

/// Returns a trimmed copy and each input state's new ID.
#[must_use]
pub fn trim_with_renaming(aut: &NftIntv) -> (NftIntv, Vec<State>) {
	let mut result = aut.clone();
	let renaming = result.trim_with_renaming();
	(result, renaming)
}

/// Whether explicit `EPSILON` transitions contain a directed cycle.
#[must_use]
pub fn has_epsilon_cycle(aut: &NftIntv) -> bool {
	let num_states = aut.num_states();
	let mut indegree = vec![0usize; num_states];
	for post in aut.delta.posts() {
		if let Some(targets) = post.find(EPSILON) {
			for &target in targets {
				indegree[target as usize] += 1;
			}
		}
	}
	let mut worklist: Vec<_> = (0..num_states as State)
		.filter(|&state| indegree[state as usize] == 0)
		.collect();
	let mut visited = 0;
	while let Some(state) = worklist.pop() {
		visited += 1;
		if let Some(targets) = aut.delta.state_post(state).find(EPSILON) {
			for &target in targets {
				indegree[target as usize] -= 1;
				if indegree[target as usize] == 0 {
					worklist.push(target);
				}
			}
		}
	}
	visited != num_states
}

/// Merges overlapping and touching ordinary intervals, retaining explicit special singletons.
#[must_use]
pub fn get_used_intervals(aut: &NftIntv, level: Option<Level>) -> Vec<Interval> {
	level.map_or_else(
		|| aut.get_used_intervals(),
		|level| aut.get_used_intervals_at(level),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn one_letter_abstraction_accepts_unsorted_levels() {
		let mut aut = NftIntv::with_states(3, 3);
		aut.levels.set(1, 1);
		aut.levels.set(2, 2);
		aut.add_transition(0, Interval::new(1, 2), 1);
		aut.add_transition(1, Interval::singleton(3), 2);
		aut.add_transition(2, Interval::singleton(4), 0);
		let result = aut.get_one_letter_aut(&[2, 0], Interval::singleton(u32::from(b'x')));
		assert_eq!(
			result.delta.state_post(0).entries(),
			aut.delta.state_post(0).entries()
		);
		assert_eq!(
			result.delta.state_post(2).entries(),
			aut.delta.state_post(2).entries()
		);
		let abstracted = result.delta.state_post(1).entries();
		assert_eq!(abstracted.len(), 1);
		assert_eq!(abstracted[0].interval, Interval::singleton(u32::from(b'x')));
		assert_eq!(abstracted[0].targets.as_slice(), &[2]);
	}

	#[test]
	fn empty_concatenation_returns_both_operand_renamings() {
		let lhs = NftIntv::with_states(2, 2);
		let rhs = NftIntv::with_states(3, 2);
		let (result, lhs_renaming, rhs_renaming) =
			concatenate_eps_with_renamings(&lhs, &rhs, 7, false);

		assert_eq!(result.num_states(), 0);
		assert_eq!(lhs_renaming, [0, 1]);
		assert_eq!(rhs_renaming, [2, 3, 4]);
	}
}
