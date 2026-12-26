//! The product of NFTs: libmata's `mata::nft::intersection`, `algorithms::product` and
//! `algorithms::composition_product`, all of `src/nft/intersection.cc` (its `product_impl`).

use std::collections::{HashMap, VecDeque};

use hashbrown::HashTable;

use super::product::{NO_VALUE, PairMap};
use crate::hash::hash_mix;
use crate::nft::InvalidLevels;
use crate::{
	DONT_CARE, EPSILON, JumpMode, Level, Nft, SmallStateSet, State, StatePost, Symbol, SymbolPost,
};

/// The product state of each pair of states it was created for (libmata's `ProductMap`).
pub type ProductMap = HashMap<(State, State), State>;

/// libmata's `nft::symbols_match`: [`DONT_CARE`] matches every symbol except [`EPSILON`].
#[must_use]
#[inline]
pub const fn symbols_match(a: Symbol, b: Symbol) -> bool {
	if a == EPSILON || b == EPSILON {
		a == EPSILON && b == EPSILON
	} else {
		a == b || a == DONT_CARE || b == DONT_CARE
	}
}

/// The intersection of `lhs` and `rhs` (libmata's `nft::intersection`): the product with the pairs of final
/// states final. Pairs of two auxiliary states (from `lhs_first_aux_state` and `rhs_first_aux_state` up) get
/// no product state; [`State::MAX`] for none.
///
/// # Errors
///
/// When the operands have different numbers of levels.
pub fn intersection(
	lhs: &Nft,
	rhs: &Nft,
	product_map: Option<&mut ProductMap>,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> Result<Nft, InvalidLevels> {
	if lhs.levels.num_levels != rhs.levels.num_levels {
		return Err(InvalidLevels(format!(
			"Cannot intersect NFTs with different numbers of levels: {} != {}.",
			lhs.levels.num_levels, rhs.levels.num_levels
		)));
	}
	if lhs.aut.final_.is_empty()
		|| lhs.aut.initial.is_empty()
		|| rhs.aut.initial.is_empty()
		|| rhs.aut.final_.is_empty()
	{
		return Ok(Nft::new(lhs.levels.num_levels));
	}
	let both_final = |lhs_state, rhs_state| {
		lhs.aut.final_.contains(lhs_state) && rhs.aut.final_.contains(rhs_state)
	};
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

/// The product of `lhs` and `rhs` with the pairs satisfying `final_condition` final (libmata's
/// `nft::algorithms::product`).
///
/// # Panics
///
/// When the operands have different numbers of levels, or a state has no level.
#[must_use]
pub fn product(
	lhs: &Nft,
	rhs: &Nft,
	final_condition: impl Fn(State, State) -> bool,
	product_map: Option<&mut ProductMap>,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> Nft {
	let flags = Flags {
		dont_care_matches_epsilon: false,
		pending_symbol_restrictions: true,
		pair_one_sided_epsilon: true,
	};
	Builder::new(
		lhs,
		rhs,
		final_condition,
		product_map,
		jump_mode,
		(lhs_first_aux_state, rhs_first_aux_state),
		flags,
	)
	.run()
}

/// The product that composition builds of its synchronized operands (libmata's
/// `nft::algorithms::composition_product`): [`DONT_CARE`] also matches [`EPSILON`], and an operand waits
/// only through explicit loops, not by one-sided [`EPSILON`] moves.
///
/// # Panics
///
/// When the operands have different numbers of levels, or a state has no level.
#[must_use]
pub fn composition_product(
	lhs: &Nft,
	rhs: &Nft,
	final_condition: impl Fn(State, State) -> bool,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
) -> Nft {
	// A side waiting inside a kept jump must continue with the symbol it started.
	let flags = Flags {
		dont_care_matches_epsilon: true,
		pending_symbol_restrictions: true,
		pair_one_sided_epsilon: false,
	};
	Builder::new(
		lhs,
		rhs,
		final_condition,
		None,
		jump_mode,
		(lhs_first_aux_state, rhs_first_aux_state),
		flags,
	)
	.run()
}

/// The switches of `product_impl`.
#[derive(Clone, Copy)]
struct Flags {
	dont_care_matches_epsilon: bool,
	pending_symbol_restrictions: bool,
	pair_one_sided_epsilon: bool,
}

/// A pending product state: its operand pair and the symbol its waiting side continues with.
#[derive(Clone, Copy)]
struct Pending {
	lhs: State,
	rhs: State,
	symbol: Symbol,
}

/// The sorted targets `targets` merged into `set` (libmata's `SmallOrdVector::insert` of a span).
fn insert_sorted(set: &mut SmallStateSet, targets: &[State]) {
	let Some(&first) = targets.first() else {
		return;
	};
	if set.last().is_none_or(|&last| last < first) {
		set.extend_sorted(targets);
	} else {
		let merged = crate::sync_iter::merge(set, targets);
		set.assign_sorted(&merged);
	}
}

/// The state of `product_impl`.
struct Builder<'a, 'm, F> {
	lhs: &'a Nft,
	rhs: &'a Nft,
	final_condition: F,
	product_map: Option<&'m mut ProductMap>,
	jump_mode: JumpMode,
	lhs_first_aux_state: State,
	rhs_first_aux_state: State,
	flags: Flags,
	product: Nft,
	storage: PairMap,
	/// The product states to process, used as a stack.
	worklist: VecDeque<State>,
	/// The targets of the symbol post being built, unsorted and possibly repeated.
	product_targets: Vec<State>,
	/// The pending product states, by product state (libmata's `pending_storage`).
	pending_storage: HashTable<(State, Pending)>,
	/// The pending product state of each (pair, symbol) (libmata's `pending_lookup`).
	pending_lookup: HashTable<(Pending, State)>,
}

/// The hash of a pending (pair, symbol).
#[inline]
fn pending_hash(pending: &Pending) -> u64 {
	hash_mix(
		hash_mix((u64::from(pending.lhs) << 32) | u64::from(pending.rhs))
			.wrapping_add(u64::from(pending.symbol)),
	)
}

impl<'a, 'm, F: Fn(State, State) -> bool> Builder<'a, 'm, F> {
	fn new(
		lhs: &'a Nft,
		rhs: &'a Nft,
		final_condition: F,
		product_map: Option<&'m mut ProductMap>,
		jump_mode: JumpMode,
		(lhs_first_aux_state, rhs_first_aux_state): (State, State),
		flags: Flags,
	) -> Self {
		assert_eq!(
			lhs.levels.num_levels, rhs.levels.num_levels,
			"the operands of a product have the same number of levels"
		);
		Builder {
			lhs,
			rhs,
			final_condition,
			product_map,
			jump_mode,
			lhs_first_aux_state,
			rhs_first_aux_state,
			flags,
			product: Nft::new(lhs.levels.num_levels),
			storage: PairMap::new(lhs.num_states(), rhs.num_states()),
			worklist: VecDeque::new(),
			product_targets: Vec::new(),
			pending_storage: HashTable::new(),
			pending_lookup: HashTable::new(),
		}
	}

	/// The position of `level` in a round, where level 0 ends the round.
	#[inline]
	fn round_position(&self, level: Level) -> usize {
		if level == 0 {
			self.product.levels.num_levels
		} else {
			level as usize
		}
	}

	/// Appends to `product_targets` the product state of `(lhs_target, rhs_target)` with `pending_symbol`,
	/// created if new (libmata's `create_product_state_and_symbol_post`).
	#[inline]
	fn create(&mut self, lhs_target: State, rhs_target: State, pending_symbol: Option<Symbol>) {
		// Two auxiliary states can not create a product state.
		if self.lhs_first_aux_state <= lhs_target && self.rhs_first_aux_state <= rhs_target {
			return;
		}
		let mut product_target = match pending_symbol {
			None => self.storage.get(lhs_target, rhs_target),
			Some(symbol) => {
				let key = Pending {
					lhs: lhs_target,
					rhs: rhs_target,
					symbol,
				};
				self.pending_lookup
					.find(pending_hash(&key), |(stored, _)| {
						stored.lhs == key.lhs
							&& stored.rhs == key.rhs
							&& stored.symbol == key.symbol
					})
					.map_or(NO_VALUE, |&(_, state)| state)
			}
		};

		if product_target == NO_VALUE {
			let lhs_level = self.lhs.levels.get(lhs_target);
			let rhs_level = self.rhs.levels.get(rhs_target);
			let level = if self.jump_mode != JumpMode::AppendDontCares
				|| lhs_level == 0
				|| rhs_level == 0
			{
				lhs_level.max(rhs_level)
			} else {
				lhs_level.min(rhs_level)
			};
			product_target = self.product.add_state_with_level(level);
			assert!(product_target < NO_VALUE, "too many product states");
			match pending_symbol {
				None => self.storage.insert(lhs_target, rhs_target, product_target),
				Some(symbol) => {
					let key = Pending {
						lhs: lhs_target,
						rhs: rhs_target,
						symbol,
					};
					self.pending_storage.insert_unique(
						hash_mix(u64::from(product_target)),
						(product_target, key),
						|&(state, _)| hash_mix(u64::from(state)),
					);
					self.pending_lookup.insert_unique(
						pending_hash(&key),
						(key, product_target),
						|(stored, _)| pending_hash(stored),
					);
				}
			}
			if let Some(map) = self.product_map.as_deref_mut() {
				// The first-created state for a pair wins, plain or pending.
				map.entry((lhs_target, rhs_target))
					.or_insert(product_target);
			}
			self.worklist.push_back(product_target);
			if (self.final_condition)(lhs_target, rhs_target) {
				self.product.aut.final_.insert(product_target);
			}
		}
		self.product_targets.push(product_target);
	}

	/// Sorts and deduplicates `product_targets`; whether any is left.
	#[inline]
	fn finish_targets(&mut self) -> bool {
		self.product_targets.sort_unstable();
		self.product_targets.dedup();
		!self.product_targets.is_empty()
	}

	fn run(mut self) -> Nft {
		let (lhs, rhs) = (self.lhs, self.rhs);
		for lhs_initial in &lhs.aut.initial {
			for rhs_initial in &rhs.aut.initial {
				let product_initial = self.product.add_state();
				self.storage
					.insert(lhs_initial, rhs_initial, product_initial);
				if let Some(map) = self.product_map.as_deref_mut() {
					map.insert((lhs_initial, rhs_initial), product_initial);
				}
				self.worklist.push_back(product_initial);
				self.product.aut.initial.insert(product_initial);
				if (self.final_condition)(lhs_initial, rhs_initial) {
					self.product.aut.final_.insert(product_initial);
				}
			}
		}

		while let Some(product_source) = self.worklist.pop_back() {
			let pending = self
				.pending_storage
				.find(hash_mix(u64::from(product_source)), |&(state, _)| {
					state == product_source
				})
				.map(|&(_, pending)| pending);
			let (lhs_source, rhs_source, pending_symbol) = if let Some(pending) = pending {
				(pending.lhs, pending.rhs, Some(pending.symbol))
			} else {
				let (lhs_source, rhs_source) = self.storage.inverted(product_source);
				(lhs_source, rhs_source, None)
			};
			let lhs_source_level = lhs.levels.get(lhs_source);
			let rhs_source_level = rhs.levels.get(rhs_source);
			let source = Source {
				product: product_source,
				lhs: lhs_source,
				rhs: rhs_source,
				lhs_level: lhs_source_level,
				rhs_level: rhs_source_level,
				pending_symbol,
			};
			if lhs_source_level == rhs_source_level || self.jump_mode != JumpMode::AppendDontCares {
				self.classic_product(&source);
				self.one_sided_epsilon(&source);
				self.process_dont_care(&source, true);
				self.process_dont_care(&source, false);
			} else {
				self.deeper_side_waits(&source);
			}
		}
		self.product
	}

	/// The two-pointer merge of the posts of both sources over their shared symbols.
	fn classic_product(&mut self, source: &Source) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		let lhs_posts: &[SymbolPost] = lhs.aut.delta.state_post(source.lhs);
		let rhs_posts: &[SymbolPost] = rhs.aut.delta.state_post(source.rhs);
		let (mut i, mut j) = (0, 0);
		while i < lhs_posts.len() && j < rhs_posts.len() {
			let lhs_symbol_post = &lhs_posts[i];
			let rhs_symbol_post = &rhs_posts[j];
			if lhs_symbol_post.symbol < rhs_symbol_post.symbol {
				i += 1;
				continue;
			}
			if rhs_symbol_post.symbol < lhs_symbol_post.symbol {
				j += 1;
				continue;
			}
			i += 1;
			j += 1;
			let symbol = lhs_symbol_post.symbol;
			if self.flags.pending_symbol_restrictions
				&& source
					.pending_symbol
					.is_some_and(|pending| symbol != pending)
			{
				// Not the pending symbol: the waiting side cannot take part in this round.
				continue;
			}

			self.product_targets.clear();
			for &lhs_target in &lhs_symbol_post.targets {
				let lhs_target_level = lhs.levels.get(lhs_target);
				for &rhs_target in &rhs_symbol_post.targets {
					let rhs_target_level = rhs.levels.get(rhs_target);
					self.classic_pair(
						source,
						symbol,
						(lhs_target, lhs_target_level),
						(rhs_target, rhs_target_level),
					);
				}
			}
			if !self.finish_targets() {
				continue;
			}
			// The largest symbol so far: the posts are merged in order.
			self.product
				.aut
				.delta
				.mutable_state_post(source.product)
				.push(SymbolPost {
					symbol,
					targets: SmallStateSet::from_sorted(&self.product_targets),
				});
		}
	}

	/// One pair of targets of the classic product.
	#[inline]
	fn classic_pair(
		&mut self,
		source: &Source,
		symbol: Symbol,
		(lhs_target, lhs_target_level): (State, Level),
		(rhs_target, rhs_target_level): (State, Level),
	) {
		// When using RepeatSymbol, we wait in the source state that has a deeper target; forbid transitions
		// that have been already passed.
		if (lhs_target_level != 0 && lhs_target_level <= source.rhs_level)
			|| (rhs_target_level != 0 && rhs_target_level <= source.lhs_level)
		{
			return;
		}
		let same_level = lhs_target_level == rhs_target_level;
		let lhs_target_is_deeper =
			rhs_target_level != 0 && (rhs_target_level < lhs_target_level || lhs_target_level == 0);
		let rhs_target_is_deeper =
			lhs_target_level != 0 && (lhs_target_level < rhs_target_level || rhs_target_level == 0);
		let append = self.jump_mode == JumpMode::AppendDontCares;
		let lhs_state = if append || same_level || rhs_target_is_deeper {
			lhs_target
		} else {
			source.lhs
		};
		let rhs_state = if append || same_level || lhs_target_is_deeper {
			rhs_target
		} else {
			source.rhs
		};

		// The side that waits starts a jump of this symbol: stamp the target with it as pending.
		let mut new_pending = None;
		if append {
			if !same_level && symbol == EPSILON {
				new_pending = Some(EPSILON);
			}
		} else if self.flags.pending_symbol_restrictions {
			let lhs_waits = lhs_state == source.lhs && !(same_level || rhs_target_is_deeper);
			let rhs_waits = rhs_state == source.rhs && !(same_level || lhs_target_is_deeper);
			if lhs_waits != rhs_waits {
				new_pending = Some(symbol);
			}
		}
		self.create(lhs_state, rhs_state, new_pending);
	}

	/// A same-level [`EPSILON`] move of one operand while the other stays.
	fn one_sided_epsilon(&mut self, source: &Source) {
		let spans_round = source.lhs_level == source.rhs_level
			&& source.lhs_level == 0
			&& self.product.levels.num_levels > 1;
		if !self.flags.pair_one_sided_epsilon || source.pending_symbol.is_some() || spans_round {
			return;
		}
		let (lhs, rhs) = (self.lhs, self.rhs);
		for lhs_moves in [true, false] {
			let moving_state_post = if lhs_moves {
				lhs.aut.delta.state_post(source.lhs)
			} else {
				rhs.aut.delta.state_post(source.rhs)
			};
			let staying_state = if lhs_moves { source.rhs } else { source.lhs };
			let Some(epsilon_post) = moving_state_post.find(EPSILON) else {
				continue;
			};
			self.product_targets.clear();
			for &moving_target in &epsilon_post.targets {
				let (lhs_state, rhs_state) = if lhs_moves {
					(moving_target, staying_state)
				} else {
					(staying_state, moving_target)
				};
				// Only a same-level EPSILON target keeps the pair on a synchronized round.
				if lhs.levels.get(lhs_state) != rhs.levels.get(rhs_state) {
					continue;
				}
				self.create(lhs_state, rhs_state, None);
			}
			if !self.finish_targets() {
				continue;
			}
			// The two-sided merge may already have created the EPSILON post: merge into it.
			let product_state_post = self.product.aut.delta.mutable_state_post(source.product);
			match product_state_post.search(EPSILON) {
				Err(_) => product_state_post.push(SymbolPost {
					symbol: EPSILON,
					targets: SmallStateSet::from_sorted(&self.product_targets),
				}),
				Ok(index) => insert_sorted(
					&mut product_state_post[index].targets,
					&self.product_targets,
				),
			}
		}
	}

	/// The moves of the specific side matched with the [`DONT_CARE`] moves of the other (libmata's
	/// `process_dont_care`).
	fn process_dont_care(&mut self, source: &Source, dont_care_on_lhs: bool) {
		let (dont_care_nft, specific_nft) = if dont_care_on_lhs {
			(self.lhs, self.rhs)
		} else {
			(self.rhs, self.lhs)
		};
		let (dont_care_src, specific_src) = if dont_care_on_lhs {
			(source.lhs, source.rhs)
		} else {
			(source.rhs, source.lhs)
		};
		let Some(dont_care_symbol_post) = dont_care_nft
			.aut
			.delta
			.state_post(dont_care_src)
			.find(DONT_CARE)
		else {
			return;
		};
		let dont_care_src_level = dont_care_nft.levels.get(dont_care_src);
		let specific_src_level = specific_nft.levels.get(specific_src);
		for specific_symbol_post in specific_nft.aut.delta.state_post(specific_src).iter() {
			let symbol = specific_symbol_post.symbol;
			// The classic two-pointer merge already handles DONT_CARE with DONT_CARE.
			if symbol == DONT_CARE || (!self.flags.dont_care_matches_epsilon && symbol == EPSILON) {
				continue;
			}
			if self.flags.pending_symbol_restrictions
				&& let Some(pending) = source.pending_symbol
			{
				// A side mid-way through a DONT_CARE jump continues on its DONT_CARE transitions.
				let dont_care_side_resumes_dont_care =
					pending == DONT_CARE && dont_care_src_level < specific_src_level;
				if !dont_care_side_resumes_dont_care && symbol != pending {
					continue;
				}
			}
			self.product_targets.clear();
			for &dont_care_target in &dont_care_symbol_post.targets {
				let dont_care_target_level = dont_care_nft.levels.get(dont_care_target);
				for &specific_target in &specific_symbol_post.targets {
					let specific_target_level = specific_nft.levels.get(specific_target);
					self.dont_care_pair(
						symbol,
						dont_care_on_lhs,
						(
							dont_care_src,
							dont_care_src_level,
							dont_care_target,
							dont_care_target_level,
						),
						(
							specific_src,
							specific_src_level,
							specific_target,
							specific_target_level,
						),
					);
				}
			}
			if !self.finish_targets() {
				continue;
			}
			let product_state_post = self.product.aut.delta.mutable_state_post(source.product);
			add_post(product_state_post, symbol, &self.product_targets);
		}
	}

	/// One pair of a [`DONT_CARE`] target and a specific target.
	#[inline]
	fn dont_care_pair(
		&mut self,
		symbol: Symbol,
		dont_care_on_lhs: bool,
		(dont_care_src, dont_care_src_level, dont_care_target, dont_care_target_level): (
			State,
			Level,
			State,
			Level,
		),
		(specific_src, specific_src_level, specific_target, specific_target_level): (
			State,
			Level,
			State,
			Level,
		),
	) {
		if (dont_care_target_level != 0 && dont_care_target_level <= specific_src_level)
			|| (specific_target_level != 0 && specific_target_level <= dont_care_src_level)
		{
			return;
		}
		let same_level = dont_care_target_level == specific_target_level;
		let dont_care_target_is_deeper = specific_target_level != 0
			&& (specific_target_level < dont_care_target_level || dont_care_target_level == 0);
		let specific_target_is_deeper = dont_care_target_level != 0
			&& (dont_care_target_level < specific_target_level || specific_target_level == 0);
		let append = self.jump_mode == JumpMode::AppendDontCares;
		let dont_care_state = if append || same_level || specific_target_is_deeper {
			dont_care_target
		} else {
			dont_care_src
		};
		let specific_state = if append || same_level || dont_care_target_is_deeper {
			specific_target
		} else {
			specific_src
		};
		let (lhs_target, rhs_target) = if dont_care_on_lhs {
			(dont_care_state, specific_state)
		} else {
			(specific_state, dont_care_state)
		};
		// The waiting side starts or continues a jump of this symbol; a waiting DONT_CARE side is bound to
		// DONT_CARE.
		let mut new_pending = None;
		if append {
			if specific_target_is_deeper && symbol == EPSILON {
				new_pending = Some(EPSILON);
			}
		} else if self.flags.pending_symbol_restrictions {
			if specific_target_is_deeper {
				new_pending = Some(symbol);
			} else if dont_care_target_is_deeper {
				new_pending = Some(DONT_CARE);
			}
		}
		self.create(lhs_target, rhs_target, new_pending);
	}

	/// Under [`JumpMode::AppendDontCares`] with the sources on different levels: the deeper side waits,
	/// reading its padding, while the other moves up to its level.
	fn deeper_side_waits(&mut self, source: &Source) {
		let lhs_moves =
			source.lhs_level != 0 && (source.lhs_level < source.rhs_level || source.rhs_level == 0);
		let (moving, moving_source, waiting_source, waiting_level) = if lhs_moves {
			(self.lhs, source.lhs, source.rhs, source.rhs_level)
		} else {
			(self.rhs, source.rhs, source.lhs, source.lhs_level)
		};
		let waiting_position = self.round_position(waiting_level);
		let padding = source.pending_symbol.unwrap_or(DONT_CARE);
		for symbol_post in moving.aut.delta.state_post(moving_source).iter() {
			let symbol = symbol_post.symbol;
			if !symbols_match(padding, symbol)
				&& !(self.flags.dont_care_matches_epsilon
					&& (padding == DONT_CARE || symbol == DONT_CARE))
			{
				continue;
			}
			self.product_targets.clear();
			for &target in &symbol_post.targets {
				let target_position = self.round_position(moving.levels.get(target));
				let new_pending = if target_position < waiting_position {
					source.pending_symbol
				} else if target_position > waiting_position && symbol == EPSILON {
					Some(EPSILON)
				} else {
					None
				};
				if lhs_moves {
					self.create(target, waiting_source, new_pending);
				} else {
					self.create(waiting_source, target, new_pending);
				}
			}
			if !self.finish_targets() {
				continue;
			}
			let emitted = if symbol == DONT_CARE { padding } else { symbol };
			let post = self.product.aut.delta.mutable_state_post(source.product);
			// A DONT_CARE matched with EPSILON also emits EPSILON, the last symbol in the post.
			match post.last_mut() {
				Some(last) if last.symbol == emitted => {
					insert_sorted(&mut last.targets, &self.product_targets);
				}
				_ => post.push(SymbolPost {
					symbol: emitted,
					targets: SmallStateSet::from_sorted(&self.product_targets),
				}),
			}
		}
	}
}

/// The product state being processed.
struct Source {
	product: State,
	lhs: State,
	rhs: State,
	lhs_level: Level,
	rhs_level: Level,
	pending_symbol: Option<Symbol>,
}

/// Adds the post of `symbol` with the sorted `targets` to `post`, merging it into a post of the same symbol
/// already there.
fn add_post(post: &mut StatePost, symbol: Symbol, targets: &[State]) {
	if post.last().is_none_or(|last| last.symbol < symbol) {
		post.push(SymbolPost {
			symbol,
			targets: SmallStateSet::from_sorted(targets),
		});
		return;
	}
	match post.search(symbol) {
		Err(index) => post.insert(
			index,
			SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(targets),
			},
		),
		Ok(index) => insert_sorted(&mut post[index].targets, targets),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// An NFT with the given levels, initial and final states, and transitions.
	fn nft(
		num_levels: usize,
		levels: &[Level],
		initial: &[State],
		final_: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nft {
		let mut aut = Nft::with_states(levels.len(), num_levels);
		aut.levels.levels = levels.to_vec();
		for &state in initial {
			aut.aut.initial.insert(state);
		}
		for &state in final_ {
			aut.aut.final_.insert(state);
		}
		for &(source, symbol, target) in transitions {
			aut.aut.add_transition(source, symbol, target);
		}
		aut
	}

	#[test]
	fn different_levels_are_rejected() {
		let lhs = Nft::new(2);
		let rhs = Nft::new(3);
		assert!(
			intersection(
				&lhs,
				&rhs,
				None,
				JumpMode::RepeatSymbol,
				State::MAX,
				State::MAX
			)
			.is_err()
		);
	}

	#[test]
	fn intersection_of_identities() {
		// a/a and b/b loops intersected with a/a only.
		let lhs = nft(
			2,
			&[0, 1, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (1, 1, 0), (0, 2, 2), (2, 2, 0)],
		);
		let rhs = nft(2, &[0, 1], &[0], &[0], &[(0, 1, 1), (1, 1, 0)]);
		let mut map = ProductMap::new();
		let product = intersection(
			&lhs,
			&rhs,
			Some(&mut map),
			JumpMode::RepeatSymbol,
			State::MAX,
			State::MAX,
		)
		.unwrap();
		assert_eq!(product.num_states(), 2);
		assert_eq!(product.levels.levels, [0, 1]);
		assert!(product.aut.delta.contains(0, 1, 1));
		assert!(product.aut.delta.contains(1, 1, 0));
		assert_eq!(map.get(&(1, 1)), Some(&1));
	}

	#[test]
	fn jump_waits_with_pending_symbol() {
		// lhs repeats a or b. rhs reads a or b, then a: only a survives the pending-symbol check.
		let lhs = nft(2, &[0], &[0], &[0], &[(0, 1, 0), (0, 2, 0)]);
		let rhs = nft(2, &[0, 1], &[0], &[0], &[(0, 1, 1), (0, 2, 1), (1, 1, 0)]);
		let product = intersection(
			&lhs,
			&rhs,
			None,
			JumpMode::RepeatSymbol,
			State::MAX,
			State::MAX,
		)
		.unwrap();
		// (0, 1) has separate states for pending a and pending b; b has no matching continuation.
		assert_eq!(product.levels.levels, [0, 1, 1]);
		assert!(product.aut.delta.contains(0, 1, 1));
		assert!(product.aut.delta.contains(0, 2, 2));
		assert!(product.aut.delta.contains(1, 1, 0));
		assert!(product.aut.delta.state_post(2).is_empty());
	}

	#[test]
	fn dont_care_matches_a_symbol() {
		let lhs = nft(2, &[0, 1], &[0], &[0], &[(0, DONT_CARE, 1), (1, 2, 0)]);
		let rhs = nft(2, &[0, 1], &[0], &[0], &[(0, 1, 1), (1, 2, 0)]);
		let product = intersection(
			&lhs,
			&rhs,
			None,
			JumpMode::RepeatSymbol,
			State::MAX,
			State::MAX,
		)
		.unwrap();
		assert!(product.aut.delta.contains(0, 1, 1));
		assert!(product.aut.delta.contains(1, 2, 0));
	}

	#[test]
	fn composition_matches_padding_and_excludes_two_auxiliary_states() {
		let lhs = nft(2, &[0, 1], &[0], &[0], &[(0, DONT_CARE, 1), (1, 1, 0)]);
		let rhs = nft(2, &[0, 1], &[0], &[0], &[(0, EPSILON, 1), (1, 1, 0)]);
		let intersection = intersection(
			&lhs,
			&rhs,
			None,
			JumpMode::RepeatSymbol,
			State::MAX,
			State::MAX,
		)
		.unwrap();
		assert!(intersection.aut.delta.is_empty());
		let both_final = |l, r| lhs.aut.final_.contains(l) && rhs.aut.final_.contains(r);
		let composed = composition_product(&lhs, &rhs, both_final, JumpMode::RepeatSymbol, 1, 2);
		assert!(composed.aut.delta.contains(0, EPSILON, 1));
		assert!(composed.aut.delta.contains(1, 1, 0));
		let excluded = composition_product(&lhs, &rhs, both_final, JumpMode::RepeatSymbol, 1, 1);
		assert!(excluded.aut.delta.is_empty());
	}
}
