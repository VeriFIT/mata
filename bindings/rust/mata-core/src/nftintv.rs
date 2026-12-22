//! [`NftIntv`]: an NFT whose per-level transitions carry inclusive symbol intervals.
//!
//! An edge between two level-zero states is a `RepeatSymbol` jump: one symbol chosen from its interval is repeated
//! on every level. It is not an independent choice on each tape. `DONT_CARE` and `EPSILON` keep their NFT meanings.

use std::collections::BTreeSet;

use crate::nfaintv::NfaIntv;
use crate::nft::{DEFAULT_LEVEL, InvalidLevels};
use crate::ops::nft_word;
use crate::ops::nftintv::partition::{AlphabetPartition, JumpClasses, post_from_symbols};
use crate::{
	JumpMode, Level, Levels, Nfa, Nft, Run, SmallStateSet, SparseSet, State, Symbol, SymbolPost,
	Word,
};

pub use crate::nfaintv::{Delta, Interval, IntervalPost, IntervalPostEntry, IntervalTransition};
pub use crate::ops::nft_composition::InvalidComposition;
pub use crate::ops::nft_projection::ProjectsAllLevels;
pub use crate::ops::nft_word::WordQueryError;
pub use crate::ops::word::{EpsilonClosureOpt, PostWorkspace};
pub use crate::{DONT_CARE, EPSILON};

/// A nondeterministic finite transducer with interval-labelled per-level posts.
#[derive(Clone, Debug, Default)]
pub struct NftIntv {
	/// Interval posts indexed by source state.
	pub delta: Delta,
	/// Initial level-zero states.
	pub initial: SparseSet,
	/// Final level-zero states.
	pub final_: SparseSet,
	/// Tape of each state and the number of tapes.
	pub levels: Levels,
}

impl NftIntv {
	/// The transducer with no states and `num_levels` tapes.
	#[must_use]
	pub const fn new(num_levels: usize) -> Self {
		Self {
			delta: Delta::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
			levels: Levels::new(num_levels),
		}
	}

	/// The transducer of `num_states` level-zero states without transitions.
	#[must_use]
	pub fn with_states(num_states: usize, num_levels: usize) -> Self {
		Self {
			delta: Delta::with_states(num_states),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
			levels: Levels::filled(num_levels, num_states, DEFAULT_LEVEL),
		}
	}

	/// An empty transducer carrying `levels`.
	#[must_use]
	pub fn with_levels(levels: Levels) -> Self {
		Self {
			delta: Delta::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
			levels,
		}
	}

	/// Attaches `levels` to an interval NFA without changing its relation.
	#[must_use]
	pub fn from_nfa(aut: NfaIntv, levels: Levels) -> Self {
		let levels = if levels.is_empty() {
			Levels::filled(levels.num_levels, aut.num_states(), DEFAULT_LEVEL)
		} else {
			levels
		};
		Self {
			delta: aut.delta,
			initial: aut.initial,
			final_: aut.final_,
			levels,
		}
	}

	/// Converts an interval NFA with every state on `default_level`.
	#[must_use]
	pub fn from_nfa_with_default(aut: NfaIntv, num_levels: usize, default_level: Level) -> Self {
		let levels = Levels::filled(num_levels, aut.num_states(), default_level);
		Self::from_nfa(aut, levels)
	}

	/// Converts an explicit NFT, merging touching symbols with equal targets.
	#[must_use]
	pub fn from_nft(nft: &Nft) -> Self {
		let mut delta = Delta::with_states(nft.num_states());
		for (source, post) in nft.aut.delta.posts().iter().enumerate() {
			*delta.mutable_post(source as State) = post_from_symbols(post);
		}
		Self {
			delta,
			initial: nft.aut.initial.clone(),
			final_: nft.aut.final_.clone(),
			levels: if nft.levels.is_empty() {
				Levels::filled(nft.levels.num_levels, nft.num_states(), DEFAULT_LEVEL)
			} else {
				nft.levels.clone()
			},
		}
	}

	/// Exact symbol-wise widening. Large intervals intentionally take proportionally large time and space.
	#[must_use]
	pub fn to_nft(&self) -> Nft {
		let mut delta = crate::Delta::with_states(self.num_states());
		for (source, post) in self.delta.posts().iter().enumerate() {
			let result = delta.mutable_state_post(source as State);
			for entry in post.entries() {
				for symbol in entry.interval.lo..=entry.interval.hi {
					result.push(SymbolPost {
						symbol,
						targets: entry.targets.clone(),
					});
				}
			}
		}
		Nft {
			aut: Nfa {
				delta,
				initial: self.initial.clone(),
				final_: self.final_.clone(),
			},
			levels: self.levels.clone(),
		}
	}

	/// One past the largest state named by the relation or an endpoint.
	#[must_use]
	pub fn num_states(&self) -> usize {
		self.initial
			.domain_size()
			.max(self.final_.domain_size())
			.max(self.delta.num_states())
	}

	/// Removes all states, transitions and endpoints while retaining the tape count.
	pub fn clear(&mut self) {
		self.delta.clear();
		self.initial.clear();
		self.initial.truncate();
		self.final_.clear();
		self.final_.truncate();
		self.levels.levels.clear();
	}

	/// Exact equality of state numbering, levels, endpoints and interval posts.
	#[must_use]
	pub fn is_identical(&self, other: &Self) -> bool {
		fn same_set(lhs: &SparseSet, rhs: &SparseSet) -> bool {
			lhs.len() == rhs.len() && lhs.iter().all(|state| rhs.contains(state))
		}
		self.levels == other.levels
			&& same_set(&self.initial, &other.initial)
			&& same_set(&self.final_, &other.final_)
			&& self.delta == other.delta
	}

	/// Adds a fresh level-zero state.
	pub fn add_state(&mut self) -> State {
		let state = self.num_states() as State;
		self.delta.mutable_post(state);
		self.levels.set(state, DEFAULT_LEVEL);
		state
	}

	/// Adds states through `state`, preserving existing levels.
	///
	/// # Panics
	/// If `state` is the reserved no-state sentinel.
	pub fn add_state_at(&mut self, state: State) -> State {
		assert_ne!(
			state,
			State::MAX,
			"the no-state sentinel cannot become a state"
		);
		self.delta.mutable_post(state);
		if state as usize >= self.levels.len() {
			self.levels.levels.resize(state as usize + 1, DEFAULT_LEVEL);
		}
		state
	}

	/// Adds a fresh state on `level`.
	pub fn add_state_with_level(&mut self, level: Level) -> State {
		let state = self.add_state();
		self.levels.set(state, level);
		state
	}

	/// Adds states through `state` and sets its level.
	pub fn add_state_at_with_level(&mut self, state: State, level: Level) -> State {
		self.levels.set(state, level);
		self.delta.mutable_post(state);
		state
	}

	/// Number of states assigned to `level`.
	#[must_use]
	pub fn num_states_with_level(&self, level: Level) -> usize {
		self.levels.count(level)
	}

	/// Adds `source -[interval]-> target`, retaining jump correlation implied by levels.
	///
	/// # Panics
	/// If target cannot follow source in the level order, or the interval is invalid.
	pub fn add_transition(&mut self, source: State, interval: Interval, target: State) {
		self.add_state_at(source.max(target));
		assert!(
			Levels::can_follow(self.levels.get(source), self.levels.get(target)),
			"an NFT transition must advance to a higher level or return to level zero"
		);
		self.delta.add(source, interval, target);
	}

	/// Adds one singleton-label transition.
	pub fn add_symbol_transition(&mut self, source: State, symbol: Symbol, target: State) {
		self.add_transition(source, Interval::singleton(symbol), target);
	}

	/// Targets of `state` whose interval contains `symbol`, ignoring levels and wildcards.
	#[must_use]
	pub fn post(&self, state: State, symbol: Symbol) -> &SmallStateSet {
		match self.delta.state_post(state).find(symbol) {
			Some(targets) => targets,
			None => empty_targets(),
		}
	}

	/// NFA-style post over a concrete symbol, including `DONT_CARE` matching and epsilon closure.
	#[must_use]
	pub fn post_set(&self, states: &[State], symbol: Symbol, opt: EpsilonClosureOpt) -> Vec<State> {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Labels);
		partition
			.to_nft(self)
			.post(states, partition.number(symbol), opt)
	}

	/// Reads `symbol` on one tape and returns the reachable level-zero states.
	#[must_use]
	pub fn post_at_level(
		&self,
		states: &[State],
		symbol: Symbol,
		symbol_level: Level,
		opt: EpsilonClosureOpt,
		jump_mode: JumpMode,
	) -> Vec<State> {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Singletons);
		partition.to_nft(self).post_at_level(
			states,
			partition.number(symbol),
			symbol_level,
			opt,
			jump_mode,
		)
	}

	/// Level-blind closure over the selected epsilon symbols.
	#[must_use]
	pub fn epsilon_closure(&self, states: &[State], epsilons: &[Symbol]) -> Vec<State> {
		if epsilons.is_empty() {
			let mut result = states.to_vec();
			result.sort_unstable();
			result.dedup();
			return result;
		}
		let mut result: Vec<State> = states.to_vec();
		let mut seen = vec![
			false;
			self.num_states()
				.max(states.iter().max().map_or(0, |&s| s as usize + 1))
		];
		let mut worklist = Vec::new();
		for &state in states {
			if !seen[state as usize] {
				seen[state as usize] = true;
				worklist.push(state);
			}
		}
		while let Some(state) = worklist.pop() {
			for &epsilon in epsilons {
				if let Some(targets) = self.delta.state_post(state).find(epsilon) {
					for &target in targets {
						if target as usize >= seen.len() {
							seen.resize(target as usize + 1, false);
						}
						if !seen[target as usize] {
							seen[target as usize] = true;
							result.push(target);
							worklist.push(target);
						}
					}
				}
			}
		}
		result.sort_unstable();
		result.dedup();
		result
	}

	/// Inserts a concrete word through fresh states on consecutive tapes.
	///
	/// # Errors
	/// When source and target are on different tapes.
	///
	/// # Panics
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
				"Inserting word between source and target states with different levels.".into(),
			));
		}
		let first_new = self.num_states() as State;
		let (&last, inner) = word.split_last().expect("a nonempty word");
		let mut previous = source;
		for &symbol in inner {
			let state = self.add_state();
			self.delta.add(previous, Interval::singleton(symbol), state);
			previous = state;
		}
		self.delta.add(previous, Interval::singleton(last), target);
		let mut level = self.levels.next_level_after(self.levels.get(source));
		for state in first_new..self.num_states() as State {
			self.add_state_at_with_level(state, level);
			level = self.levels.next_level_after(level);
		}
		Ok(target)
	}

	/// Inserts a concrete word ending at a fresh state on the source tape.
	///
	/// # Errors
	/// When source and target are on different tapes.
	pub fn insert_word_to_new(
		&mut self,
		source: State,
		word: &[Symbol],
	) -> Result<State, InvalidLevels> {
		self.add_state_at(source);
		let target = self.add_state_with_level(self.levels.get(source));
		self.insert_word(source, word, target)
	}

	/// Inserts interleaved per-tape words padded with `EPSILON`.
	///
	/// # Panics
	/// When there is not one part per tape, endpoints differ in level, or the one-tape word is empty.
	pub fn insert_word_by_levels(
		&mut self,
		source: State,
		parts: &[Vec<Symbol>],
		target: State,
	) -> State {
		assert_eq!(parts.len(), self.levels.num_levels);
		assert_eq!(self.levels.get(source), self.levels.get(target));
		if self.levels.num_levels == 1 {
			return self
				.insert_word(source, &parts[0], target)
				.expect("same level");
		}
		let mut positions = vec![0; parts.len()];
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
		let level = self.levels.get(source);
		let mut inner_level = self.levels.next_level_after(level);
		let mut inner = self.add_state_with_level(inner_level);
		self.delta
			.add(source, Interval::singleton(next_symbol(level)), inner);
		let mut previous = inner;
		let mut previous_level = inner_level;
		let total = self.levels.num_levels * parts.iter().map(Vec::len).max().unwrap_or(0);
		if total != 0 {
			for _ in 1..total - 1 {
				inner_level = self.levels.next_level_after(previous_level);
				inner = self.add_state_with_level(inner_level);
				self.delta.add(
					previous,
					Interval::singleton(next_symbol(previous_level)),
					inner,
				);
				previous = inner;
				previous_level = inner_level;
			}
		}
		self.delta.add(
			previous,
			Interval::singleton(next_symbol(previous_level)),
			target,
		);
		target
	}

	/// Adds one independently chosen interval per tape through fresh inner states.
	///
	/// # Errors
	/// When source and target are on different tapes.
	///
	/// # Panics
	/// When `intervals` is empty or contains an invalid interval.
	pub fn add_transition_by_levels(
		&mut self,
		source: State,
		intervals: &[Interval],
		target: State,
	) -> Result<State, InvalidLevels> {
		let Some((&last, inner)) = intervals.split_last() else {
			panic!("empty interval path");
		};
		self.add_state_at(source.max(target));
		if self.levels.get(source) != self.levels.get(target) {
			return Err(InvalidLevels(
				"Inserting word between source and target states with different levels.".into(),
			));
		}
		let first_new = self.num_states() as State;
		let mut previous = source;
		for &interval in inner {
			let state = self.add_state();
			self.delta.add(previous, interval, state);
			previous = state;
		}
		self.delta.add(previous, last, target);
		let mut level = self.levels.next_level_after(self.levels.get(source));
		for state in first_new..self.num_states() as State {
			self.add_state_at_with_level(state, level);
			level = self.levels.next_level_after(level);
		}
		Ok(target)
	}

	/// Adds an interval transition spanning `length` tapes with the selected jump semantics.
	pub fn add_transition_with_length(
		&mut self,
		source: State,
		interval: Interval,
		length: usize,
		jump_mode: JumpMode,
	) -> State {
		if length == 0 {
			return source;
		}
		let source_level = self.levels.get(source);
		let target_level = ((source_level as usize + length) % self.levels.num_levels) as Level;
		let target = self.add_state_with_level(target_level);
		if length == 1 || jump_mode == JumpMode::RepeatSymbol {
			self.delta.add(source, interval, target);
			return target;
		}
		let mut inner_source = source;
		for inner_level in source_level + 1..source_level + length as Level {
			let inner_target = self.add_state_with_level(inner_level);
			self.delta.add(inner_source, interval, inner_target);
			inner_source = inner_target;
		}
		self.delta.add(inner_source, interval, target);
		target
	}

	/// Adds an interval transition to same-level targets without splitting correlated jumps.
	///
	/// # Panics
	/// When `targets` is empty or an interval is invalid.
	pub fn add_transition_with_same_level_targets(
		&mut self,
		source: State,
		interval: Interval,
		targets: &[State],
		jump_mode: JumpMode,
	) {
		let [first_target, ..] = targets else {
			panic!("empty transition targets");
		};
		let target_level = self.levels.get(*first_target);
		let source_level = self.levels.get(source);
		let length = if target_level == 0 {
			self.levels.num_levels
		} else {
			target_level as usize
		} - source_level as usize;
		if length == 1 || jump_mode == JumpMode::RepeatSymbol {
			for &target in targets {
				self.delta.add(source, interval, target);
			}
			return;
		}
		let mut inner_source = source;
		for inner_level in source_level + 1..source_level + length as Level {
			let inner_target = self.add_state_with_level(inner_level);
			self.delta.add(inner_source, interval, inner_target);
			inner_source = inner_target;
		}
		for &target in targets {
			self.delta.add(inner_source, interval, target);
		}
	}

	/// Adds an interval transition to `target` with the selected jump semantics.
	pub fn add_transition_with_target(
		&mut self,
		source: State,
		interval: Interval,
		target: State,
		jump_mode: JumpMode,
	) {
		self.add_transition_with_same_level_targets(source, interval, &[target], jump_mode);
	}

	/// Inserts identity over one interval, with one shared choice across a repeat-symbol jump.
	///
	/// # Panics
	/// When the interval is invalid or no jump path can be constructed.
	pub fn insert_identity(&mut self, state: State, interval: Interval, jump_mode: JumpMode) {
		self.add_state_at(state);
		if jump_mode == JumpMode::RepeatSymbol && self.levels.get(state) == 0 {
			self.delta.add(state, interval, state);
		} else {
			let intervals = vec![interval; self.levels.num_levels];
			self.add_transition_by_levels(state, &intervals, state)
				.expect("same state");
		}
	}

	/// Inserts identity for each interval; an empty list uses intervals at the state's tape.
	pub fn insert_identity_intervals(
		&mut self,
		state: State,
		intervals: &[Interval],
		jump_mode: JumpMode,
	) {
		if intervals.is_empty() {
			for interval in self.get_used_intervals_at(self.levels.get(state)) {
				self.insert_identity(state, interval, jump_mode);
			}
		} else {
			for &interval in intervals {
				self.insert_identity(state, interval, jump_mode);
			}
		}
	}

	/// Whether any transition spans more than one tape.
	#[must_use]
	pub fn contains_jump_transitions(&self) -> bool {
		if self.levels.num_levels == 1 {
			return false;
		}
		let num_levels = self.levels.num_levels as Level;
		self.delta.posts().iter().enumerate().any(|(source, post)| {
			let level = self.levels.levels.get(source).copied().unwrap_or(0);
			let next = if level + 1 == num_levels {
				0
			} else {
				level + 1
			};
			post.entries().iter().any(|entry| {
				entry
					.targets
					.iter()
					.any(|&target| self.levels.levels.get(target as usize) != Some(&next))
			})
		})
	}

	/// Whether the accepted relation is empty.
	#[must_use]
	pub fn is_lang_empty(&self) -> bool {
		let mut reached = vec![false; self.num_states()];
		let mut worklist = Vec::new();
		for state in &self.initial {
			if !reached[state as usize] {
				reached[state as usize] = true;
				worklist.push(state);
			}
		}
		while let Some(state) = worklist.pop() {
			if self.final_.contains(state) {
				return false;
			}
			for entry in self.delta.state_post(state).entries() {
				for &target in &entry.targets {
					if !reached[target as usize] {
						reached[target as usize] = true;
						worklist.push(target);
					}
				}
			}
		}
		true
	}

	/// A shortest accepting path with lowest concrete symbols of its intervals.
	#[must_use]
	pub fn get_accepting_run(&self) -> Option<Run> {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Singletons);
		let numbered = partition.to_nft(self);
		let mut run = numbered.get_accepting_run()?;
		run.word = numbered
			.get_word_for_path(&run.path)
			.map(|word| partition.to_word(&word))?;
		Some(run)
	}

	/// Unifies initial states into one level-zero state, merging their posts.
	pub fn unify_initial(&mut self, force_new_state: bool) {
		if !force_new_state && self.initial.len() <= 1 {
			return;
		}
		let is_final = self.initial.iter().any(|state| self.final_.contains(state));
		let old: Vec<_> = self.initial.iter().collect();
		let new_state = self.add_state();
		for state in old {
			let entries = self.delta.state_post(state).entries().to_vec();
			for entry in entries {
				for &target in &entry.targets {
					self.delta.add(new_state, entry.interval, target);
				}
			}
		}
		if is_final {
			self.final_.insert(new_state);
		}
		self.initial.clear();
		self.initial.insert(new_state);
	}

	/// Unifies final states into one level-zero state, redirecting incoming transitions.
	pub fn unify_final(&mut self, force_new_state: bool) {
		if !force_new_state && self.final_.len() <= 1 {
			return;
		}
		let is_initial = self.final_.iter().any(|state| self.initial.contains(state));
		let new_state = self.add_state();
		for source in 0..self.delta.num_states() as State {
			let entries: Vec<_> = self.delta.state_post(source).entries().to_vec();
			for entry in entries {
				if entry
					.targets
					.iter()
					.any(|&target| self.final_.contains(target))
				{
					self.delta
						.mutable_post(source)
						.add(entry.interval, new_state);
				}
			}
		}
		if is_initial {
			self.initial.insert(new_state);
		}
		self.final_.clear();
		self.final_.insert(new_state);
	}

	/// Checks determinism on interval entries, including wildcard overlap.
	#[must_use]
	pub fn is_deterministic(&self) -> bool {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Labels);
		partition.to_nft(self).is_deterministic()
	}

	/// Adds missing transitions over `alphabet`, returning whether anything changed.
	///
	/// # Panics
	/// When `sink_states` has a different length than the number of levels, or an alphabet interval is invalid.
	pub fn make_complete(&mut self, alphabet: &[Interval], sink_states: Option<&[State]>) -> bool {
		let owned;
		let alphabet = if alphabet.is_empty() {
			owned = self.get_used_intervals();
			&owned
		} else {
			alphabet
		};
		// libmata's `NftIntv::make_complete`: merge each post with the symbols in one pass, sending misses to
		// the sink of the next level. No partition is built.
		let symbols = normalize_intervals(alphabet.iter().copied());
		let num_of_states_orig = self.num_states();
		if num_of_states_orig == 0 {
			return false;
		}
		let mut sinks: Vec<State> = sink_states.map_or_else(Vec::new, <[State]>::to_vec);
		let fresh_sinks = sinks.is_empty();
		if fresh_sinks {
			for level in 0..self.levels.num_levels {
				sinks.push(self.add_state_with_level(level as Level));
			}
		}
		assert_eq!(
			sinks.len(),
			self.levels.num_levels,
			"make_complete: sink_states size must equal num_of_levels"
		);
		let next_level = |level: Level| {
			if self.levels.num_levels == 1 {
				level
			} else {
				(level + 1) % self.levels.num_levels as Level
			}
		};

		let mut transition_added = false;
		for state in 0..num_of_states_orig {
			let sink = sinks[next_level(self.levels.get(state as State)) as usize];
			let mut completed = crate::nfaintv::IntervalPost::new();
			let mut completed_some = false;
			let post = &self.delta[state as State];
			let entries = post.entries();
			let mut at = 0;
			for interval in &symbols {
				let mut next = u64::from(interval.lo);
				while at < entries.len() && u64::from(entries[at].interval.hi) < next {
					completed.append(entries[at].interval, entries[at].targets.clone());
					at += 1;
				}
				while next <= u64::from(interval.hi) {
					if at == entries.len() || entries[at].interval.lo > interval.hi {
						append_split(&mut completed, next, u64::from(interval.hi), sink);
						completed_some = true;
						break;
					}
					if u64::from(entries[at].interval.lo) > next {
						append_split(
							&mut completed,
							next,
							u64::from(entries[at].interval.lo) - 1,
							sink,
						);
						completed_some = true;
					}
					next = u64::from(entries[at].interval.hi) + 1;
					completed.append(entries[at].interval, entries[at].targets.clone());
					at += 1;
				}
			}
			if !completed_some {
				continue;
			}
			while at < entries.len() {
				completed.append(entries[at].interval, entries[at].targets.clone());
				at += 1;
			}
			transition_added = true;
			*self.delta.mutable_post(state as State) = completed;
		}

		// Fresh sinks loop to the sink of the next level over every symbol. Given sinks are used as-is
		// in transitions without growing the automaton (libmata's `make_complete`).
		if transition_added && fresh_sinks && num_of_states_orig < self.num_states() {
			for level in 0..self.levels.num_levels as Level {
				let sink = sinks[next_level(level) as usize];
				let sink_post = self.delta.mutable_post(sinks[level as usize]);
				for interval in &symbols {
					append_split(
						sink_post,
						u64::from(interval.lo),
						u64::from(interval.hi),
						sink,
					);
				}
			}
		}
		transition_added
	}

	/// Whether every reachable state covers every symbol of `alphabet`.
	#[must_use]
	pub fn is_complete(&self, alphabet: &[Interval]) -> bool {
		let owned;
		let alphabet = if alphabet.is_empty() {
			owned = self.get_used_intervals();
			&owned
		} else {
			alphabet
		};
		let partition = AlphabetPartition::new(&[self], alphabet, JumpClasses::Labels);
		partition
			.to_nft(self)
			.is_complete(&partition.to_numbers(alphabet))
	}

	/// Sorts and merges overlapping or touching ordinary intervals; special symbols remain separate.
	///
	/// # Panics
	/// If an interval is not a valid transition label.
	#[must_use]
	pub fn get_used_intervals(&self) -> Vec<Interval> {
		normalize_intervals(
			self.delta
				.posts()
				.iter()
				.flat_map(|post| post.entries().iter().map(|entry| entry.interval)),
		)
	}

	/// Maximal sorted intervals used by transitions leaving `level`.
	#[must_use]
	pub fn get_used_intervals_at(&self, level: Level) -> Vec<Interval> {
		normalize_intervals(
			self.delta
				.posts()
				.iter()
				.enumerate()
				.filter(|(source, _)| {
					self.levels.levels.get(*source).copied().unwrap_or(0) == level
				})
				.flat_map(|(_, post)| post.entries().iter().map(|entry| entry.interval)),
		)
	}

	/// Used intervals for every tape, indexed by tape.
	#[must_use]
	pub fn get_used_intervals_by_level(&self) -> Vec<Vec<Interval>> {
		(0..self.levels.num_levels as Level)
			.map(|level| self.get_used_intervals_at(level))
			.collect()
	}

	/// Removes unreachable and non-terminating states with their levels.
	pub fn trim(&mut self) {
		self.trim_with_renaming();
	}

	/// Trims and returns each old state's new ID, or `State::MAX` when removed.
	pub fn trim_with_renaming(&mut self) -> Vec<State> {
		let mut flat = NfaIntv {
			delta: std::mem::take(&mut self.delta),
			initial: std::mem::take(&mut self.initial),
			final_: std::mem::take(&mut self.final_),
		};
		let old_levels = std::mem::take(&mut self.levels.levels);
		let renaming = flat.trim_with_renaming();
		let mut levels = vec![0; flat.num_states()];
		for (old, &new) in renaming.iter().enumerate() {
			if new != State::MAX {
				levels[new as usize] = old_levels.get(old).copied().unwrap_or(0);
			}
		}
		self.delta = flat.delta;
		self.initial = flat.initial;
		self.final_ = flat.final_;
		self.levels.levels = levels;
		renaming
	}

	/// Exact or prefix membership of one word per tape.
	///
	/// # Errors
	/// When the number of words differs from the tape count.
	pub fn is_in_lang_by_levels(
		&self,
		words: &[Vec<Symbol>],
		match_prefix: bool,
		jump_mode: JumpMode,
		has_epsilon_cycles: bool,
	) -> Result<bool, WordQueryError> {
		crate::ops::nftintv::word::is_in_lang_by_levels(
			self,
			words,
			match_prefix,
			jump_mode,
			has_epsilon_cycles,
		)
	}

	/// Reads one concrete word per tape and returns reachable level-zero states.
	///
	/// # Errors
	/// When the number of words differs from the tape count.
	pub fn read_word_by_levels(
		&self,
		words: &[Vec<Symbol>],
		jump_mode: JumpMode,
	) -> Result<SmallStateSet, WordQueryError> {
		crate::ops::nftintv::word::read_word_by_levels(self, words, jump_mode)
	}

	/// Reads a flat tape-interleaved word.
	///
	/// # Errors
	/// When the flat length is not a whole number of rounds.
	pub fn read_word(
		&self,
		word: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<SmallStateSet, WordQueryError> {
		let levels = self.mk_level_word_from_word(word)?;
		self.read_word_by_levels(&levels, jump_mode)
	}

	/// Splits a flat word into one word per tape without changing symbols.
	///
	/// # Errors
	/// When the flat length is not a whole number of rounds.
	pub fn mk_level_word_from_word(&self, word: &[Symbol]) -> Result<Vec<Word>, WordQueryError> {
		if self.levels.num_levels == 0 || !word.len().is_multiple_of(self.levels.num_levels) {
			return Err(WordQueryError(
				"the flat word cannot be split into the NFT's tapes".into(),
			));
		}
		let mut result = vec![Vec::new(); self.levels.num_levels];
		for (index, &symbol) in word.iter().enumerate() {
			result[index % self.levels.num_levels].push(symbol);
		}
		Ok(result)
	}

	/// Concatenates tape words into their flat representation.
	///
	/// # Errors
	/// When the number of words differs from the tape count.
	pub fn mk_word_from_level_word(&self, words: &[Vec<Symbol>]) -> Result<Word, WordQueryError> {
		if words.len() != self.levels.num_levels {
			return Err(WordQueryError("expected one word per tape".into()));
		}
		Ok(words.iter().flatten().copied().collect())
	}

	/// Spells a state path using each interval's lowest symbol, repeated across jumps.
	#[must_use]
	pub fn get_word_for_path(&self, path: &[State]) -> Option<Word> {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Singletons);
		partition
			.to_nft(self)
			.get_word_for_path(path)
			.map(|word| partition.to_word(&word))
	}

	/// Accepted flat words of elementary intervals in the explicit NFT's word order.
	///
	/// # Errors
	/// Under `NoJump`, when a multi-tape transition is encountered.
	pub fn get_words(
		&self,
		max_length: Option<usize>,
		jump_mode: JumpMode,
	) -> Result<BTreeSet<Vec<Interval>>, nft_word::UnsupportedJumpMode> {
		crate::ops::nftintv::word::get_words(self, max_length, jump_mode)
	}

	/// Unwinds jumps by exact symbol-wise widening, preserving correlated copies.
	///
	/// # Errors
	/// When the level invariants are broken.
	pub fn unwind_jumps_in_place(
		&mut self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<(), InvalidLevels> {
		*self = self.unwind_jumps(dont_care_replacements, jump_mode)?;
		Ok(())
	}

	/// Returns a copy with jumps unwound and optional wildcard replacements.
	///
	/// # Errors
	/// When the level invariants are broken.
	pub fn unwind_jumps(
		&self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Self, InvalidLevels> {
		let replacements: Vec<_> = dont_care_replacements
			.iter()
			.map(|&symbol| Interval::singleton(symbol))
			.collect();
		let partition = AlphabetPartition::new(&[self], &replacements, JumpClasses::Singletons);
		let mut numbered = partition.to_nft(self);
		numbered.unwind_jumps_in_place(&partition.to_numbers(&replacements), jump_mode)?;
		Ok(partition.from_nft(&numbered))
	}

	/// Flattens to an explicit NFA by unwinding jumps exactly.
	///
	/// # Errors
	/// When the level invariants are broken.
	pub fn to_nfa_update_copy(
		&self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Nfa, InvalidLevels> {
		Ok(self
			.unwind_jumps(dont_care_replacements, jump_mode)?
			.to_nft()
			.aut)
	}

	/// Prints native interval labels and level metadata without widening.
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		crate::ops::nftintv::builder::print_to_mata(self)
	}

	/// Prints Graphviz DOT with native intervals and state levels.
	#[must_use]
	pub fn print_to_dot(
		&self,
		decode_ascii_chars: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> String {
		crate::ops::nftintv::builder::print_to_dot(
			self,
			decode_ascii_chars,
			use_intervals,
			max_label_length,
		)
	}
}

impl NftIntv {
	/// Whether `symbol` is the reserved epsilon symbol.
	#[must_use]
	pub const fn is_epsilon(symbol: Symbol) -> bool {
		symbol == EPSILON
	}

	/// Checks the same state/tape invariants as the explicit NFT.
	///
	/// # Errors
	/// Names the first broken level invariant.
	pub fn validate_levels(&self, operation: &str) -> Result<(), InvalidLevels> {
		let partition = AlphabetPartition::new(&[self], &[], JumpClasses::Labels);
		partition.to_nft(self).validate_levels(operation)
	}

	/// Inserts interleaved tape words ending at a fresh state on the source tape.
	pub fn insert_word_by_levels_to_new(&mut self, source: State, parts: &[Vec<Symbol>]) -> State {
		let target = self.add_state_with_level(self.levels.get(source));
		self.insert_word_by_levels(source, parts, target)
	}

	/// Adds one interval per tape, ending at a fresh state on the source tape.
	///
	/// # Errors
	/// When source and target are on different tapes.
	pub fn add_transition_by_levels_to_new(
		&mut self,
		source: State,
		intervals: &[Interval],
	) -> Result<State, InvalidLevels> {
		self.add_state_at(source);
		let target = self.add_state_with_level(self.levels.get(source));
		self.add_transition_by_levels(source, intervals, target)
	}

	/// General post over one concrete word per tape.
	///
	/// # Errors
	/// When tape counts differ or a source is not level zero.
	pub fn post_by_levels(
		&self,
		states: &[State],
		words: &[Vec<Symbol>],
		epsilon_closure_after: bool,
		jump_mode: JumpMode,
	) -> Result<SmallStateSet, WordQueryError> {
		crate::ops::nftintv::word::post_words(
			self,
			states,
			words,
			crate::ops::nft_word::PostOptions::All,
			epsilon_closure_after,
			jump_mode,
			None,
		)
		.map(|result| result.states)
	}

	/// Exact or prefix membership of a flat tape-interleaved word.
	///
	/// # Errors
	/// When the flat length is not a whole number of rounds.
	pub fn is_in_lang(
		&self,
		word: &[Symbol],
		match_prefix: bool,
		jump_mode: JumpMode,
	) -> Result<bool, WordQueryError> {
		let words = self.mk_level_word_from_word(word)?;
		self.is_in_lang_by_levels(&words, match_prefix, jump_mode, true)
	}

	/// Prefix membership of one concrete word per tape.
	///
	/// # Errors
	/// When the number of words differs from the tape count.
	pub fn is_in_lang_prefix_by_levels(
		&self,
		words: &[Vec<Symbol>],
		jump_mode: JumpMode,
		has_epsilon_cycles: bool,
	) -> Result<bool, WordQueryError> {
		self.is_in_lang_by_levels(words, true, jump_mode, has_epsilon_cycles)
	}

	/// Enumerates interval words in shortlex order without enumerating their symbols.
	pub fn get_words_lazy(
		&self,
		max_length: Option<usize>,
		jump_mode: JumpMode,
	) -> impl Iterator<Item = Result<Vec<Interval>, nft_word::UnsupportedJumpMode>> {
		crate::ops::nftintv::word::get_words_lazy(self, max_length, jump_mode)
	}

	/// Consumes the transducer and flattens it to an explicit NFA.
	///
	/// # Errors
	/// When the level invariants are broken.
	pub fn to_nfa_update_move(
		self,
		dont_care_replacements: &[Symbol],
		jump_mode: JumpMode,
	) -> Result<Nfa, InvalidLevels> {
		self.to_nfa_update_copy(dont_care_replacements, jump_mode)
	}
}

fn empty_targets() -> &'static SmallStateSet {
	static EMPTY: SmallStateSet = SmallStateSet::new();
	&EMPTY
}

/// Appends `[lo, hi]` split at the `DONT_CARE` and `EPSILON` boundaries (libmata's `append_split`).
///
/// # Panics
/// If `lo > hi` or the interval lies above `EPSILON`.
fn append_split(post: &mut crate::nfaintv::IntervalPost, lo: u64, hi: u64, target: State) {
	if lo < u64::from(DONT_CARE) {
		post.append(
			Interval::new(lo as Symbol, hi.min(u64::from(DONT_CARE) - 1) as Symbol),
			SmallStateSet::single(target),
		);
	}
	if lo <= u64::from(DONT_CARE) && u64::from(DONT_CARE) <= hi {
		post.append(
			Interval::singleton(DONT_CARE),
			SmallStateSet::single(target),
		);
	}
	if hi == u64::from(EPSILON) {
		post.append(Interval::singleton(EPSILON), SmallStateSet::single(target));
	}
}

/// Sorts and merges overlapping or touching ordinary intervals; special symbols remain separate.
///
/// # Panics
/// If an interval is not a valid transition label.
pub(crate) fn normalize_intervals(intervals: impl IntoIterator<Item = Interval>) -> Vec<Interval> {
	let mut intervals: Vec<_> = intervals.into_iter().collect();
	assert!(intervals.iter().all(|interval| interval.is_valid()));
	intervals.sort_unstable();
	let mut result: Vec<Interval> = Vec::with_capacity(intervals.len());
	for interval in intervals {
		if let Some(last) = result.last_mut() {
			let overlaps = interval.lo <= last.hi;
			let ordinary_touch = !overlaps
				&& u64::from(interval.lo) <= u64::from(last.hi) + 1
				&& last.hi < DONT_CARE
				&& interval.lo < DONT_CARE;
			if overlaps || ordinary_touch {
				last.hi = last.hi.max(interval.hi);
				continue;
			}
		}
		result.push(interval);
	}
	result
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn completion_uses_next_level_sinks_and_splits_special_boundaries() {
		let mut aut = NftIntv::with_states(2, 2);
		aut.initial.insert(0);
		aut.add_transition(0, Interval::new(1, 3), 1);
		assert!(aut.make_complete(
			&[
				Interval::new(1, 5),
				Interval::singleton(DONT_CARE),
				Interval::singleton(EPSILON),
			],
			None,
		));
		assert_eq!(aut.levels.levels, [0, 0, 0, 1]);
		assert_eq!(aut.delta[0].find(4).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[0].find(5).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[0].find(DONT_CARE).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[0].find(EPSILON).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[2].find(1).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[2].find(DONT_CARE).unwrap().as_slice(), &[3]);
		assert_eq!(aut.delta[3].find(1).unwrap().as_slice(), &[2]);

		let mut given = NftIntv::with_states(1, 2);
		given.initial.insert(0);
		assert!(given.make_complete(&[Interval::new(1, 3)], Some(&[7, 4])));
		assert_eq!(given.num_states(), 1);
		assert_eq!(given.delta[0].find(1).unwrap().as_slice(), &[4]);

		let mut untouched = NftIntv::with_states(1, 1);
		assert!(!untouched.make_complete(&[], None));
		assert_eq!(untouched.num_states(), 2);
	}

	#[test]
	fn interval_normalization_preserves_special_symbols() {
		assert_eq!(
			normalize_intervals([
				Interval::new(3, 4),
				Interval::new(1, 2),
				Interval::singleton(DONT_CARE),
				Interval::singleton(DONT_CARE),
				Interval::singleton(EPSILON),
				Interval::singleton(EPSILON),
			]),
			vec![
				Interval::new(1, 4),
				Interval::singleton(DONT_CARE),
				Interval::singleton(EPSILON),
			]
		);
	}
}
