//! Graph queries and structural operations on interval NFAs.

use std::fmt;

use crate::nfaintv::{
	AlphabetPartition, Delta, Interval, IntervalPost, IntervalPostBuilder, NfaIntv,
};
use crate::ops::structural::{TarjanCallbacks, TarjanVisitor};
use crate::{EPSILON, Run, SmallStateSet, SparseSet, State, Symbol};

/// The sorted union of an alphabet's intervals, with epsilon always separate.
///
/// # Panics
///
/// If an interval is not a valid transition label.
#[must_use]
pub fn normalize_intervals(mut intervals: Vec<Interval>) -> Vec<Interval> {
	assert!(
		intervals.iter().all(|i| i.is_valid()),
		"invalid alphabet interval"
	);
	intervals.sort_unstable();
	let mut len = 0;
	for read in 0..intervals.len() {
		let interval = intervals[read];
		if len > 0 {
			let last = &mut intervals[len - 1];
			if interval.is_epsilon() == last.is_epsilon()
				&& u64::from(interval.lo) <= u64::from(last.hi) + 1
			{
				last.hi = last.hi.max(interval.hi);
				continue;
			}
		}
		intervals[len] = interval;
		len += 1;
	}
	intervals.truncate(len);
	intervals
}

/// Reverse graph, without labels. When trimming, only reachable edges enter the index.
struct Predecessors {
	offsets: Vec<usize>,
	sources: Vec<State>,
}

impl Predecessors {
	fn new(delta: &Delta, num_states: usize, filter: impl Fn(State) -> bool) -> Self {
		let edges = || {
			delta
				.posts()
				.iter()
				.enumerate()
				.filter(|(s, _)| filter(*s as State))
				.flat_map(|(s, post)| {
					post.iter().flat_map(move |e| {
						e.targets
							.iter()
							.map(move |&target| (s as State, target as usize))
					})
				})
		};
		let mut offsets = vec![0; num_states + 1];
		for (_, target) in edges() {
			offsets[target + 1] += 1;
		}
		let mut total = 0;
		for offset in &mut offsets[1..] {
			total += std::mem::replace(offset, total);
		}
		let mut sources = vec![0; total];
		for (source, target) in edges() {
			let cursor = &mut offsets[target + 1];
			sources[*cursor] = source;
			*cursor += 1;
		}
		Self { offsets, sources }
	}

	fn of(&self, state: State) -> impl Iterator<Item = State> + '_ {
		let state = state as usize;
		self.sources[self.offsets[state]..self.offsets[state + 1]]
			.iter()
			.copied()
	}
}

fn graph_walk<I: Iterator<Item = State>>(
	num_states: usize,
	seeds: impl IntoIterator<Item = State>,
	next: impl Fn(State) -> I,
) -> Vec<bool> {
	let mut reachable = vec![false; num_states];
	let mut stack = Vec::new();
	for state in seeds {
		if let Some(mark) = reachable.get_mut(state as usize)
			&& !std::mem::replace(mark, true)
		{
			stack.push(state);
		}
	}
	while let Some(state) = stack.pop() {
		for target in next(state) {
			if !std::mem::replace(&mut reachable[target as usize], true) {
				stack.push(target);
			}
		}
	}
	reachable
}

/// Shortest distances to `final_` through reversed `delta`, or `State::MAX` when unreachable.
pub(crate) fn distances_to_final(
	delta: &Delta,
	num_states: usize,
	final_: &SparseSet,
) -> Vec<State> {
	let predecessors = Predecessors::new(delta, num_states + 1, |_| true);
	graph_distances(num_states + 1, final_, |q| predecessors.of(q))
}

/// Marks states that can reach `final_` through `delta`.
pub(crate) fn backward_reachable(
	delta: &Delta,
	num_states: usize,
	final_: &SparseSet,
) -> Vec<bool> {
	let predecessors = Predecessors::new(delta, num_states, |_| true);
	graph_walk(num_states, final_, |q| predecessors.of(q))
}

fn graph_distances<I: Iterator<Item = State>>(
	num_states: usize,
	seeds: &SparseSet,
	next: impl Fn(State) -> I,
) -> Vec<State> {
	let mut distances = vec![State::MAX; num_states];
	let mut queue = seeds.as_slice().to_vec();
	for &state in &queue {
		distances[state as usize] = 0;
	}
	let mut head = 0;
	while let Some(&state) = queue.get(head) {
		head += 1;
		let distance = distances[state as usize] + 1;
		for target in next(state) {
			if distances[target as usize] == State::MAX {
				distances[target as usize] = distance;
				queue.push(target);
			}
		}
	}
	distances
}

/// A DFS with one iterator per open frame, retaining the native interval target order.
fn tarjan<I: Iterator<Item = State>, V: TarjanVisitor + ?Sized>(
	num_states: usize,
	roots: impl IntoIterator<Item = State>,
	successors: impl Fn(State) -> I,
	visitor: &mut V,
) {
	let mut indices = vec![State::MAX; num_states];
	let mut lowlinks = vec![0; num_states];
	let mut active = vec![false; num_states];
	let mut index = 0;
	let mut stack = Vec::new();
	let mut frames = Vec::<(State, I)>::new();
	for root in roots {
		if indices[root as usize] != State::MAX {
			continue;
		}
		let mut next = Some(root);
		loop {
			if let Some(state) = next.take() {
				indices[state as usize] = index;
				lowlinks[state as usize] = index;
				active[state as usize] = true;
				index += 1;
				stack.push(state);
				if visitor.state_discover(state) {
					return;
				}
				frames.push((state, successors(state)));
			}
			let Some((state, cursor)) = frames.last_mut() else {
				break;
			};
			let state = *state;
			if let Some(target) = cursor.next() {
				visitor.succ_state_discover(state, target);
				if indices[target as usize] == State::MAX {
					next = Some(target);
				} else if active[target as usize] {
					lowlinks[state as usize] =
						lowlinks[state as usize].min(indices[target as usize]);
				}
				continue;
			}
			frames.pop();
			let low = lowlinks[state as usize];
			if let Some((parent, _)) = frames.last() {
				lowlinks[*parent as usize] = lowlinks[*parent as usize].min(low);
			}
			if low == indices[state as usize] {
				let first = stack
					.iter()
					.rposition(|&q| q == state)
					.expect("state on the Tarjan stack");
				for &member in stack[first..].iter().rev() {
					active[member as usize] = false;
					visitor.scc_state_discover(member);
				}
				if visitor.scc_discover(&stack[first..], &stack[..first]) {
					return;
				}
				stack.truncate(first);
			}
		}
	}
}

struct Components<F>(F);

impl<F: FnMut(&[State]) -> bool> TarjanVisitor for Components<F> {
	fn scc_discover(&mut self, scc: &[State], _: &[State]) -> bool {
		(self.0)(scc)
	}
}

/// A transition from a reachable state was not covered by the requested alphabet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionOutsideAlphabet;

impl fmt::Display for TransitionOutsideAlphabet {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("is_complete: encountered a symbol that is not in the provided alphabet")
	}
}

impl std::error::Error for TransitionOutsideAlphabet {}

impl NfaIntv {
	/// Marks states reachable from an initial state.
	#[must_use]
	pub fn reachable_states(&self) -> Vec<bool> {
		graph_walk(self.num_states(), &self.initial, |q| {
			self.delta.successor_cursor(q)
		})
	}

	/// Lists reachable states in ascending order.
	#[must_use]
	pub fn get_reachable_states(&self) -> Vec<State> {
		self.get_reachable_states_filtered(|_| true)
	}

	/// Lists reachable states accepted by `filter`.
	#[must_use]
	pub fn get_reachable_states_filtered(
		&self,
		mut filter: impl FnMut(State) -> bool,
	) -> Vec<State> {
		self.reachable_states()
			.into_iter()
			.enumerate()
			.filter_map(|(q, reachable)| (reachable && filter(q as State)).then_some(q as State))
			.collect()
	}

	/// Lists states that can reach a final state.
	#[must_use]
	pub fn get_terminating_states(&self) -> Vec<State> {
		let predecessors = Predecessors::new(&self.delta, self.num_states(), |_| true);
		graph_walk(self.num_states(), &self.final_, |q| predecessors.of(q))
			.into_iter()
			.enumerate()
			.filter_map(|(state, reachable)| reachable.then_some(state as State))
			.collect()
	}

	/// Marks states lying on an accepting path.
	#[must_use]
	pub fn get_useful_states(&self) -> Vec<bool> {
		self.useful_between(&self.initial, &self.final_)
	}

	fn useful_between(&self, initial: &SparseSet, final_: &SparseSet) -> Vec<bool> {
		let num_states = self.num_states();
		if initial.is_empty() || final_.is_empty() {
			return vec![false; num_states];
		}
		let reachable = graph_walk(num_states, initial, |q| self.delta.successor_cursor(q));
		let reachable_finals = || {
			final_
				.iter()
				.filter(|&q| reachable.get(q as usize) == Some(&true))
		};
		if reachable_finals().next().is_none() {
			return vec![false; num_states];
		}
		let predecessors = Predecessors::new(&self.delta, num_states, |q| reachable[q as usize]);
		graph_walk(num_states, reachable_finals(), |q| predecessors.of(q))
	}

	/// Graph distances from initial states, with `State::MAX` for unreachable states.
	#[must_use]
	pub fn distances_from_initial(&self) -> Vec<State> {
		let mut distances = graph_distances(self.num_states(), &self.initial, |q| {
			self.delta.successor_cursor(q)
		});
		distances.push(State::MAX);
		distances
	}

	/// Graph distances to final states, with `State::MAX` for nonterminating states.
	#[must_use]
	pub fn distances_to_final(&self) -> Vec<State> {
		let predecessors = Predecessors::new(&self.delta, self.num_states(), |_| true);
		graph_distances(self.num_states(), &self.final_, |q| predecessors.of(q))
	}

	/// Runs Tarjan's algorithm, starting at the last initial state and visiting transitions in post order.
	pub fn tarjan_scc_discover<V: TarjanVisitor + ?Sized>(
		&self,
		visitor: &mut V,
		initial: Option<&SparseSet>,
	) {
		tarjan(
			self.num_states(),
			initial.unwrap_or(&self.initial).iter().rev(),
			|q| self.delta.successor_cursor(q),
			visitor,
		);
	}

	/// Tarjan with libmata's public callbacks (SCCs reported in pop order).
	pub fn tarjan_scc_discover_callbacks(
		&self,
		callbacks: &mut TarjanCallbacks<'_>,
		initial: Option<&SparseSet>,
	) {
		struct CallbackVisitor<'a, 'b>(&'a mut TarjanCallbacks<'b>, Vec<State>);
		impl TarjanVisitor for CallbackVisitor<'_, '_> {
			fn state_discover(&mut self, state: State) -> bool {
				self.0
					.state_discover
					.as_mut()
					.is_some_and(|visit| visit(state))
			}
			fn succ_state_discover(&mut self, source: State, target: State) {
				if let Some(visit) = &mut self.0.succ_state_discover {
					visit(source, target);
				}
			}
			fn scc_state_discover(&mut self, state: State) {
				if let Some(visit) = &mut self.0.scc_state_discover {
					visit(state);
				}
			}
			fn scc_discover(&mut self, scc: &[State], stack: &[State]) -> bool {
				let Some(visit) = &mut self.0.scc_discover else {
					return false;
				};
				self.1.clear();
				self.1.extend(scc.iter().rev());
				visit(&self.1, stack)
			}
		}
		self.tarjan_scc_discover(&mut CallbackVisitor(callbacks, Vec::new()), initial);
	}

	/// Whether the reachable transition graph is acyclic.
	#[must_use]
	pub fn is_acyclic(&self) -> bool {
		let mut acyclic = true;
		self.tarjan_scc_discover(
			&mut Components(|scc: &[State]| {
				acyclic = scc.len() == 1 && !self.delta.has_self_loop(scc[0]);
				!acyclic
			}),
			None,
		);
		acyclic
	}

	/// Whether every reachable SCC is a simple loop, counting each symbol as one transition.
	#[must_use]
	pub fn is_flat(&self) -> bool {
		let mut flat = true;
		let mut id_of = vec![0; self.num_states()];
		let mut id = 0;
		self.tarjan_scc_discover(
			&mut Components(|scc: &[State]| {
				id += 1;
				for &state in scc {
					id_of[state as usize] = id;
				}
				for &state in scc {
					let mut seen = 0;
					for entry in &self.delta[state] {
						for &target in &entry.targets {
							if id_of[target as usize] == id {
								seen += entry.interval.size();
								if seen > 1 {
									flat = false;
									return true;
								}
							}
						}
					}
				}
				false
			}),
			None,
		);
		flat
	}

	/// A breadth-first search, without allocating a path when no witness is requested.
	fn accepting<const WITNESS: bool>(&self) -> (bool, Vec<State>) {
		if self.initial.is_empty() || self.final_.is_empty() {
			return (false, Vec::new());
		}
		let n = self.num_states();
		let mut queue = self.initial.as_slice().to_vec();
		let mut visited = if WITNESS { Vec::new() } else { vec![false; n] };
		let mut parent = if WITNESS {
			vec![State::MAX; n]
		} else {
			Vec::new()
		};
		for &q in &queue {
			if WITNESS {
				parent[q as usize] = q;
			} else {
				visited[q as usize] = true;
			}
		}
		let mut head = 0;
		while let Some(&q) = queue.get(head) {
			head += 1;
			if self.final_.contains(q) {
				if !WITNESS {
					return (true, Vec::new());
				}
				let mut q = q;
				let mut path = vec![q];
				while parent[q as usize] != q {
					q = parent[q as usize];
					path.push(q);
				}
				path.reverse();
				return (true, path);
			}
			for target in self.delta.successor_cursor(q) {
				let fresh = if WITNESS {
					let p = &mut parent[target as usize];
					if *p == State::MAX {
						*p = q;
						true
					} else {
						false
					}
				} else {
					!std::mem::replace(&mut visited[target as usize], true)
				};
				if fresh {
					queue.push(target);
				}
			}
		}
		(false, Vec::new())
	}

	/// Whether no initial state reaches a final state.
	#[must_use]
	pub fn is_lang_empty(&self) -> bool {
		!self.accepting::<false>().0
	}

	/// Alias of [`Self::is_lang_empty`].
	#[must_use]
	pub fn has_no_accepting_path(&self) -> bool {
		self.is_lang_empty()
	}

	/// A shortest accepting path, reading the lowest symbol for each edge.
	///
	/// # Panics
	/// If an internal accepting path has no matching transition, which a valid automaton prevents.
	#[must_use]
	pub fn is_lang_empty_with_witness(&self) -> Option<Run> {
		let (accepting, path) = self.accepting::<true>();
		accepting.then(|| Run {
			word: self.get_word_for_path(&path).expect("accepting path"),
			path,
		})
	}

	/// Copies only the useful paths between the chosen endpoint sets and returns their ascending renaming.
	/// Removed states are mapped to `State::MAX`; endpoints beyond the state space are ignored.
	#[must_use]
	pub fn trim_between(
		&self,
		initial: Option<&SparseSet>,
		final_: Option<&SparseSet>,
	) -> (Self, Vec<State>) {
		let initial = initial.unwrap_or(&self.initial);
		let final_ = final_.unwrap_or(&self.final_);
		let useful = self.useful_between(initial, final_);
		let renaming = trim_renaming(&useful);
		let renamed = |states: &SparseSet| remap_marks(states, &renaming);
		let result = Self {
			delta: self.delta.defragmented(&useful, &renaming),
			initial: renamed(initial),
			final_: renamed(final_),
		};
		(result, renaming)
	}

	/// Removes states not lying on an accepting path.
	pub fn trim(&mut self) {
		let _ = self.trim_with_renaming();
	}

	/// Trims in place and returns each original state's new ID or `State::MAX`.
	pub fn trim_with_renaming(&mut self) -> Vec<State> {
		let useful = self.get_useful_states();
		let renaming = trim_renaming(&useful);
		if useful.iter().any(|&keep| !keep) {
			self.delta.defragment(&useful, &renaming);
			for states in [&mut self.initial, &mut self.final_] {
				states.retain(|state| useful[state as usize]);
				states.rename(|state| renaming[state as usize]);
				states.truncate();
			}
		}
		renaming
	}

	/// Trims between custom endpoint sets and returns the state renaming.
	pub fn trim_with_renaming_between(
		&mut self,
		initial: Option<&SparseSet>,
		final_: Option<&SparseSet>,
	) -> Vec<State> {
		let (trimmed, renaming) = self.trim_between(initial, final_);
		*self = trimmed;
		renaming
	}

	/// Replaces multiple initial states by a fresh copy of the union of their posts.
	pub fn unify_initial(&mut self, force_new_state: bool) {
		if !force_new_state && self.initial.len() <= 1 {
			return;
		}
		let new = self.add_state();
		let mut builder = IntervalPostBuilder::new();
		for q in &self.initial {
			builder.add_post(&self.delta[q]);
		}
		*self.delta.mutable_post(new) = builder.build();
		if self.initial.iter().any(|q| self.final_.contains(q)) {
			self.final_.insert(new);
		}
		self.initial.clear();
		self.initial.insert(new);
	}

	/// Adds one final state with a copy of every transition entering an old final state.
	pub fn unify_final(&mut self, force_new_state: bool) {
		if !force_new_state && self.final_.len() <= 1 {
			return;
		}
		let new = self.add_state();
		for post in self.delta.posts_mut() {
			let enters_final = |targets: &SmallStateSet| {
				targets.iter().any(|&target| self.final_.contains(target))
			};
			if !post.iter().any(|entry| enters_final(&entry.targets)) {
				continue;
			}
			let mut redirected = IntervalPost::new();
			redirected.reserve(post.len());
			for entry in &*post {
				let mut targets = entry.targets.clone();
				if enters_final(&targets) {
					targets.push_back(new);
				}
				redirected.append(entry.interval, targets);
			}
			*post = redirected;
		}
		if self.initial.iter().any(|q| self.final_.contains(q)) {
			self.initial.insert(new);
		}
		self.final_.clear();
		self.final_.insert(new);
	}

	/// Replaces transitions over `epsilon` by their closure, splitting a containing interval when needed.
	pub fn remove_epsilon(&mut self, epsilon: Symbol) {
		let n = self.delta.num_states();
		let has_epsilon = |q| self.delta[q].find(epsilon).is_some();
		let roots = (0..n as State).filter(|&q| has_epsilon(q));
		if roots.clone().next().is_none() {
			self.delta.shrink_to_used();
			return;
		}
		let mut members = Vec::new();
		let mut ends = Vec::new();
		let mut component_of = vec![usize::MAX; n];
		tarjan(
			n,
			roots,
			|q| {
				self.post(q, epsilon)
					.iter()
					.copied()
					.filter(|&target| has_epsilon(target))
			},
			&mut Components(|scc: &[State]| {
				for &q in scc.iter().rev() {
					component_of[q as usize] = ends.len();
					members.push(q);
				}
				ends.push(members.len());
				false
			}),
		);
		let mut builder = IntervalPostBuilder::new();
		let mut final_components = Vec::with_capacity(ends.len());
		let mut merged_into = vec![usize::MAX; n];
		let begin_of = |c: usize| if c == 0 { 0 } else { ends[c - 1] };
		for (component, &end) in ends.iter().enumerate() {
			let states = &members[begin_of(component)..end];
			let mut closure_final = false;
			for &q in states {
				closure_final |= self.final_.contains(q);
				for entry in &self.delta[q] {
					let interval = entry.interval;
					if !interval.contains(epsilon) {
						builder.add_targets(interval, &entry.targets);
						continue;
					}
					if interval.lo < epsilon {
						builder
							.add_targets(Interval::new(interval.lo, epsilon - 1), &entry.targets);
					}
					if interval.hi > epsilon {
						builder
							.add_targets(Interval::new(epsilon + 1, interval.hi), &entry.targets);
					}
					for &target in &entry.targets {
						let Some(&other) = component_of.get(target as usize) else {
							closure_final |= self.final_.contains(target);
							continue;
						};
						if other == component {
							continue;
						}
						let src = if other == usize::MAX {
							target
						} else {
							members[begin_of(other)]
						};
						if std::mem::replace(&mut merged_into[src as usize], component) == component
						{
							continue;
						}
						closure_final |= if other == usize::MAX {
							self.final_.contains(target)
						} else {
							final_components[other]
						};
						builder.add_post(&self.delta[src]);
					}
				}
			}
			final_components.push(closure_final);
			if let Some((&last, rest)) = states.split_last() {
				let closure = builder.build();
				for &q in rest {
					*self.delta.mutable_post(q) = closure.clone();
				}
				*self.delta.mutable_post(last) = closure;
			}
		}
		for (q, component) in component_of.into_iter().enumerate() {
			if final_components.get(component) == Some(&true) {
				self.final_.insert(q as State);
			}
		}
		self.delta.shrink_to_used();
	}

	pub(crate) fn has_transition_over(&self, symbol: Symbol) -> bool {
		self.delta
			.posts()
			.iter()
			.any(|post| post.find(symbol).is_some())
	}

	/// All used symbols as maximal sorted intervals (epsilon kept separate).
	#[must_use]
	pub fn get_used_intervals(&self) -> Vec<Interval> {
		normalize_intervals(
			self.delta
				.posts()
				.iter()
				.flatten()
				.map(|e| e.interval)
				.collect(),
		)
	}

	fn resolved_intervals(&self, alphabet: &[Interval]) -> Vec<Interval> {
		resolve_alphabet(self, alphabet)
	}

	/// Tests completeness over the supplied alphabet, or the used intervals if it is empty.
	///
	/// # Errors
	///
	/// A transition of a reachable state reads a symbol outside the alphabet.
	pub fn is_complete(&self, alphabet: &[Interval]) -> Result<bool, TransitionOutsideAlphabet> {
		let symbols = self.resolved_intervals(alphabet);
		let size: u64 = symbols.iter().map(|interval| interval.size()).sum();
		let mut queue = self.initial.as_slice().to_vec();
		let mut visited = vec![false; self.num_states()];
		for &q in &queue {
			visited[q as usize] = true;
		}
		let mut head = 0;
		while let Some(&q) = queue.get(head) {
			head += 1;
			let mut coverage = 0;
			let mut next = 0;
			for entry in &self.delta[q] {
				let interval = entry.interval;
				while next < symbols.len() && symbols[next].hi < interval.lo {
					next += 1;
				}
				if symbols
					.get(next)
					.is_none_or(|a| a.lo > interval.lo || a.hi < interval.hi)
				{
					return Err(TransitionOutsideAlphabet);
				}
				coverage += interval.size();
				for &target in &entry.targets {
					if !std::mem::replace(&mut visited[target as usize], true) {
						queue.push(target);
					}
				}
			}
			if coverage != size {
				return Ok(false);
			}
		}
		Ok(true)
	}

	/// Adds the missing transitions over `alphabet` to `sink`, adding a sink only if needed.
	pub fn make_complete(&mut self, alphabet: &[Interval], sink: Option<State>) -> bool {
		let symbols = self.resolved_intervals(alphabet);
		if symbols.is_empty() {
			return false;
		}
		let n = self.num_states();
		let sink = sink.unwrap_or(n as State);
		let mut added = false;
		let mut gaps = Vec::new();
		let mut completed = IntervalPost::new();
		for q in 0..n as State {
			let entries = &self.delta[q];
			gaps.clear();
			let mut i = 0;
			for interval in &symbols {
				let mut next = u64::from(interval.lo);
				let end = u64::from(interval.hi) + 1;
				while next < end {
					while i < entries.len() && u64::from(entries[i].interval.hi) < next {
						i += 1;
					}
					if i < entries.len() && u64::from(entries[i].interval.lo) <= next {
						next = u64::from(entries[i].interval.hi) + 1;
						continue;
					}
					let gap_end = entries
						.get(i)
						.map_or(end, |e| end.min(u64::from(e.interval.lo)));
					gaps.push(Interval::new(next as Symbol, (gap_end - 1) as Symbol));
					next = gap_end;
				}
			}
			if gaps.is_empty() {
				continue;
			}
			added = true;
			completed.clear();
			completed.reserve(entries.len() + gaps.len());
			let mut missing = gaps.iter().copied().peekable();
			for entry in entries {
				while let Some(gap) = missing.next_if(|i| i.lo < entry.interval.lo) {
					completed.append(gap, SmallStateSet::single(sink));
				}
				completed.append(entry.interval, entry.targets.clone());
			}
			for gap in missing {
				completed.append(gap, SmallStateSet::single(sink));
			}
			std::mem::swap(self.delta.mutable_post(q), &mut completed);
		}
		if added && n <= sink as usize {
			let post = self.delta.mutable_post(sink);
			for interval in symbols {
				post.append(interval, SmallStateSet::single(sink));
			}
		}
		added
	}

	/// Swaps final and nonfinal states.
	pub fn swap_final_nonfinal(&mut self) {
		for state in 0..self.num_states() as State {
			if self.final_.contains(state) {
				self.final_.remove(state);
			} else {
				self.final_.insert(state);
			}
		}
	}

	/// Completes a deterministic automaton over `alphabet` and swaps finality.
	pub fn complement_deterministic(&mut self, alphabet: &[Interval], sink: Option<State>) {
		let sink = sink.unwrap_or(self.num_states() as State);
		if self.initial.is_empty() {
			self.initial.insert(sink);
		}
		self.make_complete(alphabet, Some(sink));
		self.swap_final_nonfinal();
	}

	/// Appends `rhs` and unites both endpoint sets without connector transitions.
	pub fn unite_nondet_with(&mut self, rhs: &Self) {
		if empty_endpoints(self) {
			self.clone_from(rhs);
			return;
		}
		if empty_endpoints(rhs) {
			return;
		}
		let (offset, total) = shifted_size(self, rhs);
		self.delta.append_shifted(&rhs.delta, offset);
		self.initial.append_shifted(&rhs.initial, offset, total);
		self.final_.append_shifted(&rhs.final_, offset, total);
	}

	/// Nondeterministic union consuming `rhs`.
	pub fn unite_nondet_with_move(&mut self, rhs: Self) {
		if empty_endpoints(self) {
			*self = rhs;
			return;
		}
		if empty_endpoints(&rhs) {
			return;
		}
		let (offset, total) = shifted_size(self, &rhs);
		self.delta.append_shifted_move(rhs.delta, offset);
		self.initial.append_shifted(&rhs.initial, offset, total);
		self.final_.append_shifted(&rhs.final_, offset, total);
	}

	/// Concatenates without inserting a bridge epsilon; existing epsilons are preserved.
	pub fn concatenate(&mut self, rhs: &Self) {
		let (offset, total) = shifted_size(self, rhs);
		self.delta.append_shifted(&rhs.delta, offset);
		self.connect(&rhs.initial, &rhs.final_, offset, total);
	}

	/// Concatenates a consumed `rhs` without adding connector epsilons.
	pub fn concatenate_move(&mut self, rhs: Self) {
		let (offset, total) = shifted_size(self, &rhs);
		self.delta.append_shifted_move(rhs.delta, offset);
		self.connect(&rhs.initial, &rhs.final_, offset, total);
	}

	fn connect(
		&mut self,
		rhs_initial: &SparseSet,
		rhs_final: &SparseSet,
		offset: State,
		total: usize,
	) {
		self.final_ = connect_concatenation(
			&mut self.delta,
			&self.final_,
			rhs_initial,
			rhs_final,
			offset,
			total,
		);
	}

	/// Replaces all labels with one symbol, leaving the graph unchanged.
	#[must_use]
	pub fn get_one_letter_aut(&self, symbol: Symbol) -> Self {
		self.get_one_letter_aut_interval(Interval::singleton(symbol))
	}

	/// Replaces every label by `interval`, leaving the graph unchanged.
	#[must_use]
	pub fn get_one_letter_aut_interval(&self, interval: Interval) -> Self {
		let mut result = Self {
			delta: Delta::with_states(self.num_states()),
			initial: self.initial.clone(),
			final_: self.final_.clone(),
		};
		for (post, output) in self.delta.posts().iter().zip(result.delta.posts_mut()) {
			let mut targets = SmallStateSet::new();
			for entry in post {
				for &target in &entry.targets {
					targets.insert(target);
				}
			}
			if !targets.is_empty() {
				output.append(interval, targets);
			}
		}
		result
	}
}

fn trim_renaming(useful: &[bool]) -> Vec<State> {
	let mut next = 0;
	useful
		.iter()
		.map(|&keep| {
			if keep {
				let id = next;
				next += 1;
				id
			} else {
				State::MAX
			}
		})
		.collect()
}

fn remap_marks(states: &SparseSet, renaming: &[State]) -> SparseSet {
	let mut result = states.clone();
	result.retain(|state| {
		renaming
			.get(state as usize)
			.is_some_and(|&mapped| mapped != State::MAX)
	});
	result.rename(|state| renaming[state as usize]);
	result.truncate();
	result
}

fn shifted_size(lhs: &NfaIntv, rhs: &NfaIntv) -> (State, usize) {
	let lhs_states = lhs.num_states();
	let total = lhs_states + rhs.num_states();
	assert!(total <= State::MAX as usize, "state space exhausted");
	(lhs_states as State, total)
}

pub(super) fn resolve_alphabet(aut: &NfaIntv, alphabet: &[Interval]) -> Vec<Interval> {
	if alphabet.is_empty() {
		aut.get_used_intervals()
	} else {
		normalize_intervals(alphabet.to_vec())
	}
}

pub(super) fn empty_endpoints(aut: &NfaIntv) -> bool {
	aut.initial.is_empty() || aut.final_.is_empty()
}

fn quotient_partition(
	aut: &NfaIntv,
	other: &NfaIntv,
	first_epsilon: Symbol,
) -> (AlphabetPartition, crate::Nfa, crate::Nfa, Symbol) {
	let cut = (first_epsilon < EPSILON).then_some(Interval::new(first_epsilon, EPSILON - 1));
	let intervals = cut.as_slice();
	let partition = AlphabetPartition::new(&[aut, other], intervals);
	let first_number = partition.number(first_epsilon);
	let aut = partition.to_nfa(aut);
	let other = partition.to_nfa(other);
	(partition, aut, other, first_number)
}

/// Left quotient of `aut`'s language by the language of `prefixes`.
#[must_use]
pub fn left_quotient(aut: &NfaIntv, prefixes: &NfaIntv, first_epsilon: Symbol) -> NfaIntv {
	let (partition, aut, prefixes, first_number) = quotient_partition(aut, prefixes, first_epsilon);
	partition.from_nfa(&crate::ops::quotient::left_quotient(
		&aut,
		&prefixes,
		first_number,
	))
}

/// Right quotient of `aut`'s language by the language of `suffixes`.
#[must_use]
pub fn right_quotient(aut: &NfaIntv, suffixes: &NfaIntv, first_epsilon: Symbol) -> NfaIntv {
	let (partition, aut, suffixes, first_number) = quotient_partition(aut, suffixes, first_epsilon);
	partition.from_nfa(&crate::ops::quotient::right_quotient(
		&aut,
		&suffixes,
		first_number,
	))
}

/// Reverses every transition and swaps initial and final states.
#[must_use]
pub fn revert(aut: &NfaIntv) -> NfaIntv {
	NfaIntv {
		delta: aut.delta.reverted(aut.num_states()),
		initial: aut.final_.clone(),
		final_: aut.initial.clone(),
	}
}

/// Returns a copy with `epsilon` replaced by its closure.
#[must_use]
pub fn remove_epsilon(aut: &NfaIntv, epsilon: Symbol) -> NfaIntv {
	let mut result = aut.clone();
	result.remove_epsilon(epsilon);
	result
}

/// Returns a trimmed copy.
#[must_use]
pub fn trim(aut: &NfaIntv) -> NfaIntv {
	aut.trim_between(None, None).0
}

/// Nondeterministic union without connector transitions.
#[must_use]
pub fn union_nondet(lhs: &NfaIntv, rhs: &NfaIntv) -> NfaIntv {
	let mut result = lhs.clone();
	result.unite_nondet_with(rhs);
	result
}

/// Connects the final states of the left operand to a copy of the right operand's initial post.
pub(crate) fn connect_concatenation(
	delta: &mut Delta,
	lhs_final: &SparseSet,
	rhs_initial: &SparseSet,
	rhs_final: &SparseSet,
	offset: State,
	total: usize,
) -> SparseSet {
	let mut final_ = SparseSet::new();
	final_.reserve(total);
	for q in rhs_final {
		final_.insert(q + offset);
	}
	let mut builder = IntervalPostBuilder::new();
	let connector = if let [initial] = rhs_initial.as_slice() {
		delta[offset + *initial].clone()
	} else {
		for initial in rhs_initial {
			builder.add_post(&delta[offset + initial]);
		}
		builder.build()
	};
	let rhs_accepts_empty = rhs_initial.iter().any(|q| rhs_final.contains(q));
	for q in lhs_final {
		if rhs_accepts_empty {
			final_.insert(q);
		}
		if connector.is_empty() {
			continue;
		}
		let post = delta.mutable_post(q);
		if post.is_empty() {
			*post = connector.clone();
		} else {
			builder.add_post(post);
			builder.add_post(&connector);
			*post = builder.build();
		}
	}
	final_
}

fn concatenate_cloned(lhs: &NfaIntv, rhs: &NfaIntv, epsilon: Symbol, use_epsilon: bool) -> NfaIntv {
	if empty_endpoints(lhs) || empty_endpoints(rhs) {
		return NfaIntv::new();
	}
	let (offset, total) = shifted_size(lhs, rhs);
	let mut result = lhs.clone();
	result.delta.append_shifted(&rhs.delta, offset);
	result.delta.grow_to(total);
	if !use_epsilon && !result.has_transition_over(epsilon) {
		result.connect(&rhs.initial, &rhs.final_, offset, total);
		result.delta.shrink_to_used();
		return result;
	}
	for source in &result.final_ {
		for target in &rhs.initial {
			result
				.delta
				.add(source, Interval::singleton(epsilon), target + offset);
		}
	}
	result.final_ = rhs.final_.iter().map(|state| state + offset).collect();
	if !use_epsilon {
		result.remove_epsilon(epsilon);
	}
	result
}

/// Concatenation through `epsilon`, with the operand renamings (identity and shift, also for empty results).
#[must_use]
pub fn concatenate_eps(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	epsilon: Symbol,
	use_epsilon: bool,
) -> (NfaIntv, Vec<State>, Vec<State>) {
	let (offset, total) = shifted_size(lhs, rhs);
	(
		concatenate_cloned(lhs, rhs, epsilon, use_epsilon),
		(0..offset).collect(),
		(offset..total as State).collect(),
	)
}

/// Concatenation through the default epsilon, eliminating it unless `use_epsilon` is set.
#[must_use]
pub fn concatenate(lhs: &NfaIntv, rhs: &NfaIntv, use_epsilon: bool) -> NfaIntv {
	concatenate_cloned(lhs, rhs, EPSILON, use_epsilon)
}

/// Default-epsilon concatenation with both original-to-result state renamings.
#[must_use]
pub fn concatenate_with_renamings(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	use_epsilon: bool,
) -> (NfaIntv, Vec<State>, Vec<State>) {
	concatenate_eps(lhs, rhs, EPSILON, use_epsilon)
}

/// The `power`-fold concatenation of `aut` by squaring.
#[must_use]
pub fn concatenate_nth_power(aut: &NfaIntv, mut power: u32) -> NfaIntv {
	let mut result = super::create_empty_string_nfa();
	if power == 0 {
		return result;
	}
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
