//! Native products of interval NFTs. Pending ordinary-symbol regions become product jumps directly;
//! auxiliary-state bounds and composition products retain the exact widened construction.

use std::collections::HashMap;

use crate::nfaintv::{Interval, IntervalPost, IntervalPostEntry};
use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::nft_product;
use crate::ops::product::PairMap;
use crate::{DONT_CARE, EPSILON, JumpMode, Level, SmallStateSet, State, Symbol};

use super::partition::{AlphabetPartition, JumpClasses};

pub use crate::ops::nft_product::ProductMap;

const ALL_SYMBOLS: Interval = Interval::new(0, EPSILON);

fn is_dont_care(entry: &IntervalPostEntry) -> bool {
	entry.interval.lo == DONT_CARE
}

fn special_entry(post: &IntervalPost, symbol: Symbol) -> Option<&IntervalPostEntry> {
	post.entries()
		.iter()
		.rev()
		.take_while(|entry| entry.interval.lo >= DONT_CARE)
		.find(|entry| entry.interval.lo == symbol)
}

/// The entries overlapping an ordinary-symbol bound.
fn overlapping(post: &IntervalPost, bound: Interval) -> &[IntervalPostEntry] {
	let entries = post.entries();
	let first = entries.partition_point(|entry| entry.interval.hi < bound.lo);
	let last = first + entries[first..].partition_point(|entry| entry.interval.lo <= bound.hi);
	&entries[first..last]
}

fn for_each_overlap(
	lhs: &[IntervalPostEntry],
	rhs: &[IntervalPostEntry],
	bound: Interval,
	mut visit: impl FnMut(Interval, &IntervalPostEntry, &IntervalPostEntry),
) {
	let (mut i, mut j) = (0, 0);
	while let (Some(a), Some(b)) = (lhs.get(i), rhs.get(j)) {
		let lo = a.interval.lo.max(b.interval.lo).max(bound.lo);
		let hi = a.interval.hi.min(b.interval.hi).min(bound.hi);
		if lo <= hi {
			visit(Interval::new(lo, hi), a, b);
		}
		if a.interval.hi < b.interval.hi {
			i += 1;
		} else {
			j += 1;
		}
	}
}

fn clip(entry: &IntervalPostEntry, bound: Interval) -> Interval {
	Interval::new(
		entry.interval.lo.max(bound.lo),
		entry.interval.hi.min(bound.hi),
	)
}

fn round_position(num_levels: usize, level: Level) -> usize {
	if level == 0 {
		num_levels
	} else {
		level as usize
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
	Nothing,
	DontCare,
	Epsilon,
}

#[derive(Clone, Copy)]
struct Pair {
	lhs: State,
	rhs: State,
	pending: Pending,
}

#[derive(Clone, Copy)]
struct Item {
	lo: Symbol,
	hi: Symbol,
	target: State,
}

struct Builder<'a, 'm, F> {
	lhs: &'a NftIntv,
	rhs: &'a NftIntv,
	final_condition: F,
	product_map: Option<&'m mut ProductMap>,
	repeat: bool,
	result: NftIntv,
	plain_states: PairMap<false>,
	dont_care_states: HashMap<(State, State), State>,
	epsilon_states: HashMap<(State, State), State>,
	sinks: Vec<State>,
	pairs: Vec<Pair>,
	worklist: Vec<State>,
	direct_post: IntervalPost,
	targets: Vec<State>,
	items: Vec<Item>,
	pieces: Vec<Item>,
	bounds: Vec<u64>,
}

impl<'a, 'm, F: Fn(State, State) -> bool> Builder<'a, 'm, F> {
	fn new(
		lhs: &'a NftIntv,
		rhs: &'a NftIntv,
		final_condition: F,
		product_map: Option<&'m mut ProductMap>,
		jump_mode: JumpMode,
	) -> Self {
		assert_eq!(
			lhs.levels.num_levels, rhs.levels.num_levels,
			"the operands of a product have the same number of levels"
		);
		Self {
			lhs,
			rhs,
			final_condition,
			product_map,
			repeat: jump_mode != JumpMode::AppendDontCares,
			result: NftIntv::new(lhs.levels.num_levels),
			plain_states: PairMap::new(lhs.num_states(), rhs.num_states()),
			dont_care_states: HashMap::new(),
			epsilon_states: HashMap::new(),
			sinks: vec![State::MAX; lhs.levels.num_levels],
			pairs: Vec::new(),
			worklist: Vec::new(),
			direct_post: IntervalPost::new(),
			targets: Vec::new(),
			items: Vec::new(),
			pieces: Vec::new(),
			bounds: Vec::new(),
		}
	}

	fn run(mut self) -> NftIntv {
		let (lhs, rhs) = (self.lhs, self.rhs);
		for lhs_state in &lhs.initial {
			for rhs_state in &rhs.initial {
				// Initial states keep the default level whatever the levels of their pair.
				let state = self.result.add_state();
				self.pairs.push(Pair {
					lhs: lhs_state,
					rhs: rhs_state,
					pending: Pending::Nothing,
				});
				self.plain_states.insert(lhs_state, rhs_state, state);
				if let Some(map) = self.product_map.as_deref_mut() {
					map.insert((lhs_state, rhs_state), state);
				}
				self.worklist.push(state);
				self.result.initial.insert(state);
				if (self.final_condition)(lhs_state, rhs_state) {
					self.result.final_.insert(state);
				}
			}
		}
		while let Some(source) = self.worklist.pop() {
			let pair = self.pairs[source as usize];
			if pair.pending == Pending::Nothing && self.try_direct_round(pair.lhs, pair.rhs) {
				if !self.direct_post.is_empty() {
					*self.result.delta.mutable_post(source) = std::mem::take(&mut self.direct_post);
				}
				continue;
			}
			if pair.pending == Pending::DontCare {
				self.dont_care_round(pair.lhs, pair.rhs);
			} else if !self.repeat && lhs.levels.get(pair.lhs) != rhs.levels.get(pair.rhs) {
				self.append_round(pair);
			} else if pair.pending == Pending::Epsilon {
				self.epsilon_round(pair.lhs, pair.rhs);
			} else {
				self.plain_round(pair.lhs, pair.rhs);
			}
			self.build_post(source);
		}
		let num_states = self.pairs.len();
		self.result.delta.grow_to(num_states);
		self.result
	}

	fn create(&mut self, lhs: State, rhs: State, pending: Pending, level: Level) -> State {
		let state = self.result.add_state_with_level(level);
		self.pairs.push(Pair { lhs, rhs, pending });
		if let Some(map) = self.product_map.as_deref_mut() {
			map.entry((lhs, rhs)).or_insert(state);
		}
		self.worklist.push(state);
		if (self.final_condition)(lhs, rhs) {
			self.result.final_.insert(state);
		}
		state
	}

	fn product_level(&self, lhs: State, rhs: State) -> Level {
		let lhs_level = self.lhs.levels.get(lhs);
		let rhs_level = self.rhs.levels.get(rhs);
		if self.repeat || lhs_level == 0 || rhs_level == 0 {
			lhs_level.max(rhs_level)
		} else {
			lhs_level.min(rhs_level)
		}
	}

	fn plain_state(&mut self, lhs: State, rhs: State) -> State {
		let existing = self.plain_states.get(lhs, rhs);
		if existing != State::MAX {
			return existing;
		}
		let level = self.product_level(lhs, rhs);
		let state = self.create(lhs, rhs, Pending::Nothing, level);
		self.plain_states.insert(lhs, rhs, state);
		state
	}

	fn pending_state(&mut self, lhs: State, rhs: State, pending: Pending) -> State {
		let key = (lhs, rhs);
		let existing = match pending {
			Pending::DontCare => self.dont_care_states.get(&key),
			Pending::Epsilon => self.epsilon_states.get(&key),
			Pending::Nothing => unreachable!("plain pairs use plain_state"),
		}
		.copied();
		if let Some(state) = existing {
			return state;
		}
		let level = self.product_level(lhs, rhs);
		let state = self.create(lhs, rhs, pending, level);
		match pending {
			Pending::DontCare => self.dont_care_states.insert(key, state),
			Pending::Epsilon => self.epsilon_states.insert(key, state),
			Pending::Nothing => unreachable!(),
		};
		state
	}

	fn sink(&mut self, level: Level) -> State {
		let index = level as usize;
		if self.sinks[index] == State::MAX {
			let state = self.result.add_state_with_level(level);
			self.sinks[index] = state;
			self.pairs.push(Pair {
				lhs: State::MAX,
				rhs: State::MAX,
				pending: Pending::Nothing,
			});
			self.result.final_.insert(state);
		}
		self.sinks[index]
	}

	fn add(&mut self, label: Interval, target: State) {
		self.items.push(Item {
			lo: label.lo,
			hi: label.hi,
			target,
		});
	}

	fn land(
		&mut self,
		lhs_entry: &IntervalPostEntry,
		rhs_entry: &IntervalPostEntry,
		label: Interval,
		lhs_source: State,
		rhs_source: State,
	) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_source_level = lhs.levels.get(lhs_source);
		let rhs_source_level = rhs.levels.get(rhs_source);
		for &lhs_target in &lhs_entry.targets {
			let lhs_level = lhs.levels.get(lhs_target);
			if lhs_level != 0 && lhs_level <= rhs_source_level {
				continue;
			}
			for &rhs_target in &rhs_entry.targets {
				let rhs_level = rhs.levels.get(rhs_target);
				if rhs_level != 0 && rhs_level <= lhs_source_level {
					continue;
				}
				if lhs_level == rhs_level {
					let target = self.plain_state(lhs_target, rhs_target);
					self.add(label, target);
					continue;
				}
				if !self.repeat {
					let target = if label.is_epsilon() {
						self.pending_state(lhs_target, rhs_target, Pending::Epsilon)
					} else {
						self.plain_state(lhs_target, rhs_target)
					};
					self.add(label, target);
					continue;
				}
				let lhs_waits = rhs_level != 0 && (rhs_level < lhs_level || lhs_level == 0);
				let lhs_state = if lhs_waits { lhs_source } else { lhs_target };
				let rhs_state = if lhs_waits { rhs_target } else { rhs_source };
				let waiting_entry = if lhs_waits { lhs_entry } else { rhs_entry };
				if is_dont_care(waiting_entry) {
					let target = self.pending_state(lhs_state, rhs_state, Pending::DontCare);
					self.add(label, target);
				} else if waiting_entry.interval.is_epsilon() {
					let target = self.pending_state(lhs_state, rhs_state, Pending::Epsilon);
					self.add(label, target);
				} else {
					self.region(lhs_state, rhs_state, label);
				}
			}
		}
	}

	/// Explores one pending ordinary-symbol region, intersecting every label along its rounds.
	fn region(&mut self, lhs_state: State, rhs_state: State, symbols: Interval) {
		if (self.final_condition)(lhs_state, rhs_state) {
			let level = self
				.lhs
				.levels
				.get(lhs_state)
				.max(self.rhs.levels.get(rhs_state));
			let sink = self.sink(level);
			self.add(symbols, sink);
		}
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_post = &lhs.delta[lhs_state];
		let rhs_post = &rhs.delta[rhs_state];
		let lhs_entries = overlapping(lhs_post, symbols);
		let rhs_entries = overlapping(rhs_post, symbols);
		for_each_overlap(lhs_entries, rhs_entries, symbols, |label, a, b| {
			self.land(a, b, label, lhs_state, rhs_state);
		});
		// One DONT_CARE side matches the other side's symbol; two DONT_CAREs do not match a pending symbol.
		if let Some(dont_care) = special_entry(lhs_post, DONT_CARE) {
			for entry in rhs_entries {
				self.land(dont_care, entry, clip(entry, symbols), lhs_state, rhs_state);
			}
		}
		if let Some(dont_care) = special_entry(rhs_post, DONT_CARE) {
			for entry in lhs_entries {
				self.land(entry, dont_care, clip(entry, symbols), lhs_state, rhs_state);
			}
		}
	}

	/// Handles rounds without special labels or jumps without collecting and cutting interval items.
	fn try_direct_round(&mut self, lhs_state: State, rhs_state: State) -> bool {
		let (lhs, rhs) = (self.lhs, self.rhs);
		if !self.repeat && lhs.levels.get(lhs_state) != rhs.levels.get(rhs_state) {
			return false;
		}
		let lhs_post = &lhs.delta[lhs_state];
		let rhs_post = &rhs.delta[rhs_state];
		if lhs_post
			.entries()
			.last()
			.is_some_and(|entry| entry.interval.lo >= DONT_CARE)
			|| rhs_post
				.entries()
				.last()
				.is_some_and(|entry| entry.interval.lo >= DONT_CARE)
		{
			return false;
		}
		self.direct_post.clear();
		let mut succeeded = true;
		let repeat = self.repeat;
		for_each_overlap(
			lhs_post.entries(),
			rhs_post.entries(),
			ALL_SYMBOLS,
			|label, a, b| {
				if !succeeded {
					return;
				}
				self.targets.clear();
				for &lhs_target in &a.targets {
					for &rhs_target in &b.targets {
						if repeat && lhs.levels.get(lhs_target) != rhs.levels.get(rhs_target) {
							succeeded = false;
							return;
						}
						let target = self.plain_state(lhs_target, rhs_target);
						self.targets.push(target);
					}
				}
				self.targets.sort_unstable();
				self.targets.dedup();
				self.direct_post
					.append(label, SmallStateSet::from_sorted(&self.targets));
			},
		);
		succeeded
	}

	fn plain_round(&mut self, lhs_state: State, rhs_state: State) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_post = &lhs.delta[lhs_state];
		let rhs_post = &rhs.delta[rhs_state];
		for_each_overlap(
			lhs_post.entries(),
			rhs_post.entries(),
			ALL_SYMBOLS,
			|label, a, b| self.land(a, b, label, lhs_state, rhs_state),
		);
		let spans_round = lhs.levels.get(lhs_state) == 0
			&& rhs.levels.get(rhs_state) == 0
			&& lhs.levels.num_levels > 1;
		if !spans_round {
			if let Some(epsilon) = special_entry(lhs_post, EPSILON) {
				for &target in &epsilon.targets {
					if lhs.levels.get(target) == rhs.levels.get(rhs_state) {
						let target = self.plain_state(target, rhs_state);
						self.add(Interval::singleton(EPSILON), target);
					}
				}
			}
			if let Some(epsilon) = special_entry(rhs_post, EPSILON) {
				for &target in &epsilon.targets {
					if rhs.levels.get(target) == lhs.levels.get(lhs_state) {
						let target = self.plain_state(lhs_state, target);
						self.add(Interval::singleton(EPSILON), target);
					}
				}
			}
		}
		if let Some(dont_care) = special_entry(lhs_post, DONT_CARE) {
			for entry in rhs_post.entries() {
				if !entry.interval.is_epsilon() {
					self.land(dont_care, entry, entry.interval, lhs_state, rhs_state);
				}
			}
		}
		if let Some(dont_care) = special_entry(rhs_post, DONT_CARE) {
			for entry in lhs_post.entries() {
				if !entry.interval.is_epsilon() {
					self.land(entry, dont_care, entry.interval, lhs_state, rhs_state);
				}
			}
		}
	}

	fn dont_care_round(&mut self, lhs_state: State, rhs_state: State) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_post = &lhs.delta[lhs_state];
		let rhs_post = &rhs.delta[rhs_state];
		if lhs.levels.get(lhs_state) < rhs.levels.get(rhs_state) {
			let Some(dont_care) = special_entry(lhs_post, DONT_CARE) else {
				return;
			};
			for entry in rhs_post.entries() {
				if !entry.interval.is_epsilon() {
					self.land(dont_care, entry, entry.interval, lhs_state, rhs_state);
				}
			}
		} else {
			let Some(dont_care) = special_entry(rhs_post, DONT_CARE) else {
				return;
			};
			for entry in lhs_post.entries() {
				if !entry.interval.is_epsilon() {
					self.land(entry, dont_care, entry.interval, lhs_state, rhs_state);
				}
			}
		}
	}

	fn epsilon_round(&mut self, lhs_state: State, rhs_state: State) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_epsilon = special_entry(&lhs.delta[lhs_state], EPSILON);
		let rhs_epsilon = special_entry(&rhs.delta[rhs_state], EPSILON);
		if let (Some(lhs_epsilon), Some(rhs_epsilon)) = (lhs_epsilon, rhs_epsilon) {
			self.land(
				lhs_epsilon,
				rhs_epsilon,
				Interval::singleton(EPSILON),
				lhs_state,
				rhs_state,
			);
		}
	}

	/// Moves the less advanced side alone, matching the waiting side's jump padding.
	fn append_round(&mut self, pair: Pair) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let num_levels = lhs.levels.num_levels;
		let lhs_position = round_position(num_levels, lhs.levels.get(pair.lhs));
		let rhs_position = round_position(num_levels, rhs.levels.get(pair.rhs));
		let lhs_moves = lhs_position < rhs_position;
		let moving = if lhs_moves { lhs } else { rhs };
		let moving_state = if lhs_moves { pair.lhs } else { pair.rhs };
		let post = &moving.delta[moving_state];
		let waiting_position = if lhs_moves {
			rhs_position
		} else {
			lhs_position
		};
		let mut add_entry = |entry: &IntervalPostEntry| {
			for &target in &entry.targets {
				let lhs_target = if lhs_moves { target } else { pair.lhs };
				let rhs_target = if lhs_moves { pair.rhs } else { target };
				let pending = pair.pending == Pending::Epsilon
					&& round_position(num_levels, moving.levels.get(target)) != waiting_position;
				let product_target = if pending {
					self.pending_state(lhs_target, rhs_target, Pending::Epsilon)
				} else {
					self.plain_state(lhs_target, rhs_target)
				};
				self.add(entry.interval, product_target);
			}
		};
		if pair.pending == Pending::Epsilon {
			if let Some(epsilon) = special_entry(post, EPSILON) {
				add_entry(epsilon);
			}
		} else {
			for entry in post.entries() {
				if !entry.interval.is_epsilon() {
					add_entry(entry);
				}
			}
		}
	}

	fn build_post(&mut self, source: State) {
		if self.items.is_empty() {
			return;
		}
		let ordered = self.items.windows(2).all(|pair| {
			let (previous, item) = (pair[0], pair[1]);
			(item.lo == previous.lo && item.hi == previous.hi) || item.lo > previous.hi
		});
		if !ordered {
			self.cut_into_pieces();
		}
		let mut post = IntervalPost::new();
		let mut first = 0;
		while first < self.items.len() {
			let lo = self.items[first].lo;
			let mut end = first + 1;
			while end < self.items.len() && self.items[end].lo == lo {
				end += 1;
			}
			self.items[first..end].sort_unstable_by_key(|item| item.target);
			let mut targets = SmallStateSet::new();
			targets.reserve(end - first);
			for item in &self.items[first..end] {
				if targets.last().is_none_or(|&last| last != item.target) {
					targets.push_back(item.target);
				}
			}
			post.append(Interval::new(lo, self.items[first].hi), targets);
			first = end;
		}
		*self.result.delta.mutable_post(source) = post;
		self.items.clear();
	}

	/// Cuts items at every interval bound, then orders the pieces by their first symbol.
	fn cut_into_pieces(&mut self) {
		self.bounds.clear();
		for item in &self.items {
			self.bounds.push(u64::from(item.lo));
			self.bounds.push(u64::from(item.hi) + 1);
		}
		self.bounds.sort_unstable();
		self.bounds.dedup();
		self.pieces.clear();
		for item in &self.items {
			let mut index = self
				.bounds
				.partition_point(|&bound| bound < u64::from(item.lo));
			while self.bounds[index] <= u64::from(item.hi) {
				self.pieces.push(Item {
					lo: self.bounds[index] as Symbol,
					hi: (self.bounds[index + 1] - 1) as Symbol,
					target: item.target,
				});
				index += 1;
			}
		}
		self.pieces.sort_unstable_by_key(|item| item.lo);
		std::mem::swap(&mut self.items, &mut self.pieces);
	}
}

fn numbered(lhs: &NftIntv, rhs: &NftIntv) -> (AlphabetPartition, crate::Nft, crate::Nft) {
	let partition = AlphabetPartition::new(&[lhs, rhs], &[], JumpClasses::Singletons);
	let lhs_nft = partition.to_nft(lhs);
	let rhs_nft = partition.to_nft(rhs);
	(partition, lhs_nft, rhs_nft)
}

/// Product with final pairs selected by `final_condition`.
#[must_use]
pub fn product(
	lhs: &NftIntv,
	rhs: &NftIntv,
	final_condition: impl Fn(State, State) -> bool,
	product_map: Option<&mut ProductMap>,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> NftIntv {
	if lhs_first_aux_state != State::MAX || rhs_first_aux_state != State::MAX {
		// Auxiliary pairs are skipped per state, not per region: keep the exact widened construction.
		let (partition, lhs, rhs) = numbered(lhs, rhs);
		return partition.from_nft(&nft_product::product(
			&lhs,
			&rhs,
			final_condition,
			product_map,
			jump_mode,
			lhs_first_aux_state,
			rhs_first_aux_state,
		));
	}
	Builder::new(lhs, rhs, final_condition, product_map, jump_mode).run()
}

/// Product intersection with pairs of final states final.
///
/// # Errors
/// When the operands have different level counts or invalid levels.
pub fn intersection(
	lhs: &NftIntv,
	rhs: &NftIntv,
	product_map: Option<&mut ProductMap>,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> Result<NftIntv, InvalidLevels> {
	if lhs.levels.num_levels != rhs.levels.num_levels {
		return Err(InvalidLevels(format!(
			"Cannot intersect NFTs with different numbers of levels: {} != {}.",
			lhs.levels.num_levels, rhs.levels.num_levels
		)));
	}
	if lhs.final_.is_empty()
		|| lhs.initial.is_empty()
		|| rhs.initial.is_empty()
		|| rhs.final_.is_empty()
	{
		return Ok(NftIntv::new(lhs.levels.num_levels));
	}
	let both_final =
		|lhs_state, rhs_state| lhs.final_.contains(lhs_state) && rhs.final_.contains(rhs_state);
	Ok(product(
		lhs,
		rhs,
		both_final,
		product_map,
		jump_mode,
		lhs_first_aux_state,
		rhs_first_aux_state,
	))
}

/// Composition product where `DONT_CARE` also matches `EPSILON`.
#[must_use]
pub fn composition_product(
	lhs: &NftIntv,
	rhs: &NftIntv,
	final_condition: impl Fn(State, State) -> bool,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> NftIntv {
	let (partition, lhs, rhs) = numbered(lhs, rhs);
	partition.from_nft(&nft_product::composition_product(
		&lhs,
		&rhs,
		final_condition,
		jump_mode,
		lhs_first_aux_state,
		rhs_first_aux_state,
	))
}
