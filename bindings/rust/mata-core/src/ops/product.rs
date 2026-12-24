//! The product construction: libmata's `mata::nfa::intersection`, `mata::nfa::product`,
//! `algorithms::product` (`internal::product` with its DFA kernel `dfa_product`) and `is_intersection_empty`,
//! all of `src/nfa/product.cc` and `src/nfa/operations.cc`.

use std::fmt;

use hashbrown::HashTable;
use hashbrown::hash_table::Entry;

use crate::hash::hash_mix;
use crate::{EPSILON, Nfa, SmallStateSet, State, StatePost, Symbol, SymbolPost};

/// Which product states are final (libmata's `ProductFinalStateCondition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductFinalStateCondition {
	/// Final in both automata: the intersection.
	And,
	/// Final in at least one automaton.
	Or,
}

/// The intersection of `lhs` and `rhs`, as libmata's `mata::nfa::intersection` with the default `EPSILON`
/// as the first epsilon and no product map.
#[must_use]
pub fn intersection(lhs: &Nfa, rhs: &Nfa) -> Nfa {
	product(lhs, rhs, ProductFinalStateCondition::And, EPSILON)
}

/// The product of `lhs` and `rhs` with final states by `final_condition`, as libmata's `mata::nfa::product`.
///
/// Symbols from `first_epsilon` up are epsilons: each moves one operand only.
#[must_use]
pub fn product(
	lhs: &Nfa,
	rhs: &Nfa,
	final_condition: ProductFinalStateCondition,
	first_epsilon: Symbol,
) -> Nfa {
	match final_condition {
		ProductFinalStateCondition::Or => {
			if lhs.initial.is_empty() || lhs.final_.is_empty() {
				return rhs.clone();
			}
			if rhs.initial.is_empty() || rhs.final_.is_empty() {
				return lhs.clone();
			}
			product_by(
				lhs,
				rhs,
				|l, r| lhs.final_.contains(l) || rhs.final_.contains(r),
				Some(first_epsilon),
			)
		}
		ProductFinalStateCondition::And => {
			if lhs.initial.is_empty()
				|| lhs.final_.is_empty()
				|| rhs.initial.is_empty()
				|| rhs.final_.is_empty()
			{
				return Nfa::new();
			}
			product_by(
				lhs,
				rhs,
				|l, r| lhs.final_.contains(l) && rhs.final_.contains(r),
				Some(first_epsilon),
			)
		}
	}
}

/// The product of `lhs` and `rhs` whose state of the pair `(l, r)` is final when `final_condition(l, r)`
/// holds, as libmata's `internal::product`.
///
/// With `first_epsilon`, symbols from it up are epsilons: each moves one operand only. Without it, every
/// symbol is synchronized. Product states are numbered in the order they are found.
#[must_use]
pub fn product_by(
	lhs: &Nfa,
	rhs: &Nfa,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> Nfa {
	product_by_impl(lhs, rhs, final_condition, first_epsilon).0
}

/// Correspondence between reachable operand pairs and their product states.
pub struct ProductStateMap {
	map: PairMap,
	lhs_states: usize,
	rhs_states: usize,
}

impl fmt::Debug for ProductStateMap {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("ProductStateMap")
			.field("operand_pairs", &self.map.inverted)
			.finish_non_exhaustive()
	}
}

impl ProductStateMap {
	/// The product state of an operand pair, if the construction reached it.
	#[must_use]
	pub fn product_state(&self, lhs: State, rhs: State) -> Option<State> {
		if lhs as usize >= self.lhs_states || rhs as usize >= self.rhs_states {
			return None;
		}
		let state = self.map.get(lhs, rhs);
		(state != NO_VALUE).then_some(state)
	}

	/// Operand pairs indexed by their product state.
	#[must_use]
	pub fn operand_pairs(&self) -> &[(State, State)] {
		&self.map.inverted
	}
}

/// [`product_by`] together with its reachable operand pairs.
#[must_use]
pub fn product_by_with_state_map(
	lhs: &Nfa,
	rhs: &Nfa,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> (Nfa, ProductStateMap) {
	let (result, map) = product_by_impl(lhs, rhs, final_condition, first_epsilon);
	(
		result,
		ProductStateMap {
			map,
			lhs_states: lhs.num_states(),
			rhs_states: rhs.num_states(),
		},
	)
}

/// The product and its pair map, used to translate a counterexample path back to the left operand.
pub(crate) fn product_by_impl(
	lhs: &Nfa,
	rhs: &Nfa,
	final_condition: impl Fn(State, State) -> bool,
	first_epsilon: Option<Symbol>,
) -> (Nfa, PairMap) {
	if is_deterministic_epsilon_free(lhs, first_epsilon)
		&& is_deterministic_epsilon_free(rhs, first_epsilon)
	{
		return dfa_product_with_map(lhs, rhs, final_condition);
	}

	let mut builder = Builder {
		product: Nfa::new(),
		storage: PairMap::new(lhs.num_states(), rhs.num_states()),
		worklist: Vec::new(),
		final_condition,
	};
	// The product states of one symbol post, sorted once complete.
	let mut targets: Vec<State> = Vec::new();

	for lhs_initial in &lhs.initial {
		for rhs_initial in &rhs.initial {
			let product_initial = builder.product.add_state();
			builder
				.storage
				.insert(lhs_initial, rhs_initial, product_initial);
			builder.worklist.push(product_initial);
			builder.product.initial.insert(product_initial);
			if (builder.final_condition)(lhs_initial, rhs_initial) {
				builder.product.final_.insert(product_initial);
			}
		}
	}

	while let Some(product_source) = builder.worklist.pop() {
		let (lhs_source, rhs_source) = builder.storage.inverted(product_source);
		let lhs_state_post = lhs.delta.state_post(lhs_source);
		let rhs_state_post = rhs.delta.state_post(rhs_source);
		let lhs_symbols_end = first_epsilon.map_or(lhs_state_post.len(), |e| {
			first_epsilon_index(lhs_state_post, e)
		});
		let rhs_symbols_end = first_epsilon.map_or(rhs_state_post.len(), |e| {
			first_epsilon_index(rhs_state_post, e)
		});

		// Shared symbols: a two-pointer merge over both sorted state posts.
		let (mut i, mut j) = (0, 0);
		while i < lhs_symbols_end && j < rhs_symbols_end {
			let lhs_symbol_post = &lhs_state_post[i];
			let rhs_symbol_post = &rhs_state_post[j];
			if lhs_symbol_post.symbol < rhs_symbol_post.symbol {
				i += 1;
				continue;
			}
			if rhs_symbol_post.symbol < lhs_symbol_post.symbol {
				j += 1;
				continue;
			}
			targets.clear();
			targets.reserve(lhs_symbol_post.targets.len() * rhs_symbol_post.targets.len());
			for &lhs_target in &lhs_symbol_post.targets {
				for &rhs_target in &rhs_symbol_post.targets {
					targets.push(builder.target(lhs_target, rhs_target));
				}
			}
			// Distinct pairs, hence distinct product states: sorting alone restores the set invariant.
			targets.sort_unstable();
			// The symbols arrive ascending, so a push keeps the state post sorted.
			builder
				.product
				.delta
				.mutable_state_post(product_source)
				.push(SymbolPost {
					symbol: lhs_symbol_post.symbol,
					targets: SmallStateSet::from_sorted(&targets),
				});
			i += 1;
			j += 1;
		}

		// Epsilon moves of the lhs side.
		for lhs_epsilon_post in &lhs_state_post[lhs_symbols_end..] {
			targets.clear();
			targets.reserve(lhs_epsilon_post.targets.len());
			for &lhs_target in &lhs_epsilon_post.targets {
				targets.push(builder.target(lhs_target, rhs_source));
			}
			targets.sort_unstable();
			add_epsilon_post(
				builder.product.delta.mutable_state_post(product_source),
				lhs_epsilon_post.symbol,
				&targets,
			);
		}

		// Epsilon moves of the rhs side.
		for rhs_epsilon_post in &rhs_state_post[rhs_symbols_end..] {
			targets.clear();
			targets.reserve(rhs_epsilon_post.targets.len());
			for &rhs_target in &rhs_epsilon_post.targets {
				targets.push(builder.target(lhs_source, rhs_target));
			}
			targets.sort_unstable();
			add_epsilon_post(
				builder.product.delta.mutable_state_post(product_source),
				rhs_epsilon_post.symbol,
				&targets,
			);
		}
	}
	(builder.product, builder.storage)
}

/// Whether the languages of `lhs` and `rhs` are disjoint, as libmata's `is_intersection_empty` without a
/// witness.
///
/// Symbols from `first_epsilon` up are epsilons: each moves one operand only.
#[must_use]
pub fn is_intersection_empty(lhs: &Nfa, rhs: &Nfa, first_epsilon: Symbol) -> bool {
	intersection_accepting_pair(lhs, rhs, first_epsilon, |_, _| {}).is_none()
}

/// A word accepted by both operands, or `None` when their languages are disjoint.
/// Symbols from `first_epsilon` up move one operand only and are omitted from the word.
#[must_use]
pub fn intersection_witness(lhs: &Nfa, rhs: &Nfa, first_epsilon: Symbol) -> Option<crate::Word> {
	let mut predecessors = HashTable::new();
	let accepted = intersection_accepting_pair(lhs, rhs, first_epsilon, |pair, edge| {
		if let Some(edge) = edge {
			predecessors.insert_unique(hash_mix(pair), (pair, edge), |&(key, _)| hash_mix(key));
		}
	})?;
	let mut word = Vec::new();
	let mut at = accepted;
	while let Some(&(_, (parent, symbol))) = predecessors.find(hash_mix(at), |&(key, _)| key == at)
	{
		if symbol < first_epsilon {
			word.push(symbol);
		}
		at = parent;
	}
	word.reverse();
	Some(word)
}

fn intersection_accepting_pair(
	lhs: &Nfa,
	rhs: &Nfa,
	first_epsilon: Symbol,
	mut discover: impl FnMut(u64, Option<(u64, Symbol)>),
) -> Option<u64> {
	let mut search = PairSearch {
		lhs,
		rhs,
		visited: HashTable::new(),
		worklist: Vec::new(),
	};

	for lhs_initial in &lhs.initial {
		for rhs_initial in &rhs.initial {
			if let Some(accepting) = search.visit(lhs_initial, rhs_initial, None, &mut discover) {
				return Some(accepting);
			}
		}
	}

	while let Some((lhs_source, rhs_source)) = search.worklist.pop() {
		let source = pack(lhs_source, rhs_source);
		let lhs_state_post = lhs.delta.state_post(lhs_source);
		let rhs_state_post = rhs.delta.state_post(rhs_source);
		// Epsilons sort after all normal symbols and move one side only.
		let lhs_epsilon_begin = first_epsilon_index(lhs_state_post, first_epsilon);
		let rhs_epsilon_begin = first_epsilon_index(rhs_state_post, first_epsilon);

		let (mut i, mut j) = (0, 0);
		while i < lhs_epsilon_begin && j < rhs_epsilon_begin {
			let lhs_symbol_post = &lhs_state_post[i];
			let rhs_symbol_post = &rhs_state_post[j];
			if lhs_symbol_post.symbol < rhs_symbol_post.symbol {
				i += 1;
				continue;
			}
			if rhs_symbol_post.symbol < lhs_symbol_post.symbol {
				j += 1;
				continue;
			}
			for &lhs_target in &lhs_symbol_post.targets {
				for &rhs_target in &rhs_symbol_post.targets {
					if let Some(accepting) = search.visit(
						lhs_target,
						rhs_target,
						Some((source, lhs_symbol_post.symbol)),
						&mut discover,
					) {
						return Some(accepting);
					}
				}
			}
			i += 1;
			j += 1;
		}

		for lhs_epsilon_post in &lhs_state_post[lhs_epsilon_begin..] {
			for &lhs_target in &lhs_epsilon_post.targets {
				if let Some(accepting) = search.visit(
					lhs_target,
					rhs_source,
					Some((source, lhs_epsilon_post.symbol)),
					&mut discover,
				) {
					return Some(accepting);
				}
			}
		}

		for rhs_epsilon_post in &rhs_state_post[rhs_epsilon_begin..] {
			for &rhs_target in &rhs_epsilon_post.targets {
				if let Some(accepting) = search.visit(
					lhs_source,
					rhs_target,
					Some((source, rhs_epsilon_post.symbol)),
					&mut discover,
				) {
					return Some(accepting);
				}
			}
		}
	}
	None
}

/// The pair search of [`is_intersection_empty`].
struct PairSearch<'a> {
	lhs: &'a Nfa,
	rhs: &'a Nfa,
	/// The visited pairs, packed into 64 bits.
	visited: HashTable<u64>,
	worklist: Vec<(State, State)>,
}

impl PairSearch<'_> {
	/// Visits a pair and returns its key when it is new and final in both automata.
	#[inline]
	fn visit(
		&mut self,
		lhs_state: State,
		rhs_state: State,
		edge: Option<(u64, Symbol)>,
		discover: &mut impl FnMut(u64, Option<(u64, Symbol)>),
	) -> Option<u64> {
		let key = pack(lhs_state, rhs_state);
		match self
			.visited
			.entry(hash_mix(key), |&k| k == key, |&k| hash_mix(k))
		{
			Entry::Occupied(_) => return None,
			Entry::Vacant(vacant) => {
				vacant.insert(key);
			}
		}
		discover(key, edge);
		if self.lhs.final_.contains(lhs_state) && self.rhs.final_.contains(rhs_state) {
			return Some(key);
		}
		self.worklist.push((lhs_state, rhs_state));
		None
	}
}

/// The pair `(first, second)` packed into 64 bits, as libmata's `PairHash` packs it.
#[inline]
fn pack(first: State, second: State) -> u64 {
	(u64::from(first) << 32) | u64::from(second)
}

/// The index of the first symbol post of `post` at or above `first_epsilon`, found scanning back from the
/// end as libmata's `StatePost::first_epsilon_it`.
#[inline]
fn first_epsilon_index(post: &StatePost, first_epsilon: Symbol) -> usize {
	let mut index = post.len();
	while index > 0 && post[index - 1].symbol >= first_epsilon {
		index -= 1;
	}
	index
}

/// Whether `aut` runs in the DFA kernel: one initial state, one target per symbol post and, with
/// `first_epsilon`, no symbol post at or above it.
fn is_deterministic_epsilon_free(aut: &Nfa, first_epsilon: Option<Symbol>) -> bool {
	aut.initial.len() == 1
		&& aut.delta.posts().iter().all(|post| {
			post.iter().all(|symbol_post| {
				symbol_post.targets.len() == 1
					&& first_epsilon.is_none_or(|e| symbol_post.symbol < e)
			})
		})
}

/// The product of two deterministic automata without epsilons (libmata's `dfa_product`): one product
/// transition per shared symbol, states numbered as in the generic construction.
fn dfa_product_with_map(
	lhs: &Nfa,
	rhs: &Nfa,
	final_condition: impl Fn(State, State) -> bool,
) -> (Nfa, PairMap) {
	let mut product = Nfa::new();
	let mut storage = PairMap::new(lhs.num_states(), rhs.num_states());
	let mut worklist: Vec<State> = Vec::new();

	let lhs_initial = lhs.initial.as_slice()[0];
	let rhs_initial = rhs.initial.as_slice()[0];
	let product_initial = product.add_state();
	storage.insert(lhs_initial, rhs_initial, product_initial);
	worklist.push(product_initial);
	product.initial.insert(product_initial);
	if final_condition(lhs_initial, rhs_initial) {
		product.final_.insert(product_initial);
	}

	while let Some(product_source) = worklist.pop() {
		let (lhs_source, rhs_source) = storage.inverted(product_source);
		let lhs_state_post = lhs.delta.state_post(lhs_source);
		let rhs_state_post = rhs.delta.state_post(rhs_source);

		let mut product_state_post = StatePost(Vec::with_capacity(
			lhs_state_post.len().min(rhs_state_post.len()),
		));
		let (mut i, mut j) = (0, 0);
		while i < lhs_state_post.len() && j < rhs_state_post.len() {
			let lhs_symbol_post = &lhs_state_post[i];
			let rhs_symbol_post = &rhs_state_post[j];
			if lhs_symbol_post.symbol < rhs_symbol_post.symbol {
				i += 1;
				continue;
			}
			if rhs_symbol_post.symbol < lhs_symbol_post.symbol {
				j += 1;
				continue;
			}
			let lhs_target = lhs_symbol_post.targets[0];
			let rhs_target = rhs_symbol_post.targets[0];
			let mut product_target = storage.get(lhs_target, rhs_target);
			if product_target == NO_VALUE {
				product_target = product.add_state();
				storage.insert(lhs_target, rhs_target, product_target);
				worklist.push(product_target);
				if final_condition(lhs_target, rhs_target) {
					product.final_.insert(product_target);
				}
			}
			product_state_post.push(SymbolPost::single(lhs_symbol_post.symbol, product_target));
			i += 1;
			j += 1;
		}
		*product.delta.mutable_state_post(product_source) = product_state_post;
	}
	(product, storage)
}

/// The state of the generic product construction that creates product states.
struct Builder<F> {
	product: Nfa,
	storage: PairMap,
	/// The product states to process, used as a stack.
	worklist: Vec<State>,
	final_condition: F,
}

impl<F: Fn(State, State) -> bool> Builder<F> {
	/// The product state of `(lhs_target, rhs_target)`, created if new.
	#[inline]
	fn target(&mut self, lhs_target: State, rhs_target: State) -> State {
		let mut product_target = self.storage.get(lhs_target, rhs_target);
		if product_target == NO_VALUE {
			product_target = self.product.add_state();
			self.storage.insert(lhs_target, rhs_target, product_target);
			self.worklist.push(product_target);
			if (self.final_condition)(lhs_target, rhs_target) {
				self.product.final_.insert(product_target);
			}
		}
		product_target
	}
}

/// Adds the epsilon post of `symbol` with the sorted `targets` to `product_state_post`, merging it into a
/// post of the same symbol already there (both operands can have it).
fn add_epsilon_post(product_state_post: &mut StatePost, symbol: Symbol, targets: &[State]) {
	if targets.is_empty() {
		return;
	}
	if product_state_post
		.last()
		.is_none_or(|last| symbol > last.symbol)
	{
		product_state_post.push(SymbolPost {
			symbol,
			targets: SmallStateSet::from_sorted(targets),
		});
		return;
	}
	match product_state_post.search(symbol) {
		Err(index) => product_state_post.insert(
			index,
			SymbolPost {
				symbol,
				targets: SmallStateSet::from_sorted(targets),
			},
		),
		Ok(index) => {
			let existing = &mut product_state_post[index].targets;
			for &target in targets {
				existing.insert(target);
			}
		}
	}
}

/// What [`PairMap::get`] returns for a pair without a value.
pub(crate) const NO_VALUE: State = State::MAX;

/// The largest matrix [`PairMap`] allocates, in bytes (libmata's `MaxMatrixBytes`).
const MAX_MATRIX_BYTES: usize = 200_000_000;

/// The size of libmata's `SparseRow`: a pointer and two 32-bit counters.
const SPARSE_ROW_BYTES: usize = 16;

/// The initial capacity of a sparse row, a power of two.
const MIN_SPARSE_ROW_CAPACITY: usize = 4;

/// libmata's `utils::TwoDimensionalMap<State>`: the product states of pairs of states and, if `TRACK_INVERTED`,
/// the pairs of the product states.
pub(crate) struct PairMap<const TRACK_INVERTED: bool = true> {
	storage: Storage,
	/// The pair of each product state, indexed by the product state; empty unless `TRACK_INVERTED`.
	inverted: Vec<(State, State)>,
}

/// Where a [`PairMap`] keeps its pairs, chosen by the dimensions as libmata chooses.
enum Storage {
	/// Rows allocated on first use, of `second_dim_size` cells holding the value plus one (zero: none).
	Matrix {
		rows: Vec<Option<Box<[State]>>>,
		second_dim_size: usize,
	},
	/// A small open-addressing table of the second keys per first key.
	SparseRows(Vec<SparseRow>),
	/// One table of all pairs, packed into 64 bits.
	Hash(HashTable<(u64, State)>),
}

/// A slot of a sparse row: a second key, [`NO_VALUE`] when empty, and its value.
#[derive(Clone, Copy)]
struct SparseSlot {
	key: State,
	value: State,
}

/// libmata's `SparseRow`: linear probing with Fibonacci hashing, load factor at most 1/2.
#[derive(Default)]
struct SparseRow {
	/// A power of two of slots, or none before the first insertion.
	slots: Vec<SparseSlot>,
	size: usize,
	/// 64 minus log2 of the number of slots.
	shift: u32,
}

impl SparseRow {
	/// The slot holding `key`, or the empty slot where it would be inserted.
	#[inline]
	fn find(&self, key: State) -> usize {
		const MULTIPLIER: u64 = 0x9e37_79b9_7f4a_7c15;
		let mask = self.slots.len() - 1;
		let mut index = (u64::from(key).wrapping_mul(MULTIPLIER) >> self.shift) as usize;
		while self.slots[index].key != key && self.slots[index].key != NO_VALUE {
			index = (index + 1) & mask;
		}
		index
	}

	fn empty_slots(capacity: usize) -> Vec<SparseSlot> {
		vec![
			SparseSlot {
				key: NO_VALUE,
				value: 0
			};
			capacity
		]
	}

	/// The slot of `key`, added without a value if the row does not have it, and whether it was added.
	fn claim(&mut self, key: State) -> (&mut SparseSlot, bool) {
		if self.slots.is_empty() {
			self.slots = Self::empty_slots(MIN_SPARSE_ROW_CAPACITY);
			self.shift = 64 - MIN_SPARSE_ROW_CAPACITY.trailing_zeros();
		}
		let mut index = self.find(key);
		if self.slots[index].key == key {
			return (&mut self.slots[index], false);
		}
		if 2 * (self.size + 1) > self.slots.len() {
			let new_slots = Self::empty_slots(2 * self.slots.len());
			let old_slots = std::mem::replace(&mut self.slots, new_slots);
			self.shift -= 1;
			for slot in old_slots {
				if slot.key != NO_VALUE {
					let new_index = self.find(slot.key);
					self.slots[new_index] = slot;
				}
			}
			index = self.find(key);
		}
		self.slots[index].key = key;
		self.size += 1;
		(&mut self.slots[index], true)
	}
}

impl<const TRACK_INVERTED: bool> PairMap<TRACK_INVERTED> {
	/// The map for first keys below `first_dim_size` and second keys below `second_dim_size`.
	pub(crate) fn new(first_dim_size: usize, second_dim_size: usize) -> Self {
		let max_num_of_cells = MAX_MATRIX_BYTES / size_of::<State>();
		let storage =
			if second_dim_size == 0 || first_dim_size <= max_num_of_cells / second_dim_size {
				Storage::Matrix {
					rows: std::iter::repeat_with(|| None)
						.take(first_dim_size)
						.collect(),
					second_dim_size,
				}
			} else if first_dim_size <= MAX_MATRIX_BYTES / SPARSE_ROW_BYTES {
				Storage::SparseRows(
					std::iter::repeat_with(SparseRow::default)
						.take(first_dim_size)
						.collect(),
				)
			} else {
				Storage::Hash(HashTable::new())
			};
		PairMap {
			storage,
			inverted: Vec::new(),
		}
	}

	/// The value of `(first, second)`, or [`NO_VALUE`].
	#[inline]
	pub(crate) fn get(&self, first: State, second: State) -> State {
		match &self.storage {
			Storage::Matrix { rows, .. } => match &rows[first as usize] {
				None => NO_VALUE,
				Some(row) => row[second as usize].wrapping_sub(1),
			},
			Storage::SparseRows(rows) => {
				let row = &rows[first as usize];
				if row.slots.is_empty() {
					return NO_VALUE;
				}
				let slot = row.slots[row.find(second)];
				if slot.key == second {
					slot.value
				} else {
					NO_VALUE
				}
			}
			Storage::Hash(table) => {
				let key = pack(first, second);
				table
					.find(hash_mix(key), |&(k, _)| k == key)
					.map_or(NO_VALUE, |&(_, value)| value)
			}
		}
	}

	/// Inserts `value` for `(first, second)`, which has none.
	#[inline]
	pub(crate) fn insert(&mut self, first: State, second: State, value: State) {
		match &mut self.storage {
			Storage::Matrix {
				rows,
				second_dim_size,
			} => {
				let row = rows[first as usize]
					.get_or_insert_with(|| vec![0; *second_dim_size].into_boxed_slice());
				row[second as usize] = value + 1;
			}
			Storage::SparseRows(rows) => {
				let (slot, added) = rows[first as usize].claim(second);
				debug_assert!(added);
				slot.value = value;
			}
			Storage::Hash(table) => {
				let key = pack(first, second);
				table.insert_unique(hash_mix(key), (key, value), |&(k, _)| hash_mix(k));
			}
		}
		self.track(first, second, value);
	}

	/// Inserts `value` for `(first, second)` unless it has a value; the value it has then, and whether `value`
	/// was inserted.
	#[inline]
	pub(crate) fn insert_if_absent(
		&mut self,
		first: State,
		second: State,
		value: State,
	) -> (State, bool) {
		match &mut self.storage {
			Storage::Matrix {
				rows,
				second_dim_size,
			} => {
				let row = rows[first as usize]
					.get_or_insert_with(|| vec![0; *second_dim_size].into_boxed_slice());
				let cell = &mut row[second as usize];
				if *cell != 0 {
					return (*cell - 1, false);
				}
				*cell = value + 1;
			}
			Storage::SparseRows(rows) => {
				let (slot, added) = rows[first as usize].claim(second);
				if !added {
					return (slot.value, false);
				}
				slot.value = value;
			}
			Storage::Hash(table) => {
				let key = pack(first, second);
				match table.entry(hash_mix(key), |&(k, _)| k == key, |&(k, _)| hash_mix(k)) {
					Entry::Occupied(entry) => return (entry.get().1, false),
					Entry::Vacant(entry) => {
						entry.insert((key, value));
					}
				}
			}
		}
		self.track(first, second, value);
		(value, true)
	}

	#[inline]
	fn track(&mut self, first: State, second: State, value: State) {
		if !TRACK_INVERTED {
			return;
		}
		if self.inverted.len() <= value as usize {
			self.inverted.resize(value as usize + 1, (0, 0));
		}
		self.inverted[value as usize] = (first, second);
	}
}

impl PairMap {
	/// The pair of `value`.
	#[inline]
	pub(crate) fn inverted(&self, value: State) -> (State, State) {
		self.inverted[value as usize]
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn nfa(initial: &[State], final_: &[State], transitions: &[(State, Symbol, State)]) -> Nfa {
		let mut aut = Nfa::new();
		for &(source, symbol, target) in transitions {
			aut.add_transition(source, symbol, target);
		}
		for &state in initial {
			aut.initial.insert(state);
		}
		for &state in final_ {
			aut.final_.insert(state);
		}
		aut
	}

	#[test]
	fn empty_operand_gives_empty_intersection() {
		let aut = nfa(&[0], &[1], &[(0, 1, 1)]);
		let empty = Nfa::new();
		assert_eq!(intersection(&aut, &empty).num_states(), 0);
		assert_eq!(intersection(&empty, &aut).num_states(), 0);
		let no_initial = nfa(&[], &[1], &[(0, 1, 1)]);
		assert_eq!(intersection(&aut, &no_initial).num_states(), 0);
		assert!(is_intersection_empty(&aut, &no_initial, EPSILON));
		// The disjunction keeps the other operand.
		assert_eq!(
			product(&aut, &empty, ProductFinalStateCondition::Or, EPSILON).delta,
			aut.delta
		);
	}

	#[test]
	fn dfa_product_numbers_states_depth_first() {
		// lhs: a* b, rhs: (a | b)*
		let lhs = nfa(&[0], &[1], &[(0, 0, 0), (0, 1, 1)]);
		let rhs = nfa(&[0], &[0], &[(0, 0, 0), (0, 1, 0)]);
		let result = intersection(&lhs, &rhs);
		assert_eq!(result.num_states(), 2);
		assert_eq!(result.initial.as_slice(), &[0]);
		assert_eq!(result.final_.as_slice(), &[1]);
		assert!(result.delta.contains(0, 0, 0) && result.delta.contains(0, 1, 1));
		assert!(!is_intersection_empty(&lhs, &rhs, EPSILON));
	}

	#[test]
	fn epsilons_move_one_side_and_merge() {
		// Both operands have an epsilon self-loop: the product post merges the two moves to the same state.
		let lhs = nfa(&[0], &[1], &[(0, EPSILON, 0), (0, EPSILON, 1)]);
		let rhs = nfa(&[0], &[0], &[(0, EPSILON, 0)]);
		let result = intersection(&lhs, &rhs);
		assert_eq!(result.num_states(), 2);
		assert_eq!(result.final_.as_slice(), &[1]);
		let post = result.delta.state_post(0);
		assert_eq!(post.len(), 1);
		assert_eq!(post[0].targets.as_slice(), &[0, 1]);
		assert!(!is_intersection_empty(&lhs, &rhs, EPSILON));
		// Without the lhs epsilon to the final state, the languages are disjoint.
		let lhs = nfa(&[0], &[1], &[(0, EPSILON, 0), (0, 2, 1)]);
		assert!(is_intersection_empty(&lhs, &rhs, EPSILON));
	}

	#[test]
	fn intersection_witness_strips_one_sided_moves_and_preserves_empty_word() {
		let lhs = nfa(&[0], &[2], &[(0, 3, 1), (1, 1, 2)]);
		let rhs = nfa(&[0], &[2], &[(0, 1, 1), (1, 4, 2)]);
		assert_eq!(intersection_witness(&lhs, &rhs, 3), Some(vec![1]));
		assert_eq!(intersection_witness(&lhs, &rhs, EPSILON), None);
		let empty_word = nfa(&[0], &[0], &[]);
		assert_eq!(
			intersection_witness(&empty_word, &empty_word, EPSILON),
			Some(vec![])
		);
	}

	#[test]
	fn pair_map_sparse_rows_grow() {
		// Too large for the matrix: one sparse row per first key.
		let mut map = <PairMap>::new(100_000, 100_000);
		assert!(matches!(map.storage, Storage::SparseRows(_)));
		let mut value = 0;
		for first in [0, 7, 99_999] {
			for second in (0..100_000).step_by(997) {
				assert_eq!(map.get(first, second), NO_VALUE);
				map.insert(first, second, value);
				value += 1;
			}
		}
		let mut value = 0;
		for first in [0, 7, 99_999] {
			for second in (0..100_000).step_by(997) {
				assert_eq!(map.get(first, second), value);
				assert_eq!(map.inverted(value), (first, second));
				value += 1;
			}
		}
		assert_eq!(map.get(1, 0), NO_VALUE);
		assert_eq!(map.get(0, 1), NO_VALUE);
	}

	#[test]
	fn pair_map_keeps_the_first_value_in_every_storage() {
		let mut matrix = PairMap::<false>::new(100, 100);
		assert!(matches!(matrix.storage, Storage::Matrix { .. }));
		let mut sparse = PairMap::<false>::new(100_000, 100_000);
		assert!(matches!(sparse.storage, Storage::SparseRows(_)));
		let mut hash = PairMap::<false>::new(MAX_MATRIX_BYTES / SPARSE_ROW_BYTES + 1, 100);
		assert!(matches!(hash.storage, Storage::Hash(_)));
		for map in [&mut matrix, &mut sparse, &mut hash] {
			for (value, second) in (0..50).enumerate() {
				let value = value as State;
				assert_eq!(map.insert_if_absent(3, second, value), (value, true));
				assert_eq!(map.insert_if_absent(3, second, 77), (value, false));
				assert_eq!(map.get(3, second), value);
			}
			assert_eq!(map.get(3, 50), NO_VALUE);
			assert_eq!(map.get(4, 0), NO_VALUE);
		}
	}

	#[test]
	fn product_map_supports_both_directions() {
		let lhs = Nfa::from_word(&[1, 2]);
		let mut rhs = Nfa::from_word(&[1, 2]);
		rhs.add_state_at(4);
		let (result, map) = product_by_with_state_map(
			&lhs,
			&rhs,
			|l, r| lhs.final_.contains(l) && rhs.final_.contains(r),
			Some(EPSILON),
		);
		let middle = map.product_state(1, 1).unwrap();
		assert_eq!(map.operand_pairs()[middle as usize], (1, 1));
		assert!(result.is_in_lang(&[1, 2], false));
		assert_eq!(map.product_state(1, 4), None);
		assert_eq!(map.product_state(1, State::MAX), None);
	}
}
