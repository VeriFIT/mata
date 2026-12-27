//! Epsilon removal for the language checks: libmata's copying `mata::nfa::remove_epsilon(aut, EPSILON)`
//! (`src/nfa/operations.cc`), with its epsilon SCCs, closure posts and trailing-post trimming.

use std::cmp::Ordering;

use crate::sync_iter::SyncIter;
use crate::{Delta, EPSILON, Nfa, SmallStateSet, State, StatePost, SymbolPost};

/// Marks a state that is not in an epsilon component.
const NO_COMPONENT: u32 = u32::MAX;

/// The position of the epsilon post of `post`: as EPSILON is the largest symbol, only the last one.
#[inline]
pub(super) fn epsilon_post_index(post: &[SymbolPost]) -> Option<usize> {
	post.last()
		.is_some_and(|last| last.symbol == EPSILON)
		.then(|| post.len() - 1)
}

/// The SCCs of the epsilon graph over the states with an epsilon post.
struct EpsilonComponents {
	/// States grouped by component.
	members: Vec<State>,
	/// End of each component in `members`.
	ends: Vec<usize>,
	/// Component of each state with an epsilon post, else `NO_COMPONENT`.
	component_of: Vec<u32>,
}

impl EpsilonComponents {
	fn len(&self) -> usize {
		self.ends.len()
	}

	fn members_of(&self, component: usize) -> &[State] {
		let begin = if component == 0 {
			0
		} else {
			self.ends[component - 1]
		};
		&self.members[begin..self.ends[component]]
	}
}

/// Iterative Tarjan's algorithm over the states with an epsilon post.
fn find_epsilon_components(delta: &Delta) -> EpsilonComponents {
	const UNVISITED: u32 = u32::MAX;
	struct Frame {
		state: State,
		next_target: usize,
	}

	let num_states = delta.num_states();
	let epsilon_posts: Vec<Option<&SymbolPost>> = delta
		.posts()
		.iter()
		.map(|post| epsilon_post_index(post).map(|at| &post[at]))
		.collect();

	let mut components = EpsilonComponents {
		members: Vec::new(),
		ends: Vec::new(),
		component_of: vec![NO_COMPONENT; num_states],
	};
	let mut index = vec![UNVISITED; num_states];
	let mut low = vec![0u32; num_states];
	let mut stack: Vec<State> = Vec::new();
	let mut frames: Vec<Frame> = Vec::new();
	let mut next_index = 0u32;
	let mut visit = |state: State,
	                 stack: &mut Vec<State>,
	                 frames: &mut Vec<Frame>,
	                 index: &mut [u32],
	                 low: &mut [u32]| {
		index[state as usize] = next_index;
		low[state as usize] = next_index;
		next_index += 1;
		stack.push(state);
		frames.push(Frame {
			state,
			next_target: 0,
		});
	};

	for root in 0..num_states as State {
		if epsilon_posts[root as usize].is_none() || index[root as usize] != UNVISITED {
			continue;
		}
		visit(root, &mut stack, &mut frames, &mut index, &mut low);

		while let Some(frame) = frames.last_mut() {
			let frame_state = frame.state as usize;
			let targets = &epsilon_posts[frame_state]
				.expect("frames hold states with an epsilon post")
				.targets;
			if let Some(&target) = targets.get(frame.next_target) {
				frame.next_target += 1;
				if target as usize >= num_states || epsilon_posts[target as usize].is_none() {
					continue;
				}
				if index[target as usize] == UNVISITED {
					visit(target, &mut stack, &mut frames, &mut index, &mut low);
				} else if components.component_of[target as usize] == NO_COMPONENT {
					low[frame_state] = low[frame_state].min(index[target as usize]);
				}
				continue;
			}

			let state = frame.state;
			frames.pop();
			if let Some(parent) = frames.last() {
				let parent = parent.state as usize;
				low[parent] = low[parent].min(low[state as usize]);
			}
			if low[state as usize] != index[state as usize] {
				continue;
			}

			let component = components.len() as u32;
			loop {
				let member = stack.pop().expect("the component root is on the stack");
				components.component_of[member as usize] = component;
				components.members.push(member);
				if member == state {
					break;
				}
			}
			components.ends.push(components.members.len());
		}
	}
	components
}

/// Appends the symbol posts of `range` that have a target.
fn append_nonempty(range: &[SymbolPost], result: &mut StatePost) {
	result.reserve(range.len());
	for symbol_post in range {
		if !symbol_post.targets.is_empty() {
			result.push(symbol_post.clone());
		}
	}
}

/// Union of symbol-sorted ranges of symbol posts (libmata's `PostUnion`).
struct PostUnion<'a> {
	sync_iter: SyncIter<'a>,
	targets: Vec<State>,
}

impl<'a> PostUnion<'a> {
	/// The union of `ranges` in symbol order, without symbol posts that have no target.
	fn unite(&mut self, ranges: &[&'a [SymbolPost]]) -> StatePost {
		let mut result = StatePost::new();
		let mut nonempty = ranges.iter().filter(|range| !range.is_empty());
		let first = nonempty.next();
		let second = nonempty.next();
		match (first, second) {
			(None, _) => {}
			(Some(first), None) => append_nonempty(first, &mut result),
			(Some(first), Some(second)) if nonempty.next().is_none() => {
				self.merge_two(first, second, &mut result);
			}
			_ => {
				self.sync_iter.reset();
				for range in ranges {
					self.sync_iter.push(range);
				}
				while self.sync_iter.advance() {
					let targets = self.sync_iter.unify_targets();
					if !targets.is_empty() {
						result.push(SymbolPost {
							symbol: self.sync_iter.symbol(),
							targets: SmallStateSet::from_sorted(&targets),
						});
					}
				}
			}
		}
		result
	}

	/// Appends the union of two symbol posts over the same symbol if it has a target.
	fn push_union(&mut self, lhs: &SymbolPost, rhs: &SymbolPost, result: &mut StatePost) {
		if lhs.targets.is_empty() && rhs.targets.is_empty() {
			return;
		}
		self.targets.clear();
		let (lhs_targets, rhs_targets) = (lhs.targets.as_slice(), rhs.targets.as_slice());
		let (mut at_lhs, mut at_rhs) = (0, 0);
		while at_lhs < lhs_targets.len() && at_rhs < rhs_targets.len() {
			let (left, right) = (lhs_targets[at_lhs], rhs_targets[at_rhs]);
			match left.cmp(&right) {
				Ordering::Less => {
					self.targets.push(left);
					at_lhs += 1;
				}
				Ordering::Greater => {
					self.targets.push(right);
					at_rhs += 1;
				}
				Ordering::Equal => {
					self.targets.push(left);
					at_lhs += 1;
					at_rhs += 1;
				}
			}
		}
		self.targets.extend_from_slice(&lhs_targets[at_lhs..]);
		self.targets.extend_from_slice(&rhs_targets[at_rhs..]);
		result.push(SymbolPost {
			symbol: lhs.symbol,
			targets: SmallStateSet::from_sorted(&self.targets),
		});
	}

	fn merge_two(&mut self, lhs: &[SymbolPost], rhs: &[SymbolPost], result: &mut StatePost) {
		result.reserve(lhs.len() + rhs.len());
		let (mut at_lhs, mut at_rhs) = (0, 0);
		while at_lhs < lhs.len() && at_rhs < rhs.len() {
			let (left, right) = (&lhs[at_lhs], &rhs[at_rhs]);
			match left.symbol.cmp(&right.symbol) {
				Ordering::Less => {
					if !left.targets.is_empty() {
						result.push(left.clone());
					}
					at_lhs += 1;
				}
				Ordering::Greater => {
					if !right.targets.is_empty() {
						result.push(right.clone());
					}
					at_rhs += 1;
				}
				Ordering::Equal => {
					self.push_union(left, right, result);
					at_lhs += 1;
					at_rhs += 1;
				}
			}
		}
		append_nonempty(&lhs[at_lhs..], result);
		append_nonempty(&rhs[at_rhs..], result);
	}
}

/// An empty vector of references reusing the allocation of `buffer`.
fn recycle<'b, T>(mut buffer: Vec<&T>) -> Vec<&'b T>
where
	T: ?Sized,
{
	buffer.clear();
	// In-place collection keeps the allocation; the iterator yields nothing.
	buffer.into_iter().map(|_| unreachable!()).collect()
}

/// Writes to `result` the non-epsilon posts of the epsilon closure in `source` of every state with an epsilon
/// post, and adds the state to `final_` when its closure holds a final state.
fn write_epsilon_closures(source: &Delta, result: &mut Delta, final_: &mut crate::SparseSet) {
	let components = find_epsilon_components(source);
	let mut is_final = vec![false; components.len()];
	let mut merged_into = vec![NO_COMPONENT; source.num_states()];
	let mut ranges_buffer: Vec<&[SymbolPost]> = Vec::new();
	let mut targets_buffer: Vec<State> = Vec::new();

	for component in 0..components.len() {
		let marker = component as u32;
		let members = components.members_of(component);
		let mut closure_is_final = false;
		let mut ranges = recycle(ranges_buffer);
		let mut post_union = PostUnion {
			sync_iter: SyncIter::new(),
			targets: std::mem::take(&mut targets_buffer),
		};

		for &member in members {
			closure_is_final = closure_is_final || final_.contains(member);
			let post = source.state_post(member);
			let epsilon_at =
				epsilon_post_index(post).expect("component members have an epsilon post");
			ranges.push(&post[..epsilon_at]);
			ranges.push(&post[epsilon_at + 1..]);

			for &target in &post[epsilon_at].targets {
				if target as usize >= components.component_of.len() {
					// The target has no allocated post, but its finality is part of the closure.
					closure_is_final = closure_is_final || final_.contains(target);
					continue;
				}
				let target_component = components.component_of[target as usize];
				if target_component == marker {
					continue;
				}
				// A component is marked by its first member, which already holds the closure post.
				let in_component = target_component != NO_COMPONENT;
				let representative = if in_component {
					components.members_of(target_component as usize)[0]
				} else {
					target
				};
				if merged_into[representative as usize] == marker {
					continue;
				}
				merged_into[representative as usize] = marker;
				let target_post = if in_component {
					result.state_post(representative)
				} else {
					source.state_post(target)
				};
				ranges.push(target_post);
				closure_is_final = closure_is_final
					|| if in_component {
						is_final[target_component as usize]
					} else {
						final_.contains(target)
					};
			}
		}

		is_final[component] = closure_is_final;
		let closure_post = post_union.unite(&ranges);
		targets_buffer = post_union.targets;
		ranges_buffer = recycle(ranges);

		// The last member takes the post, the others copy it.
		let (&last, others) = members.split_last().expect("components are nonempty");
		for &member in others {
			*result.mutable_state_post(member) = closure_post.clone();
		}
		*result.mutable_state_post(last) = closure_post;
	}

	// Final states are added in increasing order.
	for (state, &component) in components.component_of.iter().enumerate() {
		if component != NO_COMPONENT && is_final[component as usize] {
			final_.insert(state as State);
		}
	}
}

/// Drops the trailing state posts after the last source or target state.
fn drop_unused_trailing_posts(delta: &mut Delta) {
	let posts = delta.posts();
	if posts.last().is_none_or(|post| !post.is_empty()) {
		return;
	}
	let mut used = 0;
	for (state, post) in posts.iter().enumerate() {
		if post.is_empty() {
			continue;
		}
		used = used.max(state + 1);
		for symbol_post in post.iter() {
			used =
				used.max(*symbol_post.targets.last().expect("no empty symbol posts") as usize + 1);
		}
	}
	delta.posts_mut().truncate(used);
}

/// The automaton `aut` without epsilon transitions, its states kept (libmata's copying `remove_epsilon`).
pub(super) fn remove_epsilon(aut: &Nfa) -> Nfa {
	let mut epsilon_free = Vec::with_capacity(aut.delta.num_states());
	for post in aut.delta.posts() {
		let mut post_copy = StatePost::new();
		if epsilon_post_index(post).is_none() {
			if post
				.iter()
				.all(|symbol_post| !symbol_post.targets.is_empty())
			{
				post_copy.clone_from(post);
			} else {
				append_nonempty(post, &mut post_copy);
			}
		}
		epsilon_free.push(post_copy);
	}
	let mut result = Nfa {
		delta: Delta::from_posts(epsilon_free),
		initial: aut.initial.clone(),
		final_: aut.final_.clone(),
	};
	write_epsilon_closures(&aut.delta, &mut result.delta, &mut result.final_);
	drop_unused_trailing_posts(&mut result.delta);
	result
}

#[cfg(test)]
mod tests {
	use super::remove_epsilon;
	use crate::{EPSILON, Nfa};

	#[test]
	fn closures_of_an_epsilon_cycle() {
		// 0 -ε-> 1 -ε-> 0, 1 -a-> 2, 2 -ε-> 3 (final), 3 -b-> 3.
		let mut aut = Nfa::with_states(5);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.add_transition(0, EPSILON, 1);
		aut.add_transition(1, EPSILON, 0);
		aut.add_transition(1, 0, 2);
		aut.add_transition(2, EPSILON, 3);
		aut.add_transition(3, 1, 3);
		let result = remove_epsilon(&aut);
		assert_eq!(result.delta.num_states(), 4);
		assert!(result.delta.contains(0, 0, 2) && result.delta.contains(1, 0, 2));
		assert!(result.delta.contains(2, 1, 3) && result.delta.contains(3, 1, 3));
		assert_eq!(result.delta.num_transitions(), 4);
		assert!(
			result.final_.contains(2) && result.final_.contains(3) && !result.final_.contains(0)
		);
	}
}
