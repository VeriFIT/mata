//! Projection, level insertion/inversion and application of interval NFTs

use std::collections::{HashMap, hash_map::Entry};

use crate::nfaintv::{
	Delta as IntvDelta, Interval, IntervalPost, IntervalPostBuilder, IntervalTransition, NfaIntv,
};
use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::nfaintv::structural::backward_reachable;
use crate::ops::nft_composition::InvalidComposition;
use crate::ops::nft_projection::ProjectsAllLevels;
use crate::{DONT_CARE, JumpMode, Level, Levels, SmallStateSet, SparseSet, State, Symbol};

use super::partition::{AlphabetPartition, JumpClasses};

const NO_STATE: State = State::MAX;
const NO_INDEX: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Move {
	interval: Interval,
	target: State,
}

struct Projection<'a> {
	aut: &'a NftIntv,
	jump_mode: JumpMode,
	is_level_projected: Vec<bool>,
	next_unprojected: Vec<Level>,
	new_levels: Vec<Level>,
	seq_start: usize,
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
	stored_moves: Vec<Move>,
	source_final: Vec<bool>,
	reachable: Vec<bool>,
	worklist: Vec<State>,
}

impl<'a> Projection<'a> {
	fn new(aut: &'a NftIntv, levels_to_project: &[Level], jump_mode: JumpMode) -> Self {
		let num_levels = aut.levels.num_levels;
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
		let mut seq_start = num_levels;
		for &level in levels_to_project.iter().rev() {
			if level as usize + 1 != seq_start {
				break;
			}
			seq_start -= 1;
		}
		let mut new_levels = vec![0; num_levels];
		let mut subtraction = 0;
		for (old, new) in new_levels.iter_mut().enumerate().take(seq_start) {
			*new = old as Level - subtraction;
			if is_level_projected[old] {
				subtraction += 1;
			}
		}
		let num_old_states = aut.num_states();
		let num_delta_states = aut.delta.num_states();
		Self {
			aut,
			jump_mode,
			is_level_projected,
			next_unprojected,
			new_levels,
			seq_start,
			original_useful: backward_reachable(&aut.delta, num_old_states, &aut.final_),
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

	#[inline]
	fn level(&self, state: State) -> Level {
		self.aut.levels.get(state)
	}

	#[inline]
	fn is_projected_out(&self, state: State) -> bool {
		self.is_level_projected[self.level(state) as usize]
	}

	#[inline]
	fn is_projected_along_path(&self, source: State, target: State) -> bool {
		let target_level = self.level(target);
		let stop = if target_level == 0 {
			self.aut.levels.num_levels as Level
		} else {
			target_level
		};
		self.next_unprojected[self.level(source) as usize] >= stop
	}

	#[inline]
	fn is_single_level(&self, source: State, target: State) -> bool {
		let source_level = self.level(source);
		if source_level == 0 {
			self.aut.levels.num_levels == 1
		} else {
			self.level(target).wrapping_sub(source_level) == 1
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
	fn post(&self, state: State) -> &'a crate::nfaintv::IntervalPost {
		self.aut.delta.state_post(state)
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
		for entry in self.post(state) {
			for &target in &entry.targets {
				self.mark_reachable(target);
			}
		}
	}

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
			for entry in self.post(state) {
				for &target in &entry.targets {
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

	fn plan(&mut self) {
		for state in &self.aut.initial {
			self.mark_reachable(state);
		}
		let mut index = 0;
		while index < self.worklist.len() {
			let source = self.worklist[index];
			index += 1;
			self.plan_state(source);
		}
	}

	fn plan_state(&mut self, source: State) {
		let src = source as usize;
		self.source_final[src] = self.aut.final_.contains(source);
		if src >= self.num_delta_states {
			self.moves_begin[src] = self.stored_moves.len();
			self.moves_end[src] = self.stored_moves.len();
			return;
		}
		let projected = self.is_projected_out(source);
		let source_level = self.level(source);
		if !projected
			&& !self.post(source).iter().any(|entry| {
				entry.targets.iter().any(|&target| {
					let level = self.level(target);
					level != 0 && level <= source_level
				})
			}) {
			self.copied_from[src] = source;
			self.mark_targets_reachable(source);
			return;
		}
		if projected {
			self.projected_closure(source);
		} else {
			self.closure_states.clear();
			self.closure_states.push(source);
		}
		let closure = std::mem::take(&mut self.closure_states);
		if !(self.seq_start == 1 && projected && self.plan_discarded_moves(source, &closure)) {
			self.plan_closure_moves(source, &closure);
		}
		self.closure_states = closure;
	}

	/// Plans a projected state whose moves vanish with all nonzero levels, merging it when that saves work.
	fn plan_discarded_moves(&mut self, source: State, closure: &[State]) -> bool {
		let src = source as usize;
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
			if self.aut.final_.contains(state) && self.can_be_final(source) {
				self.source_final[src] = true;
			}
		}
		if self.source_final[src] == self.aut.final_.contains(retained_state)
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
		self.copied_from[src] = retained_state;
		self.mark_targets_reachable(retained_state);
		true
	}

	fn plan_closure_moves(&mut self, source: State, closure: &[State]) {
		let moves_start = self.stored_moves.len();
		let can_be_final = self.can_be_final(source);
		let append_dont_cares = self.jump_mode == JumpMode::AppendDontCares;
		for &closure_state in closure {
			let closure_projected = self.is_projected_out(closure_state);
			if can_be_final && self.aut.final_.contains(closure_state) {
				self.source_final[source as usize] = true;
			}
			for entry in self.post(closure_state) {
				for &target in &entry.targets {
					if self.is_projected_along_path(closure_state, target) {
						continue;
					}
					if closure_projected
						&& closure_state != target
						&& self.is_single_level(closure_state, target)
					{
						continue;
					}
					let interval =
						if closure_projected && append_dont_cares && !entry.interval.is_epsilon() {
							Interval::singleton(DONT_CARE)
						} else {
							entry.interval
						};
					self.stored_moves.push(Move { interval, target });
				}
			}
		}
		self.stored_moves[moves_start..].sort_unstable();
		let mut unique = moves_start;
		for read in moves_start..self.stored_moves.len() {
			if unique == moves_start || self.stored_moves[read] != self.stored_moves[unique - 1] {
				self.stored_moves[unique] = self.stored_moves[read];
				unique += 1;
			}
		}
		self.stored_moves.truncate(unique);
		self.moves_begin[source as usize] = moves_start;
		self.moves_end[source as usize] = self.stored_moves.len();
		for index in moves_start..self.stored_moves.len() {
			self.mark_reachable(self.stored_moves[index].target);
		}
	}

	fn settle_merges(&mut self) {
		if !self.any_merged {
			return;
		}
		// A state merged into a state that nothing else reaches or merges into is only a copy.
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
				self.reachable[state] = false;
				self.any_merged = true;
			}
		}
	}

	fn gather_output_moves(
		&self,
		source: usize,
		copied: State,
		old_to_new: &[State],
		output_moves: &mut Vec<Move>,
	) {
		output_moves.clear();
		if copied == NO_STATE {
			for planned in &self.stored_moves[self.moves_begin[source]..self.moves_end[source]] {
				let new_target = old_to_new[planned.target as usize];
				if new_target != NO_STATE {
					output_moves.push(Move {
						interval: planned.interval,
						target: new_target,
					});
				}
			}
		} else {
			for entry in self.post(copied) {
				for &target in &entry.targets {
					let new_target = old_to_new[target as usize];
					if new_target != NO_STATE {
						output_moves.push(Move {
							interval: entry.interval,
							target: new_target,
						});
					}
				}
			}
		}
	}

	fn build(self, num_projected: usize) -> NftIntv {
		let mut old_to_new = vec![NO_STATE; self.num_old_states];
		let mut num_new_states = 0;
		for (renamed, &reachable) in old_to_new.iter_mut().zip(&self.reachable) {
			if reachable {
				*renamed = num_new_states;
				num_new_states += 1;
			}
		}
		if self.any_merged {
			for state in 0..self.num_old_states {
				if self.merged_into[state] != NO_STATE {
					old_to_new[state] = old_to_new[self.merged_into[state] as usize];
				}
			}
		}
		let mut levels = Levels {
			levels: vec![0; num_new_states as usize],
			num_levels: self.aut.levels.num_levels,
		};
		let mut initial = SparseSet::new();
		let mut final_ = SparseSet::new();
		for (state, &new_state) in old_to_new.iter().enumerate() {
			let old = state as State;
			if !self.reachable[state] {
				if self.merged_into[state] != NO_STATE && self.aut.initial.contains(old) {
					initial.insert(new_state);
				}
				continue;
			}
			levels.levels[new_state as usize] = self.new_levels[self.level(old) as usize];
			if self.aut.initial.contains(old) {
				initial.insert(new_state);
			}
			if self.source_final[state] {
				final_.insert(new_state);
			}
		}
		let mut result = NftIntv {
			delta: IntvDelta::with_states(num_new_states as usize),
			initial,
			final_,
			levels,
		};
		let mut builder = IntervalPostBuilder::new();
		let mut output_moves = Vec::new();
		for source in 0..self.num_old_states {
			if !self.reachable[source] {
				continue;
			}
			let new_source = old_to_new[source];
			let copied = self.copied_from[source];
			let can_copy = copied != NO_STATE
				&& (!self.any_merged
					|| !self.post(copied).iter().any(|entry| {
						entry
							.targets
							.iter()
							.any(|&target| self.merged_into[target as usize] != NO_STATE)
					}));
			if can_copy {
				let post = result.delta.mutable_post(new_source);
				for entry in self.post(copied) {
					let mut targets = SmallStateSet::new();
					for &target in &entry.targets {
						if old_to_new[target as usize] != NO_STATE {
							targets.push_back(old_to_new[target as usize]);
						}
					}
					if !targets.is_empty() {
						post.append(entry.interval, targets);
					}
				}
				continue;
			}
			self.gather_output_moves(source, copied, &old_to_new, &mut output_moves);
			for planned in output_moves.drain(..) {
				builder.add(planned.interval, planned.target);
			}
			*result.delta.mutable_post(new_source) = builder.build();
		}
		result.trim();
		result.levels.num_levels -= num_projected;
		result
	}
}

/// Projects levels directly over interval posts, including projected-state merge/copy optimization.
///
/// # Panics
/// When `levels_to_project` is empty or names a level outside the automaton.
///
/// # Errors
/// When every level would be projected out.
pub fn project_out(
	aut: &NftIntv,
	levels_to_project: &[Level],
	jump_mode: JumpMode,
) -> Result<NftIntv, ProjectsAllLevels> {
	assert!(
		!levels_to_project.is_empty(),
		"project_out(): no level to project out"
	);
	assert!(
		levels_to_project
			.iter()
			.all(|&level| (level as usize) < aut.levels.num_levels),
		"project_out(): a level out of range"
	);
	if aut.levels.num_levels == levels_to_project.len() {
		return Err(ProjectsAllLevels);
	}
	let mut projection = Projection::new(aut, levels_to_project, jump_mode);
	projection.plan();
	projection.settle_merges();
	Ok(projection.build(levels_to_project.len()))
}

/// Retains only `levels_to_keep`, sorted and unique.
///
/// # Errors
/// When no level would remain.
pub fn project_to(
	aut: &NftIntv,
	levels_to_keep: &[Level],
	jump_mode: JumpMode,
) -> Result<NftIntv, ProjectsAllLevels> {
	let num_levels = aut.levels.num_levels as Level;
	let mut kept = levels_to_keep.iter().peekable();
	let mut levels_to_project_out = Vec::with_capacity(num_levels as usize);
	for level in 0..num_levels {
		while kept.next_if(|&&kept| kept < level).is_some() {}
		if kept.next_if_eq(&&level).is_none() {
			levels_to_project_out.push(level);
		}
	}
	if levels_to_project_out.is_empty() {
		return Ok(aut.clone());
	}
	project_out(aut, &levels_to_project_out, jump_mode)
}

/// `aut` with new levels where `new_levels_mask` holds (libmata's `nftintv::insert_levels`).
///
/// # Panics
/// When alphabet metadata does not contain one entry per inserted level.
#[must_use]
#[allow(clippy::too_many_lines)] // Direct port of the C++ construction; splitting it would obscure the correspondence.
pub fn insert_levels(
	aut: &NftIntv,
	new_levels_mask: &[bool],
	new_level_alphabets: &[Vec<Interval>],
	jump_mode: JumpMode,
) -> NftIntv {
	let new_count = new_levels_mask.iter().filter(|&&new| new).count();
	assert!(new_level_alphabets.is_empty() || new_level_alphabets.len() == new_count);
	assert!(
		aut.levels.num_levels > 0 && aut.levels.num_levels <= new_levels_mask.len(),
		"insert_levels(): invalid mask size"
	);
	assert_eq!(
		new_levels_mask.iter().filter(|&&new| !new).count(),
		aut.levels.num_levels,
		"insert_levels(): the mask must hold one false entry per original level"
	);
	if aut.levels.num_levels == new_levels_mask.len() {
		return aut.clone();
	}

	let mut updated_levels = vec![0 as Level; aut.levels.num_levels];
	let mut old_level = 0 as Level;
	let mut new_level = 0 as Level;
	let mut at = new_levels_mask
		.iter()
		.position(|&new| !new)
		.unwrap_or(new_levels_mask.len());
	if new_levels_mask[0] {
		old_level = 1;
		new_level = at as Level + 1;
		at += 1;
	}
	while at < new_levels_mask.len() {
		if !new_levels_mask[at] {
			updated_levels[old_level as usize] = new_level;
			old_level += 1;
		}
		at += 1;
		new_level += 1;
	}

	let new_state_levels: Vec<Level> = aut
		.levels
		.levels
		.iter()
		.map(|&level| updated_levels[level as usize])
		.collect();

	// RepeatSymbol and NoJump retain the next original level; AppendDontCares skips to the next round.
	let mask_size = new_levels_mask.len();
	let next_inner = {
		let mut next_inner = vec![mask_size as Level; mask_size];
		let mut next_level = mask_size as Level;
		for at in (0..mask_size).rev() {
			next_inner[at] = next_level;
			if !new_levels_mask[at] {
				if jump_mode != JumpMode::AppendDontCares {
					next_inner[at] = at as Level + 1;
				}
				next_level = at as Level;
			}
		}
		next_inner
	};

	let mut result = NftIntv {
		// Build the delta only after collecting the transitions.
		delta: IntvDelta::new(),
		initial: aut.initial.clone(),
		final_: aut.final_.clone(),
		levels: crate::nft::Levels {
			levels: new_state_levels,
			num_levels: mask_size,
		},
	};
	let mut transitions: Vec<IntervalTransition> = Vec::with_capacity(aut.delta.num_transitions());

	// Inserted states before the first original level are shared by all intervals leaving that state.
	let mut num_states = aut.num_states();
	let mut state_level_matrix: Vec<Vec<State>> = vec![Vec::new(); num_states];
	let mut add_state = |result: &mut NftIntv, level: Level| -> State {
		let state = num_states as State;
		num_states += 1;
		result.levels.set(state, level);
		state
	};
	let mut get_inner_state = |result: &mut NftIntv,
	                           source: State,
	                           inner_level: Level,
	                           inserted: bool,
	                           old_done: bool|
	 -> State {
		if !old_done && inserted {
			let inner_state_index = (inner_level - result.levels.get(source) - 1) as usize;
			let matrix = &mut state_level_matrix[source as usize];
			if matrix.len() <= inner_state_index {
				matrix.resize((inner_state_index + 1) * 2, State::MAX);
			}
			if matrix[inner_state_index] != State::MAX {
				return matrix[inner_state_index];
			}
			let inner_state = add_state(result, inner_level);
			state_level_matrix[source as usize][inner_state_index] = inner_state;
			return inner_state;
		}
		add_state(result, inner_level)
	};
	let label = |interval: Interval, inserted: bool, old_done: bool| -> Interval {
		if !inserted
			&& (interval.is_epsilon() || jump_mode != JumpMode::AppendDontCares || !old_done)
		{
			interval
		} else {
			Interval::new(DONT_CARE, DONT_CARE)
		}
	};
	let mut append_transition_path = |result: &mut NftIntv,
	                                  original_source: State,
	                                  original_target: State,
	                                  interval: Interval| {
		let mut source = original_source;
		let mut source_level = result.levels.get(original_source);
		let stop_level = if result.levels.get(original_target) == 0 {
			mask_size as Level - 1
		} else {
			result.levels.get(original_target) - 1
		};
		let mut old_done = false;
		// A single EPSILON jump would also consume EPSILON on the inserted wildcard levels.
		let split_epsilon = interval.is_epsilon() && jump_mode == JumpMode::AppendDontCares;
		while source_level < stop_level {
			let inserted = new_levels_mask[source_level as usize];
			let next = if split_epsilon && !inserted {
				source_level + 1
			} else {
				next_inner[source_level as usize]
			};
			if next > stop_level {
				break;
			}
			let inner = get_inner_state(result, original_source, next, inserted, old_done);
			transitions.push(IntervalTransition {
				source,
				interval: label(interval, inserted, old_done),
				target: inner,
			});
			if !inserted {
				old_done = true;
			}
			source = inner;
			source_level = next;
		}
		let inserted = new_levels_mask[source_level as usize];
		transitions.push(IntervalTransition {
			source,
			interval: label(interval, inserted, old_done),
			target: original_target,
		});
	};
	let stop_level_of = |result: &NftIntv, target: State| -> Level {
		if result.levels.get(target) == 0 {
			mask_size as Level - 1
		} else {
			result.levels.get(target) - 1
		}
	};
	let needs_concrete_path =
		|result: &NftIntv, original_source: State, original_target: State, interval: Interval| {
			if interval.lo == interval.hi || jump_mode == JumpMode::AppendDontCares {
				return false;
			}
			let mut source_level = result.levels.get(original_source);
			let stop_level = stop_level_of(result, original_target);
			let mut original_labels = 0;
			while next_inner[source_level as usize] < next_inner[stop_level as usize] {
				original_labels += usize::from(!new_levels_mask[source_level as usize]);
				source_level = next_inner[source_level as usize];
			}
			original_labels += usize::from(!new_levels_mask[source_level as usize]);
			original_labels > 1
		};

	for original_source in 0..aut.num_states() {
		for entry in aut.delta.posts()[original_source].entries() {
			for &original_target in &entry.targets {
				if needs_concrete_path(
					&result,
					original_source as State,
					original_target,
					entry.interval,
				) {
					// The symbol recurs after an inserted state. Only concrete paths can retain that copy:
					// independent interval choices on the two segments would wrongly admit different symbols.
					for symbol in entry.interval.lo..=entry.interval.hi {
						append_transition_path(
							&mut result,
							original_source as State,
							original_target,
							Interval::new(symbol, symbol),
						);
					}
				} else {
					append_transition_path(
						&mut result,
						original_source as State,
						original_target,
						entry.interval,
					);
				}
			}
		}
	}

	result.delta = delta_of_transitions(num_states, transitions);
	result
}

/// `aut` with `new_level` inserted, adding intermediate levels when needed.
///
/// # Panics
/// When the mask or level metadata is inconsistent.
#[must_use]
pub fn insert_level(
	aut: &NftIntv,
	new_level: Level,
	new_level_alphabet: &[Interval],
	jump_mode: JumpMode,
) -> NftIntv {
	let mut mask = vec![false; aut.levels.num_levels + 1];
	if (new_level as usize) < mask.len() {
		mask[new_level as usize] = true;
		let alphabets = if new_level_alphabet.is_empty() {
			Vec::new()
		} else {
			vec![new_level_alphabet.to_vec()]
		};
		insert_levels(aut, &mask, &alphabets, jump_mode)
	} else {
		mask[aut.levels.num_levels] = true;
		mask.resize(new_level as usize + 1, true);
		let alphabets = if new_level_alphabet.is_empty() {
			Vec::new()
		} else {
			let mut alphabets = vec![Vec::new(); new_level as usize - aut.levels.num_levels];
			alphabets.push(new_level_alphabet.to_vec());
			alphabets
		};
		insert_levels(aut, &mask, &alphabets, jump_mode)
	}
}

struct LevelInversion {
	num_levels: usize,
	append_dont_cares: bool,
	new_levels: Vec<Level>,
	transitions: Vec<IntervalTransition>,
	auxiliary: HashMap<(State, State, Level), State>,
}

impl LevelInversion {
	fn add_state(&mut self, level: Level) -> State {
		self.new_levels.push(level);
		(self.new_levels.len() - 1) as State
	}

	fn add_transition(
		&mut self,
		source: State,
		interval: Interval,
		target: State,
		original_jump_is_long: bool,
	) {
		if interval.is_epsilon() || !self.append_dont_cares || !original_jump_is_long {
			self.transitions.push(IntervalTransition {
				source,
				interval,
				target,
			});
			return;
		}
		let aux_level = ((self.new_levels[target as usize] as usize + self.num_levels - 1)
			% self.num_levels) as Level;
		let auxiliary = match self.auxiliary.entry((source, target, aux_level)) {
			Entry::Occupied(entry) => *entry.get(),
			Entry::Vacant(entry) => {
				self.new_levels.push(aux_level);
				let state = (self.new_levels.len() - 1) as State;
				entry.insert(state);
				self.transitions.push(IntervalTransition {
					source,
					interval: Interval::singleton(DONT_CARE),
					target: state,
				});
				state
			}
		};
		self.transitions.push(IntervalTransition {
			source: auxiliary,
			interval,
			target,
		});
	}
}

/// Buckets transitions by source in linear time and builds each source's interval post.
fn delta_of_transitions(num_states: usize, transitions: Vec<IntervalTransition>) -> IntvDelta {
	let mut bucket_ends = vec![0usize; num_states + 1];
	for transition in &transitions {
		bucket_ends[transition.source as usize + 1] += 1;
	}
	for source in 0..num_states {
		bucket_ends[source + 1] += bucket_ends[source];
	}
	let mut by_source = vec![
		IntervalTransition {
			source: 0,
			interval: Interval::default(),
			target: 0,
		};
		transitions.len()
	];
	for transition in transitions {
		let cursor = &mut bucket_ends[transition.source as usize];
		by_source[*cursor] = transition;
		*cursor += 1;
	}
	let mut builder = IntervalPostBuilder::new();
	let mut posts = Vec::with_capacity(num_states);
	let mut begin = 0;
	for end in bucket_ends.into_iter().take(num_states) {
		let group = &mut by_source[begin..end];
		group.sort_unstable();
		let direct = IntervalPost::from_sorted(group.iter().map(|t| (t.interval, t.target)));
		posts.push(direct.unwrap_or_else(|| {
			for transition in group.iter() {
				builder.add(transition.interval, transition.target);
			}
			builder.build()
		}));
		begin = end;
	}
	IntvDelta::from_posts(posts)
}

fn validate_for_inversion(aut: &NftIntv) -> Result<(), InvalidLevels> {
	let num_states = aut.num_states();
	let num_levels = aut.levels.num_levels;
	if aut.levels.len() < num_states {
		return Err(InvalidLevels(format!(
			"invert_levels: the level vector has {} entries for {num_states} states",
			aut.levels.len()
		)));
	}
	for (source, &source_level) in aut.levels.levels.iter().enumerate().take(num_states) {
		if source_level as usize >= num_levels {
			return Err(InvalidLevels(format!(
				"invert_levels: state {source} has level {source_level} outside [0, {num_levels})"
			)));
		}
		if source_level == 0 {
			continue;
		}
		for entry in &aut.delta[source as State] {
			for &target in &entry.targets {
				let target_level = aut.levels.get(target);
				if target_level != 0 && target_level <= source_level {
					return Err(InvalidLevels(format!(
						"invert_levels: the transition {source} -> {target} leads from level {source_level} to level {target_level}; a transition out of an inner state must reach a strictly higher level or level 0"
					)));
				}
			}
		}
	}
	Ok(())
}

fn zero_renaming_and_ends(aut: &NftIntv) -> (Vec<State>, usize, SparseSet, SparseSet) {
	let mut zero_renaming = vec![State::MAX; aut.num_states()];
	let mut num_zero_states: usize = 0;
	for (state, renamed) in zero_renaming.iter_mut().enumerate() {
		if aut.levels.levels[state] == 0 {
			*renamed = num_zero_states as State;
			num_zero_states += 1;
		}
	}
	let mut initial = SparseSet::new();
	for state in &aut.initial {
		initial.insert(zero_renaming[state as usize]);
	}
	let mut final_ = SparseSet::new();
	for state in &aut.final_ {
		final_.insert(zero_renaming[state as usize]);
	}
	(zero_renaming, num_zero_states, initial, final_)
}

fn inner_predecessors(aut: &NftIntv) -> Vec<Vec<State>> {
	let mut predecessors = vec![Vec::new(); aut.num_states()];
	for state in 0..aut.num_states() as State {
		if aut.levels.get(state) == 0 {
			continue;
		}
		for entry in &aut.delta[state] {
			for &target in &entry.targets {
				if aut.levels.get(target) != 0 {
					predecessors[target as usize].push(state);
				}
			}
		}
	}
	predecessors
}

struct InversionScratch {
	forward_stamp: Vec<usize>,
	context_stamp: Vec<usize>,
	context_state: Vec<State>,
	forward_mark: usize,
	context_mark: usize,
	worklist: Vec<State>,
	context_inner: Vec<State>,
	tail_entries: Vec<(State, State)>,
}

impl InversionScratch {
	fn new(num_states: usize) -> Self {
		Self {
			forward_stamp: vec![0; num_states],
			context_stamp: vec![0; num_states],
			context_state: vec![State::MAX; num_states],
			forward_mark: 0,
			context_mark: 0,
			worklist: Vec::new(),
			context_inner: Vec::new(),
			tail_entries: Vec::new(),
		}
	}

	fn forward(&mut self, aut: &NftIntv, head: State) {
		self.forward_mark += 1;
		let mark = self.forward_mark;
		self.tail_entries.clear();
		self.worklist.clear();
		for entry in &aut.delta[head] {
			for &target in &entry.targets {
				if aut.levels.get(target) != 0 && self.forward_stamp[target as usize] != mark {
					self.forward_stamp[target as usize] = mark;
					self.worklist.push(target);
				}
			}
		}
		while let Some(state) = self.worklist.pop() {
			for entry in &aut.delta[state] {
				for &target in &entry.targets {
					if aut.levels.get(target) == 0 {
						self.tail_entries.push((target, state));
					} else if self.forward_stamp[target as usize] != mark {
						self.forward_stamp[target as usize] = mark;
						self.worklist.push(target);
					}
				}
			}
		}
		self.tail_entries.sort_unstable();
		self.tail_entries.dedup();
	}

	fn invert_head(
		&mut self,
		aut: &NftIntv,
		head: State,
		zero_renaming: &[State],
		inversion: &mut LevelInversion,
		inner_predecessors: &[Vec<State>],
	) {
		let num_levels = inversion.num_levels;
		for entry in &aut.delta[head] {
			for &target in &entry.targets {
				if aut.levels.get(target) == 0 {
					inversion.add_transition(
						zero_renaming[head as usize],
						entry.interval,
						zero_renaming[target as usize],
						num_levels > 1,
					);
				}
			}
		}
		self.forward(aut, head);

		// Each (head, tail) context owns its inverted states, keeping unrelated paths separate.
		let mut entry_index = 0;
		while entry_index < self.tail_entries.len() {
			let tail = self.tail_entries[entry_index].0;
			self.context_mark += 1;
			let mark = self.context_mark;
			self.context_inner.clear();
			self.worklist.clear();
			while entry_index < self.tail_entries.len() && self.tail_entries[entry_index].0 == tail
			{
				let state = self.tail_entries[entry_index].1;
				self.context_stamp[state as usize] = mark;
				self.context_inner.push(state);
				self.worklist.push(state);
				entry_index += 1;
			}
			while let Some(state) = self.worklist.pop() {
				for &predecessor in &inner_predecessors[state as usize] {
					if self.forward_stamp[predecessor as usize] == self.forward_mark
						&& self.context_stamp[predecessor as usize] != mark
					{
						self.context_stamp[predecessor as usize] = mark;
						self.context_inner.push(predecessor);
						self.worklist.push(predecessor);
					}
				}
			}

			for &state in &self.context_inner {
				self.context_state[state as usize] =
					inversion.add_state((num_levels - aut.levels.get(state) as usize) as Level);
			}
			for &state in &self.context_inner {
				for entry in &aut.delta[state] {
					for &target in &entry.targets {
						let target_level = aut.levels.get(target);
						if target_level == 0 {
							if target != tail {
								continue;
							}
							inversion.add_transition(
								zero_renaming[head as usize],
								entry.interval,
								self.context_state[state as usize],
								num_levels - aut.levels.get(state) as usize > 1,
							);
						} else if self.context_stamp[target as usize] == mark {
							inversion.add_transition(
								self.context_state[target as usize],
								entry.interval,
								self.context_state[state as usize],
								target_level - aut.levels.get(state) > 1,
							);
						}
					}
				}
			}
			for entry in &aut.delta[head] {
				for &target in &entry.targets {
					let target_level = aut.levels.get(target);
					if target_level != 0 && self.context_stamp[target as usize] == mark {
						inversion.add_transition(
							self.context_state[target as usize],
							entry.interval,
							zero_renaming[tail as usize],
							target_level > 1,
						);
					}
				}
			}
		}
	}
}

/// Inverts tape order directly over interval transitions.
///
/// # Errors
/// When the operand breaks the NFT level invariants.
pub fn invert_levels(aut: &NftIntv, jump_mode: JumpMode) -> Result<NftIntv, InvalidLevels> {
	let num_states = aut.num_states();
	let num_levels = aut.levels.num_levels;
	validate_for_inversion(aut)?;
	let (zero_renaming, num_zero_states, initial, final_) = zero_renaming_and_ends(aut);
	let mut inversion = LevelInversion {
		num_levels,
		append_dont_cares: jump_mode == JumpMode::AppendDontCares,
		new_levels: Vec::with_capacity(num_states),
		transitions: Vec::with_capacity(aut.delta.num_transitions()),
		auxiliary: HashMap::new(),
	};
	inversion.new_levels.resize(num_zero_states, 0);
	let inner_predecessors = inner_predecessors(aut);
	let mut scratch = InversionScratch::new(num_states);
	for head in 0..num_states as State {
		if aut.levels.get(head) == 0 {
			scratch.invert_head(
				aut,
				head,
				&zero_renaming,
				&mut inversion,
				&inner_predecessors,
			);
		}
	}

	Ok(NftIntv {
		delta: delta_of_transitions(inversion.new_levels.len(), inversion.transitions),
		initial,
		final_,
		levels: Levels {
			levels: inversion.new_levels,
			num_levels,
		},
	})
}

/// Applies an interval NFA to one tape, optionally projecting that tape out.
///
/// # Errors
/// When the tape is invalid, no level remains, or composition rejects an operand.
pub fn apply(
	aut: &NftIntv,
	nfa: &NfaIntv,
	level_to_apply_on: Level,
	project_out_applied_level: bool,
	jump_mode: JumpMode,
) -> Result<NftIntv, InvalidComposition> {
	let partition = AlphabetPartition::with_nfa(aut, nfa, &[]);
	let result = partition.to_nft(aut).apply(
		&partition.to_nfa(nfa),
		level_to_apply_on,
		project_out_applied_level,
		jump_mode,
	)?;
	Ok(partition.from_nft(&result))
}

/// Applies a concrete literal to one tape, optionally projecting it out.
///
/// # Errors
/// When the tape is invalid, no level remains, or composition rejects an operand.
pub fn apply_word(
	aut: &NftIntv,
	word: &[Symbol],
	level_to_apply_on: Level,
	project_out_applied_level: bool,
	jump_mode: JumpMode,
) -> Result<NftIntv, InvalidComposition> {
	let intervals: Vec<_> = word
		.iter()
		.map(|&symbol| Interval::singleton(symbol))
		.collect();
	let partition = AlphabetPartition::new(&[aut], &intervals, JumpClasses::Singletons);
	let numbered_word = partition.to_number_word(word);
	let result = partition.to_nft(aut).apply_word(
		&numbered_word,
		level_to_apply_on,
		project_out_applied_level,
		jump_mode,
	)?;
	Ok(partition.from_nft(&result))
}

impl NftIntv {
	/// Applies an interval NFA to one tape of this transducer.
	///
	/// # Errors
	/// When the tape is invalid, no level remains, or composition rejects an operand.
	pub fn apply(
		&self,
		nfa: &NfaIntv,
		level_to_apply_on: Level,
		project_out_applied_level: bool,
		jump_mode: JumpMode,
	) -> Result<NftIntv, InvalidComposition> {
		apply(
			self,
			nfa,
			level_to_apply_on,
			project_out_applied_level,
			jump_mode,
		)
	}

	/// Applies a concrete literal to one tape of this transducer.
	///
	/// # Errors
	/// When the tape is invalid, no level remains, or composition rejects an operand.
	pub fn apply_word(
		&self,
		word: &[Symbol],
		level_to_apply_on: Level,
		project_out_applied_level: bool,
		jump_mode: JumpMode,
	) -> Result<NftIntv, InvalidComposition> {
		apply_word(
			self,
			word,
			level_to_apply_on,
			project_out_applied_level,
			jump_mode,
		)
	}
}
