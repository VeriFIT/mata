//! Operations on the levels of NFTs: inserting levels and inverting their order (libmata's
//! `mata::nft::insert_levels`, `insert_level` and `invert_levels` in `src/nft/operations.cc`).

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::delta::Transition;
use crate::nft::{DONT_CARE, InvalidLevels, JumpMode, Level, Levels, Nft};
use crate::ops::nft_structural::levels_or_default;
use crate::{Delta, EPSILON, Nfa, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost};

/// Marks a missing state.
const NO_STATE: State = State::MAX;

/// The relation of `num_states` states holding the sorted, deduplicated `transitions`, whose sources and
/// targets are below `num_states` (libmata's `Delta::add` of a vector into a relation without transitions,
/// or a `DeltaBuilder` fed in order).
fn delta_of_sorted(transitions: &[Transition], num_states: usize) -> Delta {
	let mut posts = vec![StatePost::new(); num_states];
	let mut at = 0;
	while at < transitions.len() {
		let source = transitions[at].source;
		let post = &mut posts[source as usize];
		while at < transitions.len() && transitions[at].source == source {
			let symbol = transitions[at].symbol;
			let begin = at;
			while at < transitions.len()
				&& transitions[at].source == source
				&& transitions[at].symbol == symbol
			{
				at += 1;
			}
			let mut targets = SmallStateSet::new();
			targets.reserve(at - begin);
			for (index, transition) in transitions[begin..at].iter().enumerate() {
				// Repeats are adjacent in sorted order.
				if index == 0 || transitions[begin + index - 1].target != transition.target {
					targets.push_back(transition.target);
				}
			}
			post.push(SymbolPost { symbol, targets });
		}
	}
	Delta::from_posts(posts)
}

/// Sorts `transitions` by source with a counting sort, then each source's by symbol and target, as libmata's
/// `Delta::add` of a vector into a relation without transitions.
fn sort_by_source(transitions: &[Transition], num_states: usize) -> Vec<Transition> {
	let mut bucket_ends = vec![0usize; num_states + 1];
	for transition in transitions {
		bucket_ends[transition.source as usize + 1] += 1;
	}
	for source in 0..num_states {
		bucket_ends[source + 1] += bucket_ends[source];
	}
	let mut sorted = vec![
		Transition {
			source: 0,
			symbol: 0,
			target: 0
		};
		transitions.len()
	];
	// Advance each start cursor to its bucket's end while scattering.
	for &transition in transitions {
		let cursor = &mut bucket_ends[transition.source as usize];
		sorted[*cursor] = transition;
		*cursor += 1;
	}
	let mut begin = 0;
	for end in bucket_ends.into_iter().take(num_states) {
		let bucket = &mut sorted[begin..end];
		if bucket.len() > 1 {
			bucket.sort_unstable_by_key(|transition| (transition.symbol, transition.target));
		}
		begin = end;
	}
	sorted
}

/// The new level of each old one under `new_levels_mask` (libmata's `updated_levels` of `insert_levels`).
fn updated_levels(num_levels: usize, new_levels_mask: &[bool]) -> Vec<Level> {
	let mut updated = vec![0; num_levels];
	let mut old_level = 0;
	let mut at = new_levels_mask
		.iter()
		.position(|&is_new| !is_new)
		.unwrap_or(new_levels_mask.len());
	let mut new_level = 0;
	if new_levels_mask[0] {
		old_level = 1;
		new_level = at as Level + 1;
		at += 1;
	}
	while at < new_levels_mask.len() {
		if !new_levels_mask[at] {
			updated[old_level] = new_level;
			old_level += 1;
		}
		at += 1;
		new_level += 1;
	}
	updated
}

/// The level of the next inner state after each level (libmata's `next_inner_levels` of `insert_levels`).
fn next_inner_levels(new_levels_mask: &[bool], jump_mode: JumpMode) -> Vec<Level> {
	let size = new_levels_mask.len();
	let mut next_inner = vec![0; size];
	let mut next_level = size as Level;
	for at in (0..size).rev() {
		next_inner[at] = next_level;
		if !new_levels_mask[at] {
			if jump_mode != JumpMode::AppendDontCares {
				next_inner[at] = at as Level + 1;
			}
			next_level = at as Level;
		}
	}
	next_inner
}

/// The construction of `insert_levels`: the result so far, its inner states per original source, and the
/// new transitions.
struct LevelInsertion<'a> {
	levels: Levels,
	num_states: usize,
	mask: &'a [bool],
	jump_mode: JumpMode,
	/// The inner state of each original source per inner level above it, or `NO_STATE`.
	inner_states: Vec<Vec<State>>,
	transitions: Vec<Transition>,
}

impl LevelInsertion<'_> {
	fn add_state(&mut self, level: Level) -> State {
		let state = self.num_states as State;
		self.levels.set(state, level);
		self.num_states += 1;
		state
	}

	/// The transition `source --symbol--> target`, over [`DONT_CARE`] on an inserted level (libmata's
	/// `create_transition`).
	fn add_transition(
		&mut self,
		source: State,
		symbol: Symbol,
		target: State,
		inserted: bool,
		old_done: bool,
	) {
		let keeps_symbol = if symbol == EPSILON {
			!inserted
		} else {
			!inserted && (self.jump_mode != JumpMode::AppendDontCares || !old_done)
		};
		self.transitions.push(Transition {
			source,
			symbol: if keeps_symbol { symbol } else { DONT_CARE },
			target,
		});
	}

	/// An inner state on `inner_level` for a transition from `source`, shared on inserted levels before the
	/// old level is read (libmata's `get_inner_state`).
	fn inner_state(
		&mut self,
		source: State,
		inner_level: Level,
		inserted: bool,
		old_done: bool,
	) -> State {
		if old_done || !inserted {
			return self.add_state(inner_level);
		}
		let index = (inner_level - self.levels.get(source) - 1) as usize;
		let states = &mut self.inner_states[source as usize];
		if states.len() <= index {
			states.resize((index + 1) * 2, NO_STATE);
		}
		if states[index] != NO_STATE {
			return states[index];
		}
		let inner = self.add_state(inner_level);
		self.inner_states[source as usize][index] = inner;
		inner
	}

	/// Splits `transition` into a path through the inserted levels.
	fn split(&mut self, transition: Transition, next_inner: &[Level]) {
		let mask = self.mask;
		let mut source = transition.source;
		let mut source_level = self.levels.get(source);
		let target_level = self.levels.get(transition.target);
		let stop_level = if target_level == 0 {
			mask.len() as Level - 1
		} else {
			target_level - 1
		};
		let mut old_done = false;
		let split_epsilon =
			self.jump_mode == JumpMode::AppendDontCares && transition.symbol == EPSILON;
		while source_level < stop_level {
			let inserted = mask[source_level as usize];
			let next = if split_epsilon && !inserted {
				source_level + 1
			} else {
				next_inner[source_level as usize]
			};
			if next > stop_level {
				break;
			}
			let inner = self.inner_state(transition.source, next, inserted, old_done);
			self.add_transition(source, transition.symbol, inner, inserted, old_done);
			if !inserted {
				old_done = true;
			}
			source = inner;
			source_level = next;
		}
		let inserted = mask[source_level as usize];
		self.add_transition(
			source,
			transition.symbol,
			transition.target,
			inserted,
			old_done,
		);
	}
}

/// `nft` with new levels where `new_levels_mask` holds, the old levels in order where it does not; every
/// transition is split through the new levels, which read [`DONT_CARE`] (libmata's
/// `mata::nft::insert_levels` without alphabets).
///
/// # Panics
///
/// When `new_levels_mask` is empty.
#[must_use]
pub fn insert_levels(nft: &Nft, new_levels_mask: &[bool], jump_mode: JumpMode) -> Nft {
	let num_levels = nft.levels.num_levels;
	if num_levels == new_levels_mask.len() {
		return nft.clone();
	}
	let updated = updated_levels(num_levels, new_levels_mask);
	let new_state_levels: Vec<Level> = nft
		.levels
		.levels
		.iter()
		.map(|&level| updated[level as usize])
		.collect();
	let next_inner = next_inner_levels(new_levels_mask, jump_mode);

	let num_states = nft.num_states();
	let levels = Levels {
		levels: new_state_levels,
		num_levels: new_levels_mask.len(),
	};
	let mut insertion = LevelInsertion {
		levels: levels_or_default(levels, num_states),
		num_states,
		mask: new_levels_mask,
		jump_mode,
		// Only level 0 can both be inserted and contain an original state.
		inner_states: if new_levels_mask[0] {
			vec![Vec::new(); num_states]
		} else {
			Vec::new()
		},
		transitions: Vec::with_capacity(nft.aut.delta.num_transitions()),
	};
	for transition in nft.aut.delta.transitions() {
		insertion.split(transition, &next_inner);
	}

	let LevelInsertion {
		levels,
		num_states,
		transitions,
		..
	} = insertion;
	let delta = if transitions.is_empty() {
		Delta::with_states(num_states)
	} else {
		let sorted = sort_by_source(&transitions, num_states);
		drop(transitions);
		delta_of_sorted(&sorted, num_states)
	};
	Nft {
		aut: Nfa {
			delta,
			initial: nft.aut.initial.clone(),
			final_: nft.aut.final_.clone(),
		},
		levels,
	}
}

/// `nft` with a new level `new_level`, and new levels up to it if it is beyond the last one (libmata's
/// `mata::nft::insert_level` without alphabets).
#[must_use]
pub fn insert_level(nft: &Nft, new_level: Level, jump_mode: JumpMode) -> Nft {
	let mut mask = vec![false; nft.levels.num_levels + 1];
	if (new_level as usize) < mask.len() {
		mask[new_level as usize] = true;
	} else {
		let last = mask.len() - 1;
		mask[last] = true;
		mask.resize(new_level as usize + 1, true);
	}
	insert_levels(nft, &mask, jump_mode)
}

/// The renaming of the level-0 states to 0, 1, …, and their number.
fn zero_renaming(aut: &Nft) -> (Vec<State>, usize) {
	let num_states = aut.num_states();
	let mut renaming = vec![NO_STATE; num_states];
	let mut num_zero = 0;
	for (state, renamed) in renaming.iter_mut().enumerate() {
		if aut.levels.levels[state] == 0 {
			*renamed = num_zero as State;
			num_zero += 1;
		}
	}
	(renaming, num_zero)
}

/// The renamed initial and final states.
fn renamed_ends(aut: &Nft, renaming: &[State]) -> (SparseSet, SparseSet) {
	let mut initial = SparseSet::new();
	for state in &aut.aut.initial {
		initial.insert(renaming[state as usize]);
	}
	let mut final_ = SparseSet::new();
	for state in &aut.aut.final_ {
		final_.insert(renaming[state as usize]);
	}
	(initial, final_)
}

/// The post of `(symbol, target)` pairs sorted by symbol, then target, without repeats.
fn post_of_pairs(pairs: &[(Symbol, State)]) -> StatePost {
	let mut post = StatePost::new();
	for &(symbol, target) in pairs {
		match post.last_mut() {
			Some(last) if last.symbol == symbol => {
				if last.targets.last() != Some(&target) {
					last.targets.push_back(target);
				}
			}
			_ => post.push(SymbolPost::single(symbol, target)),
		}
	}
	post
}

/// The moves (target, symbol) of every inner state `s`, sorted, in `moves[begin[s]..begin[s + 1]]`.
fn sorted_inner_moves(aut: &Nft) -> (Vec<(State, Symbol)>, Vec<usize>) {
	let num_states = aut.num_states();
	let delta = &aut.aut.delta;
	let mut moves: Vec<(State, Symbol)> = Vec::with_capacity(delta.num_transitions());
	let mut begin = vec![0usize; num_states + 1];
	for state in 0..num_states {
		begin[state] = moves.len();
		if aut.levels.levels[state] == 0 {
			continue;
		}
		for symbol_post in delta.state_post(state as State).iter() {
			for &target in &symbol_post.targets {
				moves.push((target, symbol_post.symbol));
			}
		}
		let own = &mut moves[begin[state]..];
		if own.len() > 1 {
			own.sort_unstable();
		}
	}
	begin[num_states] = moves.len();
	(moves, begin)
}

/// [`invert_levels`] of a transducer of two levels with jumps read by symbol: an inverted inner state per
/// (head, inner state, tail) context, numbered in the order (head, tail, inner state) (libmata's
/// `invert_two_levels`).
fn invert_two_levels(aut: &Nft) -> Nft {
	let num_states = aut.num_states();
	let (renaming, num_zero) = zero_renaming(aut);
	let (initial, final_) = renamed_ends(aut, &renaming);
	let levels = &aut.levels.levels;
	let delta = &aut.aut.delta;

	let (tail_moves, tail_moves_begin) = sorted_inner_moves(aut);

	// (symbols begin, symbols end, tail) of each inverted inner state.
	let mut contexts: Vec<(usize, usize, State)> = Vec::new();
	let mut head_symbols: Vec<Symbol> = Vec::new();
	let mut head_inner_moves: Vec<(State, Symbol)> = Vec::new();
	let mut head_contexts: Vec<(State, State)> = Vec::new();
	let mut head_post: Vec<(Symbol, State)> = Vec::new();
	let mut inner_symbols = vec![(0usize, 0usize); num_states];
	let mut posts: Vec<StatePost> = vec![StatePost::new(); num_zero];

	for head in 0..num_states {
		let post = delta.state_post(head as State);
		if levels[head] != 0 || post.is_empty() {
			continue;
		}
		head_post.clear();
		head_inner_moves.clear();
		head_contexts.clear();
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				if levels[target as usize] == 0 {
					head_post.push((symbol_post.symbol, renaming[target as usize]));
				} else {
					head_inner_moves.push((target, symbol_post.symbol));
				}
			}
		}
		if head_inner_moves.len() > 1 {
			head_inner_moves.sort_unstable();
		}
		let mut index = 0;
		while index < head_inner_moves.len() {
			let inner = head_inner_moves[index].0;
			let begin = head_symbols.len();
			while index < head_inner_moves.len() && head_inner_moves[index].0 == inner {
				head_symbols.push(head_inner_moves[index].1);
				index += 1;
			}
			inner_symbols[inner as usize] = (begin, head_symbols.len());
			let moves =
				&tail_moves[tail_moves_begin[inner as usize]..tail_moves_begin[inner as usize + 1]];
			for (at, &(tail, _)) in moves.iter().enumerate() {
				if at == 0 || moves[at - 1].0 != tail {
					head_contexts.push((tail, inner));
				}
			}
		}
		if head_contexts.len() > 1 {
			head_contexts.sort_unstable();
		}
		for &(tail, inner) in &head_contexts {
			// head -a-> inner -b-> tail becomes head -b-> inner' -a-> tail.
			let inverted_inner = (num_zero + contexts.len()) as State;
			let (begin, end) = inner_symbols[inner as usize];
			contexts.push((begin, end, renaming[tail as usize]));
			let moves =
				&tail_moves[tail_moves_begin[inner as usize]..tail_moves_begin[inner as usize + 1]];
			let first = moves.partition_point(|&(other, _)| other < tail);
			for &(_, symbol) in moves[first..]
				.iter()
				.take_while(|&&(other, _)| other == tail)
			{
				head_post.push((symbol, inverted_inner));
			}
		}
		if head_post.len() > 1 {
			head_post.sort_unstable();
		}
		posts[renaming[head] as usize] = post_of_pairs(&head_post);
	}
	posts.reserve_exact(contexts.len());
	for &(begin, end, tail) in &contexts {
		posts.push(StatePost(
			head_symbols[begin..end]
				.iter()
				.map(|&symbol| SymbolPost::single(symbol, tail))
				.collect(),
		));
	}

	let num_new_states = posts.len();
	let mut new_levels = vec![1; num_new_states];
	new_levels[..num_zero].fill(0);
	Nft {
		aut: Nfa {
			delta: Delta::from_posts(posts),
			initial,
			final_,
		},
		levels: Levels {
			levels: new_levels,
			num_levels: 2,
		},
	}
}

/// The states and transitions of the general inversion so far.
struct Inversion {
	num_levels: usize,
	append_dont_cares: bool,
	new_levels: Vec<Level>,
	transitions: Vec<Transition>,
	/// The auxiliary state of each (source, target, level) of a long jump under
	/// [`JumpMode::AppendDontCares`].
	auxiliary: HashMap<(State, State, Level), State>,
}

impl Inversion {
	fn add_state(&mut self, level: Level) -> State {
		self.new_levels.push(level);
		(self.new_levels.len() - 1) as State
	}

	/// Adds `source --symbol--> target`; under [`JumpMode::AppendDontCares`], a long jump goes through an
	/// auxiliary state on the level before the target that reads [`DONT_CARE`] first (libmata's
	/// `add_inverted_transition`).
	fn add_transition(&mut self, source: State, symbol: Symbol, target: State, is_long: bool) {
		if symbol == EPSILON || !self.append_dont_cares || !is_long {
			self.transitions.push(Transition {
				source,
				symbol,
				target,
			});
			return;
		}
		let num_levels = self.num_levels;
		let level =
			((self.new_levels[target as usize] as usize + num_levels - 1) % num_levels) as Level;
		let auxiliary = match self.auxiliary.entry((source, target, level)) {
			Entry::Occupied(entry) => *entry.get(),
			Entry::Vacant(entry) => {
				self.new_levels.push(level);
				let state = (self.new_levels.len() - 1) as State;
				entry.insert(state);
				self.transitions.push(Transition {
					source,
					symbol: DONT_CARE,
					target: state,
				});
				state
			}
		};
		self.transitions.push(Transition {
			source: auxiliary,
			symbol,
			target,
		});
	}
}

/// The moves of the inner states: for each state, those to inner states, then those to level-0 tails
/// sorted by the tail; and the inner predecessors of each state.
struct InnerMoves {
	moves: Vec<(State, Symbol)>,
	begin: Vec<usize>,
	tails_begin: Vec<usize>,
	predecessors: Vec<State>,
	predecessors_begin: Vec<usize>,
}

impl InnerMoves {
	fn new(aut: &Nft) -> Self {
		let num_states = aut.num_states();
		let levels = &aut.levels.levels;
		let mut moves: Vec<(State, Symbol)> = Vec::with_capacity(aut.aut.delta.num_transitions());
		let mut begin = vec![0usize; num_states + 1];
		let mut tails_begin = vec![0usize; num_states];
		let mut tail_moves: Vec<(State, Symbol)> = Vec::new();
		for state in 0..num_states {
			begin[state] = moves.len();
			tails_begin[state] = moves.len();
			if levels[state] == 0 {
				continue;
			}
			tail_moves.clear();
			for symbol_post in aut.aut.delta.state_post(state as State).iter() {
				for &target in &symbol_post.targets {
					if levels[target as usize] == 0 {
						tail_moves.push((target, symbol_post.symbol));
					} else {
						moves.push((target, symbol_post.symbol));
					}
				}
			}
			tails_begin[state] = moves.len();
			tail_moves.sort_unstable();
			moves.extend_from_slice(&tail_moves);
		}
		begin[num_states] = moves.len();

		let mut inner = InnerMoves {
			moves,
			begin,
			tails_begin,
			predecessors: Vec::new(),
			predecessors_begin: Vec::new(),
		};
		let mut predecessors_begin = vec![0usize; num_states + 1];
		for state in 0..num_states {
			for &(target, _) in inner.inner_moves_of(state) {
				predecessors_begin[target as usize + 1] += 1;
			}
		}
		inner.predecessors_begin = predecessors_begin;
		for state in 0..num_states {
			inner.predecessors_begin[state + 1] += inner.predecessors_begin[state];
		}
		let mut predecessors = vec![0; inner.predecessors_begin[num_states]];
		let mut next = inner.predecessors_begin[..num_states].to_vec();
		for state in 0..num_states {
			for &(target, _) in inner.inner_moves_of(state) {
				predecessors[next[target as usize]] = state as State;
				next[target as usize] += 1;
			}
		}
		inner.predecessors = predecessors;
		inner
	}

	fn inner_moves_of(&self, state: usize) -> &[(State, Symbol)] {
		&self.moves[self.begin[state]..self.tails_begin[state]]
	}

	fn all_tail_moves_of(&self, state: usize) -> &[(State, Symbol)] {
		&self.moves[self.tails_begin[state]..self.begin[state + 1]]
	}

	fn tail_moves_of(&self, state: usize, tail: State) -> &[(State, Symbol)] {
		let all = self.all_tail_moves_of(state);
		let first = all.partition_point(|&(other, _)| other < tail);
		let last = first + all[first..].partition_point(|&(other, _)| other == tail);
		&all[first..last]
	}

	fn predecessors_of(&self, state: State) -> &[State] {
		&self.predecessors
			[self.predecessors_begin[state as usize]..self.predecessors_begin[state as usize + 1]]
	}
}

/// The per-head scratch of the general inversion, with stamped visited marks.
struct HeadScratch {
	head_moves: Vec<(State, Symbol)>,
	head_moves_begin: Vec<usize>,
	head_stamp: Vec<usize>,
	forward_stamp: Vec<usize>,
	context_stamp: Vec<usize>,
	context_state: Vec<State>,
	forward_mark: usize,
	context_mark: usize,
	worklist: Vec<State>,
	context_inner: Vec<State>,
	tail_entries: Vec<(State, State)>,
}

impl HeadScratch {
	fn new(num_states: usize) -> Self {
		HeadScratch {
			head_moves: Vec::new(),
			head_moves_begin: vec![0; num_states],
			head_stamp: vec![0; num_states],
			forward_stamp: vec![0; num_states],
			context_stamp: vec![0; num_states],
			context_state: vec![NO_STATE; num_states],
			forward_mark: 0,
			context_mark: 0,
			worklist: Vec::new(),
			context_inner: Vec::new(),
			tail_entries: Vec::new(),
		}
	}

	/// The inner states reachable from `head`, the head's moves to them, and the tails they reach.
	fn forward(&mut self, aut: &Nft, inner: &InnerMoves, head: State) {
		let levels = &aut.levels.levels;
		self.forward_mark += 1;
		let mark = self.forward_mark;
		self.tail_entries.clear();
		self.worklist.clear();
		self.head_moves.clear();
		for symbol_post in aut.aut.delta.state_post(head).iter() {
			for &target in &symbol_post.targets {
				if levels[target as usize] == 0 {
					continue;
				}
				self.head_moves.push((target, symbol_post.symbol));
				if self.forward_stamp[target as usize] != mark {
					self.forward_stamp[target as usize] = mark;
					self.worklist.push(target);
				}
			}
		}
		self.head_moves.sort_unstable();
		for (index, &(target, _)) in self.head_moves.iter().enumerate() {
			if self.head_stamp[target as usize] != mark {
				self.head_stamp[target as usize] = mark;
				self.head_moves_begin[target as usize] = index;
			}
		}
		while let Some(state) = self.worklist.pop() {
			for &(target, _) in inner.inner_moves_of(state as usize) {
				if self.forward_stamp[target as usize] != mark {
					self.forward_stamp[target as usize] = mark;
					self.worklist.push(target);
				}
			}
			let tails = inner.all_tail_moves_of(state as usize);
			for (index, &(tail, _)) in tails.iter().enumerate() {
				if index == 0 || tails[index - 1].0 != tail {
					self.tail_entries.push((tail, state));
				}
			}
		}
		self.tail_entries.sort_unstable();
	}

	/// The inner states on a path from the head to the tail of the entries `tail_entries[begin..end]`.
	fn context(&mut self, inner: &InnerMoves, begin: usize, end: usize) {
		self.context_mark += 1;
		let mark = self.context_mark;
		self.context_inner.clear();
		self.worklist.clear();
		for &(_, state) in &self.tail_entries[begin..end] {
			self.context_stamp[state as usize] = mark;
			self.context_inner.push(state);
			self.worklist.push(state);
		}
		while let Some(state) = self.worklist.pop() {
			for &predecessor in inner.predecessors_of(state) {
				let predecessor_index = predecessor as usize;
				if self.forward_stamp[predecessor_index] == self.forward_mark
					&& self.context_stamp[predecessor_index] != mark
				{
					self.context_stamp[predecessor_index] = mark;
					self.context_inner.push(predecessor);
					self.worklist.push(predecessor);
				}
			}
		}
	}
}

/// Emits the inverted context of the head `head` and the tail `tail`, whose inner states are in
/// `scratch.context_inner`.
fn invert_context(
	aut: &Nft,
	inner: &InnerMoves,
	scratch: &mut HeadScratch,
	inversion: &mut Inversion,
	renaming: &[State],
	(head, tail): (State, State),
) {
	let levels = &aut.levels.levels;
	let num_levels = inversion.num_levels;
	for &state in &scratch.context_inner {
		scratch.context_state[state as usize] =
			inversion.add_state((num_levels - levels[state as usize] as usize) as Level);
	}
	let renamed_head = renaming[head as usize];
	let renamed_tail = renaming[tail as usize];
	for &state in &scratch.context_inner {
		let level = levels[state as usize] as usize;
		let inverted = scratch.context_state[state as usize];
		for &(_, symbol) in inner.tail_moves_of(state as usize, tail) {
			// s -a-> tail becomes head -a-> s'.
			inversion.add_transition(renamed_head, symbol, inverted, num_levels - level > 1);
		}
		for &(target, symbol) in inner.inner_moves_of(state as usize) {
			if scratch.context_stamp[target as usize] != scratch.context_mark {
				continue;
			}
			// u -a-> v between inner states becomes v' -a-> u'.
			let is_long = levels[target as usize] as usize - level > 1;
			inversion.add_transition(
				scratch.context_state[target as usize],
				symbol,
				inverted,
				is_long,
			);
		}
		if scratch.head_stamp[state as usize] != scratch.forward_mark {
			continue;
		}
		let head_moves = &scratch.head_moves[scratch.head_moves_begin[state as usize]..];
		for &(_, symbol) in head_moves
			.iter()
			.take_while(|&&(target, _)| target == state)
		{
			// head -a-> s becomes s' -a-> tail.
			inversion.add_transition(inverted, symbol, renamed_tail, level > 1);
		}
	}
}

/// The relation of the inverted transitions: each source's in `transitions[range]`, sorted.
fn inverted_delta(
	transitions: &[Transition],
	source_ranges: &[(usize, usize)],
	num_states: usize,
) -> Delta {
	let mut posts = vec![StatePost::new(); num_states];
	for (source, &(begin, end)) in source_ranges.iter().enumerate() {
		if begin == end {
			continue;
		}
		let post = &mut posts[source];
		for (index, transition) in transitions[begin..end].iter().enumerate() {
			// A shared auxiliary state repeats its DONT_CARE move.
			if index > 0 && transitions[begin + index - 1] == *transition {
				continue;
			}
			match post.last_mut() {
				Some(last) if last.symbol == transition.symbol => {
					last.targets.push_back(transition.target);
				}
				_ => post.push(SymbolPost::single(transition.symbol, transition.target)),
			}
		}
	}
	Delta::from_posts(posts)
}

/// `aut` with the order of its levels inverted: every segment between two level-0 states is read
/// backwards (libmata's `mata::nft::invert_levels` without alphabets).
///
/// # Errors
///
/// When the levels of `aut` break libmata's invariants.
pub fn invert_levels(aut: &Nft, jump_mode: JumpMode) -> Result<Nft, InvalidLevels> {
	aut.validate_levels("invert_levels")?;
	let num_levels = aut.levels.num_levels;
	if num_levels == 2 && jump_mode != JumpMode::AppendDontCares {
		return Ok(invert_two_levels(aut));
	}
	let num_states = aut.num_states();
	let levels = &aut.levels.levels;
	let (renaming, num_zero) = zero_renaming(aut);
	let (initial, final_) = renamed_ends(aut, &renaming);

	let mut new_levels = vec![0; num_zero];
	new_levels.reserve(num_states);
	let mut inversion = Inversion {
		num_levels,
		append_dont_cares: jump_mode == JumpMode::AppendDontCares,
		new_levels,
		transitions: Vec::with_capacity(aut.aut.delta.num_transitions()),
		auxiliary: HashMap::new(),
	};
	let inner = InnerMoves::new(aut);
	let mut scratch = HeadScratch::new(num_states);
	let mut source_ranges: Vec<(usize, usize)> = Vec::new();

	for head in 0..num_states as State {
		if levels[head as usize] != 0 {
			continue;
		}
		let head_begin = inversion.transitions.len();
		// A level-0 successor closes a segment on its own.
		for symbol_post in aut.aut.delta.state_post(head).iter() {
			for &target in &symbol_post.targets {
				if levels[target as usize] == 0 {
					inversion.add_transition(
						renaming[head as usize],
						symbol_post.symbol,
						renaming[target as usize],
						num_levels > 1,
					);
				}
			}
		}

		scratch.forward(aut, &inner, head);
		let mut entry = 0;
		while entry < scratch.tail_entries.len() {
			let tail = scratch.tail_entries[entry].0;
			let begin = entry;
			while entry < scratch.tail_entries.len() && scratch.tail_entries[entry].0 == tail {
				entry += 1;
			}
			scratch.context(&inner, begin, entry);
			invert_context(
				aut,
				&inner,
				&mut scratch,
				&mut inversion,
				&renaming,
				(head, tail),
			);
		}

		// The transitions of each source are all emitted while its head is read.
		let head_transitions = &mut inversion.transitions[head_begin..];
		head_transitions.sort_unstable();
		source_ranges.resize(inversion.new_levels.len(), (0, 0));
		let mut index = head_begin;
		while index < inversion.transitions.len() {
			let source = inversion.transitions[index].source;
			let begin = index;
			while index < inversion.transitions.len()
				&& inversion.transitions[index].source == source
			{
				index += 1;
			}
			source_ranges[source as usize] = (begin, index);
		}
	}

	let num_new_states = inversion.new_levels.len();
	Ok(Nft {
		aut: Nfa {
			delta: inverted_delta(&inversion.transitions, &source_ranges, num_new_states),
			initial,
			final_,
		},
		levels: Levels {
			levels: inversion.new_levels,
			num_levels,
		},
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn inserted_leading_level_shares_the_wildcard_prefix() {
		let mut aut = Nft::with_states(3, 2);
		aut.levels.set(1, 1);
		aut.aut.delta.add(0, 7, 1);
		aut.aut.delta.add(0, 8, 1);
		aut.aut.delta.add(1, 9, 2);
		let result = insert_level(&aut, 0, JumpMode::RepeatSymbol);
		assert_eq!(result.levels.levels, [0, 2, 0, 1]);
		assert_eq!(result.aut.delta.num_transitions(), 4);
		assert!(result.aut.delta.contains(0, DONT_CARE, 3));
		assert!(result.aut.delta.contains(3, 7, 1));
		assert!(result.aut.delta.contains(3, 8, 1));
		assert!(result.aut.delta.contains(1, 9, 2));
	}
}
