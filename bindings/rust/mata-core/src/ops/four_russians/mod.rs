//! The "Four Russians" subset construction: libmata's default determinization, `mata::nfa::determinize()`,
//! which is `algorithms::determinize_four_russians()`, here with its options (block size and reduction), subset
//! map, and discovery callback; and the reductions of the result for both it and the classical construction.
//!
//! This is the "Four Russians" technique of Arlazarov, Dinic, Kronrod and Faradzev (1970), applied lazily:
//! sets of NFA states are bit chunks cut into blocks, and the post of every block pattern is computed once
//! from the posts of its two halves and kept. The symbols are grouped into classes of symbols with the same
//! transitions, and the NFA states are renumbered for locality.

mod numbering;
mod post_table;
mod pruned;
mod pruner;
mod reduction;
mod sets;
mod symbols;

use self::numbering::{
	Reordering, SetSample, StateNumbering, locality_cost, minimal_locality_cost,
};
use self::post_table::{PostTable, Source, auto_block_size};
use self::sets::{StateSetTable, TransitionBuffer};
use self::symbols::SymbolClasses;
use crate::ops::determinize::DeterminizationReduction;
use crate::{Nfa, State, SymbolPost};
pub(super) use reduction::{
	bisimulation, determinize_reduced_classically, determinize_reduced_four_russians,
};

/// Bits of a word of a set of states.
const WORD_BITS: u32 = 64;
/// No id. Ids are 32-bit to keep the tables small.
const NO_ID: u32 = u32::MAX;
const NO_STATE: State = State::MAX;
/// Multiplier for hashing (2^64 / golden ratio).
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// Index of a symbol in [`SymbolClasses::symbols`].
type SymbolIndex = u32;
/// A symbol class, numbered by its smallest symbol.
type ClassId = u32;
type MacrostateDiscover<'a> = dyn FnMut(&Nfa, State, &[State]) -> bool + 'a;

fn words_for(num_of_states: usize) -> usize {
	num_of_states.div_ceil(WORD_BITS as usize)
}

/// One non-zero word of a set of states: bit `i` stands for the state `64 * word + i`. A set of states is a
/// slice of its chunks sorted by word, without zero chunks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Chunk {
	bits: u64,
	word: u64,
}

#[inline]
fn chunk_of(q: State) -> Chunk {
	Chunk {
		bits: 1u64 << (q % WORD_BITS),
		word: u64::from(q / WORD_BITS),
	}
}

#[inline]
fn state_at(word: u64, bit: u32) -> State {
	(word * u64::from(WORD_BITS)) as State + bit
}

/// Positions of the set bits of a word, lowest first.
struct SetBits(u64);

impl Iterator for SetBits {
	type Item = u32;

	#[inline]
	fn next(&mut self) -> Option<u32> {
		if self.0 == 0 {
			return None;
		}
		let bit = self.0.trailing_zeros();
		self.0 &= self.0 - 1; // Clears the lowest set bit.
		Some(bit)
	}
}

/// Adds `q` to the set at the end of `chunks` (starting at `start`); states come in increasing order.
#[inline]
fn push_state(chunks: &mut Vec<Chunk>, start: usize, q: State) {
	let chunk = chunk_of(q);
	if chunks.len() > start
		&& let Some(last) = chunks.last_mut()
		&& last.word == chunk.word
	{
		last.bits |= chunk.bits;
	} else {
		chunks.push(chunk);
	}
}

#[inline]
fn intersects(states: &[Chunk], bits: &[u64]) -> bool {
	states
		.iter()
		.any(|chunk| bits[chunk.word as usize] & chunk.bits != 0)
}

/// Converts `index` to a 32-bit id.
///
/// # Panics
///
/// On overflow (libmata throws `std::length_error`).
#[inline]
fn to_id(index: usize) -> u32 {
	assert!(
		index < NO_ID as usize,
		"determinize_four_russians: too many sets of states or memoized entries"
	);
	index as u32
}

/// Cost of sorting `num_of_items` items (n log n), to compare with a linear scan.
#[inline]
fn sort_cost(num_of_items: usize) -> usize {
	num_of_items * (usize::BITS - num_of_items.leading_zeros()) as usize
}

/// A slice of chunks kept across calls, like libmata's `std::span`: the successors of a macrostate point
/// into the post table (or into their own copy) until the next post is computed.
#[derive(Clone, Copy)]
struct Span {
	ptr: *const Chunk,
	len: usize,
}

impl Span {
	fn of(chunks: &[Chunk]) -> Self {
		Span {
			ptr: chunks.as_ptr(),
			len: chunks.len(),
		}
	}

	/// The chunks.
	///
	/// # Safety
	///
	/// The storage the span was taken from has not been changed or freed since.
	unsafe fn get<'a>(self) -> &'a [Chunk] {
		// SAFETY: the caller guarantees that the span is still valid.
		unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
	}
}

/// A post of a macrostate with its hash.
#[derive(Clone, Copy)]
struct Successor {
	class_id: ClassId,
	targets: Span,
	hash: u32,
}

/// The posts of a macrostate, hashed (and copied in pipelined mode).
#[derive(Default)]
struct Successors {
	posts: Vec<Successor>,
	/// Of all targets.
	num_of_chunks: usize,
	/// Copied targets (pipelined mode).
	chunks: Vec<Chunk>,
}

/// How the successors are looked up in the macrostate table: direct (one by one, for small tables and light
/// unions), batched (all hashed and prefetched first) or pipelined (also overlapping the next macrostate,
/// for large tables).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lookup {
	Direct,
	Batched,
	Pipelined,
}

const PREFETCH_MIN_TABLE_BYTES: usize = 1 << 20;
const DIRECT_MAX_ENTRIES: usize = 32;
const PIPELINING_MAX_CHUNKS_PER_POST: usize = 8;

/// A renumbering is tried at `RENUMBER_AT` macrostates, then `RENUMBER_GROWTH` times later, up to
/// `LAST_RENUMBER_AT`.
const RENUMBER_AT: usize = 2_048;
const RENUMBER_GROWTH: usize = 8;
const LAST_RENUMBER_AT: usize = RENUMBER_AT * RENUMBER_GROWTH;
/// Macrostates sampled for a renumbering.
const RENUMBER_SAMPLE: usize = 1_024;
/// A renumbering must save at least `1/RENUMBER_MIN_SAVING` of the estimated work.
const RENUMBER_MIN_SAVING: usize = 8;
/// A cheap pilot on every `RENUMBER_PILOT_STRIDE`-th sampled macrostate must first save
/// `1/RENUMBER_PILOT_MIN_SAVING`.
const RENUMBER_PILOT_STRIDE: usize = 4;
const RENUMBER_PILOT_MIN_SAVING: usize = 10;
/// Work of a macrostate that the numbering does not change, in units of `locality_cost()`.
const MACROSTATE_COST: usize = 6;
const NEVER: usize = usize::MAX;

/// The DFA under construction: the macrostates (its states) and its transitions.
struct Dfa<'a> {
	aut: &'a Nfa,
	classes: SymbolClasses,
	macrostates: StateSetTable,
	transitions: TransitionBuffer,
	/// Final NFA states, as a bit vector.
	final_bits: Vec<u64>,
	/// States numbered below this have their bits set.
	num_of_final_bits: State,
	result: Nfa,
}

impl Dfa<'_> {
	/// Adds the bits of the final states numbered since the last call.
	fn add_final_bits(&mut self, numbering: &StateNumbering) {
		while (self.num_of_final_bits as usize) < numbering.num_of_numbered() {
			if self
				.aut
				.final_
				.contains(numbering.outer(self.num_of_final_bits))
			{
				self.final_bits[(self.num_of_final_bits / WORD_BITS) as usize] |=
					chunk_of(self.num_of_final_bits).bits;
			}
			self.num_of_final_bits += 1;
		}
	}

	/// DFA state of the macrostate `states` of hash `hash`, and whether it is new.
	#[inline]
	fn find_or_add_macrostate(
		&mut self,
		states: &[Chunk],
		hash: u32,
		numbering: &StateNumbering,
	) -> (State, bool) {
		let (id, is_new) = self.macrostates.find_or_insert(states, hash);
		if !is_new {
			return (id, false);
		}

		// Macrostate ids are the DFA states (libmata's `add_state(id)`).
		self.result.delta.grow_to(id as usize + 1);
		self.add_final_bits(numbering); // Of the states numbered for this post.
		if intersects(states, &self.final_bits) {
			self.result.final_.insert(id);
		}
		(id, true)
	}

	/// Adds the transition from the current macrostate under `class_id` to the macrostate `states`; returns its
	/// target when the macrostate is new.
	#[inline]
	fn add_transition(
		&mut self,
		class_id: ClassId,
		states: &[Chunk],
		hash: u32,
		numbering: &StateNumbering,
	) -> Option<State> {
		let (target, is_new) = self.find_or_add_macrostate(states, hash, numbering);
		self.transitions.push(class_id, target);
		is_new.then_some(target)
	}

	/// Writes the transitions of `current`.
	#[inline]
	fn flush(&mut self, current: usize) {
		self.transitions
			.flush(&mut self.result.delta, current as State, &self.classes);
	}
}

/// Macrostate `id` as a sorted set of NFA states (libmata's `outer_states()`).
fn outer_states(dfa: &Dfa<'_>, numbering: &StateNumbering, id: usize) -> Vec<State> {
	let mut states = Vec::new();
	for chunk in dfa.macrostates.chunks(id) {
		states.extend(SetBits(chunk.bits).map(|bit| numbering.outer(state_at(chunk.word, bit))));
	}
	states.sort_unstable();
	states
}

/// The subset construction using the Four Russians speedup.
///
/// Macrostates are numbered (as DFA states) and processed in the order they are found. Their posts come
/// from a [`PostTable`].
struct FourRussiansDeterminizer<'a> {
	dfa: Dfa<'a>,
	discover: Option<&'a mut MacrostateDiscover<'a>>,
	/// Numbers of the NFA states inside the construction, permuted by `try_renumbering()`.
	numbering: StateNumbering,
	post: PostTable,
	/// Of the current macrostate and of the next one.
	successors: [Successors; 2],
	/// For the next macrostate (`choose_lookup()`).
	lookup: Lookup,
	/// When to try the next renumbering, or `NEVER`.
	renumber_at: usize,
	/// 0: automatic.
	fixed_block_size: u32,
}

impl<'a> FourRussiansDeterminizer<'a> {
	fn new(
		aut: &'a Nfa,
		fixed_block_size: u32,
		discover: Option<&'a mut MacrostateDiscover<'a>>,
	) -> Self {
		// A discovery callback needs the transitions in symbol order: one class per symbol then.
		let group_symbols = discover.is_none();
		Self::with_grouping(aut, fixed_block_size, discover, group_symbols)
	}

	/// [`Self::new`] grouping symbols with equal transitions only when `group_symbols` holds. Grouping does
	/// not change the result.
	fn with_grouping(
		aut: &'a Nfa,
		fixed_block_size: u32,
		discover: Option<&'a mut MacrostateDiscover<'a>>,
		group_symbols: bool,
	) -> Self {
		let classes = SymbolClasses::new(&aut.delta, group_symbols && discover.is_none());
		let numbering = StateNumbering::new(aut.num_states());
		let mut post = PostTable::new(classes.num_of_classes(), numbering.num_of_states());
		post.set_block_size(if fixed_block_size == 0 {
			1
		} else {
			fixed_block_size
		});
		let transitions = TransitionBuffer::new(&classes);
		FourRussiansDeterminizer {
			dfa: Dfa {
				aut,
				classes,
				macrostates: StateSetTable::new(),
				transitions,
				final_bits: vec![0; words_for(aut.num_states())],
				num_of_final_bits: 0,
				result: Nfa::new(),
			},
			discover,
			numbering,
			post,
			successors: Default::default(),
			lookup: Lookup::Direct,
			renumber_at: RENUMBER_AT,
			fixed_block_size,
		}
	}

	/// The macrostates of the DFA states, in DFA state order.
	fn subset_map(&self) -> Vec<Vec<State>> {
		(0..self.dfa.macrostates.size())
			.map(|id| outer_states(&self.dfa, &self.numbering, id))
			.collect()
	}

	fn run<const DISCOVER: bool, const BOUNDED: bool>(&mut self, max_states: usize) {
		let aut = self.dfa.aut;
		let mut initial_states = aut.initial.as_slice().to_vec();
		initial_states.sort_unstable();
		let mut chunks = Vec::new();
		// Numbered in increasing order, so the numbers increase, too.
		for q in initial_states {
			push_state(&mut chunks, 0, self.numbering.number(q));
		}
		let hash = self.dfa.macrostates.key_of(&chunks);
		let (initial, _) = self
			.dfa
			.find_or_add_macrostate(&chunks, hash, &self.numbering);
		self.dfa.result.initial.insert(initial);

		if !aut.delta.is_empty() {
			if DISCOVER {
				let states = outer_states(&self.dfa, &self.numbering, initial as usize);
				let discover = self.discover.as_deref_mut().expect("callback mode");
				if !discover(&self.dfa.result, initial, &states) {
					return;
				}
			}
			let mut next_computed = false;
			// Expand the macrostates in the order they are found.
			let mut current = 0;
			while current < self.dfa.macrostates.size() {
				if self.dfa.macrostates.size() >= self.renumber_at {
					self.try_renumbering(current);
					next_computed = false; // Computed with the old numbers.
				}
				if !next_computed && self.lookup == Lookup::Direct {
					if !self.expand_directly::<DISCOVER, BOUNDED>(current, max_states) {
						break;
					}
					current += 1;
					continue;
				}
				if !next_computed {
					self.compute_successors(current, current % 2, self.lookup == Lookup::Pipelined);
				}
				// Pipelining: compute the successors of the next macrostate before looking up the current
				// ones, so that their cache misses overlap (the successors are copied for that).
				next_computed =
					self.lookup == Lookup::Pipelined && current + 1 < self.dfa.macrostates.size();
				if next_computed {
					self.compute_successors(current + 1, (current + 1) % 2, true);
				}
				let successors = &self.successors[current % 2];
				self.lookup = self.choose_lookup(successors.num_of_chunks, successors.posts.len());
				// SAFETY: the successors of `current` were computed after the last renumbering, and since
				// then the post table changed only if they were copied (pipelined mode).
				if !unsafe { self.expand::<DISCOVER, BOUNDED>(current, max_states) } {
					break;
				}
				current += 1;
			}
		}
	}

	/// Renumbers the NFA states by how often they occur in the macrostates, if that saves enough work. The
	/// macrostates keep their ids.
	fn try_renumbering(&mut self, num_of_expanded: usize) {
		let macrostates = &self.dfa.macrostates;
		self.renumber_at = if macrostates.size() < LAST_RENUMBER_AT {
			macrostates.size() * RENUMBER_GROWTH
		} else {
			NEVER
		};
		let num_of_transitions: usize = self.dfa.result.delta.posts()[..num_of_expanded]
			.iter()
			.map(|post| post.len())
			.sum();

		let stride = (macrostates.size() / RENUMBER_SAMPLE).max(1);
		let pilot = SetSample {
			sets: macrostates,
			stride: RENUMBER_PILOT_STRIDE * stride,
		};
		if self
			.reordering_saving(
				&pilot,
				num_of_transitions,
				num_of_expanded,
				RENUMBER_PILOT_MIN_SAVING,
			)
			.is_none()
		{
			return;
		}

		let sample = SetSample {
			sets: macrostates,
			stride,
		};
		let Some(step) = self.reordering_saving(
			&sample,
			num_of_transitions,
			num_of_expanded,
			RENUMBER_MIN_SAVING,
		) else {
			return;
		};

		// Continue the construction over the new numbers.
		let block_size = self.post.block_size();
		self.dfa.macrostates = step.renumber(&self.dfa.macrostates);
		self.numbering.permute(step.order());
		self.post = PostTable::new(
			self.dfa.classes.num_of_classes(),
			self.numbering.num_of_states(),
		);
		self.post.set_block_size(block_size);
		self.dfa.final_bits.fill(0);
		self.dfa.num_of_final_bits = 0;
		self.dfa.add_final_bits(&self.numbering);
	}

	/// Renumbering by frequency in `sample`, if it saves at least `1/min_saving` of the estimated work.
	///
	/// libmata builds the whole renumbering already for the pilot, whose result only tells whether to go on.
	fn reordering_saving(
		&self,
		sample: &SetSample<'_>,
		num_of_transitions: usize,
		num_of_expanded: usize,
		min_saving: usize,
	) -> Option<Reordering> {
		let block_size = self.post.block_size();
		let fixed_cost = sample.size() * MACROSTATE_COST
			+ num_of_transitions * sample.size() / (4 * num_of_expanded.max(1));
		let cost = fixed_cost + locality_cost(sample, block_size);
		let saves_enough = |new_cost: usize| min_saving * new_cost <= (min_saving - 1) * cost;
		// No numbering could save enough:
		if !saves_enough(fixed_cost + minimal_locality_cost(sample, block_size)) {
			return None;
		}
		let step = Reordering::by_frequency(sample, self.numbering.num_of_numbered());
		let new_cost = fixed_cost + step.locality_cost(sample, block_size);
		saves_enough(new_cost).then_some(step)
	}

	/// Sets the automatic block size, unless the block size is fixed.
	#[inline]
	fn update_block_size(&mut self) {
		if self.fixed_block_size == 0 {
			self.post
				.set_block_size(auto_block_size(self.dfa.macrostates.size() as u64));
		}
	}

	/// Computes the successors of `macrostate` into `self.successors[slot]`, copying their targets if `copy`.
	fn compute_successors(&mut self, macrostate: usize, slot: usize, copy: bool) {
		self.update_block_size();
		let successors = &mut self.successors[slot];
		successors.posts.clear();
		successors.num_of_chunks = 0;
		self.post.set_states(
			self.dfa.macrostates.chunks(macrostate),
			&mut Source {
				delta: &self.dfa.aut.delta,
				classes: &self.dfa.classes,
				numbering: Some(&mut self.numbering),
			},
		);
		self.post.for_each_post(|class_id, targets| {
			successors.posts.push(Successor {
				class_id,
				targets: Span::of(targets),
				hash: 0, // Hashed below.
			});
			successors.num_of_chunks += targets.len();
		});
		if copy {
			successors.chunks.clear();
			successors.chunks.reserve(successors.num_of_chunks); // Spans point into it: it must not move.
		}
		// Copy the targets if `copy`, then hash them (which prefetches their slots).
		for successor in &mut successors.posts {
			// SAFETY: the targets point into the post table, unchanged since `for_each_post()`.
			let mut targets = unsafe { successor.targets.get() };
			if copy {
				let first_chunk = successors.chunks.len();
				successors.chunks.extend_from_slice(targets);
				targets = &successors.chunks[first_chunk..];
				successor.targets = Span::of(targets);
			}
			successor.hash = self.dfa.macrostates.key_of(targets);
		}
	}

	/// Adds the transitions of `current`, looking up each successor as it comes.
	fn expand_directly<const DISCOVER: bool, const BOUNDED: bool>(
		&mut self,
		current: usize,
		max_states: usize,
	) -> bool {
		self.update_block_size();
		let mut num_of_posts = 0;
		let mut num_of_chunks = 0;
		// (The macrostate is read before any new macrostate is added.)
		self.post.set_states(
			self.dfa.macrostates.chunks(current),
			&mut Source {
				delta: &self.dfa.aut.delta,
				classes: &self.dfa.classes,
				numbering: Some(&mut self.numbering),
			},
		);
		let dfa = &mut self.dfa;
		let numbering = &self.numbering;
		let discover = &mut self.discover;
		let mut proceed = true;
		self.post.for_each_post(|class_id, targets| {
			if !proceed {
				return;
			}
			num_of_posts += 1;
			num_of_chunks += targets.len();
			let hash = dfa.macrostates.key_of(targets);
			let new_target = dfa.add_transition(class_id, targets, hash, numbering);
			if BOUNDED && new_target.is_some_and(|target| target as usize >= max_states) {
				proceed = false;
				return;
			}
			if DISCOVER && let Some(target) = new_target {
				// The callback sees the DFA built so far, including the incoming transition.
				dfa.flush(current);
				let states = outer_states(dfa, numbering, target as usize);
				proceed =
					discover.as_deref_mut().expect("callback mode")(&dfa.result, target, &states);
			}
		});
		if !proceed {
			return false;
		}
		self.dfa.flush(current);
		self.lookup = self.choose_lookup(num_of_chunks, num_of_posts);
		true
	}

	/// Lookup mode for the next macrostate.
	fn choose_lookup(&self, num_of_chunks: usize, num_of_posts: usize) -> Lookup {
		if self.dfa.macrostates.table_bytes() < PREFETCH_MIN_TABLE_BYTES {
			return if self.post.num_of_entries() <= DIRECT_MAX_ENTRIES {
				Lookup::Direct
			} else {
				Lookup::Batched
			};
		}
		if num_of_chunks <= PIPELINING_MAX_CHUNKS_PER_POST * num_of_posts {
			Lookup::Pipelined
		} else {
			Lookup::Batched
		}
	}

	/// Adds the transitions of `current` to its successors, `self.successors[current % 2]`.
	///
	/// # Safety
	///
	/// The spans of the successors are valid: the post table has not computed another post since, unless the
	/// successors were copied.
	unsafe fn expand<const DISCOVER: bool, const BOUNDED: bool>(
		&mut self,
		current: usize,
		max_states: usize,
	) -> bool {
		for successor in &self.successors[current % 2].posts {
			// SAFETY: guaranteed by the caller; the macrostate table never holds the targets.
			let targets = unsafe { successor.targets.get() };
			let new_target = self.dfa.add_transition(
				successor.class_id,
				targets,
				successor.hash,
				&self.numbering,
			);
			if BOUNDED && new_target.is_some_and(|target| target as usize >= max_states) {
				return false;
			}
			if DISCOVER && let Some(target) = new_target {
				self.dfa.flush(current);
				let states = outer_states(&self.dfa, &self.numbering, target as usize);
				let discover = self.discover.as_deref_mut().expect("callback mode");
				if !discover(&self.dfa.result, target, &states) {
					return false;
				}
			}
		}
		self.dfa.flush(current);
		true
	}
}

/// Subset construction of a deterministic `aut`: a copy of its reachable part, in O(n + m), with the NFA
/// state of every DFA state.
fn copy_deterministic(aut: &Nfa) -> (Nfa, Vec<State>) {
	// Reachable states in the order found, and the inverse map.
	let mut nfa_state = vec![aut.initial.as_slice()[0]];
	let mut dfa_state = vec![NO_STATE; aut.num_states()];
	dfa_state[nfa_state[0] as usize] = 0;
	let mut current = 0;
	while current < nfa_state.len() {
		for symbol_post in aut.delta.state_post(nfa_state[current]).iter() {
			let target = symbol_post.targets[0];
			if dfa_state[target as usize] == NO_STATE {
				dfa_state[target as usize] = nfa_state.len() as State;
				nfa_state.push(target);
			}
		}
		current += 1;
	}

	let mut result = Nfa::with_states(nfa_state.len());
	result.initial.insert(0);
	// Copy the final states and the transitions, renumbered.
	for (state, &original) in nfa_state.iter().enumerate() {
		if aut.final_.contains(original) {
			result.final_.insert(state as State);
		}
		let nfa_post = aut.delta.state_post(original);
		let dfa_post = result.delta.mutable_state_post(state as State);
		dfa_post.reserve(nfa_post.len());
		dfa_post.extend(nfa_post.iter().map(|symbol_post| {
			SymbolPost::single(
				symbol_post.symbol,
				dfa_state[symbol_post.targets[0] as usize],
			)
		}));
	}
	(result, nfa_state)
}

/// Largest block size.
const MAX_BLOCK_SIZE: u32 = WORD_BITS;

/// `block_size`, if valid.
///
/// # Panics
///
/// If it is neither 0 nor a power of two up to 64 (libmata throws `std::invalid_argument`).
fn checked_block_size(block_size: u32) -> u32 {
	assert!(
		block_size <= MAX_BLOCK_SIZE && (block_size == 0 || block_size.is_power_of_two()),
		"determinize_four_russians: block size must be 0 (automatic) or a power of two between 1 and 64, got \
		 {block_size}"
	);
	block_size
}

/// libmata's `algorithms::FourRussiansOptions`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FourRussiansOptions {
	/// NFA states per block: 1 (no tables), 2, 4, ..., 64, or 0 (default) to choose automatically.
	pub block_size: u32,
	/// Reduction of the result.
	pub reduction: DeterminizationReduction,
}

/// The DFA of `aut` by the "Four Russians" subset construction, numbered as libmata numbers it.
///
/// A port of libmata's `mata::nfa::determinize()` with its default parameters, that is
/// `algorithms::determinize_four_russians()` with an automatic block size and no reduction, without a
/// subset map, a discovery callback, or a symbol restriction.
#[must_use]
pub fn determinize_four_russians(aut: &Nfa) -> Nfa {
	determinize_four_russians_with(aut, &FourRussiansOptions::default())
}

/// libmata's `algorithms::determinize_four_russians(aut, options)` without a subset map, a discovery
/// callback, or a symbol restriction.
///
/// # Panics
///
/// If `options.block_size` is invalid (see [`FourRussiansOptions::block_size`]).
#[must_use]
pub fn determinize_four_russians_with(aut: &Nfa, options: &FourRussiansOptions) -> Nfa {
	let block_size = checked_block_size(options.block_size);
	if options.reduction != DeterminizationReduction::None {
		return determinize_reduced_four_russians::<false>(aut, options.reduction, block_size).0;
	}
	if aut.is_deterministic() {
		return copy_deterministic(aut).0;
	}
	let mut determinizer = FourRussiansDeterminizer::new(aut, block_size, None);
	determinizer.run::<false, false>(usize::MAX);
	determinizer.dfa.result
}

/// Runs the subset construction without materializing callback macrostates.
pub(super) fn determinize_bounded(aut: &Nfa, max_states: usize) -> Option<Nfa> {
	if max_states == 0 {
		return None;
	}
	if max_states == usize::MAX {
		return Some(determinize_four_russians(aut));
	}
	// Bounded runs often stop early, and refining symbol classes scans the whole relation first.
	let mut determinizer = FourRussiansDeterminizer::with_grouping(aut, 0, None, false);
	determinizer.run::<false, true>(max_states);
	let result = determinizer.dfa.result;
	(result.num_states() <= max_states).then_some(result)
}

/// [`determinize_four_russians`] with `discover` called for every new macrostate, after its incoming transition
/// has been added. Returning false stops with the DFA constructed so far. As in libmata, a transition-free input
/// does not trigger the callback, and deterministic inputs use the subset construction rather than the copy fast
/// path when a callback is present.
pub fn determinize_four_russians_with_callback(
	aut: &Nfa,
	mut discover: impl FnMut(&Nfa, State, &[State]) -> bool,
) -> Nfa {
	let mut determinizer = FourRussiansDeterminizer::new(aut, 0, Some(&mut discover));
	determinizer.run::<true, false>(usize::MAX);
	determinizer.dfa.result
}

pub(super) fn determinize_with_callback_and_map(
	aut: &Nfa,
	mut discover: impl FnMut(&Nfa, State, &[State]) -> bool,
) -> (Nfa, Vec<Vec<State>>) {
	let mut determinizer = FourRussiansDeterminizer::new(aut, 0, Some(&mut discover));
	determinizer.run::<true, false>(usize::MAX);
	let subsets = determinizer.subset_map();
	(determinizer.dfa.result, subsets)
}

/// [`determinize_four_russians`] with libmata's subset map: the sorted NFA states of every DFA state, in DFA
/// state order (as `mata::nfa::determinize(aut, &subset_map)` fills it).
#[must_use]
pub fn determinize_four_russians_with_subset_map(aut: &Nfa) -> (Nfa, Vec<Vec<State>>) {
	if aut.is_deterministic() {
		let (result, nfa_state) = copy_deterministic(aut);
		return (result, nfa_state.into_iter().map(|q| vec![q]).collect());
	}
	let mut determinizer = FourRussiansDeterminizer::new(aut, 0, None);
	determinizer.run::<false, false>(usize::MAX);
	let subset_map = determinizer.subset_map();
	(determinizer.dfa.result, subset_map)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::ops::determinize::determinize_classical;
	use crate::{Delta, SparseSet, Symbol};

	fn transitions(aut: &Nfa) -> Vec<(State, Symbol, State)> {
		aut.delta
			.transitions()
			.map(|t| (t.source, t.symbol, t.target))
			.collect()
	}

	#[test]
	fn empty_automaton_gives_one_empty_macrostate() {
		let result = determinize_four_russians(&Nfa::new());
		assert_eq!(result.num_states(), 1);
		assert_eq!(result.initial.as_slice(), &[0]);
		assert!(result.final_.is_empty());
		assert!(result.delta.is_empty());
	}

	#[test]
	fn no_initial_states() {
		let mut aut = Nfa::new();
		aut.add_transition(0, 1, 1);
		aut.add_transition(0, 1, 2);
		aut.final_.insert(1);
		let result = determinize_four_russians(&aut);
		assert_eq!(result.num_states(), 1);
		assert_eq!(result.initial.as_slice(), &[0]);
		assert!(result.final_.is_empty());
		assert!(result.delta.is_empty());
	}

	#[test]
	fn small_nfa_numbered_in_discovery_order() {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_transition(0, 'a' as Symbol, 0);
		aut.add_transition(0, 'a' as Symbol, 1);
		aut.add_transition(0, 'c' as Symbol, 0);
		aut.add_transition(1, 'b' as Symbol, 2);
		let result = determinize_four_russians(&aut);
		assert_eq!(result.num_states(), 3);
		assert_eq!(result.initial.as_slice(), &[0]);
		assert_eq!(result.final_.as_slice(), &[2]);
		let (a, b, c) = ('a' as Symbol, 'b' as Symbol, 'c' as Symbol);
		assert_eq!(
			transitions(&result),
			vec![(0, a, 1), (0, c, 0), (1, a, 1), (1, b, 2), (1, c, 0)]
		);
	}

	#[test]
	fn deterministic_input_is_copied_in_breadth_first_order() {
		let mut aut = Nfa::new();
		aut.initial.insert(2);
		aut.final_.insert(0);
		aut.add_transition(2, 1, 0);
		aut.add_transition(2, 2, 1);
		aut.add_transition(1, 1, 2);
		aut.add_transition(3, 1, 3); // Unreachable.
		let result = determinize_four_russians(&aut);
		assert_eq!(result.num_states(), 3);
		assert_eq!(result.final_.as_slice(), &[1]);
		assert_eq!(transitions(&result), vec![(0, 1, 1), (0, 2, 2), (2, 1, 0)]);
	}

	/// A pseudo-random NFA (xorshift), large enough to pass the renumbering threshold.
	pub(super) fn random_nfa(
		num_states: u32,
		num_symbols: u32,
		num_transitions: u32,
		mut seed: u64,
	) -> Nfa {
		let mut next = |bound: u32| {
			seed ^= seed << 13;
			seed ^= seed >> 7;
			seed ^= seed << 17;
			(seed % u64::from(bound)) as u32
		};
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		for _ in 0..num_states / 4 {
			aut.final_.insert(next(num_states));
		}
		for _ in 0..num_transitions {
			let (source, symbol, target) =
				(next(num_states), 10 * next(num_symbols), next(num_states));
			aut.add_transition(source, symbol, target);
		}
		aut
	}

	/// Whether the DFAs `lhs` and `rhs` are equal up to the numbering of their states.
	pub(super) fn isomorphic(lhs: &Nfa, rhs: &Nfa) -> bool {
		if lhs.num_states() != rhs.num_states()
			|| lhs.delta.num_transitions() != rhs.delta.num_transitions()
		{
			return false;
		}
		let mut map = vec![NO_STATE; lhs.num_states()];
		let mut stack = vec![(lhs.initial.as_slice()[0], rhs.initial.as_slice()[0])];
		map[stack[0].0 as usize] = stack[0].1;
		while let Some((l, r)) = stack.pop() {
			if lhs.final_.contains(l) != rhs.final_.contains(r) {
				return false;
			}
			let (lpost, rpost) = (lhs.delta.state_post(l), rhs.delta.state_post(r));
			if lpost.len() != rpost.len() {
				return false;
			}
			for (lsp, rsp) in lpost.iter().zip(rpost.iter()) {
				let (lt, rt) = (lsp.targets[0], rsp.targets[0]);
				if lsp.symbol != rsp.symbol {
					return false;
				}
				if map[lt as usize] == NO_STATE {
					map[lt as usize] = rt;
					stack.push((lt, rt));
				} else if map[lt as usize] != rt {
					return false;
				}
			}
		}
		true
	}

	#[test]
	fn same_dfa_as_the_classical_construction() {
		for (num_states, num_symbols, num_transitions, seed) in [
			(12, 2, 30, 1),
			(40, 3, 90, 7),
			(64, 5, 200, 11),
			(150, 2, 330, 3),
			(300, 40, 1200, 5),
		] {
			let aut = random_nfa(num_states, num_symbols, num_transitions, seed);
			let four_russians = determinize_four_russians(&aut);
			let classical = determinize_classical(&aut);
			assert!(isomorphic(&four_russians, &classical), "seed {seed}");
		}
	}

	#[test]
	fn subset_map_holds_the_macrostates() {
		let mut deterministic = Nfa::new();
		deterministic.initial.insert(2);
		deterministic.add_transition(2, 1, 0);
		deterministic.add_transition(0, 1, 2);
		for aut in [
			deterministic,
			random_nfa(40, 3, 90, 7),
			random_nfa(300, 40, 1200, 5),
		] {
			let (dfa, macrostates) = determinize_four_russians_with_subset_map(&aut);
			assert!(isomorphic(&dfa, &determinize_four_russians(&aut)));
			assert_eq!(macrostates.len(), dfa.num_states());
			let mut initial = aut.initial.as_slice().to_vec();
			initial.sort_unstable();
			assert_eq!(macrostates[dfa.initial.as_slice()[0] as usize], initial);
			for t in dfa.delta.transitions() {
				let mut post: Vec<State> = macrostates[t.source as usize]
					.iter()
					.filter_map(|&q| aut.delta.state_post(q).find(t.symbol))
					.flat_map(|symbol_post| symbol_post.targets.iter().copied())
					.collect();
				post.sort_unstable();
				post.dedup();
				assert_eq!(macrostates[t.target as usize], post);
			}
		}
	}

	#[test]
	fn discovery_callback_sees_partial_dfa_and_stops() {
		let mut aut = Nfa::new();
		aut.initial.insert(0);
		aut.initial.insert(1);
		aut.final_.insert(2);
		aut.add_transition(0, 1, 2);
		aut.add_transition(1, 1, 3);
		aut.add_transition(0, 2, 1);
		let mut discoveries = Vec::new();
		let partial = determinize_four_russians_with_callback(&aut, |dfa, state, subset| {
			discoveries.push((state, subset.to_vec(), dfa.delta.num_transitions()));
			discoveries.len() < 2
		});
		assert_eq!(discoveries, vec![(0, vec![0, 1], 0), (1, vec![2, 3], 1)]);
		assert_eq!(partial.num_states(), 2);
		assert!(partial.delta.contains(0, 1, 1));
		assert!(!partial.delta.contains(0, 2, 0));

		let deterministic = Nfa::from_word(&[1]);
		let stopped = determinize_four_russians_with_callback(&deterministic, |_, _, _| false);
		assert_eq!(stopped.num_states(), 1);
		assert!(stopped.delta.is_empty());

		for aut in [random_nfa(40, 3, 90, 7), random_nfa(300, 40, 1200, 5)] {
			let with_callback = determinize_four_russians_with_callback(&aut, |_, _, _| true);
			assert!(isomorphic(&with_callback, &determinize_four_russians(&aut)));
		}
	}

	#[test]
	fn epsilon_is_an_ordinary_symbol() {
		let mut aut = Nfa {
			delta: Delta::new(),
			initial: SparseSet::new(),
			final_: SparseSet::new(),
		};
		aut.initial.insert(0);
		aut.initial.insert(1);
		aut.final_.insert(1);
		aut.add_transition(0, crate::EPSILON, 1);
		aut.add_transition(1, crate::EPSILON, 0);
		aut.add_transition(1, 3, 1);
		let result = determinize_four_russians(&aut);
		assert!(isomorphic(&result, &determinize_classical(&aut)));
	}
}
