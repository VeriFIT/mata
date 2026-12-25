//! Single-synchronization NFT composition (libmata's `compose_fast`).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};

use crate::nft::{DONT_CARE, JumpMode, Level, Nft};
use crate::sync_iter::SyncIter;
use crate::{EPSILON, SmallStateSet, SparseSet, State, StatePost, Symbol, SymbolPost};

use super::nft_normalize::{GeneratedKind, GeneratedStates, normalize_generated};
use super::nft_structural::revert;
use super::product::{NO_VALUE, PairMap};

const NO_STATE: State = State::MAX;
const ROUND_END_SHARING_STATES: usize = 1 << 12;
const INITIAL_DIRECTION_BUDGET: usize = 1 << 16;

const SYNC_UNDEFINED: u8 = 0;
const SYNC_SYMBOL: u8 = 1;
const SYNC_EPSILON: u8 = 2;
const SYNC_UNDER_COMPUTATION: u8 = 4;

/// Collects the targets of one symbol post. They mostly come in increasing order; the others are inserted in
/// place while the post is short, and appended to a long post, which is sorted once in the end.
struct SymbolPostBuilder {
	symbol_post: SymbolPost,
	unordered: bool,
}

impl SymbolPostBuilder {
	/// Inserting in place moves half of the targets on average.
	const MAX_SIZE_TO_INSERT_IN_PLACE: usize = 1024;

	#[inline]
	fn new(symbol: Symbol) -> Self {
		Self {
			symbol_post: SymbolPost::new(symbol),
			unordered: false,
		}
	}

	#[inline]
	fn insert(&mut self, target: State) {
		let targets = &mut self.symbol_post.targets;
		if targets.last().is_none_or(|&last| last < target) {
			targets.push_unordered(target);
		} else {
			self.insert_out_of_order(target);
		}
	}

	#[inline(never)]
	fn insert_out_of_order(&mut self, target: State) {
		let targets = &mut self.symbol_post.targets;
		if targets.len() < Self::MAX_SIZE_TO_INSERT_IN_PLACE {
			targets.insert(target);
		} else if targets.last() != Some(&target) {
			targets.push_unordered(target);
			self.unordered = true;
		}
	}

	#[inline]
	fn is_empty(&self) -> bool {
		self.symbol_post.targets.is_empty()
	}

	#[inline]
	fn build(mut self) -> SymbolPost {
		if self.unordered {
			self.symbol_post.targets.sort_and_dedup();
		}
		self.symbol_post
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum EpsilonFilterMode {
	LhsMayMoveAlone,
	RhsMovedAlone,
}

#[derive(Clone, Copy)]
enum EpsilonFilterAction {
	SilentLhsOnlyMove,
	SilentRhsOnlyMove,
}

fn epsilon_filter_step(
	mode: EpsilonFilterMode,
	action: EpsilonFilterAction,
	lhs_has_a_silent_lhs_only_move: bool,
	lhs_gets_stuck_without_moving: bool,
) -> Option<EpsilonFilterMode> {
	use EpsilonFilterAction as Action;
	use EpsilonFilterMode as Mode;
	match action {
		Action::SilentLhsOnlyMove => {
			(mode == Mode::LhsMayMoveAlone).then_some(Mode::LhsMayMoveAlone)
		}
		Action::SilentRhsOnlyMove => {
			if mode == Mode::RhsMovedAlone {
				Some(Mode::RhsMovedAlone)
			} else if lhs_gets_stuck_without_moving {
				None
			} else if lhs_has_a_silent_lhs_only_move {
				Some(Mode::RhsMovedAlone)
			} else {
				Some(Mode::LhsMayMoveAlone)
			}
		}
	}
}

#[inline]
fn exist_intersection(lhs: u8, rhs: u8) -> bool {
	lhs & rhs != 0
}

#[inline]
fn exist_synchronization(lhs: u8, rhs: u8) -> bool {
	exist_intersection(lhs, SYNC_SYMBOL) && exist_intersection(rhs, SYNC_SYMBOL)
}

fn synchronization_symbol_bit(symbol: Symbol) -> u64 {
	if symbol == DONT_CARE {
		return u64::MAX;
	}
	1 << (u64::from(symbol).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58)
}

pub(super) trait Operand {
	const READS_JUMPS: bool;
	const IS_PLAIN: bool = false;

	fn num_states(&self) -> usize;
	fn num_levels(&self) -> usize;
	fn level(&self, state: State) -> Level;
	fn post(&self, state: State) -> &StatePost;
	fn initial(&self) -> &SparseSet;
	fn final_(&self) -> &SparseSet;
	fn jump_mode(&self) -> JumpMode;
	fn jumps_after_sync(&self) -> bool;
	fn as_nft(&self) -> Option<&Nft> {
		None
	}

	fn end_of(&self, target: State) -> usize {
		let level = self.level(target);
		if level == 0 {
			self.num_levels()
		} else {
			level as usize
		}
	}
}

impl Operand for Nft {
	const READS_JUMPS: bool = false;
	const IS_PLAIN: bool = true;

	fn num_states(&self) -> usize {
		self.num_states()
	}
	fn num_levels(&self) -> usize {
		self.levels.num_levels
	}
	fn level(&self, state: State) -> Level {
		self.levels.get(state)
	}
	fn post(&self, state: State) -> &StatePost {
		self.aut.delta.state_post(state)
	}
	fn initial(&self) -> &SparseSet {
		&self.aut.initial
	}
	fn final_(&self) -> &SparseSet {
		&self.aut.final_
	}
	fn jump_mode(&self) -> JumpMode {
		JumpMode::NoJump
	}
	fn jumps_after_sync(&self) -> bool {
		false
	}
	fn as_nft(&self) -> Option<&Nft> {
		Some(self)
	}
}

/// The jump-reading view of an operand. Cursors are numbered immediately after the operand states, separately for
/// every source post and in the same order as libmata discovers the two cursor kinds.
pub(crate) struct CursorOperand<'a> {
	nft: &'a Nft,
	owned_posts: Vec<Option<StatePost>>,
	levels: Vec<Level>,
	jump_mode: JumpMode,
	has_jumps: bool,
	jumps_after_sync: bool,
}

impl<'a> CursorOperand<'a> {
	pub(crate) fn new(
		nft: &'a Nft,
		jump_mode: JumpMode,
		sync_level: Level,
	) -> Result<Self, String> {
		debug_assert_ne!(jump_mode, JumpMode::NoJump);
		let num_states = nft.num_states();
		let num_levels = nft.levels.num_levels;
		let mut levels = nft.levels.levels.clone();
		levels.resize(num_states, 0);
		let mut operand = CursorOperand {
			nft,
			owned_posts: vec![None; num_states],
			levels,
			jump_mode,
			has_jumps: false,
			jumps_after_sync: false,
		};
		for source in 0..num_states as State {
			let source_level = operand.levels[source as usize];
			let state_post = nft.aut.delta.state_post(source);
			let mut needs_own_post = false;
			for symbol_post in state_post.iter() {
				for &target in &symbol_post.targets {
					let end = if operand.levels[target as usize] == 0 {
						num_levels
					} else {
						operand.levels[target as usize] as usize
					};
					if end <= source_level as usize {
						return Err(format!(
							"compose_fast: the transition {source} -{}-> {target} goes from level {source_level} back to level {end}.",
							symbol_post.symbol
						));
					}
					if end > source_level as usize + 1
						&& !(symbol_post.symbol == EPSILON
							&& end == num_levels
							&& source_level == 0)
					{
						operand.has_jumps = true;
						operand.jumps_after_sync |= source_level == sync_level + 1;
						needs_own_post |= source_level <= sync_level && end > sync_level as usize;
					}
				}
			}
			if !needs_own_post {
				continue;
			}

			let mut own_post = StatePost::new();
			for symbol_post in state_post.iter() {
				let cursor_symbol =
					if jump_mode == JumpMode::RepeatSymbol || symbol_post.symbol == EPSILON {
						symbol_post.symbol
					} else {
						DONT_CARE
					};
				let mut own_symbol_post = SymbolPost::new(symbol_post.symbol);
				let mut sync_cursor_post = SymbolPost::new(cursor_symbol);
				let mut next_cursor_post = SymbolPost::new(cursor_symbol);
				for &target in &symbol_post.targets {
					let end = if operand.levels[target as usize] == 0 {
						num_levels
					} else {
						operand.levels[target as usize] as usize
					};
					let is_jump = end > source_level as usize + 1
						&& !(symbol_post.symbol == EPSILON
							&& end == num_levels
							&& source_level == 0);
					let needs_cursor =
						is_jump && source_level <= sync_level && end > sync_level as usize;
					if !needs_cursor {
						own_symbol_post.targets.push_back(target);
					} else if end == sync_level as usize + 1 {
						sync_cursor_post.targets.push_back(target);
					} else {
						operand.jumps_after_sync |= end > sync_level as usize + 2;
						next_cursor_post.targets.push_back(target);
					}
				}
				if !next_cursor_post.targets.is_empty() {
					let next_cursor = operand.add_cursor(sync_level + 1, next_cursor_post);
					if source_level == sync_level {
						own_symbol_post.targets.push_back(next_cursor);
					} else {
						sync_cursor_post.targets.push_back(next_cursor);
					}
				}
				if !sync_cursor_post.targets.is_empty() {
					let cursor = operand.add_cursor(sync_level, sync_cursor_post);
					own_symbol_post.targets.push_back(cursor);
				}
				own_post.push(own_symbol_post);
			}
			operand.owned_posts[source as usize] = Some(own_post);
		}
		Ok(operand)
	}

	fn add_cursor(&mut self, level: Level, symbol_post: SymbolPost) -> State {
		let cursor = self.levels.len() as State;
		self.levels.push(level);
		let mut post = StatePost::new();
		post.push(symbol_post);
		self.owned_posts.push(Some(post));
		cursor
	}
	pub(crate) fn has_jumps(&self) -> bool {
		self.has_jumps
	}
}

impl Operand for CursorOperand<'_> {
	const READS_JUMPS: bool = true;

	fn num_states(&self) -> usize {
		self.levels.len()
	}
	fn num_levels(&self) -> usize {
		self.nft.levels.num_levels
	}
	fn level(&self, state: State) -> Level {
		self.levels[state as usize]
	}
	fn post(&self, state: State) -> &StatePost {
		match &self.owned_posts[state as usize] {
			Some(post) => post,
			None => self.nft.aut.delta.state_post(state),
		}
	}
	fn initial(&self) -> &SparseSet {
		&self.nft.aut.initial
	}
	fn final_(&self) -> &SparseSet {
		&self.nft.aut.final_
	}
	fn jump_mode(&self) -> JumpMode {
		self.jump_mode
	}
	fn jumps_after_sync(&self) -> bool {
		self.jumps_after_sync
	}
}

fn has_fast_epsilon_move<O: Operand>(nft: &O, state: State) -> bool {
	if nft.num_levels() == 1 {
		return false;
	}
	let post = nft.post(state);
	let Some(last) = post.last() else {
		return false;
	};
	last.symbol == EPSILON && last.targets.iter().any(|&target| nft.level(target) == 0)
}

fn can_move_alone<O: Operand>(nft: &O) -> bool {
	nft.num_levels() == 1
		|| (0..nft.num_states() as State).any(|state| nft.post(state).find(EPSILON).is_some())
}

/// Lazily computed synchronization types and conservative symbol signatures.
struct SynchronizationProperties<'a, O: Operand> {
	nft: &'a O,
	sync_level: Level,
	sync_types: Vec<u8>,
	sync_symbols: Vec<u64>,
	computed: Vec<bool>,
	stack: Vec<State>,
}

impl<'a, O: Operand> SynchronizationProperties<'a, O> {
	fn new(nft: &'a O, sync_level: Level) -> Self {
		let num_states = nft.num_states();
		SynchronizationProperties {
			nft,
			sync_level,
			sync_types: vec![SYNC_UNDEFINED; num_states],
			sync_symbols: vec![0; num_states],
			computed: vec![false; num_states],
			stack: Vec::new(),
		}
	}

	fn sync_type(&mut self, state: State) -> u8 {
		if !self.computed[state as usize] {
			self.compute_from(state);
		}
		self.sync_types[state as usize]
	}

	fn may_share_a_symbol(&mut self, state: State, other: &mut Self, other_state: State) -> bool {
		if !self.computed[state as usize] {
			self.compute_from(state);
		}
		if !other.computed[other_state as usize] {
			other.compute_from(other_state);
		}
		self.sync_symbols[state as usize] & other.sync_symbols[other_state as usize] != 0
	}

	fn compute_from(&mut self, root: State) {
		let nft = self.nft;
		let mut stack = std::mem::take(&mut self.stack);
		stack.push(root);
		while let Some(state) = stack.pop() {
			let index = state as usize;
			if self.computed[index] {
				continue;
			}
			let state_level = nft.level(state);
			let state_post = nft.post(state);
			let current = self.sync_types[index];
			debug_assert!(current == SYNC_UNDEFINED || current == SYNC_UNDER_COMPUTATION);
			if current == SYNC_UNDER_COMPUTATION {
				let mut sync_type = SYNC_UNDEFINED;
				let mut sync_symbols = 0;
				for symbol_post in state_post.iter() {
					for &target in &symbol_post.targets {
						if symbol_post.symbol == EPSILON
							&& nft.num_levels() != 1
							&& nft.level(target) == 0
						{
							continue;
						}
						let target = target as usize;
						debug_assert!(self.computed[target]);
						sync_type |= self.sync_types[target];
						sync_symbols |= self.sync_symbols[target];
					}
				}
				self.sync_types[index] = sync_type;
				self.sync_symbols[index] = sync_symbols;
				self.computed[index] = true;
				continue;
			}
			if state_level > self.sync_level {
				self.computed[index] = true;
				continue;
			}
			if state_level == self.sync_level {
				let mut sync_type = SYNC_UNDEFINED;
				if let Some(epsilon_post) = state_post.find(EPSILON) {
					let has_not_only_fast_epsilon = state_level != 0
						|| nft.num_levels() == 1
						|| epsilon_post
							.targets
							.iter()
							.any(|&target| nft.level(target) != 0);
					if has_not_only_fast_epsilon {
						sync_type = SYNC_EPSILON;
					}
					if state_post.len() > 1 {
						sync_type |= SYNC_SYMBOL;
					}
				} else if !state_post.is_empty() {
					sync_type = SYNC_SYMBOL;
				}
				self.sync_types[index] = sync_type;
				self.sync_symbols[index] = state_post
					.iter()
					.filter(|post| post.symbol != EPSILON)
					.fold(0, |bits, post| {
						bits | synchronization_symbol_bit(post.symbol)
					});
				self.computed[index] = true;
				continue;
			}

			self.sync_types[index] = SYNC_UNDER_COMPUTATION;
			stack.push(state);
			for symbol_post in state_post.iter() {
				for &target in &symbol_post.targets {
					if symbol_post.symbol == EPSILON
						&& nft.num_levels() != 1
						&& nft.level(target) == 0
					{
						continue;
					}
					debug_assert_ne!(self.sync_types[target as usize], SYNC_UNDER_COMPUTATION);
					if !self.computed[target as usize] {
						stack.push(target);
					}
				}
			}
		}
		self.stack = stack;
	}
}

#[derive(Clone, Copy)]
struct CompositionKey {
	lhs_state: State,
	rhs_state: State,
	composition_state: State,
	mode: EpsilonFilterMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct WaitingKey {
	stationary: State,
	running: State,
	result_level: Level,
	mode: EpsilonFilterMode,
	is_lhs_waiting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RoundEndSharing {
	NotApplicable,
	Deferred,
	Disabled,
	Enabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PaddingSuffixKey {
	target: State,
	path_length: usize,
	source_level: Level,
	kind: GeneratedKind,
}

struct SameMoveRepresentatives<'a> {
	nft: &'a Nft,
	representative: Vec<State>,
	by_move: HashMap<(State, Symbol), State>,
}

impl<'a> SameMoveRepresentatives<'a> {
	fn new(nft: &'a Nft) -> Self {
		debug_assert_eq!(nft.levels.num_levels, 2);
		SameMoveRepresentatives {
			nft,
			representative: vec![NO_STATE; nft.num_states()],
			by_move: HashMap::new(),
		}
	}

	fn representative(&mut self, state: State) -> State {
		let cached = self.representative[state as usize];
		if cached != NO_STATE {
			return cached;
		}
		let post = self.nft.aut.delta.state_post(state);
		let mut representative = state;
		if self.nft.levels.get(state) != 0
			&& post.len() == 1
			&& post[0].targets.len() == 1
			&& !self.nft.aut.initial.contains(state)
			&& !self.nft.aut.final_.contains(state)
		{
			representative = *self
				.by_move
				.entry((post[0].targets[0], post[0].symbol))
				.or_insert(state);
		}
		self.representative[state as usize] = representative;
		representative
	}
}

struct CopyContext<'a, O: Operand> {
	nft: &'a O,
	sync_level: Level,
	copy_level: Level,
	composition_level: Level,
	stationary_state: State,
	stationary_level: Level,
	is_copy_lhs: bool,
	mode: EpsilonFilterMode,
	handle_in_place: bool,
}

struct FastComposer<'a, O: Operand, const USE_FILTER: bool> {
	lhs: &'a O,
	rhs: &'a O,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	lhs_props: SynchronizationProperties<'a, O>,
	rhs_props: SynchronizationProperties<'a, O>,
	result: Nft,
	generated: Option<GeneratedStates>,
	composition_storage: PairMap<false>,
	rhs_moved_alone_storage: Option<PairMap<false>>,
	waiting_state_storage: HashMap<WaitingKey, State>,
	padding_suffix_storage: HashMap<PaddingSuffixKey, State>,
	worklist: VecDeque<CompositionKey>,
	waiting: Vec<(State, State)>,
	chains_epsilon_in_one_jump: bool,
	round_end_sharing: RoundEndSharing,
	rhs_representatives: Option<SameMoveRepresentatives<'a>>,
	single_pair_round_ends: Option<PairMap<false>>,
	round_end_states: HashMap<Vec<State>, State>,
	round_end_pairs: Vec<(State, State)>,
	round_end_key: Vec<State>,
}

impl<'a, O: Operand, const USE_FILTER: bool> FastComposer<'a, O, USE_FILTER> {
	fn new(
		lhs: &'a O,
		rhs: &'a O,
		lhs_sync_level: Level,
		rhs_sync_level: Level,
		project_out: bool,
		record_generated: bool,
	) -> Self {
		let result_levels = lhs.num_levels() + rhs.num_levels() - if project_out { 2 } else { 1 };
		let lhs_states = lhs.num_states();
		let rhs_states = rhs.num_states();
		let round_end_sharing = if O::IS_PLAIN
			&& project_out
			&& lhs.num_levels() == 2
			&& lhs_sync_level == 1
			&& rhs.num_levels() == 2
			&& rhs_sync_level == 0
		{
			RoundEndSharing::Deferred
		} else {
			RoundEndSharing::NotApplicable
		};
		let mut composer = FastComposer {
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			lhs_props: SynchronizationProperties::new(lhs, lhs_sync_level),
			rhs_props: SynchronizationProperties::new(rhs, rhs_sync_level),
			result: Nft::new(result_levels),
			generated: record_generated.then(GeneratedStates::default),
			composition_storage: PairMap::new(lhs_states, rhs_states),
			rhs_moved_alone_storage: None,
			waiting_state_storage: HashMap::new(),
			padding_suffix_storage: HashMap::new(),
			worklist: VecDeque::new(),
			waiting: Vec::new(),
			chains_epsilon_in_one_jump: O::READS_JUMPS && lhs.jump_mode() == JumpMode::RepeatSymbol,
			round_end_sharing,
			rhs_representatives: None,
			single_pair_round_ends: None,
			round_end_states: HashMap::new(),
			round_end_pairs: Vec::new(),
			round_end_key: Vec::new(),
		};
		composer.seed();
		composer
	}

	fn seed(&mut self) {
		for lhs_root in self.lhs.initial() {
			for rhs_root in self.rhs.initial() {
				let state = self.create_composition_state(
					lhs_root,
					rhs_root,
					0,
					true,
					EpsilonFilterMode::LhsMayMoveAlone,
				);
				self.result.aut.initial.insert(state);
			}
		}
	}

	fn advance(&mut self, max_states: usize) -> bool {
		while !self.worklist.is_empty() {
			if self.result.aut.delta.num_states() > max_states {
				return false;
			}
			let key = self.worklist.pop_front().expect("nonempty worklist");
			self.process(key);
		}
		true
	}

	fn finish(mut self) -> Nft {
		if let Some(mut generated) = self.generated {
			normalize_generated(
				&mut self.result,
				&mut generated,
				self.lhs.jump_mode(),
				self.project_out,
			);
		} else if self.project_out {
			self.result.trim_reachable();
		}
		self.result
	}

	fn run_bounded(mut self, max_states: usize) -> Option<Nft> {
		self.advance(max_states).then(|| self.finish())
	}

	fn storage_for(&mut self, mode: EpsilonFilterMode) -> &mut PairMap<false> {
		if USE_FILTER && mode == EpsilonFilterMode::RhsMovedAlone {
			return self
				.rhs_moved_alone_storage
				.get_or_insert_with(|| PairMap::new(self.lhs.num_states(), self.rhs.num_states()));
		}
		debug_assert!(mode == EpsilonFilterMode::LhsMayMoveAlone || USE_FILTER);
		&mut self.composition_storage
	}

	fn insert_symbol_post(&mut self, source: State, symbol_post: SymbolPost) {
		debug_assert!(!symbol_post.targets.is_empty());
		if let Some(generated) = &mut self.generated {
			if symbol_post.symbol == EPSILON && self.result.levels.get(source) == 0 {
				generated.epsilon_sources.push(source);
			}
			generated.link(&symbol_post.targets);
		}
		let post = self.result.aut.delta.mutable_state_post(source);
		if post
			.last()
			.is_none_or(|last| last.symbol < symbol_post.symbol)
		{
			post.push(symbol_post);
			return;
		}
		let symbol = symbol_post.symbol;
		let existing = post.find_or_insert(symbol);
		existing.targets.insert_sorted(&symbol_post.targets);
	}

	fn create_epsilon_path(
		&mut self,
		source: State,
		common_path_length: usize,
		kind: GeneratedKind,
	) -> State {
		let mut current_source = source;
		let mut current_level = self.result.levels.get(source);
		let step = if self.chains_epsilon_in_one_jump && common_path_length > 0 {
			common_path_length
		} else {
			1
		};
		let mut at = 0;
		while at < common_path_length {
			current_level += step as Level;
			let new_state = self.result.add_state_with_level(current_level);
			if let Some(generated) = &mut self.generated {
				generated.add(new_state, kind);
			}
			debug_assert!((current_level as usize) < self.result.levels.num_levels);
			self.insert_symbol_post(current_source, SymbolPost::single(EPSILON, new_state));
			current_source = new_state;
			at += step;
		}
		current_source
	}

	fn connect_epsilon_path(
		&mut self,
		source: State,
		common_path_length: usize,
		kind: GeneratedKind,
		symbol_post: SymbolPost,
	) {
		debug_assert!(!symbol_post.targets.is_empty());
		if common_path_length == 0 || symbol_post.targets.len() != 1 {
			let internal = self.create_epsilon_path(source, common_path_length, kind);
			self.insert_symbol_post(internal, symbol_post);
			return;
		}
		let target = symbol_post.targets[0];
		let key = PaddingSuffixKey {
			target,
			path_length: common_path_length,
			source_level: self.result.levels.get(source),
			kind,
		};
		if let Some(&first) = self.padding_suffix_storage.get(&key) {
			self.insert_symbol_post(source, SymbolPost::single(EPSILON, first));
			return;
		}
		let first = self.result.num_states() as State;
		let internal = self.create_epsilon_path(source, common_path_length, kind);
		self.insert_symbol_post(internal, symbol_post);
		self.padding_suffix_storage.insert(key, first);
	}

	fn create_epsilon_transition_with_target(&mut self, source: State, target: State) {
		let source_level = self.result.levels.get(source) as usize;
		let target_level = self.result.levels.get(target);
		let target_end = if target_level == 0 {
			self.result.levels.num_levels
		} else {
			target_level as usize
		};
		let common_path_length = target_end - source_level - 1;
		if self.chains_epsilon_in_one_jump {
			self.insert_symbol_post(source, SymbolPost::single(EPSILON, target));
		} else {
			self.connect_epsilon_path(
				source,
				common_path_length,
				GeneratedKind::Padding,
				SymbolPost::single(EPSILON, target),
			);
		}
	}

	fn create_composition_state(
		&mut self,
		first: State,
		second: State,
		level: Level,
		is_first_lhs: bool,
		mode: EpsilonFilterMode,
	) -> State {
		let (lhs_state, rhs_state) = if is_first_lhs {
			(first, second)
		} else {
			(second, first)
		};
		debug_assert!(level == 0 || mode == EpsilonFilterMode::LhsMayMoveAlone);
		let next = self.result.num_states() as State;
		let (new_state, inserted) = self
			.storage_for(mode)
			.insert_if_absent(lhs_state, rhs_state, next);
		if !inserted {
			debug_assert_eq!(self.result.levels.get(new_state), level);
			return new_state;
		}
		self.result.add_state_with_level(level);
		if level == 0
			&& self.lhs.final_().contains(lhs_state)
			&& self.rhs.final_().contains(rhs_state)
		{
			self.result.aut.final_.insert(new_state);
		}
		self.worklist.push_back(CompositionKey {
			lhs_state,
			rhs_state,
			composition_state: new_state,
			mode,
		});
		new_state
	}

	fn intern_waiting_state(
		&mut self,
		stationary: State,
		running: State,
		result_level: Level,
		is_lhs_waiting: bool,
		mode: EpsilonFilterMode,
		waiting: &mut Vec<(State, State)>,
	) -> State {
		let key = WaitingKey {
			stationary,
			running,
			result_level,
			mode,
			is_lhs_waiting,
		};
		match self.waiting_state_storage.entry(key) {
			Entry::Occupied(entry) => *entry.get(),
			Entry::Vacant(entry) => {
				let state = self.result.add_state_with_level(result_level);
				if let Some(generated) = &mut self.generated {
					generated.add(state, GeneratedKind::Waiting);
				}
				entry.insert(state);
				waiting.push((state, running));
				state
			}
		}
	}

	fn initialize_round_end_sharing(
		&mut self,
		lhs_state: State,
		rhs_state: State,
	) -> Option<State> {
		if self.round_end_sharing != RoundEndSharing::Disabled
			&& self.result.aut.delta.num_states() < ROUND_END_SHARING_STATES
		{
			return Some(self.create_composition_state(
				lhs_state,
				rhs_state,
				1,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
			));
		}
		if self.round_end_sharing == RoundEndSharing::Deferred {
			let mut level1_states = 0;
			let mut seen = HashSet::new();
			let rhs = self.rhs;
			for state in 0..rhs.num_states() as State {
				if rhs.level(state) != 1 {
					continue;
				}
				let post = rhs.post(state);
				if post.len() != 1 || post[0].targets.len() != 1 {
					continue;
				}
				level1_states += 1;
				seen.insert((post[0].targets[0], post[0].symbol));
			}
			if seen.len() * 3 >= level1_states * 2 {
				self.round_end_sharing = RoundEndSharing::Disabled;
			}
		}
		if self.round_end_sharing == RoundEndSharing::Disabled {
			return Some(self.create_composition_state(
				lhs_state,
				rhs_state,
				1,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
			));
		}
		self.round_end_sharing = RoundEndSharing::Enabled;
		self.rhs_representatives = Some(SameMoveRepresentatives::new(
			self.rhs
				.as_nft()
				.expect("round-end sharing uses plain NFTs"),
		));
		self.single_pair_round_ends =
			Some(PairMap::new(self.lhs.num_states(), self.rhs.num_states()));
		None
	}

	fn create_round_end_state(&mut self, lhs_state: State, rhs_state: State) -> State {
		if self.rhs_representatives.is_none()
			&& let Some(state) = self.initialize_round_end_sharing(lhs_state, rhs_state)
		{
			return state;
		}
		let existing = self
			.storage_for(EpsilonFilterMode::LhsMayMoveAlone)
			.get(lhs_state, rhs_state);
		if existing != NO_VALUE {
			return existing;
		}
		let lhs_post = self.lhs.post(lhs_state);
		let rhs_post = self.rhs.post(rhs_state);
		if reads_dont_care(lhs_post) || reads_dont_care(rhs_post) {
			return self.create_composition_state(
				lhs_state,
				rhs_state,
				1,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
			);
		}
		self.round_end_pairs.clear();
		for lhs_symbol_post in lhs_post.iter() {
			if lhs_symbol_post.symbol == EPSILON {
				continue;
			}
			let Some(rhs_symbol_post) = rhs_post.find(lhs_symbol_post.symbol) else {
				continue;
			};
			for &lhs_target in &lhs_symbol_post.targets {
				for &rhs_target in &rhs_symbol_post.targets {
					let representative = self
						.rhs_representatives
						.as_mut()
						.expect("initialized")
						.representative(rhs_target);
					self.round_end_pairs.push((lhs_target, representative));
				}
			}
		}
		if self.round_end_pairs.len() > 1 {
			self.round_end_pairs.sort_unstable();
			self.round_end_pairs.dedup();
		}
		if self.round_end_pairs.len() == 1 {
			let (lhs_target, rhs_target) = self.round_end_pairs[0];
			let (shared, inserted) = self
				.single_pair_round_ends
				.as_mut()
				.expect("initialized")
				.insert_if_absent(lhs_target, rhs_target, self.result.num_states() as State);
			if !inserted {
				self.storage_for(EpsilonFilterMode::LhsMayMoveAlone)
					.insert(lhs_state, rhs_state, shared);
				return shared;
			}
			return self.create_composition_state(
				lhs_state,
				rhs_state,
				1,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
			);
		}
		self.round_end_key.clear();
		for &(lhs_target, rhs_target) in &self.round_end_pairs {
			self.round_end_key.push(lhs_target);
			self.round_end_key.push(rhs_target);
		}
		let next = self.result.num_states() as State;
		match self.round_end_states.entry(self.round_end_key.clone()) {
			Entry::Occupied(entry) => {
				let shared = *entry.get();
				self.storage_for(EpsilonFilterMode::LhsMayMoveAlone)
					.insert(lhs_state, rhs_state, shared);
				shared
			}
			Entry::Vacant(entry) => {
				entry.insert(next);
				self.create_composition_state(
					lhs_state,
					rhs_state,
					1,
					true,
					EpsilonFilterMode::LhsMayMoveAlone,
				)
			}
		}
	}

	#[allow(clippy::too_many_arguments)]
	#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
	fn combine_targets(
		&mut self,
		composition_state: State,
		lhs_sync_targets: &'a SmallStateSet,
		rhs_sync_targets: &'a SmallStateSet,
		symbol: Symbol,
		reconnect: bool,
		reconnection_post: &mut Option<SymbolPostBuilder>,
	) {
		let composition_state_level = self.result.levels.get(composition_state);
		let composition_target_level = if reconnect {
			0
		} else {
			(composition_state_level + 1) % self.result.levels.num_levels as Level
		};
		let vanish = !reconnect && self.project_out;
		if !vanish {
			if reconnect {
				let post = reconnection_post.as_mut().expect("reconnection post");
				for &lhs_target in lhs_sync_targets {
					for &rhs_target in rhs_sync_targets {
						let target = self.create_composition_state(
							lhs_target,
							rhs_target,
							composition_target_level,
							true,
							EpsilonFilterMode::LhsMayMoveAlone,
						);
						post.insert(target);
					}
				}
				return;
			}
			let mut post = SymbolPostBuilder::new(symbol);
			for &lhs_target in lhs_sync_targets {
				for &rhs_target in rhs_sync_targets {
					post.insert(self.create_composition_state(
						lhs_target,
						rhs_target,
						composition_target_level,
						true,
						EpsilonFilterMode::LhsMayMoveAlone,
					));
				}
			}
			self.insert_symbol_post(composition_state, post.build());
			return;
		}

		let lhs_remains = self.lhs_sync_level + 1 < self.lhs.num_levels() as Level;
		let (moving_targets, static_targets, moving_nft, moving_sync_level, moving_is_lhs) =
			if lhs_remains {
				(
					lhs_sync_targets,
					rhs_sync_targets,
					self.lhs,
					self.lhs_sync_level,
					true,
				)
			} else {
				(
					rhs_sync_targets,
					lhs_sync_targets,
					self.rhs,
					self.rhs_sync_level,
					false,
				)
			};
		let moving_jumps = moving_nft.jumps_after_sync();
		let add_moving_targets = |composer: &mut Self,
		                          post: &mut SymbolPostBuilder,
		                          moving_post: &SymbolPost| {
			for &moving_target in &moving_post.targets {
				let mut target_level = composition_target_level;
				if moving_jumps {
					target_level =
						((composition_state_level as usize + moving_nft.end_of(moving_target)
							- moving_sync_level as usize
							- 1)
							% composer.result.levels.num_levels) as Level;
				}
				for &static_target in static_targets {
					post.insert(composer.create_composition_state(
						moving_target,
						static_target,
						target_level,
						moving_is_lhs,
						EpsilonFilterMode::LhsMayMoveAlone,
					));
				}
			}
		};
		if moving_targets.len() == 1 {
			for moving_post in moving_nft.post(moving_targets[0]).iter() {
				let mut post = SymbolPostBuilder::new(moving_post.symbol);
				add_moving_targets(self, &mut post, moving_post);
				self.insert_symbol_post(composition_state, post.build());
			}
			return;
		}
		let mut iter = SyncIter::new();
		for &target in moving_targets {
			iter.push(&moving_nft.post(target).0);
		}
		while iter.advance() {
			let mut post = SymbolPostBuilder::new(iter.symbol());
			for moving_post in iter.synced() {
				add_moving_targets(self, &mut post, moving_post);
			}
			self.insert_symbol_post(composition_state, post.build());
		}
	}

	fn synchronize(
		&mut self,
		composition_state: State,
		lhs_state: State,
		rhs_state: State,
		reconnect: bool,
		reconnection_symbol: Symbol,
	) {
		let mut reconnection_post = reconnect.then(|| SymbolPostBuilder::new(reconnection_symbol));
		let left = self.lhs.post(lhs_state);
		let right = self.rhs.post(rhs_state);
		let left_smaller = left.len() <= right.len();
		let (small, large) = if left_smaller {
			(left, right)
		} else {
			(right, left)
		};
		let search = large.len() / 8 > small.len();
		let mut large_at = 0;
		for post in small.iter() {
			if large_at == large.len() || post.symbol == EPSILON {
				break;
			}
			if large[large_at].symbol < post.symbol {
				if search {
					large_at += 1;
					large_at +=
						large[large_at..].partition_point(|other| other.symbol < post.symbol);
				} else {
					while large_at < large.len() && large[large_at].symbol < post.symbol {
						large_at += 1;
					}
				}
				if large_at == large.len() {
					break;
				}
			}
			if large[large_at].symbol != post.symbol {
				continue;
			}
			let symbol = if reconnect {
				reconnection_symbol
			} else {
				post.symbol
			};
			if left_smaller {
				self.combine_targets(
					composition_state,
					&post.targets,
					&large[large_at].targets,
					symbol,
					reconnect,
					&mut reconnection_post,
				);
			} else {
				self.combine_targets(
					composition_state,
					&large[large_at].targets,
					&post.targets,
					symbol,
					reconnect,
					&mut reconnection_post,
				);
			}
			large_at += 1;
		}
		self.synchronize_dont_care(
			composition_state,
			lhs_state,
			rhs_state,
			true,
			reconnect,
			reconnection_symbol,
			&mut reconnection_post,
		);
		self.synchronize_dont_care(
			composition_state,
			rhs_state,
			lhs_state,
			false,
			reconnect,
			reconnection_symbol,
			&mut reconnection_post,
		);
		if let Some(post) = reconnection_post
			&& !post.is_empty()
		{
			self.insert_symbol_post(composition_state, post.build());
		}
	}

	#[allow(clippy::too_many_arguments)]
	fn synchronize_dont_care(
		&mut self,
		composition_state: State,
		dont_care_state: State,
		other_state: State,
		is_dont_care_lhs: bool,
		reconnect: bool,
		reconnection_symbol: Symbol,
		reconnection_post: &mut Option<SymbolPostBuilder>,
	) {
		let (dont_care_nft, other_nft) = if is_dont_care_lhs {
			(self.lhs, self.rhs)
		} else {
			(self.rhs, self.lhs)
		};
		let Some(dont_care_post) = dont_care_nft.post(dont_care_state).find(DONT_CARE) else {
			return;
		};
		for post in other_nft.post(other_state).iter() {
			if post.symbol == EPSILON || post.symbol == DONT_CARE {
				continue;
			}
			let symbol = if reconnect {
				reconnection_symbol
			} else {
				post.symbol
			};
			if is_dont_care_lhs {
				self.combine_targets(
					composition_state,
					&dont_care_post.targets,
					&post.targets,
					symbol,
					reconnect,
					reconnection_post,
				);
			} else {
				self.combine_targets(
					composition_state,
					&post.targets,
					&dont_care_post.targets,
					symbol,
					reconnect,
					reconnection_post,
				);
			}
		}
	}

	fn can_synchronize_after_copy(
		&mut self,
		copy_target: State,
		stationary_state: State,
		is_copy_lhs: bool,
		waiting: bool,
	) -> bool {
		let (copy_nft, copy_sync_level) = if is_copy_lhs {
			(self.lhs, self.lhs_sync_level)
		} else {
			(self.rhs, self.rhs_sync_level)
		};
		let target_level = copy_nft.level(copy_target);
		if target_level == 0 || target_level > copy_sync_level {
			return true;
		}
		if waiting {
			let copy_type = if is_copy_lhs {
				self.lhs_props.sync_type(copy_target)
			} else {
				self.rhs_props.sync_type(copy_target)
			};
			return exist_intersection(copy_type, SYNC_EPSILON);
		}
		if is_copy_lhs {
			let stationary_type = self.rhs_props.sync_type(stationary_state);
			let copy_type = self.lhs_props.sync_type(copy_target);
			exist_synchronization(stationary_type, copy_type)
				&& self.lhs_props.may_share_a_symbol(
					copy_target,
					&mut self.rhs_props,
					stationary_state,
				)
		} else {
			let stationary_type = self.lhs_props.sync_type(stationary_state);
			let copy_type = self.rhs_props.sync_type(copy_target);
			exist_synchronization(stationary_type, copy_type)
				&& self.rhs_props.may_share_a_symbol(
					copy_target,
					&mut self.lhs_props,
					stationary_state,
				)
		}
	}

	fn copy_transition(
		&mut self,
		composition_state: State,
		copy_state: State,
		stationary_state: State,
		is_copy_lhs: bool,
		mode: EpsilonFilterMode,
		mut waiting_worklist: Option<&mut Vec<(State, State)>>,
	) {
		let (copy_nft, stationary_nft, copy_sync_level) = if is_copy_lhs {
			(self.lhs, self.rhs, self.lhs_sync_level)
		} else {
			(self.rhs, self.lhs, self.rhs_sync_level)
		};
		let stationary_after = stationary_nft.num_levels()
			- if is_copy_lhs {
				self.rhs_sync_level
			} else {
				self.lhs_sync_level
			} as usize
			- 1;
		let copy_after = copy_nft.num_levels() - copy_sync_level as usize - 1;
		let stationary_level = stationary_nft.level(stationary_state);
		let stationary_sync_level = if is_copy_lhs {
			self.rhs_sync_level
		} else {
			self.lhs_sync_level
		};
		let stationary_before = stationary_sync_level as usize;
		let handle_in_place = self.project_out
			&& stationary_after == 0
			&& copy_after == 0
			&& (!is_copy_lhs || stationary_before == 0)
			&& (waiting_worklist.is_some() || stationary_level == stationary_sync_level);
		let composition_level = self.result.levels.get(composition_state);
		let copy_level = copy_nft.level(copy_state);
		let context = CopyContext {
			nft: copy_nft,
			sync_level: copy_sync_level,
			copy_level,
			composition_level,
			stationary_state,
			stationary_level,
			is_copy_lhs,
			mode,
			handle_in_place,
		};
		let copy_post = copy_nft.post(copy_state);
		if copy_post.len() > 1 {
			let result_post = self.result.aut.delta.mutable_state_post(composition_state);
			if result_post.is_empty() {
				result_post.reserve(copy_post.len());
			}
		}
		for copy_symbol_post in copy_post.iter() {
			let mut post = SymbolPostBuilder::new(copy_symbol_post.symbol);
			for &copy_target in &copy_symbol_post.targets {
				let target_level = copy_nft.level(copy_target);
				if copy_symbol_post.symbol == EPSILON
					&& copy_level == 0
					&& copy_nft.num_levels() != 1
					&& target_level == 0
				{
					continue;
				}
				if !self.can_synchronize_after_copy(
					copy_target,
					stationary_state,
					is_copy_lhs,
					waiting_worklist.is_some(),
				) {
					continue;
				}
				self.copy_target(
					composition_state,
					copy_symbol_post.symbol,
					copy_target,
					&context,
					&mut post,
					waiting_worklist.as_deref_mut(),
				);
			}
			if !post.is_empty() {
				self.insert_symbol_post(composition_state, post.build());
			}
		}
	}

	fn copy_target(
		&mut self,
		composition_state: State,
		symbol: Symbol,
		copy_target: State,
		context: &CopyContext<'a, O>,
		post: &mut SymbolPostBuilder,
		waiting_worklist: Option<&mut Vec<(State, State)>>,
	) {
		let target_level = context.nft.level(copy_target);
		let trans_len = context.nft.end_of(copy_target) - context.copy_level as usize;
		if context.handle_in_place && target_level == context.sync_level {
			if waiting_worklist.is_some() {
				let epsilon_post = context
					.nft
					.post(copy_target)
					.find(EPSILON)
					.expect("an epsilon synchronization promised by its type");
				for &sync_target in &epsilon_post.targets {
					post.insert(self.create_composition_state(
						sync_target,
						context.stationary_state,
						0,
						context.is_copy_lhs,
						context.mode,
					));
				}
			} else if context.is_copy_lhs {
				self.synchronize(
					composition_state,
					copy_target,
					context.stationary_state,
					true,
					symbol,
				);
			} else {
				self.synchronize(
					composition_state,
					context.stationary_state,
					copy_target,
					true,
					symbol,
				);
			}
			return;
		}

		let new_level = ((context.composition_level as usize + trans_len)
			% self.result.levels.num_levels) as Level;
		if let Some(waiting) = waiting_worklist
			&& new_level != 0
		{
			let state = self.intern_waiting_state(
				context.stationary_state,
				copy_target,
				new_level,
				!context.is_copy_lhs,
				context.mode,
				waiting,
			);
			post.insert(state);
			return;
		}
		let state = if self.round_end_sharing != RoundEndSharing::NotApplicable
			&& context.is_copy_lhs
			&& new_level == 1
			&& target_level == self.lhs_sync_level
			&& context.stationary_level == 0
		{
			self.create_round_end_state(copy_target, context.stationary_state)
		} else {
			self.create_composition_state(
				copy_target,
				context.stationary_state,
				new_level,
				context.is_copy_lhs,
				context.mode,
			)
		};
		post.insert(state);
	}

	fn model_one_level_waiting(
		&mut self,
		composition_root: State,
		waiting_root: State,
		running_root: State,
		is_lhs_waiting: bool,
		mode: EpsilonFilterMode,
		running_nft: &'a O,
	) {
		let epsilon_post = running_nft
			.post(running_root)
			.find(EPSILON)
			.expect("waiting requires an epsilon move");
		let state = self.create_epsilon_path(
			composition_root,
			self.result.levels.num_levels - 1,
			GeneratedKind::Padding,
		);
		let mut post = SymbolPostBuilder::new(EPSILON);
		for &target in &epsilon_post.targets {
			post.insert(self.create_composition_state(
				waiting_root,
				target,
				0,
				is_lhs_waiting,
				mode,
			));
		}
		self.insert_symbol_post(state, post.build());
	}

	fn initialize_waiting(
		&mut self,
		composition_root: State,
		running_root: State,
		is_lhs_waiting: bool,
		waiting_before: usize,
	) -> (Vec<(State, State)>, State) {
		let mut waiting = std::mem::take(&mut self.waiting);
		waiting.clear();
		let mut first = composition_root;
		if is_lhs_waiting && waiting_before > 0 {
			first =
				self.create_epsilon_path(composition_root, waiting_before, GeneratedKind::Padding);
		}
		waiting.push((first, running_root));
		(waiting, first)
	}

	fn finish_waiting_round(
		&mut self,
		composition_state: State,
		running_state: State,
		waiting_root: State,
		mode: EpsilonFilterMode,
	) {
		let target = self.create_composition_state(running_state, waiting_root, 0, true, mode);
		self.create_epsilon_transition_with_target(composition_state, target);
	}

	#[allow(clippy::too_many_lines, reason = "one function, as in libmata")]
	fn model_waiting(
		&mut self,
		composition_root: State,
		waiting_root: State,
		running_root: State,
		is_lhs_waiting: bool,
		mode: EpsilonFilterMode,
	) {
		let (running_nft, waiting_nft, running_sync_level, waiting_sync_level) = if is_lhs_waiting {
			(self.rhs, self.lhs, self.rhs_sync_level, self.lhs_sync_level)
		} else {
			(self.lhs, self.rhs, self.lhs_sync_level, self.rhs_sync_level)
		};
		let running_after = running_nft.num_levels() - running_sync_level as usize - 1;
		let waiting_before = waiting_sync_level as usize;
		let waiting_after = waiting_nft.num_levels() - waiting_sync_level as usize - 1;
		let num_epsilons = (if is_lhs_waiting { 0 } else { waiting_before })
			+ (if is_lhs_waiting || running_after == 0 {
				waiting_after
			} else {
				0
			})
			+ usize::from(!self.project_out);
		if running_nft.num_levels() == 1 {
			self.model_one_level_waiting(
				composition_root,
				waiting_root,
				running_root,
				is_lhs_waiting,
				mode,
				running_nft,
			);
			return;
		}

		let (mut waiting, first) = self.initialize_waiting(
			composition_root,
			running_root,
			is_lhs_waiting,
			waiting_before,
		);
		let mut head = 0;
		while head < waiting.len() {
			let (composition_state, running_state) = waiting[head];
			head += 1;
			let running_level = running_nft.level(running_state);
			let first_transition = running_state == running_root && composition_state == first;
			let is_sync =
				running_level == running_sync_level && (running_level != 0 || first_transition);
			if is_sync {
				let is_last = running_level as usize == running_nft.num_levels() - 1;
				let epsilon_post = running_nft
					.post(running_state)
					.find(EPSILON)
					.expect("waiting requires an epsilon synchronization");
				let common_path = num_epsilons.saturating_sub(1);
				let synchronized_source_level =
					self.result.levels.get(composition_state) + common_path as Level;
				let mut post = SymbolPostBuilder::new(EPSILON);
				for &target in &epsilon_post.targets {
					if running_level == 0
						&& running_nft.num_levels() != 1
						&& running_nft.level(target) == 0
					{
						continue;
					}
					if num_epsilons == 0 && !is_last {
						waiting.push((composition_state, target));
					} else if is_last {
						post.insert(self.create_composition_state(
							waiting_root,
							target,
							0,
							is_lhs_waiting,
							mode,
						));
					} else {
						let state = self.intern_waiting_state(
							waiting_root,
							target,
							synchronized_source_level + 1,
							is_lhs_waiting,
							mode,
							&mut waiting,
						);
						post.insert(state);
					}
				}
				if !post.is_empty() {
					self.connect_epsilon_path(
						composition_state,
						common_path,
						GeneratedKind::ProjectedBridge,
						post.build(),
					);
				}
			} else if running_level == 0 && !first_transition {
				self.finish_waiting_round(composition_state, running_state, waiting_root, mode);
			} else {
				self.copy_transition(
					composition_state,
					running_state,
					waiting_root,
					!is_lhs_waiting,
					mode,
					Some(&mut waiting),
				);
			}
		}
		self.waiting = waiting;
	}

	fn process_fast_epsilon(
		&mut self,
		composition_state: State,
		lhs_state: State,
		rhs_state: State,
		mode: EpsilonFilterMode,
		lhs_may_move_alone: bool,
		lhs_gets_stuck: bool,
	) {
		let lhs_epsilon = self.lhs.post(lhs_state).find(EPSILON);
		let rhs_epsilon = self.rhs.post(rhs_state).find(EPSILON);
		if lhs_epsilon.is_none() && rhs_epsilon.is_none() {
			return;
		}
		let mut lhs_targets = vec![lhs_state];
		let mut rhs_targets = vec![rhs_state];
		if let Some(post) = lhs_epsilon
			&& self.lhs.num_levels() != 1
		{
			lhs_targets.extend(
				post.targets
					.iter()
					.copied()
					.filter(|&target| self.lhs.level(target) == 0),
			);
		}
		if let Some(post) = rhs_epsilon
			&& self.rhs.num_levels() != 1
		{
			rhs_targets.extend(
				post.targets
					.iter()
					.copied()
					.filter(|&target| self.rhs.level(target) == 0),
			);
		}
		if lhs_targets.len() == 1 && rhs_targets.len() == 1 {
			return;
		}
		let mut lhs_only = Vec::new();
		let mut rhs_only = Vec::new();
		if mode == EpsilonFilterMode::LhsMayMoveAlone {
			lhs_only.extend(
				lhs_targets
					.into_iter()
					.filter(|&target| target != lhs_state),
			);
		}
		for rhs_target in rhs_targets {
			if rhs_target == rhs_state {
				continue;
			}
			if let Some(next) = epsilon_filter_step(
				mode,
				EpsilonFilterAction::SilentRhsOnlyMove,
				lhs_may_move_alone,
				lhs_gets_stuck,
			) {
				rhs_only.push((rhs_target, next));
			}
		}
		if lhs_only.is_empty() && rhs_only.is_empty() {
			return;
		}
		let source = self.create_epsilon_path(
			composition_state,
			self.result.levels.num_levels - 1,
			GeneratedKind::Padding,
		);
		let mut post = SymbolPostBuilder::new(EPSILON);
		for target in lhs_only {
			post.insert(self.create_composition_state(
				target,
				rhs_state,
				0,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
			));
		}
		for (target, next) in rhs_only {
			post.insert(self.create_composition_state(lhs_state, target, 0, true, next));
		}
		self.insert_symbol_post(source, post.build());
	}

	fn process(&mut self, key: CompositionKey) {
		let lhs_state = key.lhs_state;
		let rhs_state = key.rhs_state;
		let mode = if USE_FILTER {
			key.mode
		} else {
			EpsilonFilterMode::LhsMayMoveAlone
		};
		let composition_state = key.composition_state;
		let lhs_level = self.lhs.level(lhs_state);
		let rhs_level = self.rhs.level(rhs_state);
		let lhs_sync_type = self.lhs_props.sync_type(lhs_state);
		let rhs_sync_type = self.rhs_props.sync_type(rhs_state);
		if lhs_level == 0 && rhs_level == 0 {
			let wait_lhs = exist_intersection(rhs_sync_type, SYNC_EPSILON);
			let wait_rhs = exist_intersection(lhs_sync_type, SYNC_EPSILON);
			let can_synchronize = exist_synchronization(lhs_sync_type, rhs_sync_type)
				&& self
					.lhs_props
					.may_share_a_symbol(lhs_state, &mut self.rhs_props, rhs_state);
			let rhs_may_move =
				USE_FILTER && (wait_lhs || has_fast_epsilon_move(self.rhs, rhs_state));
			let lhs_may_move =
				rhs_may_move && (wait_rhs || has_fast_epsilon_move(self.lhs, lhs_state));
			let lhs_gets_stuck = rhs_may_move
				&& !self.lhs.final_().contains(lhs_state)
				&& !exist_intersection(lhs_sync_type, SYNC_SYMBOL);
			self.process_fast_epsilon(
				composition_state,
				lhs_state,
				rhs_state,
				mode,
				lhs_may_move,
				lhs_gets_stuck,
			);
			if wait_lhs
				&& let Some(next) = epsilon_filter_step(
					mode,
					EpsilonFilterAction::SilentRhsOnlyMove,
					lhs_may_move,
					lhs_gets_stuck,
				) {
				self.model_waiting(composition_state, lhs_state, rhs_state, true, next);
			}
			if wait_rhs
				&& let Some(next) = epsilon_filter_step(
					mode,
					EpsilonFilterAction::SilentLhsOnlyMove,
					lhs_may_move,
					lhs_gets_stuck,
				) {
				self.model_waiting(composition_state, rhs_state, lhs_state, false, next);
			}
			if !can_synchronize {
				return;
			}
		}
		let step_lhs = lhs_level != self.lhs_sync_level && (lhs_level != 0 || rhs_level == 0);
		let step_rhs = rhs_level != self.rhs_sync_level;
		if step_lhs {
			self.copy_transition(
				composition_state,
				lhs_state,
				rhs_state,
				true,
				EpsilonFilterMode::LhsMayMoveAlone,
				None,
			);
		} else if step_rhs {
			self.copy_transition(
				composition_state,
				rhs_state,
				lhs_state,
				false,
				EpsilonFilterMode::LhsMayMoveAlone,
				None,
			);
		} else {
			self.synchronize(composition_state, lhs_state, rhs_state, false, Symbol::MAX);
		}
	}
}

fn reads_dont_care(post: &StatePost) -> bool {
	post.iter()
		.rev()
		.take(2)
		.any(|post| post.symbol == DONT_CARE)
}

enum Composer<'a, O: Operand> {
	Filtered(FastComposer<'a, O, true>),
	Unfiltered(FastComposer<'a, O, false>),
}

impl<'a, O: Operand> Composer<'a, O> {
	fn new(
		lhs: &'a O,
		rhs: &'a O,
		lhs_sync_level: Level,
		rhs_sync_level: Level,
		project_out: bool,
		record_generated: bool,
	) -> Self {
		if can_move_alone(rhs) && can_move_alone(lhs) {
			Self::Filtered(FastComposer::new(
				lhs,
				rhs,
				lhs_sync_level,
				rhs_sync_level,
				project_out,
				record_generated,
			))
		} else {
			Self::Unfiltered(FastComposer::new(
				lhs,
				rhs,
				lhs_sync_level,
				rhs_sync_level,
				project_out,
				record_generated,
			))
		}
	}

	fn advance(&mut self, max_states: usize) -> bool {
		match self {
			Self::Filtered(builder) => builder.advance(max_states),
			Self::Unfiltered(builder) => builder.advance(max_states),
		}
	}

	fn finish(self) -> Nft {
		match self {
			Self::Filtered(builder) => builder.finish(),
			Self::Unfiltered(builder) => builder.finish(),
		}
	}
}

pub(super) fn compose_trimmed(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
) -> Nft {
	compose_trimmed_with_budget(
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out,
		INITIAL_DIRECTION_BUDGET,
	)
}

fn compose_trimmed_with_budget(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	mut budget: usize,
) -> Nft {
	let forward = || Composer::new(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out, false);
	let finish = |builder: Composer<'_, Nft>| {
		let mut result = builder.finish();
		if !project_out {
			result.trim();
		}
		result
	};
	{
		// Free the first forward build before reverting the operands, as libmata does.
		let mut builder = forward();
		if builder.advance(budget) {
			return finish(builder);
		}
	}
	let reverted_lhs = revert(lhs);
	let reverted_rhs = revert(rhs);
	let mut backward = Composer::new(
		&reverted_rhs,
		&reverted_lhs,
		(rhs.levels.num_levels - 1 - rhs_sync_level as usize) as Level,
		(lhs.levels.num_levels - 1 - lhs_sync_level as usize) as Level,
		project_out,
		false,
	);
	if backward.advance(budget) {
		return revert(&finish(backward));
	}
	let mut forward = forward();
	loop {
		budget = budget.saturating_mul(2);
		if forward.advance(budget) {
			drop(backward);
			return finish(forward);
		}
		if backward.advance(budget) {
			drop(forward);
			return revert(&finish(backward));
		}
	}
}

fn compose_bounded<O: Operand>(
	lhs: &O,
	rhs: &O,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	record_generated: bool,
	max_states: usize,
) -> Option<Nft> {
	if can_move_alone(rhs) && can_move_alone(lhs) {
		FastComposer::<O, true>::new(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			record_generated,
		)
		.run_bounded(max_states)
	} else {
		FastComposer::<O, false>::new(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			record_generated,
		)
		.run_bounded(max_states)
	}
}

pub(super) fn compose_at_once<O: Operand>(
	lhs: &O,
	rhs: &O,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	record_generated: bool,
) -> Nft {
	compose_bounded(
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out,
		record_generated,
		usize::MAX,
	)
	.expect("an unlimited composition completes")
}

/// The plain forward construction with libmata's worklist state budget; `None` means the budget was exceeded.
/// The caller validates the operands and request as `compose_fast_checked` does.
#[must_use]
pub fn compose_fast_bounded(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	max_states: usize,
) -> Option<Nft> {
	compose_bounded(
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out,
		false,
		max_states,
	)
}

fn has_no_jump_shape(nft: &Nft) -> bool {
	let num_levels = nft.levels.num_levels;
	(0..nft.num_states() as State).all(|source| {
		let source_level = nft.levels.get(source);
		let next = (source_level + 1) % num_levels as Level;
		nft.aut.delta.state_post(source).iter().all(|post| {
			post.targets.iter().all(|&target| {
				let target_level = nft.levels.get(target);
				target_level == next
					|| (post.symbol == EPSILON && source_level == 0 && target_level == 0)
			})
		})
	})
}

fn has_no_cursor_jumps(nft: &Nft, jump_mode: JumpMode) -> bool {
	if nft.levels.len() < nft.num_states() {
		return false;
	}
	let num_levels = nft.levels.num_levels;
	(0..nft.num_states() as State).all(|source| {
		let source_level = nft.levels.get(source) as usize;
		nft.aut.delta.state_post(source).iter().all(|post| {
			post.targets.iter().all(|&target| {
				let target_level = nft.levels.get(target);
				let end = if target_level == 0 {
					num_levels
				} else {
					target_level as usize
				};
				end > source_level
					&& (end <= source_level + 1
						|| (jump_mode == JumpMode::RepeatSymbol
							&& post.symbol == EPSILON
							&& end == num_levels
							&& source_level == 0))
			})
		})
	})
}

fn check_request(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
) -> Result<(), String> {
	if lhs_sync_level as usize >= lhs.levels.num_levels {
		return Err("compose_fast: lhs synchronization level is out of range".to_owned());
	}
	if rhs_sync_level as usize >= rhs.levels.num_levels {
		return Err("compose_fast: rhs synchronization level is out of range".to_owned());
	}
	let removed = if project_out { 2 } else { 1 };
	if lhs.levels.num_levels + rhs.levels.num_levels <= removed {
		return Err("compose_fast: composition leaves no levels".to_owned());
	}
	Ok(())
}

/// The raw single-synchronization composition, reading jumps in `jump_mode`.
///
/// # Errors
/// When a synchronization level is out of range, no result level remains, or an operand has a transition the
/// requested jump mode does not read.
pub fn compose_fast(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
	jump_mode: JumpMode,
) -> Result<Nft, String> {
	check_request(lhs, rhs, lhs_sync_level, rhs_sync_level, project_out)?;
	if jump_mode == JumpMode::NoJump {
		if !has_no_jump_shape(lhs) || !has_no_jump_shape(rhs) {
			return Err(
				"compose_fast: JumpMode::NoJump does not read an operand transition".to_owned(),
			);
		}
		return Ok(compose_at_once(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			false,
		));
	}
	if lhs.levels.num_levels <= 3
		&& rhs.levels.num_levels <= 3
		&& has_no_cursor_jumps(lhs, jump_mode)
		&& has_no_cursor_jumps(rhs, jump_mode)
	{
		return Ok(compose_at_once(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			false,
		));
	}
	let lhs_cursor = CursorOperand::new(lhs, jump_mode, lhs_sync_level)?;
	let rhs_cursor = CursorOperand::new(rhs, jump_mode, rhs_sync_level)?;
	if !lhs_cursor.has_jumps() && !rhs_cursor.has_jumps() {
		return Ok(compose_at_once(
			lhs,
			rhs,
			lhs_sync_level,
			rhs_sync_level,
			project_out,
			false,
		));
	}
	Ok(compose_at_once(
		&lhs_cursor,
		&rhs_cursor,
		lhs_sync_level,
		rhs_sync_level,
		project_out,
		false,
	))
}

/// The raw single-synchronization composition under [`JumpMode::NoJump`].
///
/// # Errors
/// When the request is invalid or an operand has a jump other than a fast EPSILON transition.
pub fn compose_fast_no_jump(
	lhs: &Nft,
	rhs: &Nft,
	lhs_sync_level: Level,
	rhs_sync_level: Level,
	project_out: bool,
) -> Result<Nft, String> {
	compose_fast(
		lhs,
		rhs,
		lhs_sync_level,
		rhs_sync_level,
		project_out,
		JumpMode::NoJump,
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn trimmed_composition_completes_after_both_directions_pause() {
		let mut lhs = Nft::with_states(65, 2);
		lhs.aut.initial.insert(0);
		lhs.aut.final_.insert(64);
		for state in 0..65 {
			lhs.levels.set(state, state % 2);
			if state < 64 {
				lhs.aut.add_transition(state, 1 + state % 2, state + 1);
			}
		}
		let mut rhs = Nft::with_states(2, 2);
		rhs.levels.set(1, 1);
		rhs.aut.initial.insert(0);
		rhs.aut.final_.insert(0);
		rhs.aut.add_transition(0, 2, 1);
		rhs.aut.add_transition(1, 3, 0);
		for project_out in [false, true] {
			let result = compose_trimmed_with_budget(&lhs, &rhs, 1, 0, project_out, 2);
			let mut words = vec![vec![1; 32]];
			if !project_out {
				words.push(vec![2; 32]);
			}
			words.push(vec![3; 32]);
			assert!(
				result
					.is_in_lang_by_levels(&words, false, JumpMode::NoJump, false)
					.unwrap()
			);
			words[0].pop();
			assert!(
				!result
					.is_in_lang_by_levels(&words, false, JumpMode::NoJump, false)
					.unwrap()
			);
		}
	}

	#[test]
	fn composition_storage_grows_with_the_reached_pairs_only() {
		// The identity on the word 1^50000. A table of all pairs of its states would take 40 GB.
		const LAST: State = 100_000;
		let mut identity = Nft::with_states(LAST as usize + 1, 2);
		identity.aut.initial.insert(0);
		identity.aut.final_.insert(LAST);
		for state in 0..LAST {
			identity.levels.set(state, state % 2);
			identity.aut.add_transition(state, 1, state + 1);
		}
		for result in [
			compose_at_once(&identity, &identity, 1, 0, true, false),
			compose_trimmed(&identity, &identity, 1, 0, true),
		] {
			assert_eq!(result.num_states(), identity.num_states());
			assert!(!result.aut.is_lang_empty());
		}
	}

	#[test]
	fn targets_of_long_posts_are_ordered() {
		// The symbols 1 to 64 lead to `W` and all pairs of one LHS target, which numbers the pairs by the LHS
		// target. The symbol `Z` then leads to `Y` and all pairs ordered by the RHS target, once for every state
		// reading `Y`. A DONT_CARE of the LHS synchronizes with every symbol again.
		const NUM_OF_TARGETS: State = 64;
		const W: Symbol = 100;
		const Y: Symbol = 101;
		const Z: Symbol = 102;
		for (num_of_repetitions, with_dont_care) in [(1, false), (3, false), (1, true), (3, true)] {
			let mut lhs = Nft::with_states(1, 1);
			let mut rhs = Nft::with_states(1, 2);
			lhs.aut.initial.insert(0);
			rhs.aut.initial.insert(0);
			let rhs_targets: Vec<State> = (0..NUM_OF_TARGETS)
				.map(|_| rhs.add_state_with_level(0))
				.collect();
			for &target in &rhs_targets {
				rhs.aut.final_.insert(target);
			}
			let mut add_rhs_move = |sync_symbol, symbol| {
				let middle = rhs.add_state_with_level(1);
				rhs.aut.add_transition(0, sync_symbol, middle);
				for &target in &rhs_targets {
					rhs.aut.add_transition(middle, symbol, target);
				}
			};
			for i in 0..NUM_OF_TARGETS {
				let target = lhs.add_state_with_level(0);
				lhs.aut.final_.insert(target);
				lhs.aut.add_transition(0, i + 1, target);
				lhs.aut.add_transition(0, Z, target);
				if with_dont_care {
					lhs.aut.add_transition(0, DONT_CARE, target);
				}
				add_rhs_move(i + 1, W);
			}
			for _ in 0..num_of_repetitions {
				add_rhs_move(Z, Y);
			}

			let result = compose_fast_no_jump(&lhs, &rhs, 0, 0, true).unwrap();
			assert_eq!(result.aut.initial.len(), 1);
			let root = result.aut.initial.iter().next().unwrap();
			let post = result.aut.delta.state_post(root);
			assert_eq!(post.len(), 2);
			let targets = &post.find(Y).unwrap().targets;
			assert_eq!(targets.len(), (NUM_OF_TARGETS * NUM_OF_TARGETS) as usize);
			assert!(targets.is_sorted_by(|a, b| a < b));
			assert_eq!(targets, &post.find(W).unwrap().targets);
		}
	}
}
