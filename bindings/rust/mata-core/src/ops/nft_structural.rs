//! Structural operations on NFTs: reversal, union, concatenation, epsilon removal, completion, and the
//! one-letter abstraction (libmata's `src/nft/operations.cc`, `concatenation.cc` and `nft.cc`).

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::nft::{DEFAULT_LEVEL, DONT_CARE, Level, Levels, Nft};
use crate::ops::nft_builder::create_empty_string_nft;
use crate::ops::structural::{self, connect_concatenation, insert_sorted, write_epsilon_closures};
use crate::{Delta, EPSILON, Nfa, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost};

/// `levels`, or `num_states` states on the default level if it has none (libmata's `Nft` constructors).
pub(crate) fn levels_or_default(levels: Levels, num_states: usize) -> Levels {
	if levels.is_empty() {
		Levels {
			levels: vec![DEFAULT_LEVEL; num_states],
			num_levels: levels.num_levels,
		}
	} else {
		levels
	}
}

/// Resizes `levels` to `num_states` states, then appends the levels of the `appended_num_states` states of
/// `appended` (libmata's `internal::append_shifted_levels`).
fn append_shifted_levels(
	levels: &mut Levels,
	num_states: usize,
	appended: &Levels,
	appended_num_states: usize,
) {
	let levels = &mut levels.levels;
	levels.resize(num_states, DEFAULT_LEVEL);
	levels.reserve_exact(appended_num_states);
	let copied = appended.len().min(appended_num_states);
	levels.extend_from_slice(&appended.levels[..copied]);
	levels.resize(num_states + appended_num_states, DEFAULT_LEVEL);
}

/// The level of every state of the reversed automaton: tape `l` becomes tape `(N - l) mod N` (libmata's
/// `revert_levels`).
fn revert_levels(forward: &Levels, num_states: usize) -> Levels {
	let mut mapped = vec![DEFAULT_LEVEL; num_states];
	let num_levels = forward.num_levels;
	if num_levels != 0 {
		for (level, &forward_level) in mapped.iter_mut().zip(&forward.levels) {
			*level = (num_levels.wrapping_sub(forward_level as usize) % num_levels) as Level;
		}
	}
	Levels {
		levels: mapped,
		num_levels,
	}
}

/// The reversed transducer (libmata's `mata::nft::revert`).
#[must_use]
pub fn revert(aut: &Nft) -> Nft {
	Nft {
		aut: structural::revert(&aut.aut),
		levels: revert_levels(&aut.levels, aut.num_states()),
	}
}

/// The nondeterministic union: `rhs` placed after `lhs` (libmata's `mata::nft::union_nondet`).
#[must_use]
pub fn union_nondet(lhs: &Nft, rhs: &Nft) -> Nft {
	if lhs.aut.final_.is_empty() || lhs.aut.initial.is_empty() {
		return rhs.clone();
	}
	if rhs.aut.final_.is_empty() || rhs.aut.initial.is_empty() {
		return lhs.clone();
	}
	let num_states = lhs.num_states();
	let rhs_num_states = rhs.num_states();
	let total = union_state_count(num_states, rhs_num_states);

	let mut posts = Vec::with_capacity(total.max(lhs.aut.delta.num_states() + rhs_num_states));
	posts.extend_from_slice(lhs.aut.delta.posts());
	let mut delta = Delta::from_posts(posts);
	delta.append_shifted(&rhs.aut.delta, num_states as State);

	let mut final_ = SparseSet::new();
	final_.append_shifted(&lhs.aut.final_, 0, total);
	final_.append_shifted(&rhs.aut.final_, num_states as State, total);
	let mut initial = SparseSet::new();
	initial.append_shifted(&lhs.aut.initial, 0, total);
	initial.append_shifted(&rhs.aut.initial, num_states as State, total);

	let mut levels = Levels {
		levels: Vec::with_capacity(total),
		num_levels: lhs.levels.num_levels.max(rhs.levels.num_levels),
	};
	levels
		.levels
		.extend_from_slice(&lhs.levels.levels[..lhs.levels.len().min(num_states)]);
	append_shifted_levels(&mut levels, num_states, &rhs.levels, rhs_num_states);
	Nft {
		aut: Nfa {
			delta,
			initial,
			final_,
		},
		levels,
	}
}

/// Nondeterministic union consuming both operands, reusing their transition storage.
#[must_use]
pub fn union_nondet_move(mut lhs: Nft, rhs: Nft) -> Nft {
	lhs.unite_nondet_with_move(rhs);
	lhs
}

fn union_state_count(lhs: usize, rhs: usize) -> usize {
	let total = lhs.checked_add(rhs).expect("too many states");
	assert!(State::try_from(total).is_ok(), "too many states");
	total
}

/// Whether the concatenation of `lhs` and `rhs` is the empty transducer.
fn concatenation_is_empty(lhs: &Nft, rhs: &Nft) -> bool {
	lhs.num_states() == 0
		|| rhs.num_states() == 0
		|| lhs.aut.initial.is_empty()
		|| lhs.aut.final_.is_empty()
		|| rhs.aut.initial.is_empty()
		|| rhs.aut.final_.is_empty()
}

/// Whether `nft` may have a run over `epsilon` from a state of level 0 back to level 0, over-approximated by
/// any path through states with an `epsilon` move (libmata's `may_have_epsilon_run`).
fn may_have_epsilon_run(nft: &Nft, epsilon: Symbol) -> bool {
	let num_states = nft.num_states();
	let mut visited = vec![false; num_states];
	let mut stack: Vec<State> = Vec::new();
	for state in 0..num_states as State {
		if nft.levels.get(state) != 0 {
			continue;
		}
		stack.push(state);
		while let Some(source) = stack.pop() {
			let Some(epsilon_move) = nft.aut.delta.state_post(source).find(epsilon) else {
				continue;
			};
			for &target in &epsilon_move.targets {
				if nft.levels.get(target) == 0 {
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

/// The concatenation of `lhs` and `rhs`: the states of `rhs` follow those of `lhs`, joined by a chain of
/// transitions over `epsilon` through every level if `use_epsilon`, else directly (libmata's
/// `mata::nft::algorithms::concatenate_eps` without state renamings).
#[must_use]
pub fn concatenate_eps(lhs: &Nft, rhs: &Nft, epsilon: Symbol, use_epsilon: bool) -> Nft {
	let num_levels = lhs.levels.num_levels;
	if concatenation_is_empty(lhs, rhs) {
		union_state_count(lhs.num_states(), rhs.num_states());
		return Nft::new(num_levels);
	}
	let lhs_num_states = lhs.num_states();
	let rhs_num_states = rhs.num_states();
	let result_num_states = union_state_count(lhs_num_states, rhs_num_states);
	let offset = lhs_num_states as State;

	let mut posts =
		Vec::with_capacity(result_num_states.max(lhs.aut.delta.num_states() + rhs_num_states));
	posts.extend_from_slice(lhs.aut.delta.posts());
	let mut delta = Delta::from_posts(posts);
	delta.grow_to(lhs_num_states);
	delta.append_shifted(&rhs.aut.delta, offset);
	let mut levels = levels_or_default(lhs.levels.clone(), lhs_num_states);
	append_shifted_levels(&mut levels, lhs_num_states, &rhs.levels, rhs_num_states);
	let result = Nft {
		aut: Nfa {
			delta,
			initial: lhs.aut.initial.clone(),
			final_: SparseSet::new(),
		},
		levels,
	};
	connect_nft_concatenation(
		result,
		Cow::Borrowed(&lhs.aut.final_),
		rhs,
		offset,
		result_num_states,
		epsilon,
		use_epsilon,
	)
}

/// Concatenates two consumed operands, with an optional epsilon chain on every connecting round.
#[must_use]
pub fn concatenate_eps_move(mut lhs: Nft, mut rhs: Nft, epsilon: Symbol, use_epsilon: bool) -> Nft {
	let lhs_states = lhs.num_states();
	let rhs_states = rhs.num_states();
	let total = union_state_count(lhs_states, rhs_states);
	if concatenation_is_empty(&lhs, &rhs) {
		return Nft::new(lhs.levels.num_levels);
	}
	let lhs_final = std::mem::take(&mut lhs.aut.final_);
	lhs.aut
		.delta
		.append_shifted_move(std::mem::take(&mut rhs.aut.delta), lhs_states as State);
	append_shifted_levels(&mut lhs.levels, lhs_states, &rhs.levels, rhs_states);
	connect_nft_concatenation(
		lhs,
		Cow::Owned(lhs_final),
		&rhs,
		lhs_states as State,
		total,
		epsilon,
		use_epsilon,
	)
}

fn connect_nft_concatenation(
	mut result: Nft,
	lhs_final: Cow<'_, SparseSet>,
	rhs: &Nft,
	offset: State,
	result_num_states: usize,
	epsilon: Symbol,
	use_epsilon: bool,
) -> Nft {
	let num_levels = result.levels.num_levels;
	result.add_state_at(result_num_states as State - 1);

	if !use_epsilon
		&& lhs_final.iter().all(|state| result.levels.get(state) == 0)
		&& rhs
			.aut
			.initial
			.iter()
			.all(|state| result.levels.get(offset + state) == 0)
		&& !may_have_epsilon_run(&result, epsilon)
	{
		result.aut.final_ = connect_concatenation(
			&mut result.aut.delta,
			&lhs_final,
			&rhs.aut.initial,
			&rhs.aut.final_,
			offset,
			result_num_states,
		);
		return result;
	}

	let mut shifted_rhs_initials: Vec<State> =
		rhs.aut.initial.iter().map(|state| offset + state).collect();
	shifted_rhs_initials.sort_unstable();
	let mut buffer = Vec::new();
	for lhs_final_state in lhs_final.iter() {
		let mut source = lhs_final_state;
		let mut level = result.levels.get(source);
		for _ in 1..num_levels {
			level = result.levels.next_level_after(level);
			let inner_state = result.add_state_with_level(level);
			result.aut.delta.add(source, epsilon, inner_state);
			source = inner_state;
		}
		add_targets(
			&mut result.aut.delta,
			source,
			epsilon,
			&shifted_rhs_initials,
			&mut buffer,
		);
	}

	// The final states keep the domain of the final states of lhs.
	let mut final_ = lhs_final.into_owned();
	final_.clear();
	for state in &rhs.aut.final_ {
		final_.insert(offset + state);
	}
	result.aut.final_ = final_;
	if !use_epsilon {
		result.remove_epsilon(epsilon);
	}
	result
}

/// The concatenation of `lhs` and `rhs` without epsilon transitions (libmata's `mata::nft::concatenate`).
#[must_use]
pub fn concatenate(lhs: &Nft, rhs: &Nft) -> Nft {
	concatenate_eps(lhs, rhs, EPSILON, false)
}

/// Concatenates the operands with optional epsilon connectors and returns their renamings, indexed by old state.
///
/// The left states keep their IDs and the right states follow them, even when the result is empty.
///
/// # Panics
///
/// If the combined state count does not fit in [`State`].
#[must_use]
pub fn concatenate_with_renamings(
	lhs: &Nft,
	rhs: &Nft,
	use_epsilon: bool,
) -> (Nft, Vec<State>, Vec<State>) {
	let result = concatenate_eps(lhs, rhs, EPSILON, use_epsilon);
	let offset = lhs.num_states() as State;
	let end = union_state_count(lhs.num_states(), rhs.num_states()) as State;
	(result, (0..offset).collect(), (offset..end).collect())
}

/// `aut` concatenated `power` times with itself by [`Nft::concatenate`], by squaring (libmata's
/// `mata::nft::concatenate_nth_power`); the empty-word transducer with the levels of `aut` for power 0.
#[must_use]
pub fn concatenate_nth_power(aut: &Nft, mut power: u32) -> Nft {
	let mut result = create_empty_string_nft(aut.levels.num_levels);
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

/// Adds the transitions from `source` over `symbol` to the sorted, unique `targets` (libmata's `Delta::add`
/// of a span).
fn add_targets(
	delta: &mut Delta,
	source: State,
	symbol: Symbol,
	targets: &[State],
	buffer: &mut Vec<State>,
) {
	let Some(&last) = targets.last() else {
		return;
	};
	delta.grow_to(source.max(last) as usize + 1);
	let post = delta.mutable_state_post(source);
	if post
		.last()
		.is_none_or(|symbol_post| symbol_post.symbol < symbol)
	{
		post.push(SymbolPost {
			symbol,
			targets: SmallStateSet::from_sorted(targets),
		});
		return;
	}
	match post.search(symbol) {
		Ok(index) => insert_sorted(&mut post[index].targets, targets, buffer),
		Err(index) => post.insert(
			index,
			SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(targets),
			},
		),
	}
}

/// Removes the transition `source --symbol--> target` if present, with its symbol post once it has no
/// target (libmata's `Delta::remove`).
fn remove_transition(delta: &mut Delta, source: State, symbol: Symbol, target: State) {
	let Some(post) = delta.posts_mut().get_mut(source as usize) else {
		return;
	};
	if post
		.last()
		.is_none_or(|symbol_post| symbol_post.symbol < symbol)
	{
		return;
	}
	if let Ok(index) = post.search(symbol)
		&& post[index].targets.remove(target)
		&& post[index].targets.is_empty()
	{
		post.remove(index);
	}
}

/// The targets of the epsilon transitions of `post` (libmata's `epsilon_targets`).
#[inline]
fn epsilon_targets(post: &StatePost) -> Option<&SmallStateSet> {
	post.last()
		.filter(|symbol_post| symbol_post.symbol == EPSILON)
		.map(|symbol_post| &symbol_post.targets)
}

/// Whether the epsilon transitions of `nft` form a cycle (libmata's `mata::nft::has_epsilon_cycle`).
#[must_use]
pub fn has_epsilon_cycle(nft: &Nft) -> bool {
	let posts = nft.aut.delta.posts();
	let mut epsilon_posts = posts.iter().enumerate().filter_map(|(source, post)| {
		epsilon_targets(post).map(|targets| (source as State, targets))
	});
	let Some(first) = epsilon_posts.next() else {
		return false;
	};
	let mut num_predecessors = vec![0u32; nft.num_states()];
	let mut peelable = Vec::new();
	let mut remaining = 0;
	for (source, targets) in std::iter::once(first).chain(epsilon_posts) {
		peelable.push(source);
		remaining += targets.len();
		for &target in targets {
			num_predecessors[target as usize] += 1;
		}
	}

	// Any edges left after peeling the sources with no predecessor must lie on or lead from a cycle.
	peelable.retain(|&source| num_predecessors[source as usize] == 0);
	while let Some(source) = peelable.pop() {
		if let Some(targets) = posts.get(source as usize).and_then(epsilon_targets) {
			remaining -= targets.len();
			for &target in targets {
				let count = &mut num_predecessors[target as usize];
				*count -= 1;
				if *count == 0 {
					peelable.push(target);
				}
			}
		}
	}
	remaining != 0
}

/// Drops the symbol posts without targets, then replaces the epsilon transitions by their closure, keeping
/// every state (libmata's `nfa::internal::remove_epsilon_preserving_states`).
fn remove_epsilon_preserving_states(delta: &mut Delta, final_: &mut SparseSet, epsilon: Symbol) {
	for post in delta.posts_mut() {
		if post
			.iter()
			.any(|symbol_post| symbol_post.targets.is_empty())
		{
			post.retain(|symbol_post| !symbol_post.targets.is_empty());
		}
	}
	write_epsilon_closures(delta, final_, epsilon);
}

/// Marks a state without an entry in the epsilon closure tables.
const NO_INDEX: State = State::MAX;

/// Sorted state sets stored only for the states that have one.
struct IndexedSets {
	sets: Vec<Vec<State>>,
	index: Vec<State>,
}

impl IndexedSets {
	fn new(num_states: usize) -> Self {
		IndexedSets {
			sets: Vec::new(),
			index: vec![NO_INDEX; num_states],
		}
	}

	fn get(&self, state: State) -> Option<usize> {
		let index = self.index[state as usize];
		(index != NO_INDEX).then_some(index as usize)
	}

	fn entry(&mut self, state: State) -> &mut Vec<State> {
		let index = &mut self.index[state as usize];
		if *index == NO_INDEX {
			*index = self.sets.len() as State;
			self.sets.push(Vec::new());
		}
		&mut self.sets[*index as usize]
	}
}

/// Inserts `state` into the sorted `set`.
fn insert_state(set: &mut Vec<State>, state: State) {
	if let Err(at) = set.binary_search(&state) {
		set.insert(at, state);
	}
}

/// Inserts the sorted `keys` into the sorted `set`, merging through `buffer`.
fn insert_states(set: &mut Vec<State>, keys: &[State], buffer: &mut Vec<State>) {
	let Some(&first) = keys.first() else {
		return;
	};
	if set.last().is_none_or(|&last| last < first) {
		set.extend_from_slice(keys);
		return;
	}
	buffer.clear();
	buffer.reserve(set.len() + keys.len());
	let (mut at_set, mut at_keys) = (0, 0);
	while at_set < set.len() && at_keys < keys.len() {
		let (left, right) = (set[at_set], keys[at_keys]);
		buffer.push(left.min(right));
		at_set += usize::from(left <= right);
		at_keys += usize::from(right <= left);
	}
	buffer.extend_from_slice(&set[at_set..]);
	buffer.extend_from_slice(&keys[at_keys..]);
	std::mem::swap(set, buffer);
}

/// The safe epsilon runs of `nft`, chained through their predecessor nodes, and the epsilon relation
/// between the level-0 states they join, forwards and backwards.
struct EpsilonRuns {
	/// (predecessor node, state); node 0 ends a run.
	nodes: Vec<(usize, State)>,
	/// The last nodes of the complete runs.
	safe: Vec<usize>,
	forward: IndexedSets,
	backward: IndexedSets,
}

impl EpsilonRuns {
	/// The runs over `epsilon` on every level from a state of level 0 back to level 0 whose inner states
	/// have one incoming and one outgoing transition (the first loop of libmata's
	/// `internal::remove_epsilon_consuming`).
	fn find(nft: &Nft, epsilon: Symbol) -> Self {
		let num_states = nft.num_states();
		let num_levels = nft.levels.num_levels;
		let delta = &nft.aut.delta;
		let mut in_degree = vec![0usize; num_states];
		for post in delta.posts() {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					in_degree[target as usize] += 1;
				}
			}
		}
		let mut runs = EpsilonRuns {
			nodes: vec![(0, 0)],
			safe: Vec::new(),
			forward: IndexedSets::new(num_states),
			backward: IndexedSets::new(num_states),
		};
		let mut current: Vec<usize> = Vec::new();
		let mut next: Vec<usize> = Vec::new();
		for state in 0..num_states as State {
			if nft.levels.get(state) != DEFAULT_LEVEL {
				continue;
			}
			runs.nodes.push((0, state));
			current.clear();
			current.push(runs.nodes.len() - 1);
			for level in 0..num_levels {
				next.clear();
				for &node in &current {
					let post = delta.state_post(runs.nodes[node].1);
					let Some(epsilon_move) = post.find(epsilon) else {
						continue;
					};
					if level != 0 && post.len() != 1 {
						continue;
					}
					let last_level = level == num_levels - 1;
					if !last_level && epsilon_move.targets.len() > 1 {
						continue;
					}
					for &target in &epsilon_move.targets {
						if last_level {
							runs.nodes.push((node, target));
							runs.safe.push(runs.nodes.len() - 1);
							insert_state(runs.forward.entry(state), target);
							insert_state(runs.backward.entry(target), state);
						} else if nft.levels.get(target) as usize == level + 1
							&& in_degree[target as usize] == 1
						{
							runs.nodes.push((node, target));
							next.push(runs.nodes.len() - 1);
						}
					}
				}
				if next.is_empty() {
					break;
				}
				std::mem::swap(&mut current, &mut next);
			}
		}
		runs
	}

	/// Closes the forward relation transitively (libmata's simplified Floyd-Warshall).
	fn close(&mut self, num_states: usize) {
		let mut buffer = Vec::new();
		for state in 0..num_states as State {
			let (Some(forward_index), Some(backward_index)) =
				(self.forward.get(state), self.backward.get(state))
			else {
				continue;
			};
			// Taken out and put back: the loops change only the sets of other states.
			let after = std::mem::take(&mut self.forward.sets[forward_index]);
			let before = std::mem::take(&mut self.backward.sets[backward_index]);
			for &before_state in &before {
				if before_state != state {
					let index = self.forward.get(before_state).expect("a source of a run");
					insert_states(&mut self.forward.sets[index], &after, &mut buffer);
				}
			}
			for &after_state in &after {
				if after_state != state {
					let index = self.backward.get(after_state).expect("a target of a run");
					insert_states(&mut self.backward.sets[index], &before, &mut buffer);
				}
			}
			self.forward.sets[forward_index] = after;
			self.backward.sets[backward_index] = before;
		}
	}
}

/// Adds the symbol posts of `from` to those of `to` (libmata's `Delta::add` of each symbol post).
fn add_post_of(delta: &mut Delta, from: State, to: State, buffer: &mut Vec<State>) {
	let posts = delta.posts_mut();
	let (from_post, to_post) = if from < to {
		let (head, tail) = posts.split_at_mut(to as usize);
		(&head[from as usize], &mut tail[0])
	} else {
		let (head, tail) = posts.split_at_mut(from as usize);
		(&tail[0], &mut head[to as usize])
	};
	for symbol_post in from_post.iter() {
		if symbol_post.targets.is_empty() {
			continue;
		}
		let symbol = symbol_post.symbol;
		if to_post.last().is_none_or(|last| last.symbol < symbol) {
			to_post.push(symbol_post.clone());
			continue;
		}
		match to_post.search(symbol) {
			Ok(index) => insert_sorted(&mut to_post[index].targets, &symbol_post.targets, buffer),
			Err(index) => to_post.insert(index, symbol_post.clone()),
		}
	}
}

impl Nft {
	/// Whether the transducer's relation is empty (libmata's `Nft::is_lang_empty`).
	#[must_use]
	pub fn is_lang_empty(&self) -> bool {
		self.aut.is_lang_empty()
	}

	/// A shortest accepting state path, or `None` when the relation is empty (libmata's optional run output of
	/// `Nft::is_lang_empty`).
	#[must_use]
	pub fn get_accepting_run(&self) -> Option<crate::Run> {
		self.aut.get_accepting_run()
	}

	/// Unites `nft` into `self`: its states placed after those of `self` (libmata's
	/// `Nft::unite_nondet_with`).
	pub fn unite_nondet_with(&mut self, nft: &Nft) {
		if self.aut.final_.is_empty() || self.aut.initial.is_empty() {
			self.clone_from(nft);
			return;
		}
		if nft.aut.final_.is_empty() || nft.aut.initial.is_empty() {
			return;
		}
		let num_states = self.num_states();
		let nft_num_states = nft.num_states();
		let total = union_state_count(num_states, nft_num_states);
		self.aut
			.delta
			.append_shifted(&nft.aut.delta, num_states as State);
		self.aut
			.final_
			.append_shifted(&nft.aut.final_, num_states as State, total);
		self.aut
			.initial
			.append_shifted(&nft.aut.initial, num_states as State, total);
		self.levels.num_levels = self.levels.num_levels.max(nft.levels.num_levels);
		append_shifted_levels(&mut self.levels, num_states, &nft.levels, nft_num_states);
	}

	/// Unites a consumed `nft` into `self`, reusing the right operand's transition posts.
	pub fn unite_nondet_with_move(&mut self, nft: Nft) {
		if self.aut.final_.is_empty() || self.aut.initial.is_empty() {
			*self = nft;
			return;
		}
		if nft.aut.final_.is_empty() || nft.aut.initial.is_empty() {
			return;
		}
		let num_states = self.num_states();
		let nft_num_states = nft.num_states();
		let total = union_state_count(num_states, nft_num_states);
		let offset = num_states as State;
		let additional_posts = total - self.aut.delta.num_states();
		self.aut.delta.posts_mut().reserve(additional_posts);
		self.aut.delta.append_shifted_move(nft.aut.delta, offset);
		self.aut
			.final_
			.append_shifted(&nft.aut.final_, offset, total);
		self.aut
			.initial
			.append_shifted(&nft.aut.initial, offset, total);
		self.levels.num_levels = self.levels.num_levels.max(nft.levels.num_levels);
		append_shifted_levels(&mut self.levels, num_states, &nft.levels, nft_num_states);
	}

	/// Concatenates `aut` to `self`, joining them directly without epsilon transitions (libmata's
	/// `Nft::concatenate`).
	pub fn concatenate(&mut self, aut: &Nft) {
		let num_states = self.num_states();
		let aut_num_states = aut.num_states();
		let total = union_state_count(num_states, aut_num_states);
		self.aut.delta.grow_to(num_states);
		self.aut
			.delta
			.append_shifted(&aut.aut.delta, num_states as State);
		append_shifted_levels(&mut self.levels, num_states, &aut.levels, aut_num_states);
		self.aut.final_ = connect_concatenation(
			&mut self.aut.delta,
			&self.aut.final_,
			&aut.aut.initial,
			&aut.aut.final_,
			num_states as State,
			total,
		);
	}

	/// Concatenates a consumed `aut` to `self` without copying its transition posts.
	pub fn concatenate_move(&mut self, aut: Nft) {
		let num_states = self.num_states();
		let aut_num_states = aut.num_states();
		let total = union_state_count(num_states, aut_num_states);
		self.aut
			.delta
			.append_shifted_move(aut.aut.delta, num_states as State);
		append_shifted_levels(&mut self.levels, num_states, &aut.levels, aut_num_states);
		self.aut.final_ = connect_concatenation(
			&mut self.aut.delta,
			&self.aut.final_,
			&aut.aut.initial,
			&aut.aut.final_,
			num_states as State,
			total,
		);
	}

	/// Appends a copy of `self` after `self`, as libmata's `Nft::concatenate` with itself as the operand.
	fn concatenate_with_itself(&mut self) {
		let num_states = self.num_states();
		union_state_count(num_states, num_states);
		let levels = &mut self.levels.levels;
		levels.resize(num_states, DEFAULT_LEVEL);
		levels.extend_from_within(..);
		self.aut.concatenate_with_itself();
	}

	/// Removes the transitions over `epsilon`: with one level by the epsilon closure as in an NFA, with
	/// more by the closure of the runs over `epsilon` on every level whose inner states have no other
	/// transition (libmata's `Nft::remove_epsilon`).
	pub fn remove_epsilon(&mut self, epsilon: Symbol) {
		let num_states = self.num_states();
		if self.levels.num_levels == 1 {
			self.aut.delta.grow_to(num_states);
			remove_epsilon_preserving_states(&mut self.aut.delta, &mut self.aut.final_, epsilon);
			return;
		}

		let mut runs = EpsilonRuns::find(self, epsilon);
		runs.close(num_states);

		self.aut.delta.grow_to(num_states);
		let mut run: Vec<State> = Vec::with_capacity(self.levels.num_levels + 1);
		for &last in &runs.safe {
			run.clear();
			let mut node = last;
			while node != 0 {
				run.push(runs.nodes[node].1);
				node = runs.nodes[node].0;
			}
			for pair in run.windows(2) {
				// Reversed: the run was collected from its end.
				remove_transition(&mut self.aut.delta, pair[1], epsilon, pair[0]);
			}
		}

		let mut buffer = Vec::new();
		for state in 0..num_states as State {
			let Some(index) = runs.forward.get(state) else {
				continue;
			};
			for &closure_state in &runs.forward.sets[index] {
				if closure_state == state {
					continue;
				}
				if self.aut.final_.contains(closure_state) {
					self.aut.final_.insert(state);
				}
				add_post_of(&mut self.aut.delta, closure_state, state, &mut buffer);
			}
		}
	}

	/// Adds the missing transitions over `symbols` (sorted, unique) from every state to the sink state of the
	/// next level, and returns whether a transition was missing (libmata's `Nft::make_complete`).
	///
	/// `sink_states` holds an existing state on each level, indexed by level, which is completed like any other
	/// state. With `None` or no states, new sink states are added, one per level, looping through the levels
	/// when a transition was missing.
	pub fn make_complete(&mut self, symbols: &[Symbol], sink_states: Option<&[State]>) -> bool {
		let num_states = self.num_states();
		if num_states == 0 {
			return false;
		}
		let num_levels = self.levels.num_levels;
		let sinks: Vec<State> = match sink_states {
			Some(sinks) if !sinks.is_empty() => sinks.to_vec(),
			_ => (0..num_levels as Level)
				.map(|level| self.add_state_with_level(level))
				.collect(),
		};
		debug_assert_eq!(
			sinks.len(),
			num_levels,
			"Nft::make_complete: sink_states size must be equal to num_of_levels."
		);
		debug_assert!(
			sinks.iter().enumerate().all(|(level, &sink)| {
				(sink as usize) < self.num_states() && self.levels.get(sink) as usize == level
			}),
			"Nft::make_complete: sink_states must have correct levels and exist in the NFT."
		);
		let next_level = |level: Level| {
			if num_levels == 1 {
				level
			} else {
				(level + 1) % num_levels as Level
			}
		};

		let mut transition_added = false;
		let mut completed: Vec<SymbolPost> = Vec::new();
		for state in 0..num_states as State {
			let post = self.aut.delta.state_post(state);
			let Some(first_missing) = first_missing(post, symbols) else {
				continue;
			};
			transition_added = true;
			let sink = sinks[next_level(self.levels.get(state)) as usize];
			let state_post = self.aut.delta.mutable_state_post(state);
			completed.clear();
			completed.reserve_exact(state_post.len() + symbols.len() - first_missing);
			let mut missing = symbols;
			for symbol_post in state_post.drain(..) {
				let end = missing.partition_point(|&symbol| symbol < symbol_post.symbol);
				let (gap, rest) = missing.split_at(end);
				completed.extend(gap.iter().map(|&symbol| SymbolPost::single(symbol, sink)));
				missing = if rest.first() == Some(&symbol_post.symbol) {
					&rest[1..]
				} else {
					rest
				};
				completed.push(symbol_post);
			}
			completed.extend(
				missing
					.iter()
					.map(|&symbol| SymbolPost::single(symbol, sink)),
			);
			std::mem::swap(&mut state_post.0, &mut completed);
		}

		if transition_added && num_states < self.num_states() {
			for level in 0..num_levels as Level {
				let target = sinks[next_level(level) as usize];
				let sink_post = self.aut.delta.mutable_state_post(sinks[level as usize]);
				debug_assert!(sink_post.is_empty());
				sink_post.reserve_exact(symbols.len());
				sink_post.extend(
					symbols
						.iter()
						.map(|&symbol| SymbolPost::single(symbol, target)),
				);
			}
		}
		transition_added
	}

	/// Whether every reachable state has a transition over every symbol of `symbols` (sorted, unique),
	/// [`DONT_CARE`] standing for every symbol except [`EPSILON`] (libmata's `Nft::is_complete`).
	///
	/// # Panics
	///
	/// When a reachable transition reads a symbol below [`DONT_CARE`] outside `symbols`.
	#[must_use]
	pub fn is_complete(&self, symbols: &[Symbol]) -> bool {
		let num_states = self.num_states();
		let mut worklist: VecDeque<State> = self.aut.initial.iter().collect();
		let mut processed = vec![false; num_states];
		for state in &self.aut.initial {
			processed[state as usize] = true;
		}
		let epsilon_is_in_alphabet = symbols.last() == Some(&EPSILON);

		while let Some(state) = worklist.pop_front() {
			let mut num_exact_symbols = 0;
			let mut has_dont_care = false;
			let mut has_epsilon = false;
			for symbol_post in self.aut.delta.state_post(state).iter() {
				let symbol = symbol_post.symbol;
				match symbol.cmp(&DONT_CARE) {
					Ordering::Less => {
						assert!(
							symbols.binary_search(&symbol).is_ok(),
							"is_complete: encountered a symbol that is not in the provided alphabet"
						);
						num_exact_symbols += 1;
					}
					Ordering::Equal => has_dont_care = true,
					Ordering::Greater => {
						has_epsilon = true;
						if epsilon_is_in_alphabet {
							num_exact_symbols += 1;
						}
					}
				}
				for &target in &symbol_post.targets {
					if !processed[target as usize] {
						processed[target as usize] = true;
						worklist.push_back(target);
					}
				}
			}
			if has_dont_care {
				if epsilon_is_in_alphabet && !has_epsilon {
					return false;
				}
			} else if num_exact_symbols != symbols.len() {
				return false;
			}
		}
		true
	}

	/// The transducer whose transitions out of the states on levels outside `levels_to_keep` (sorted) read
	/// `abstract_symbol` instead of any symbol except [`EPSILON`] (libmata's `Nft::get_one_letter_aut`).
	#[must_use]
	pub fn get_one_letter_aut(&self, levels_to_keep: &[Level], abstract_symbol: Symbol) -> Nft {
		let num_states = self.num_states();
		let mut result = Nft {
			aut: Nfa {
				delta: Delta::with_states(num_states),
				initial: self.aut.initial.clone(),
				final_: self.aut.final_.clone(),
			},
			levels: levels_or_default(self.levels.clone(), num_states),
		};
		let mut targets: Vec<State> = Vec::new();
		for (source, post) in self.aut.delta.posts().iter().enumerate() {
			let result_post = result.aut.delta.mutable_state_post(source as State);
			if levels_to_keep
				.binary_search(&self.levels.levels[source])
				.is_ok()
			{
				result_post.clone_from(post);
				continue;
			}
			targets.clear();
			let mut epsilon_post: Option<&SymbolPost> = None;
			for symbol_post in post.iter() {
				if symbol_post.symbol == EPSILON {
					epsilon_post = Some(symbol_post);
				} else {
					targets.extend_from_slice(&symbol_post.targets);
				}
			}
			targets.sort_unstable();
			targets.dedup();
			*result_post = one_letter_post(abstract_symbol, &targets, epsilon_post);
		}
		result
	}
}

/// The post of the one-letter abstraction: `abstract_symbol` to `targets` if any, and the epsilon post.
fn one_letter_post(
	abstract_symbol: Symbol,
	targets: &[State],
	epsilon_post: Option<&SymbolPost>,
) -> StatePost {
	let mut post = StatePost::new();
	if let Some(epsilon_post) = epsilon_post {
		post.push(epsilon_post.clone());
	}
	if !targets.is_empty() {
		match post.search(abstract_symbol) {
			Ok(_) => {}
			Err(index) => post.insert(
				index,
				SymbolPost {
					symbol: abstract_symbol,
					targets: SmallStateSet::from_sorted(targets),
				},
			),
		}
	}
	post
}

/// The index in `symbols` of the first symbol `post` has no transition over, if any.
fn first_missing(post: &StatePost, symbols: &[Symbol]) -> Option<usize> {
	let mut at_symbol = 0;
	let mut at_post = 0;
	while at_symbol < symbols.len() {
		while at_post < post.len() && post[at_post].symbol < symbols[at_symbol] {
			at_post += 1;
		}
		if at_post == post.len() || post[at_post].symbol != symbols[at_symbol] {
			return Some(at_symbol);
		}
		at_post += 1;
		at_symbol += 1;
	}
	None
}

#[cfg(test)]
mod tests {
	use super::*;

	fn epsilon_graph(edges: &[(State, State)]) -> Nft {
		let mut nft = Nft::with_states(4, 1);
		for &(source, target) in edges {
			nft.aut.delta.add(source, EPSILON, target);
		}
		nft
	}

	#[test]
	fn epsilon_cycle_is_found() {
		assert!(has_epsilon_cycle(&epsilon_graph(&[(0, 1), (1, 2), (2, 1)])));
		assert!(has_epsilon_cycle(&epsilon_graph(&[(3, 3)])));
	}

	#[test]
	fn acyclic_epsilon_graph_has_no_cycle() {
		assert!(!has_epsilon_cycle(&epsilon_graph(&[
			(0, 1),
			(1, 2),
			(2, 3)
		])));
		assert!(!has_epsilon_cycle(&epsilon_graph(&[
			(0, 1),
			(0, 2),
			(1, 3),
			(2, 3)
		])));
	}

	#[test]
	fn removes_whole_epsilon_round_but_keeps_a_shared_inner_state() {
		let mut aut = Nft::with_states(7, 2);
		for state in [1, 4, 6] {
			aut.levels.set(state, 1);
		}
		aut.aut.final_.insert(2);
		for (source, symbol, target) in [
			(0, EPSILON, 1),
			(1, EPSILON, 2),
			(2, 7, 6),
			(3, EPSILON, 4),
			(5, EPSILON, 4),
			(4, EPSILON, 2),
		] {
			aut.aut.delta.add(source, symbol, target);
		}
		aut.remove_epsilon(EPSILON);
		assert!(aut.aut.final_.contains(0));
		assert!(aut.aut.delta.contains(0, 7, 6));
		assert!(!aut.aut.delta.contains(0, EPSILON, 1));
		assert!(!aut.aut.delta.contains(1, EPSILON, 2));
		assert!(aut.aut.delta.contains(3, EPSILON, 4));
		assert!(aut.aut.delta.contains(5, EPSILON, 4));
		assert!(aut.aut.delta.contains(4, EPSILON, 2));
	}

	fn pair_round(read: Symbol, written: Symbol) -> Nft {
		let mut aut = Nft::with_states(3, 2);
		aut.levels.set(1, 1);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.aut.delta.add(0, read, 1);
		aut.aut.delta.add(1, written, 2);
		aut
	}

	#[test]
	fn nth_power_squares_the_base() {
		let aut = pair_round(1, 2);
		let power = concatenate_nth_power(&aut, 3);
		// libmata: the empty word, then aut, then aut concatenated with itself.
		let mut expected = crate::ops::nft_builder::create_empty_string_nft(2);
		expected.concatenate(&aut);
		let mut squared = aut.clone();
		squared.concatenate(&aut.clone());
		expected.concatenate(&squared);
		assert!(power.aut.is_identical(&expected.aut));
		assert_eq!(power.levels, expected.levels);
		assert_eq!(power.levels.len(), power.num_states());

		let words = |rounds| vec![vec![1; rounds], vec![2; rounds]];
		let accepts = |rounds| {
			crate::ops::nft_word::is_in_lang(&power, &words(rounds), crate::JumpMode::RepeatSymbol)
				.expect("one word per tape")
		};
		assert!(accepts(3));
		assert!(!accepts(2) && !accepts(4));

		let zero = concatenate_nth_power(&aut, 0);
		assert_eq!(zero.num_states(), 1);
		assert_eq!(zero.levels.num_levels, 2);
	}

	#[test]
	fn completion_into_given_sinks_adds_no_state() {
		let mut aut = pair_round(1, 2);
		aut.aut.delta.add(2, 1, 1);
		let mut given = aut.clone();
		assert!(given.make_complete(&[1, 2], Some(&[2, 1])));
		assert_eq!(given.num_states(), 3);
		// Every state, the sinks too, misses a symbol into the sink of the next level.
		assert!(given.aut.delta.contains(0, 2, 1));
		assert!(given.aut.delta.contains(1, 1, 2));
		assert!(given.aut.delta.contains(2, 2, 1));
		assert_eq!(given.aut.delta.num_transitions(), 6);

		assert!(aut.make_complete(&[1, 2], None));
		assert_eq!(aut.levels.levels, [0, 1, 0, 0, 1]);
		assert!(aut.aut.delta.contains(0, 2, 4) && aut.aut.delta.contains(1, 1, 3));
		assert!(aut.aut.delta.contains(3, 1, 4) && aut.aut.delta.contains(4, 2, 3));
	}

	#[test]
	fn consuming_binary_operations_shift_inline_and_heap_targets() {
		let lhs = pair_round(1, 2);
		let mut rhs = pair_round(3, 4);
		for written in 5..=6 {
			let inner = rhs.add_state_with_level(1);
			rhs.aut.add_transition(0, 3, inner);
			rhs.aut.add_transition(inner, written, 2);
		}
		let accepts = |aut: &Nft, input: &[Symbol], output: &[Symbol]| {
			crate::ops::nft_word::is_in_lang(
				aut,
				&[input.to_vec(), output.to_vec()],
				crate::JumpMode::RepeatSymbol,
			)
			.unwrap()
		};
		let union = union_nondet_move(lhs.clone(), rhs.clone());
		assert!(accepts(&union, &[1], &[2]));
		for symbol in 4..=6 {
			assert!(accepts(&union, &[3], &[symbol]));
		}
		assert!(!accepts(&union, &[3], &[2]));
		let result = concatenate_eps_move(lhs.clone(), rhs.clone(), EPSILON, false);
		let mut in_place = lhs;
		in_place.concatenate_move(rhs);
		for aut in [&result, &in_place] {
			for symbol in 4..=6 {
				assert!(accepts(aut, &[1, 3], &[2, symbol]));
			}
			assert!(!accepts(aut, &[3], &[6]));
		}
		assert!(concatenate_eps_move(result, Nft::new(2), EPSILON, true).is_lang_empty());
	}

	#[test]
	fn concatenation_renamings_describe_the_operands_before_connecting() {
		let lhs = pair_round(1, 2);
		let mut rhs = pair_round(3, 4);
		let (result, left, right) = concatenate_with_renamings(&lhs, &rhs, true);
		assert_eq!(left, [0, 1, 2]);
		assert_eq!(right, [3, 4, 5]);
		assert!(result.aut.delta.contains(left[2], EPSILON, 6));
		assert!(result.aut.delta.contains(6, EPSILON, right[0]));
		rhs.aut.final_.clear();
		let (result, left, right) = concatenate_with_renamings(&lhs, &rhs, false);
		assert_eq!(result.num_states(), 0);
		assert_eq!(left, [0, 1, 2]);
		assert_eq!(right, [3, 4, 5]);
	}
}
