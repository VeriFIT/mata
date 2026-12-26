//! libmata's `internal::JumpSubsets`: the subset construction over the jumps of a transducer, without unwinding
//! them.
//!
//! A place is an original state or a cursor (target d, label): the position inside every jump over the label into
//! d. All places of a subset lie on one level, which the caller keeps next to the subset, so a cursor stands for the
//! fresh state the unwinding (`Nft::unwind_jumps(symbols, JumpMode::RepeatSymbol)`) creates on that level of each
//! such jump. Reading one level, an original state takes its transitions (one over a single level to its target, a
//! jump to its cursor), and a cursor goes on to its target once it reaches the level of the target, and stays
//! itself before. The label [`DONT_CARE`] is the wildcard reading every symbol of the symbols, as the unwinding
//! spells it out (unless the symbols are `[DONT_CARE]`, where it is a letter); any other label is a letter read
//! only by itself, also outside the symbols.

use crate::{DONT_CARE, Level, Nft, State, Symbol};

/// The level of `state`, also of a state past the level vector.
fn level_of(nft: &Nft, state: State) -> Level {
	nft.levels.levels.get(state as usize).copied().unwrap_or(0)
}

/// `targets`, sorted and without duplicates.
fn to_set(mut targets: Vec<State>) -> Vec<State> {
	targets.sort_unstable();
	targets.dedup();
	targets
}

/// What a subset construction has to do about the jumps and [`DONT_CARE`] of a transducer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unwinding {
	/// Every transition spans one level and no [`DONT_CARE`] is spelled out: the unwinding is a plain copy.
	Nothing,
	/// The subsets of [`JumpSubsets`] read the transducer exactly as its unwinding does.
	Subsets,
	/// The levels break an invariant, which the unwinding reports.
	Unchecked,
}

/// The subsets of states of a transducer as the subset construction over its unwinding sees them.
#[derive(Debug)]
pub(super) struct JumpSubsets<'a> {
	nft: &'a Nft,
	symbols: &'a [Symbol],
	num_levels: Level,
	/// [`DONT_CARE`] reads every symbol, unless it is the only one.
	wildcard: bool,
	num_original_states: usize,
	/// The level of each original state.
	levels: Vec<Level>,
	/// The moves (label, target place) of original state q are `moves[move_offsets[q]..move_offsets[q + 1]]`.
	move_offsets: Vec<usize>,
	moves: Vec<(Symbol, State)>,
	/// The cursor numbered `num_original_states + i` is `cursors[i]`: (target, label).
	cursors: Vec<(State, Symbol)>,
	/// Pack the label above the target so a single integer comparison orders both.
	letter_moves: Vec<u64>,
	wildcard_targets: Vec<State>,
	targets: Vec<State>,
	merged_targets: Vec<State>,
}

impl<'a> JumpSubsets<'a> {
	/// What the unwinding of `nft` over `symbols` has to do (libmata's `JumpSubsets::applies` is
	/// [`Unwinding::Subsets`]). `symbols` are letters: a [`DONT_CARE`] among them is the only one.
	#[must_use]
	pub(super) fn unwinding(nft: &Nft, symbols: &[Symbol]) -> Unwinding {
		let num_levels = nft.levels.num_levels;
		if num_levels == 0 {
			return Unwinding::Unchecked;
		}
		let num_states = nft.num_states();
		if (0..num_states as State).any(|state| level_of(nft, state) as usize >= num_levels) {
			return Unwinding::Unchecked;
		}
		if nft
			.aut
			.initial
			.iter()
			.any(|state| level_of(nft, state) != 0)
			|| nft.aut.final_.iter().any(|state| level_of(nft, state) != 0)
		{
			return Unwinding::Unchecked;
		}
		let wildcard = symbols != [DONT_CARE];
		let mut unwinds = false;
		for (source, post) in nft.aut.delta.posts().iter().enumerate() {
			let source_level = level_of(nft, source as State);
			for symbol_post in post.iter() {
				unwinds = unwinds || (wildcard && symbol_post.symbol == DONT_CARE);
				for &target in &symbol_post.targets {
					let target_level = level_of(nft, target);
					if target_level != 0 && target_level <= source_level {
						return Unwinding::Unchecked;
					}
					let reached = if target_level == 0 {
						num_levels
					} else {
						target_level as usize
					};
					unwinds = unwinds || reached > source_level as usize + 1;
				}
			}
		}
		if unwinds {
			Unwinding::Subsets
		} else {
			Unwinding::Nothing
		}
	}

	/// The subsets of `nft` over `symbols`; requires [`Unwinding::Subsets`].
	#[must_use]
	pub(super) fn new(nft: &'a Nft, symbols: &'a [Symbol]) -> Self {
		let num_original_states = nft.num_states();
		let mut subsets = JumpSubsets {
			nft,
			symbols,
			num_levels: nft.levels.num_levels as Level,
			wildcard: symbols != [DONT_CARE],
			num_original_states,
			levels: (0..num_original_states as State)
				.map(|state| level_of(nft, state))
				.collect(),
			move_offsets: Vec::with_capacity(num_original_states + 1),
			moves: Vec::new(),
			cursors: Vec::new(),
			letter_moves: Vec::new(),
			wildcard_targets: Vec::new(),
			targets: Vec::new(),
			merged_targets: Vec::new(),
		};
		let posts = nft.aut.delta.posts();
		// The cursors, sorted, so that a jump finds its own by a binary search.
		for (source, post) in posts.iter().enumerate() {
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					if subsets.reached_level(target) > subsets.levels[source] + 1 {
						subsets.cursors.push((target, symbol_post.symbol));
					}
				}
			}
		}
		subsets.cursors.sort_unstable();
		subsets.cursors.dedup();

		subsets.move_offsets.push(0);
		for source in 0..num_original_states {
			if let Some(post) = posts.get(source) {
				for symbol_post in post.iter() {
					for &target in &symbol_post.targets {
						let place = if subsets.reached_level(target) == subsets.levels[source] + 1 {
							target
						} else {
							let cursor = subsets
								.cursors
								.partition_point(|&cursor| cursor < (target, symbol_post.symbol));
							(num_original_states + cursor) as State
						};
						subsets.moves.push((symbol_post.symbol, place));
					}
				}
			}
			subsets.move_offsets.push(subsets.moves.len());
		}
		subsets
	}

	#[inline]
	fn is_cursor(&self, place: State) -> bool {
		place as usize >= self.num_original_states
	}

	#[inline]
	fn cursor(&self, place: State) -> (State, Symbol) {
		self.cursors[place as usize - self.num_original_states]
	}

	#[inline]
	fn is_wildcard(&self, label: Symbol) -> bool {
		self.wildcard && label == DONT_CARE
	}

	#[inline]
	fn reads(&self, label: Symbol, letter: Symbol) -> bool {
		if self.is_wildcard(label) {
			self.symbols.binary_search(&letter).is_ok()
		} else {
			label == letter
		}
	}

	/// The level an original `state` is reached on, the number of levels for the end of the round.
	#[inline]
	fn reached_level(&self, state: State) -> Level {
		match self.levels[state as usize] {
			0 => self.num_levels,
			level => level,
		}
	}

	/// Whether `places` hold a final state.
	#[must_use]
	pub(super) fn has_final(&self, places: &[State]) -> bool {
		places
			.iter()
			.any(|&place| !self.is_cursor(place) && self.nft.aut.final_.contains(place))
	}

	/// The first level after `level` where the subset `places` on `level` can do anything but follow its cursors:
	/// the next level when it holds an original state, otherwise the nearest level of the targets of its cursors;
	/// the number of levels stands for the end of the round, also for the empty subset.
	#[must_use]
	pub(super) fn next_event_level(&self, places: &[State], level: Level) -> Level {
		let mut event_level = self.num_levels;
		for &place in places {
			if !self.is_cursor(place) {
				return level + 1;
			}
			event_level = event_level.min(self.reached_level(self.cursor(place).0));
		}
		event_level
	}

	/// Gathers the moves of `places` on `level` for [`Self::for_each_successor`].
	pub(super) fn gather(&mut self, places: &[State], level: Level) {
		self.letter_moves.clear();
		self.wildcard_targets.clear();
		for &place in places {
			if self.is_cursor(place) {
				let (target, label) = self.cursor(place);
				let reached = if self.reached_level(target) == level + 1 {
					target
				} else {
					place
				};
				self.add_move(label, reached);
			} else {
				for index in
					self.move_offsets[place as usize]..self.move_offsets[place as usize + 1]
				{
					let (label, target) = self.moves[index];
					self.add_move(label, target);
				}
			}
		}
		self.letter_moves.sort_unstable();
		self.letter_moves.dedup();
		self.wildcard_targets.sort_unstable();
		self.wildcard_targets.dedup();
	}

	/// Visits successors over the requested symbols and, unless `only_symbols`, over other letters with moves.
	/// Each target set is borrowed from scratch storage; callers only copy the sets they keep.
	pub(super) fn for_each_successor(
		&mut self,
		only_symbols: bool,
		mut visit: impl FnMut(&Self, Symbol, &[State]),
	) {
		// The letters are the symbols merged with the letters of the moves.
		let (mut symbol, mut letter_move) = (0, 0);
		while symbol < self.symbols.len() || letter_move < self.letter_moves.len() {
			let is_symbol = symbol < self.symbols.len()
				&& (letter_move == self.letter_moves.len()
					|| self.symbols[symbol]
						<= (self.letter_moves[letter_move] >> State::BITS) as Symbol);
			let letter = if is_symbol {
				self.symbols[symbol]
			} else {
				(self.letter_moves[letter_move] >> State::BITS) as Symbol
			};
			if is_symbol {
				symbol += 1;
			}
			self.targets.clear();
			while let Some(&key) = self.letter_moves.get(letter_move) {
				if (key >> State::BITS) as Symbol != letter {
					break;
				}
				self.targets.push(key as State);
				letter_move += 1;
			}
			if !is_symbol && only_symbols {
				continue;
			}
			if is_symbol && !self.wildcard_targets.is_empty() {
				if self.targets.is_empty() {
					visit(self, letter, &self.wildcard_targets);
				} else {
					self.merged_targets.clear();
					crate::sync_iter::merge_into(
						&mut self.merged_targets,
						&self.targets,
						&self.wildcard_targets,
					);
					visit(self, letter, &self.merged_targets);
				}
			} else {
				visit(self, letter, &self.targets);
			}
		}
	}

	#[inline]
	fn add_move(&mut self, label: Symbol, target: State) {
		if self.is_wildcard(label) {
			self.wildcard_targets.push(target);
		} else {
			let key = (u64::from(label) << State::BITS) | u64::from(target);
			self.letter_moves.push(key);
		}
	}

	/// Whether the subset of cursors `places` reads nothing but `letter`, nor does any symbol: on every level up to
	/// its next event, the subset has its only successor over `letter`.
	#[must_use]
	pub(super) fn reads_only(&self, places: &[State], letter: Symbol) -> bool {
		if self.symbols.len() > 1 || (self.symbols.len() == 1 && self.symbols[0] != letter) {
			return false;
		}
		places.iter().all(|&place| {
			if !self.is_cursor(place) {
				return false;
			}
			let label = self.cursor(place).1;
			self.is_wildcard(label) || label == letter
		})
	}

	fn follow_if(
		&self,
		places: &[State],
		event_level: Level,
		keep: impl Fn(Symbol) -> bool,
	) -> Vec<State> {
		let mut reached = Vec::with_capacity(places.len());
		for &place in places {
			let (target, label) = self.cursor(place);
			if keep(label) {
				reached.push(if self.reached_level(target) == event_level {
					target
				} else {
					place
				});
			}
		}
		to_set(reached)
	}

	/// The places the cursors `places` reach on their next event `event_level` by reading `letter` on every level.
	#[must_use]
	pub(super) fn follow(
		&self,
		places: &[State],
		event_level: Level,
		letter: Symbol,
	) -> Vec<State> {
		self.follow_if(places, event_level, |label| self.reads(label, letter))
	}

	/// The places the cursors `places` reach on their next event `event_level` by reading a word that does not
	/// repeat one letter, which only the wildcard cursors read.
	#[must_use]
	pub(super) fn follow_wildcards(&self, places: &[State], event_level: Level) -> Vec<State> {
		self.follow_if(places, event_level, |label| self.is_wildcard(label))
	}
}
