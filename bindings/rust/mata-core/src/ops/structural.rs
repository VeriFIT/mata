//! Structural operations: trimming and the useful states (libmata's `AutomatonBase::trim`,
//! `get_useful_states`), the graph queries of `AutomatonBase` (`get_reachable_states`,
//! `get_terminating_states`, `distances_from_initial`, `tarjan_scc_discover`), also for NFTs, emptiness
//! (`Automaton::is_lang_empty`), reversal (`mata::nfa::revert`), the nondeterministic union
//! (`Nfa::unite_nondet_with`), concatenation (`algorithms::concatenate_eps`), epsilon removal
//! (`Nfa::remove_epsilon`), and completion and complementation of a DFA (`Nfa::make_complete`,
//! `Nfa::complement_deterministic`).

use std::borrow::Cow;
use std::cmp::Ordering;

use crate::sync_iter::SyncIter;
use crate::{
	Delta, EPSILON, Nfa, Nft, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost,
};

impl Nfa {
	/// The states reachable from the initial states, by state (libmata's `reachable_states_`).
	#[must_use]
	pub fn reachable_states(&self) -> Vec<bool> {
		let n = self.num_states();
		let mut reachable = vec![false; n];
		// Each state is pushed at most once, so the worklist never grows.
		let mut worklist: Vec<State> = Vec::with_capacity(n);
		for state in &self.initial {
			if (state as usize) < n {
				worklist.push(state);
				reachable[state as usize] = true;
			}
		}
		while let Some(state) = worklist.pop() {
			for symbol_post in self.delta.state_post(state).iter() {
				for &target in &symbol_post.targets {
					if !reachable[target as usize] {
						worklist.push(target);
						reachable[target as usize] = true;
					}
				}
			}
		}
		reachable
	}

	/// The states reachable from the initial states, ascending (libmata's `get_reachable_states`).
	#[must_use]
	pub fn get_reachable_states(&self) -> Vec<State> {
		self.reachable_states()
			.iter()
			.enumerate()
			.filter_map(|(state, &reachable)| reachable.then_some(state as State))
			.collect()
	}

	/// The states both reachable from an initial state and reaching a final state, by state (libmata's
	/// `get_useful_states`).
	#[must_use]
	pub fn get_useful_states(&self) -> Vec<bool> {
		self.useful_between(&self.initial, &self.final_)
	}

	fn useful_between(&self, initial: &SparseSet, final_: &SparseSet) -> Vec<bool> {
		let n = self.num_states();
		let posts = self.delta.posts();
		// Forward search, counting the in-degrees from reachable sources on the way: each reachable state is
		// expanded once, so its transitions are counted once, and the predecessor index needs no separate
		// counting pass. The result is a set, so the search order does not matter.
		let mut reachable = vec![false; n];
		let mut order: Vec<State> = Vec::with_capacity(n);
		let mut offsets = vec![0usize; n + 1];
		for state in initial {
			if (state as usize) < n && !reachable[state as usize] {
				reachable[state as usize] = true;
				order.push(state);
			}
		}
		let mut head = 0;
		while let Some(&state) = order.get(head) {
			head += 1;
			let Some(post) = posts.get(state as usize) else {
				continue;
			};
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					offsets[target as usize + 1] += 1;
					if !reachable[target as usize] {
						reachable[target as usize] = true;
						order.push(target);
					}
				}
			}
		}
		// Degrees into write cursors; filling advances each cursor to the end of its row.
		let mut total = 0;
		for offset in &mut offsets[1..] {
			let degree = *offset;
			*offset = total;
			total += degree;
		}
		let mut sources: Vec<State> = vec![0; total];
		for &source in &order {
			let Some(post) = posts.get(source as usize) else {
				continue;
			};
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					let cursor = &mut offsets[target as usize + 1];
					sources[*cursor] = source;
					*cursor += 1;
				}
			}
		}

		// Backward from the reachable final states.
		let mut terminating = vec![false; n];
		let mut worklist = order;
		worklist.clear();
		for state in final_ {
			if (state as usize) < n && reachable[state as usize] {
				terminating[state as usize] = true;
				worklist.push(state);
			}
		}
		while let Some(state) = worklist.pop() {
			let state = state as usize;
			for &predecessor in &sources[offsets[state]..offsets[state + 1]] {
				if !terminating[predecessor as usize] {
					terminating[predecessor as usize] = true;
					worklist.push(predecessor);
				}
			}
		}
		terminating
	}

	/// Removes the states that are not useful (see [`Nfa::get_useful_states`]), renumbering the others in
	/// ascending order (libmata's `Nfa::trim`).
	pub fn trim(&mut self) {
		let useful = self.get_useful_states();
		self.trim_useful(&useful);
	}

	/// Trims the NFA and returns each old state's new ID, or [`State::MAX`] for a removed state.
	pub fn trim_with_renaming(&mut self) -> Vec<State> {
		let useful = self.get_useful_states();
		self.trim_useful_impl::<true>(&useful)
	}

	/// Keeps only the states `useful` marks, renumbered in ascending order (libmata's `trim_impl`).
	///
	/// `useful` covers every state.
	pub fn trim_useful(&mut self, useful: &[bool]) {
		self.trim_useful_impl::<false>(useful);
	}

	pub(crate) fn trim_useful_impl<const RETURN_MAP: bool>(
		&mut self,
		useful: &[bool],
	) -> Vec<State> {
		// Nothing to remove: the renaming would be the identity, so the transitions are left as they are.
		if useful.iter().all(|&useful| useful) {
			return if RETURN_MAP {
				(0..useful.len() as State).collect()
			} else {
				Vec::new()
			};
		}
		let (renaming, _) = trim_renaming(useful);

		// libmata's `Delta::defragment`: the staying posts filtered and renamed in place, moved down.
		let mut source = 0;
		self.delta.posts_mut().retain_mut(|post| {
			let staying = useful[source];
			source += 1;
			if staying {
				defragment_in_place(post, useful, &renaming);
			}
			staying
		});

		let is_useful = |state: State| useful.get(state as usize).copied().unwrap_or(false);
		self.initial.retain(is_useful);
		self.final_.retain(is_useful);
		self.initial.rename(|state| renaming[state as usize]);
		self.final_.rename(|state| renaming[state as usize]);
		self.initial.truncate();
		self.final_.truncate();
		renaming
	}

	/// Copies the useful paths into a trimmed NFA, optionally replacing either endpoint set.
	/// The returned map uses [`State::MAX`] for removed states. Endpoints outside the NFA are ignored.
	#[must_use]
	pub fn trim_between(
		&self,
		initial: Option<&SparseSet>,
		final_: Option<&SparseSet>,
	) -> (Self, Vec<State>) {
		let initial = initial.unwrap_or(&self.initial);
		let final_ = final_.unwrap_or(&self.final_);
		let useful = self.useful_between(initial, final_);
		let (renaming, num_states) = trim_renaming(&useful);
		let state_map = |q: State| {
			renaming
				.get(q as usize)
				.copied()
				.filter(|&r| r != State::MAX)
		};
		let posts = self.delta.posts();
		let mut trimmed = Vec::with_capacity(num_states);
		for (q, &useful) in useful.iter().enumerate() {
			if !useful {
				continue;
			}
			let mut post = StatePost::new();
			if let Some(source) = posts.get(q) {
				for symbol_post in source.iter() {
					let mut targets = SmallStateSet::new();
					for &target in &symbol_post.targets {
						let renamed = renaming[target as usize];
						if renamed != State::MAX {
							targets.push_back(renamed);
						}
					}
					if !targets.is_empty() {
						post.push(SymbolPost {
							symbol: symbol_post.symbol,
							targets,
						});
					}
				}
			}
			trimmed.push(post);
		}
		let result = Self {
			delta: Delta::from_posts(trimmed),
			initial: initial.iter().filter_map(state_map).collect(),
			final_: final_.iter().filter_map(state_map).collect(),
		};
		(result, renaming)
	}

	/// Whether there is no cycle reachable from an initial state, regardless of finality or labels.
	#[must_use]
	pub fn is_acyclic(&self) -> bool {
		#[derive(Clone, Copy)]
		enum Visit {
			Unseen,
			Active,
			Done,
		}
		if self.initial.is_empty() || self.delta.is_empty() {
			return true;
		}
		let successors = |state| {
			self.delta
				.state_post(state)
				.iter()
				.flat_map(|post| post.targets.iter().copied())
		};
		let mut visited = vec![Visit::Unseen; self.num_states()];
		let mut stack = Vec::new();
		for initial in &self.initial {
			if !matches!(visited[initial as usize], Visit::Unseen) {
				continue;
			}
			visited[initial as usize] = Visit::Active;
			stack.push((initial, successors(initial)));
			while let Some((state, targets)) = stack.last_mut() {
				if let Some(target) = targets.next() {
					match visited[target as usize] {
						Visit::Active => return false,
						Visit::Unseen => {
							visited[target as usize] = Visit::Active;
							stack.push((target, successors(target)));
						}
						Visit::Done => {}
					}
				} else {
					visited[*state as usize] = Visit::Done;
					stack.pop();
				}
			}
		}
		true
	}

	/// Whether no final state is reachable (libmata's `Automaton::is_lang_empty` without a counterexample:
	/// `has_no_accepting_path`, a breadth-first search).
	#[must_use]
	pub fn is_lang_empty(&self) -> bool {
		let n = self.num_states();
		let mut worklist: Vec<State> = Vec::new();
		let mut visited = vec![false; n];
		for state in &self.initial {
			if (state as usize) < n && !visited[state as usize] {
				visited[state as usize] = true;
				worklist.push(state);
			}
		}
		let mut head = 0;
		while head < worklist.len() {
			let state = worklist[head];
			head += 1;
			if self.final_.contains(state) {
				return false;
			}
			for symbol_post in self.delta.state_post(state).iter() {
				for &target in &symbol_post.targets {
					if !visited[target as usize] {
						visited[target as usize] = true;
						worklist.push(target);
					}
				}
			}
		}
		true
	}

	/// Adds the states, transitions, initial and final states of `nfa`, shifted past the states of `self`
	/// (libmata's `Nfa::unite_nondet_with`).
	pub fn unite_nondet_with(&mut self, nfa: &Nfa) {
		if self.final_.is_empty() || self.initial.is_empty() {
			self.clone_from(nfa);
			return;
		}
		if nfa.final_.is_empty() || nfa.initial.is_empty() {
			return;
		}
		let offset = self.num_states();
		let total = union_state_count(offset, nfa.num_states());
		self.delta.append_shifted(&nfa.delta, offset as State);
		self.initial
			.append_shifted(&nfa.initial, offset as State, total);
		self.final_
			.append_shifted(&nfa.final_, offset as State, total);
	}

	/// Replaces the transitions over `epsilon` by their closure, keeping the states (libmata's
	/// `Nfa::remove_epsilon`).
	pub fn remove_epsilon(&mut self, epsilon: Symbol) {
		// The symbol posts that have no target are dropped.
		for post in self.delta.posts_mut() {
			if post
				.iter()
				.any(|symbol_post| symbol_post.targets.is_empty())
			{
				post.retain(|symbol_post| !symbol_post.targets.is_empty());
			}
		}
		write_epsilon_closures(&mut self.delta, &mut self.final_, epsilon);
		drop_unused_trailing_posts(&mut self.delta);
	}

	/// Adds the missing transitions over `symbols` (sorted, unique) to `sink`, by default a new state; returns
	/// whether one was missing (libmata's `Nfa::make_complete`).
	pub fn make_complete(&mut self, symbols: &[Symbol], sink: Option<State>) -> bool {
		if symbols.is_empty() {
			return false;
		}
		let mut transition_added = false;
		let num_states = self.num_states();
		let sink = sink.unwrap_or(num_states as State);
		// Scratch post for the merge, swapped with the state's own, so that its storage is reused.
		let mut completed: Vec<SymbolPost> = Vec::new();
		for state in 0..num_states as State {
			// Through the constant accessor: a complete state must not allocate the posts up to it.
			let post = self.delta.state_post(state);
			let mut at_symbol = 0;
			let mut at_post = 0;
			while at_symbol < symbols.len() {
				while at_post < post.len() && post[at_post].symbol < symbols[at_symbol] {
					at_post += 1;
				}
				if at_post == post.len() || post[at_post].symbol != symbols[at_symbol] {
					break;
				}
				at_post += 1;
				at_symbol += 1;
			}
			if at_symbol == symbols.len() {
				continue;
			}
			transition_added = true;
			let num_missing_at_most = symbols.len() - at_symbol;

			let state_post = self.delta.mutable_state_post(state);
			completed.clear();
			completed.reserve_exact(state_post.len() + num_missing_at_most);
			let mut symbols_it = symbols.iter().copied().peekable();
			for symbol_post in state_post.drain(..) {
				while let Some(symbol) = symbols_it.next_if(|&symbol| symbol < symbol_post.symbol) {
					completed.push(SymbolPost::single(symbol, sink));
				}
				symbols_it.next_if_eq(&symbol_post.symbol);
				completed.push(symbol_post);
			}
			completed.extend(symbols_it.map(|symbol| SymbolPost::single(symbol, sink)));
			std::mem::swap(&mut state_post.0, &mut completed);
		}

		if transition_added && num_states <= sink as usize {
			// The sink is beyond every allocated post, so its self-loops are appended in order.
			let sink_post = self.delta.mutable_state_post(sink);
			debug_assert!(sink_post.is_empty());
			sink_post.reserve_exact(symbols.len());
			sink_post.extend(
				symbols
					.iter()
					.map(|&symbol| SymbolPost::single(symbol, sink)),
			);
		}
		transition_added
	}

	/// Swaps the final and the non-final states (libmata's `Nfa::swap_final_nonfinal`).
	pub fn swap_final_nonfinal(&mut self) {
		let num_states = self.num_states();
		complement_sparse_set(&mut self.final_, num_states);
	}

	/// Complements a deterministic automaton over `symbols` (sorted, unique): completes it to `sink`, by
	/// default a new state, and swaps its final states (libmata's `Nfa::complement_deterministic`).
	pub fn complement_deterministic(&mut self, symbols: &[Symbol], sink: Option<State>) {
		let sink = sink.unwrap_or(self.num_states() as State);
		if self.initial.is_empty() {
			self.initial.insert(sink);
		}
		self.make_complete(symbols, Some(sink));
		self.swap_final_nonfinal();
	}
}

impl Delta {
	/// The reversed relation over at least `num_states` states (libmata's `Delta::reverted`), by a counting
	/// sort over the targets.
	#[must_use]
	pub fn reverted(&self, num_states: usize) -> Delta {
		let posts = self.posts();
		let mut num_reversed = num_states.max(posts.len());
		for post in posts {
			for symbol_post in post.iter() {
				if let Some(&last) = symbol_post.targets.last()
					&& num_reversed <= last as usize
				{
					num_reversed = last as usize + 1;
				}
			}
		}

		let mut offsets = vec![0usize; num_reversed + 1];
		for post in posts {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					offsets[target as usize + 1] += 1;
				}
			}
		}
		for target in 0..num_reversed {
			offsets[target + 1] += offsets[target];
		}

		// Encode (symbol, source) as one sort key. Scattering advances each offset to the end of its bucket.
		let mut edges = vec![0u64; offsets[num_reversed]];
		for (source, post) in posts.iter().enumerate() {
			for symbol_post in post.iter() {
				let edge = (u64::from(symbol_post.symbol) << State::BITS) | source as u64;
				for &target in &symbol_post.targets {
					let cursor = &mut offsets[target as usize];
					edges[*cursor] = edge;
					*cursor += 1;
				}
			}
		}

		let mut result: Vec<StatePost> = Vec::with_capacity(num_reversed);
		let mut begin = 0;
		for end in offsets.into_iter().take(num_reversed) {
			let slice = &mut edges[begin..end];
			begin = end;
			let mut state_post = StatePost::new();
			if let [edge] = slice {
				state_post.push(SymbolPost::single(
					(*edge >> State::BITS) as Symbol,
					*edge as State,
				));
				result.push(state_post);
				continue;
			}
			slice.sort_unstable();
			let num_unique = unique(slice);
			let slice = &slice[..num_unique];
			for run in slice.chunk_by(|lhs, rhs| lhs >> State::BITS == rhs >> State::BITS) {
				let mut targets = SmallStateSet::new();
				targets.reserve(run.len());
				for &edge in run {
					targets.push_back(edge as State);
				}
				state_post.push(SymbolPost {
					symbol: (run[0] >> State::BITS) as Symbol,
					targets,
				});
			}
			result.push(state_post);
		}
		Delta::from_posts(result)
	}

	/// Appends the posts of `other` with every state shifted by `offset`, at least the number of states of
	/// `self` (libmata's `Delta::append_shifted`).
	pub fn append_shifted(&mut self, other: &Delta, offset: State) {
		let posts = self.posts_mut();
		let num_states = posts.len().max(offset as usize) + other.num_states();
		posts.reserve_exact(num_states - posts.len());
		if posts.len() < offset as usize {
			posts.resize(offset as usize, StatePost::new());
		}
		posts.extend(other.posts().iter().map(|post| {
			StatePost(
				post.iter()
					.map(|entry| SymbolPost {
						symbol: entry.symbol,
						targets: entry.targets.shifted(offset),
					})
					.collect(),
			)
		}));
	}
}

/// Moves the distinct elements of the sorted `slice` to its front (`std::unique`); returns their number.
fn unique<T: Copy + PartialEq>(slice: &mut [T]) -> usize {
	if slice.is_empty() {
		return 0;
	}
	let mut write = 1;
	for read in 1..slice.len() {
		if slice[read] != slice[write - 1] {
			slice[write] = slice[read];
			write += 1;
		}
	}
	write
}

fn trim_renaming(useful: &[bool]) -> (Vec<State>, usize) {
	let mut renaming = vec![State::MAX; useful.len()];
	let mut next = 0;
	for (renamed, &keep) in renaming.iter_mut().zip(useful) {
		if keep {
			*renamed = next;
			next += 1;
		}
	}
	(renaming, next as usize)
}

/// Keeps in `post` the targets `staying` marks, renamed by `renaming`, in place, and drops the symbol posts
/// left without targets (libmata's `defragment_in_place`).
fn defragment_in_place(post: &mut StatePost, staying: &[bool], renaming: &[State]) {
	for symbol_post in post.iter_mut() {
		let targets = symbol_post.targets.as_mut_slice();
		let mut kept = 0;
		for read in 0..targets.len() {
			let target = targets[read];
			if staying[target as usize] {
				targets[kept] = renaming[target as usize];
				kept += 1;
			}
		}
		symbol_post.targets.truncate(kept);
	}
	post.retain(|symbol_post| !symbol_post.targets.is_empty());
}

/// Complements `set` with respect to the states below `domain_size` (libmata's `SparseSet::complement`).
fn complement_sparse_set(set: &mut SparseSet, domain_size: usize) {
	let old_domain_size = set.domain_size();
	for state in 0..domain_size as State {
		if set.contains(state) {
			set.remove(state);
		} else {
			set.insert(state);
		}
	}
	for state in domain_size..old_domain_size {
		set.remove(state as State);
	}
}

/// The reversed automaton (libmata's `mata::nfa::revert`).
#[must_use]
pub fn revert(aut: &Nfa) -> Nfa {
	Nfa {
		delta: aut.delta.reverted(aut.num_states()),
		initial: aut.final_.clone(),
		final_: aut.initial.clone(),
	}
}

/// The nondeterministic union: `rhs` placed after `lhs` (libmata's `mata::nfa::union_nondet`).
#[must_use]
pub fn union_nondet(lhs: &Nfa, rhs: &Nfa) -> Nfa {
	if lhs.initial.is_empty() || lhs.final_.is_empty() {
		return rhs.clone();
	}
	if rhs.initial.is_empty() || rhs.final_.is_empty() {
		return lhs.clone();
	}

	let offset = lhs.num_states();
	let total = union_state_count(offset, rhs.num_states());
	let mut posts = Vec::with_capacity(offset + rhs.delta.num_states());
	posts.extend_from_slice(lhs.delta.posts());
	let mut delta = Delta::from_posts(posts);
	delta.append_shifted(&rhs.delta, offset as State);

	let mut initial = SparseSet::new();
	initial.append_shifted(&lhs.initial, 0, total);
	initial.append_shifted(&rhs.initial, offset as State, total);
	let mut final_ = SparseSet::new();
	final_.append_shifted(&lhs.final_, 0, total);
	final_.append_shifted(&rhs.final_, offset as State, total);

	Nfa {
		delta,
		initial,
		final_,
	}
}

fn union_state_count(lhs: usize, rhs: usize) -> usize {
	let total = lhs.checked_add(rhs).expect("too many states for union");
	assert!(State::try_from(total).is_ok(), "too many states for union");
	total
}

// Epsilon removal.

/// Marks a state that is in no epsilon component.
const NO_COMPONENT: u32 = u32::MAX;

/// The index of the post of `epsilon` in `post` (libmata's `Delta::epsilon_symbol_posts`).
#[inline]
fn epsilon_index(post: &StatePost, epsilon: Symbol) -> Option<usize> {
	let last = post.last()?;
	// Nothing sorts above `EPSILON`, so its post can only be the last one.
	if epsilon == EPSILON {
		return (last.symbol == epsilon).then(|| post.len() - 1);
	}
	post.search(epsilon).ok()
}

/// The strongly connected components of the epsilon graph over the states with an epsilon post.
struct EpsilonComponents {
	/// The states grouped by component.
	members: Vec<State>,
	/// The end of each component in `members`.
	ends: Vec<usize>,
	/// The component of each state with an epsilon post, else `NO_COMPONENT`.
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

/// Tarjan's algorithm, iterative, over the states with an epsilon post; targets without one are singleton
/// components that need no work (libmata's `find_epsilon_components`).
fn find_epsilon_components(delta: &Delta, epsilon: Symbol) -> EpsilonComponents {
	const UNVISITED: u32 = u32::MAX;
	let num_states = delta.num_states();
	let epsilon_posts: Vec<Option<&SmallStateSet>> = delta
		.posts()
		.iter()
		.map(|post| epsilon_index(post, epsilon).map(|index| &post[index].targets))
		.collect();

	let mut components = EpsilonComponents {
		members: Vec::new(),
		ends: Vec::new(),
		component_of: vec![NO_COMPONENT; num_states],
	};
	let mut index = vec![UNVISITED; num_states];
	let mut low = vec![0u32; num_states];
	let mut stack: Vec<State> = Vec::new();
	// (state, next target)
	let mut frames: Vec<(State, usize)> = Vec::new();
	let mut next_index = 0u32;
	let mut visit = |state: State,
	                 index: &mut [u32],
	                 low: &mut [u32],
	                 stack: &mut Vec<State>,
	                 frames: &mut Vec<(State, usize)>| {
		index[state as usize] = next_index;
		low[state as usize] = next_index;
		next_index += 1;
		stack.push(state);
		frames.push((state, 0));
	};

	for root in 0..num_states {
		if epsilon_posts[root].is_none() || index[root] != UNVISITED {
			continue;
		}
		visit(root as State, &mut index, &mut low, &mut stack, &mut frames);

		while let Some(frame) = frames.last_mut() {
			let state = frame.0 as usize;
			let targets = epsilon_posts[state].expect("a frame has an epsilon post");
			if frame.1 < targets.len() {
				let target = targets[frame.1];
				frame.1 += 1;
				let target_index = target as usize;
				if target_index >= num_states || epsilon_posts[target_index].is_none() {
					continue;
				}
				if index[target_index] == UNVISITED {
					visit(target, &mut index, &mut low, &mut stack, &mut frames);
				} else if components.component_of[target_index] == NO_COMPONENT {
					low[state] = low[state].min(index[target_index]);
				}
				continue;
			}

			frames.pop();
			if let Some(&(parent, _)) = frames.last() {
				low[parent as usize] = low[parent as usize].min(low[state]);
			}
			if low[state] != index[state] {
				continue;
			}
			let component = components.len() as u32;
			loop {
				let member = stack.pop().expect("the state is on the stack");
				components.component_of[member as usize] = component;
				components.members.push(member);
				if member as usize == state {
					break;
				}
			}
			components.ends.push(components.members.len());
		}
	}
	components
}

/// A run of symbol posts: `posts[state][begin..end]` of the delta being rewritten.
type PostRange = (State, usize, usize);

/// The union of symbol-sorted runs of symbol posts (libmata's `PostUnion`).
#[derive(Default)]
struct PostUnion {
	/// Buffer for the union of two target sets.
	targets: Vec<State>,
}

impl PostUnion {
	/// The union of `ranges` in symbol order, without symbol posts that have no target.
	fn unite(&mut self, delta: &Delta, ranges: &[PostRange]) -> StatePost {
		let slice = |&(state, begin, end): &PostRange| &delta.posts()[state as usize][begin..end];
		let mut result = StatePost::new();
		let mut nonempty = ranges.iter().map(slice).filter(|range| !range.is_empty());
		let (Some(first), second) = (nonempty.next(), nonempty.next()) else {
			return result;
		};
		match second {
			None => append_nonempty(first, &mut result),
			Some(second) if nonempty.next().is_none() => self.merge_two(first, second, &mut result),
			Some(_) => {
				// The symbol posts of the same symbol are unified by synchronized iterators.
				let mut iter = SyncIter::new();
				for range in ranges {
					iter.push(slice(range));
				}
				while iter.advance() {
					let targets = iter.unify_targets();
					if !targets.is_empty() {
						result.push(SymbolPost {
							symbol: iter.symbol(),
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
		set_union(&lhs.targets, &rhs.targets, &mut self.targets);
		result.push(SymbolPost {
			symbol: lhs.symbol,
			targets: SmallStateSet::from_sorted(&self.targets),
		});
	}

	fn merge_two(&mut self, lhs: &[SymbolPost], rhs: &[SymbolPost], result: &mut StatePost) {
		result.reserve_exact(lhs.len() + rhs.len());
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

/// Appends the symbol posts of `range` that have a target.
fn append_nonempty(range: &[SymbolPost], result: &mut StatePost) {
	result.reserve(range.len());
	result.extend(
		range
			.iter()
			.filter(|symbol_post| !symbol_post.targets.is_empty())
			.cloned(),
	);
}

/// Writes the union of the sorted `lhs` and `rhs` to `out`.
fn set_union(lhs: &[State], rhs: &[State], out: &mut Vec<State>) {
	out.clear();
	out.reserve(lhs.len() + rhs.len());
	let (mut at_lhs, mut at_rhs) = (0, 0);
	while at_lhs < lhs.len() && at_rhs < rhs.len() {
		let (left, right) = (lhs[at_lhs], rhs[at_rhs]);
		out.push(left.min(right));
		at_lhs += usize::from(left <= right);
		at_rhs += usize::from(right <= left);
	}
	out.extend_from_slice(&lhs[at_lhs..]);
	out.extend_from_slice(&rhs[at_rhs..]);
}

/// Replaces the post of every state with an epsilon post by the non-epsilon posts of its epsilon closure,
/// and makes it final when its closure holds a final state (libmata's `write_epsilon_closures` with the
/// source and the result the same relation).
///
/// All states of a component of the epsilon graph have the same closure: the union of the posts of its
/// members and of the closure posts of its successors, which Tarjan's algorithm finishes first.
pub(crate) fn write_epsilon_closures(delta: &mut Delta, final_: &mut SparseSet, epsilon: Symbol) {
	let components = find_epsilon_components(delta, epsilon);
	let mut is_final = vec![false; components.len()];
	let mut merged_into = vec![NO_COMPONENT; delta.num_states()];
	let mut ranges: Vec<PostRange> = Vec::new();
	let mut post_union = PostUnion::default();

	for component in 0..components.len() {
		let this_component = component as u32;
		let members = components.members_of(component);
		let mut closure_is_final = false;
		ranges.clear();

		for &member in members {
			closure_is_final = closure_is_final || final_.contains(member);
			let post = delta.state_post(member);
			let epsilon_at = epsilon_index(post, epsilon).expect("a member has an epsilon post");
			ranges.push((member, 0, epsilon_at));
			ranges.push((member, epsilon_at + 1, post.len()));

			for &target in &post[epsilon_at].targets {
				if target as usize >= components.component_of.len() {
					// The target has no post, but its finality is part of the closure.
					closure_is_final = closure_is_final || final_.contains(target);
					continue;
				}
				let target_component = components.component_of[target as usize];
				if target_component == this_component {
					continue;
				}
				// A component is marked by its first member, which already holds the closure post.
				let in_component = target_component != NO_COMPONENT;
				let marked = if in_component {
					components.members_of(target_component as usize)[0]
				} else {
					target
				};
				if merged_into[marked as usize] == this_component {
					continue;
				}
				merged_into[marked as usize] = this_component;
				ranges.push((marked, 0, delta.state_post(marked).len()));
				closure_is_final = closure_is_final
					|| if in_component {
						is_final[target_component as usize]
					} else {
						final_.contains(target)
					};
			}
		}

		is_final[component] = closure_is_final;
		let closure_post = post_union.unite(delta, &ranges);
		// The last member takes the post, the others copy it.
		let (&last, others) = members.split_last().expect("a component has a member");
		for &member in others {
			*delta.mutable_state_post(member) = closure_post.clone();
		}
		*delta.mutable_state_post(last) = closure_post;
	}

	// Final states are added in increasing order.
	for (state, &component) in components.component_of.iter().enumerate() {
		if component != NO_COMPONENT && is_final[component as usize] {
			final_.insert(state as State);
		}
	}
}

/// One past the last state with a post or a state that is a target.
fn used_states(delta: &Delta) -> usize {
	let mut used = 0;
	for (state, post) in delta.posts().iter().enumerate() {
		if post.is_empty() {
			continue;
		}
		used = used.max(state + 1);
		for symbol_post in post.iter() {
			if let Some(&last) = symbol_post.targets.last() {
				used = used.max(last as usize + 1);
			}
		}
	}
	used
}

/// Drops the trailing posts after the last source or target state (libmata's `drop_unused_trailing_posts`
/// of epsilon removal).
fn drop_unused_trailing_posts(delta: &mut Delta) {
	if delta.posts().last().is_none_or(|post| !post.is_empty()) {
		return;
	}
	let used = used_states(delta);
	delta.posts_mut().truncate(used);
}

/// A copy of `aut` with `epsilon` transitions removed (libmata's free `remove_epsilon`).
#[must_use]
pub fn remove_epsilon(aut: &Nfa, epsilon: Symbol) -> Nfa {
	let mut result = aut.clone();
	result.remove_epsilon(epsilon);
	result
}

/// Whether `aut` has a post over [`EPSILON`], the largest symbol.
pub(super) fn contains_epsilon(aut: &Nfa) -> bool {
	aut.delta.posts().iter().any(|post| {
		post.last()
			.is_some_and(|symbol_post| symbol_post.symbol == EPSILON)
	})
}

/// The epsilon-free language view used by the bounded operations.
pub(super) fn without_epsilon(aut: &Nfa) -> Cow<'_, Nfa> {
	if contains_epsilon(aut) {
		Cow::Owned(remove_epsilon(aut, EPSILON))
	} else {
		Cow::Borrowed(aut)
	}
}

// Concatenation.

/// The concatenation of `lhs` and `rhs`, without epsilon transitions (libmata's `mata::nfa::concatenate`
/// with `use_epsilon` false).
#[must_use]
pub fn concatenate(lhs: &Nfa, rhs: &Nfa) -> Nfa {
	concatenate_eps(lhs, rhs, EPSILON, false)
}

/// The concatenation of `lhs` and `rhs` and the arithmetic maps from both operands' states to result states.
/// The maps describe the full shifted operands also when the concatenation is empty.
#[must_use]
pub fn concatenate_with_renamings(lhs: &Nfa, rhs: &Nfa) -> (Nfa, Vec<State>, Vec<State>) {
	concatenate_eps_with_renamings(lhs, rhs, EPSILON, false)
}

/// [`concatenate_eps`] with the maps from both operands' states to result states.
#[must_use]
pub fn concatenate_eps_with_renamings(
	lhs: &Nfa,
	rhs: &Nfa,
	epsilon: Symbol,
	use_epsilon: bool,
) -> (Nfa, Vec<State>, Vec<State>) {
	let lhs_num_states = lhs.num_states() as State;
	let rhs_num_states = rhs.num_states() as State;
	let result = concatenate_eps(lhs, rhs, epsilon, use_epsilon);
	let lhs_renaming = (0..lhs_num_states).collect();
	let rhs_renaming = (0..rhs_num_states)
		.map(|state| lhs_num_states + state)
		.collect();
	(result, lhs_renaming, rhs_renaming)
}

/// The concatenation of `lhs` and `rhs`: the states of `rhs` follow those of `lhs`, joined by transitions
/// over `epsilon` if `use_epsilon`, else by copies of the transitions from the initial states of `rhs`
/// (libmata's `algorithms::concatenate_eps` without state renamings).
#[must_use]
pub fn concatenate_eps(lhs: &Nfa, rhs: &Nfa, epsilon: Symbol, use_epsilon: bool) -> Nfa {
	let lhs_num_states = lhs.num_states();
	let rhs_num_states = rhs.num_states();
	if lhs_num_states == 0
		|| rhs_num_states == 0
		|| lhs.initial.is_empty()
		|| lhs.final_.is_empty()
		|| rhs.initial.is_empty()
		|| rhs.final_.is_empty()
	{
		return Nfa::new();
	}
	let result_num_states = lhs_num_states + rhs_num_states;
	let offset = lhs_num_states as State;

	let lhs_final = lhs.final_.clone();
	let mut result = Nfa {
		delta: lhs.delta.clone(),
		initial: lhs.initial.clone(),
		final_: SparseSet::new(),
	};
	result.delta.grow_to(lhs_num_states);
	result.delta.append_shifted(&rhs.delta, offset);
	result.delta.grow_to(result_num_states);

	if !use_epsilon
		&& !result
			.delta
			.posts()
			.iter()
			.any(|post| post.find(epsilon).is_some())
	{
		result.final_ = connect_concatenation(
			&mut result.delta,
			&lhs_final,
			&rhs.initial,
			&rhs.final_,
			offset,
			result_num_states,
		);
		drop_unused_trailing_state_posts(&mut result.delta);
		return result;
	}

	let mut shifted_rhs_initial: Vec<State> =
		rhs.initial.iter().map(|state| offset + state).collect();
	shifted_rhs_initial.sort_unstable();
	for lhs_final_state in &lhs_final {
		let targets = &mut result
			.delta
			.mutable_state_post(lhs_final_state)
			.find_or_insert(epsilon)
			.targets;
		for &target in &shifted_rhs_initial {
			targets.insert(target);
		}
	}
	for state in &rhs.final_ {
		result.final_.insert(offset + state);
	}
	if !use_epsilon {
		result.remove_epsilon(epsilon);
	}
	result
}

/// Joins the final states of the left automaton to the right one, whose states start at `offset` in
/// `delta`: each gets the transitions of the initial states of the right one. Returns the final states of
/// the concatenation (libmata's `internal::connect_concatenation`).
pub(crate) fn connect_concatenation(
	delta: &mut Delta,
	lhs_final: &SparseSet,
	rhs_initial: &SparseSet,
	rhs_final: &SparseSet,
	offset: State,
	num_states: usize,
) -> SparseSet {
	let mut result_final = SparseSet::new();
	result_final.reserve(num_states);
	for state in rhs_final {
		result_final.insert(offset + state);
	}

	let mut connector = StatePost::new();
	let mut rhs_initial_is_final = false;
	if rhs_initial.len() == 1 {
		let rhs_initial_state = rhs_initial.as_slice()[0];
		rhs_initial_is_final = rhs_final.contains(rhs_initial_state);
		connector = delta.state_post(offset + rhs_initial_state).clone();
	} else {
		let mut moves: Vec<(Symbol, State)> = Vec::new();
		for rhs_initial_state in rhs_initial {
			rhs_initial_is_final = rhs_initial_is_final || rhs_final.contains(rhs_initial_state);
			for symbol_post in delta.state_post(offset + rhs_initial_state).iter() {
				for &target in &symbol_post.targets {
					moves.push((symbol_post.symbol, target));
				}
			}
		}
		moves.sort_unstable();
		moves.dedup();
		for (symbol, target) in moves {
			if connector.last().is_none_or(|last| last.symbol != symbol) {
				connector.push(SymbolPost::new(symbol));
			}
			connector
				.last_mut()
				.expect("pushed above")
				.targets
				.push_back(target);
		}
	}

	let mut union_buffer: Vec<State> = Vec::new();
	for lhs_final_state in lhs_final {
		if rhs_initial_is_final {
			result_final.insert(lhs_final_state);
		}
		let post = delta.mutable_state_post(lhs_final_state);
		if post.is_empty() {
			post.clone_from(&connector);
			continue;
		}
		let mut merged: Vec<SymbolPost> = Vec::with_capacity(post.len() + connector.len());
		let mut lhs_it = std::mem::take(&mut post.0).into_iter().peekable();
		let mut connector_it = connector.iter().peekable();
		loop {
			match (lhs_it.peek(), connector_it.peek()) {
				(None, None) => break,
				(Some(_), None) => merged.push(lhs_it.next().expect("peeked")),
				(Some(left), Some(right)) if left.symbol < right.symbol => {
					merged.push(lhs_it.next().expect("peeked"));
				}
				(None, Some(_)) => merged.push(connector_it.next().expect("peeked").clone()),
				(Some(left), Some(right)) if right.symbol < left.symbol => {
					merged.push(connector_it.next().expect("peeked").clone());
				}
				(Some(_), Some(_)) => {
					let mut symbol_post = lhs_it.next().expect("peeked");
					let keys = &connector_it.next().expect("peeked").targets;
					insert_sorted(&mut symbol_post.targets, keys, &mut union_buffer);
					merged.push(symbol_post);
				}
			}
		}
		post.0 = merged;
	}
	result_final
}

/// Inserts the sorted, unique `keys` into `set` (libmata's `SmallOrdVector::insert` of a span), merging
/// through `buffer`.
pub(crate) fn insert_sorted(set: &mut SmallStateSet, keys: &[State], buffer: &mut Vec<State>) {
	let Some(&first) = keys.first() else {
		return;
	};
	if set.last().is_none_or(|&last| last < first) {
		set.extend_sorted(keys);
		return;
	}
	set_union(set, keys, buffer);
	if buffer.len() != set.len() {
		set.assign_sorted(buffer);
	}
}

/// Drops the symbol posts without targets, then the trailing posts after the last source or target state
/// (libmata's `drop_unused_trailing_state_posts` of concatenation).
fn drop_unused_trailing_state_posts(delta: &mut Delta) {
	for post in delta.posts_mut() {
		if post
			.iter()
			.any(|symbol_post| symbol_post.targets.is_empty())
		{
			post.retain(|symbol_post| !symbol_post.targets.is_empty());
		}
	}
	if delta.posts().last().is_none_or(|post| !post.is_empty()) {
		return;
	}
	let used = used_states(delta);
	if used < delta.num_states() {
		delta.posts_mut().truncate(used);
	}
}

/// The predecessor lists of the states below `num_states` as a CSR index: the predecessors of `q` are
/// `sources[offsets[q]..offsets[q + 1]]` (libmata's `build_predecessor_index`).
fn predecessor_index(aut: &Nfa, num_states: usize) -> (Vec<usize>, Vec<State>) {
	let posts = &aut.delta.posts()[..num_states.min(aut.delta.num_states())];
	let mut offsets = vec![0usize; num_states + 1];
	for post in posts {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				offsets[target as usize + 1] += 1;
			}
		}
	}
	// Degrees into write cursors; filling advances each cursor to the end of its row.
	let mut total = 0;
	for offset in &mut offsets[1..] {
		let degree = std::mem::replace(offset, total);
		total += degree;
	}
	let mut sources = vec![0 as State; total];
	for (source, post) in posts.iter().enumerate() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let cursor = &mut offsets[target as usize + 1];
				sources[*cursor] = source as State;
				*cursor += 1;
			}
		}
	}
	(offsets, sources)
}

/// Event handlers of [`Nfa::tarjan_scc_discover`], called in the order of libmata's
/// `internal::tarjan_scc_discover`. A handler returning `true` stops the traversal at once.
pub trait TarjanVisitor {
	/// `state` is reached for the first time; `true` stops before any of its successors is visited.
	fn state_discover(&mut self, _state: State) -> bool {
		false
	}

	/// The transition from `source` to `target` is visited: once per symbol and target, in the order of the
	/// state post.
	fn succ_state_discover(&mut self, _source: State, _target: State) {}

	/// `state` leaves the Tarjan stack with its closed SCC; the members leave from the top of the stack down.
	fn scc_state_discover(&mut self, _state: State) {}

	/// An SCC is closed, after [`TarjanVisitor::scc_state_discover`] for each member: `scc` holds its members
	/// bottom to top of the Tarjan stack (the reverse of the pop order), `remaining_stack` the stack below
	/// them, bottom to top. `true` stops the traversal.
	fn scc_discover(&mut self, _scc: &[State], _remaining_stack: &[State]) -> bool {
		false
	}
}

/// The handler of a closed SCC in [`TarjanCallbacks`]: the SCC in pop order and the remaining Tarjan stack.
pub type SccHandler<'a> = &'a mut dyn FnMut(&[State], &[State]) -> bool;

/// Optional event handlers with the interface of libmata's public `TarjanDiscoverCallback`, for
/// [`Nfa::tarjan_scc_discover_callbacks`]. Unlike [`TarjanVisitor::scc_discover`], `scc_discover` gets the SCC
/// in pop order, the top of the Tarjan stack first, as libmata's `AutomatonBase::tarjan_scc_discover`.
#[derive(Default)]
pub struct TarjanCallbacks<'a> {
	/// See [`TarjanVisitor::state_discover`].
	pub state_discover: Option<&'a mut dyn FnMut(State) -> bool>,
	/// See [`TarjanVisitor::scc_discover`]; the SCC comes in pop order.
	pub scc_discover: Option<SccHandler<'a>>,
	/// See [`TarjanVisitor::scc_state_discover`].
	pub scc_state_discover: Option<&'a mut dyn FnMut(State)>,
	/// See [`TarjanVisitor::succ_state_discover`].
	pub succ_state_discover: Option<&'a mut dyn FnMut(State, State)>,
}

impl std::fmt::Debug for TarjanCallbacks<'_> {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("TarjanCallbacks")
			.field("state_discover", &self.state_discover.is_some())
			.field("scc_discover", &self.scc_discover.is_some())
			.field("scc_state_discover", &self.scc_state_discover.is_some())
			.field("succ_state_discover", &self.succ_state_discover.is_some())
			.finish()
	}
}

/// [`TarjanCallbacks`] as a visitor, reversing each SCC into a reused buffer only when it is asked for.
struct PopOrder<'c, 'a> {
	callbacks: &'c mut TarjanCallbacks<'a>,
	scc: Vec<State>,
}

impl TarjanVisitor for PopOrder<'_, '_> {
	fn state_discover(&mut self, state: State) -> bool {
		self.callbacks
			.state_discover
			.as_mut()
			.is_some_and(|handler| handler(state))
	}

	fn succ_state_discover(&mut self, source: State, target: State) {
		if let Some(handler) = self.callbacks.succ_state_discover.as_mut() {
			handler(source, target);
		}
	}

	fn scc_state_discover(&mut self, state: State) {
		if let Some(handler) = self.callbacks.scc_state_discover.as_mut() {
			handler(state);
		}
	}

	fn scc_discover(&mut self, scc: &[State], remaining_stack: &[State]) -> bool {
		let Some(handler) = self.callbacks.scc_discover.as_mut() else {
			return false;
		};
		self.scc.clear();
		self.scc.extend(scc.iter().rev());
		handler(&self.scc, remaining_stack)
	}
}

/// The traversal state of one state of [`Nfa::tarjan_scc_discover`]: libmata's `TarjanNodeData`, with the
/// successor cursor as the position of the current target in the state post.
#[derive(Clone, Copy, Default)]
struct TarjanNode {
	index: State,
	lowlink: State,
	symbol_post: usize,
	target: usize,
	initialized: bool,
	on_stack: bool,
}

/// The first symbol post from `symbol_post` on with a target (libmata's `SuccessorCursor::seek`).
#[inline]
fn seek_targets(post: &[SymbolPost], mut symbol_post: usize) -> usize {
	while symbol_post < post.len() && post[symbol_post].targets.is_empty() {
		symbol_post += 1;
	}
	symbol_post
}

impl TarjanNode {
	/// Moves the cursor to the next target of `post`.
	#[inline]
	fn advance(&mut self, post: &[SymbolPost]) {
		self.target += 1;
		if self.target == post[self.symbol_post].targets.len() {
			self.symbol_post = seek_targets(post, self.symbol_post + 1);
			self.target = 0;
		}
	}
}

impl Nfa {
	/// The reachable states for which `filter` holds, ascending; `filter` is asked once for each reachable
	/// state, in ascending order (libmata's `get_reachable_states(filter)`).
	#[must_use]
	pub fn get_reachable_states_filtered(
		&self,
		mut filter: impl FnMut(State) -> bool,
	) -> Vec<State> {
		self.reachable_states()
			.iter()
			.enumerate()
			.filter_map(|(state, &reachable)| {
				(reachable && filter(state as State)).then_some(state as State)
			})
			.collect()
	}

	/// The states from which a final state is reachable, ascending (libmata's `get_terminating_states`: a
	/// backward search over predecessor lists).
	#[must_use]
	pub fn get_terminating_states(&self) -> Vec<State> {
		let num_states = self.num_states();
		let (offsets, sources) = predecessor_index(self, num_states);
		let mut terminating = vec![false; num_states];
		let mut worklist: Vec<State> = Vec::new();
		for state in &self.final_ {
			if (state as usize) < num_states {
				terminating[state as usize] = true;
				worklist.push(state);
			}
		}
		while let Some(state) = worklist.pop() {
			let state = state as usize;
			for &predecessor in &sources[offsets[state]..offsets[state + 1]] {
				if !terminating[predecessor as usize] {
					terminating[predecessor as usize] = true;
					worklist.push(predecessor);
				}
			}
		}
		terminating
			.iter()
			.enumerate()
			.filter_map(|(state, &terminating)| terminating.then_some(state as State))
			.collect()
	}

	/// The length of a shortest path from an initial state to each state, or `State::MAX`; one entry more
	/// than states (libmata's `distances_from_initial`).
	#[must_use]
	pub fn distances_from_initial(&self) -> Vec<State> {
		let num_states = self.num_states();
		let mut distances = vec![State::MAX; num_states + 1];
		// Each state enters the queue once: the first visit sets its distance.
		let mut queue: Vec<State> = Vec::with_capacity(num_states);
		for state in &self.initial {
			distances[state as usize] = 0;
			queue.push(state);
		}
		let mut head = 0;
		while let Some(&source) = queue.get(head) {
			head += 1;
			let distance = distances[source as usize] + 1;
			for symbol_post in self.delta.state_post(source).iter() {
				for &target in &symbol_post.targets {
					if distances[target as usize] == State::MAX {
						distances[target as usize] = distance;
						queue.push(target);
					}
				}
			}
		}
		distances
	}

	/// Tarjan's SCC discovery from `initial` (the initial states by default), reporting to `visitor` in
	/// libmata's order (`internal::tarjan_scc_discover`): an iterative depth-first search that starts at the
	/// last state of `initial` and visits the successors of a state in the order of its post. Only reached
	/// states are visited, so an SCC that `initial` does not reach is not reported.
	///
	/// # Panics
	///
	/// When a state of `initial` is not a state of the automaton.
	pub fn tarjan_scc_discover<V: TarjanVisitor + ?Sized>(
		&self,
		visitor: &mut V,
		initial: Option<&SparseSet>,
	) {
		let initial = initial.unwrap_or(&self.initial);
		let num_states = self.num_states();
		let posts = self.delta.posts();
		let post_of = |state: State| posts.get(state as usize).map_or(&[][..], |post| &post[..]);
		let mut nodes = vec![TarjanNode::default(); num_states];
		let mut program_stack: Vec<State> = Vec::with_capacity(num_states);
		let mut tarjan_stack: Vec<State> = Vec::with_capacity(num_states);
		let mut index: State = 0;
		program_stack.extend(initial.iter());

		while let Some(&state) = program_stack.last() {
			let post = post_of(state);
			let node = &mut nodes[state as usize];
			if node.initialized && !node.on_stack {
				program_stack.pop();
				continue;
			}
			if node.initialized {
				// Back from the depth-first call on the current successor.
				let successor = post[node.symbol_post].targets[node.target];
				let successor_lowlink = nodes[successor as usize].lowlink;
				let node = &mut nodes[state as usize];
				node.lowlink = node.lowlink.min(successor_lowlink);
				node.advance(post);
			} else {
				*node = TarjanNode {
					index,
					lowlink: index,
					symbol_post: seek_targets(post, 0),
					target: 0,
					initialized: true,
					on_stack: true,
				};
				index += 1;
				tarjan_stack.push(state);
				if visitor.state_discover(state) {
					return;
				}
			}

			let mut descended = false;
			loop {
				let node = nodes[state as usize];
				if node.symbol_post >= post.len() {
					break;
				}
				let successor = post[node.symbol_post].targets[node.target];
				visitor.succ_state_discover(state, successor);
				let successor_node = nodes[successor as usize];
				if !successor_node.initialized {
					program_stack.push(successor);
					descended = true;
					break;
				}
				let node = &mut nodes[state as usize];
				if successor_node.on_stack {
					node.lowlink = node.lowlink.min(successor_node.index);
				}
				node.advance(post);
			}
			if descended {
				continue;
			}

			let node = nodes[state as usize];
			if node.lowlink == node.index {
				// The SCC is the top of the stack down to `state`; searching from the top keeps it O(|SCC|).
				let bottom = tarjan_stack
					.iter()
					.rposition(|&member| member == state)
					.expect("an open state is on the Tarjan stack");
				for &member in tarjan_stack[bottom..].iter().rev() {
					nodes[member as usize].on_stack = false;
					visitor.scc_state_discover(member);
				}
				let (remaining_stack, scc) = tarjan_stack.split_at(bottom);
				if visitor.scc_discover(scc, remaining_stack) {
					return;
				}
				tarjan_stack.truncate(bottom);
			}
			program_stack.pop();
		}
	}

	/// [`Nfa::tarjan_scc_discover`] with libmata's public `AutomatonBase::tarjan_scc_discover` interface: unset
	/// handlers are skipped, and `scc_discover` gets the SCC in pop order.
	pub fn tarjan_scc_discover_callbacks(
		&self,
		callbacks: &mut TarjanCallbacks<'_>,
		initial: Option<&SparseSet>,
	) {
		self.tarjan_scc_discover(
			&mut PopOrder {
				callbacks,
				scc: Vec::new(),
			},
			initial,
		);
	}
}

/// The graph queries of an NFT read as an NFA over its transitions, across levels: libmata's `Nft` inherits
/// them from `AutomatonBase`.
impl Nft {
	/// See [`Nfa::get_reachable_states`].
	#[must_use]
	pub fn get_reachable_states(&self) -> Vec<State> {
		self.aut.get_reachable_states()
	}

	/// See [`Nfa::get_reachable_states_filtered`].
	#[must_use]
	pub fn get_reachable_states_filtered(&self, filter: impl FnMut(State) -> bool) -> Vec<State> {
		self.aut.get_reachable_states_filtered(filter)
	}

	/// See [`Nfa::get_terminating_states`].
	#[must_use]
	pub fn get_terminating_states(&self) -> Vec<State> {
		self.aut.get_terminating_states()
	}

	/// See [`Nfa::distances_from_initial`].
	#[must_use]
	pub fn distances_from_initial(&self) -> Vec<State> {
		self.aut.distances_from_initial()
	}

	/// See [`Nfa::distances_to_final`].
	#[must_use]
	pub fn distances_to_final(&self) -> Vec<State> {
		self.aut.distances_to_final()
	}

	/// See [`Nfa::tarjan_scc_discover`].
	pub fn tarjan_scc_discover<V: TarjanVisitor + ?Sized>(
		&self,
		visitor: &mut V,
		initial: Option<&SparseSet>,
	) {
		self.aut.tarjan_scc_discover(visitor, initial);
	}

	/// See [`Nfa::tarjan_scc_discover_callbacks`].
	pub fn tarjan_scc_discover_callbacks(
		&self,
		callbacks: &mut TarjanCallbacks<'_>,
		initial: Option<&SparseSet>,
	) {
		self.aut.tarjan_scc_discover_callbacks(callbacks, initial);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn nfa(
		num_states: usize,
		initial: &[State],
		final_: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nfa {
		let mut aut = Nfa::with_states(num_states);
		aut.initial = initial.iter().copied().collect();
		aut.final_ = final_.iter().copied().collect();
		for &(source, symbol, target) in transitions {
			aut.add_transition(source, symbol, target);
		}
		aut
	}

	#[test]
	fn acyclicity_ignores_unreachable_but_not_dead_cycles() {
		let mut aut = nfa(
			6,
			&[0, 3],
			&[3],
			&[
				(0, 1, 1),
				(0, 1, 2),
				(1, 2, 3),
				(2, 2, 3),
				(4, 1, 5),
				(5, 2, 4),
			],
		);
		assert!(aut.is_acyclic());
		aut.add_transition(0, 3, 4);
		assert!(!aut.is_acyclic());
		aut.initial.clear();
		assert!(aut.is_acyclic());
		aut.initial.insert(3);
		aut.add_transition(3, EPSILON, 3);
		assert!(!aut.is_acyclic());
	}

	#[test]
	fn trim_renumbers_useful_states() {
		// 0 -a-> 1 -b-> 2 (final), 0 -a-> 3 (dead end), 4 unreachable -> 2.
		let mut aut = nfa(5, &[0], &[2], &[(0, 0, 1), (1, 1, 2), (0, 0, 3), (4, 0, 2)]);
		aut.trim();
		assert_eq!(aut.num_states(), 3);
		assert!(aut.delta.contains(0, 0, 1) && aut.delta.contains(1, 1, 2));
		assert_eq!(aut.delta.num_transitions(), 2);
		assert_eq!(aut.final_.as_slice(), &[2]);
	}

	#[test]
	fn trim_renaming_maps_only_useful_states() {
		let mut aut = nfa(5, &[2], &[4], &[(2, 1, 4), (2, 2, 1), (0, 3, 4)]);
		assert_eq!(
			aut.trim_with_renaming(),
			vec![State::MAX, State::MAX, 0, State::MAX, 1]
		);
		assert!(aut.is_in_lang(&[1], false));
		assert!(!aut.is_in_lang(&[2], false));
		assert_eq!(aut.trim_with_renaming(), vec![0, 1]);
		assert_eq!(Nfa::new().trim_with_renaming(), [0; 0]);
	}

	#[test]
	fn trim_between_uses_custom_endpoints_without_changing_the_input() {
		let aut = nfa(5, &[0], &[3], &[(0, 1, 3), (2, 2, 4), (2, 3, 3)]);
		let initial = [2, 8].into_iter().collect();
		let final_ = [4].into_iter().collect();
		let (trimmed, map) = aut.trim_between(Some(&initial), Some(&final_));
		assert_eq!(map, [State::MAX, State::MAX, 0, State::MAX, 1]);
		assert!(trimmed.is_in_lang(&[2], false));
		assert!(!trimmed.is_in_lang(&[3], false));
		assert!(aut.is_in_lang(&[1], false));
		let (only_new_initial, _) = aut.trim_between(Some(&initial), None);
		assert!(only_new_initial.is_in_lang(&[3], false));
	}

	#[test]
	fn trim_of_empty_language_drops_everything() {
		let mut aut = nfa(3, &[0], &[], &[(0, 0, 1)]);
		aut.trim();
		assert_eq!(aut.num_states(), 0);
		assert!(aut.is_lang_empty());
		let mut empty = Nfa::new();
		empty.trim();
		assert_eq!(empty.num_states(), 0);
	}

	#[test]
	fn emptiness() {
		assert!(Nfa::new().is_lang_empty());
		assert!(nfa(2, &[], &[1], &[(0, 0, 1)]).is_lang_empty());
		assert!(!nfa(2, &[0], &[1], &[(0, 0, 1)]).is_lang_empty());
		assert!(!nfa(1, &[0], &[0], &[]).is_lang_empty());
	}

	#[test]
	fn revert_swaps_directions() {
		let aut = nfa(3, &[0], &[2], &[(0, 0, 1), (1, 1, 2), (0, 1, 2)]);
		let reverted = revert(&aut);
		assert!(reverted.delta.contains(1, 0, 0) && reverted.delta.contains(2, 1, 1));
		assert!(reverted.delta.contains(2, 1, 0));
		assert_eq!(reverted.initial.as_slice(), &[2]);
		assert_eq!(reverted.final_.as_slice(), &[0]);
	}

	#[test]
	fn epsilon_removal_closes_over_cycles() {
		// 0 -eps-> 1 -eps-> 0, 1 -a-> 2 (final), 2 -eps-> 3 (final through no post).
		let mut aut = nfa(
			4,
			&[0],
			&[3],
			&[(0, EPSILON, 1), (1, EPSILON, 0), (1, 0, 2), (2, EPSILON, 3)],
		);
		aut.remove_epsilon(EPSILON);
		assert!(aut.delta.contains(0, 0, 2) && aut.delta.contains(1, 0, 2));
		assert!(aut.final_.contains(2) && aut.final_.contains(3));
		assert!(!aut.delta.transitions().any(|t| t.symbol == EPSILON));
		// State 3 has no post and no incoming transition left: its post is dropped, its finality stays.
		assert_eq!(aut.delta.num_states(), 3);
		assert_eq!(aut.num_states(), 4);
	}

	#[test]
	fn concatenation_of_single_letters() {
		let a = nfa(2, &[0], &[1], &[(0, 0, 1)]);
		let b = nfa(2, &[0], &[1], &[(0, 1, 1)]);
		let ab = concatenate(&a, &b);
		assert!(ab.delta.contains(0, 0, 1) && ab.delta.contains(1, 1, 3));
		assert_eq!(ab.final_.as_slice(), &[3]);
		assert_eq!(concatenate(&a, &Nfa::new()).num_states(), 0);
	}

	#[test]
	fn concatenation_renamings_survive_an_empty_result() {
		let lhs = nfa(2, &[], &[1], &[]);
		let rhs = nfa(3, &[0], &[2], &[(0, 1, 2)]);
		let (result, lhs_map, rhs_map) = concatenate_with_renamings(&lhs, &rhs);
		assert_eq!(result.num_states(), 0);
		assert_eq!(lhs_map, [0, 1]);
		assert_eq!(rhs_map, [2, 3, 4]);
	}

	#[test]
	fn union_shifts_posts_past_states_without_transitions() {
		let mut lhs = nfa(2, &[1, 0], &[4], &[(0, 0, 1)]);
		let rhs = nfa(
			5,
			&[2, 0],
			&[4, 3],
			&[(0, 0, 2), (0, 0, 3), (0, 0, 4), (0, 1, 1), (2, EPSILON, 4)],
		);
		let result = union_nondet(&lhs, &rhs);
		assert_eq!(result.num_states(), 10);
		assert_eq!(result.initial.as_slice(), &[1, 0, 7, 5]);
		assert_eq!(result.final_.as_slice(), &[4, 9, 8]);
		let shifted = result.delta.state_post(5);
		assert_eq!(shifted[0].targets.as_slice(), &[7, 8, 9]);
		assert_eq!(shifted[1].targets.as_slice(), &[6]);
		assert!(result.delta.contains(7, EPSILON, 9));
		assert_eq!(result.delta.num_transitions(), 6);
		lhs.unite_nondet_with(&rhs);
		assert_eq!(crate::flat::encode(&lhs), crate::flat::encode(&result));
	}

	#[test]
	fn union_keeps_the_other_operand_when_a_boundary_is_empty() {
		let empty = nfa(2, &[], &[1], &[(0, 4, 1)]);
		let word = nfa(2, &[0], &[1], &[(0, 5, 1)]);
		for (lhs, rhs) in [(&empty, &word), (&word, &empty)] {
			assert_eq!(
				crate::flat::encode(&union_nondet(lhs, rhs)),
				crate::flat::encode(&word)
			);
		}
	}

	#[test]
	fn complement_of_empty_dfa_is_universal_sink() {
		let mut aut = Nfa::new();
		aut.complement_deterministic(&[0, 1], None);
		assert_eq!(aut.initial.as_slice(), &[0]);
		assert_eq!(aut.final_.as_slice(), &[0]);
		assert!(aut.delta.contains(0, 0, 0) && aut.delta.contains(0, 1, 0));
	}

	/// 0 -> 1 -> 2 -> 0 and 1 -> 3 -> 3, with 4 -> 0 unreachable and 5 isolated; 2 final.
	fn sccs() -> Nfa {
		nfa(
			6,
			&[0],
			&[2],
			&[
				(0, 1, 1),
				(1, 1, 2),
				(2, 1, 0),
				(1, 2, 3),
				(3, 1, 3),
				(4, 1, 0),
			],
		)
	}

	/// Every Tarjan event as text, stopping on the state or the SCC asked for.
	#[derive(Default)]
	struct Trace {
		events: Vec<String>,
		stop_at_state: Option<State>,
		stop_at_scc: Option<usize>,
		sccs: usize,
	}

	impl TarjanVisitor for Trace {
		fn state_discover(&mut self, state: State) -> bool {
			self.events.push(format!("D{state}"));
			self.stop_at_state == Some(state)
		}

		fn succ_state_discover(&mut self, source: State, target: State) {
			self.events.push(format!("S{source}>{target}"));
		}

		fn scc_state_discover(&mut self, state: State) {
			self.events.push(format!("P{state}"));
		}

		fn scc_discover(&mut self, scc: &[State], remaining_stack: &[State]) -> bool {
			self.events.push(format!("C{scc:?}{remaining_stack:?}"));
			self.sccs += 1;
			self.stop_at_scc == Some(self.sccs)
		}
	}

	#[test]
	fn tarjan_reports_events_in_libmata_order() {
		let aut = sccs();
		let mut trace = Trace::default();
		aut.tarjan_scc_discover(&mut trace, None);
		let full = [
			"D0",
			"S0>1",
			"D1",
			"S1>2",
			"D2",
			"S2>0",
			"S1>3",
			"D3",
			"S3>3",
			"P3",
			"C[3][0, 1, 2]",
			"P2",
			"P1",
			"P0",
			"C[0, 1, 2][]",
		];
		assert_eq!(trace.events, full);

		// A discovery returning true stops before the successors; an SCC returning true stops at once.
		let mut trace = Trace {
			stop_at_state: Some(3),
			..Trace::default()
		};
		aut.tarjan_scc_discover(&mut trace, None);
		assert_eq!(trace.events, full[..8]);
		let mut trace = Trace {
			stop_at_scc: Some(1),
			..Trace::default()
		};
		aut.tarjan_scc_discover(&mut trace, None);
		assert_eq!(trace.events, full[..11]);

		// The search starts at the last of the given states; already closed states are skipped.
		let mut trace = Trace::default();
		let from: SparseSet = [0, 4].into_iter().collect();
		aut.tarjan_scc_discover(&mut trace, Some(&from));
		let closed: Vec<&str> = trace
			.events
			.iter()
			.filter(|event| event.starts_with('C'))
			.map(String::as_str)
			.collect();
		assert_eq!(trace.events[0], "D4");
		assert_eq!(closed, ["C[3][4, 0, 1, 2]", "C[0, 1, 2][4]", "C[4][]"]);
	}

	#[test]
	fn tarjan_callbacks_pop_order_and_skipped_handlers() {
		let aut = sccs();
		let mut sccs = Vec::new();
		let mut on_scc = |scc: &[State], remaining: &[State]| {
			sccs.push((scc.to_vec(), remaining.to_vec()));
			false
		};
		let mut callbacks = TarjanCallbacks {
			scc_discover: Some(&mut on_scc),
			..TarjanCallbacks::default()
		};
		aut.tarjan_scc_discover_callbacks(&mut callbacks, None);
		assert_eq!(sccs, [(vec![3], vec![0, 1, 2]), (vec![2, 1, 0], vec![])]);
		let mut discovered = Vec::new();
		let mut on_state = |state: State| {
			discovered.push(state);
			state == 1
		};
		let mut callbacks = TarjanCallbacks {
			state_discover: Some(&mut on_state),
			..TarjanCallbacks::default()
		};
		aut.tarjan_scc_discover_callbacks(&mut callbacks, None);
		assert_eq!(discovered, [0, 1]);
	}

	#[test]
	fn reachability_termination_and_distances() {
		let aut = sccs();
		let mut asked = Vec::new();
		let odd = aut.get_reachable_states_filtered(|state| {
			asked.push(state);
			state % 2 == 1
		});
		assert_eq!(odd, [1, 3]);
		assert_eq!(asked, [0, 1, 2, 3]);
		assert_eq!(aut.get_reachable_states(), [0, 1, 2, 3]);
		assert_eq!(aut.get_terminating_states(), [0, 1, 2, 4]);
		let unreached = State::MAX;
		assert_eq!(
			aut.distances_from_initial(),
			[0, 1, 2, 2, unreached, unreached, unreached]
		);
		assert_eq!(
			aut.distances_to_final(),
			[2, 1, 0, unreached, 3, unreached, unreached]
		);
		let nft = Nft::from_nfa(aut.clone(), 1, 0);
		assert_eq!(nft.get_terminating_states(), aut.get_terminating_states());
		assert_eq!(nft.distances_from_initial(), aut.distances_from_initial());
	}
}
