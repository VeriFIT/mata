//! [`Nft`]: libmata's `mata::nft::Nft` without alphabets: an [`Nfa`] whose states carry [`Levels`].

use std::fmt;

use crate::sync_iter::SyncIter;
use crate::{EPSILON, Nfa, SmallStateSet, State, StatePost, Symbol, SymbolPost};

/// A level (tape) of an NFT state.
pub type Level = u32;

/// The wildcard symbol of NFTs: any symbol except [`EPSILON`].
pub const DONT_CARE: Symbol = EPSILON - 1;
/// The level of a state of an NFT unless set otherwise.
pub const DEFAULT_LEVEL: Level = 0;
/// The number of levels of an NFT unless set otherwise.
pub const DEFAULT_NUM_LEVELS: usize = 2;

/// How a transition spanning more than one level reads its symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JumpMode {
	/// The symbol on every spanned level.
	RepeatSymbol,
	/// The symbol, then [`DONT_CARE`]; [`EPSILON`] stays [`EPSILON`] everywhere.
	AppendDontCares,
	/// No jumps.
	NoJump,
}

/// How [`Levels::get_minimal_level_of`] orders levels (libmata's `Levels::Ordering`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LevelOrdering {
	/// `0 < 1 < ... < num_levels - 1`.
	Minimal,
	/// `1 < 2 < ... < num_levels - 1 < 0`: the level a transition reaches first.
	Next,
}

impl LevelOrdering {
	/// Whether `lhs` precedes `rhs`.
	#[must_use]
	#[inline]
	pub const fn less(self, lhs: Level, rhs: Level) -> bool {
		match self {
			LevelOrdering::Minimal => lhs < rhs,
			LevelOrdering::Next => lhs != 0 && (rhs == 0 || lhs < rhs),
		}
	}
}

/// The levels of the states, and the number of levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Levels {
	/// The level of each state.
	pub levels: Vec<Level>,
	/// The number of levels.
	pub num_levels: usize,
}

impl Default for Levels {
	fn default() -> Self {
		Self::new(DEFAULT_NUM_LEVELS)
	}
}

impl Levels {
	/// No states, `num_levels` levels.
	#[must_use]
	pub const fn new(num_levels: usize) -> Self {
		Levels {
			levels: Vec::new(),
			num_levels,
		}
	}

	/// `count` states on `level`.
	///
	/// # Panics
	///
	/// When `level` is outside the levels.
	#[must_use]
	pub fn filled(num_levels: usize, count: usize, level: Level) -> Self {
		assert!(
			(level as usize) < num_levels,
			"level out of range of the number of levels"
		);
		Levels {
			levels: vec![level; count],
			num_levels,
		}
	}

	/// The levels in `levels`, with the number of levels they use.
	#[must_use]
	pub fn from_used(levels: Vec<Level>) -> Self {
		let num_levels = levels
			.iter()
			.max()
			.map_or(DEFAULT_NUM_LEVELS, |&max| max as usize + 1);
		Levels { levels, num_levels }
	}

	/// The number of states with a level.
	#[must_use]
	#[inline]
	pub fn len(&self) -> usize {
		self.levels.len()
	}

	/// Whether no state has a level.
	#[must_use]
	#[inline]
	pub fn is_empty(&self) -> bool {
		self.levels.is_empty()
	}

	/// The level of `state`.
	#[must_use]
	#[inline]
	pub fn get(&self, state: State) -> Level {
		self.levels[state as usize]
	}

	/// Sets the level of `state`, giving the states before it the default level if they have none.
	///
	/// # Panics
	///
	/// When `level` is outside the levels.
	pub fn set(&mut self, state: State, level: Level) {
		assert!(
			(level as usize) < self.num_levels,
			"level out of range of the number of levels"
		);
		let state = state as usize;
		if state == self.levels.len() {
			self.levels.push(level);
		} else {
			if self.levels.len() < state {
				self.levels.resize(state + 1, DEFAULT_LEVEL);
			}
			self.levels[state] = level;
		}
	}

	/// The level after `level`.
	#[must_use]
	#[inline]
	pub fn next_level_after(&self, level: Level) -> Level {
		(level + 1) % self.num_levels as Level
	}

	/// Whether a transition may lead from `source` to `target`: up, or to level 0.
	#[must_use]
	#[inline]
	pub const fn can_follow(source: Level, target: Level) -> bool {
		source < target || target == 0
	}

	/// The number of levels used by the states, if any.
	#[must_use]
	pub fn num_levels_used(&self) -> Option<usize> {
		self.levels.iter().max().map(|&max| max as usize + 1)
	}

	/// How many states are on `level`.
	#[must_use]
	pub fn count(&self, level: Level) -> usize {
		self.levels.iter().filter(|&&other| other == level).count()
	}

	/// The levels of `states`, in their order (libmata's `Levels::get_levels_of`).
	#[must_use]
	pub fn get_levels_of(&self, states: &[State]) -> Vec<Level> {
		states.iter().map(|&state| self.get(state)).collect()
	}

	/// The sorted, unique states of `states` on each level (libmata's `Levels::map_levels_to`).
	#[must_use]
	pub fn map_levels_to(&self, states: impl IntoIterator<Item = State>) -> Vec<Vec<State>> {
		let mut result = vec![Vec::new(); self.num_levels];
		for state in states {
			result[self.get(state) as usize].push(state);
		}
		for level_states in &mut result {
			if !level_states.is_sorted() {
				level_states.sort_unstable();
			}
			level_states.dedup();
		}
		result
	}

	/// The least level of `states` by `ordering`, if any (libmata's `Levels::get_minimal_level_of`).
	#[must_use]
	pub fn get_minimal_level_of(&self, states: &[State], ordering: LevelOrdering) -> Option<Level> {
		let mut levels = states.iter().map(|&state| self.get(state));
		let first = levels.next()?;
		Some(levels.fold(first, |least, level| {
			if ordering.less(level, least) {
				level
			} else {
				least
			}
		}))
	}

	/// The least level of `states` by [`LevelOrdering::Next`] (libmata's `Levels::get_minimal_next_level_of`).
	#[must_use]
	pub fn get_minimal_next_level_of(&self, states: &[State]) -> Option<Level> {
		self.get_minimal_level_of(states, LevelOrdering::Next)
	}
}

/// An NFT whose levels break libmata's invariants (`internal::validate_nft_levels`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidLevels(pub String);

impl fmt::Display for InvalidLevels {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for InvalidLevels {}

/// A nondeterministic finite transducer.
#[derive(Clone, Debug, Default)]
pub struct Nft {
	/// The transitions, initial and final states, as an NFA over the levels.
	pub aut: Nfa,
	/// The levels of the states.
	pub levels: Levels,
}

impl Nft {
	/// The transducer with no states and `num_levels` levels.
	#[must_use]
	pub const fn new(num_levels: usize) -> Self {
		Nft {
			aut: Nfa::new(),
			levels: Levels::new(num_levels),
		}
	}

	/// The transducer of `num_states` states on level 0, without transitions.
	#[must_use]
	pub fn with_states(num_states: usize, num_levels: usize) -> Self {
		Nft {
			aut: Nfa::with_states(num_states),
			levels: Levels::filled(num_levels, num_states, DEFAULT_LEVEL),
		}
	}

	/// The transducer of `aut`, its states on `default_level` (libmata's `Nft::from_nfa`).
	#[must_use]
	pub fn from_nfa(aut: Nfa, num_levels: usize, default_level: Level) -> Self {
		let num_states = aut.num_states();
		Nft {
			aut,
			levels: Levels::filled(num_levels, num_states, default_level),
		}
	}

	/// The number of states, as for an NFA: the levels are not counted.
	#[must_use]
	#[inline]
	pub fn num_states(&self) -> usize {
		self.aut.num_states()
	}

	/// The targets of `source --symbol-->`, without unwinding jumps or allocating.
	#[must_use]
	pub fn get_successors(&self, source: State, symbol: Symbol) -> &SmallStateSet {
		self.aut.get_successors(source, symbol)
	}

	/// Whether `symbol` is the default epsilon symbol.
	#[must_use]
	pub const fn is_epsilon(symbol: Symbol) -> bool {
		Nfa::is_epsilon(symbol)
	}

	/// The number of entries on `level` in the level vector.
	#[doc(alias = "num_of_states_with_level")]
	#[must_use]
	pub fn num_states_with_level(&self, level: Level) -> usize {
		self.levels.count(level)
	}

	/// Clears all states, transitions and endpoint sets while preserving `num_levels`.
	pub fn clear(&mut self) {
		self.aut.clear();
		self.levels.levels.clear();
	}

	/// Whether the state numbering, transitions, endpoints, per-state levels and level count all match.
	#[must_use]
	pub fn is_identical(&self, other: &Self) -> bool {
		self.levels == other.levels && self.aut.is_identical(&other.aut)
	}

	/// The sorted, distinct symbols used on transitions (libmata's alphabet-free
	/// `Nft::get_symbols_to_work_with`).
	#[must_use]
	pub fn get_symbols_to_work_with(&self) -> Vec<Symbol> {
		let mut symbols = Vec::new();
		for post in self.aut.delta.posts() {
			for entry in post.iter() {
				symbols.push(entry.symbol);
			}
		}
		symbols.sort_unstable();
		symbols.dedup();
		symbols
	}

	/// Adds a state on level 0.
	pub fn add_state(&mut self) -> State {
		let state = self.aut.add_state();
		self.levels.set(state, DEFAULT_LEVEL);
		state
	}

	/// Adds the states up to `state`, the new ones on level 0, and returns `state`.
	pub fn add_state_at(&mut self, state: State) -> State {
		if state as usize >= self.levels.len() {
			self.levels.levels.resize(state as usize + 1, DEFAULT_LEVEL);
		}
		self.aut.delta.grow_to(state as usize + 1);
		state
	}

	/// Adds a state on `level`.
	pub fn add_state_with_level(&mut self, level: Level) -> State {
		let state = self.aut.add_state();
		self.levels.set(state, level);
		state
	}

	/// Adds the states up to `state` and sets the level of `state`.
	pub fn add_state_at_with_level(&mut self, state: State, level: Level) -> State {
		self.levels.set(state, level);
		self.aut.delta.grow_to(state as usize + 1);
		state
	}

	fn insert_word_unleveled(&mut self, source: State, word: &[Symbol], target: State) {
		let (&last, inner) = word.split_last().expect("a nonempty word");
		let mut previous = source;
		for &symbol in inner {
			let state = self.aut.add_state();
			self.aut.add_transition(previous, symbol, state);
			previous = state;
		}
		self.aut.add_transition(previous, last, target);
	}

	/// Inserts `word` as a path of fresh states from `source` to `target`, on consecutive levels.
	///
	/// # Errors
	///
	/// When `source` and `target` are on different levels.
	///
	/// # Panics
	///
	/// When `word` is empty.
	pub fn insert_word(
		&mut self,
		source: State,
		word: &[Symbol],
		target: State,
	) -> Result<State, InvalidLevels> {
		self.add_state_at(source.max(target));
		if self.levels.get(source) != self.levels.get(target) {
			return Err(InvalidLevels(
				"Inserting word between source and target states with different levels.".to_owned(),
			));
		}
		let first_new = self.num_states() as State;
		self.insert_word_unleveled(source, word, target);
		let mut level = self.levels.next_level_after(self.levels.get(source));
		for state in first_new..self.num_states() as State {
			self.add_state_at_with_level(state, level);
			level = self.levels.next_level_after(level);
		}
		Ok(target)
	}

	/// Inserts `word` from `source` to a new state on the level of `source`.
	///
	/// # Errors
	///
	/// See [`Nft::insert_word`].
	pub fn insert_word_to_new(
		&mut self,
		source: State,
		word: &[Symbol],
	) -> Result<State, InvalidLevels> {
		if self.num_states() <= source as usize {
			self.add_state_at(source);
		}
		let target = self.add_state_with_level(self.levels.get(source));
		self.insert_word(source, word, target)
	}

	/// Inserts the word that reads `parts[level]` on each level, padded by [`EPSILON`] to equal lengths.
	///
	/// # Panics
	///
	/// When there is not one part per level or the states are not on one level.
	pub fn insert_word_by_levels(
		&mut self,
		source: State,
		parts: &[Vec<Symbol>],
		target: State,
	) -> State {
		assert_eq!(parts.len(), self.levels.num_levels);
		let level = self.levels.get(source);
		assert_eq!(level, self.levels.get(target));
		if self.levels.num_levels == 1 {
			return self
				.insert_word(source, &parts[0], target)
				.expect("same level");
		}
		let mut positions = vec![0usize; parts.len()];
		let mut next_symbol = |level: Level| {
			let position = &mut positions[level as usize];
			let symbol = parts[level as usize]
				.get(*position)
				.copied()
				.unwrap_or(EPSILON);
			if *position < parts[level as usize].len() {
				*position += 1;
			}
			symbol
		};
		let mut inner_level = self.levels.next_level_after(level);
		let mut inner = self.add_state_with_level(inner_level);
		self.aut.add_transition(source, next_symbol(level), inner);
		let mut previous = inner;
		let mut previous_level = inner_level;
		let max_len = parts.iter().map(Vec::len).max().unwrap_or(0);
		let total = self.levels.num_levels * max_len;
		if total != 0 {
			for _ in 1..total - 1 {
				inner_level = self.levels.next_level_after(previous_level);
				inner = self.add_state_with_level(inner_level);
				self.aut
					.add_transition(previous, next_symbol(previous_level), inner);
				previous = inner;
				previous_level = inner_level;
			}
		}
		self.aut
			.add_transition(previous, next_symbol(previous_level), target);
		target
	}

	/// Inserts interleaved level words from `source` to a new state on the same level.
	pub fn insert_word_by_levels_to_new(&mut self, source: State, parts: &[Vec<Symbol>]) -> State {
		let target = self.add_state_with_level(self.levels.get(source));
		self.insert_word_by_levels(source, parts, target)
	}

	/// Adds one transition over `symbols` from `source` to `target`.
	///
	/// # Errors
	///
	/// See [`Nft::insert_word`].
	pub fn add_transition_by_levels(
		&mut self,
		source: State,
		symbols: &[Symbol],
		target: State,
	) -> Result<State, InvalidLevels> {
		self.insert_word(source, symbols, target)
	}

	/// Adds one transition over `symbols` from `source` to a new state on the source level.
	///
	/// # Errors
	///
	/// See [`Nft::insert_word_to_new`].
	pub fn add_transition_by_levels_to_new(
		&mut self,
		source: State,
		symbols: &[Symbol],
	) -> Result<State, InvalidLevels> {
		self.insert_word_to_new(source, symbols)
	}

	/// Adds a transition over `symbol` spanning `length` levels to a new state.
	pub fn add_transition_with_length(
		&mut self,
		source: State,
		symbol: Symbol,
		length: usize,
		jump_mode: JumpMode,
	) -> State {
		if length == 0 {
			return source;
		}
		let source_level = self.levels.get(source);
		debug_assert!(source_level as usize + length <= self.levels.num_levels);
		let target_level = ((source_level as usize + length) % self.levels.num_levels) as Level;
		let target = self.add_state_with_level(target_level);
		if length == 1 || jump_mode == JumpMode::RepeatSymbol {
			self.aut.add_transition(source, symbol, target);
			return target;
		}
		let mut inner_source = source;
		for inner_level in source_level + 1..source_level + length as Level {
			let inner_target = self.add_state_with_level(inner_level);
			self.aut.add_transition(inner_source, symbol, inner_target);
			inner_source = inner_target;
		}
		self.aut.add_transition(inner_source, symbol, target);
		target
	}

	/// Adds transitions over `symbol` from `source` to `targets`, which share a level.
	///
	/// # Panics
	///
	/// When `targets` is empty.
	pub fn add_transition_with_same_level_targets(
		&mut self,
		source: State,
		symbol: Symbol,
		targets: &[State],
		jump_mode: JumpMode,
	) {
		let target_level = self.levels.get(targets[0]);
		let source_level = self.levels.get(source);
		let length = if target_level == 0 {
			self.levels.num_levels
		} else {
			target_level as usize
		} - source_level as usize;
		debug_assert!(length > 0);
		if length == 1 || jump_mode == JumpMode::RepeatSymbol {
			let post = self.aut.delta.mutable_state_post(source);
			let symbol_post = post.find_or_insert(symbol);
			for &target in targets {
				symbol_post.targets.insert(target);
			}
			return;
		}
		let mut inner_source = source;
		for inner_level in source_level + 1..source_level + length as Level {
			let inner_target = self.add_state_with_level(inner_level);
			self.aut.add_transition(inner_source, symbol, inner_target);
			inner_source = inner_target;
		}
		let post = self.aut.delta.mutable_state_post(inner_source);
		let index = post.search(symbol).expect_err("a fresh inner state");
		post.insert(
			index,
			SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(targets),
			},
		);
	}

	/// Adds a transition from `source` to one `target` on the target's next level.
	pub fn add_transition_with_target(
		&mut self,
		source: State,
		symbol: Symbol,
		target: State,
		jump_mode: JumpMode,
	) {
		self.add_transition_with_same_level_targets(source, symbol, &[target], jump_mode);
	}

	/// Adds the identity over `symbol` at `state` (libmata's `Nft::insert_identity`).
	///
	/// # Panics
	///
	/// Never: the identity starts and ends at one state.
	pub fn insert_identity(&mut self, state: State, symbol: Symbol, jump_mode: JumpMode) {
		self.add_state_at(state);
		if jump_mode == JumpMode::RepeatSymbol && self.levels.get(state) == 0 {
			self.aut.add_transition(state, symbol, state);
		} else {
			let word = vec![symbol; self.levels.num_levels];
			self.insert_word(state, &word, state)
				.expect("the same state");
		}
	}

	/// Adds the identity over every symbol of `symbols` at `state`.
	pub fn insert_identity_symbols(
		&mut self,
		state: State,
		symbols: &[Symbol],
		jump_mode: JumpMode,
	) {
		for &symbol in symbols {
			self.insert_identity(state, symbol, jump_mode);
		}
	}

	/// Whether a transition spans more than one level.
	#[must_use]
	pub fn contains_jump_transitions(&self) -> bool {
		if self.levels.num_levels == 1 {
			return false;
		}
		let num_levels = self.levels.num_levels as Level;
		let posts = self.aut.delta.posts();
		let levels = self.levels.levels.as_slice();
		posts
			.iter()
			.zip(&levels[..posts.len()])
			.any(|(post, &level)| {
				let next = if level + 1 == num_levels {
					0
				} else {
					level + 1
				};
				post.iter().any(|entry| {
					entry
						.targets
						.iter()
						.any(|&target| levels.get(target as usize) != Some(&next))
				})
			})
	}

	/// Checks the invariants of libmata's `internal::validate_nft_levels`.
	///
	/// # Errors
	///
	/// Names the first broken invariant.
	pub fn validate_levels(&self, operation: &str) -> Result<(), InvalidLevels> {
		let levels = &self.levels;
		if levels.len() < self.num_states() {
			return Err(InvalidLevels(format!(
				"{operation}: the level vector has {} entries for {} states",
				levels.len(),
				self.num_states()
			)));
		}
		for (state, &level) in levels.levels.iter().enumerate() {
			if level as usize >= levels.num_levels {
				return Err(InvalidLevels(format!(
					"{operation}: state {state} has level {level} outside [0, {})",
					levels.num_levels
				)));
			}
		}
		for (kind, states) in [("initial", &self.aut.initial), ("final", &self.aut.final_)] {
			for state in states {
				let level = levels.get(state);
				if level != 0 {
					return Err(InvalidLevels(format!(
						"{operation}: {kind} state {state} has level {level}, expected 0"
					)));
				}
			}
		}
		for (source, post) in self.aut.delta.posts().iter().enumerate() {
			let source_level = levels.levels[source];
			if source_level == 0 {
				continue;
			}
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					let target_level = levels.get(target);
					if target_level != 0 && target_level <= source_level {
						return Err(InvalidLevels(format!(
							"{operation}: the transition {source} -> {target} leads from level {source_level} to \
							 level {target_level}; a transition out of an inner state must reach a strictly higher \
							 level or level 0"
						)));
					}
				}
			}
		}
		Ok(())
	}

	/// Removes the states that are not useful, with their levels (libmata's `Nft::trim`).
	pub fn trim(&mut self) {
		let useful = self.aut.get_useful_states();
		self.trim_levels(&useful);
		self.aut.trim_useful(&useful);
	}

	/// Trims the NFT and returns each old state's new ID, or [`State::MAX`] for a removed state.
	pub fn trim_with_renaming(&mut self) -> Vec<State> {
		let useful = self.aut.get_useful_states();
		self.trim_levels(&useful);
		self.aut.trim_useful_impl::<true>(&useful)
	}

	/// Trims an NFT whose every state is reachable, by removing only the states that cannot reach a final state.
	///
	/// # Panics
	///
	/// In debug builds, if any state is unreachable.
	pub fn trim_reachable(&mut self) {
		let useful = self.coaccessible_states();
		self.trim_levels(&useful);
		self.aut.trim_useful(&useful);
	}

	/// Like [`Nft::trim_reachable`], returning each old state's new ID, or [`State::MAX`] if removed.
	///
	/// # Panics
	///
	/// In debug builds, if any state is unreachable.
	pub fn trim_reachable_with_renaming(&mut self) -> Vec<State> {
		let useful = self.coaccessible_states();
		self.trim_levels(&useful);
		self.aut.trim_useful_impl::<true>(&useful)
	}

	fn coaccessible_states(&self) -> Vec<bool> {
		let num_states = self.num_states();
		debug_assert!(
			self.aut
				.reachable_states()
				.into_iter()
				.all(|reached| reached)
		);
		let mut offsets = vec![0; num_states + 1];
		for transition in self.aut.delta.transitions() {
			offsets[transition.target as usize + 1] += 1;
		}
		let mut total = 0;
		for offset in &mut offsets[1..] {
			let degree = *offset;
			*offset = total;
			total += degree;
		}
		let mut predecessors = vec![0; total];
		for transition in self.aut.delta.transitions() {
			let cursor = &mut offsets[transition.target as usize + 1];
			predecessors[*cursor] = transition.source;
			*cursor += 1;
		}
		let mut useful = vec![false; num_states];
		let mut worklist: Vec<_> = self.aut.final_.iter().collect();
		for &state in &worklist {
			useful[state as usize] = true;
		}
		while let Some(state) = worklist.pop() {
			let state = state as usize;
			for &source in &predecessors[offsets[state]..offsets[state + 1]] {
				if !useful[source as usize] {
					useful[source as usize] = true;
					worklist.push(source);
				}
			}
		}
		useful
	}

	fn trim_levels(&mut self, useful: &[bool]) {
		let mut state = 0;
		self.levels.levels.retain(|_| {
			let keep = useful.get(state).copied().unwrap_or(false);
			state += 1;
			keep
		});
	}

	/// Unites the initial states into one new state unless there is at most one (libmata's
	/// `Nft::unify_initial`).
	pub fn unify_initial(&mut self, force_new_state: bool) {
		if !force_new_state && self.aut.initial.len() <= 1 {
			return;
		}
		let is_final = self
			.aut
			.initial
			.iter()
			.any(|state| self.aut.final_.contains(state));
		let new_state = self.add_state();
		let mut iter = SyncIter::new();
		for state in &self.aut.initial {
			iter.push(self.aut.delta.state_post(state));
		}
		let mut post = StatePost::new();
		while iter.advance() {
			let symbol = iter.symbol();
			post.push(SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(&iter.unify_targets()),
			});
		}
		*self.aut.delta.mutable_state_post(new_state) = post;
		if is_final {
			self.aut.final_.insert(new_state);
		}
		self.aut.initial.clear();
		self.aut.initial.insert(new_state);
	}

	/// Unites the final states into one new state unless there is at most one (libmata's
	/// `Nft::unify_final`).
	pub fn unify_final(&mut self, force_new_state: bool) {
		if !force_new_state && self.aut.final_.len() <= 1 {
			return;
		}
		let is_initial = self
			.aut
			.final_
			.iter()
			.any(|state| self.aut.initial.contains(state));
		let new_state = self.add_state();
		for post in self.aut.delta.posts_mut() {
			for symbol_post in post.iter_mut() {
				if symbol_post
					.targets
					.iter()
					.any(|&target| self.aut.final_.contains(target))
				{
					symbol_post.targets.push_back(new_state);
				}
			}
		}
		if is_initial {
			self.aut.initial.insert(new_state);
		}
		self.aut.final_.clear();
		self.aut.final_.insert(new_state);
	}

	/// Whether there is one initial state and no two transitions of a state over overlapping symbols lead to
	/// different states.
	#[must_use]
	pub fn is_deterministic(&self) -> bool {
		if self.aut.initial.len() != 1 {
			return false;
		}
		self.aut.delta.posts().iter().all(|post| {
			let mut dont_care = None;
			for symbol_post in post.iter() {
				if symbol_post.targets.len() != 1 {
					return false;
				}
				if symbol_post.symbol == DONT_CARE {
					dont_care = Some(symbol_post.targets[0]);
				}
			}
			dont_care.is_none_or(|dont_care| {
				post.iter().all(|symbol_post| {
					symbol_post.symbol >= DONT_CARE || symbol_post.targets[0] == dont_care
				})
			})
		})
	}

	/// Copies the transitions and endpoints as an NFA without unwinding jumps.
	#[must_use]
	pub fn to_nfa_copy(&self) -> Nfa {
		self.aut.clone()
	}

	/// Moves the transitions and endpoints out as an NFA without unwinding jumps.
	/// The level vector is unchanged.
	#[must_use]
	pub fn to_nfa_move(&mut self) -> Nfa {
		std::mem::take(&mut self.aut)
	}

	/// The transducer read as an NFA, with jumps unwound (libmata's `to_nfa_update_copy`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn to_nfa_update_copy(
		&self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Nfa, InvalidLevels> {
		Ok(self.unwind_jumps(dont_care_replacements, jump_mode)?.aut)
	}

	/// The transducer consumed and read as an NFA, with jumps unwound (libmata's `to_nfa_update_move`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn to_nfa_update_move(
		mut self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Nfa, InvalidLevels> {
		self.unwind_jumps_in_place(dont_care_replacements, jump_mode)?;
		Ok(self.aut)
	}

	/// A copy with jumps unwound (libmata's `Nft::unwind_jumps`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn unwind_jumps(
		&self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Nft, InvalidLevels> {
		let mut result = self.clone();
		result.unwind_jumps_in_place(dont_care_replacements, jump_mode)?;
		Ok(result)
	}

	/// Unwinds every jump into single-level transitions and spells out [`DONT_CARE`] over
	/// `dont_care_replacements` unless that is `[DONT_CARE]` (libmata's `Nft::unwind_jumps_inplace`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn unwind_jumps_in_place(
		&mut self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<(), InvalidLevels> {
		self.validate_levels("unwind_jumps_inplace")?;
		let dont_care_for_dont_care = dont_care_replacements == [DONT_CARE];
		let num_delta_states = self.aut.delta.num_states();
		let num_levels = self.levels.num_levels as Level;
		let span = |source: Level, target: Level| {
			if target == 0 {
				num_levels - source
			} else {
				target - source
			}
		};
		let mut num_fresh = 0usize;
		let mut rewritten_sources = Vec::new();
		for source in 0..num_delta_states {
			let source_level = self.levels.levels[source];
			let mut rewritten = false;
			for symbol_post in self.aut.delta.posts()[source].iter() {
				let spelled = symbol_post.symbol == DONT_CARE && !dont_care_for_dont_care;
				for &target in &symbol_post.targets {
					let diff = span(source_level, self.levels.get(target));
					if diff > 1 {
						num_fresh += diff as usize - 1;
						rewritten = true;
					} else if diff == 1 && spelled {
						rewritten = true;
					}
				}
			}
			if rewritten {
				rewritten_sources.push(source as State);
			}
		}
		let first_fresh = self.num_states();
		if num_fresh > 0 {
			self.aut.delta.grow_to(first_fresh + num_fresh);
			if self.levels.len() < first_fresh + num_fresh {
				self.levels
					.levels
					.resize(first_fresh + num_fresh, DEFAULT_LEVEL);
			}
		}
		let mut next_fresh = first_fresh as State;
		let mut spelled_moves: Vec<(Symbol, State)> = Vec::new();
		let mut fresh_targets: Vec<State> = Vec::new();
		for source in rewritten_sources {
			let source_level = self.levels.get(source);
			let old_post = std::mem::take(self.aut.delta.mutable_state_post(source));
			let mut state_post = StatePost::new();
			spelled_moves.clear();
			for symbol_post in old_post.iter() {
				let symbol = symbol_post.symbol;
				let spelled = symbol == DONT_CARE && !dont_care_for_dont_care;
				let mut kept = SmallStateSet::new();
				fresh_targets.clear();
				for &target in &symbol_post.targets {
					let target_level = self.levels.get(target);
					let diff = span(source_level, target_level);
					if diff == 1 && spelled {
						push_replacements(&mut spelled_moves, dont_care_replacements, target);
					} else if diff > 1 {
						let first = self.unwind_chain(
							&mut next_fresh,
							source_level,
							symbol,
							target,
							jump_mode,
							dont_care_replacements,
						);
						if spelled {
							push_replacements(&mut spelled_moves, dont_care_replacements, first);
						} else {
							fresh_targets.push(first);
						}
					} else {
						kept.push_back(target);
					}
				}
				for &fresh in &fresh_targets {
					kept.push_back(fresh);
				}
				if !kept.is_empty() {
					state_post.push(SymbolPost {
						symbol,
						targets: kept,
					});
				}
			}
			if !spelled_moves.is_empty() {
				spelled_moves.sort_unstable();
				spelled_moves.dedup();
				state_post = merge_spelled(state_post, &spelled_moves);
			}
			*self.aut.delta.mutable_state_post(source) = state_post;
		}
		Ok(())
	}

	/// Spells the jump `source --symbol--> target` out through fresh states numbered from `next_fresh`, one
	/// per inner level; returns the first one.
	fn unwind_chain(
		&mut self,
		next_fresh: &mut State,
		source_level: Level,
		symbol: Symbol,
		target: State,
		jump_mode: JumpMode,
		replacements: &[Symbol],
	) -> State {
		let num_levels = self.levels.num_levels as Level;
		let target_level = self.levels.get(target);
		let first = *next_fresh;
		*next_fresh += 1;
		self.levels.levels[first as usize] = source_level + 1;
		// EPSILON reads as EPSILON on every level even under AppendDontCares.
		let inner_symbol = if jump_mode == JumpMode::AppendDontCares && symbol != EPSILON {
			DONT_CARE
		} else {
			symbol
		};
		let before_target = if target_level == 0 {
			num_levels - 1
		} else {
			target_level - 1
		};
		let mut inner_source = first;
		let mut inner_level = source_level + 2;
		while inner_level - 1 < before_target {
			let inner_target = *next_fresh;
			*next_fresh += 1;
			self.levels.levels[inner_target as usize] = inner_level;
			self.set_fresh_link(inner_source, inner_symbol, inner_target, replacements);
			inner_source = inner_target;
			inner_level += 1;
		}
		self.set_fresh_link(inner_source, inner_symbol, target, replacements);
		first
	}

	/// The one link of a chain from `fresh`, over every replacement of [`DONT_CARE`] but itself.
	fn set_fresh_link(
		&mut self,
		fresh: State,
		symbol: Symbol,
		target: State,
		replacements: &[Symbol],
	) {
		let dont_care_for_dont_care = replacements == [DONT_CARE];
		let post = self.aut.delta.mutable_state_post(fresh);
		if symbol == DONT_CARE && !dont_care_for_dont_care {
			for &replacement in replacements {
				if replacement != DONT_CARE {
					post.push(SymbolPost::single(replacement, target));
				}
			}
		} else {
			post.push(SymbolPost::single(symbol, target));
		}
	}

	/// A copy with single-symbol chains collapsed into jumps (libmata's `Nft::wind_jumps`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn wind_jumps(&self, jump_mode: JumpMode) -> Result<Nft, InvalidLevels> {
		let mut result = self.clone();
		result.wind_jumps_in_place(jump_mode)?;
		Ok(result)
	}

	/// Collapses chains of transitions through inner states with one symbol post into jumps (libmata's
	/// `Nft::wind_jumps_inplace`).
	///
	/// # Errors
	///
	/// See [`Nft::validate_levels`].
	pub fn wind_jumps_in_place(&mut self, jump_mode: JumpMode) -> Result<(), InvalidLevels> {
		self.validate_levels("wind_jumps_inplace")?;
		if jump_mode == JumpMode::NoJump || self.levels.num_levels <= 1 {
			return Ok(());
		}
		let num_states = self.num_states();
		let num_delta_states = self.aut.delta.num_states();
		let levels = &self.levels.levels;
		let mut skipped = vec![false; num_states];
		let mut skipped_symbol = vec![0; num_states];
		let mut bypass: Vec<Vec<State>> = vec![Vec::new(); num_states];
		let skips =
			|skipped: &[bool], skipped_symbol: &[Symbol], source: State, symbol, target: State| {
				skipped[target as usize]
					&& levels[target as usize] > levels[source as usize]
					&& if jump_mode == JumpMode::AppendDontCares {
						symbol != EPSILON
					} else {
						symbol == skipped_symbol[target as usize]
					}
			};
		let resolve = |skipped: &[bool],
		               skipped_symbol: &[Symbol],
		               bypass: &[Vec<State>],
		               source: State,
		               symbol_post: &SymbolPost| {
			let mut resolved = Vec::new();
			for &target in &symbol_post.targets {
				if skips(skipped, skipped_symbol, source, symbol_post.symbol, target) {
					resolved.extend_from_slice(&bypass[target as usize]);
				} else {
					resolved.push(target);
				}
			}
			resolved.sort_unstable();
			resolved.dedup();
			resolved
		};
		let mut candidates: Vec<State> = (0..num_delta_states as State)
			.filter(|&state| {
				levels[state as usize] != 0 && self.aut.delta.posts()[state as usize].len() == 1
			})
			.collect();
		candidates.sort_by_key(|&state| std::cmp::Reverse(levels[state as usize]));
		let mut found = false;
		for state in candidates {
			let symbol_post = &self.aut.delta.posts()[state as usize][0];
			if jump_mode == JumpMode::AppendDontCares && symbol_post.symbol != DONT_CARE {
				continue;
			}
			let source_level = levels[state as usize];
			if !symbol_post.targets.iter().all(|&target| {
				levels[target as usize] == 0 || levels[target as usize] > source_level
			}) {
				continue;
			}
			bypass[state as usize] =
				resolve(&skipped, &skipped_symbol, &bypass, state, symbol_post);
			skipped_symbol[state as usize] = symbol_post.symbol;
			skipped[state as usize] = true;
			found = true;
		}
		if !found {
			return Ok(());
		}
		for source in 0..num_delta_states {
			let post = &self.aut.delta.posts()[source];
			if !post.iter().any(|symbol_post| {
				symbol_post.targets.iter().any(|&target| {
					skips(
						&skipped,
						&skipped_symbol,
						source as State,
						symbol_post.symbol,
						target,
					)
				})
			}) {
				continue;
			}
			let wound = StatePost(
				post.iter()
					.map(|symbol_post| SymbolPost {
						symbol: symbol_post.symbol,
						targets: SmallStateSet::from_sorted(&resolve(
							&skipped,
							&skipped_symbol,
							&bypass,
							source as State,
							symbol_post,
						)),
					})
					.collect(),
			);
			self.aut.delta.posts_mut()[source] = wound;
		}
		Ok(())
	}
}

fn push_replacements(moves: &mut Vec<(Symbol, State)>, replacements: &[Symbol], target: State) {
	moves.extend(
		replacements
			.iter()
			.filter(|&&symbol| symbol != DONT_CARE)
			.map(|&symbol| (symbol, target)),
	);
}

fn merge_spelled(state_post: StatePost, moves: &[(Symbol, State)]) -> StatePost {
	let mut merged = StatePost(Vec::with_capacity(state_post.len() + moves.len()));
	let mut posts = state_post.0.into_iter().peekable();
	let mut index = 0;
	while index < moves.len() {
		let symbol = moves[index].0;
		while posts.peek().is_some_and(|post| post.symbol < symbol) {
			merged.push(posts.next().expect("peeked"));
		}
		let mut spelled = SmallStateSet::new();
		while index < moves.len() && moves[index].0 == symbol {
			spelled.push_back(moves[index].1);
			index += 1;
		}
		if posts.peek().is_some_and(|post| post.symbol == symbol) {
			for &target in &posts.next().expect("peeked").targets {
				spelled.insert(target);
			}
		}
		merged.push(SymbolPost {
			symbol,
			targets: spelled,
		});
	}
	merged.extend(posts);
	merged
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn default_transducer_accepts_two_tape_construction() {
		let mut nft = Nft::default();
		let start = nft.add_state();
		let end = nft.add_state();
		nft.insert_word_by_levels(start, &[vec![7], vec![8]], end);
		assert!(!nft.contains_jump_transitions());
	}

	#[test]
	fn clear_identity_and_symbol_collection_cover_levels_and_special_symbols() {
		let mut nft = Nft::with_states(2, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.add_transition(0, 7, 1);
		nft.aut.add_transition(0, DONT_CARE, 1);
		nft.aut.add_transition(0, EPSILON, 1);
		assert_eq!(nft.get_symbols_to_work_with(), [7, DONT_CARE, EPSILON]);
		let mut other = nft.clone();
		assert!(nft.is_identical(&other));
		other.levels.num_levels = 3;
		assert!(!nft.is_identical(&other));
		other = nft.clone();
		other.levels.set(1, 1);
		assert!(!nft.is_identical(&other));
		nft.clear();
		assert_eq!(nft.levels.num_levels, 2);
		assert_eq!(nft.num_states(), 0);
		assert!(nft.aut.initial.is_empty() && nft.aut.final_.is_empty());
	}

	fn jump() -> Nft {
		let mut nft = Nft::with_states(1, 3);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.add_transition(0, 7, 0);
		nft
	}

	#[test]
	fn unwinding_append_dont_cares_spells_wildcards() {
		let nft = jump();
		let unwound = nft
			.unwind_jumps(&[1, 2], JumpMode::AppendDontCares)
			.unwrap();
		assert!(!unwound.contains_jump_transitions());
		assert_eq!(unwound.aut.delta.num_transitions(), 5);
		assert_eq!(unwound.levels.levels, [0, 1, 2]);
		assert!(unwound.aut.delta.contains(1, 1, 2));
		assert!(unwound.aut.delta.contains(1, 2, 2));
	}

	#[test]
	fn winding_restores_a_repeated_jump() {
		let unwound = jump()
			.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
			.unwrap();
		let mut wound = unwound.wind_jumps(JumpMode::RepeatSymbol).unwrap();
		wound.trim();
		assert!(wound.aut.delta.contains(0, 7, 0));
		assert_eq!(wound.num_states(), 1);
	}

	#[test]
	fn invalid_inner_transition_is_rejected() {
		let mut nft = Nft::with_states(2, 3);
		nft.levels.levels = vec![2, 1];
		nft.aut.add_transition(0, 1, 1);
		assert!(nft.validate_levels("test").is_err());
	}

	#[test]
	fn level_queries() {
		// libmata's `mata::nft::Levels` test.
		let levels = Levels {
			levels: vec![1, 0, 1, 0, 4, 2, 0],
			num_levels: 5,
		};
		assert_eq!(levels.get_levels_of(&[0, 2, 4, 5]), vec![1, 1, 4, 2]);
		assert_eq!(levels.get_minimal_next_level_of(&[0, 1, 4, 5]), Some(1));
		assert_eq!(levels.get_minimal_next_level_of(&[1, 4, 5]), Some(2));
		assert_eq!(levels.get_minimal_next_level_of(&[1, 4]), Some(4));
		assert_eq!(levels.get_minimal_next_level_of(&[1]), Some(0));
		assert_eq!(levels.get_minimal_next_level_of(&[]), None);
		assert_eq!(
			levels.get_minimal_level_of(&[0, 1, 4, 5], LevelOrdering::Minimal),
			Some(0)
		);
		assert_eq!(
			levels.get_minimal_level_of(&[4, 5], LevelOrdering::Minimal),
			Some(2)
		);
		assert_eq!(
			levels.map_levels_to([6, 4, 0, 2, 3, 0]),
			vec![vec![3, 6], vec![0, 2], vec![], vec![], vec![4]]
		);
	}

	#[test]
	fn trim_maps_only_the_states_on_accepting_paths() {
		let mut nft = Nft::with_states(5, 2);
		nft.aut.initial.insert(1);
		nft.aut.final_.insert(4);
		nft.levels.set(3, 1);
		nft.aut.add_transition(1, 7, 3);
		nft.aut.add_transition(3, 8, 4);
		nft.aut.add_transition(1, 9, 2);

		let mut reachable = nft.clone();
		reachable.aut.add_transition(1, 9, 0);
		let expected = [State::MAX, 0, State::MAX, 1, 2];
		assert_eq!(nft.trim_with_renaming(), expected);
		assert_eq!(reachable.trim_reachable_with_renaming(), expected);
		assert_eq!(reachable.levels.levels, [0, 1, 0]);
		assert!(reachable.aut.is_identical(&nft.aut));
		assert!(nft.aut.delta.contains(0, 7, 1) && nft.aut.delta.contains(1, 8, 2));
	}
}
