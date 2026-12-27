//! Tuple-word post and membership on NFTs: libmata's `src/nft/post-by-words.hh`, the word-facing
//! `Nft::post`/`reaches_final_by_levels_` in `src/nft/nft.cc`, and the membership/read-word dispatch in
//! `src/nft/operations.cc`. Also the single-symbol posts (`Nft::post` over a symbol, optionally on a level),
//! `Nft::get_word_for_path`, and word enumeration (`Nft::get_words`, `Nft::get_words_lazy`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::fmt;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use crate::hash::hash_mix;
use crate::nft::{DONT_CARE, JumpMode, Level, Nft};
use crate::ops::nft_product;
use crate::ops::word::{ClosureBuffers, EpsilonClosureOpt, OneShot, PostWorkspace, VisitedSet};
use crate::{EPSILON, SmallStateSet, State, StatePost, Symbol, Word};

/// The number of words or the level-to-word mapping did not match the NFT (`std::invalid_argument`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordQueryError(pub String);

impl fmt::Display for WordQueryError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for WordQueryError {}

fn check_words(nft: &Nft, words: &[Vec<Symbol>]) -> Result<(), WordQueryError> {
	if words.len() != nft.levels.num_levels {
		return Err(WordQueryError(format!(
			"Invalid number of tracks. Expected {}.",
			nft.levels.num_levels
		)));
	}
	Ok(())
}

#[inline]
fn symbols_match(a: Symbol, b: Symbol) -> bool {
	nft_product::symbols_match(a, b)
}

/// A word-to-level mapping or stop condition for [`post_words`].
#[derive(Clone, Copy, Debug)]
pub enum PostOptions<'a> {
	/// All tapes are used.
	All,
	/// Only the selected tapes are used; the words still contain one word per tape.
	Selected(&'a [bool]),
	/// `Some(level, word)` for each used tape.
	Levels(&'a [(Level, Vec<Symbol>)]),
}

/// The result of a multiword post, with the optional set of zero-level states visited on the way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostResult {
	/// Zero-level states reached with all input consumed.
	pub states: SmallStateSet,
	/// Zero-level states expanded by the search.
	pub visited_zero_level_states: SmallStateSet,
}

/// A stop predicate receiving a state and all tape positions.
pub type EarlyExit<'a> = &'a dyn Fn(State, &[usize]) -> bool;

pub(crate) struct PostStop<'a> {
	pub(crate) at_final: bool,
	pub(crate) match_prefix: bool,
	pub(crate) early_exit: Option<EarlyExit<'a>>,
}

pub(crate) struct PostQuery<'a> {
	pub(crate) states: &'a [State],
	pub(crate) epsilon_closure_after: bool,
	pub(crate) jump_mode: JumpMode,
	pub(crate) stop: PostStop<'a>,
	pub(crate) used_levels: Vec<Level>,
	pub(crate) used_words: Vec<&'a [Symbol]>,
	pub(crate) num_of_used_below: Vec<usize>,
	pub(crate) end_reachable: bool,
}

/// A position id is a rank when its product fits 32 bits, or an index into an interned arena otherwise.
pub(crate) trait Positions {
	const RANKED: bool;
	fn start_id(&self) -> u32;
	fn end_id(&self) -> u32;
	fn num_of_ids(&self) -> u64;
	fn decode(&self, id: u32, tuple: &mut [usize]);
	fn advance(&mut self, id: u32, first: usize, last: usize) -> u32;
}

pub(crate) struct RankedPositions {
	radices: Vec<u32>,
	stride_sums: Vec<u32>,
	end_id: u32,
	num_of_ids: u64,
}

impl RankedPositions {
	pub(crate) fn new(radices: &[u64], num_of_ids: u64) -> Self {
		let mut result = RankedPositions {
			radices: Vec::with_capacity(radices.len()),
			stride_sums: vec![0; radices.len() + 1],
			end_id: 0,
			num_of_ids,
		};
		let mut stride = 1u32;
		for (used, &radix) in radices.iter().enumerate() {
			let radix = radix as u32;
			result.radices.push(radix);
			result.stride_sums[used + 1] = result.stride_sums[used] + stride;
			result.end_id += (radix - 1) * stride;
			stride *= radix;
		}
		result
	}
}

impl Positions for RankedPositions {
	const RANKED: bool = true;

	fn start_id(&self) -> u32 {
		0
	}

	fn end_id(&self) -> u32 {
		self.end_id
	}

	fn num_of_ids(&self) -> u64 {
		self.num_of_ids
	}

	fn decode(&self, id: u32, tuple: &mut [usize]) {
		if tuple.is_empty() {
			return;
		}
		let mut id = id;
		let last = tuple.len() - 1;
		for (position, &radix) in tuple.iter_mut().zip(&self.radices).take(last) {
			*position = (id % radix) as usize;
			id /= radix;
		}
		tuple[last] = id as usize;
	}

	fn advance(&mut self, id: u32, first: usize, last: usize) -> u32 {
		id + (self.stride_sums[last] - self.stride_sums[first])
	}
}

pub(crate) struct InternedPositions {
	width: usize,
	tuples: Vec<usize>,
	hashes: Vec<u64>,
	slots: Vec<u32>,
	scratch: Vec<usize>,
	start_id: u32,
	end_id: u32,
}

impl InternedPositions {
	pub(crate) fn new(ends: &[usize]) -> Self {
		let mut positions = InternedPositions {
			width: ends.len(),
			tuples: Vec::new(),
			hashes: Vec::new(),
			slots: vec![0; 64],
			scratch: vec![0; ends.len()],
			start_id: 0,
			end_id: 0,
		};
		let start = {
			let tuple = positions.scratch.clone();
			positions.intern(&tuple)
		};
		let end = positions.intern(ends);
		positions.start_id = start;
		positions.end_id = end;
		positions
	}

	fn intern(&mut self, tuple: &[usize]) -> u32 {
		let hash = tuple.iter().fold(0xcbf2_9ce4_8422_2325u64, |acc, &value| {
			hash_mix(
				acc.wrapping_add(0x9e37_79b9_7f4a_7c15)
					.wrapping_add(value as u64),
			)
		});
		let mut slot = hash as usize & (self.slots.len() - 1);
		while self.slots[slot] != 0 {
			let id = (self.slots[slot] - 1) as usize;
			if self.hashes[id] == hash
				&& self.tuples[id * self.width..(id + 1) * self.width] == *tuple
			{
				return id as u32;
			}
			slot = (slot + 1) & (self.slots.len() - 1);
		}
		let id = self.hashes.len() as u32;
		self.slots[slot] = id + 1;
		self.hashes.push(hash);
		self.tuples.extend_from_slice(tuple);
		if 2 * self.hashes.len() > self.slots.len() {
			self.grow();
		}
		id
	}

	fn grow(&mut self) {
		self.slots.fill(0);
		self.slots.resize(self.slots.len() * 2, 0);
		for id in 0..self.hashes.len() as u32 {
			let mut slot = self.hashes[id as usize] as usize & (self.slots.len() - 1);
			while self.slots[slot] != 0 {
				slot = (slot + 1) & (self.slots.len() - 1);
			}
			self.slots[slot] = id + 1;
		}
	}
}

impl Positions for InternedPositions {
	const RANKED: bool = false;

	fn start_id(&self) -> u32 {
		self.start_id
	}

	fn end_id(&self) -> u32 {
		self.end_id
	}

	fn num_of_ids(&self) -> u64 {
		self.hashes.len() as u64
	}

	fn decode(&self, id: u32, tuple: &mut [usize]) {
		let begin = id as usize * self.width;
		tuple.copy_from_slice(&self.tuples[begin..begin + self.width]);
	}

	fn advance(&mut self, id: u32, first: usize, last: usize) -> u32 {
		let begin = id as usize * self.width;
		self.scratch
			.copy_from_slice(&self.tuples[begin..begin + self.width]);
		for slot in &mut self.scratch[first..last] {
			*slot += 1;
		}
		{
			let tuple = self.scratch.clone();
			self.intern(&tuple)
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct QueueItem {
	pub(crate) consumed: usize,
	pub(crate) positions_id: u32,
	pub(crate) state: State,
}

impl Ord for QueueItem {
	fn cmp(&self, other: &Self) -> Ordering {
		self.consumed.cmp(&other.consumed)
	}
}

impl PartialOrd for QueueItem {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EpsilonLink {
	pub(crate) consumed: usize,
	pub(crate) positions_id: u32,
	pub(crate) used: u32,
	pub(crate) target: State,
}

impl Ord for EpsilonLink {
	fn cmp(&self, other: &Self) -> Ordering {
		self.consumed.cmp(&other.consumed)
	}
}

impl PartialOrd for EpsilonLink {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

pub(crate) struct Visited {
	hash: HashTable<u64>,
	bitmap: Vec<bool>,
	num_of_states: usize,
	use_bitmap: bool,
	bitmap_capacity: usize,
}

impl Visited {
	pub(crate) fn new<P: Positions>(positions: &P, num_of_states: usize) -> Self {
		let max_visited_bits = 1u64 << 27;
		let use_bitmap =
			P::RANKED && positions.num_of_ids() <= max_visited_bits / num_of_states.max(1) as u64;
		let bitmap_capacity = if use_bitmap {
			positions.num_of_ids() as usize * num_of_states
		} else {
			0
		};
		Visited {
			hash: HashTable::new(),
			bitmap: Vec::new(),
			num_of_states,
			use_bitmap,
			bitmap_capacity,
		}
	}

	#[inline]
	pub(crate) fn mark(&mut self, positions_id: u32, state: State) -> bool {
		if self.bitmap.is_empty() {
			let key = (u64::from(positions_id) << 32) | u64::from(state);
			match self
				.hash
				.entry(hash_mix(key), |&k| k == key, |&k| hash_mix(k))
			{
				Entry::Occupied(_) => return false,
				Entry::Vacant(vacant) => {
					vacant.insert(key);
				}
			}
			if !self.use_bitmap || self.hash.len() < self.bitmap_capacity / 256 {
				return true;
			}
			self.bitmap.resize(self.bitmap_capacity, false);
			for key in self.hash.iter().copied() {
				let index = ((key >> 32) as usize * self.num_of_states) + (key as u32) as usize;
				self.bitmap[index] = true;
			}
			self.hash.clear();
			return true;
		}
		let bit = &mut self.bitmap[positions_id as usize * self.num_of_states + state as usize];
		if *bit {
			return false;
		}
		*bit = true;
		true
	}
}

/// The transition source the word search reads: levels, final states, and per-state transition expansion.
pub(crate) trait WordSearchTarget {
	fn num_states(&self) -> usize;
	fn levels(&self) -> &crate::Levels;
	fn is_final(&self, state: State) -> bool;
	fn has_no_transitions(&self) -> bool;
	/// Calls `expand(symbol, targets)` for each transition matching the filter.
	/// `symbol_filter` is `None` to expand all transitions, or a concrete symbol.
	/// `query` and `positions` let interval targets enumerate the relevant concrete symbols.
	fn for_each_move(
		&self,
		query: &PostQuery<'_>,
		positions: &[usize],
		state: State,
		symbol_filter: Option<Symbol>,
		expand: &mut dyn FnMut(Symbol, &SmallStateSet) -> bool,
	);
}

impl WordSearchTarget for Nft {
	fn num_states(&self) -> usize {
		Nft::num_states(self)
	}
	fn levels(&self) -> &crate::Levels {
		&self.levels
	}
	fn is_final(&self, state: State) -> bool {
		self.aut.final_.contains(state)
	}
	fn has_no_transitions(&self) -> bool {
		self.aut.delta.is_empty()
	}
	fn for_each_move(
		&self,
		_query: &PostQuery<'_>,
		_positions: &[usize],
		state: State,
		symbol_filter: Option<Symbol>,
		expand: &mut dyn FnMut(Symbol, &SmallStateSet) -> bool,
	) {
		let post = self.aut.delta.state_post(state);
		match symbol_filter {
			None => {
				for entry in post.iter() {
					if expand(entry.symbol, &entry.targets) {
						return;
					}
				}
			}
			Some(symbol) => {
				if let Some(entry) = post.find(EPSILON)
					&& expand(EPSILON, &entry.targets)
				{
					return;
				}
				if symbol != EPSILON {
					if let Some(entry) = post.find(symbol)
						&& expand(symbol, &entry.targets)
					{
						return;
					}
					if let Some(entry) = post.find(DONT_CARE) {
						expand(DONT_CARE, &entry.targets);
					}
				}
			}
		}
	}
}

pub(crate) struct Search<'a, T: WordSearchTarget> {
	pub(crate) nft: &'a T,
	pub(crate) query: PostQuery<'a>,
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub(crate) fn search_by_words<P: Positions, T: WordSearchTarget>(
	search: &Search<'_, T>,
	positions: &mut P,
	stopped: &mut bool,
) -> PostResult {
	let mut result = PostResult::default();
	let query = &search.query;
	let num_of_states = search.nft.num_states();
	let mut visited = Visited::new(positions, num_of_states);
	let best_first_enabled = query.stop.at_final || query.stop.early_exit.is_some();
	let mut best_first: BinaryHeap<QueueItem> = BinaryHeap::new();
	let mut stack = Vec::new();
	let mut epsilon_links: BinaryHeap<EpsilonLink> = BinaryHeap::new();
	let mut current_positions = vec![0; query.used_levels.len()];
	let mut discovered_positions = vec![0; query.used_levels.len()];
	let mut discovered_level_positions = vec![0; query.num_of_used_below.len() - 1];

	// A closure over the common discovery operation avoids repeating the stop and worklist handling at each edge.
	macro_rules! discover {
		($id:expr, $target:expr, $consumed:expr) => {{
			if !*stopped {
				let id = $id;
				let target = $target;
				let consumed = $consumed;
				let is_new = visited.mark(id, target);
				if is_new {
					let hit = query.stop.at_final
						&& search.nft.levels().get(target) == 0
						&& (query.stop.match_prefix
							|| (query.end_reachable && id == positions.end_id()))
						&& search.nft.is_final(target);
					if hit {
						*stopped = true;
					} else if let Some(early_exit) = query.stop.early_exit {
						positions.decode(id, &mut discovered_positions);
						discovered_level_positions.fill(0);
						for (used, &level) in query.used_levels.iter().enumerate() {
							discovered_level_positions[level as usize] = discovered_positions[used];
						}
						if early_exit(target, &discovered_level_positions) {
							*stopped = true;
						}
					}
					if !*stopped {
						if best_first_enabled {
							best_first.push(QueueItem {
								consumed,
								positions_id: id,
								state: target,
							});
						} else {
							stack.push((id, target));
						}
					}
				}
			}
		}};
	}

	macro_rules! epsilon_link {
		($positions_id:expr, $target:expr, $used:expr, $consumed:expr) => {{
			let positions_id = $positions_id;
			let target = $target;
			let mut used = $used;
			let consumed = $consumed;
			let target_level = search.nft.levels().get(target);
			let last_used = query.num_of_used_below[if target_level == 0 {
				search.nft.levels().num_levels
			} else {
				target_level as usize
			}];
			macro_rules! reach {
				($next_id:expr, $next_consumed:expr) => {{
					let next_id = $next_id;
					let next_consumed = $next_consumed;
					if used + 1 == last_used {
						discover!(next_id, target, next_consumed);
					} else {
						epsilon_links.push(EpsilonLink {
							consumed: next_consumed,
							positions_id: next_id,
							used: (used + 1) as u32,
							target,
						});
					}
				}};
			}
			let word = query.used_words[used];
			if current_positions[used] < word.len() && word[current_positions[used]] == EPSILON {
				let next_id = positions.advance(positions_id, used, used + 1);
				reach!(next_id, consumed + 1);
			}
			if !*stopped {
				reach!(positions_id, consumed);
			}
			let _ = &mut used;
		}};
	}

	for &state in query.states {
		discover!(positions.start_id(), state, 0);
	}

	while !*stopped && (!epsilon_links.is_empty() || !best_first.is_empty() || !stack.is_empty()) {
		let take_link = !epsilon_links.is_empty()
			&& (!best_first_enabled
				|| best_first.is_empty()
				|| epsilon_links.peek().is_some_and(|link| {
					best_first
						.peek()
						.is_none_or(|top| link.consumed >= top.consumed)
				}));
		if take_link {
			let link = epsilon_links.pop().expect("nonempty epsilon link heap");
			positions.decode(link.positions_id, &mut current_positions);
			epsilon_link!(
				link.positions_id,
				link.target,
				link.used as usize,
				link.consumed
			);
			continue;
		}
		let (positions_id, current_state, current_consumed) = if best_first_enabled {
			let top = best_first.pop().expect("nonempty best-first queue");
			(top.positions_id, top.state, top.consumed)
		} else {
			let top = stack.pop().expect("nonempty stack");
			(top.0, top.1, 0)
		};
		positions.decode(positions_id, &mut current_positions);
		let current_level = search.nft.levels().get(current_state) as usize;

		if current_level == 0 {
			result.visited_zero_level_states.insert(current_state);
			if query.end_reachable && positions_id == positions.end_id() {
				result.states.insert(current_state);
				if !query.epsilon_closure_after {
					continue;
				}
			}
		}

		let current_used = query.num_of_used_below[current_level];
		let current_is_used = current_used < query.num_of_used_below[current_level + 1];
		let current_has_symbol = current_is_used
			&& current_positions[current_used] < query.used_words[current_used].len();
		let current_symbol = if current_has_symbol {
			query.used_words[current_used][current_positions[current_used]]
		} else {
			EPSILON
		};
		let all = !current_is_used || current_symbol == DONT_CARE;

		let mut expand = |transition_symbol: Symbol, targets: &SmallStateSet| -> bool {
			for &target in targets {
				if *stopped {
					return true;
				}
				let target_level = search.nft.levels().get(target);
				let stop_level = if target_level == 0 {
					search.nft.levels().num_levels
				} else {
					target_level as usize
				};
				let first_used = query.num_of_used_below[current_level];
				let last_used = query.num_of_used_below[stop_level];
				if transition_symbol == EPSILON && last_used - first_used > 1 {
					epsilon_link!(positions_id, target, first_used, current_consumed);
					continue;
				}
				let mut consumed = true;
				for used in first_used..last_used {
					let expected = if transition_symbol == EPSILON
						|| query.used_levels[used] as usize == current_level
						|| query.jump_mode != JumpMode::AppendDontCares
					{
						transition_symbol
					} else {
						DONT_CARE
					};
					let word = query.used_words[used];
					if current_positions[used] >= word.len()
						|| !symbols_match(expected, word[current_positions[used]])
					{
						consumed = false;
						break;
					}
				}
				if consumed {
					let next_id = positions.advance(positions_id, first_used, last_used);
					discover!(next_id, target, current_consumed + (last_used - first_used));
				}
				if transition_symbol == EPSILON {
					discover!(positions_id, target, current_consumed);
				}
			}
			*stopped
		};

		search.nft.for_each_move(
			query,
			&current_positions,
			current_state,
			if all { None } else { Some(current_symbol) },
			&mut expand,
		);
	}
	result
}

pub(crate) fn post_by_words<T: WordSearchTarget>(
	nft: &T,
	states: &[State],
	words: &[Vec<Symbol>],
	use_tape: &[bool],
	epsilon_closure_after: bool,
	jump_mode: JumpMode,
	stop: PostStop<'_>,
) -> (PostResult, bool) {
	let all_input_consumed = words.iter().all(Vec::is_empty);
	if nft.has_no_transitions() {
		let mut result = PostResult::default();
		let mut stopped = false;
		for &state in states {
			if stop.at_final {
				if (stop.match_prefix || all_input_consumed) && nft.is_final(state) {
					result.states.insert(state);
					stopped = true;
					break;
				}
			} else if let Some(early_exit) = stop.early_exit
				&& early_exit(state, &vec![0; words.len()])
			{
				result.states.insert(state);
				stopped = true;
				break;
			}
		}
		for &state in states {
			result.visited_zero_level_states.insert(state);
			if all_input_consumed {
				result.states.insert(state);
			}
		}
		return (result, stopped);
	}

	let mut query = PostQuery {
		states,
		epsilon_closure_after,
		jump_mode,
		stop,
		used_levels: Vec::new(),
		used_words: Vec::new(),
		num_of_used_below: Vec::with_capacity(words.len() + 1),
		end_reachable: true,
	};
	let mut ends = Vec::new();
	for (level, word) in words.iter().enumerate() {
		query.num_of_used_below.push(query.used_levels.len());
		if !use_tape[level] {
			if !word.is_empty() {
				query.end_reachable = false;
			}
			continue;
		}
		query.used_levels.push(level as Level);
		query.used_words.push(word);
		ends.push(word.len());
	}
	query.num_of_used_below.push(query.used_levels.len());
	let mut radices = Vec::new();
	let mut num_of_tuples = 1u64;
	for &end in &ends {
		let radix = end as u64 + 1;
		if radix > u64::from(u32::MAX) / num_of_tuples {
			let mut positions = InternedPositions::new(&ends);
			let search = Search { nft, query };
			let mut stopped = false;
			let result = search_by_words(&search, &mut positions, &mut stopped);
			return (result, stopped);
		}
		radices.push(radix);
		num_of_tuples *= radix;
	}
	let mut positions = RankedPositions::new(&radices, num_of_tuples);
	let search = Search { nft, query };
	let mut stopped = false;
	let result = search_by_words(&search, &mut positions, &mut stopped);
	(result, stopped)
}

/// The sorted initial states, as `Nft::post` receives its `StateSet`.
#[must_use]
pub fn sorted_initial(nft: &Nft) -> Vec<State> {
	let mut initial = nft.aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	initial
}

/// Distributes `options` into a per-tape mask and, for `Levels`, owned per-level words replacing `words`.
/// `None` keeps the caller's words.
///
/// # Errors
/// When the mask length differs or a mapped level is out of range.
/// The resolved words (owned only for `Levels`) with the per-tape mask.
pub(crate) type ResolvedPostOptions = (Option<Vec<Vec<Symbol>>>, Vec<bool>);

pub(crate) fn resolve_post_options(
	num_levels: usize,
	words: &[Vec<Symbol>],
	options: PostOptions<'_>,
) -> Result<ResolvedPostOptions, WordQueryError> {
	match options {
		PostOptions::All => Ok((None, vec![true; words.len()])),
		PostOptions::Selected(mask) => {
			if mask.len() != words.len() {
				return Err(WordQueryError(
					"post: level mask has the wrong length".to_owned(),
				));
			}
			Ok((None, mask.to_vec()))
		}
		PostOptions::Levels(level_words) => {
			let mut per_level = vec![Vec::new(); num_levels];
			let mut selected = vec![false; num_levels];
			for &(level, ref word) in level_words {
				if level as usize >= num_levels {
					return Err(WordQueryError(
						"post: word level is out of range".to_owned(),
					));
				}
				per_level[level as usize].clone_from(word);
				selected[level as usize] = true;
			}
			Ok((Some(per_level), selected))
		}
	}
}

/// The multiword post over zero-level states. `options` selects all tapes, a tape mask, or a word-to-level
/// mapping. The returned states and visited states are sorted and unique, as libmata's `StateSet`.
///
/// # Errors
///
/// When the tape count or mask length differs, a source is not on level 0, or a mapped level is out of range.
pub fn post_words(
	nft: &Nft,
	states: &[State],
	words: &[Vec<Symbol>],
	options: PostOptions<'_>,
	epsilon_closure_after: bool,
	jump_mode: JumpMode,
	early_exit: Option<EarlyExit<'_>>,
) -> Result<PostResult, WordQueryError> {
	check_words(nft, words)?;
	if states.iter().any(|&state| nft.levels.get(state) != 0) {
		return Err(WordQueryError(
			"post: source states must be on level 0".to_owned(),
		));
	}
	let (owned, mask) = resolve_post_options(nft.levels.num_levels, words, options)?;
	let words: &[Vec<Symbol>] = owned.as_deref().unwrap_or(words);
	let stop = PostStop {
		at_final: false,
		match_prefix: false,
		early_exit,
	};
	let (result, _) = post_by_words(
		nft,
		states,
		words,
		&mask,
		epsilon_closure_after,
		jump_mode,
		stop,
	);
	Ok(result)
}

/// Whether the final state is reachable with the input consumed (or any input when `match_prefix`).
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn reaches_final_by_levels(
	nft: &Nft,
	words: &[Vec<Symbol>],
	match_prefix: bool,
	jump_mode: JumpMode,
) -> Result<bool, WordQueryError> {
	check_words(nft, words)?;
	let initial = sorted_initial(nft);
	let mask = vec![true; words.len()];
	let stop = PostStop {
		at_final: true,
		match_prefix,
		early_exit: None,
	};
	let (_, stopped) = post_by_words(nft, &initial, words, &mask, true, jump_mode, stop);
	Ok(stopped)
}

/// The dedicated RepeatSymbol/NoJump membership worklist (no visited set), returning `None` once it has
/// expanded more configurations than can be distinct.
#[allow(clippy::too_many_lines)]
fn repeat_symbol_membership(nft: &Nft, words: &[Vec<Symbol>], match_prefix: bool) -> Option<bool> {
	let mut max_num_configurations = nft.num_states() as u64 + 1;
	for word in words {
		let radix = word.len() as u64 + 1;
		if max_num_configurations > u64::MAX / radix {
			max_num_configurations = u64::MAX;
			break;
		}
		max_num_configurations *= radix;
	}
	let words_match = |positions: &[usize]| {
		match_prefix
			|| positions
				.iter()
				.zip(words)
				.all(|(&position, word)| position == word.len())
	};
	let zero = vec![0; words.len()];
	if nft
		.aut
		.initial
		.iter()
		.any(|state| nft.aut.final_.contains(state))
		&& words_match(&zero)
	{
		return Some(true);
	}
	let mut worklist = VecDeque::new();
	for state in &nft.aut.initial {
		worklist.push_back((state, zero.clone()));
	}
	let mut expanded = 0u64;
	while let Some((state, positions)) = worklist.pop_front() {
		if expanded == max_num_configurations {
			return None;
		}
		expanded += 1;
		let level = nft.levels.get(state) as usize;
		let post = nft.aut.delta.state_post(state);
		let word = &words[level];
		if let Some(epsilon) = post.find(EPSILON) {
			for &target in &epsilon.targets {
				if nft.levels.get(target) == 0
					&& nft.aut.final_.contains(target)
					&& words_match(&positions)
				{
					return Some(true);
				}
				worklist.push_back((target, positions.clone()));
			}
		}
		if positions[level] == word.len() {
			continue;
		}
		let current_symbol = word[positions[level]];
		macro_rules! handle {
			($symbol_post:expr) => {{
				for &target in &$symbol_post.targets {
					let target_level = nft.levels.get(target) as usize;
					let mut next = positions.clone();
					let mut failed = false;
					let mut loop_level = level;
					loop {
						if loop_level == target_level && !(level == 0 && target_level == 0) {
							break;
						}
						if next[loop_level] == words[loop_level].len()
							|| !symbols_match(
								$symbol_post.symbol,
								words[loop_level][next[loop_level]],
							) {
							failed = true;
							break;
						}
						next[loop_level] += 1;
						loop_level = (loop_level + 1) % words.len();
						if level == 0 && target_level == 0 && loop_level == 0 {
							break;
						}
					}
					if failed {
						continue;
					}
					if nft.levels.get(target) == 0
						&& nft.aut.final_.contains(target)
						&& words_match(&next)
					{
						return Some(true);
					}
					worklist.push_back((target, next));
				}
			}};
		}
		if current_symbol == DONT_CARE {
			for symbol_post in post.iter() {
				if symbol_post.symbol != EPSILON {
					handle!(symbol_post);
				}
			}
		}
		if current_symbol != EPSILON
			&& let Some(symbol_post) = post.find(DONT_CARE)
		{
			handle!(symbol_post);
		}
		if let Some(symbol_post) = post.find(current_symbol) {
			handle!(symbol_post);
		}
	}
	Some(false)
}

/// Exact or prefix tuple-word membership. `has_epsilon_cycles` follows libmata's fast-path contract: a
/// false value promises that the automaton has no epsilon cycle.
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn is_in_lang_by_levels(
	nft: &Nft,
	words: &[Vec<Symbol>],
	match_prefix: bool,
	jump_mode: JumpMode,
	has_epsilon_cycles: bool,
) -> Result<bool, WordQueryError> {
	check_words(nft, words)?;
	if matches!(jump_mode, JumpMode::RepeatSymbol | JumpMode::NoJump) && !has_epsilon_cycles {
		let has_literal_epsilon = words.iter().any(|word| word.contains(&EPSILON));
		if (!has_literal_epsilon || !nft.contains_jump_transitions())
			&& let Some(accepted) = repeat_symbol_membership(nft, words, match_prefix)
		{
			return Ok(accepted);
		}
	}
	reaches_final_by_levels(nft, words, match_prefix, jump_mode)
}

/// Exact tuple-word membership.
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn is_in_lang(
	nft: &Nft,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
) -> Result<bool, WordQueryError> {
	is_in_lang_by_levels(nft, words, false, jump_mode, true)
}

/// Prefix tuple-word membership.
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn is_in_lang_prefix_by_levels(
	nft: &Nft,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
	has_epsilon_cycles: bool,
) -> Result<bool, WordQueryError> {
	is_in_lang_by_levels(nft, words, true, jump_mode, has_epsilon_cycles)
}

/// Split a flat word into tape words, cycling through levels.
///
/// # Errors
///
/// When the NFT has no tapes or the flat length is not divisible by their number.
pub fn mk_level_word_from_word(
	nft: &Nft,
	word: &[Symbol],
) -> Result<Vec<Vec<Symbol>>, WordQueryError> {
	if nft.levels.num_levels == 0 || !word.len().is_multiple_of(nft.levels.num_levels) {
		return Err(WordQueryError(format!(
			"mk_level_word_from_word: word length {} is not a multiple of number of levels {}",
			word.len(),
			nft.levels.num_levels
		)));
	}
	let num_levels = nft.levels.num_levels;
	let mut result = vec![Vec::with_capacity(word.len() / num_levels); num_levels];
	for chunk in word.chunks_exact(num_levels) {
		for (tape, &symbol) in result.iter_mut().zip(chunk) {
			tape.push(symbol);
		}
	}
	Ok(result)
}

/// Concatenate the tape words into one flat word.
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn mk_word_from_level_word(
	nft: &Nft,
	words: &[Vec<Symbol>],
) -> Result<Vec<Symbol>, WordQueryError> {
	check_words(nft, words)?;
	let length = words.iter().map(Vec::len).sum();
	let mut result = Vec::with_capacity(length);
	for word in words {
		result.extend_from_slice(word);
	}
	Ok(result)
}

pub(crate) trait SingleStepPost {
	fn has_epsilon(&self) -> bool;
	fn targets(&self, symbol: Symbol) -> Option<&SmallStateSet>;
	fn all_targets(&self) -> impl Iterator<Item = &SmallStateSet>;
}

impl SingleStepPost for StatePost {
	fn has_epsilon(&self) -> bool {
		self.last().is_some_and(|post| post.symbol == EPSILON)
	}

	fn targets(&self, symbol: Symbol) -> Option<&SmallStateSet> {
		self.find(symbol).map(|post| &post.targets)
	}

	fn all_targets(&self) -> impl Iterator<Item = &SmallStateSet> {
		self.iter().map(|post| &post.targets)
	}
}

const MIN_GATHERED_FRONTIER: usize = 32;

fn normalize_frontier(frontier: &mut SmallStateSet, bitmap: &mut Vec<u64>) {
	const MAX_BITMAP_WORDS: usize = 1024;
	let states = frontier.as_slice();
	if states.len() < MIN_GATHERED_FRONTIER || states.is_sorted_by(|lhs, rhs| lhs < rhs) {
		return;
	}
	let (min, max) = states
		.iter()
		.fold((State::MAX, 0), |(min, max), &q| (min.min(q), max.max(q)));
	let first_word = (min / 64) as usize;
	let num_words = (max / 64) as usize - first_word + 1;
	if num_words > states.len().min(MAX_BITMAP_WORDS) {
		frontier.sort_and_dedup();
		return;
	}
	bitmap.clear();
	bitmap.resize(num_words, 0);
	for &q in states {
		bitmap[(q / 64) as usize - first_word] |= 1 << (q % 64);
	}
	frontier.truncate(0);
	for (i, &word) in bitmap.iter().enumerate() {
		let base = ((first_word + i) * 64) as State;
		let mut bits = word;
		while bits != 0 {
			frontier.push_back(base + bits.trailing_zeros());
			bits &= bits - 1;
		}
	}
}

/// NFA-like reading while every visited transition is a non-EPSILON single-level step. Returns `None` as soon as
/// that no longer holds, or when a completed read would still need an EPSILON closure (libmata's fast path).
pub(crate) fn read_word_single_step<'a, P: SingleStepPost + 'a>(
	levels: &crate::Levels,
	initial: &[State],
	words: &[Vec<Symbol>],
	post_at: impl Fn(State) -> &'a P,
) -> Option<SmallStateSet> {
	let mut current = SmallStateSet::new();
	for &state in initial {
		if levels.get(state) != 0 {
			return None;
		}
		current.push_unordered(state);
	}
	current.sort_and_dedup();
	let mut positions = vec![0; words.len()];
	let mut next = SmallStateSet::new();
	let mut bitmap = Vec::new();
	let mut level = 0;
	loop {
		if level == 0
			&& positions
				.iter()
				.zip(words)
				.all(|(&at, word)| at == word.len())
		{
			return (!current.iter().any(|&state| post_at(state).has_epsilon())).then_some(current);
		}
		if current.is_empty() {
			return Some(current);
		}
		let has_symbol = positions[level] < words[level].len();
		let symbol = if has_symbol {
			words[level][positions[level]]
		} else {
			EPSILON
		};
		let next_level = levels.next_level_after(level as Level);
		next.truncate(0);
		let mut add = |targets: &SmallStateSet| {
			for &target in targets {
				if levels.get(target) != next_level {
					return false;
				}
				if next.len() < MIN_GATHERED_FRONTIER {
					next.insert(target);
				} else {
					next.push_unordered(target);
				}
			}
			true
		};
		for &state in &current {
			let post = post_at(state);
			if post.has_epsilon() {
				return None;
			}
			if symbol == DONT_CARE {
				if !post.all_targets().all(&mut add) {
					return None;
				}
			} else if symbol != EPSILON
				&& ![symbol, DONT_CARE]
					.into_iter()
					.filter_map(|symbol| post.targets(symbol))
					.all(&mut add)
			{
				return None;
			}
		}
		positions[level] += 1;
		level = next_level as usize;
		normalize_frontier(&mut next, &mut bitmap);
		std::mem::swap(&mut current, &mut next);
	}
}

/// Read tape words and return the reachable zero-level states.
///
/// # Errors
///
/// When `words` does not contain one word per tape.
pub fn read_word_by_levels(
	nft: &Nft,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
) -> Result<SmallStateSet, WordQueryError> {
	check_words(nft, words)?;
	if let Some(states) =
		read_word_single_step(&nft.levels, nft.aut.initial.as_slice(), words, |state| {
			nft.aut.delta.state_post(state)
		}) {
		return Ok(states);
	}
	let initial = sorted_initial(nft);
	let mask = vec![true; words.len()];
	let stop = PostStop {
		at_final: false,
		match_prefix: false,
		early_exit: None,
	};
	let (result, _) = post_by_words(nft, &initial, words, &mask, true, jump_mode, stop);
	Ok(result.states)
}

/// Read a flat word as tape-interspersed symbols.
///
/// # Errors
///
/// When the flat word cannot be split into the NFT's tapes.
pub fn read_word(
	nft: &Nft,
	word: &[Symbol],
	jump_mode: JumpMode,
) -> Result<SmallStateSet, WordQueryError> {
	let words = mk_level_word_from_word(nft, word)?;
	read_word_by_levels(nft, &words, jump_mode)
}

/// Sorts and deduplicates `states` (libmata's `StateSet` construction).
fn sort_unique(states: &mut Vec<State>) {
	if !states.is_sorted() {
		states.sort_unstable();
	}
	states.dedup();
}

/// A set of states sized by its contents rather than by the automaton (libmata's `StateSet` of visited states).
#[derive(Default)]
struct StateHashSet(HashTable<State>);

impl StateHashSet {
	/// Inserts `state`; returns whether it was not there.
	#[inline]
	fn insert(&mut self, state: State) -> bool {
		let hash = hash_mix(u64::from(state));
		match self.0.entry(
			hash,
			|&other| other == state,
			|&other| hash_mix(u64::from(other)),
		) {
			Entry::Occupied(_) => false,
			Entry::Vacant(vacant) => {
				vacant.insert(state);
				true
			}
		}
	}
}

/// The stack traversal of the level post: zero-level states reached from `sources` over `symbol` read on
/// `symbol_level`, appended to `out` (unsorted). Nonzero-level states already in `used` are not entered again;
/// what they reach does not depend on the way in, so `used` may be shared between calls whose outputs are
/// united.
#[allow(clippy::too_many_arguments)]
fn level_step(
	nft: &Nft,
	sources: &[State],
	symbol: Symbol,
	symbol_level: Level,
	jump_mode: JumpMode,
	used: &mut StateHashSet,
	stack: &mut Vec<State>,
	out: &mut Vec<State>,
) {
	let levels = &nft.levels;
	stack.extend_from_slice(sources);
	while let Some(state) = stack.pop() {
		let level = levels.get(state);
		for symbol_post in nft.aut.delta.state_post(state).iter() {
			let transition_symbol = symbol_post.symbol;
			if level > symbol_level
				|| (level == symbol_level && symbols_match(transition_symbol, symbol))
			{
				// Past the level, or reading it here: go on to the next zero-level states.
				for &target in &symbol_post.targets {
					if levels.get(target) == 0 {
						out.push(target);
					} else if used.insert(target) {
						stack.push(target);
					}
				}
			} else if level < symbol_level {
				for &target in &symbol_post.targets {
					let target_level = levels.get(target);
					if target_level > symbol_level || target_level == 0 {
						// The transition jumps over the level and reads there what the jump mode gives.
						let crossed = if transition_symbol == EPSILON
							|| jump_mode == JumpMode::RepeatSymbol
						{
							transition_symbol
						} else {
							DONT_CARE
						};
						if !symbols_match(symbol, crossed) {
							continue;
						}
						if target_level == 0 {
							out.push(target);
						} else if used.insert(target) {
							stack.push(target);
						}
					} else if used.insert(target) {
						stack.push(target);
					}
				}
			}
		}
	}
}

impl Nft {
	/// The states reached from `states` over `symbol`, sorted and unique (libmata's `Nft::post(states,
	/// symbol, epsilon_closure_opt)`, which reads the transducer as an NFA). [`DONT_CARE`] transitions read
	/// every symbol but [`EPSILON`], and [`DONT_CARE`] reads every non-EPSILON transition. As in libmata, only
	/// [`EpsilonClosureOpt::Before`] and [`EpsilonClosureOpt::After`] close over [`EPSILON`];
	/// [`EpsilonClosureOpt::BeforeAndAfter`] only keeps `states` when stepping over [`EPSILON`].
	#[must_use]
	pub fn post(&self, states: &[State], symbol: Symbol, opt: EpsilonClosureOpt) -> Vec<State> {
		self.post_in(states, symbol, opt, &mut OneShot::default())
	}

	/// [`Nft::post`] reusing the buffers of `workspace` (libmata's `Nft::post` with a `PostWorkspace`).
	#[must_use]
	pub fn post_with_workspace(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		workspace: &mut PostWorkspace,
	) -> Vec<State> {
		self.post_in(states, symbol, opt, workspace.buffers())
	}

	fn post_in<V: VisitedSet>(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		buffers: &mut ClosureBuffers<V>,
	) -> Vec<State> {
		let mut result = if symbol == EPSILON && opt != EpsilonClosureOpt::None {
			states.to_vec()
		} else {
			Vec::new()
		};
		// libmata returns early without transitions; the step and the closures then change nothing anyway.
		let closed;
		let sources = if opt == EpsilonClosureOpt::Before {
			closed = self
				.aut
				.epsilon_closure_in(states.to_vec(), &[EPSILON], buffers);
			&closed[..]
		} else {
			states
		};
		for &state in sources {
			let state_post = self.aut.delta.state_post(state);
			if symbol == DONT_CARE {
				for symbol_post in state_post.iter() {
					if symbol_post.symbol != EPSILON {
						result.extend_from_slice(&symbol_post.targets);
					}
				}
				continue;
			}
			if let Some(symbol_post) = state_post.find(symbol) {
				result.extend_from_slice(&symbol_post.targets);
			}
			if symbol != EPSILON
				&& let Some(symbol_post) = state_post.find(DONT_CARE)
			{
				result.extend_from_slice(&symbol_post.targets);
			}
		}
		if opt == EpsilonClosureOpt::After {
			return self.aut.epsilon_closure_in(result, &[EPSILON], buffers);
		}
		sort_unique(&mut result);
		result
	}

	/// The states reachable from `states` over the transitions over `epsilons`, sorted and unique, across
	/// levels (libmata's `Nft::mk_epsilon_closure`); an empty `epsilons` selects no symbol and returns `states`.
	#[must_use]
	pub fn epsilon_closure(&self, states: &[State], epsilons: &[Symbol]) -> Vec<State> {
		self.aut.epsilon_closure(states, epsilons)
	}

	/// [`Nft::epsilon_closure`] reusing the buffers of `workspace` (libmata's `Nft::mk_epsilon_closure` with a
	/// `PostWorkspace`).
	#[must_use]
	pub fn epsilon_closure_with_workspace(
		&self,
		states: &[State],
		epsilons: &[Symbol],
		workspace: &mut PostWorkspace,
	) -> Vec<State> {
		self.aut
			.epsilon_closure_with_workspace(states, epsilons, workspace)
	}

	/// The zero-level states reached from the zero-level `states` by one round of transitions reading `symbol`
	/// on `symbol_level`, sorted and unique (libmata's `Nft::post(states, symbol, symbol_level,
	/// epsilon_closure_opt, jump_mode)`). A transition jumping over `symbol_level` reads there its symbol under
	/// [`JumpMode::RepeatSymbol`] and [`DONT_CARE`] otherwise, except that [`EPSILON`] reads [`EPSILON`];
	/// [`DONT_CARE`] never matches [`EPSILON`]. The closures are rounds over [`EPSILON`] on `symbol_level`, applied
	/// as in [`Nft::post`].
	#[must_use]
	pub fn post_at_level(
		&self,
		states: &[State],
		symbol: Symbol,
		symbol_level: Level,
		opt: EpsilonClosureOpt,
		jump_mode: JumpMode,
	) -> Vec<State> {
		debug_assert!(states.iter().all(|&state| self.levels.get(state) == 0));
		let mut result = if symbol == EPSILON && opt != EpsilonClosureOpt::None {
			states.to_vec()
		} else {
			Vec::new()
		};
		let closed;
		let sources = if opt == EpsilonClosureOpt::Before {
			closed = self.level_epsilon_closure(states, symbol_level, jump_mode);
			&closed[..]
		} else {
			states
		};
		level_step(
			self,
			sources,
			symbol,
			symbol_level,
			jump_mode,
			&mut StateHashSet::default(),
			&mut Vec::new(),
			&mut result,
		);
		if opt == EpsilonClosureOpt::After {
			return self.level_epsilon_closure(&result, symbol_level, jump_mode);
		}
		sort_unique(&mut result);
		result
	}

	/// The zero-level states reached from `states` by rounds reading [`EPSILON`] on `symbol_level`, sorted
	/// (the closure of libmata's level post).
	fn level_epsilon_closure(
		&self,
		states: &[State],
		symbol_level: Level,
		jump_mode: JumpMode,
	) -> Vec<State> {
		let mut in_closure = StateHashSet::default();
		let mut closure = Vec::with_capacity(states.len());
		for &state in states {
			if in_closure.insert(state) {
				closure.push(state);
			}
		}
		let (mut used, mut stack, mut reached) = (StateHashSet::default(), Vec::new(), Vec::new());
		let mut next = 0;
		while let Some(&state) = closure.get(next) {
			next += 1;
			reached.clear();
			level_step(
				self,
				&[state],
				EPSILON,
				symbol_level,
				jump_mode,
				&mut used,
				&mut stack,
				&mut reached,
			);
			for &target in &reached {
				if in_closure.insert(target) {
					closure.push(target);
				}
			}
		}
		closure.sort_unstable();
		closure
	}

	/// The word along `path`, taking at each step the first symbol post with the next state as a target, its
	/// symbol repeated once per level it spans (a whole round from level 0 to level 0); `None` when two
	/// consecutive states are not connected (libmata's `Nft::get_word_for_path`, whose `false` flag is
	/// `None`).
	#[must_use]
	pub fn get_word_for_path(&self, path: &[State]) -> Option<Word> {
		let Some((&first, rest)) = path.split_first() else {
			return Some(Word::new());
		};
		// Every transition spells at least one symbol.
		let mut word = Word::with_capacity(rest.len());
		let mut state = first;
		let mut level = self.levels.get(state);
		for &next in rest {
			let symbol = self
				.aut
				.delta
				.state_post(state)
				.iter()
				.find(|symbol_post| {
					// Tiny target sets are scanned, as libmata scans all of them.
					let targets = symbol_post.targets.as_slice();
					if targets.len() <= 8 {
						targets.contains(&next)
					} else {
						targets.binary_search(&next).is_ok()
					}
				})?
				.symbol;
			let level_next = self.levels.get(next);
			if level == 0 && level_next == 0 {
				word.extend(std::iter::repeat_n(symbol, self.levels.num_levels));
			} else {
				let mut spanned = level;
				while spanned != level_next {
					word.push(symbol);
					spanned = self.levels.next_level_after(spanned);
				}
			}
			state = next;
			level = level_next;
		}
		Some(word)
	}

	/// Every accepted word spelled by at most `max_length` transitions (unbounded with `None`, which does
	/// not return on an infinite language), a jump spelling its symbol by `jump_mode` (libmata's
	/// `Nft::get_words`).
	///
	/// # Errors
	///
	/// Under [`JumpMode::NoJump`], once the search expands a transition spanning more than one level.
	pub fn get_words(
		&self,
		max_length: Option<usize>,
		jump_mode: JumpMode,
	) -> Result<BTreeSet<Word>, UnsupportedJumpMode> {
		let distances = FinalDistances::of(self);
		let mut search = NftWordSearch::new(self, max_length, jump_mode);
		search.start(&distances, None);
		// The search reports the words in increasing order, which the set is built from in bulk.
		let mut words = Vec::new();
		while search.next(&distances)? {
			words.push(search.word.clone());
		}
		Ok(words.into_iter().collect())
	}

	/// The words of [`Nft::get_words`] in shortlex order, found lazily, length by length (libmata's
	/// `Nft::get_words_lazy`). The iterator ends once no longer word can be accepted; under
	/// [`JumpMode::NoJump`] it ends after yielding the error where libmata's generator throws.
	#[must_use]
	pub fn get_words_lazy(
		&self,
		max_length: Option<usize>,
		jump_mode: JumpMode,
	) -> NftWordsLazy<'_> {
		let distances = FinalDistances::of(self);
		let mut search = NftWordSearch::new(self, max_length, jump_mode);
		search.start(&distances, Some(0));
		NftWordsLazy {
			distances,
			search,
			length: 0,
			done: false,
		}
	}
}

/// A transition spanning more than one level met by a word search under [`JumpMode::NoJump`] (libmata's
/// `std::runtime_error` "`Nft::get_words`: Unsupported jump mode.").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnsupportedJumpMode;

impl fmt::Display for UnsupportedJumpMode {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str("Nft::get_words: Unsupported jump mode.")
	}
}

impl std::error::Error for UnsupportedJumpMode {}

/// A state from which no final state is reachable.
const NO_FINAL_REACHABLE: usize = usize::MAX;

/// How far every state is from acceptance in spelled symbols (libmata's `FinalDistances` of the NFT word
/// search).
#[derive(Debug)]
struct FinalDistances {
	/// The length of a shortest word from each state to a final state, or [`NO_FINAL_REACHABLE`].
	distances: Vec<usize>,
	/// Whether each state has a transition to a state from which a final state is reachable.
	extendable: Vec<bool>,
}

impl FinalDistances {
	/// Dijkstra's search backwards from the final states, a transition weighing the positive cyclic
	/// distance between its levels (a whole round for level 0 to level 0). The weights are 1 to
	/// `num_levels`, so a ring of `num_levels + 1` buckets replaces libmata's priority queue.
	fn of(nft: &Nft) -> Self {
		let num_states = nft.num_states();
		let posts = nft.aut.delta.posts();
		let posts = &posts[..num_states.min(posts.len())];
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

		let num_levels = nft.levels.num_levels;
		let mut distances = vec![NO_FINAL_REACHABLE; num_states];
		let mut extendable = vec![false; num_states];
		let mut buckets: Vec<Vec<State>> = vec![Vec::new(); num_levels + 1];
		let mut num_queued = 0usize;
		for state in &nft.aut.final_ {
			distances[state as usize] = 0;
			buckets[0].push(state);
			num_queued += 1;
		}
		let mut distance = 0usize;
		while num_queued > 0 {
			let slot = distance % buckets.len();
			let mut bucket = std::mem::take(&mut buckets[slot]);
			num_queued -= bucket.len();
			// The weights are positive, so nothing enters this bucket while it is processed.
			for &state in &bucket {
				if distance > distances[state as usize] {
					continue;
				}
				let to = nft.levels.get(state) as usize;
				for &predecessor in &sources[offsets[state as usize]..offsets[state as usize + 1]] {
					extendable[predecessor as usize] = true;
					let from = nft.levels.get(predecessor) as usize;
					let num_symbols = if to > from {
						to - from
					} else {
						num_levels - from + to
					};
					let candidate = distance + num_symbols;
					if candidate < distances[predecessor as usize] {
						distances[predecessor as usize] = candidate;
						buckets[candidate % (num_levels + 1)].push(predecessor);
						num_queued += 1;
					}
				}
			}
			bucket.clear();
			buckets[slot] = bucket;
			distance += 1;
		}
		FinalDistances {
			distances,
			extendable,
		}
	}
}

/// The runs spelling one word: the number of transitions spelling it, mapped to the states those runs reach.
/// Kept as pairs sorted by the number of transitions (libmata's `std::map`), the least inline: a word rarely
/// has more than one.
#[derive(Debug)]
struct WordRuns {
	first: (usize, Vec<State>),
	rest: Vec<(usize, Vec<State>)>,
}

impl WordRuns {
	fn new(num_transitions: usize, states: Vec<State>) -> Self {
		WordRuns {
			first: (num_transitions, states),
			rest: Vec::new(),
		}
	}

	/// The states of the runs of `num_transitions` transitions, added empty if there are none.
	fn entry(&mut self, num_transitions: usize) -> &mut Vec<State> {
		match num_transitions.cmp(&self.first.0) {
			Ordering::Equal => &mut self.first.1,
			Ordering::Less => {
				let first = std::mem::replace(&mut self.first, (num_transitions, Vec::new()));
				self.rest.insert(0, first);
				&mut self.first.1
			}
			Ordering::Greater => {
				let index = match self
					.rest
					.binary_search_by_key(&num_transitions, |&(num, _)| num)
				{
					Ok(index) => index,
					Err(index) => {
						self.rest.insert(index, (num_transitions, Vec::new()));
						index
					}
				};
				&mut self.rest[index].1
			}
		}
	}

	/// The groups by increasing number of transitions.
	fn iter_mut(&mut self) -> impl Iterator<Item = &mut (usize, Vec<State>)> {
		std::iter::once(&mut self.first).chain(&mut self.rest)
	}

	fn iter(&self) -> impl Iterator<Item = &(usize, Vec<State>)> {
		std::iter::once(&self.first).chain(&self.rest)
	}
}

/// The pending words below one prefix, keyed by their suffix after that prefix.
type PendingWords = BTreeMap<Word, WordRuns>;

/// The pending words below the prefix of `prefix_length` symbols on the current descent.
#[derive(Debug)]
struct Frame {
	prefix_length: usize,
	pending: PendingWords,
}

/// The search behind [`Nft::get_words`] and [`Nft::get_words_lazy`] (libmata's `WordSearch`): depth-first
/// over words in lexicographic order, keeping all runs that spell the same word together however jumps split
/// it, so each word is expanded once. With a length bound, it reports only the accepted words of exactly
/// that length and records whether it cut off a longer one.
#[derive(Debug)]
struct NftWordSearch<'a> {
	nft: &'a Nft,
	max_length: Option<usize>,
	jump_mode: JumpMode,
	length_bound: Option<usize>,
	/// The word of the current search node, shared by all frames.
	word: Word,
	/// The symbols appended by one transition.
	suffix: Word,
	frames: Vec<Frame>,
	/// Emptied pending maps of popped frames, reused for new frames: an emptied map keeps its root node.
	spare: Vec<PendingWords>,
	/// The targets of one symbol post by their level, empty between uses.
	targets_by_level: Vec<Vec<State>>,
	cut_off: bool,
}

/// Whether `state`, reached by `num_transitions` transitions, can still lead to an accepted word within the
/// bounds after a word of `length` (libmata's `WordSearch::is_live`).
#[inline]
fn is_live(
	distances: &FinalDistances,
	max_length: Option<usize>,
	length_bound: Option<usize>,
	cut_off: &mut bool,
	state: State,
	length: usize,
	num_transitions: usize,
) -> bool {
	let distance = distances.distances[state as usize];
	if distance == NO_FINAL_REACHABLE {
		return false;
	}
	// A run with no transition left is accepted here or nowhere; it must not keep the deepening going.
	if distance != 0 && max_length.is_some_and(|max| num_transitions >= max) {
		return false;
	}
	if let Some(bound) = length_bound
		&& (length > bound || distance > bound - length)
	{
		*cut_off = true;
		return false;
	}
	true
}

impl<'a> NftWordSearch<'a> {
	fn new(nft: &'a Nft, max_length: Option<usize>, jump_mode: JumpMode) -> Self {
		NftWordSearch {
			nft,
			max_length,
			jump_mode,
			length_bound: None,
			word: Word::new(),
			suffix: Word::new(),
			frames: Vec::new(),
			spare: Vec::new(),
			targets_by_level: vec![Vec::new(); nft.levels.num_levels],
			cut_off: false,
		}
	}

	/// Starts the search anew with `length_bound` from the live initial states.
	fn start(&mut self, distances: &FinalDistances, length_bound: Option<usize>) {
		self.length_bound = length_bound;
		self.word.clear();
		for frame in self.frames.drain(..) {
			let mut pending = frame.pending;
			pending.clear();
			self.spare.push(pending);
		}
		self.cut_off = false;
		let mut initial = Vec::new();
		for state in &self.nft.aut.initial {
			if is_live(
				distances,
				self.max_length,
				length_bound,
				&mut self.cut_off,
				state,
				0,
				0,
			) {
				initial.push(state);
			}
		}
		if !initial.is_empty() {
			let mut pending = self.spare.pop().unwrap_or_default();
			pending.insert(Word::new(), WordRuns::new(0, initial));
			self.frames.push(Frame {
				prefix_length: 0,
				pending,
			});
		}
	}

	/// Moves to the next accepted word, in `self.word`; returns whether there is one.
	fn next(&mut self, distances: &FinalDistances) -> Result<bool, UnsupportedJumpMode> {
		while let Some(frame) = self.frames.last_mut() {
			let Some((suffix, mut runs)) = frame.pending.pop_first() else {
				let frame = self.frames.pop().expect("the frame popped empty");
				self.spare.push(frame.pending);
				continue;
			};
			self.word.truncate(frame.prefix_length);
			self.word.extend_from_slice(&suffix);

			// The extensions of the popped word queued below shorter prefixes directly follow it in the order.
			let mut pending_below = self.spare.pop().unwrap_or_default();
			while let Some(entry) = frame.pending.first_entry() {
				if !entry.key().starts_with(&suffix) {
					break;
				}
				let (mut key, extension) = entry.remove_entry();
				key.drain(..suffix.len());
				pending_below.insert(key, extension);
			}

			let mut accepted = false;
			for (_, states) in runs.iter_mut() {
				sort_unique(states);
				accepted = accepted
					|| states
						.iter()
						.any(|&state| self.nft.aut.final_.contains(state));
			}
			accepted = accepted
				&& self
					.length_bound
					.is_none_or(|bound| self.word.len() == bound);

			self.push_successors(distances, &runs, &mut pending_below)?;
			if pending_below.is_empty() {
				self.spare.push(pending_below);
			} else {
				self.frames.push(Frame {
					prefix_length: self.word.len(),
					pending: pending_below,
				});
			}
			if accepted {
				return Ok(true);
			}
		}
		Ok(false)
	}

	/// Extends `self.word`, spelled by `runs`, by one transition of every run with room for it under the
	/// maximum length, and merges the resulting runs into `pending`, keyed by the symbols they append.
	fn push_successors(
		&mut self,
		distances: &FinalDistances,
		runs: &WordRuns,
		pending: &mut PendingWords,
	) -> Result<(), UnsupportedJumpMode> {
		let NftWordSearch {
			nft,
			max_length,
			jump_mode,
			length_bound,
			ref word,
			ref mut suffix,
			ref mut targets_by_level,
			ref mut cut_off,
			..
		} = *self;
		let levels = &nft.levels;
		let length = word.len();
		for &(num_transitions, ref states) in runs.iter() {
			if max_length.is_some_and(|max| num_transitions >= max) {
				continue;
			}
			if length_bound == Some(length) {
				// Every successor is longer than the bound; just record whether there is one.
				if states
					.iter()
					.any(|&state| distances.extendable[state as usize])
				{
					*cut_off = true;
				}
				continue;
			}
			for &state in states {
				let level_next = levels.next_level_after(levels.get(state));
				for symbol_post in nft.aut.delta.state_post(state).iter() {
					for &target in &symbol_post.targets {
						targets_by_level[levels.get(target) as usize].push(target);
					}
					for (target_level, bucket) in targets_by_level.iter_mut().enumerate() {
						if bucket.is_empty() {
							continue;
						}
						suffix.clear();
						suffix.push(symbol_post.symbol);
						let mut level = level_next;
						while level as usize != target_level {
							suffix.push(match jump_mode {
								// EPSILON reads EPSILON on every level.
								JumpMode::AppendDontCares if symbol_post.symbol == EPSILON => {
									EPSILON
								}
								JumpMode::AppendDontCares => DONT_CARE,
								JumpMode::RepeatSymbol => symbol_post.symbol,
								JumpMode::NoJump => return Err(UnsupportedJumpMode),
							});
							level = levels.next_level_after(level);
						}
						let spelled_length = length + suffix.len();
						let mut live = bucket.iter().filter(|&&target| {
							is_live(
								distances,
								max_length,
								length_bound,
								cut_off,
								target,
								spelled_length,
								num_transitions + 1,
							)
						});
						// The entry is made only for a live target, as libmata's `pending[suffix_]`.
						if let Some(&first) = live.next() {
							if let Some(runs) = pending.get_mut(&suffix[..]) {
								let targets = runs.entry(num_transitions + 1);
								targets.push(first);
								targets.extend(live);
							} else {
								let mut targets = vec![first];
								targets.extend(live);
								pending.insert(
									suffix.clone(),
									WordRuns::new(num_transitions + 1, targets),
								);
							}
						}
						bucket.clear();
					}
				}
			}
		}
		Ok(())
	}
}

/// The iterator of [`Nft::get_words_lazy`]: every length is searched in its own bounded depth-first pass, so
/// the words come in shortlex order.
#[derive(Debug)]
pub struct NftWordsLazy<'a> {
	distances: FinalDistances,
	search: NftWordSearch<'a>,
	length: usize,
	done: bool,
}

impl Iterator for NftWordsLazy<'_> {
	type Item = Result<Word, UnsupportedJumpMode>;

	fn next(&mut self) -> Option<Self::Item> {
		while !self.done {
			match self.search.next(&self.distances) {
				Ok(true) => return Some(Ok(self.search.word.clone())),
				Ok(false) if self.search.cut_off => {
					self.length += 1;
					self.search.start(&self.distances, Some(self.length));
				}
				Ok(false) => self.done = true,
				Err(error) => {
					self.done = true;
					return Some(Err(error));
				}
			}
		}
		None
	}
}

impl Nft {
	/// Tuple-word post using all tapes (libmata's `Nft::post`).
	///
	/// # Errors
	///
	/// When a source is not on level 0 or the tape count differs.
	pub fn post_by_levels(
		&self,
		states: &[State],
		words: &[Vec<Symbol>],
		epsilon_closure_after: bool,
		jump_mode: JumpMode,
	) -> Result<SmallStateSet, WordQueryError> {
		post_words(
			self,
			states,
			words,
			PostOptions::All,
			epsilon_closure_after,
			jump_mode,
			None,
		)
		.map(|result| result.states)
	}

	/// Exact tuple-word membership using the given jump mode.
	///
	/// # Errors
	///
	/// When `words` does not contain one word per tape.
	pub fn is_in_lang_by_levels(
		&self,
		words: &[Vec<Symbol>],
		match_prefix: bool,
		jump_mode: JumpMode,
		has_epsilon_cycles: bool,
	) -> Result<bool, WordQueryError> {
		is_in_lang_by_levels(self, words, match_prefix, jump_mode, has_epsilon_cycles)
	}

	/// Prefix tuple-word membership.
	///
	/// # Errors
	///
	/// When `words` does not contain one word per tape.
	pub fn is_in_lang_prefix_by_levels(
		&self,
		words: &[Vec<Symbol>],
		jump_mode: JumpMode,
		has_epsilon_cycles: bool,
	) -> Result<bool, WordQueryError> {
		is_in_lang_prefix_by_levels(self, words, jump_mode, has_epsilon_cycles)
	}
}
#[cfg(test)]
mod tests {
	use super::*;
	use crate::nft::Levels;

	fn nft(num_levels: usize, levels: &[Level], initial: &[State], final_: &[State]) -> Nft {
		let mut n = Nft {
			aut: crate::Nfa::with_states(levels.len()),
			levels: Levels {
				levels: levels.to_vec(),
				num_levels,
			},
		};
		for &state in initial {
			n.aut.initial.insert(state);
		}
		for &state in final_ {
			n.aut.final_.insert(state);
		}
		n
	}

	#[test]
	fn read_word_deduplicates_dense_and_sparse_frontiers() {
		for (count, stride, sources) in
			[(31, 1, 2), (32, 1, 2), (33, 1, 2), (40, 1, 1), (32, 256, 2)]
		{
			let states = (0..count).map(|i| 2 + i * stride).collect::<Vec<_>>();
			let mut aut = Nft::with_states(states.last().copied().unwrap() as usize + 1, 1);
			for source in 0..sources {
				aut.aut.initial.insert(source);
				for &target in &states {
					aut.aut.add_transition(source, 1, target);
				}
			}
			if sources == 2 {
				aut.aut.add_transition(0, 2, states[0]);
				aut.aut.add_transition(1, DONT_CARE, states[0]);
			}
			for symbol in [1, DONT_CARE] {
				let reached =
					read_word_by_levels(&aut, &[vec![symbol]], JumpMode::RepeatSymbol).unwrap();
				assert_eq!(reached.as_slice(), states);
			}
		}
	}

	#[test]
	fn exact_prefix_and_jump_modes() {
		let mut n = nft(2, &[0, 0], &[0], &[1]);
		n.aut.add_transition(0, 7, 1);
		let words = vec![vec![7], vec![8]];
		assert!(!is_in_lang_by_levels(&n, &words, false, JumpMode::RepeatSymbol, true).unwrap());
		assert!(is_in_lang_by_levels(&n, &words, false, JumpMode::AppendDontCares, true).unwrap());
		assert!(!is_in_lang_prefix_by_levels(&n, &words, JumpMode::RepeatSymbol, true).unwrap());
		assert!(!is_in_lang_by_levels(&n, &words, false, JumpMode::NoJump, true).unwrap());
	}

	#[test]
	fn epsilon_jump_consumes_each_marker_independently() {
		let mut jump = nft(2, &[0, 0], &[0], &[1]);
		jump.aut.add_transition(0, EPSILON, 1);
		let mut chain = nft(2, &[0, 1, 0], &[0], &[2]);
		chain.aut.add_transition(0, EPSILON, 1);
		chain.aut.add_transition(1, EPSILON, 2);
		for mask in 0..4 {
			let words = vec![
				if mask & 1 != 0 { vec![EPSILON] } else { vec![] },
				if mask & 2 != 0 { vec![EPSILON] } else { vec![] },
			];
			for mode in [
				JumpMode::RepeatSymbol,
				JumpMode::AppendDontCares,
				JumpMode::NoJump,
			] {
				assert_eq!(
					is_in_lang_by_levels(&jump, &words, false, mode, true).unwrap(),
					is_in_lang_by_levels(&chain, &words, false, mode, true).unwrap()
				);
			}
		}
		for words in [
			vec![vec![EPSILON], vec![42]],
			vec![vec![42], vec![EPSILON]],
			vec![vec![EPSILON, EPSILON], vec![]],
			vec![vec![], vec![EPSILON, EPSILON]],
		] {
			let expected = words[0].len() + words[1].len() <= 1;
			assert_eq!(
				is_in_lang_by_levels(&jump, &words, false, JumpMode::RepeatSymbol, true).unwrap(),
				expected
			);
			assert_eq!(
				is_in_lang_by_levels(&chain, &words, false, JumpMode::RepeatSymbol, true).unwrap(),
				expected
			);
		}
	}

	#[test]
	fn interned_positions_accumulate_epsilon_consumption() {
		let mut n = nft(33, &[0, 32, 0], &[0], &[2]);
		n.aut.add_transition(0, EPSILON, 1);
		n.aut.add_transition(1, 7, 2);
		let words: Vec<_> = (0..33)
			.map(|i| if i < 32 { vec![EPSILON] } else { vec![7] })
			.collect();
		assert!(is_in_lang_by_levels(&n, &words, false, JumpMode::RepeatSymbol, true).unwrap());
		assert!(is_in_lang_prefix_by_levels(&n, &words, JumpMode::RepeatSymbol, true).unwrap());
	}

	#[test]
	fn selected_tapes_and_early_exit_positions() {
		let mut n = nft(2, &[0, 1, 0], &[0], &[2]);
		n.aut.add_transition(0, 7, 1);
		n.aut.add_transition(1, 8, 2);
		let words = vec![vec![7], vec![]];
		assert!(
			post_words(
				&n,
				&[0],
				&words,
				PostOptions::Selected(&[true, false]),
				true,
				JumpMode::RepeatSymbol,
				None
			)
			.unwrap()
			.states
			.contains(2)
		);
		let seen = std::cell::RefCell::new(Vec::new());
		let words = vec![vec![7], vec![8]];
		let _ = post_words(
			&n,
			&[0],
			&words,
			PostOptions::Selected(&[false, true]),
			true,
			JumpMode::RepeatSymbol,
			Some(&|state, positions| {
				seen.borrow_mut().push((state, positions.to_vec()));
				false
			}),
		)
		.unwrap();
		assert!(
			seen.borrow()
				.iter()
				.any(|(_, positions)| positions == &[0, 1])
		);
		assert!(!seen.borrow().iter().any(|(_, positions)| positions[0] != 0));
	}

	#[test]
	fn empty_delta_prefix_and_empty_words() {
		let n = nft(2, &[0], &[0], &[0]);
		assert!(
			is_in_lang_by_levels(&n, &[vec![], vec![]], false, JumpMode::RepeatSymbol, true)
				.unwrap()
		);
		assert!(
			!is_in_lang_by_levels(&n, &[vec![1], vec![1]], false, JumpMode::RepeatSymbol, true)
				.unwrap()
		);
		assert!(
			is_in_lang_prefix_by_levels(&n, &[vec![1], vec![1]], JumpMode::RepeatSymbol, true)
				.unwrap()
		);
	}

	fn transitions(mut n: Nft, transitions: &[(State, Symbol, State)]) -> Nft {
		for &(source, symbol, target) in transitions {
			n.aut.add_transition(source, symbol, target);
		}
		n
	}

	#[test]
	fn post_closure_options_and_dont_care() {
		// 0 -ε-> 1 -a-> 2 -ε-> 3, 0 -DONT_CARE-> 4, 0 -b-> 5.
		let n = transitions(
			nft(2, &[0; 6], &[0], &[]),
			&[
				(0, EPSILON, 1),
				(1, 'a' as Symbol, 2),
				(2, EPSILON, 3),
				(0, DONT_CARE, 4),
				(0, 'b' as Symbol, 5),
			],
		);
		let a = 'a' as Symbol;
		assert_eq!(n.post(&[0], a, EpsilonClosureOpt::None), vec![4]);
		assert_eq!(n.post(&[0], a, EpsilonClosureOpt::Before), vec![2, 4]);
		assert_eq!(n.post(&[1], a, EpsilonClosureOpt::After), vec![2, 3]);
		// libmata compares the option for equality: BeforeAndAfter closes neither side of a symbol step.
		assert_eq!(n.post(&[0], a, EpsilonClosureOpt::BeforeAndAfter), vec![4]);
		assert_eq!(
			n.post(&[0], EPSILON, EpsilonClosureOpt::BeforeAndAfter),
			vec![0, 1]
		);
		assert_eq!(n.post(&[0], EPSILON, EpsilonClosureOpt::None), vec![1]);
		assert_eq!(n.post(&[0], EPSILON, EpsilonClosureOpt::After), vec![0, 1]);
		// DONT_CARE reads every non-EPSILON transition, and DONT_CARE transitions do not read EPSILON.
		assert_eq!(n.post(&[0], DONT_CARE, EpsilonClosureOpt::None), vec![4, 5]);
		assert_eq!(
			n.post(&[0], 'b' as Symbol, EpsilonClosureOpt::None),
			vec![4, 5]
		);
	}

	#[test]
	fn workspace_posts_and_closures_match_one_off_calls() {
		let n = transitions(
			nft(2, &[0; 6], &[0], &[]),
			&[
				(0, EPSILON, 1),
				(1, 'a' as Symbol, 2),
				(2, EPSILON, 3),
				(3, EPSILON, 1),
				(0, DONT_CARE, 4),
				(0, 'b' as Symbol, 5),
			],
		);
		// One workspace across calls, options and both closures.
		let mut workspace = PostWorkspace::new();
		for states in [&[0][..], &[1], &[0, 2], &[3, 5]] {
			for symbol in ['a' as Symbol, 'b' as Symbol, EPSILON, DONT_CARE] {
				for opt in [
					EpsilonClosureOpt::None,
					EpsilonClosureOpt::Before,
					EpsilonClosureOpt::After,
					EpsilonClosureOpt::BeforeAndAfter,
				] {
					assert_eq!(
						n.post_with_workspace(states, symbol, opt, &mut workspace),
						n.post(states, symbol, opt)
					);
				}
			}
			assert_eq!(
				n.epsilon_closure_with_workspace(states, &[EPSILON], &mut workspace),
				n.epsilon_closure(states, &[EPSILON])
			);
		}
		assert_eq!(n.epsilon_closure(&[2], &[EPSILON]), vec![1, 2, 3]);
		assert_eq!(n.epsilon_closure(&[2], &[]), vec![2]);
	}

	#[test]
	fn level_post_reads_jumps_by_mode() {
		let (a, b) = ('a' as Symbol, 'b' as Symbol);
		let none = EpsilonClosureOpt::None;
		// libmata: a single-symbol post reads EPSILON on the crossed levels of an EPSILON jump.
		let epsilon_jump = transitions(nft(3, &[0, 0], &[0], &[1]), &[(0, EPSILON, 1)]);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			assert_eq!(epsilon_jump.post_at_level(&[0], a, 1, none, mode), vec![]);
			assert_eq!(
				epsilon_jump.post_at_level(&[0], EPSILON, 1, none, mode),
				vec![1]
			);
		}
		// A whole-round jump reads its symbol on level 0, and on level 1 by the jump mode.
		let jump = transitions(nft(3, &[0, 0], &[0], &[1]), &[(0, a, 1)]);
		for mode in [
			JumpMode::RepeatSymbol,
			JumpMode::AppendDontCares,
			JumpMode::NoJump,
		] {
			assert_eq!(jump.post_at_level(&[0], a, 0, none, mode), vec![1]);
			assert_eq!(jump.post_at_level(&[0], b, 0, none, mode), vec![]);
			assert_eq!(jump.post_at_level(&[0], a, 2, none, mode), vec![1]);
			assert_eq!(jump.post_at_level(&[0], DONT_CARE, 1, none, mode), vec![1]);
			assert_eq!(jump.post_at_level(&[0], EPSILON, 1, none, mode), vec![]);
		}
		assert_eq!(
			jump.post_at_level(&[0], b, 1, none, JumpMode::RepeatSymbol),
			vec![]
		);
		assert_eq!(
			jump.post_at_level(&[0], b, 1, none, JumpMode::AppendDontCares),
			vec![1]
		);
		assert_eq!(
			jump.post_at_level(&[0], b, 1, none, JumpMode::NoJump),
			vec![1]
		);
		// One transition per level: only the symbol on the queried level is read.
		let chain = transitions(
			nft(3, &[0, 1, 2, 0], &[0], &[3]),
			&[(0, 'x' as Symbol, 1), (1, b, 2), (2, DONT_CARE, 3)],
		);
		let mode = JumpMode::RepeatSymbol;
		assert_eq!(chain.post_at_level(&[0], b, 1, none, mode), vec![3]);
		assert_eq!(chain.post_at_level(&[0], a, 1, none, mode), vec![]);
		assert_eq!(chain.post_at_level(&[0], a, 2, none, mode), vec![3]);
		assert_eq!(chain.post_at_level(&[0], EPSILON, 2, none, mode), vec![]);
	}

	#[test]
	fn level_post_closes_over_epsilon_rounds() {
		let a = 'a' as Symbol;
		// 0 =ε=> 1 =a=> 2 =ε=> 3, each a whole round over two levels; 1 -a-> 4 -ε-> 5 split by a level-1 state.
		let n = transitions(
			nft(2, &[0, 0, 0, 0, 1, 0], &[0], &[3]),
			&[
				(0, EPSILON, 1),
				(1, a, 2),
				(2, EPSILON, 3),
				(1, a, 4),
				(4, EPSILON, 5),
			],
		);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			assert_eq!(
				n.post_at_level(&[0], a, 0, EpsilonClosureOpt::None, mode),
				vec![]
			);
			assert_eq!(
				n.post_at_level(&[0], a, 0, EpsilonClosureOpt::Before, mode),
				vec![2, 5]
			);
			assert_eq!(
				n.post_at_level(&[1], a, 0, EpsilonClosureOpt::After, mode),
				vec![2, 3, 5]
			);
			assert_eq!(
				n.post_at_level(&[0], a, 0, EpsilonClosureOpt::BeforeAndAfter, mode),
				vec![]
			);
			assert_eq!(
				n.post_at_level(&[0], EPSILON, 0, EpsilonClosureOpt::BeforeAndAfter, mode),
				vec![0, 1]
			);
			// On level 1, 1 =a=> 2 is read as a or DONT_CARE, and 1 -a-> 4 -ε-> 5 as ε: only 5 is reached.
			assert_eq!(
				n.post_at_level(&[1], EPSILON, 1, EpsilonClosureOpt::None, mode),
				vec![5]
			);
		}
		assert_eq!(
			n.post_at_level(&[1], a, 1, EpsilonClosureOpt::None, JumpMode::RepeatSymbol),
			vec![2]
		);
		assert_eq!(
			n.post_at_level(
				&[1],
				'b' as Symbol,
				1,
				EpsilonClosureOpt::None,
				JumpMode::AppendDontCares
			),
			vec![2]
		);
		// The closure on level 1 runs from 2 over its EPSILON round to 3.
		assert_eq!(
			n.post_at_level(&[1], a, 1, EpsilonClosureOpt::After, JumpMode::RepeatSymbol),
			vec![2, 3]
		);
	}

	#[test]
	fn word_for_path_repeats_symbols_by_span() {
		let (a, b, c, d) = ('a' as Symbol, 'b' as Symbol, 'c' as Symbol, 'd' as Symbol);
		// libmata's `mata::nft::get_word_for_path()` test.
		let aut = transitions(
			nft(2, &[0; 5], &[1], &[]),
			&[
				(1, c, 2),
				(2, a, 4),
				(2, c, 1),
				(2, b, 3),
				(3, d, 2),
				(1, a, 2),
			],
		);
		assert_eq!(aut.get_word_for_path(&[]), Some(vec![]));
		assert_eq!(aut.get_word_for_path(&[1]), Some(vec![]));
		assert_eq!(aut.get_word_for_path(&[1, 2, 3]), Some(vec![a, a, b, b]));
		assert_eq!(
			aut.get_word_for_path(&[1, 2, 3, 2, 4]),
			Some(vec![a, a, b, b, d, d, a, a])
		);
		assert_eq!(aut.get_word_for_path(&[1, 2, 3, 1, 2]), None);
		// The last level is not appended a second time.
		let chain = transitions(
			nft(4, &[0, 1, 2, 3], &[0], &[]),
			&[(0, EPSILON, 1), (1, EPSILON, 2), (2, a, 3)],
		);
		assert_eq!(
			chain.get_word_for_path(&[0, 1, 2, 3]),
			Some(vec![EPSILON, EPSILON, a])
		);
		// A jump from level 1 back to level 0 spells one symbol per spanned level.
		let jump = transitions(nft(3, &[0, 1, 0], &[0], &[]), &[(0, c, 1), (1, d, 2)]);
		assert_eq!(jump.get_word_for_path(&[0, 1, 2]), Some(vec![c, d, d]));
	}

	#[test]
	fn words_follow_jumps() {
		// libmata's `mata::nft::Nft::get_words()` "Jumps" section.
		let n = transitions(
			nft(3, &[0, 1, 2, 0, 1, 2, 0], &[0], &[6]),
			&[
				(0, 0, 1),
				(1, EPSILON, 3),
				(1, 1, 2),
				(2, 2, 3),
				(3, 3, 6),
				(3, 0, 4),
				(4, 1, 5),
				(5, 4, 6),
			],
		);
		let expected = BTreeSet::from([
			vec![0, EPSILON, EPSILON, 3, 3, 3],
			vec![0, 1, 2, 3, 3, 3],
			vec![0, EPSILON, EPSILON, 0, 1, 4],
			vec![0, 1, 2, 0, 1, 4],
		]);
		assert_eq!(
			n.get_words(Some(6), JumpMode::RepeatSymbol),
			Ok(expected.clone())
		);
		assert_eq!(
			n.get_words(Some(2), JumpMode::RepeatSymbol),
			Ok(BTreeSet::new())
		);
		assert_eq!(
			n.get_words(Some(3), JumpMode::RepeatSymbol),
			Ok(BTreeSet::from([vec![0, EPSILON, EPSILON, 3, 3, 3]]))
		);
		let lazy: Result<BTreeSet<Word>, _> =
			n.get_words_lazy(None, JumpMode::RepeatSymbol).collect();
		assert_eq!(lazy, Ok(expected));
		assert_eq!(
			n.get_words(None, JumpMode::NoJump),
			Err(UnsupportedJumpMode)
		);
		// Without jumps, NoJump spells as the other modes.
		let flat = transitions(nft(2, &[0, 1, 0], &[0], &[2]), &[(0, 7, 1), (1, 8, 2)]);
		assert_eq!(
			flat.get_words(None, JumpMode::NoJump),
			Ok(BTreeSet::from([vec![7, 8]]))
		);
	}

	#[test]
	fn lazy_words_order_full_and_split_jumps_by_spelled_length() {
		let (a, b, c, d, loop_symbol) = (
			'a' as Symbol,
			'b' as Symbol,
			'c' as Symbol,
			'd' as Symbol,
			'x' as Symbol,
		);
		let aut = transitions(
			nft(4, &[0, 2, 0, 0, 0], &[0], &[3]),
			&[
				(0, b, 3),
				(0, c, 1),
				(1, EPSILON, 3),
				(0, a, 2),
				(2, d, 3),
				(0, loop_symbol, 4),
				(4, loop_symbol, 4),
			],
		);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			let fill = |symbol| {
				if mode == JumpMode::RepeatSymbol {
					symbol
				} else {
					DONT_CARE
				}
			};
			let expected = vec![
				vec![b, fill(b), fill(b), fill(b)],
				vec![c, fill(c), EPSILON, EPSILON],
				vec![a, fill(a), fill(a), fill(a), d, fill(d), fill(d), fill(d)],
			];
			let lazy: Result<Vec<Word>, _> = aut.get_words_lazy(Some(2), mode).collect();
			assert_eq!(lazy, Ok(expected.clone()));
			assert_eq!(
				aut.get_words(Some(2), mode),
				Ok(expected.iter().cloned().collect())
			);
			assert_eq!(
				aut.get_words(Some(1), mode),
				Ok(BTreeSet::from([expected[0].clone()]))
			);
		}
		// The NoJump error comes where the search first expands a jump, as libmata's generator throws there.
		let mut lazy = aut.get_words_lazy(Some(2), JumpMode::NoJump);
		assert_eq!(lazy.next(), Some(Err(UnsupportedJumpMode)));
		assert_eq!(lazy.next(), None);
	}

	#[test]
	fn lazy_words_stay_lazy_on_infinite_languages() {
		let one_level = |num_states| nft(1, &vec![0; num_states], &[], &[]);
		let mut n = transitions(one_level(1), &[(0, 0, 0)]);
		n.aut.initial.insert(0);
		n.aut.final_.insert(0);
		let first: Vec<Word> = n
			.get_words_lazy(None, JumpMode::RepeatSymbol)
			.take(5)
			.map(Result::unwrap)
			.collect();
		assert_eq!(
			first,
			vec![vec![], vec![0], vec![0, 0], vec![0, 0, 0], vec![0, 0, 0, 0]]
		);

		let (a, b, c) = (0, 1, 2);
		// A loop never accepted: the only word comes out and the iterator ends.
		let mut n = transitions(one_level(3), &[(0, b, 2), (1, a, 1)]);
		n.aut.initial.insert(0);
		n.aut.initial.insert(1);
		n.aut.final_.insert(2);
		let words: Result<Vec<Word>, _> = n.get_words_lazy(None, JumpMode::RepeatSymbol).collect();
		assert_eq!(words, Ok(vec![vec![b]]));
		// An infinite branch that can be accepted does not starve the other words.
		n.aut.add_transition(1, c, 2);
		let first: Vec<Word> = n
			.get_words_lazy(None, JumpMode::RepeatSymbol)
			.take(4)
			.map(Result::unwrap)
			.collect();
		assert_eq!(first, vec![vec![b], vec![c], vec![a, c], vec![a, a, c]]);
	}

	#[test]
	fn words_of_a_diamond_chain_split_by_jumps() {
		// libmata's diamond chain: k diamonds spelling "aaa" either as a, jump(a, a) or jump(a, a), a.
		let k = 12;
		let mut levels = vec![0; 3 * k + 1];
		for i in 0..k {
			levels[3 * i + 1] = 1;
			levels[3 * i + 2] = 2;
		}
		let mut n = nft(3, &levels, &[0], &[3 * k as State]);
		let a = 'a' as Symbol;
		for i in 0..k as State {
			n.aut.add_transition(3 * i, a, 3 * i + 1);
			n.aut.add_transition(3 * i + 1, a, 3 * (i + 1));
			n.aut.add_transition(3 * i, a, 3 * i + 2);
			n.aut.add_transition(3 * i + 2, a, 3 * (i + 1));
		}
		let expected = BTreeSet::from([vec![a; 3 * k]]);
		assert_eq!(
			n.get_words(Some(2 * k), JumpMode::RepeatSymbol),
			Ok(expected.clone())
		);
		let lazy: Result<BTreeSet<Word>, _> = n
			.get_words_lazy(Some(2 * k), JumpMode::RepeatSymbol)
			.collect();
		assert_eq!(lazy, Ok(expected));
	}
}
