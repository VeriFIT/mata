//! Direct general composition of NFTs (`src/nft/composition.cc`): aligned rounds over the original operands,
//! without the padded copies and product of the reference pipeline.

use std::collections::HashMap;

use crate::nft::{DONT_CARE, JumpMode, Level, Levels, Nft};
use crate::ops::product::{NO_VALUE, PairMap};
use crate::{Delta, EPSILON, Nfa, SparseSet, State, StatePost, Symbol, SymbolPost};

use super::nft_compose::validate_composition_request;
pub use super::nft_composition::{CompositionNormalization, InvalidComposition};
use super::nft_composition::{CompositionSchedule, Owner};

#[derive(Clone, Copy)]
struct DirectReading {
	is_read: bool,
	has_jumps: bool,
}

/// Whether the direct engine can read `nft` as the reference pipeline does.
fn read_directly(nft: &Nft) -> DirectReading {
	let num_levels = nft.levels.num_levels;
	let mut has_jumps = false;
	for source in 0..nft.num_states() as State {
		let source_level = nft.levels.get(source);
		if source_level as usize >= num_levels {
			return DirectReading {
				is_read: false,
				has_jumps,
			};
		}
		for symbol_post in nft.aut.delta.state_post(source).iter() {
			for &target in &symbol_post.targets {
				let target_level = nft.levels.get(target);
				if target_level as usize >= num_levels
					|| (target_level != 0 && target_level <= source_level)
				{
					return DirectReading {
						is_read: false,
						has_jumps,
					};
				}
				let end = if target_level == 0 {
					num_levels
				} else {
					target_level as usize
				};
				has_jumps |= end != source_level as usize + 1;
			}
		}
	}
	DirectReading {
		is_read: true,
		has_jumps,
	}
}

#[inline]
const fn matches_epsilon(symbol: Symbol) -> bool {
	symbol == EPSILON || symbol == DONT_CARE
}

const ONLY_SYMBOL: u8 = 1;
const ONLY_EPSILON: u8 = 2;
const SYNC_TYPE: u8 = 3;
const CAN_FINISH: u8 = 4;
const CAN_WAIT: u8 = 8;
const FINISHED: u8 = CAN_FINISH | CAN_WAIT;
const ANYTHING: u8 = SYNC_TYPE | FINISHED;

#[inline]
const fn sync_type_of(symbol: Symbol) -> u8 {
	if symbol == EPSILON {
		ONLY_EPSILON
	} else if symbol == DONT_CARE {
		SYNC_TYPE
	} else {
		ONLY_SYMBOL
	}
}

#[inline]
const fn exist_intersection(lhs: u8, rhs: u8) -> bool {
	lhs & rhs != 0
}

#[inline]
const fn exist_synchronization(lhs: u8, rhs: u8) -> bool {
	exist_intersection(lhs, ONLY_SYMBOL) && exist_intersection(rhs, ONLY_SYMBOL)
}

#[inline]
fn synchronization_symbol_bit(symbol: Symbol) -> u64 {
	if symbol == DONT_CARE {
		u64::MAX
	} else {
		1 << ((u64::from(symbol).wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 58)
	}
}

trait ReadGroup {
	fn symbol(&self) -> Symbol;
}

impl ReadGroup for SymbolPost {
	fn symbol(&self) -> Symbol {
		self.symbol
	}
}

/// Pair the sorted reads on a synchronization level. `DONT_CARE` also matches `EPSILON` here (#561).
fn synchronize<G: ReadGroup>(
	lhs_groups: &[G],
	rhs_groups: &[G],
	on_pair: &mut impl FnMut(Symbol, &G, &G),
) {
	let lhs_dont_care = lhs_groups
		.binary_search_by_key(&DONT_CARE, ReadGroup::symbol)
		.ok();
	if let Some(index) = lhs_dont_care {
		for rhs_group in rhs_groups {
			on_pair(rhs_group.symbol(), &lhs_groups[index], rhs_group);
		}
	}
	if let Ok(index) = rhs_groups.binary_search_by_key(&DONT_CARE, ReadGroup::symbol) {
		for lhs_group in lhs_groups {
			if lhs_group.symbol() != DONT_CARE {
				on_pair(lhs_group.symbol(), lhs_group, &rhs_groups[index]);
			}
		}
	}
	let (mut lhs, mut rhs) = (0, 0);
	while lhs < lhs_groups.len() && rhs < rhs_groups.len() {
		let lhs_symbol = lhs_groups[lhs].symbol();
		let rhs_symbol = rhs_groups[rhs].symbol();
		match lhs_symbol.cmp(&rhs_symbol) {
			std::cmp::Ordering::Less => lhs += 1,
			std::cmp::Ordering::Greater => rhs += 1,
			std::cmp::Ordering::Equal => {
				if lhs_symbol != DONT_CARE {
					on_pair(lhs_symbol, &lhs_groups[lhs], &rhs_groups[rhs]);
				}
				lhs += 1;
				rhs += 1;
			}
		}
	}
}

/// What every state can still do in its round, computed backwards over the levels.
struct RoundLookahead {
	facts: Vec<u8>,
	sync_symbols: Vec<u64>,
}

impl RoundLookahead {
	fn new(nft: &Nft, sync_levels: &[Level], num_places: usize, jump_mode: JumpMode) -> Self {
		let num_levels = nft.levels.num_levels;
		let mut facts = vec![ANYTHING; num_places];
		let mut sync_symbols = vec![u64::MAX; nft.num_states()];
		let mut is_sync = vec![false; num_levels];
		for &level in sync_levels {
			is_sync[level as usize] = true;
		}
		let mut first_sync = vec![num_levels; num_levels + 1];
		for level in (0..num_levels).rev() {
			first_sync[level] = if is_sync[level] {
				level
			} else {
				first_sync[level + 1]
			};
		}
		let mut states_by_level = vec![Vec::new(); num_levels];
		for state in 0..nft.num_states() as State {
			let level = nft.levels.get(state) as usize;
			if level < num_levels {
				states_by_level[level].push(state);
			}
		}
		for level in (0..num_levels).rev() {
			for &state in &states_by_level[level] {
				let mut state_facts = 0;
				let mut state_sync_symbols = 0;
				for symbol_post in nft.aut.delta.state_post(state).iter() {
					let later_symbol = if jump_mode == JumpMode::AppendDontCares
						&& symbol_post.symbol != EPSILON
					{
						DONT_CARE
					} else {
						symbol_post.symbol
					};
					for &target in &symbol_post.targets {
						let target_level = nft.levels.get(target) as usize;
						let end = if target_level == 0 {
							num_levels
						} else {
							target_level
						};
						let target_facts = if target_level == 0 {
							FINISHED
						} else {
							facts[target as usize]
						};
						state_facts |= target_facts & CAN_FINISH;
						let reads_sync_first = is_sync[level];
						let reads_sync_later = first_sync[level + 1] < end;
						if (!reads_sync_first || matches_epsilon(symbol_post.symbol))
							&& (!reads_sync_later || matches_epsilon(later_symbol))
							&& target_facts & CAN_WAIT != 0
						{
							state_facts |= CAN_WAIT;
						}
						if reads_sync_first || reads_sync_later {
							if target_facts & CAN_FINISH != 0 {
								let sync_symbol = if reads_sync_first {
									symbol_post.symbol
								} else {
									later_symbol
								};
								state_facts |= sync_type_of(sync_symbol);
								if sync_symbol != EPSILON {
									state_sync_symbols |= synchronization_symbol_bit(sync_symbol);
								}
							}
						} else if first_sync[end] < num_levels {
							state_facts |= target_facts & SYNC_TYPE;
							state_sync_symbols |= sync_symbols[target as usize];
						}
					}
				}
				facts[state as usize] = state_facts;
				sync_symbols[state as usize] = state_sync_symbols;
			}
		}
		Self {
			facts,
			sync_symbols,
		}
	}

	#[inline]
	fn facts_of(&self, place: State) -> u8 {
		self.facts[place as usize]
	}

	#[inline]
	fn sync_type(&self, place: State) -> u8 {
		self.facts_of(place) & SYNC_TYPE
	}

	#[inline]
	fn can_finish(&self, place: State) -> bool {
		self.facts_of(place) & CAN_FINISH != 0
	}

	#[inline]
	fn can_finish_alone(&self, place: State) -> bool {
		self.facts_of(place) & CAN_WAIT != 0
	}

	#[inline]
	fn sync_symbols_of(&self, place: State) -> u64 {
		self.sync_symbols
			.get(place as usize)
			.copied()
			.unwrap_or(u64::MAX)
	}

	#[inline]
	fn may_share_a_symbol(&self, place: State, other: &Self, other_place: State) -> bool {
		self.sync_symbols_of(place) & other.sync_symbols_of(other_place) != 0
	}
}

#[derive(Default)]
struct Cursors {
	first_symbol_post: Vec<usize>,
	of_symbol_post: Vec<State>,
	symbol_post: Vec<(State, usize)>,
	target_ends: Vec<usize>,
	ends_begin: Vec<usize>,
}

impl Cursors {
	fn of(nft: &Nft) -> Self {
		let mut cursors = Self::default();
		let num_levels = nft.levels.num_levels;
		cursors.first_symbol_post.reserve(nft.num_states() + 1);
		for source in 0..nft.num_states() as State {
			cursors.first_symbol_post.push(cursors.of_symbol_post.len());
			let next_level = nft.levels.get(source) as usize + 1;
			for (index, symbol_post) in nft.aut.delta.state_post(source).iter().enumerate() {
				let jumps = symbol_post.targets.iter().any(|&target| {
					let level = nft.levels.get(target) as usize;
					(if level == 0 { num_levels } else { level }) != next_level
				});
				cursors.of_symbol_post.push(State::MAX);
				if jumps {
					cursors.of_symbol_post[index + cursors.first_symbol_post[source as usize]] =
						cursors.symbol_post.len() as State;
					cursors.symbol_post.push((source, index));
				}
			}
		}
		cursors.first_symbol_post.push(cursors.of_symbol_post.len());
		cursors
	}
}

#[derive(Clone, Copy)]
struct ReadRun {
	symbol: Symbol,
	begin: usize,
	end: usize,
}

impl ReadGroup for ReadRun {
	fn symbol(&self) -> Symbol {
		self.symbol
	}
}

#[derive(Clone, Default)]
struct Reads {
	targets: Vec<State>,
	runs: Vec<ReadRun>,
}

/// An operand state or a cursor inside one of its jump transitions.
struct DirectOperand<'a> {
	nft: &'a Nft,
	num_states: usize,
	jump_mode: JumpMode,
	cursors: Cursors,
	lookahead: RoundLookahead,
	next_level: Vec<Level>,
	level_at: Vec<Level>,
	next_read: Vec<usize>,
	read_position: Vec<usize>,
	has_single_transition: Vec<bool>,
	max_jump_span: usize,
}

impl<'a> DirectOperand<'a> {
	fn new(
		nft: &'a Nft,
		contains_jumps: bool,
		schedule: &CompositionSchedule,
		is_lhs: bool,
		sync_levels: &[Level],
		jump_mode: JumpMode,
	) -> Self {
		let num_states = nft.num_states();
		let cursors = if contains_jumps {
			Cursors::of(nft)
		} else {
			Cursors::default()
		};
		let num_places = num_states + cursors.symbol_post.len();
		let lookahead = RoundLookahead::new(nft, sync_levels, num_places, jump_mode);
		let num_positions = schedule.positions.len();
		let mut result = Self {
			nft,
			num_states,
			jump_mode,
			cursors,
			lookahead,
			next_level: vec![0; num_positions],
			level_at: Vec::new(),
			next_read: Vec::new(),
			read_position: Vec::new(),
			has_single_transition: Vec::new(),
			max_jump_span: 0,
		};
		for position in 0..num_positions - 1 {
			let next = schedule.positions[position + 1];
			result.next_level[position] = if is_lhs {
				next.lhs_level
			} else {
				next.rhs_level
			};
		}
		if result.has_jumps() {
			result.read_position = vec![num_positions; nft.levels.num_levels];
			for (position, at) in schedule.positions.iter().enumerate() {
				if Self::reads(schedule, is_lhs, position) {
					let level = if is_lhs { at.lhs_level } else { at.rhs_level };
					result.read_position[level as usize] = position;
				}
			}
			for cursor in 0..result.cursors.symbol_post.len() {
				let (source, post_index) = result.cursors.symbol_post[cursor];
				let mut end = 0;
				for &target in &result.nft.aut.delta.state_post(source)[post_index].targets {
					end = end.max(result.end_of(target));
				}
				result.max_jump_span = result.max_jump_span.max(
					result.read_position[end - 1]
						- result.read_position[result.nft.levels.get(source) as usize]
						+ 1,
				);
			}
		}
		result
	}

	fn prepare_runs(
		&mut self,
		schedule: &CompositionSchedule,
		is_lhs: bool,
		follows_single_moves: bool,
	) {
		let num_positions = schedule.positions.len();
		self.level_at = vec![0; num_positions];
		self.next_read = vec![num_positions; num_positions + 1];
		for position in (0..num_positions).rev() {
			let at = schedule.positions[position];
			self.level_at[position] = if is_lhs { at.lhs_level } else { at.rhs_level };
			self.next_read[position] = if Self::reads(schedule, is_lhs, position) {
				position
			} else {
				self.next_read[position + 1]
			};
		}
		self.find_cursor_ends();
		if follows_single_moves {
			self.has_single_transition = (0..self.num_states as State)
				.map(|state| {
					let post = self.nft.aut.delta.state_post(state);
					post.len() == 1 && post[0].targets.len() == 1
				})
				.collect();
		}
	}

	fn max_num_places(nft: &Nft) -> usize {
		nft.num_states()
			+ (0..nft.num_states() as State)
				.map(|state| nft.aut.delta.state_post(state).len())
				.sum::<usize>()
	}

	#[inline]
	fn num_places(&self) -> usize {
		self.num_states + self.cursors.symbol_post.len()
	}

	#[inline]
	fn has_jumps(&self) -> bool {
		!self.cursors.symbol_post.is_empty()
	}

	#[inline]
	fn is_state(&self, place: State) -> bool {
		(place as usize) < self.num_states
	}

	#[inline]
	fn has_single_transition(&self, state: State) -> bool {
		self.has_single_transition[state as usize]
	}

	fn next_change(&self, place: State, position: usize) -> usize {
		let read = self.next_read[position];
		if self.is_state(place) {
			return read;
		}
		debug_assert!(read < self.next_level.len());
		let cursor = place as usize - self.num_states;
		let level = self.level_at[read] as usize;
		let ends = &self.cursors.target_ends
			[self.cursors.ends_begin[cursor]..self.cursors.ends_begin[cursor + 1]];
		let next_end = ends.partition_point(|&end| end <= level);
		debug_assert!(next_end < ends.len());
		self.read_position[ends[next_end] - 1]
	}

	#[inline]
	fn symbol_inside(&self, symbol_post: &SymbolPost) -> Symbol {
		if self.jump_mode == JumpMode::AppendDontCares && symbol_post.symbol != EPSILON {
			DONT_CARE
		} else {
			symbol_post.symbol
		}
	}

	#[inline]
	fn cursor_symbol(&self, place: State) -> Symbol {
		let (source, index) = self.cursor_of(place);
		self.symbol_inside(&self.nft.aut.delta.state_post(source)[index])
	}

	fn may_read_once(&self, place: State, position: usize) -> bool {
		if self.is_state(place) {
			return self.has_single_transition(place);
		}
		let cursor = place as usize - self.num_states;
		let ends = &self.cursors.target_ends
			[self.cursors.ends_begin[cursor]..self.cursors.ends_begin[cursor + 1]];
		let (source, index) = self.cursor_of(place);
		ends.binary_search(&(self.level_at[position] as usize + 1))
			.is_err()
			|| self.nft.aut.delta.state_post(source)[index].targets.len() == 1
	}

	fn single_read_symbol(&self, place: State) -> Symbol {
		if self.is_state(place) {
			self.nft.aut.delta.state_post(place)[0].symbol
		} else {
			self.cursor_symbol(place)
		}
	}

	fn may_read_once_matching(&self, place: State, symbol: Symbol) -> bool {
		if !self.is_state(place) || symbol == DONT_CARE {
			return false;
		}
		let post = self.nft.aut.delta.state_post(place);
		let num_targets = [symbol, DONT_CARE]
			.iter()
			.filter_map(|&matching| post.find(matching))
			.map(|post| post.targets.len())
			.sum::<usize>();
		num_targets <= 1
	}

	fn for_each_read(
		&self,
		place: State,
		position: usize,
		on_read: &mut impl FnMut(Symbol, State),
	) {
		let next_level = self.next_level[position];
		if self.is_state(place) {
			for (index, symbol_post) in self.nft.aut.delta.state_post(place).iter().enumerate() {
				self.read_symbol_post(place, index, symbol_post.symbol, next_level, on_read);
			}
		} else {
			let (source, index) = self.cursor_of(place);
			let symbol = self.symbol_inside(&self.nft.aut.delta.state_post(source)[index]);
			self.read_symbol_post(source, index, symbol, next_level, on_read);
		}
	}

	fn read_grouped(&self, place: State, position: usize, reads: &mut Reads) {
		reads.targets.clear();
		reads.runs.clear();
		self.for_each_read(place, position, &mut |symbol, target| {
			if reads.runs.last().is_none_or(|run| run.symbol != symbol) {
				reads.runs.push(ReadRun {
					symbol,
					begin: reads.targets.len(),
					end: reads.targets.len(),
				});
			}
			reads.targets.push(target);
			reads.runs.last_mut().expect("just pushed").end += 1;
		});
	}

	fn for_each_symbol_read(
		&self,
		place: State,
		position: usize,
		symbol: Symbol,
		on_read: &mut impl FnMut(State),
	) {
		let next_level = self.next_level[position];
		if self.is_state(place) {
			if let Ok(index) = self.nft.aut.delta.state_post(place).search(symbol) {
				self.read_symbol_post(place, index, symbol, next_level, &mut |_, target| {
					on_read(target);
				});
			}
		} else {
			let (source, index) = self.cursor_of(place);
			if self.symbol_inside(&self.nft.aut.delta.state_post(source)[index]) == symbol {
				self.read_symbol_post(source, index, symbol, next_level, &mut |_, target| {
					on_read(target);
				});
			}
		}
	}

	fn read_symbol_post(
		&self,
		source: State,
		post_index: usize,
		symbol: Symbol,
		next_level: Level,
		on_read: &mut impl FnMut(Symbol, State),
	) {
		let symbol_post = &self.nft.aut.delta.state_post(source)[post_index];
		if !self.has_jumps() {
			for &target in &symbol_post.targets {
				on_read(symbol, target);
			}
			return;
		}
		let mut goes_on = false;
		for &target in &symbol_post.targets {
			let target_level = self.nft.levels.get(target);
			if target_level == next_level {
				on_read(symbol, target);
			} else if next_level != 0 && (target_level == 0 || target_level > next_level) {
				goes_on = true;
			}
		}
		if goes_on {
			on_read(symbol, self.cursor(source, post_index));
		}
	}

	#[inline]
	fn end_of(&self, target: State) -> usize {
		let level = self.nft.levels.get(target) as usize;
		if level == 0 {
			self.nft.levels.num_levels
		} else {
			level
		}
	}

	fn find_cursor_ends(&mut self) {
		for cursor in 0..self.cursors.symbol_post.len() {
			let begin = self.cursors.target_ends.len();
			self.cursors.ends_begin.push(begin);
			let (source, index) = self.cursors.symbol_post[cursor];
			for &target in &self.nft.aut.delta.state_post(source)[index].targets {
				self.cursors.target_ends.push(self.end_of(target));
			}
			self.cursors.target_ends[begin..].sort_unstable();
			let mut unique = begin;
			for read in begin..self.cursors.target_ends.len() {
				if read == begin
					|| self.cursors.target_ends[read] != self.cursors.target_ends[unique - 1]
				{
					self.cursors.target_ends[unique] = self.cursors.target_ends[read];
					unique += 1;
				}
			}
			self.cursors.target_ends.truncate(unique);
		}
		self.cursors.ends_begin.push(self.cursors.target_ends.len());
	}

	fn cursor(&self, source: State, post_index: usize) -> State {
		let cursor = self.cursors.of_symbol_post
			[self.cursors.first_symbol_post[source as usize] + post_index];
		debug_assert_ne!(cursor, State::MAX);
		self.num_states as State + cursor
	}

	#[inline]
	fn cursor_of(&self, place: State) -> (State, usize) {
		self.cursors.symbol_post[place as usize - self.num_states]
	}

	#[inline]
	fn reads(schedule: &CompositionSchedule, is_lhs: bool, position: usize) -> bool {
		let owner = schedule.positions[position].owner;
		owner == Owner::Sync || owner == (if is_lhs { Owner::Lhs } else { Owner::Rhs })
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EpsilonFilterMode {
	LhsMayMoveAlone = 0,
	RhsMovedAlone = 1,
}

#[allow(
	clippy::enum_variant_names,
	reason = "libmata's action names distinguish the silent and moving side"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EpsilonFilterAction {
	SilentLhsOnlyMove,
	NonSilentLhsOnlyMove,
	SilentRhsOnlyMove,
	NonSilentRhsOnlyMove,
}

fn epsilon_filter_step(
	mode: EpsilonFilterMode,
	action: EpsilonFilterAction,
	lhs_has_silent_move: bool,
	lhs_gets_stuck: bool,
) -> Option<EpsilonFilterMode> {
	if matches!(
		action,
		EpsilonFilterAction::NonSilentLhsOnlyMove | EpsilonFilterAction::NonSilentRhsOnlyMove
	) {
		return Some(EpsilonFilterMode::LhsMayMoveAlone);
	}
	if action == EpsilonFilterAction::SilentLhsOnlyMove {
		return (mode != EpsilonFilterMode::RhsMovedAlone)
			.then_some(EpsilonFilterMode::LhsMayMoveAlone);
	}
	if mode == EpsilonFilterMode::RhsMovedAlone {
		return Some(mode);
	}
	if lhs_gets_stuck {
		return None;
	}
	Some(if lhs_has_silent_move {
		EpsilonFilterMode::RhsMovedAlone
	} else {
		EpsilonFilterMode::LhsMayMoveAlone
	})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Mode {
	Both = 0,
	LhsAlone = 1,
	RhsAlone = 2,
}

const NUMBER_OF_MODES: usize = 3;
const NUMBER_OF_OWNERS: usize = 3;
const NUMBER_OF_EPSILON_FILTER_MODES: usize = 2;
const MIN_RUN_SPAN: usize = 16;

#[derive(Clone, Copy)]
struct Configuration {
	lhs: State,
	rhs: State,
	layer: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Step {
	symbol: Symbol,
	lhs: State,
	rhs: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RunEnd {
	lhs: State,
	rhs: State,
	position: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RunStart {
	symbol: Symbol,
	lhs: State,
	rhs: State,
	position: usize,
	mode: Mode,
}

/// The reachable aligned configurations of the two original operands.
struct DirectGeneralComposer<'a> {
	lhs: DirectOperand<'a>,
	rhs: DirectOperand<'a>,
	schedule: &'a CompositionSchedule,
	num_positions: usize,
	jump_mode: JumpMode,
	follows_runs: bool,
	lhs_alone_action: EpsilonFilterAction,
	rhs_alone_action: EpsilonFilterAction,
	num_filter_modes: usize,
	num_layers: usize,
	is_sync_ahead: Vec<bool>,
	is_lhs_done: Vec<bool>,
	is_rhs_done: Vec<bool>,
	is_projected: Vec<bool>,
	result_level: Vec<Level>,
	num_result_levels: Level,
	next_of_owner: [Vec<usize>; NUMBER_OF_OWNERS],
	next_kept_of_owner: [Vec<usize>; NUMBER_OF_OWNERS],
	same_flags_until: Vec<usize>,
	last_kept: Vec<usize>,
	configurations: PairMap,
	configuration_of: Vec<Configuration>,
	levels: Vec<Level>,
	initial: SparseSet,
	final_: SparseSet,
	posts: Vec<StatePost>,
	moves: Vec<(Symbol, State)>,
	chain_moves: Vec<(Symbol, State)>,
	steps: Vec<Step>,
	next_steps: Vec<Step>,
	run_steps: Vec<Step>,
	level_moves: Vec<(Symbol, State, State)>,
	run_cache: HashMap<RunStart, Option<RunEnd>>,
	run_cache_origins: Vec<RunStart>,
	lhs_reads: Vec<Reads>,
	rhs_reads: Vec<Reads>,
}

impl<'a> DirectGeneralComposer<'a> {
	#[allow(
		clippy::too_many_arguments,
		reason = "the C++ constructor takes the same composition parameters"
	)]
	#[allow(
		clippy::too_many_lines,
		reason = "all schedule-derived tables are initialized together"
	)]
	fn new(
		lhs: &'a Nft,
		rhs: &'a Nft,
		lhs_has_jumps: bool,
		rhs_has_jumps: bool,
		schedule: &'a CompositionSchedule,
		lhs_sync_levels: &[Level],
		rhs_sync_levels: &[Level],
		project_out_sync_levels: bool,
		jump_mode: JumpMode,
	) -> Self {
		let lhs_operand = DirectOperand::new(
			lhs,
			lhs_has_jumps,
			schedule,
			true,
			lhs_sync_levels,
			jump_mode,
		);
		let rhs_operand = DirectOperand::new(
			rhs,
			rhs_has_jumps,
			schedule,
			false,
			rhs_sync_levels,
			jump_mode,
		);
		let num_positions = schedule.positions.len();
		let follows_runs = lhs_operand.max_jump_span.max(rhs_operand.max_jump_span) >= MIN_RUN_SPAN;
		let lhs_alone_action = if lhs.levels.num_levels == lhs_sync_levels.len() {
			EpsilonFilterAction::SilentLhsOnlyMove
		} else {
			EpsilonFilterAction::NonSilentLhsOnlyMove
		};
		let rhs_alone_action = if rhs.levels.num_levels == rhs_sync_levels.len() {
			EpsilonFilterAction::SilentRhsOnlyMove
		} else {
			EpsilonFilterAction::NonSilentRhsOnlyMove
		};
		let num_filter_modes = if lhs_alone_action == EpsilonFilterAction::SilentLhsOnlyMove
			&& rhs_alone_action == EpsilonFilterAction::SilentRhsOnlyMove
		{
			NUMBER_OF_EPSILON_FILTER_MODES
		} else {
			1
		};
		let num_layers = num_filter_modes + NUMBER_OF_MODES * (num_positions - 1);
		let configurations = PairMap::new(
			lhs_operand.num_places() * num_layers,
			rhs_operand.num_places(),
		);
		let mut result = Self {
			lhs: lhs_operand,
			rhs: rhs_operand,
			schedule,
			num_positions,
			jump_mode,
			follows_runs,
			lhs_alone_action,
			rhs_alone_action,
			num_filter_modes,
			num_layers,
			is_sync_ahead: vec![false; num_positions + 1],
			is_lhs_done: vec![true; num_positions + 1],
			is_rhs_done: vec![true; num_positions + 1],
			is_projected: vec![false; num_positions],
			result_level: vec![0; num_positions],
			num_result_levels: 0,
			next_of_owner: std::array::from_fn(|_| Vec::new()),
			next_kept_of_owner: std::array::from_fn(|_| Vec::new()),
			same_flags_until: Vec::new(),
			last_kept: Vec::new(),
			configurations,
			configuration_of: Vec::new(),
			levels: Vec::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
			posts: Vec::new(),
			moves: Vec::new(),
			chain_moves: Vec::new(),
			steps: Vec::new(),
			next_steps: Vec::new(),
			run_steps: Vec::new(),
			level_moves: Vec::new(),
			run_cache: HashMap::new(),
			run_cache_origins: Vec::new(),
			lhs_reads: vec![Reads::default(); num_positions],
			rhs_reads: vec![Reads::default(); num_positions],
		};
		assert!(num_positions > 1);
		for position in (0..num_positions).rev() {
			let owner = schedule.positions[position].owner;
			result.is_sync_ahead[position] =
				owner == Owner::Sync || result.is_sync_ahead[position + 1];
			result.is_lhs_done[position] = owner == Owner::Rhs && result.is_lhs_done[position + 1];
			result.is_rhs_done[position] = owner == Owner::Lhs && result.is_rhs_done[position + 1];
		}
		for position in 0..num_positions {
			result.is_projected[position] =
				project_out_sync_levels && schedule.positions[position].owner == Owner::Sync;
			result.result_level[position] = result.num_result_levels;
			if !result.is_projected[position] {
				result.num_result_levels += 1;
			}
		}
		assert!(result.num_result_levels > 0);
		if !follows_runs {
			return result;
		}
		result
			.lhs
			.prepare_runs(schedule, true, jump_mode != JumpMode::NoJump);
		result
			.rhs
			.prepare_runs(schedule, false, jump_mode != JumpMode::NoJump);
		for next in &mut result.next_of_owner {
			*next = vec![num_positions; num_positions + 1];
		}
		for next in &mut result.next_kept_of_owner {
			*next = vec![num_positions; num_positions + 1];
		}
		result.same_flags_until = vec![0; num_positions];
		for position in (0..num_positions).rev() {
			for owner in 0..NUMBER_OF_OWNERS {
				result.next_of_owner[owner][position] = result.next_of_owner[owner][position + 1];
				result.next_kept_of_owner[owner][position] =
					result.next_kept_of_owner[owner][position + 1];
			}
			let owner = schedule.positions[position].owner as usize;
			result.next_of_owner[owner][position] = position;
			if !result.is_projected[position] {
				result.next_kept_of_owner[owner][position] = position;
			}
			let has_same_flags = position + 1 < num_positions
				&& result.is_sync_ahead[position] == result.is_sync_ahead[position + 1]
				&& result.is_lhs_done[position] == result.is_lhs_done[position + 1]
				&& result.is_rhs_done[position] == result.is_rhs_done[position + 1];
			result.same_flags_until[position] = if has_same_flags {
				result.same_flags_until[position + 1]
			} else {
				position
			};
		}
		result.last_kept = vec![num_positions; num_positions];
		for position in 0..num_positions {
			if !result.is_projected[position] {
				result.last_kept[position] = position;
			} else if position > 0 {
				result.last_kept[position] = result.last_kept[position - 1];
			}
		}
		result
	}

	fn fits(lhs: &Nft, rhs: &Nft, num_positions: usize) -> bool {
		let num_layers = NUMBER_OF_EPSILON_FILTER_MODES + NUMBER_OF_MODES * (num_positions - 1);
		DirectOperand::max_num_places(lhs) < (State::MAX as usize - 1) / num_layers
			&& DirectOperand::max_num_places(rhs) < State::MAX as usize
	}

	fn compose(mut self) -> Nft {
		for lhs_initial in &self.lhs.nft.aut.initial {
			for rhs_initial in &self.rhs.nft.aut.initial {
				let state = self.intern(
					lhs_initial,
					rhs_initial,
					self.start_layer(EpsilonFilterMode::LhsMayMoveAlone),
					0,
				);
				self.initial.insert(state);
			}
		}
		let mut source = 0;
		while source < self.configuration_of.len() as State {
			self.expand(source);
			source += 1;
		}
		Nft {
			aut: Nfa {
				delta: Delta::from_posts(self.posts),
				initial: self.initial,
				final_: self.final_,
			},
			levels: Levels {
				num_levels: self.num_result_levels as usize,
				levels: self.levels,
			},
		}
	}

	#[inline]
	fn start_layer(&self, filter_mode: EpsilonFilterMode) -> usize {
		debug_assert!((filter_mode as usize) < self.num_filter_modes);
		filter_mode as usize
	}

	#[inline]
	fn inner_layer(&self, position: usize, mode: Mode) -> usize {
		debug_assert!(0 < position && position < self.num_positions);
		self.num_filter_modes + NUMBER_OF_MODES * (position - 1) + mode as usize
	}

	fn intern(&mut self, lhs: State, rhs: State, layer: usize, level: Level) -> State {
		let row = lhs * self.num_layers as State + layer as State;
		let existing = self.configurations.get(row, rhs);
		if existing != NO_VALUE {
			return existing;
		}
		let state = self.configuration_of.len() as State;
		self.configurations.insert(row, rhs, state);
		self.configuration_of
			.push(Configuration { lhs, rhs, layer });
		self.levels.push(level);
		self.posts.push(StatePost::new());
		if layer < self.num_filter_modes
			&& self.lhs.nft.aut.final_.contains(lhs)
			&& self.rhs.nft.aut.final_.contains(rhs)
		{
			self.final_.insert(state);
		}
		state
	}

	fn read_level_into(&mut self, lhs_place: State, rhs_place: State, position: usize, mode: Mode) {
		self.level_moves.clear();
		let owner = self.schedule.positions[position].owner;
		match owner {
			Owner::Lhs => {
				if mode == Mode::RhsAlone {
					self.level_moves.push((EPSILON, lhs_place, rhs_place));
					return;
				}
				let level_moves = &mut self.level_moves;
				self.lhs
					.for_each_read(lhs_place, position, &mut |symbol, lhs_target| {
						level_moves.push((symbol, lhs_target, rhs_place));
					});
				return;
			}
			Owner::Rhs => {
				if mode == Mode::LhsAlone {
					self.level_moves.push((EPSILON, lhs_place, rhs_place));
					return;
				}
				let level_moves = &mut self.level_moves;
				self.rhs
					.for_each_read(rhs_place, position, &mut |symbol, rhs_target| {
						level_moves.push((symbol, lhs_place, rhs_target));
					});
				return;
			}
			Owner::Sync => {}
		}
		if mode == Mode::LhsAlone {
			let level_moves = &mut self.level_moves;
			for symbol in [DONT_CARE, EPSILON] {
				self.lhs
					.for_each_symbol_read(lhs_place, position, symbol, &mut |lhs_target| {
						level_moves.push((EPSILON, lhs_target, rhs_place));
					});
			}
			return;
		}
		if mode == Mode::RhsAlone {
			let level_moves = &mut self.level_moves;
			for symbol in [DONT_CARE, EPSILON] {
				self.rhs
					.for_each_symbol_read(rhs_place, position, symbol, &mut |rhs_target| {
						level_moves.push((EPSILON, lhs_place, rhs_target));
					});
			}
			return;
		}
		if !self.lhs.has_jumps() && !self.rhs.has_jumps() {
			let lhs_post = self.lhs.nft.aut.delta.state_post(lhs_place);
			let rhs_post = self.rhs.nft.aut.delta.state_post(rhs_place);
			let level_moves = &mut self.level_moves;
			synchronize(lhs_post, rhs_post, &mut |symbol, lhs, rhs| {
				for &lhs_target in &lhs.targets {
					for &rhs_target in &rhs.targets {
						level_moves.push((symbol, lhs_target, rhs_target));
					}
				}
			});
			return;
		}
		self.lhs
			.read_grouped(lhs_place, position, &mut self.lhs_reads[position]);
		if self.lhs_reads[position].runs.is_empty() {
			return;
		}
		self.rhs
			.read_grouped(rhs_place, position, &mut self.rhs_reads[position]);
		let mut pairs = Vec::new();
		synchronize(
			&self.lhs_reads[position].runs,
			&self.rhs_reads[position].runs,
			&mut |symbol, lhs, rhs| {
				pairs.push((symbol, *lhs, *rhs));
			},
		);
		for (symbol, lhs_run, rhs_run) in pairs {
			for lhs_index in lhs_run.begin..lhs_run.end {
				for rhs_index in rhs_run.begin..rhs_run.end {
					self.level_moves.push((
						symbol,
						self.lhs_reads[position].targets[lhs_index],
						self.rhs_reads[position].targets[rhs_index],
					));
				}
			}
		}
	}

	fn can_finish(&self, lhs_state: State, rhs_state: State, position: usize, mode: Mode) -> bool {
		match mode {
			Mode::Both => {
				if self.is_sync_ahead[position] {
					let lhs_sync = self.lhs.lookahead.sync_type(lhs_state);
					let rhs_sync = self.rhs.lookahead.sync_type(rhs_state);
					return exist_intersection(lhs_sync, rhs_sync)
						&& (!exist_synchronization(lhs_sync, rhs_sync)
							|| (exist_intersection(lhs_sync, ONLY_EPSILON)
								&& exist_intersection(rhs_sync, ONLY_EPSILON))
							|| self.lhs.lookahead.may_share_a_symbol(
								lhs_state,
								&self.rhs.lookahead,
								rhs_state,
							));
				}
				(self.is_lhs_done[position] || self.lhs.lookahead.can_finish(lhs_state))
					&& (self.is_rhs_done[position] || self.rhs.lookahead.can_finish(rhs_state))
			}
			Mode::LhsAlone => {
				self.is_lhs_done[position] || self.lhs.lookahead.can_finish_alone(lhs_state)
			}
			Mode::RhsAlone => {
				self.is_rhs_done[position] || self.rhs.lookahead.can_finish_alone(rhs_state)
			}
		}
	}

	fn filter_mode_after(&self, mode: Mode, lhs_state: State) -> EpsilonFilterMode {
		if mode != Mode::RhsAlone {
			return EpsilonFilterMode::LhsMayMoveAlone;
		}
		epsilon_filter_step(
			EpsilonFilterMode::LhsMayMoveAlone,
			self.rhs_alone_action,
			self.lhs_alone_action == EpsilonFilterAction::SilentLhsOnlyMove
				&& self.lhs.lookahead.can_finish_alone(lhs_state),
			false,
		)
		.expect("a fresh RHS-alone round is accepted")
	}

	fn symbol_on(
		&self,
		owner: Owner,
		lhs_place: State,
		rhs_place: State,
		mode: Mode,
	) -> Option<Symbol> {
		match owner {
			Owner::Lhs => {
				return Some(if mode == Mode::RhsAlone {
					EPSILON
				} else {
					self.lhs.cursor_symbol(lhs_place)
				});
			}
			Owner::Rhs => {
				return Some(if mode == Mode::LhsAlone {
					EPSILON
				} else {
					self.rhs.cursor_symbol(rhs_place)
				});
			}
			Owner::Sync => {}
		}
		if mode != Mode::Both {
			let symbol = if mode == Mode::LhsAlone {
				self.lhs.cursor_symbol(lhs_place)
			} else {
				self.rhs.cursor_symbol(rhs_place)
			};
			return matches_epsilon(symbol).then_some(EPSILON);
		}
		let lhs_symbol = self.lhs.cursor_symbol(lhs_place);
		let rhs_symbol = self.rhs.cursor_symbol(rhs_place);
		if lhs_symbol == DONT_CARE {
			Some(rhs_symbol)
		} else if rhs_symbol == DONT_CARE || lhs_symbol == rhs_symbol {
			Some(lhs_symbol)
		} else {
			None
		}
	}

	fn may_have_single_move(
		&self,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
		symbol: Option<Symbol>,
	) -> bool {
		let owner = self.schedule.positions[position].owner;
		let lhs_reads = mode != Mode::RhsAlone && owner != Owner::Rhs;
		let rhs_reads = mode != Mode::LhsAlone && owner != Owner::Lhs;
		let lhs_reads_once = !lhs_reads || self.lhs.may_read_once(lhs_place, position);
		let rhs_reads_once = !rhs_reads || self.rhs.may_read_once(rhs_place, position);
		let emits = |emitted| symbol.is_none_or(|symbol| symbol == emitted);
		if lhs_reads && rhs_reads {
			if lhs_reads_once && rhs_reads_once {
				let lhs_symbol = self.lhs.single_read_symbol(lhs_place);
				let rhs_symbol = self.rhs.single_read_symbol(rhs_place);
				if lhs_symbol == DONT_CARE {
					return emits(rhs_symbol);
				}
				return (rhs_symbol != DONT_CARE && lhs_symbol != rhs_symbol) || emits(lhs_symbol);
			}
			if lhs_reads_once {
				let lhs_symbol = self.lhs.single_read_symbol(lhs_place);
				return self.rhs.may_read_once_matching(rhs_place, lhs_symbol) && emits(lhs_symbol);
			}
			if rhs_reads_once {
				let rhs_symbol = self.rhs.single_read_symbol(rhs_place);
				return self.lhs.may_read_once_matching(lhs_place, rhs_symbol) && emits(rhs_symbol);
			}
			return false;
		}
		if !lhs_reads_once || !rhs_reads_once {
			return false;
		}
		if owner == Owner::Sync {
			return emits(EPSILON);
		}
		if lhs_reads {
			return emits(self.lhs.single_read_symbol(lhs_place));
		}
		if rhs_reads {
			return emits(self.rhs.single_read_symbol(rhs_place));
		}
		emits(EPSILON)
	}

	fn finish_run(&mut self, symbol: Option<Symbol>, end: Option<RunEnd>) -> Option<RunEnd> {
		if symbol.is_some() {
			for origin in self.run_cache_origins.drain(..) {
				if end.is_none() || origin.position <= end.expect("checked").position {
					self.run_cache.entry(origin).or_insert(end);
				}
			}
		}
		end
	}

	#[allow(
		clippy::too_many_lines,
		reason = "run following mirrors one C++ function with its cache cases"
	)]
	fn follow_run(
		&mut self,
		mut lhs_place: State,
		mut rhs_place: State,
		mut position: usize,
		mode: Mode,
		symbol: Option<Symbol>,
	) -> Option<RunEnd> {
		self.run_cache_origins.clear();
		if let Some(symbol) = symbol {
			let start = RunStart {
				symbol,
				lhs: lhs_place,
				rhs: rhs_place,
				position,
				mode,
			};
			if let Some(cached) = self.run_cache.get(&start) {
				return *cached;
			}
		}
		let mut stop = RunEnd {
			lhs: lhs_place,
			rhs: rhs_place,
			position,
		};
		while position < self.num_positions {
			if let Some(symbol) = symbol {
				self.run_cache_origins.push(RunStart {
					symbol,
					lhs: lhs_place,
					rhs: rhs_place,
					position,
					mode,
				});
			}
			let is_kept = !self.is_projected[position];
			if is_kept {
				stop = RunEnd {
					lhs: lhs_place,
					rhs: rhs_place,
					position,
				};
			}
			let mut end = self.next_change(lhs_place, rhs_place, position, mode);
			if end > position {
				if position + 1 < self.num_positions {
					if !self.can_finish(lhs_place, rhs_place, position + 1, mode) {
						return self.finish_run(symbol, None);
					}
					end = end.min(self.same_flags_until[position + 1]);
				}
				let mut symbol_change = end;
				for owner in 0..NUMBER_OF_OWNERS {
					if self.next_of_owner[owner][position] >= end {
						continue;
					}
					let owner = match owner {
						0 => Owner::Lhs,
						1 => Owner::Rhs,
						_ => Owner::Sync,
					};
					let Some(emitted) = self.symbol_on(owner, lhs_place, rhs_place, mode) else {
						return self.finish_run(symbol, None);
					};
					if symbol.is_some_and(|symbol| emitted != symbol) {
						symbol_change =
							symbol_change.min(self.next_kept_of_owner[owner as usize][position]);
					}
				}
				if let Some(symbol) = symbol {
					for skipped in position + 1..end {
						self.run_cache_origins.push(RunStart {
							symbol,
							lhs: lhs_place,
							rhs: rhs_place,
							position: skipped,
							mode,
						});
					}
				}
				if symbol_change < end {
					return self.finish_run(
						symbol,
						Some(RunEnd {
							lhs: lhs_place,
							rhs: rhs_place,
							position: symbol_change,
						}),
					);
				}
				let kept = self.last_kept[end - 1];
				if kept < self.num_positions && kept >= position {
					stop = RunEnd {
						lhs: lhs_place,
						rhs: rhs_place,
						position: kept,
					};
				}
				position = end;
				continue;
			}
			if symbol.is_none()
				|| !self.may_have_single_move(
					lhs_place,
					rhs_place,
					position,
					mode,
					if is_kept { symbol } else { None },
				) {
				return self.finish_run(symbol, Some(stop));
			}
			self.run_steps.clear();
			self.read_steps(
				Step {
					symbol: EPSILON,
					lhs: lhs_place,
					rhs: rhs_place,
				},
				position,
				mode,
				true,
			);
			self.run_steps.sort_unstable();
			self.run_steps.dedup();
			if self.run_steps.is_empty() {
				return self.finish_run(symbol, None);
			}
			if self.run_steps.len() > 1
				|| (is_kept && self.run_steps[0].symbol != symbol.expect("checked"))
			{
				return self.finish_run(symbol, Some(stop));
			}
			lhs_place = self.run_steps[0].lhs;
			rhs_place = self.run_steps[0].rhs;
			position += 1;
		}
		self.finish_run(
			symbol,
			Some(RunEnd {
				lhs: lhs_place,
				rhs: rhs_place,
				position: self.num_positions,
			}),
		)
	}

	fn read_steps(&mut self, step: Step, position: usize, mode: Mode, into_run_steps: bool) {
		let is_kept = !self.is_projected[position];
		self.read_level_into(step.lhs, step.rhs, position, mode);
		for index in 0..self.level_moves.len() {
			let (symbol, lhs_target, rhs_target) = self.level_moves[index];
			if position + 1 == self.num_positions
				|| self.can_finish(lhs_target, rhs_target, position + 1, mode)
			{
				let next = Step {
					symbol: if is_kept { symbol } else { step.symbol },
					lhs: lhs_target,
					rhs: rhs_target,
				};
				if into_run_steps {
					self.run_steps.push(next);
				} else {
					self.next_steps.push(next);
				}
			}
		}
	}

	fn read_kept_level(
		&mut self,
		lhs_place: State,
		rhs_place: State,
		mut position: usize,
		mode: Mode,
	) {
		self.steps.clear();
		self.steps.push(Step {
			symbol: EPSILON,
			lhs: lhs_place,
			rhs: rhs_place,
		});
		let mut has_read_kept_level = false;
		while position < self.num_positions && !self.steps.is_empty() {
			let is_kept = !self.is_projected[position];
			if is_kept && has_read_kept_level {
				break;
			}
			self.next_steps.clear();
			for index in 0..self.steps.len() {
				let step = self.steps[index];
				self.read_steps(step, position, mode, false);
			}
			has_read_kept_level |= is_kept;
			self.next_steps.sort_unstable();
			self.next_steps.dedup();
			std::mem::swap(&mut self.steps, &mut self.next_steps);
			position += 1;
		}
		if self.follows_runs && position != self.num_positions && self.jump_mode != JumpMode::NoJump
		{
			for index in 0..self.steps.len() {
				let step = self.steps[index];
				if let Some(end) =
					self.follow_run_of_move(step.symbol, step.lhs, step.rhs, position, mode)
				{
					let target = self.intern_run_end(end, mode);
					self.moves.push((step.symbol, target));
				}
			}
			return;
		}
		for index in 0..self.steps.len() {
			let step = self.steps[index];
			let target = self.intern_run_end(
				RunEnd {
					lhs: step.lhs,
					rhs: step.rhs,
					position,
				},
				mode,
			);
			self.moves.push((step.symbol, target));
		}
	}

	fn run_of_move(
		&mut self,
		symbol: Symbol,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) -> Option<RunEnd> {
		if !self.follows_runs
			|| position == self.num_positions
			|| self.jump_mode == JumpMode::NoJump
		{
			return Some(RunEnd {
				lhs: lhs_place,
				rhs: rhs_place,
				position,
			});
		}
		self.follow_run_of_move(symbol, lhs_place, rhs_place, position, mode)
	}

	fn follow_run_of_move(
		&mut self,
		symbol: Symbol,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) -> Option<RunEnd> {
		let run_symbol = if self.jump_mode == JumpMode::RepeatSymbol || symbol == EPSILON {
			symbol
		} else {
			DONT_CARE
		};
		if self.branches_from_state(lhs_place, rhs_place, position, mode) {
			return Some(RunEnd {
				lhs: lhs_place,
				rhs: rhs_place,
				position,
			});
		}
		self.follow_run(lhs_place, rhs_place, position, mode, Some(run_symbol))
	}

	fn next_change(
		&self,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) -> usize {
		if self.reads_from_state(lhs_place, rhs_place, position, mode) {
			return position;
		}
		let mut change = self.num_positions;
		if mode != Mode::RhsAlone {
			change = self.lhs.next_change(lhs_place, position);
		}
		if mode != Mode::LhsAlone {
			change = change.min(self.rhs.next_change(rhs_place, position));
		}
		change
	}

	fn reads_from_state(
		&self,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) -> bool {
		let owner = self.schedule.positions[position].owner;
		(mode != Mode::RhsAlone && owner != Owner::Rhs && self.lhs.is_state(lhs_place))
			|| (mode != Mode::LhsAlone && owner != Owner::Lhs && self.rhs.is_state(rhs_place))
	}

	fn branches_from_state(
		&self,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) -> bool {
		let owner = self.schedule.positions[position].owner;
		let lhs_reads = mode != Mode::RhsAlone && owner != Owner::Rhs;
		let rhs_reads = mode != Mode::LhsAlone && owner != Owner::Lhs;
		let lhs_branches =
			lhs_reads && self.lhs.is_state(lhs_place) && !self.lhs.has_single_transition(lhs_place);
		let rhs_branches =
			rhs_reads && self.rhs.is_state(rhs_place) && !self.rhs.has_single_transition(rhs_place);
		if lhs_reads && rhs_reads {
			lhs_branches && rhs_branches
		} else {
			lhs_branches || rhs_branches
		}
	}

	fn intern_run_end(&mut self, end: RunEnd, mode: Mode) -> State {
		if end.position == self.num_positions {
			let layer = self.start_layer(self.filter_mode_after(mode, end.lhs));
			self.intern(end.lhs, end.rhs, layer, 0)
		} else {
			let layer = self.inner_layer(end.position, mode);
			self.intern(end.lhs, end.rhs, layer, self.result_level[end.position])
		}
	}

	fn add_chain_state(&mut self, level: Level) -> State {
		let state = self.configuration_of.len() as State;
		self.configuration_of.push(Configuration {
			lhs: self.chain_moves.len() as State,
			rhs: 0,
			layer: self.num_layers,
		});
		self.chain_moves.push((EPSILON, State::MAX));
		self.levels.push(level);
		self.posts.push(StatePost::new());
		state
	}

	fn next_kept(&self, position: usize) -> usize {
		self.next_kept_of_owner[0][position]
			.min(self.next_kept_of_owner[1][position])
			.min(self.next_kept_of_owner[2][position])
	}

	fn read_stretch(
		&mut self,
		lhs_place: State,
		rhs_place: State,
		mut position: usize,
		mode: Mode,
		stop: usize,
	) {
		let mut chain_move = None;
		loop {
			let symbol = self
				.symbol_on(
					self.schedule.positions[position].owner,
					lhs_place,
					rhs_place,
					mode,
				)
				.expect("a stretch has a move on every level");
			let next = self.next_kept(position + 1);
			let Some(end) = self.run_of_move(symbol, lhs_place, rhs_place, next, mode) else {
				return;
			};
			let leaves_stretch = end.position >= stop;
			let target = if leaves_stretch {
				self.intern_run_end(end, mode)
			} else {
				self.add_chain_state(self.result_level[end.position])
			};
			if let Some(chain_move) = chain_move {
				self.chain_moves[chain_move] = (symbol, target);
			} else {
				self.moves.push((symbol, target));
			}
			if leaves_stretch {
				return;
			}
			chain_move = Some(self.chain_moves.len() - 1);
			position = end.position;
		}
	}

	fn read_inner_level(
		&mut self,
		lhs_place: State,
		rhs_place: State,
		position: usize,
		mode: Mode,
	) {
		if self.reads_from_state(lhs_place, rhs_place, position, mode) {
			self.read_kept_level(lhs_place, rhs_place, position, mode);
			return;
		}
		let Some(stretch) = self.follow_run(lhs_place, rhs_place, position, mode, None) else {
			return;
		};
		if stretch.position > position {
			self.read_stretch(lhs_place, rhs_place, position, mode, stretch.position);
		} else {
			self.read_kept_level(lhs_place, rhs_place, position, mode);
		}
	}

	fn expand(&mut self, source: State) {
		let Configuration {
			lhs: lhs_state,
			rhs: rhs_state,
			layer,
		} = self.configuration_of[source as usize];
		self.moves.clear();
		if layer < self.num_filter_modes {
			let filter_mode = if layer == 0 {
				EpsilonFilterMode::LhsMayMoveAlone
			} else {
				EpsilonFilterMode::RhsMovedAlone
			};
			if self.can_finish(lhs_state, rhs_state, 0, Mode::Both) {
				self.read_kept_level(lhs_state, rhs_state, 0, Mode::Both);
			}
			if self.lhs.lookahead.can_finish_alone(lhs_state)
				&& epsilon_filter_step(filter_mode, self.lhs_alone_action, false, false).is_some()
			{
				self.read_kept_level(lhs_state, rhs_state, 0, Mode::LhsAlone);
			}
			if self.rhs.lookahead.can_finish_alone(rhs_state) {
				self.read_kept_level(lhs_state, rhs_state, 0, Mode::RhsAlone);
			}
		} else if layer == self.num_layers {
			let move_ = self.chain_moves[lhs_state as usize];
			if move_.1 != State::MAX {
				self.moves.push(move_);
			}
		} else {
			let inner = layer - self.num_filter_modes;
			let position = inner / NUMBER_OF_MODES + 1;
			let mode = match inner % NUMBER_OF_MODES {
				0 => Mode::Both,
				1 => Mode::LhsAlone,
				_ => Mode::RhsAlone,
			};
			if self.follows_runs {
				self.read_inner_level(lhs_state, rhs_state, position, mode);
			} else {
				self.read_kept_level(lhs_state, rhs_state, position, mode);
			}
		}
		if self.moves.is_empty() {
			return;
		}
		self.moves.sort_unstable();
		self.moves.dedup();
		let mut post = StatePost::new();
		for &(symbol, target) in &self.moves {
			if post.last().is_none_or(|last| last.symbol != symbol) {
				post.push(SymbolPost::new(symbol));
			}
			post.last_mut()
				.expect("just pushed")
				.targets
				.push_back(target);
		}
		self.posts[source as usize] = post;
	}
}

/// The body of `compose_general_direct` for a validated request.
#[allow(
	clippy::too_many_lines,
	reason = "the direct engine and its dispatch mirror one C++ algorithm"
)]
pub(crate) fn compose_directly(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Option<Nft> {
	let schedule = CompositionSchedule::new(
		lhs.levels.num_levels,
		rhs.levels.num_levels,
		lhs_sync_levels,
		rhs_sync_levels,
	);
	// The reference pipeline also synchronizes the waiting loops of a single aligned level.
	if schedule.positions.len() == 1 {
		return None;
	}
	let lhs_reading = read_directly(lhs);
	if !lhs_reading.is_read {
		return None;
	}
	let rhs_reading = read_directly(rhs);
	if !rhs_reading.is_read || !DirectGeneralComposer::fits(lhs, rhs, schedule.positions.len()) {
		return None;
	}
	let mut result = DirectGeneralComposer::new(
		lhs,
		rhs,
		lhs_reading.has_jumps,
		rhs_reading.has_jumps,
		&schedule,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
	)
	.compose();
	if project_out_sync_levels || normalization == CompositionNormalization::Trim {
		result.trim();
	}
	if normalization == CompositionNormalization::Full {
		if jump_mode == JumpMode::NoJump {
			result.remove_epsilon(EPSILON);
		}
		result.trim();
		result = super::nft_reduce::reduce(&result);
	}
	Some(result)
}

/// Direct general composition, or `None` where the reference pipeline is required.
///
/// # Errors
///
/// When the composition request is invalid (see `compose_general_reference`).
pub fn compose_general_direct(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<Option<Nft>, InvalidComposition> {
	validate_composition_request(
		"compose_general_direct",
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
	)?;
	Ok(compose_directly(
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		normalization,
	))
}

/// General composition: the direct engine where it applies, otherwise the reference pipeline.
///
/// # Errors
///
/// When the composition request or an operand is invalid.
pub fn compose_general(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_levels: &[Level],
	rhs_sync_levels: &[Level],
	project_out_sync_levels: bool,
	jump_mode: JumpMode,
	normalization: CompositionNormalization,
) -> Result<Nft, InvalidComposition> {
	validate_composition_request(
		"compose_general",
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
	)?;
	if let Some(result) = compose_directly(
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		normalization,
	) {
		return Ok(result);
	}
	super::nft_composition::compose_general_reference(
		lhs,
		rhs,
		lhs_sync_levels,
		rhs_sync_levels,
		project_out_sync_levels,
		jump_mode,
		normalization,
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::nft_inclusion;

	fn whole_round(symbol: Symbol, num_levels: usize) -> Nft {
		let mut aut = Nft::with_states(2, num_levels);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(1);
		aut.aut.add_transition(0, symbol, 1);
		aut
	}

	fn one_level(symbol: Symbol) -> Nft {
		let mut aut = Nft::with_states(1, 1);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(0);
		aut.aut.add_transition(0, symbol, 0);
		aut
	}

	#[test]
	fn long_jump_runs_preserve_both_jump_modes() {
		for (input_symbol, synchronized) in [
			(7, 7),
			(DONT_CARE, 7),
			(DONT_CARE, EPSILON),
			(EPSILON, EPSILON),
		] {
			for jump_mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
				let lhs = whole_round(input_symbol, 18);
				let rhs = one_level(synchronized);
				let result = compose_general_direct(
					&lhs,
					&rhs,
					&[0],
					&[0],
					false,
					jump_mode,
					CompositionNormalization::Trim,
				)
				.expect("valid composition")
				.expect("direct composition applies");
				let reference = super::super::nft_composition::compose_general_reference(
					&lhs,
					&rhs,
					&[0],
					&[0],
					false,
					jump_mode,
					CompositionNormalization::Trim,
				)
				.unwrap();
				assert!(nft_inclusion::are_equivalent(&result, &reference, jump_mode).unwrap());
			}
		}
	}

	#[test]
	fn projected_synchronization_consumes_epsilon_and_dont_care() {
		for sync_symbol in [EPSILON, DONT_CARE] {
			let mut lhs = Nft::with_states(2, 2);
			lhs.levels.set(1, 1);
			lhs.aut.initial.insert(0);
			lhs.aut.final_.insert(0);
			lhs.aut.add_transition(0, 9, 1);
			lhs.aut.add_transition(1, sync_symbol, 0);
			let rhs = one_level(EPSILON);
			let result = compose_general_direct(
				&lhs,
				&rhs,
				&[1],
				&[0],
				true,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.expect("valid composition")
			.expect("direct composition applies");
			let reference = super::super::nft_composition::compose_general_reference(
				&lhs,
				&rhs,
				&[1],
				&[0],
				true,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.unwrap();
			assert_eq!(result.levels.num_levels, 1);
			assert!(nft_inclusion::are_equivalent(&result, &reference, JumpMode::NoJump).unwrap());
		}
	}

	#[test]
	fn nonprojected_synchronization_allows_independent_rounds() {
		let mut lhs = Nft::with_states(2, 2);
		lhs.levels.set(1, 1);
		lhs.aut.initial.insert(0);
		lhs.aut.final_.insert(0);
		lhs.aut.add_transition(0, DONT_CARE, 1);
		lhs.aut.add_transition(1, 4, 0);
		let mut rhs = Nft::with_states(2, 2);
		rhs.levels.set(1, 1);
		rhs.aut.initial.insert(0);
		rhs.aut.final_.insert(0);
		rhs.aut.add_transition(0, EPSILON, 1);
		rhs.aut.add_transition(1, 5, 0);
		let result = compose_general_direct(
			&lhs,
			&rhs,
			&[0],
			&[0],
			false,
			JumpMode::NoJump,
			CompositionNormalization::Trim,
		)
		.expect("valid composition")
		.expect("direct composition applies");

		let reference = super::super::nft_composition::compose_general_reference(
			&lhs,
			&rhs,
			&[0],
			&[0],
			false,
			JumpMode::NoJump,
			CompositionNormalization::Trim,
		)
		.unwrap();
		assert!(nft_inclusion::are_equivalent(&result, &reference, JumpMode::NoJump).unwrap());
	}

	#[test]
	fn multiple_synchronization_levels_wait_independently() {
		let mut lhs = Nft::with_states(5, 4);
		for (state, level) in [(1, 1), (2, 2), (3, 3)] {
			lhs.levels.set(state, level);
		}
		lhs.aut.initial.insert(0);
		lhs.aut.final_.insert(0);
		for (source, symbol, target) in [(0, 3, 1), (1, EPSILON, 2), (2, 4, 3), (3, EPSILON, 0)] {
			lhs.aut.add_transition(source, symbol, target);
		}
		let mut rhs = Nft::with_states(3, 3);
		rhs.levels.set(1, 1);
		rhs.levels.set(2, 2);
		rhs.aut.initial.insert(0);
		rhs.aut.final_.insert(0);
		for (source, symbol, target) in [(0, EPSILON, 1), (1, 5, 2), (2, EPSILON, 0)] {
			rhs.aut.add_transition(source, symbol, target);
		}
		for project_out in [false, true] {
			let result = compose_general_direct(
				&lhs,
				&rhs,
				&[1, 3],
				&[0, 2],
				project_out,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.expect("valid composition")
			.expect("direct composition applies");
			let reference = super::super::nft_composition::compose_general_reference(
				&lhs,
				&rhs,
				&[1, 3],
				&[0, 2],
				project_out,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.unwrap();
			assert!(nft_inclusion::are_equivalent(&result, &reference, JumpMode::NoJump).unwrap());
		}
	}

	#[test]
	fn a_single_aligned_level_needs_the_reference_pipeline() {
		let lhs = one_level(EPSILON);
		let rhs = one_level(EPSILON);
		assert!(
			compose_general_direct(
				&lhs,
				&rhs,
				&[0],
				&[0],
				false,
				JumpMode::NoJump,
				CompositionNormalization::Trim,
			)
			.unwrap()
			.is_none()
		);
		let dispatched = compose_general(
			&lhs,
			&rhs,
			&[0],
			&[0],
			false,
			JumpMode::NoJump,
			CompositionNormalization::Trim,
		)
		.unwrap();
		let reference = super::super::nft_composition::compose_general_reference(
			&lhs,
			&rhs,
			&[0],
			&[0],
			false,
			JumpMode::NoJump,
			CompositionNormalization::Trim,
		)
		.unwrap();
		assert!(nft_inclusion::are_equivalent(&dispatched, &reference, JumpMode::NoJump).unwrap());
	}
}
