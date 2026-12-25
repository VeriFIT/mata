//! Composition, emptiness and application of chains of two-tape NFTs (libmata's `src/nft/chain.cc`).
//! Uses a chain-specific pair-arc product, not libmata's general `mata::nft::compose`.

use std::borrow::Cow;
use std::fmt;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use crate::hash::{hash_mix, hash_range};
use crate::nft::{DONT_CARE, InvalidLevels, JumpMode, Nft};
use crate::{EPSILON, SmallStateSet, State, StatePost, Symbol, SymbolPost};

use super::four_russians::determinize_four_russians_with_callback;
use super::minimize::minimize_hopcroft;
use super::nft_determinize::{from_flat_by_distance, minimize};

#[cfg(test)]
mod tests;

/// Why a chain operation rejected its arguments (libmata throws `std::invalid_argument`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChainError {
	/// The chain has no operand.
	Empty,
	/// An operand does not have two tapes.
	NotTwoTapes,
	/// The levels of an operand break libmata's invariants.
	InvalidLevels(InvalidLevels),
	/// An operand has a [`DONT_CARE`] transition.
	DontCare,
	/// The word of [`apply_chain`] contains [`DONT_CARE`].
	DontCareInWord,
}

impl fmt::Display for ChainError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			ChainError::Empty => f.write_str("NFT chain: expected at least one operand"),
			ChainError::NotTwoTapes => f.write_str("NFT chain: expected two tapes"),
			ChainError::InvalidLevels(error) => error.fmt(f),
			ChainError::DontCare => f.write_str("NFT chain: DONT_CARE is not supported"),
			ChainError::DontCareInWord => {
				f.write_str("apply_chain: DONT_CARE is not supported in the input word")
			}
		}
	}
}

impl std::error::Error for ChainError {}

/// Whether to minimize operands and intermediate results before composing them (libmata's `ChainMinimization`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChainMinimization {
	/// Compose without minimizing.
	None,
	/// Try a bounded minimization when the operand or intermediate is small enough. Unless both operands of a
	/// composition are nondeterministic, compose them as they are first, and minimize them only once their
	/// product has more transitions than they have together.
	#[default]
	Auto,
	/// Minimize every operand and intermediate in a chain of at least two operands.
	Always,
}

/// Whether unwinding with no [`DONT_CARE`] replacements changes `nft`: it has a jump or a [`DONT_CARE`]
/// (libmata's `internal::unwinding_changes(nft, {})`).
fn unwinding_changes(nft: &Nft) -> bool {
	nft.contains_jump_transitions()
		|| nft
			.aut
			.delta
			.posts()
			.iter()
			.any(|post| post.find(DONT_CARE).is_some())
}

/// Checks `chain` and returns it with every jump unwound, read as [`JumpMode::RepeatSymbol`]; a copy of every
/// operand once one of them has a jump (libmata's `validate_chain`, without the alphabet checks).
fn validate_chain(chain: &[Nft]) -> Result<Cow<'_, [Nft]>, ChainError> {
	if chain.is_empty() {
		return Err(ChainError::Empty);
	}
	let mut has_jumps = false;
	for nft in chain {
		if nft.levels.num_levels != 2 {
			return Err(ChainError::NotTwoTapes);
		}
		nft.validate_levels("NFT chain")
			.map_err(ChainError::InvalidLevels)?;
		has_jumps = has_jumps || unwinding_changes(nft);
	}
	if !has_jumps {
		return Ok(Cow::Borrowed(chain));
	}
	let mut unwound = Vec::with_capacity(chain.len());
	for nft in chain {
		let operand = if unwinding_changes(nft) {
			nft.unwind_jumps(&[DONT_CARE], JumpMode::RepeatSymbol)
				.map_err(ChainError::InvalidLevels)?
		} else {
			nft.clone()
		};
		// Unwinding keeps DONT_CARE, which the product would read as a literal symbol.
		if unwinding_changes(&operand) {
			return Err(ChainError::DontCare);
		}
		unwound.push(operand);
	}
	Ok(Cow::Owned(unwound))
}

#[inline]
fn has_epsilon(post: &StatePost) -> bool {
	post.last().is_some_and(|edge| edge.symbol == EPSILON)
}

/// Marks a level-1 result state not created yet.
const NO_STATE: State = State::MAX;

/// A state of the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
	lhs: State,
	rhs: State,
	/// Bars a move of the right side alone; see [`Product::expand`].
	lhs_moved_alone: bool,
}

impl Key {
	#[inline]
	fn hash(self) -> u64 {
		hash_mix(
			((u64::from(self.lhs) << 32) | u64::from(self.rhs))
				^ u64::from(self.lhs_moved_alone).rotate_right(1),
		)
	}
}

/// What [`Product::expand`] shares between the moves out of one key.
#[derive(Clone, Copy)]
struct Expansion<'a> {
	key: Key,
	id: State,
	rhs_post: &'a StatePost,
	rhs_epsilon: bool,
}

/// The reachable part of the composition of `lhs` (tape 1, or its only tape for an `IMAGE`) with tape 0 of
/// `rhs`, without the synchronized tape, every result transition pairing a whole round of each side
/// (libmata's `Product<Image>` of `chain.cc`). An `IMAGE` composes a one-tape automaton and yields one.
struct Product<'a, const IMAGE: bool> {
	lhs: &'a Nft,
	rhs: &'a Nft,
	result: Nft,
	ids: HashTable<(Key, State)>,
	work: Vec<(Key, State)>,
	/// The pair arcs emitted so far, and the most allowed before the product is given up.
	arcs: usize,
	max_arcs: usize,
}

impl<'a, const IMAGE: bool> Product<'a, IMAGE> {
	fn new(lhs: &'a Nft, rhs: &'a Nft) -> Self {
		let states = lhs.num_states().max(rhs.num_states());
		let mut result = Nft::new(if IMAGE { 1 } else { 2 });
		// Usually at least the larger operand survives; avoid repeatedly moving the per-state vectors as it grows.
		result.aut.delta.posts_mut().reserve(states);
		result.levels.levels.reserve(states);
		Product {
			lhs,
			rhs,
			result,
			ids: HashTable::new(),
			work: Vec::new(),
			arcs: 0,
			max_arcs: usize::MAX,
		}
	}

	#[inline]
	fn intern(&mut self, key: Key) -> State {
		match self
			.ids
			.entry(key.hash(), |&(k, _)| k == key, |&(k, _)| k.hash())
		{
			Entry::Occupied(entry) => entry.get().1,
			Entry::Vacant(entry) => {
				let id = self.result.add_state();
				entry.insert((key, id));
				self.work.push((key, id));
				id
			}
		}
	}

	/// Adds the result transition reading `input`, then writing `output`, into `target`; one level-1 state
	/// `mid` is shared among all outputs of an input from a key.
	fn emit(&mut self, id: State, mid: &mut State, input: Symbol, output: Symbol, target: State) {
		// Over budget, the product is discarded; `run` stops after this expansion.
		self.arcs += 1;
		if self.arcs > self.max_arcs {
			return;
		}
		if IMAGE {
			self.result.aut.delta.add(id, output, target);
		} else {
			if *mid == NO_STATE {
				*mid = self.result.add_state_with_level(1);
				self.result.aut.delta.add(id, input, *mid);
			}
			self.result.aut.delta.add(*mid, output, target);
		}
	}

	/// The rounds of `rhs` from its level-1 states `rhs_mids`, `lhs` staying.
	fn rhs_rounds(
		&mut self,
		id: State,
		mid: &mut State,
		input: Symbol,
		rhs_mids: &SmallStateSet,
		lhs: State,
	) {
		let rhs = self.rhs;
		for &rhs_mid in rhs_mids {
			for output in rhs.aut.delta.state_post(rhs_mid).iter() {
				for &target in &output.targets {
					let state = self.intern(Key {
						lhs,
						rhs: target,
						lhs_moved_alone: false,
					});
					self.emit(id, mid, input, output.symbol, state);
				}
			}
		}
	}

	/// The moves of `lhs` over `input` whose second half is `outputs`: alone on EPSILON, or matched by `rhs`.
	fn lhs_moves(
		&mut self,
		at: Expansion<'a>,
		mid: &mut State,
		input: Symbol,
		outputs: &'a StatePost,
	) {
		if has_epsilon(outputs) {
			for &lhs in &outputs[outputs.len() - 1].targets {
				let state = self.intern(Key {
					lhs,
					rhs: at.key.rhs,
					lhs_moved_alone: at.rhs_epsilon,
				});
				self.emit(at.id, mid, input, EPSILON, state);
			}
		}
		// Probe the larger sorted post once per distinct label of the smaller. EPSILON never joins two moves.
		let scan_outputs = outputs.len() <= at.rhs_post.len();
		let (scan, probe) = if scan_outputs {
			(outputs, at.rhs_post)
		} else {
			(at.rhs_post, outputs)
		};
		for edge in scan.iter() {
			if edge.symbol == EPSILON {
				break;
			}
			let Some(found) = probe.find(edge.symbol) else {
				continue;
			};
			let (lhs_targets, rhs_mids) = if scan_outputs {
				(&edge.targets, &found.targets)
			} else {
				(&found.targets, &edge.targets)
			};
			for &lhs in lhs_targets {
				self.rhs_rounds(at.id, mid, input, rhs_mids, lhs);
			}
		}
	}

	fn expand(&mut self, key: Key, id: State) {
		let (lhs, rhs) = (self.lhs, self.rhs);
		if lhs.aut.final_.contains(key.lhs) && rhs.aut.final_.contains(key.rhs) {
			self.result.aut.final_.insert(id);
		}
		let rhs_post = rhs.aut.delta.state_post(key.rhs);
		let at = Expansion {
			key,
			id,
			rhs_post,
			rhs_epsilon: has_epsilon(rhs_post),
		};
		let mut epsilon_mid = NO_STATE;
		// Moves of independent sides commute; the right side moves alone first, as OpenFst 1.8.3's
		// AltSequenceComposeFilter. A non-final right side with only EPSILON inputs has to move alone at some
		// point, and nothing to its left can reach it until then; it moves first.
		let rhs_must_move =
			rhs_post.len() == 1 && at.rhs_epsilon && !rhs.aut.final_.contains(key.rhs);
		if !rhs_must_move {
			if IMAGE {
				self.lhs_moves(
					at,
					&mut epsilon_mid,
					EPSILON,
					lhs.aut.delta.state_post(key.lhs),
				);
			} else {
				for edge in lhs.aut.delta.state_post(key.lhs).iter() {
					let mut mid = if edge.symbol == EPSILON {
						epsilon_mid
					} else {
						NO_STATE
					};
					for &lhs_mid in &edge.targets {
						self.lhs_moves(
							at,
							&mut mid,
							edge.symbol,
							lhs.aut.delta.state_post(lhs_mid),
						);
					}
					if edge.symbol == EPSILON {
						epsilon_mid = mid;
					}
				}
			}
		}
		if !key.lhs_moved_alone && at.rhs_epsilon {
			self.rhs_rounds(
				id,
				&mut epsilon_mid,
				EPSILON,
				&rhs_post[rhs_post.len() - 1].targets,
				key.lhs,
			);
		}
	}

	/// Builds the reachable product; false once it has more than `max_arcs` pair arcs.
	fn run(&mut self) -> bool {
		let (lhs, rhs) = (self.lhs, self.rhs);
		for lhs_state in &lhs.aut.initial {
			for rhs_state in &rhs.aut.initial {
				let id = self.intern(Key {
					lhs: lhs_state,
					rhs: rhs_state,
					lhs_moved_alone: false,
				});
				self.result.aut.initial.insert(id);
			}
		}
		while let Some((key, id)) = self.work.pop() {
			self.expand(key, id);
			if self.arcs > self.max_arcs {
				return false;
			}
		}
		true
	}

	/// The untrimmed product.
	fn build(mut self) -> Nft {
		self.run();
		self.result
	}

	/// The untrimmed product if it has at most `max_arcs` pair arcs.
	fn build_within(mut self, max_arcs: usize) -> Option<Nft> {
		self.max_arcs = max_arcs;
		self.run().then_some(self.result)
	}
}

/// A search or a construction went over its budget.
#[derive(Debug)]
struct BudgetExceeded;

/// The work a [`LazyEmptiness`] may do before it gives up.
#[derive(Clone, Copy)]
struct SearchBudget {
	tuples: usize,
	/// Pair arcs taken in all: one move propagates through every operand, so a few tuples can already branch
	/// into exponentially many combinations.
	steps: usize,
}

impl SearchBudget {
	/// For the search over the tuples of a whole chain.
	const WHOLE_CHAIN: Self = SearchBudget {
		tuples: 10_000,
		steps: 4_000_000,
	};
	const UNLIMITED: Self = SearchBudget {
		tuples: usize::MAX,
		steps: usize::MAX,
	};
}

/// Emptiness of the composition of a chain by a depth-first search over tuples of level-0 states that stops at
/// the first accepting tuple (libmata's `LazyEmptiness` of `chain.cc`).
///
/// Useless states only prolong the search, they never change its answer. Most searches end in less time than it
/// takes to find the useful states, so the search looks for them only once it takes long, and skips the others
/// from then on.
struct LazyEmptiness<'c> {
	chain: &'c [&'c Nft],
	/// The useful states of each operand. Empty before the search is pruned, and if every operand is trim.
	useful: Vec<Vec<bool>>,
	budget: SearchBudget,
	steps: usize,
	/// Once the search takes more steps, it finds the useful states if it has not yet, and otherwise gives up.
	step_limit: usize,
	pruned: bool,
	/// Tuples with useless states found before the search was pruned: they do not count towards the budget.
	num_useless_tuples: usize,
	length: usize,
	/// The tuples found so far, `length` states each, numbered by their order.
	tuples: Vec<State>,
	ids: HashTable<usize>,
	work: Vec<usize>,
	current: Vec<State>,
}

impl<'c> LazyEmptiness<'c> {
	fn new(chain: &'c [&'c Nft], budget: SearchBudget) -> Self {
		let num_states: usize = chain.iter().map(|nft| nft.num_states()).sum();
		LazyEmptiness {
			chain,
			useful: Vec::new(),
			budget,
			steps: 0,
			step_limit: budget.steps.min(1_024 + num_states / 16),
			pruned: false,
			num_useless_tuples: 0,
			length: chain.len(),
			tuples: Vec::new(),
			ids: HashTable::new(),
			work: Vec::new(),
			current: vec![0; chain.len()],
		}
	}

	#[inline]
	fn is_useful(&self, index: usize, state: State) -> bool {
		self.useful.is_empty() || self.useful[index][state as usize]
	}

	fn are_useful(&self, states: &[State]) -> bool {
		self.useful
			.iter()
			.zip(states)
			.all(|(useful, &state)| useful[state as usize])
	}

	/// Skips the useless states from now on. The tuples found so far may have some.
	#[cold]
	fn prune(&mut self) {
		self.pruned = true;
		self.step_limit = self.budget.steps;
		let useful: Vec<Vec<bool>> = self
			.chain
			.iter()
			.map(|nft| nft.aut.get_useful_states())
			.collect();
		if useful.iter().flatten().all(|&is_useful| is_useful) {
			return;
		}
		self.useful = useful;
		self.num_useless_tuples = self
			.tuples
			.chunks_exact(self.length)
			.filter(|tuple| !self.are_useful(tuple))
			.count();
	}

	#[inline]
	fn step(&mut self) -> Result<(), BudgetExceeded> {
		self.steps += 1;
		if self.steps > self.step_limit {
			if self.pruned || self.steps > self.budget.steps {
				return Err(BudgetExceeded);
			}
			self.prune();
		}
		Ok(())
	}

	/// Whether the search exceeds its budget with tuple `number`, without the tuples known to be useless.
	fn exceeds_tuples(&self, number: usize) -> bool {
		number + 1 - self.num_useless_tuples > self.budget.tuples
	}

	/// Records the current tuple unless it has useless states; whether every component is final.
	fn visit(&mut self) -> Result<bool, BudgetExceeded> {
		// The move during which the search was pruned may have started in useless states.
		if !self.are_useful(&self.current) {
			return Ok(false);
		}
		let length = self.length;
		let number = self.tuples.len() / length;
		let tuples = &self.tuples;
		let current = &self.current;
		match self.ids.entry(
			hash_range(current),
			|&n| tuples[n * length..(n + 1) * length] == current[..],
			|&n| hash_range(&tuples[n * length..(n + 1) * length]),
		) {
			Entry::Occupied(_) => return Ok(false),
			Entry::Vacant(entry) => {
				entry.insert(number);
			}
		}
		self.tuples.extend_from_slice(&self.current);
		self.work.push(number);
		if self
			.chain
			.iter()
			.zip(&self.current)
			.all(|(nft, &state)| nft.aut.final_.contains(state))
		{
			return Ok(true);
		}
		// Large operands reach this budget before the step limit.
		if self.exceeds_tuples(number) && !self.pruned {
			self.prune();
		}
		if self.exceeds_tuples(number) {
			return Err(BudgetExceeded);
		}
		Ok(false)
	}

	/// Lets operand `index` read `symbol`, written by its left neighbour, and pass its output on.
	fn pass(&mut self, index: usize, symbol: Symbol) -> Result<bool, BudgetExceeded> {
		if index == self.length || symbol == EPSILON {
			return self.visit();
		}
		let chain = self.chain;
		match chain[index]
			.aut
			.delta
			.state_post(self.current[index])
			.find(symbol)
		{
			Some(edge) => self.take(index, edge),
			None => Ok(false),
		}
	}

	/// Takes the pair arcs of operand `index` whose input is `edge`, each passing its output on.
	fn take(&mut self, index: usize, edge: &'c SymbolPost) -> Result<bool, BudgetExceeded> {
		let chain = self.chain;
		let operand = chain[index];
		let source = self.current[index];
		for &mid in &edge.targets {
			if !self.is_useful(index, mid) {
				continue;
			}
			for output in operand.aut.delta.state_post(mid).iter() {
				for &target in &output.targets {
					if !self.is_useful(index, target) {
						continue;
					}
					self.step()?;
					self.current[index] = target;
					if self.pass(index + 1, output.symbol)? {
						return Ok(true);
					}
				}
			}
		}
		self.current[index] = source;
		Ok(false)
	}

	/// The operand from which on moves have to start. One that is not final and reads only [`EPSILON`] has to move
	/// alone at some point, and nothing to its left can reach it until then, so the moves of its left side can
	/// wait.
	fn first_to_move(&self) -> usize {
		(1..self.length)
			.rev()
			.find(|&index| {
				let aut = &self.chain[index].aut;
				let state = self.current[index];
				let post = aut.delta.state_post(state);
				post.len() == 1 && has_epsilon(post) && !aut.final_.contains(state)
			})
			.unwrap_or(0)
	}

	fn expand(&mut self, number: usize) -> Result<bool, BudgetExceeded> {
		let length = self.length;
		self.current
			.copy_from_slice(&self.tuples[number * length..(number + 1) * length]);
		let chain = self.chain;
		let first = self.first_to_move();
		if first == 0 {
			for edge in chain[0].aut.delta.state_post(self.current[0]).iter() {
				if self.take(0, edge)? {
					return Ok(true);
				}
			}
		}
		for (index, operand) in chain.iter().enumerate().skip(first.max(1)) {
			let post = operand.aut.delta.state_post(self.current[index]);
			if has_epsilon(post) && self.take(index, &post[post.len() - 1])? {
				return Ok(true);
			}
		}
		Ok(false)
	}

	/// Visits every combination of initial states, varying the components from `index` on.
	fn visit_initial(&mut self, index: usize) -> Result<bool, BudgetExceeded> {
		if index == self.length {
			return self.visit();
		}
		let chain = self.chain;
		for state in &chain[index].aut.initial {
			if !self.is_useful(index, state) {
				continue;
			}
			self.step()?;
			self.current[index] = state;
			if self.visit_initial(index + 1)? {
				return Ok(true);
			}
		}
		Ok(false)
	}

	fn decide(mut self) -> Result<bool, BudgetExceeded> {
		if self.visit_initial(0)? {
			return Ok(false);
		}
		while let Some(number) = self.work.pop() {
			let tuple = &self.tuples[number * self.length..(number + 1) * self.length];
			if self.are_useful(tuple) && self.expand(number)? {
				return Ok(false);
			}
		}
		Ok(true)
	}
}

/// The minimal automaton of `nft` if its subset construction stays within `budget` macrostates; `None` when its
/// language is empty.
fn minimize_within(nft: &Nft, budget: usize) -> Result<Option<Nft>, BudgetExceeded> {
	let mut flat = nft.aut.clone();
	flat.trim();
	if flat.num_states() == 0 {
		return Ok(None);
	}
	if !flat.is_deterministic() {
		let mut discovered = 0;
		flat = determinize_four_russians_with_callback(&flat, |_, _, _| {
			discovered += 1;
			discovered <= budget
		});
		if discovered > budget {
			return Err(BudgetExceeded);
		}
		flat.trim();
	}
	let minimized = minimize_hopcroft(&flat).expect("a trimmed DFA");
	Ok(Some(from_flat_by_distance(minimized, 2)))
}

#[derive(Default)]
struct Shrinker {
	retry: bool,
	failed_size: usize,
	operand_budget_failed: bool,
}

impl Shrinker {
	fn shrink<'a>(
		&mut self,
		nft: &'a Nft,
		mode: ChainMinimization,
		operand: bool,
	) -> Result<Cow<'a, Nft>, ChainError> {
		match mode {
			ChainMinimization::None => return Ok(Cow::Borrowed(nft)),
			ChainMinimization::Always => {
				return minimize(nft)
					.map(Cow::Owned)
					.map_err(ChainError::InvalidLevels);
			}
			ChainMinimization::Auto => {}
		}
		let size = nft.num_states();
		let cap = if !operand && self.retry {
			100_000
		} else {
			10_000
		};
		if size > cap || (!operand && size < 4 * self.failed_size) {
			return Ok(Cow::Borrowed(nft));
		}
		// A failed 4x construction of an operand makes another one on its sibling a poor bet. Intermediates keep the
		// full budget: their successful deep constructions are what keeps long sequences small.
		let budget = if operand && self.operand_budget_failed {
			size
		} else {
			4 * size
		};
		match minimize_within(nft, budget) {
			Ok(Some(minimized)) => {
				let reduced = minimized.num_states();
				self.retry |= reduced < size;
				if 4 * reduced < 3 * size {
					return Ok(Cow::Owned(minimized));
				}
			}
			Ok(None) => {}
			Err(BudgetExceeded) => self.operand_budget_failed |= operand,
		}
		if !operand {
			self.failed_size = size;
		}
		Ok(Cow::Borrowed(nft))
	}
}

/// The trimmed composition of tape 1 of `lhs` with tape 0 of `rhs`, which have no jumps or [`DONT_CARE`]
/// (libmata's `detail::compose_pair` without alphabets).
#[must_use]
pub fn compose_pair(lhs: &Nft, rhs: &Nft) -> Nft {
	let mut result = Product::<false>::new(lhs, rhs).build();
	result.trim();
	result
}

/// [`compose_pair`], unless its product outgrows the operands: has more pair arcs than both together have
/// transitions (libmata's `compose_pair_within`).
fn compose_pair_within(lhs: &Nft, rhs: &Nft) -> Option<Nft> {
	let max_arcs = lhs.aut.delta.num_transitions() + rhs.aut.delta.num_transitions();
	let mut result = Product::<false>::new(lhs, rhs).build_within(max_arcs)?;
	result.trim();
	Some(result)
}

/// Composes `lhs`, an operand if `lhs_operand`, else the intermediate result, with the operand `rhs` (the `step`
/// of libmata's `compose_chain`).
fn compose_step(
	shrinker: &mut Shrinker,
	minimization: ChainMinimization,
	lhs: &Nft,
	rhs: &Nft,
	lhs_operand: bool,
) -> Result<Nft, ChainError> {
	// A minimal operand pays off only when the product multiplies the branches of the operands, which is likely
	// when both are nondeterministic. Otherwise, compose them as they are first and give up once that outgrows
	// them.
	if minimization == ChainMinimization::Auto
		&& (lhs.is_deterministic() || rhs.is_deterministic())
		&& let Some(result) = compose_pair_within(lhs, rhs)
	{
		return Ok(result);
	}
	let small_lhs = if lhs_operand {
		shrinker.shrink(lhs, minimization, true)?
	} else {
		Cow::Borrowed(lhs)
	};
	let small_rhs = shrinker.shrink(rhs, minimization, true)?;
	Ok(compose_pair(&small_lhs, &small_rhs))
}

/// The composition of tape 1 of each operand with tape 0 of its successor, folded from the left and trimmed
/// after each step, minimizing as [`ChainMinimization::Auto`] says (libmata's `mata::nft::compose_chain`, without
/// alphabets).
///
/// # Errors
///
/// When the chain is empty, or an operand is not a well-formed two-tape NFT or has a [`DONT_CARE`].
pub fn compose_chain(chain: &[Nft]) -> Result<Nft, ChainError> {
	compose_chain_with_minimization(chain, ChainMinimization::Auto)
}

/// [`compose_chain`] minimizing as `minimization` says instead.
/// The final result is trimmed but not minimized.
///
/// # Errors
///
/// Under the same conditions as [`compose_chain`].
pub fn compose_chain_with_minimization(
	chain: &[Nft],
	minimization: ChainMinimization,
) -> Result<Nft, ChainError> {
	let operands = validate_chain(chain)?;
	if operands.len() == 1 {
		let mut result = operands.into_owned().swap_remove(0);
		result.trim();
		return Ok(result);
	}
	let mut shrinker = Shrinker::default();
	let mut result = compose_step(
		&mut shrinker,
		minimization,
		&operands[0],
		&operands[1],
		true,
	)?;
	for nft in &operands[2..] {
		let next = {
			let lhs = shrinker.shrink(&result, minimization, false)?;
			compose_step(&mut shrinker, minimization, &lhs, nft, false)?
		};
		result = next;
	}
	Ok(result)
}

/// Whether the composition of `chain`, which is too large for the search of whole tuples, is empty: composes all
/// operands but the last and searches the last composition instead of building it (libmata's
/// `is_folded_chain_empty`). Both sides are minimized first only when they are nondeterministic operands of
/// `chain`, as in [`compose_chain`]. Otherwise a search as long as the operands usually decides sooner than a
/// minimization, above all of the composed prefix.
fn is_folded_chain_empty(chain: &[Nft]) -> Result<bool, ChainError> {
	let (rhs, init) = chain.split_last().expect("a validated chain");
	let prefix = match init {
		[] => return Ok(rhs.aut.is_lang_empty()),
		[_] => None,
		_ => Some(compose_chain(init)?),
	};
	let lhs = prefix.as_ref().unwrap_or(&init[0]);
	if prefix.is_some() || lhs.is_deterministic() || rhs.is_deterministic() {
		let budget = SearchBudget {
			steps: lhs.aut.delta.num_transitions() + rhs.aut.delta.num_transitions(),
			..SearchBudget::UNLIMITED
		};
		if let Ok(empty) = LazyEmptiness::new(&[lhs, rhs], budget).decide() {
			return Ok(empty);
		}
	}
	let mut shrinker = Shrinker::default();
	let small_lhs = shrinker.shrink(lhs, ChainMinimization::Auto, prefix.is_none())?;
	let small_rhs = shrinker.shrink(rhs, ChainMinimization::Auto, true)?;
	Ok(
		LazyEmptiness::new(&[&small_lhs, &small_rhs], SearchBudget::UNLIMITED)
			.decide()
			.expect("an unlimited budget"),
	)
}

/// Whether the composition of `chain` is empty, by an on-the-fly search over tuples of states of the operands;
/// once over its budget, composes all operands but the last and searches only the last composition (libmata's
/// `mata::nft::is_compose_chain_lang_empty`).
///
/// # Errors
///
/// Under the same conditions as [`compose_chain`].
pub fn is_compose_chain_lang_empty(chain: &[Nft]) -> Result<bool, ChainError> {
	let operands = validate_chain(chain)?;
	let pointers: Vec<&Nft> = operands.iter().collect();
	match LazyEmptiness::new(&pointers, SearchBudget::WHOLE_CHAIN).decide() {
		Ok(empty) => Ok(empty),
		Err(BudgetExceeded) => is_folded_chain_empty(&operands),
	}
}

/// The trimmed one-tape NFT of the outputs of `chain` on `input`, applying the operands one by one to the
/// image so far; [`EPSILON`] in `input` denotes the empty word (libmata's `mata::nft::apply_chain` without
/// alphabets).
///
/// # Errors
///
/// Under the same conditions as [`compose_chain`], or when `input` contains [`DONT_CARE`].
pub fn apply_chain(chain: &[Nft], input: &[Symbol]) -> Result<Nft, ChainError> {
	let operands = validate_chain(chain)?;
	if input.contains(&DONT_CARE) {
		return Err(ChainError::DontCareInWord);
	}
	let mut image = Nft::with_states(1, 1);
	image.aut.initial.insert(0);
	let mut last = 0;
	for &symbol in input {
		if symbol == EPSILON {
			continue;
		}
		let next = image.add_state();
		image.aut.delta.add(last, symbol, next);
		last = next;
	}
	image.aut.final_.insert(last);
	for nft in operands.iter() {
		image = Product::<true>::new(&image, nft).build();
		image.trim();
	}
	Ok(image)
}
