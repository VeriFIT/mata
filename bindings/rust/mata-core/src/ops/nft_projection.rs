//! Projection of NFTs: libmata's `mata::nft::project_out` and `project_to`, and the composition-free
//! application of a long word (`apply_projected_literal` in `Nft::apply(const Word&, …)`).

use std::fmt;

use crate::nft::{DONT_CARE, JumpMode, Level, Levels};
use crate::{Delta, EPSILON, Nft, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost};

/// The "no state" sentinel (libmata's `Limits::max_state`).
const NO_STATE: State = State::MAX;
const NO_INDEX: usize = usize::MAX;

/// A planned move: its symbol in the high half and its target in the low half, so that moves order by symbol,
/// then target, as libmata's pairs do, and compare in one instruction.
type Move = u64;

#[inline]
fn pack_move(symbol: Symbol, target: State) -> Move {
	(Move::from(symbol) << 32) | Move::from(target)
}

#[inline]
fn move_symbol(planned: Move) -> Symbol {
	(planned >> 32) as Symbol
}

#[inline]
fn move_target(planned: Move) -> State {
	planned as State
}

/// A projection out of every level, which libmata rejects (`std::invalid_argument`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectsAllLevels;

impl fmt::Display for ProjectsAllLevels {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str("Cannot project out all levels of the NFT.")
	}
}

impl std::error::Error for ProjectsAllLevels {}

/// `nft` without the levels `levels_to_project`, sorted and unique, trimmed (libmata's `project_out`).
///
/// # Errors
///
/// When `levels_to_project` names every level.
///
/// # Panics
///
/// When `levels_to_project` is empty or names a level outside the levels of `nft`, or a state of `nft` has no
/// level or one outside its levels.
pub fn project_out(
	nft: &Nft,
	levels_to_project: &[Level],
	jump_mode: JumpMode,
) -> Result<Nft, ProjectsAllLevels> {
	assert!(
		!levels_to_project.is_empty(),
		"project_out(): no level to project out"
	);
	let num_levels = nft.levels.num_levels;
	assert!(
		levels_to_project
			.iter()
			.all(|&level| (level as usize) < num_levels),
		"project_out(): a level out of range"
	);
	if num_levels == levels_to_project.len() {
		return Err(ProjectsAllLevels);
	}
	let mut projection = Projection::new(nft, levels_to_project, jump_mode);
	projection.plan();
	projection.settle_merges();
	Ok(projection.build(levels_to_project.len()))
}

/// `nft` with only the levels `levels_to_keep`, sorted and unique (libmata's `project_to`).
///
/// # Errors
///
/// When no level of `nft` is kept.
///
/// # Panics
///
/// See [`project_out`].
pub fn project_to(
	nft: &Nft,
	levels_to_keep: &[Level],
	jump_mode: JumpMode,
) -> Result<Nft, ProjectsAllLevels> {
	let num_levels = nft.levels.num_levels as Level;
	let mut kept = levels_to_keep.iter().peekable();
	let mut levels_to_project_out = Vec::with_capacity(num_levels as usize);
	for level in 0..num_levels {
		while kept.next_if(|&&kept| kept < level).is_some() {}
		if kept.next_if_eq(&&level).is_none() {
			levels_to_project_out.push(level);
		}
	}
	// Keeping every level projects nothing out, which project_out() does not accept.
	if levels_to_project_out.is_empty() {
		return Ok(nft.clone());
	}
	project_out(nft, &levels_to_project_out, jump_mode)
}

/// The state of libmata's `project_out` between planning and construction.
struct Projection<'a> {
	nft: &'a Nft,
	/// The level of each state.
	levels: &'a [Level],
	num_levels: Level,
	jump_mode: JumpMode,
	is_level_projected: Vec<bool>,
	/// The first unprojected level at or after each level.
	next_unprojected: Vec<Level>,
	/// The levels of the states in the result, by their old level.
	new_levels: Vec<Level>,
	/// The smallest level starting the run of projected levels up to the last one.
	seq_start: usize,
	/// The states reaching a final state in `nft`.
	original_useful: Vec<bool>,
	num_old_states: usize,
	num_delta_states: usize,
	closure_states: Vec<State>,
	closure_stack: Vec<State>,
	visited_in: Vec<usize>,
	closure_mark: usize,
	copied_from: Vec<State>,
	merged_into: Vec<State>,
	any_merged: bool,
	num_merged_into: Vec<usize>,
	reached_only_by_merges: Vec<bool>,
	moves_begin: Vec<usize>,
	moves_end: Vec<usize>,
	/// The planned moves, each a [`Move`].
	stored_moves: Vec<Move>,
	source_final: Vec<bool>,
	reachable: Vec<bool>,
	worklist: Vec<State>,
	direct_two_level_range: bool,
}

impl<'a> Projection<'a> {
	fn new(nft: &'a Nft, levels_to_project: &[Level], jump_mode: JumpMode) -> Self {
		let num_levels = nft.levels.num_levels;
		let mut is_level_projected = vec![false; num_levels];
		for &level in levels_to_project {
			is_level_projected[level as usize] = true;
		}
		let mut next_unprojected = vec![num_levels as Level; num_levels + 1];
		for level in (0..num_levels).rev() {
			next_unprojected[level] = if is_level_projected[level] {
				next_unprojected[level + 1]
			} else {
				level as Level
			};
		}

		// The run of projected levels ending with the last level, whose states get level 0.
		let mut seq_start = num_levels;
		for &level in levels_to_project.iter().rev() {
			if level as usize + 1 != seq_start {
				break;
			}
			seq_start -= 1;
		}
		let mut new_levels = vec![0; num_levels];
		let mut lvl_sub = 0;
		for (old, new) in new_levels.iter_mut().enumerate().take(seq_start) {
			*new = old as Level - lvl_sub;
			if is_level_projected[old] {
				lvl_sub += 1;
			}
		}

		let num_old_states = nft.num_states();
		assert!(
			nft.levels.len() >= num_old_states,
			"project_out(): a state without a level"
		);
		assert!(
			nft.levels
				.levels
				.iter()
				.all(|&level| (level as usize) < num_levels),
			"project_out(): a level out of range of the number of levels"
		);
		let num_delta_states = nft.aut.delta.num_states();
		Projection {
			nft,
			levels: &nft.levels.levels,
			num_levels: num_levels as Level,
			jump_mode,
			direct_two_level_range: num_levels == 2 && is_level_projected[0],
			is_level_projected,
			next_unprojected,
			new_levels,
			seq_start,
			original_useful: backward_reachable(nft),
			num_old_states,
			num_delta_states,
			closure_states: Vec::new(),
			closure_stack: Vec::new(),
			visited_in: vec![0; num_delta_states],
			closure_mark: 0,
			copied_from: vec![NO_STATE; num_old_states],
			merged_into: vec![NO_STATE; num_old_states],
			any_merged: false,
			num_merged_into: Vec::new(),
			reached_only_by_merges: Vec::new(),
			moves_begin: vec![NO_INDEX; num_old_states],
			moves_end: vec![NO_INDEX; num_old_states],
			stored_moves: Vec::new(),
			source_final: vec![false; num_old_states],
			reachable: vec![false; num_old_states],
			worklist: Vec::new(),
		}
	}

	/// The level of `state`, a state of `nft`.
	#[inline]
	fn level(&self, state: State) -> Level {
		debug_assert!((state as usize) < self.num_old_states);
		// SAFETY: `new` checked that every state of `nft` has a level, and every caller passes one.
		unsafe { *self.levels.get_unchecked(state as usize) }
	}

	#[inline]
	fn is_projected_out(&self, state: State) -> bool {
		// SAFETY: `new` checked that every level is below the number of levels, the length of the table.
		unsafe {
			*self
				.is_level_projected
				.get_unchecked(self.level(state) as usize)
		}
	}

	/// Whether every level between `src` and `tgt` is projected out.
	#[inline]
	fn is_projected_along_path(&self, src: State, tgt: State) -> bool {
		let target_level = self.level(tgt);
		let stop = if target_level == 0 {
			self.num_levels
		} else {
			target_level
		};
		self.next_unprojected[self.level(src) as usize] >= stop
	}

	/// Whether the transition from `src` to `tgt` spans one level.
	#[inline]
	fn is_single_level(&self, src: State, tgt: State) -> bool {
		let source_level = self.level(src);
		if source_level == 0 {
			self.num_levels == 1
		} else {
			self.level(tgt).wrapping_sub(source_level) == 1
		}
	}

	#[inline]
	fn is_original_useful(&self, state: State) -> bool {
		self.original_useful
			.get(state as usize)
			.copied()
			.unwrap_or(false)
	}

	#[inline]
	fn can_be_final(&self, state: State) -> bool {
		self.seq_start <= self.level(state) as usize
	}

	#[inline]
	fn post(&self, state: State) -> &'a StatePost {
		self.nft.aut.delta.state_post(state)
	}

	fn mark_reachable(&mut self, state: State) {
		if (state as usize) < self.num_old_states && self.is_original_useful(state) {
			if !self.reachable[state as usize] {
				self.reachable[state as usize] = true;
				self.worklist.push(state);
			} else if self.any_merged {
				self.reached_only_by_merges[state as usize] = false;
			}
		}
	}

	fn mark_targets_reachable(&mut self, state: State) {
		for symbol_post in self.post(state).iter() {
			for &target in &symbol_post.targets {
				self.mark_reachable(target);
			}
		}
	}

	/// Fills `closure_states` with the states reached from `source` over projected transitions through
	/// useful states, `source` first.
	fn projected_closure(&mut self, source: State) {
		self.closure_states.clear();
		self.closure_mark += 1;
		let mark = self.closure_mark;
		self.visited_in[source as usize] = mark;
		self.closure_states.push(source);
		self.closure_stack.push(source);
		while let Some(state) = self.closure_stack.pop() {
			if !self.is_projected_out(state) {
				continue;
			}
			for symbol_post in self.post(state).iter() {
				for &target in &symbol_post.targets {
					if self.visited_in[target as usize] != mark
						&& self.is_original_useful(target)
						&& self.is_projected_along_path(state, target)
					{
						self.visited_in[target as usize] = mark;
						self.closure_states.push(target);
						self.closure_stack.push(target);
					}
				}
			}
		}
	}

	/// Sorts and deduplicates the moves planned for `src_state` from `moves_start` on, and marks their targets
	/// reachable.
	fn finish_planned_moves(&mut self, src_state: State, moves_start: usize) {
		self.stored_moves[moves_start..].sort_unstable();
		let num_unique = moves_start + unique(&mut self.stored_moves[moves_start..]);
		self.stored_moves.truncate(num_unique);
		self.moves_begin[src_state as usize] = moves_start;
		self.moves_end[src_state as usize] = num_unique;
		let targets: Vec<State> = self.stored_moves[moves_start..num_unique]
			.iter()
			.map(|&stored| move_target(stored))
			.collect();
		for state in targets {
			self.mark_reachable(state);
		}
	}

	/// Projecting the input of a two-level NFT: `q -a-> r -b-> p` becomes `q -b-> p`. Gathers these moves
	/// directly; gathers nothing and returns false on a jump.
	fn gather_two_level_range_moves(&mut self, src_state: State) -> bool {
		let moves_start = self.stored_moves.len();
		self.closure_mark += 1;
		let mark = self.closure_mark;
		for first_move in self.post(src_state).iter() {
			for &middle in &first_move.targets {
				if self.visited_in[middle as usize] == mark || !self.is_original_useful(middle) {
					continue;
				}
				self.visited_in[middle as usize] = mark;
				if self.level(middle) != 1 {
					self.stored_moves.truncate(moves_start);
					return false;
				}
				for second_move in self.post(middle).iter() {
					for &target in &second_move.targets {
						if self.level(target) != 0 {
							self.stored_moves.truncate(moves_start);
							return false;
						}
						self.stored_moves
							.push(pack_move(second_move.symbol, target));
					}
				}
			}
		}
		true
	}

	/// Plans the states reachable in the result: their finality and their moves, or the state whose post
	/// they copy or are merged into.
	fn plan(&mut self) {
		for state in &self.nft.aut.initial {
			self.mark_reachable(state);
		}
		let mut index = 0;
		while index < self.worklist.len() {
			let src_state = self.worklist[index];
			index += 1;
			self.plan_state(src_state);
		}
	}

	fn plan_state(&mut self, src_state: State) {
		let src = src_state as usize;
		self.source_final[src] = self.nft.aut.final_.contains(src_state);
		if src >= self.num_delta_states {
			self.moves_begin[src] = self.stored_moves.len();
			self.moves_end[src] = self.stored_moves.len();
			return;
		}
		let projected = self.is_projected_out(src_state);
		if self.direct_two_level_range && projected {
			let moves_start = self.stored_moves.len();
			if self.gather_two_level_range_moves(src_state) {
				self.finish_planned_moves(src_state, moves_start);
				return;
			}
			// The first jump switches this and the remaining sources back to the general closure.
			self.direct_two_level_range = false;
		}

		let src_level = self.level(src_state);
		if !projected
			&& !self.post(src_state).iter().any(|symbol_post| {
				symbol_post.targets.iter().any(|&target| {
					let level = self.level(target);
					level != 0 && level <= src_level
				})
			}) {
			// Its closure is itself, and a state that is not projected keeps every move to a later level or 0.
			self.copied_from[src] = src_state;
			self.mark_targets_reachable(src_state);
			return;
		}

		if projected {
			self.projected_closure(src_state);
		} else {
			self.closure_states.clear();
			self.closure_states.push(src_state);
		}
		let closure = std::mem::take(&mut self.closure_states);
		if !(self.seq_start == 1 && projected && self.plan_discarded_moves(src_state, &closure)) {
			self.plan_closure_moves(src_state, &closure);
		}
		self.closure_states = closure;
	}

	/// Plans a projected state when every nonzero level is projected, so projected states contribute no
	/// moves. Returns false when the closure has other than one retained state, to plan the moves instead.
	fn plan_discarded_moves(&mut self, src_state: State, closure: &[State]) -> bool {
		let src = src_state as usize;
		let mut retained_state = 0;
		let mut retained_states = 0;
		for &state in closure {
			if !self.is_projected_out(state) {
				retained_state = state;
				retained_states += 1;
				if retained_states > 1 {
					break;
				}
			}
		}
		if retained_states != 1 {
			return false;
		}
		for &state in closure {
			if self.nft.aut.final_.contains(state) && self.can_be_final(src_state) {
				self.source_final[src] = true;
			}
		}
		// It has the retained state's moves and, unless a state off level 0 is final, its finality: merging it
		// keeps the output linear, where copying would repeat the retained post for each projected state.
		if self.source_final[src] == self.nft.aut.final_.contains(retained_state)
			&& !self.post(retained_state).is_empty()
		{
			if !self.any_merged {
				self.any_merged = true;
				self.num_merged_into = vec![0; self.num_old_states];
				self.reached_only_by_merges = vec![false; self.num_old_states];
			}
			let retained = retained_state as usize;
			self.merged_into[src] = retained_state;
			self.num_merged_into[retained] += 1;
			if !self.reachable[retained] {
				self.reachable[retained] = true;
				self.reached_only_by_merges[retained] = true;
				self.worklist.push(retained_state);
			}
			return true;
		}
		// Its post is sorted and deduplicated, so rebuilding it is unnecessary.
		self.copied_from[src] = retained_state;
		self.mark_targets_reachable(retained_state);
		true
	}

	/// Plans the moves of `src_state` from the moves of its closure.
	fn plan_closure_moves(&mut self, src_state: State, closure: &[State]) {
		let moves_start = self.stored_moves.len();
		let src_can_be_final = self.can_be_final(src_state);
		let append_dont_cares = self.jump_mode == JumpMode::AppendDontCares;
		for &cls_state in closure {
			let cls_projected = self.is_projected_out(cls_state);
			if src_can_be_final && self.nft.aut.final_.contains(cls_state) {
				self.source_final[src_state as usize] = true;
			}
			for symbol_post in self.post(cls_state).iter() {
				let symbol = if cls_projected && append_dont_cares && symbol_post.symbol != EPSILON
				{
					DONT_CARE
				} else {
					symbol_post.symbol
				};
				for &tgt_state in &symbol_post.targets {
					if self.is_projected_along_path(cls_state, tgt_state) {
						continue;
					}
					// A projected transition over one level vanishes; over more, the remaining levels stay.
					if cls_projected
						&& cls_state != tgt_state
						&& self.is_single_level(cls_state, tgt_state)
					{
						continue;
					}
					self.stored_moves.push(pack_move(symbol, tgt_state));
				}
			}
		}
		self.finish_planned_moves(src_state, moves_start);
	}

	#[inline]
	fn is_merged(&self, state: State) -> bool {
		self.merged_into[state as usize] != NO_STATE
	}

	/// Undoes the merges that save nothing, then replans every post naming a merged state with the state it is
	/// merged into, so that the construction meets no merged state.
	fn settle_merges(&mut self) {
		if !self.any_merged {
			return;
		}
		// A state merged into a state that nothing else reaches or merges into is a copy of it.
		self.any_merged = false;
		for state in 0..self.num_old_states {
			let retained_state = self.merged_into[state];
			if retained_state == NO_STATE {
				continue;
			}
			let retained = retained_state as usize;
			if self.num_merged_into[retained] == 1 && self.reached_only_by_merges[retained] {
				self.merged_into[state] = NO_STATE;
				self.copied_from[state] = retained_state;
				self.reachable[retained] = false;
			} else {
				self.any_merged = true;
			}
		}
		if !self.any_merged {
			return;
		}
		for src in 0..self.num_old_states {
			if !self.reachable[src] || self.is_merged(src as State) {
				continue;
			}
			let copied = self.copied_from[src];
			if copied != NO_STATE {
				let copied_post = self.post(copied);
				if !copied_post.iter().any(|symbol_post| {
					symbol_post
						.targets
						.iter()
						.any(|&target| self.is_merged(target))
				}) {
					continue;
				}
				self.moves_begin[src] = self.stored_moves.len();
				for symbol_post in copied_post.iter() {
					for &target in &symbol_post.targets {
						self.stored_moves
							.push(pack_move(symbol_post.symbol, target));
					}
				}
				self.moves_end[src] = self.stored_moves.len();
				self.copied_from[src] = NO_STATE;
			}
			let (begin, end) = (self.moves_begin[src], self.moves_end[src]);
			self.moves_end[src] = begin + self.replan(begin, end);
		}
		for (reachable, &merged_into) in self.reachable.iter_mut().zip(&self.merged_into) {
			*reachable &= merged_into == NO_STATE;
		}
	}

	/// Replaces the merged targets of the planned moves `begin..end`, grouped by symbol with sorted targets,
	/// restores the order of the groups it changed, and returns the number of moves without the repeated ones.
	fn replan(&mut self, begin: usize, end: usize) -> usize {
		let mut group = begin;
		while group != end {
			let symbol = move_symbol(self.stored_moves[group]);
			let mut group_end = group;
			let mut replaced = false;
			while group_end != end && move_symbol(self.stored_moves[group_end]) == symbol {
				let target = move_target(self.stored_moves[group_end]);
				if self.is_merged(target) {
					self.stored_moves[group_end] =
						pack_move(symbol, self.merged_into[target as usize]);
					replaced = true;
				}
				group_end += 1;
			}
			if replaced {
				self.stored_moves[group..group_end].sort_unstable();
			}
			group = group_end;
		}
		unique(&mut self.stored_moves[begin..end])
	}

	/// Numbers the planned states densely in ascending old-state order, which keeps every post sorted, and
	/// builds the result.
	fn build(self, num_projected: usize) -> Nft {
		let mut old_to_new = vec![NO_STATE; self.num_old_states];
		let mut num_new_states: State = 0;
		for (renamed, &reachable) in old_to_new.iter_mut().zip(&self.reachable) {
			// Branch-free: reachability follows no pattern.
			*renamed = if reachable { num_new_states } else { NO_STATE };
			num_new_states += State::from(reachable);
		}

		let initial = &self.nft.aut.initial;
		let mut result_levels = Vec::with_capacity(num_new_states as usize);
		let mut result_initial = SparseSet::new();
		let mut result_final = SparseSet::new();
		let mut posts: Vec<StatePost> = Vec::with_capacity(num_new_states as usize);
		let mut buffer: Vec<State> = Vec::new();
		// One pass gives the states, in ascending order, their levels, finality and posts.
		for state in 0..self.num_old_states {
			let old = state as State;
			if !self.reachable[state] {
				// A merged initial state makes the state it is merged into initial.
				if self.any_merged && self.merged_into[state] != NO_STATE && initial.contains(old) {
					result_initial.insert(old_to_new[self.merged_into[state] as usize]);
				}
				continue;
			}
			let new_state = old_to_new[state];
			result_levels.push(self.new_levels[self.levels[state] as usize]);
			if initial.contains(old) {
				result_initial.insert(new_state);
			}
			if self.source_final[state] {
				result_final.insert(new_state);
			}

			let mut post = StatePost::new();
			let copied = self.copied_from[state];
			if copied == NO_STATE {
				let moves = &self.stored_moves[self.moves_begin[state]..self.moves_end[state]];
				for run in moves.chunk_by(|&lhs, &rhs| move_symbol(lhs) == move_symbol(rhs)) {
					push_renamed(
						&mut post,
						move_symbol(run[0]),
						run.iter().map(|&planned| move_target(planned)),
						&old_to_new,
						&mut buffer,
					);
				}
			} else {
				for symbol_post in self.post(copied).iter() {
					push_renamed(
						&mut post,
						symbol_post.symbol,
						symbol_post.targets.iter().copied(),
						&old_to_new,
						&mut buffer,
					);
				}
			}
			posts.push(post);
		}

		let mut aut = crate::Nfa::new();
		aut.delta = Delta::from_posts(posts);
		aut.initial = result_initial;
		aut.final_ = result_final;
		Nft {
			aut,
			levels: Levels {
				levels: result_levels,
				num_levels: self.num_levels as usize - num_projected,
			},
		}
	}
}

/// Appends the post of `symbol` over the renamed `targets`, sorted, dropping the unreachable ones; nothing if
/// none is left (libmata's `DeltaBuilder::finish_key`). `buffer` is scratch space.
#[inline]
fn push_renamed(
	post: &mut StatePost,
	symbol: Symbol,
	targets: impl Iterator<Item = State>,
	old_to_new: &[State],
	buffer: &mut Vec<State>,
) {
	buffer.clear();
	buffer.extend(
		targets
			.map(|target| old_to_new[target as usize])
			.filter(|&target| target != NO_STATE),
	);
	if !buffer.is_empty() {
		post.push(SymbolPost {
			symbol,
			targets: SmallStateSet::from_sorted(buffer),
		});
	}
}

/// Removes consecutive repetitions, returning the length of the deduplicated prefix (`std::ranges::unique`).
fn unique<T: Copy + PartialEq>(slice: &mut [T]) -> usize {
	if slice.is_empty() {
		return 0;
	}
	let mut kept = 1;
	for index in 1..slice.len() {
		if slice[index] != slice[kept - 1] {
			slice[kept] = slice[index];
			kept += 1;
		}
	}
	kept
}

/// The states reaching a final state, by state (libmata's `backward_reachable` over
/// `build_predecessor_index(delta, num_of_states())`).
fn backward_reachable(nft: &Nft) -> Vec<bool> {
	let num_states = nft.num_states();
	let posts = nft.aut.delta.posts();
	let mut offsets = vec![0usize; num_states + 1];
	for post in posts {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				offsets[target as usize + 1] += 1;
			}
		}
	}
	let mut total = 0;
	for offset in &mut offsets[1..] {
		let degree = std::mem::replace(offset, total);
		total += degree;
	}
	let mut sources: Vec<State> = vec![0; total];
	for (source, post) in posts.iter().enumerate() {
		for symbol_post in post.iter() {
			for &target in &symbol_post.targets {
				let cursor = &mut offsets[target as usize + 1];
				sources[*cursor] = source as State;
				*cursor += 1;
			}
		}
	}

	let mut terminating = vec![false; num_states];
	let mut worklist: Vec<State> = Vec::new();
	for state in &nft.aut.final_ {
		terminating[state as usize] = true;
		worklist.push(state);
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

/// Calls `step` for each move of `post` that a product with a word follows: every move when the tape is not
/// `consumes`d; otherwise the move over `input` (advancing in the word) and the [`EPSILON`] move (not advancing).
#[inline]
fn visit_word_moves(
	post: &StatePost,
	consumes: bool,
	input: Symbol,
	mut step: impl FnMut(&SymbolPost, bool),
) {
	if !consumes {
		for symbol_post in post.iter() {
			step(symbol_post, false);
		}
		return;
	}
	if input != EPSILON
		&& let Some(symbol_post) = post.find(input)
	{
		step(symbol_post, true);
	}
	if let Some(last) = post.last()
		&& last.symbol == EPSILON
	{
		step(last, false);
	}
}

/// Whether `apply_projected_literal` builds the product of `nft` with a word of `word_len` symbols directly.
fn is_projected_literal_applicable(nft: &Nft, word: &[Symbol]) -> bool {
	const MIN_CELLS: usize = 1 << 21;
	const MAX_CELLS: usize = 1 << 29;
	let states = nft.num_states();
	let len = word.len();
	if len < 4_096
		|| states == 0
		|| len < states
		|| states < MIN_CELLS / len
		|| len >= MAX_CELLS / states
		|| nft.levels.len() < states
		|| word.iter().any(|&symbol| symbol >= DONT_CARE)
	{
		return false;
	}
	let levels = &nft.levels.levels;
	if levels.iter().any(|&level| level > 1)
		|| nft
			.aut
			.initial
			.iter()
			.any(|state| levels[state as usize] != 0)
		|| nft
			.aut
			.final_
			.iter()
			.any(|state| levels[state as usize] != 0)
	{
		return false;
	}
	nft.aut.delta.transitions().all(|transition| {
		let from = levels[transition.source as usize];
		let to = levels[transition.target as usize];
		transition.symbol != DONT_CARE
			&& (from != to || (from == 0 && transition.symbol == EPSILON))
	})
}

/// One packed bit per product state, as libmata's `std::vector<bool>`: the product of a long word can take
/// hundreds of millions of states.
struct LiveBits(Vec<u64>);

impl LiveBits {
	fn new(len: usize) -> Self {
		LiveBits(vec![0; len.div_ceil(64)])
	}

	#[inline]
	fn contains(&self, key: usize) -> bool {
		(self.0[key / 64] >> (key % 64)) & 1 != 0
	}
}

/// Marks `state` live at `offset` and queues it, unless it is already.
#[inline]
fn mark_live(
	live: &mut LiveBits,
	states: usize,
	offset: usize,
	state: State,
	queue: &mut Vec<State>,
) {
	let key = offset * states + state as usize;
	let word = &mut live.0[key / 64];
	let bit = 1u64 << (key % 64);
	if *word & bit == 0 {
		*word |= bit;
		queue.push(state);
	}
}

/// The image of `word` under the two-level `nft` applied on `tape`, which is projected out, built directly as
/// the product of `nft` with the word, or `None` when `nft` and `word` do not suit it (libmata's
/// `apply_projected_literal`, the fast path of `Nft::apply(const Word&, tape, true, …)`; otherwise libmata
/// composes).
///
/// Co-reachability of the product states (a transducer state and a word offset) comes first, without
/// building transitions; then the reachable live part is emitted.
#[must_use]
pub fn apply_projected_literal(nft: &Nft, word: &[Symbol], tape: Level) -> Option<Nft> {
	if nft.levels.num_levels != 2 || tape >= 2 || !is_projected_literal_applicable(nft, word) {
		return None;
	}
	let mut result = Nft::new(1);
	if nft.aut.initial.is_empty() || nft.aut.final_.is_empty() {
		return Some(result);
	}
	let states = nft.num_states();
	let levels = &nft.levels.levels;
	let end = word.len();
	let live = live_product_states(nft, word, tape);

	let mut current: Vec<State> = Vec::new();
	let mut next: Vec<State> = Vec::new();
	let mut ids = vec![NO_STATE; states];
	let mut next_ids = vec![NO_STATE; states];
	let intern = |result: &mut Nft,
	              offset: usize,
	              state: State,
	              row: &mut [State],
	              queue: &mut Vec<State>| {
		if !live.contains(offset * states + state as usize) {
			return NO_STATE;
		}
		let id = &mut row[state as usize];
		if *id == NO_STATE {
			*id = result.add_state();
			queue.push(state);
		}
		*id
	};
	for state in &nft.aut.initial {
		let id = intern(&mut result, 0, state, &mut ids, &mut current);
		if id != NO_STATE {
			result.aut.initial.insert(id);
		}
	}
	let mut offset = 0;
	while !current.is_empty() {
		let mut index = 0;
		while index < current.len() {
			let state = current[index];
			index += 1;
			let id = ids[state as usize];
			if offset == end && nft.aut.final_.contains(state) {
				result.aut.final_.insert(id);
			}
			let projected = levels[state as usize] == tape;
			let input = if offset == end { EPSILON } else { word[offset] };
			visit_word_moves(
				nft.aut.delta.state_post(state),
				projected,
				input,
				|symbol_post, advance| {
					let label = if projected {
						EPSILON
					} else {
						symbol_post.symbol
					};
					for &target in &symbol_post.targets {
						let dest = if advance {
							intern(&mut result, offset + 1, target, &mut next_ids, &mut next)
						} else {
							intern(&mut result, offset, target, &mut ids, &mut current)
						};
						if dest != NO_STATE {
							result.aut.delta.add(id, label, dest);
						}
					}
				},
			);
		}
		for &state in &current {
			ids[state as usize] = NO_STATE;
		}
		current.clear();
		std::mem::swap(&mut current, &mut next);
		std::mem::swap(&mut ids, &mut next_ids);
		offset += 1;
	}
	Some(result)
}

/// Which product states of `nft` and `word` reach a final state at the end of the word, by
/// `offset * states + state`.
fn live_product_states(nft: &Nft, word: &[Symbol], tape: Level) -> LiveBits {
	let states = nft.num_states();
	let levels = &nft.levels.levels;
	let reverse = nft.aut.delta.reverted(states);
	let end = word.len();
	let mut live = LiveBits::new((end + 1) * states);
	let mut current: Vec<State> = Vec::new();
	let mut next: Vec<State> = Vec::new();
	for state in &nft.aut.final_ {
		mark_live(&mut live, states, end, state, &mut current);
	}
	let mut offset = end;
	loop {
		let mut index = 0;
		while index < current.len() {
			let state = current[index];
			index += 1;
			// With no jumps, every move into a state not on the tape comes from the tape.
			let consumes = levels[state as usize] != tape;
			let input = if offset == 0 {
				EPSILON
			} else {
				word[offset - 1]
			};
			visit_word_moves(
				reverse.state_post(state),
				consumes,
				input,
				|symbol_post, advance| {
					for &source in &symbol_post.targets {
						if advance {
							mark_live(&mut live, states, offset - 1, source, &mut next);
						} else {
							mark_live(&mut live, states, offset, source, &mut current);
						}
					}
				},
			);
		}
		current.clear();
		if offset == 0 || next.is_empty() {
			break;
		}
		std::mem::swap(&mut current, &mut next);
		offset -= 1;
	}
	live
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `(a, x)*`: `0 -a-> 1 -x-> 0` with 0 on level 0 and 1 on level 1, 0 initial and final.
	fn pairs() -> Nft {
		let mut nft = Nft::with_states(2, 2);
		nft.levels.set(1, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.add_transition(0, 10, 1);
		nft.aut.add_transition(1, 20, 0);
		nft
	}

	fn transitions(nft: &Nft) -> Vec<(State, Symbol, State)> {
		nft.aut
			.delta
			.transitions()
			.map(|transition| (transition.source, transition.symbol, transition.target))
			.collect()
	}

	#[test]
	fn projecting_out_the_output_keeps_the_input() {
		let projected = project_out(&pairs(), &[1], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(transitions(&projected), [(0, 10, 0)]);
		assert_eq!(projected.levels.levels, [0]);
		assert_eq!(projected.levels.num_levels, 1);
		assert_eq!(projected.aut.initial.as_slice(), [0]);
		assert_eq!(projected.aut.final_.as_slice(), [0]);
	}

	#[test]
	fn projecting_out_the_input_keeps_the_output() {
		let projected = project_out(&pairs(), &[0], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(transitions(&projected), [(0, 20, 0)]);
		assert_eq!(projected.levels.levels, [0]);
		assert_eq!(projected.aut.final_.as_slice(), [0]);
	}

	#[test]
	fn projecting_to_every_level_copies_and_out_of_every_level_fails() {
		let nft = pairs();
		let kept = project_to(&nft, &[0, 1], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(transitions(&kept), transitions(&nft));
		assert_eq!(
			project_out(&nft, &[0, 1], JumpMode::RepeatSymbol).unwrap_err(),
			ProjectsAllLevels
		);
		let to_input = project_to(&nft, &[0], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(transitions(&to_input), [(0, 10, 0)]);
	}

	#[test]
	fn projecting_a_jump_keeps_its_suffix_symbols() {
		let mut nft = Nft::with_states(2, 3);
		nft.levels.set(1, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.add_transition(0, 10, 1);
		nft.aut.add_transition(1, 20, 0);

		let repeated = project_out(&nft, &[0], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(transitions(&repeated), [(0, 10, 1), (1, 20, 0)]);
		let padded = project_out(&nft, &[0], JumpMode::AppendDontCares).unwrap();
		assert_eq!(transitions(&padded), [(0, DONT_CARE, 1), (1, 20, 0)]);
		assert_eq!(padded.levels.levels, [0, 1]);
	}

	#[test]
	fn a_long_word_is_applied_directly_and_a_short_one_is_not() {
		// 512 states (510 unused) and 4096 symbols meet the fast path's size threshold.
		let mut nft = pairs();
		nft.add_state_at(511);
		let word = vec![10; 4096];
		assert!(apply_projected_literal(&nft, &word[..10], 0).is_none());
		let image = apply_projected_literal(&nft, &word, 0).unwrap();
		// The image of a^n is x^n, epsilon before each x: state 0 at every offset, state 1 after the first, the
		// last state 0 final.
		assert_eq!(image.num_states(), 2 * word.len() + 1);
		assert_eq!(image.levels.num_levels, 1);
		assert_eq!(image.aut.final_.as_slice(), [2 * word.len() as State]);
		assert_eq!(image.aut.delta.state_post(0).as_slice()[0].symbol, EPSILON);
		assert_eq!(image.aut.delta.state_post(1).as_slice()[0].symbol, 20);
		let mismatched = vec![11; word.len()];
		assert!(
			apply_projected_literal(&nft, &mismatched, 0)
				.unwrap()
				.aut
				.final_
				.is_empty()
		);
	}
}
