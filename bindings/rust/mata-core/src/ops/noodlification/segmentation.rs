use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::OnceLock;

use crate::{Nfa, SparseSet, State, Symbol, delta::Transition};

use super::SegmentAutomaton;

/// The occurrences of each delimiter on a path.
pub type VisitedEpsilonsCounterMap = BTreeMap<Symbol, u32>;
/// Delimiter counters in descending order of the delimiter symbols.
pub type VisitedEpsilonsCounterVector = Vec<u32>;
/// Delimiter counters by visited state.
pub type VisitedEpsMap = BTreeMap<State, VisitedEpsilonsCounterMap>;
/// Delimiter edges indexed by segment depth.
pub type EpsilonDepthTransitions = BTreeMap<usize, Vec<Transition>>;
/// Delimiter edges indexed by segment depth and source state.
pub type EpsilonDepthTransitionMap = BTreeMap<usize, BTreeMap<State, Vec<Transition>>>;

/// Convert counts to a vector in descending symbol order.
#[must_use]
pub fn process_eps_map(counts: &VisitedEpsilonsCounterMap) -> VisitedEpsilonsCounterVector {
	counts.values().rev().copied().collect()
}

/// A chain of segments separated by delimiter edges, with no delimiter edges in a cycle.
/// All initial states must be in the first segment and all final states in the last.
#[derive(Clone, Debug)]
pub struct Segmentation<'a, A = Nfa> {
	aut: &'a A,
	epsilons: BTreeSet<Symbol>,
	index: SegmentIndex,
	untrimmed: OnceLock<Vec<A>>,
	trimmed: OnceLock<Vec<A>>,
	by_depth: OnceLock<EpsilonDepthTransitions>,
	by_depth_and_source: OnceLock<EpsilonDepthTransitionMap>,
	visited: OnceLock<VisitedEpsMap>,
}

impl<'a, A: SegmentAutomaton> Segmentation<'a, A> {
	/// Index the delimiter transitions of a segment automaton.
	#[must_use]
	pub fn new(aut: &'a A, epsilons: &BTreeSet<Symbol>) -> Self {
		Self {
			aut,
			epsilons: epsilons.clone(),
			index: SegmentIndex::new(aut, epsilons),
			untrimmed: OnceLock::new(),
			trimmed: OnceLock::new(),
			by_depth: OnceLock::new(),
			by_depth_and_source: OnceLock::new(),
			visited: OnceLock::new(),
		}
	}

	/// The delimiter transitions grouped by depth.
	#[must_use]
	pub fn get_epsilon_transitions_by_depth(&self) -> &[Vec<Transition>] {
		&self.index.depths
	}

	/// The delimiter transitions leaving `state`.
	#[must_use]
	pub fn get_epsilon_transitions(&self, state: State) -> &[Transition] {
		self.index.outgoing(state)
	}

	/// The delimiter transitions in an ordered depth map.
	#[must_use]
	pub fn get_epsilon_depths(&self) -> &EpsilonDepthTransitions {
		self.by_depth
			.get_or_init(|| self.index.depths.iter().cloned().enumerate().collect())
	}

	/// The delimiter transitions in an ordered depth and source map.
	#[must_use]
	pub fn get_epsilon_depth_trans_map(&self) -> &EpsilonDepthTransitionMap {
		self.by_depth_and_source.get_or_init(|| {
			let mut map = EpsilonDepthTransitionMap::new();
			for (state, span) in self.index.spans.iter().enumerate() {
				if let Some((depth, begin, end)) = *span {
					map.entry(depth).or_default().insert(
						state as State,
						self.index.depths[depth][begin..end].to_vec(),
					);
				}
			}
			map
		})
	}

	/// The left-to-right segments, trimmed independently.
	#[must_use]
	pub fn get_segments(&self) -> &[A] {
		self.trimmed.get_or_init(|| {
			self.get_untrimmed_segments()
				.iter()
				.map(|aut| aut.trim_between(None, None).0)
				.collect()
		})
	}

	/// The left-to-right segments with original state IDs and only reachable posts.
	#[must_use]
	pub fn get_untrimmed_segments(&self) -> &[A] {
		self.untrimmed
			.get_or_init(|| self.index.split(self.aut, &self.epsilons))
	}

	/// Counts for the last incoming edge visited at each state.
	#[must_use]
	pub fn get_visited_eps(&self) -> &VisitedEpsMap {
		self.visited.get_or_init(|| {
			self.index
				.last_counts
				.iter()
				.enumerate()
				.filter_map(|(state, &index)| {
					let counts = self.index.counts.get(index)?;
					Some((
						state as State,
						self.epsilons
							.iter()
							.rev()
							.copied()
							.zip(counts.iter().copied())
							.collect(),
					))
				})
				.collect()
		})
	}
}

#[derive(Clone, Debug)]
pub(super) struct SegmentIndex {
	pub(super) depths: Vec<Vec<Transition>>,
	spans: Vec<Option<(usize, usize, usize)>>,
	counts: Vec<VisitedEpsilonsCounterVector>,
	last_counts: Vec<usize>,
}

impl SegmentIndex {
	pub(super) fn new<A: SegmentAutomaton>(aut: &A, epsilons: &BTreeSet<Symbol>) -> Self {
		let mut index = Self {
			depths: Vec::new(),
			spans: vec![None; aut.num_states()],
			counts: vec![vec![0; epsilons.len()]],
			last_counts: vec![usize::MAX; aut.num_states()],
		};
		let ranks: BTreeMap<_, _> = epsilons.iter().rev().copied().zip(0..).collect();
		let mut queued = vec![false; aut.num_states()];
		let mut queue = VecDeque::new();
		for initial in aut.initial() {
			queued[initial as usize] = true;
			queue.push_back((initial, 0, 0));
		}
		while let Some((state, depth, counts)) = queue.pop_front() {
			let mut enqueue = |last_counts: &mut [usize], target: State, depth, counts| {
				let offset = target as usize;
				last_counts[offset] = counts;
				if !std::mem::replace(&mut queued[offset], true) {
					queue.push_back((target, depth, counts));
				}
			};
			aut.for_each_post(state, |lo, hi, targets| {
				if targets.is_empty() {
					return;
				}
				for (lo, _, epsilon) in split_by_epsilons(lo, hi, epsilons) {
					if !epsilon {
						for &target in targets {
							enqueue(&mut index.last_counts, target, depth, counts);
						}
						continue;
					}
					if depth >= index.depths.len() {
						index.depths.resize_with(depth + 1, Vec::new);
					}
					let mut updated = index.counts[counts].clone();
					updated[ranks[&lo]] += 1;
					let counter = index.counts.len();
					index.counts.push(updated);
					let edges = &mut index.depths[depth];
					let span = index.spans[state as usize].get_or_insert((
						depth,
						edges.len(),
						edges.len(),
					));
					for &target in targets {
						edges.push(Transition {
							source: state,
							symbol: lo,
							target,
						});
						enqueue(&mut index.last_counts, target, depth + 1, counter);
					}
					span.2 = edges.len();
				}
			});
		}
		index
	}

	pub(super) fn outgoing(&self, state: State) -> &[Transition] {
		match self.spans.get(state as usize).copied().flatten() {
			Some((depth, begin, end)) => &self.depths[depth][begin..end],
			None => &[],
		}
	}

	pub(super) fn counters(&self, state: State) -> Option<&[u32]> {
		self.counts
			.get(*self.last_counts.get(state as usize)?)
			.map(Vec::as_slice)
	}

	pub(super) fn split<A: SegmentAutomaton>(
		&self,
		aut: &A,
		epsilons: &BTreeSet<Symbol>,
	) -> Vec<A> {
		let mut reached = vec![false; aut.num_states()];
		let mut stack = Vec::new();
		(0..=self.depths.len())
			.map(|depth| {
				let initial = if depth == 0 {
					aut.initial().clone()
				} else {
					let mut states = SparseSet::new();
					states.reserve(aut.initial().domain_size());
					for edge in &self.depths[depth - 1] {
						states.insert(edge.target);
					}
					states
				};
				let final_ = self.depths.get(depth).map_or_else(
					|| aut.final_().clone(),
					|edges| {
						let mut states = SparseSet::new();
						states.reserve(aut.final_().domain_size());
						for edge in edges {
							states.insert(edge.source);
						}
						states
					},
				);
				reached.fill(false);
				let mut segment = A::with_endpoints(aut.num_posts(), initial, final_);
				for state in segment.initial() {
					reached[state as usize] = true;
					stack.push(state);
				}
				while let Some(source) = stack.pop() {
					let remove = self.spans[source as usize].is_some_and(|(d, ..)| d == depth);
					aut.for_each_post(source, |lo, hi, targets| {
						let mut add = |lo, hi| {
							segment.append_post(source, lo, hi, targets);
							for &target in targets {
								if !std::mem::replace(&mut reached[target as usize], true) {
									stack.push(target);
								}
							}
						};
						if remove {
							for (lo, hi, epsilon) in split_by_epsilons(lo, hi, epsilons) {
								if !epsilon {
									add(lo, hi);
								}
							}
						} else {
							add(lo, hi);
						}
					});
				}
				segment
			})
			.collect()
	}
}

pub(super) fn split_by_epsilons(
	lo: Symbol,
	hi: Symbol,
	epsilons: &BTreeSet<Symbol>,
) -> impl Iterator<Item = (Symbol, Symbol, bool)> + '_ {
	let mut next = Some(lo);
	let mut eps = epsilons.range(lo..=hi).copied().peekable();
	std::iter::from_fn(move || {
		let start = next?;
		if let Some(&symbol) = eps.peek() {
			if start < symbol {
				next = Some(symbol);
				return Some((start, symbol - 1, false));
			}
			eps.next();
			next = (symbol < hi).then(|| symbol + 1);
			Some((symbol, symbol, true))
		} else {
			next = None;
			Some((start, hi, false))
		}
	})
}

pub(super) fn reached_from<A: SegmentAutomaton>(aut: &A, from: &SparseSet) -> Vec<bool> {
	let mut reached = vec![false; aut.num_states()];
	let mut stack = Vec::from(from.as_slice());
	for state in from {
		reached[state as usize] = true;
	}
	while let Some(state) = stack.pop() {
		aut.for_each_post(state, |_, _, targets| {
			for &target in targets {
				if !std::mem::replace(&mut reached[target as usize], true) {
					stack.push(target);
				}
			}
		});
	}
	reached
}
