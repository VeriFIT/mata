//! NFT language inclusion and equivalence: libmata's `mata::nft::is_included` and `mata::nft::are_equivalent`
//! with their default `"antichains"` algorithm and no alphabet, naive inclusion with counterexamples, and both
//! algorithms over an explicit alphabet ([`is_included_over`], [`are_equivalent_over`]).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::composite::restrict;
use super::inclusion::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use super::inclusion::{
	InclusionAlgorithm, are_equivalent_epsilon_as_symbol, are_equivalent_epsilon_as_symbol_with,
	is_included as nfa_is_included, is_included_epsilon_as_symbol,
	is_included_epsilon_as_symbol_with_witness, used_symbols,
};
use super::lang_difference::is_included_naive as nfa_is_included_naive;
use super::nft_complement::{accepting_run, complement, letters_of, repeat_word_for_path, span};
use super::nft_product::{ProductMap, intersection, symbols_match};
use super::nft_word::{is_in_lang, mk_level_word_from_word};
use crate::nft::InvalidLevels;
use crate::sync_iter::{SyncIter, merge, merge_into, recycle_refs};
use crate::{
	DONT_CARE, EPSILON, JumpMode, Level, Nfa, Nft, Run, State, StatePost, Symbol, SymbolPost,
};

/// Whether any transition of `nft` reads [`EPSILON`].
fn has_epsilon(nft: &Nft) -> bool {
	nft.aut
		.delta
		.posts()
		.iter()
		.any(|post| post.last().is_some_and(|entry| entry.symbol == EPSILON))
}

/// Whether some transition of `nft` reads [`DONT_CARE`].
fn has_dont_care_transition(nft: &Nft) -> bool {
	nft.aut.delta.posts().iter().any(|post| {
		let mut tail = post.iter().rev();
		match tail.next().map(|post| post.symbol) {
			Some(DONT_CARE) => true,
			Some(EPSILON) => tail.next().is_some_and(|post| post.symbol == DONT_CARE),
			_ => false,
		}
	})
}

/// The replacements of [`DONT_CARE`] used by lazy unwinding; `None` when both automata stay flat.
/// `letters` are those of an explicit alphabet (libmata's `unwinding_symbols` with an alphabet).
fn lazy_alphabet(
	lhs: &Nft,
	rhs: &Nft,
	jump_mode: JumpMode,
	letters: Option<&[Symbol]>,
) -> Option<Vec<Symbol>> {
	let has_jumps = lhs.contains_jump_transitions() || rhs.contains_jump_transitions();
	let has_wildcard = has_dont_care_transition(lhs) || has_dont_care_transition(rhs);
	if let Some(letters) = letters {
		// libmata's `internal::unwinding_changes` of either operand.
		return (has_jumps || has_wildcard && letters != [DONT_CARE]).then(|| letters.to_vec());
	}
	if !(has_wildcard || has_jumps && jump_mode == JumpMode::AppendDontCares) {
		// Without wildcard links, the search never reads the alphabet.
		return has_jumps.then(Vec::new);
	}
	let symbols = unwinding_symbols(lhs, rhs, has_wildcard);
	(has_jumps || symbols != [DONT_CARE]).then_some(symbols)
}

/// The explicit `letters`, or those inferred from both operands.
fn symbols_or_inferred(
	lhs: &Nft,
	rhs: &Nft,
	has_wildcard: bool,
	letters: Option<&[Symbol]>,
) -> Vec<Symbol> {
	letters.map_or_else(
		|| unwinding_symbols(lhs, rhs, has_wildcard),
		<[Symbol]>::to_vec,
	)
}

fn unwinding_symbols(lhs: &Nft, rhs: &Nft, has_wildcard: bool) -> Vec<Symbol> {
	let lhs_symbols = used_symbols(&lhs.aut.delta);
	let rhs_symbols = used_symbols(&rhs.aut.delta);
	let mut symbols = Vec::with_capacity(lhs_symbols.len() + rhs_symbols.len());
	merge_into(&mut symbols, &lhs_symbols, &rhs_symbols);
	// DONT_CARE and EPSILON sort last and are no letters.
	while symbols.last().is_some_and(|&symbol| symbol >= DONT_CARE) {
		symbols.pop();
	}
	if symbols.is_empty() && has_wildcard {
		symbols.push(DONT_CARE);
	}
	symbols
}

/// The length of a run that reaches no final state.
const UNREACHABLE: usize = usize::MAX;
/// The first cursor of a chain no search has reached yet.
const UNNUMBERED_CHAIN: usize = usize::MAX;

/// The cursors `{target, r, label}` for `r = 1, ..., length`, numbered `first + r - 1` once reached.
struct Chain {
	target: State,
	label: Symbol,
	first: usize,
	length: usize,
}

/// The unwound form of one transition: `length` links (0 when some link reads nothing), first over the
/// transition's symbol and the others over `rest`.
struct Link {
	length: Level,
	rest: Symbol,
}

/// A link into a state, for the distances and the chains.
#[derive(Clone, Copy)]
struct Incoming {
	source: State,
	first: Symbol,
	label: Symbol,
	length: Level,
}

/// The first link of a shortest accepting run from an original state.
#[derive(Clone, Copy)]
struct Next {
	target: State,
	first: Symbol,
	rest: Symbol,
	length: Level,
}

/// libmata's `LazyUnwinding`: the jumps of an NFT read lazily as chains of single links, a cursor standing for
/// each position inside a chain. Chains of different transitions with the same target and label share their
/// cursors. A link reads a concrete letter or the wildcard [`DONT_CARE`], which reads every letter of the
/// symbols (unless the symbols are `[DONT_CARE]`, when it is a concrete letter).
struct LazyUnwinding<'a> {
	nft: &'a Nft,
	symbols: &'a [Symbol],
	jump_mode: JumpMode,
	/// [`DONT_CARE`] is the wildcard unless it is its own sole replacement.
	has_wildcard: bool,
	has_wildcard_links: bool,
	num_original: usize,
	/// Indexed by the original states and then by the cursors.
	distances: Vec<usize>,
	/// The first link of a shortest accepting run from each original state.
	next: Vec<Option<Next>>,
	/// Sorted by target and label.
	chains: Vec<Chain>,
	/// The chains ending in state `q` are `chains[chains_of_target[q]..chains_of_target[q + 1]]`.
	chains_of_target: Vec<usize>,
	original_moves: Vec<StatePost>,
	original_expanded: Vec<bool>,
	/// The original states with a link that is not a single one: their moves differ from their posts.
	rewritten: Vec<bool>,
	/// The one move of each cursor.
	cursor_moves: Vec<SymbolPost>,
	cursor_buffer: Vec<State>,
}

impl<'a> LazyUnwinding<'a> {
	/// `symbols` are letters: a [`DONT_CARE`] among them is the only one.
	fn new<const WITNESS: bool>(nft: &'a Nft, symbols: &'a [Symbol], jump_mode: JumpMode) -> Self {
		let num_original = nft.num_states();
		let mut unwinding = LazyUnwinding {
			nft,
			symbols,
			jump_mode,
			has_wildcard: symbols != [DONT_CARE],
			has_wildcard_links: false,
			num_original,
			distances: vec![UNREACHABLE; num_original],
			next: if WITNESS {
				vec![None; num_original]
			} else {
				Vec::new()
			},
			chains: Vec::new(),
			chains_of_target: Vec::new(),
			original_moves: vec![StatePost::new(); num_original],
			original_expanded: vec![false; num_original],
			rewritten: vec![false; num_original],
			cursor_moves: Vec::new(),
			cursor_buffer: Vec::new(),
		};
		unwinding.compute_distances_and_chains::<WITNESS>();
		unwinding
	}

	/// Whether `symbol` is the wildcard reading every replacement symbol.
	#[inline]
	fn is_wildcard(&self, symbol: Symbol) -> bool {
		self.has_wildcard && symbol == DONT_CARE
	}

	/// Whether `symbol` is one of the letters.
	#[inline]
	fn is_letter(&self, symbol: Symbol) -> bool {
		self.symbols.binary_search(&symbol).is_ok()
	}

	/// Whether the wildcard reads the concrete letter `symbol`.
	#[inline]
	fn wildcard_reads(&self, symbol: Symbol) -> bool {
		self.has_wildcard && self.is_letter(symbol)
	}

	#[inline]
	fn is_cursor(&self, state: State) -> bool {
		state as usize >= self.num_original
	}

	#[inline]
	fn num_states(&self) -> usize {
		self.num_original + self.cursor_moves.len()
	}

	/// The length of a shortest run from `state` to a final state, or [`UNREACHABLE`].
	#[inline]
	fn distance(&self, state: State) -> usize {
		self.distances[state as usize]
	}

	/// The original state, or [`State::MAX`] as the marker of a cursor inside a jump.
	#[inline]
	fn original_or_none(&self, state: State) -> State {
		if self.is_cursor(state) {
			State::MAX
		} else {
			state
		}
	}

	/// Appends a shortest accepting run, marking cursors on its path by [`State::MAX`].
	fn append_shortest_accepting_run(&self, mut state: State, run: &mut Run) {
		run.path.push(self.original_or_none(state));
		while self.distance(state) != 0 {
			if !self.is_cursor(state) {
				let next = self.next[state as usize].expect("a shortest accepting run");
				for offset in 0..next.length {
					let symbol = if offset == 0 { next.first } else { next.rest };
					run.word.push(if self.is_wildcard(symbol) {
						self.symbols[0]
					} else {
						symbol
					});
					run.path.push(if offset + 1 == next.length {
						next.target
					} else {
						State::MAX
					});
				}
				state = next.target;
				continue;
			}
			let post = &self.cursor_moves[state as usize - self.num_original];
			let symbol = post.symbol;
			let target = post.targets[0];
			run.word.push(if self.is_wildcard(symbol) {
				self.symbols[0]
			} else {
				symbol
			});
			run.path.push(self.original_or_none(target));
			state = target;
		}
	}

	/// Computes the moves of `state` unless they are known.
	fn expand(&mut self, state: State) {
		let index = state as usize;
		if self.is_cursor(state) || !self.rewritten[index] || self.original_expanded[index] {
			return;
		}
		let nft = self.nft;
		let source_level = nft.levels.get(state);
		let mut state_post = std::mem::take(&mut self.original_moves[index]);
		for symbol_post in nft.aut.delta.state_post(state).iter() {
			// Every link reads the symbol of the post first, so the one-link targets, in order, followed by
			// the cursors, sorted, are sorted, and distinct as their targets are.
			let mut moves = SymbolPost::new(symbol_post.symbol);
			self.cursor_buffer.clear();
			for &target in &symbol_post.targets {
				let link = self.link_of(source_level, symbol_post.symbol, target);
				if link.length == 1 {
					moves.targets.push_back(target);
				} else if link.length > 1 {
					let cursor = self.cursor_of(target, link.length as usize - 1, link.rest);
					self.cursor_buffer.push(cursor);
				}
			}
			self.cursor_buffer.sort_unstable();
			moves.targets.extend_sorted(&self.cursor_buffer);
			if !moves.targets.is_empty() {
				state_post.push(moves);
			}
		}
		self.original_moves[index] = state_post;
		self.original_expanded[index] = true;
	}

	/// The moves of the expanded `state`: symbol posts sorted by symbol, the wildcard as [`DONT_CARE`].
	#[inline]
	fn moves(&self, state: State) -> &[SymbolPost] {
		let index = state as usize;
		if self.is_cursor(state) {
			let cursor = index - self.num_original;
			return std::slice::from_ref(&self.cursor_moves[cursor]);
		}
		if self.rewritten[index] {
			&self.original_moves[index]
		} else {
			self.nft.aut.delta.state_post(state)
		}
	}

	/// The link of the transition `source --symbol--> target` (libmata's unsigned arithmetic of
	/// `Nft::unwind_jumps_inplace`).
	#[inline]
	fn link_of(&self, source_level: Level, symbol: Symbol, target: State) -> Link {
		let target_level = self.nft.levels.get(target);
		let diff: Level = if target_level == 0 {
			(self.nft.levels.num_levels as Level).wrapping_sub(source_level)
		} else {
			target_level.wrapping_sub(source_level)
		};
		let mut link = Link {
			length: 1,
			rest: symbol,
		};
		if diff > 1 {
			link.length = diff;
			if self.jump_mode == JumpMode::AppendDontCares && symbol != EPSILON {
				link.rest = DONT_CARE;
			}
		}
		let reads_nothing =
			self.symbols.is_empty() && (symbol == DONT_CARE || link.rest == DONT_CARE);
		if reads_nothing {
			link.length = 0;
		}
		link
	}

	/// The cursor `{target, remaining, label}` of a chain, numbering its cursors on first use.
	fn cursor_of(&mut self, target: State, remaining: usize, label: Symbol) -> State {
		let first = self.chains_of_target[target as usize];
		let last = self.chains_of_target[target as usize + 1];
		// A target has few chains, one per label of the jumps into it: a linear scan.
		let chain = first
			+ self.chains[first..last]
				.iter()
				.position(|chain| chain.label == label)
				.expect("a chain of every jump");
		debug_assert!(remaining <= self.chains[chain].length);
		if self.chains[chain].first == UNNUMBERED_CHAIN {
			self.number_cursors(chain);
		}
		State::try_from(self.chains[chain].first + remaining - 1).expect("cursors fit in states")
	}

	/// Numbers the cursors of the chain `chain` after all cursors numbered so far: a cursor moves to the cursor
	/// with one link less, numbered just before it, or to the target.
	fn number_cursors(&mut self, chain: usize) {
		let first = self.num_states();
		let Chain {
			target,
			label,
			length,
			..
		} = self.chains[chain];
		assert!(
			State::try_from(first + length).is_ok(),
			"too many states of an unwinding"
		);
		self.chains[chain].first = first;
		let target_distance = self.distances[target as usize];
		for remaining in 1..=length {
			self.distances.push(if target_distance == UNREACHABLE {
				UNREACHABLE
			} else {
				remaining + target_distance
			});
			let next = if remaining == 1 {
				target
			} else {
				(first + remaining - 2) as State
			};
			self.cursor_moves.push(SymbolPost::single(label, next));
		}
	}

	/// The links into each original state, as offsets into the returned links.
	fn incoming_links(&mut self) -> (Vec<usize>, Vec<Incoming>) {
		let nft = self.nft;
		let n = self.num_original;
		let mut incoming_of = vec![0usize; n + 1];
		for (source, post) in nft.aut.delta.posts().iter().enumerate() {
			let source_level = nft.levels.levels[source];
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					let link = self.link_of(source_level, symbol_post.symbol, target);
					if link.length != 1 {
						self.rewritten[source] = true;
					}
					if link.length == 0 {
						continue;
					}
					incoming_of[target as usize + 1] += 1;
					self.has_wildcard_links = self.has_wildcard_links
						|| self.is_wildcard(symbol_post.symbol)
						|| (link.length > 1 && self.is_wildcard(link.rest));
				}
			}
		}
		let mut total = 0;
		for offset in &mut incoming_of[1..] {
			total += std::mem::replace(offset, total);
		}
		let unset = Incoming {
			source: 0,
			first: 0,
			label: 0,
			length: 0,
		};
		let mut incoming = vec![unset; total];
		for (source, post) in nft.aut.delta.posts().iter().enumerate() {
			let source_level = nft.levels.levels[source];
			for symbol_post in post.iter() {
				for &target in &symbol_post.targets {
					let link = self.link_of(source_level, symbol_post.symbol, target);
					if link.length == 0 {
						continue;
					}
					let slot = &mut incoming_of[target as usize + 1];
					incoming[*slot] = Incoming {
						source: source as State,
						first: symbol_post.symbol,
						label: link.rest,
						length: link.length,
					};
					*slot += 1;
				}
			}
		}
		(incoming_of, incoming)
	}

	/// The shortest weighted distances of the original states to a final state, a chain weighing its number of
	/// links, and the chains of cursors: one per (target, label), as long as the longest of them.
	fn compute_distances_and_chains<const WITNESS: bool>(&mut self) {
		let (incoming_of, incoming) = self.incoming_links();
		let n = self.num_original;

		// Dijkstra's algorithm on a binary heap.
		let mut pending: BinaryHeap<Reverse<(usize, State)>> = BinaryHeap::new();
		for final_state in &self.nft.aut.final_ {
			self.distances[final_state as usize] = 0;
			pending.push(Reverse((0, final_state)));
		}
		while let Some(Reverse((distance, state))) = pending.pop() {
			if self.distances[state as usize] != distance {
				continue;
			}
			for link in &incoming[incoming_of[state as usize]..incoming_of[state as usize + 1]] {
				let link_distance = distance + link.length as usize;
				if link_distance < self.distances[link.source as usize] {
					self.distances[link.source as usize] = link_distance;
					if WITNESS {
						self.next[link.source as usize] = Some(Next {
							target: state,
							first: link.first,
							rest: link.label,
							length: link.length,
						});
					}
					pending.push(Reverse((link_distance, link.source)));
				}
			}
		}

		self.chains_of_target = vec![0; n + 1];
		let mut labels: Vec<(Symbol, usize)> = Vec::new();
		for target in 0..n {
			labels.clear();
			for link in &incoming[incoming_of[target]..incoming_of[target + 1]] {
				if link.length >= 2 {
					labels.push((link.label, link.length as usize - 1));
				}
			}
			labels.sort_unstable_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then(rhs.1.cmp(&lhs.1)));
			labels.dedup_by_key(|label| label.0);
			for &(label, length) in &labels {
				self.chains.push(Chain {
					target: target as State,
					label,
					first: UNNUMBERED_CHAIN,
					length,
				});
			}
			self.chains_of_target[target + 1] = self.chains.len();
		}
	}
}

/// The moves over `symbol` in `moves`.
#[inline]
fn find(moves: &[SymbolPost], symbol: Symbol) -> Option<&SymbolPost> {
	moves
		.binary_search_by(|post| post.symbol.cmp(&symbol))
		.ok()
		.map(|index| &moves[index])
}

/// A pair of a virtual state of the smaller transducer and a macrostate of the bigger one.
struct Node {
	smaller_state: State,
	bigger_set: Vec<State>,
	/// A later node dominates this one: the worklist skips it and its macrostate is released.
	dominated: bool,
}

impl Macrostate for Node {
	#[inline]
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

/// How a node was reached, allocated only for a counterexample query.
#[derive(Clone, Copy)]
struct Step {
	parent: usize,
	symbol: Symbol,
}

/// The search state of `is_included_lazily`.
#[derive(Default)]
struct Search {
	nodes: Vec<Node>,
	worklist: Vec<usize>,
	processed: Vec<ProcessedAntichain>,
	steps: Vec<Step>,
	witness: Option<Run>,
}

impl Search {
	/// Reconstructs the run to the separating successor from `node_idx` over `symbol`.
	fn counterexample(
		&self,
		smaller: &LazyUnwinding,
		node_idx: usize,
		symbol: Symbol,
		smaller_succ: State,
	) -> Run {
		let mut run = Run::default();
		run.word.push(symbol);
		run.path.push(self.nodes[node_idx].smaller_state);
		let mut at = node_idx;
		while self.steps[at].parent != at {
			run.word.push(self.steps[at].symbol);
			at = self.steps[at].parent;
			run.path.push(self.nodes[at].smaller_state);
		}
		run.word.reverse();
		run.path.reverse();
		for state in &mut run.path {
			*state = smaller.original_or_none(*state);
		}
		smaller.append_shortest_accepting_run(smaller_succ, &mut run);
		run
	}

	/// Explores the moves of a node to `smaller_targets` with the bigger successor `bigger_succ`; false when
	/// it finds a counterexample.
	fn explore<const WITNESS: bool>(
		&mut self,
		smaller: &LazyUnwinding,
		bigger: &LazyUnwinding,
		node_idx: usize,
		symbol: Symbol,
		mut bigger_succ: Vec<State>,
		smaller_targets: &[State],
	) -> bool {
		bigger_succ.retain(|&state| bigger.distance(state) != UNREACHABLE);
		let bigger_succ_min_dst = min_distance(bigger, &bigger_succ);
		let bigger_succ_signature = macrostate_signature(&bigger_succ);
		for (target_idx, &smaller_succ) in smaller_targets.iter().enumerate() {
			let smaller_succ_dst = smaller.distance(smaller_succ);
			if smaller_succ_dst == UNREACHABLE {
				continue;
			}
			if smaller_succ_dst < bigger_succ_min_dst {
				if WITNESS {
					let witness = self.counterexample(smaller, node_idx, symbol, smaller_succ);
					self.witness = Some(witness);
				}
				return false;
			}
			if self.processed.len() <= smaller_succ as usize {
				self.processed
					.resize_with(smaller.num_states(), ProcessedAntichain::default);
			}
			let antichain = &mut self.processed[smaller_succ as usize];
			if antichain.subsumes(&self.nodes, &bigger_succ, bigger_succ_signature) {
				continue;
			}
			antichain.prune(
				&mut self.nodes,
				&bigger_succ,
				bigger_succ_signature,
				|node| {
					node.dominated = true;
					node.bigger_set = Vec::new();
				},
			);
			let succ_idx = self.nodes.len();
			// The last target of the move is the last reader of bigger_succ.
			let bigger_set = if target_idx + 1 == smaller_targets.len() {
				std::mem::take(&mut bigger_succ)
			} else {
				bigger_succ.clone()
			};
			self.nodes.push(Node {
				smaller_state: smaller_succ,
				bigger_set,
				dominated: false,
			});
			if WITNESS {
				self.steps.push(Step {
					parent: node_idx,
					symbol,
				});
			}
			antichain.insert(&self.nodes, succ_idx, bigger_succ_signature);
			self.worklist.push(succ_idx);
		}
		true
	}
}

/// The least distance of the states of `set` to a final state.
#[inline]
fn min_distance(unwinding: &LazyUnwinding, set: &[State]) -> usize {
	set.iter()
		.map(|&state| unwinding.distance(state))
		.min()
		.unwrap_or(UNREACHABLE)
}

/// The buffers of the node expansions, kept across nodes.
#[derive(Default)]
struct Buffers {
	targets: Vec<State>,
	read_letters: Vec<Symbol>,
}

/// The antichain inclusion of `smaller` in `bigger` over their lazily unwound jumps (libmata's
/// `is_included_lazily`), with a counterexample when `WITNESS` is set.
fn is_included_lazily<const WITNESS: bool>(
	smaller: &mut LazyUnwinding,
	bigger: &mut LazyUnwinding,
) -> (bool, Option<Run>) {
	let mut search = Search {
		processed: std::iter::repeat_with(ProcessedAntichain::default)
			.take(smaller.num_states())
			.collect(),
		..Search::default()
	};

	let mut bigger_initial: Vec<State> = bigger.nft.aut.initial.iter().collect();
	bigger_initial.sort_unstable();
	bigger_initial.retain(|&state| bigger.distance(state) != UNREACHABLE);
	let bigger_initial_min_dst = min_distance(bigger, &bigger_initial);
	let bigger_initial_signature = macrostate_signature(&bigger_initial);
	for state in &smaller.nft.aut.initial {
		let smaller_dst = smaller.distance(state);
		if smaller_dst == UNREACHABLE {
			continue;
		}
		if smaller_dst < bigger_initial_min_dst {
			let witness = WITNESS.then(|| {
				let mut run = Run::default();
				smaller.append_shortest_accepting_run(state, &mut run);
				run
			});
			return (false, witness);
		}
		let node_idx = search.nodes.len();
		search.nodes.push(Node {
			smaller_state: state,
			bigger_set: bigger_initial.clone(),
			dominated: false,
		});
		if WITNESS {
			search.steps.push(Step {
				parent: node_idx,
				symbol: 0,
			});
		}
		search.worklist.push(node_idx);
		search.processed[state as usize].insert(&search.nodes, node_idx, bigger_initial_signature);
	}

	let mut sync_storage: SyncIter<'static> = SyncIter::new();
	let mut moves_storage: Vec<&'static [SymbolPost]> = Vec::new();
	let mut buffers = Buffers::default();
	while let Some(node_idx) = search.worklist.pop() {
		if search.nodes[node_idx].dominated {
			continue;
		}
		let smaller_state = search.nodes[node_idx].smaller_state;
		smaller.expand(smaller_state);
		for &state in &search.nodes[node_idx].bigger_set {
			bigger.expand(state);
		}
		let (smaller, bigger): (&LazyUnwinding, &LazyUnwinding) = (smaller, bigger);
		// Read the macrostate once: exploring a successor that dominates this node releases its macrostate.
		let mut bigger_moves = recycle_refs(std::mem::take(&mut moves_storage));
		bigger_moves.extend(
			search.nodes[node_idx]
				.bigger_set
				.iter()
				.map(|&state| bigger.moves(state)),
		);
		let mut sync = std::mem::take(&mut sync_storage).recycle();
		let included = explore_node::<WITNESS>(
			&mut search,
			(smaller, bigger),
			node_idx,
			smaller.moves(smaller_state),
			&bigger_moves,
			&mut sync,
			&mut buffers,
		);
		moves_storage = recycle_refs(bigger_moves);
		sync_storage = sync.recycle();
		if !included {
			return (false, search.witness);
		}
	}
	(true, None)
}

/// A wildcard move of the smaller state reads every replacement symbol: when each has a concrete move in
/// the macrostate, it is read as one move per symbol, merged with the concrete moves of the smaller state
/// over it; otherwise only a symbol without a concrete bigger move, whose successor is the least.
fn wildcard_move<'m>(
	smaller: &LazyUnwinding,
	bigger: &LazyUnwinding,
	smaller_moves: &'m [SymbolPost],
	bigger_moves: &[&[SymbolPost]],
	read_letters: &mut Vec<Symbol>,
) -> (Option<&'m SymbolPost>, bool) {
	let wildcard_move = if smaller.has_wildcard_links {
		find(smaller_moves, DONT_CARE)
	} else {
		None
	};
	let mut spelled_out = false;
	if wildcard_move.is_some() {
		read_letters.clear();
		for &moves in bigger_moves {
			for symbol_post in moves {
				if !bigger.is_wildcard(symbol_post.symbol) && smaller.is_letter(symbol_post.symbol)
				{
					read_letters.push(symbol_post.symbol);
				}
			}
		}
		read_letters.sort_unstable();
		read_letters.dedup();
		spelled_out = read_letters.len() == smaller.symbols.len();
	}
	(wildcard_move, spelled_out)
}

/// The first symbol without a concrete bigger move, or the first symbol when all have one.
fn missing_letter(symbols: &[Symbol], read_letters: &[Symbol]) -> Symbol {
	let mut read = read_letters.iter();
	for &symbol in symbols {
		if read.next().is_none_or(|read| *read != symbol) {
			return symbol;
		}
	}
	symbols[0]
}

/// Explores the moves of one node; false when it finds a counterexample.
fn explore_node<'m, const WITNESS: bool>(
	search: &mut Search,
	(smaller, bigger): (&LazyUnwinding, &LazyUnwinding),
	node_idx: usize,
	smaller_moves: &[SymbolPost],
	bigger_moves: &[&'m [SymbolPost]],
	sync: &mut SyncIter<'m>,
	buffers: &mut Buffers,
) -> bool {
	let reset = |sync: &mut SyncIter<'m>| {
		sync.reset();
		for &moves in bigger_moves {
			sync.push(moves);
		}
	};

	// The targets of the wildcard moves of the macrostate.
	let targets = &mut buffers.targets;
	targets.clear();
	if bigger.has_wildcard_links {
		for &moves in bigger_moves {
			if let Some(post) = find(moves, DONT_CARE) {
				targets.extend_from_slice(&post.targets);
			}
		}
	}
	targets.sort_unstable();
	targets.dedup();
	let wildcard_succ: &[State] = targets;
	let successor_over = |sync: &mut SyncIter<'m>, symbol: Symbol, synchronized: bool| {
		let bigger_succ = if synchronized {
			sync.unify_targets()
		} else {
			Vec::new()
		};
		if !wildcard_succ.is_empty() && bigger.wildcard_reads(symbol) {
			merge(&bigger_succ, wildcard_succ)
		} else {
			bigger_succ
		}
	};
	let explore = |search: &mut Search,
	               symbol: Symbol,
	               bigger_succ: Vec<State>,
	               smaller_targets: &[State]| {
		search.explore::<WITNESS>(
			smaller,
			bigger,
			node_idx,
			symbol,
			bigger_succ,
			smaller_targets,
		)
	};

	let read_letters = &mut buffers.read_letters;
	let (wildcard_move, wildcard_spelled_out) =
		wildcard_move(smaller, bigger, smaller_moves, bigger_moves, read_letters);

	reset(sync);
	for smaller_move in smaller_moves {
		let symbol = smaller_move.symbol;
		if smaller.is_wildcard(symbol) {
			continue;
		}
		// Already read together with the spelled-out wildcard move.
		if wildcard_spelled_out && smaller.is_letter(symbol) {
			continue;
		}
		let synchronized = sync.synchronize_with(symbol);
		let bigger_succ = successor_over(sync, symbol, synchronized);
		if !explore(search, symbol, bigger_succ, &smaller_move.targets) {
			return false;
		}
	}

	// The wildcard move is read last: the worklist is a stack, so its successors are expanded first.
	let Some(wildcard_move) = wildcard_move else {
		return true;
	};
	if wildcard_spelled_out {
		reset(sync);
		for &letter in read_letters.iter() {
			let synchronized = sync.synchronize_with(letter);
			let bigger_succ = successor_over(sync, letter, synchronized);
			let explored = match find(smaller_moves, letter) {
				None => explore(search, letter, bigger_succ, &wildcard_move.targets),
				Some(concrete_move) => {
					let smaller_targets = merge(&wildcard_move.targets, &concrete_move.targets);
					explore(search, letter, bigger_succ, &smaller_targets)
				}
			};
			if !explored {
				return false;
			}
		}
		true
	} else {
		let letter = if WITNESS {
			missing_letter(smaller.symbols, read_letters)
		} else {
			smaller.symbols[0]
		};
		explore(
			search,
			letter,
			wildcard_succ.to_vec(),
			&wildcard_move.targets,
		)
	}
}

/// Whether the relation of `smaller` is included in the relation of `bigger` (libmata's `nft::is_included`
/// with no alphabet and the default `"antichains"` algorithm: `algorithms::is_included_antichains`).
/// With EPSILON, uses naive whole-round inclusion, whose decisions respect tuple membership.
///
/// # Errors
///
/// When the levels of an operand are invalid (see [`Nft::validate_levels`]).
pub fn is_included(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	is_included_impl::<false>(smaller, bigger, jump_mode).map(|(included, _)| included)
}

/// [`is_included`] with a counterexample run through `smaller` on failure. Lazy jump cursors are marked by
/// [`State::MAX`] on the path. With EPSILON, retains the naive inclusion witness semantics.
///
/// # Errors
///
/// See [`is_included`].
pub fn is_included_with_witness(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	is_included_impl::<true>(smaller, bigger, jump_mode)
}

fn is_included_impl<const WITNESS: bool>(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	smaller.validate_levels("is_included_antichains")?;
	bigger.validate_levels("is_included_antichains")?;
	if std::ptr::eq(smaller, bigger) {
		return Ok((true, None));
	}
	if has_epsilon(smaller) || has_epsilon(bigger) {
		if !WITNESS {
			return Ok((is_included_naive(smaller, bigger, jump_mode)?, None));
		}
		if is_included_naive(smaller, bigger, jump_mode)? {
			return Ok((true, None));
		}
		if smaller.levels.num_levels != bigger.levels.num_levels {
			return Ok((false, None));
		}
		let candidate = if let Some(symbols) = lazy_alphabet(smaller, bigger, jump_mode, None) {
			let mut smaller_unwinding = LazyUnwinding::new::<true>(smaller, &symbols, jump_mode);
			let mut bigger_unwinding = LazyUnwinding::new::<true>(bigger, &symbols, jump_mode);
			is_included_lazily::<true>(&mut smaller_unwinding, &mut bigger_unwinding).1
		} else {
			is_included_epsilon_as_symbol_with_witness(&smaller.aut, &bigger.aut)
		};
		if let Some(run) = candidate {
			let valid = mk_level_word_from_word(smaller, &run.word).is_ok_and(|words| {
				is_in_lang(smaller, &words, jump_mode).expect("one word per tape")
					&& !is_in_lang(bigger, &words, jump_mode).expect("one word per tape")
			});
			if valid {
				return Ok((false, Some(run)));
			}
		}
		return Ok((false, enumerated_witness(smaller, bigger, jump_mode)));
	}
	if smaller.levels.num_levels != bigger.levels.num_levels {
		return Ok((false, None));
	}
	if let Some(symbols) = lazy_alphabet(smaller, bigger, jump_mode, None) {
		let mut smaller_unwinding = LazyUnwinding::new::<WITNESS>(smaller, &symbols, jump_mode);
		let mut bigger_unwinding = LazyUnwinding::new::<WITNESS>(bigger, &symbols, jump_mode);
		return Ok(is_included_lazily::<WITNESS>(
			&mut smaller_unwinding,
			&mut bigger_unwinding,
		));
	}
	// Nothing to unwind: compare the flat automata.
	if WITNESS {
		let witness = is_included_epsilon_as_symbol_with_witness(&smaller.aut, &bigger.aut);
		return Ok((witness.is_none(), witness));
	}
	Ok((
		is_included_epsilon_as_symbol(&smaller.aut, &bigger.aut),
		None,
	))
}

/// Inclusion by eagerly unwinding both operands and running raw NFA antichains, the reference algorithm
/// `algorithms::is_included_antichains_unwound`. EPSILON is an ordinary letter in this flat relation.
///
/// # Errors
///
/// When the levels of an operand are invalid, or [`JumpMode::NoJump`] meets a jump.
pub fn is_included_unwound(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let Some((smaller, bigger)) = unwound_operands(smaller, bigger, jump_mode)? else {
		return Ok(false);
	};
	Ok(is_included_epsilon_as_symbol(&smaller, &bigger))
}

/// [`is_included_unwound`] with a counterexample run through the unwound `smaller` on failure.
///
/// # Errors
///
/// See [`is_included_unwound`].
pub fn is_included_unwound_with_witness(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	let Some((smaller, bigger)) = unwound_operands(smaller, bigger, jump_mode)? else {
		return Ok((false, None));
	};
	let witness = is_included_epsilon_as_symbol_with_witness(&smaller, &bigger);
	Ok((witness.is_none(), witness))
}

fn unwound_operands(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<Option<(crate::Nfa, crate::Nfa)>, InvalidLevels> {
	smaller.validate_levels("is_included_antichains_unwound")?;
	bigger.validate_levels("is_included_antichains_unwound")?;
	if smaller.levels.num_levels != bigger.levels.num_levels {
		return Ok(None);
	}
	let has_wildcard = has_dont_care_transition(smaller) || has_dont_care_transition(bigger);
	let symbols = unwinding_symbols(smaller, bigger, has_wildcard);
	Ok(Some((
		smaller.to_nfa_update_copy(&symbols, jump_mode)?,
		bigger.to_nfa_update_copy(&symbols, jump_mode)?,
	)))
}

/// Naive inclusion by complementation, intersection and emptiness, with symbols inferred from both operands
/// (libmata's `algorithms::is_included_naive`).
///
/// # Errors
///
/// When the levels of either operand are invalid or the operands cannot be intersected.
pub fn is_included_naive(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	is_included_naive_impl::<false>(smaller, bigger, jump_mode).map(|(included, _)| included)
}

/// Naive inclusion with a counterexample run on failure. As in libmata, the path is translated from product
/// states when possible. With EPSILON, flat inclusion decides and the first shortlex counterexample is enumerated;
/// its path is empty.
///
/// # Errors
///
/// See [`is_included_naive`].
pub fn is_included_naive_with_witness(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	is_included_naive_impl::<true>(smaller, bigger, jump_mode)
}

/// The first shortlex word accepted by `smaller` and rejected by `bigger`.
fn enumerated_witness(smaller: &Nft, bigger: &Nft, jump_mode: JumpMode) -> Option<Run> {
	smaller.get_words_lazy(None, jump_mode).find_map(|word| {
		let word = word.ok()?;
		let words = mk_level_word_from_word(smaller, &word).ok()?;
		let accepted_smaller = is_in_lang(smaller, &words, jump_mode).expect("one word per tape");
		let accepted_bigger = is_in_lang(bigger, &words, jump_mode).expect("one word per tape");
		(accepted_smaller && !accepted_bigger).then_some(Run {
			word,
			path: Vec::new(),
		})
	})
}

fn is_included_naive_impl<const WITNESS: bool>(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	smaller.validate_levels("is_included_naive")?;
	bigger.validate_levels("is_included_naive")?;
	if std::ptr::eq(smaller, bigger) {
		return Ok((true, None));
	}
	let bigger_wildcard = has_dont_care_transition(bigger);
	let symbols = unwinding_symbols(
		smaller,
		bigger,
		bigger_wildcard || has_dont_care_transition(smaller),
	);
	let epsilon = has_epsilon(smaller) || has_epsilon(bigger);
	if epsilon {
		if smaller.levels.num_levels != bigger.levels.num_levels {
			return Ok((false, None));
		}
		let unwound_smaller = smaller.unwind_jumps(&symbols, jump_mode)?;
		let mut flat_smaller = unwound_smaller.aut.clone();
		let mut flat_bigger = bigger.to_nfa_update_copy(&symbols, jump_mode)?;
		flat_smaller.remove_epsilon(EPSILON);
		flat_bigger.remove_epsilon(EPSILON);
		let included = nfa_is_included(&flat_smaller, &flat_bigger);
		if included || !WITNESS {
			return Ok((included, None));
		}
		return Ok((false, enumerated_witness(smaller, bigger, jump_mode)));
	}

	// Complement reads jumps in RepeatSymbol mode; spell out AppendDontCares padding first.
	let unwound = if jump_mode == JumpMode::AppendDontCares && bigger.contains_jump_transitions() {
		Some(bigger.unwind_jumps(&symbols, jump_mode)?)
	} else {
		None
	};
	let complemented = complement(unwound.as_ref().unwrap_or(bigger), &symbols)?;
	let mut map = ProductMap::new();
	let product = intersection(
		smaller,
		&complemented,
		WITNESS.then_some(&mut map),
		jump_mode,
		State::MAX,
		State::MAX,
	)?;
	if !WITNESS {
		return Ok((product.aut.is_lang_empty(), None));
	}
	let Some(run) = accepting_run(&product) else {
		return Ok((true, None));
	};
	Ok((
		false,
		Some(translate_witness(
			smaller,
			bigger,
			jump_mode,
			&map,
			product.num_states(),
			run,
		)),
	))
}

fn translate_witness(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
	map: &ProductMap,
	num_states: usize,
	run: Run,
) -> Run {
	let mut to_smaller = vec![State::MAX; num_states];
	for (&(original, _), &combined) in map {
		to_smaller[combined as usize] = original;
	}
	let path: Vec<_> = run
		.path
		.iter()
		.map(|&state| to_smaller[state as usize])
		.collect();
	if path.contains(&State::MAX) {
		return run;
	}
	// Replay only the useful right-hand side, so dead epsilon jumps cannot enumerate their skip/consume choices.
	let mut useful_bigger = bigger.clone();
	useful_bigger.trim();
	let rejects = |word: &[Symbol]| {
		mk_level_word_from_word(&useful_bigger, word).is_ok_and(|words| {
			!is_in_lang(&useful_bigger, &words, jump_mode).expect("one word per tape")
		})
	};
	if let Some(word) = repeat_word_for_path(smaller, &path)
		&& mk_level_word_from_word(smaller, &word)
			.is_ok_and(|words| is_in_lang(smaller, &words, jump_mode).expect("one word per tape"))
		&& rejects(&word)
	{
		return Run { word, path };
	}
	if word_follows_path(smaller, &run.word, &path, jump_mode) && rejects(&run.word) {
		return Run {
			word: run.word,
			path,
		};
	}
	run
}

fn word_follows_path(nft: &Nft, word: &[Symbol], path: &[State], jump_mode: JumpMode) -> bool {
	let mut rest = word;
	for step in path.windows(2) {
		let (source, target) = (step[0], step[1]);
		if !crate::Levels::can_follow(nft.levels.get(source), nft.levels.get(target)) {
			return false;
		}
		let Some((read, unread)) = rest.split_at_checked(span(nft, source, target)) else {
			return false;
		};
		let matches = nft.aut.delta.state_post(source).iter().any(|post| {
			post.targets.contains(target)
				&& read.iter().enumerate().all(|(offset, &symbol)| {
					let expected = if offset > 0
						&& jump_mode == JumpMode::AppendDontCares
						&& post.symbol != EPSILON
					{
						DONT_CARE
					} else {
						post.symbol
					};
					symbols_match(expected, symbol)
				})
		});
		if !matches {
			return false;
		}
		rest = unread;
	}
	rest.is_empty()
}

/// Whether `lhs` and `rhs` have the same relation (libmata's `nft::are_equivalent` with no alphabet and the
/// default `"antichains"` algorithm).
///
/// # Errors
///
/// When the levels of an operand are invalid (see [`Nft::validate_levels`]).
pub fn are_equivalent(lhs: &Nft, rhs: &Nft, jump_mode: JumpMode) -> Result<bool, InvalidLevels> {
	are_equivalent_over(lhs, rhs, None, NftInclusionAlgorithm::Antichains, jump_mode)
}

/// The `"algorithm"` of NFT inclusion and equivalence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NftInclusionAlgorithm {
	/// `"antichains"`, the default.
	#[default]
	Antichains,
	/// `"naive"`: complementation, intersection and emptiness.
	Naive,
}

/// libmata's `nft::is_included(smaller, bigger, nullptr, alphabet, jump_mode, {{"algorithm", ...}})`, given the
/// sorted, unique symbols of `alphabet` (`None` for no alphabet, when the letters are those of both operands).
/// [`DONT_CARE`] reads the letters only; the naive algorithm also ignores the words of `smaller` over other
/// symbols, which the antichains do not.
///
/// # Errors
///
/// When the levels of an operand are invalid (see [`Nft::validate_levels`]) or the operands cannot be
/// intersected.
pub fn is_included_over(
	smaller: &Nft,
	bigger: &Nft,
	alphabet_symbols: Option<&[Symbol]>,
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let letters = alphabet_symbols.map(letters_of);
	let letters = letters.as_deref();
	match algorithm {
		NftInclusionAlgorithm::Antichains => {
			is_included_antichains_over(smaller, bigger, jump_mode, letters)
		}
		NftInclusionAlgorithm::Naive => is_included_naive_over(smaller, bigger, jump_mode, letters),
	}
}

/// The literal `algorithms::is_included_naive` decision, including its EPSILON-as-letter behavior.
fn is_included_naive_over(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
	letters: Option<&[Symbol]>,
) -> Result<bool, InvalidLevels> {
	smaller.validate_levels("is_included_naive")?;
	bigger.validate_levels("is_included_naive")?;
	let symbols = symbols_or_inferred(
		smaller,
		bigger,
		has_dont_care_transition(smaller) || has_dont_care_transition(bigger),
		letters,
	);
	let mut complement_symbols = symbols.clone();
	if (has_epsilon(smaller) || has_epsilon(bigger)) && complement_symbols.last() != Some(&EPSILON)
	{
		complement_symbols.push(EPSILON);
	}
	// libmata delegates whenever the complement alphabet contains EPSILON, even if only the explicit
	// alphabet supplied it, because completion would invent EPSILON wildcard matches.
	if complement_symbols.last() == Some(&EPSILON) && has_dont_care_transition(bigger) {
		return is_included_antichains_over(smaller, bigger, jump_mode, letters);
	}
	// Complement reads jumps in RepeatSymbol mode; spell out AppendDontCares padding first.
	let unwound = if jump_mode == JumpMode::AppendDontCares && bigger.contains_jump_transitions() {
		Some(bigger.unwind_jumps(&symbols, jump_mode)?)
	} else {
		None
	};
	let complemented = complement(unwound.as_ref().unwrap_or(bigger), &complement_symbols)?;
	let product = intersection(
		smaller,
		&complemented,
		None,
		jump_mode,
		State::MAX,
		State::MAX,
	)?;
	Ok(product.aut.is_lang_empty())
}

/// The literal `algorithms::is_included_antichains` decision: unlike [`is_included`], EPSILON stays an
/// ordinary letter, as in libmata.
fn is_included_antichains_over(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
	letters: Option<&[Symbol]>,
) -> Result<bool, InvalidLevels> {
	smaller.validate_levels("is_included_antichains")?;
	bigger.validate_levels("is_included_antichains")?;
	if smaller.levels.num_levels != bigger.levels.num_levels {
		return Ok(false);
	}
	if let Some(symbols) = lazy_alphabet(smaller, bigger, jump_mode, letters) {
		let mut smaller_unwinding = LazyUnwinding::new::<false>(smaller, &symbols, jump_mode);
		let mut bigger_unwinding = LazyUnwinding::new::<false>(bigger, &symbols, jump_mode);
		return Ok(is_included_lazily::<false>(&mut smaller_unwinding, &mut bigger_unwinding).0);
	}
	Ok(is_included_epsilon_as_symbol(&smaller.aut, &bigger.aut))
}

/// The literal `algorithms::is_included_antichains` decision with a counterexample run: EPSILON stays an
/// ordinary letter here too, so this never redirects to naive inclusion.
///
/// # Errors
///
/// See [`is_included_over`].
pub fn is_included_antichains_with_witness_over(
	smaller: &Nft,
	bigger: &Nft,
	jump_mode: JumpMode,
	letters: Option<&[Symbol]>,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	smaller.validate_levels("is_included_antichains")?;
	bigger.validate_levels("is_included_antichains")?;
	if smaller.levels.num_levels != bigger.levels.num_levels {
		return Ok((false, None));
	}
	if let Some(symbols) = lazy_alphabet(smaller, bigger, jump_mode, letters) {
		let mut smaller_unwinding = LazyUnwinding::new::<true>(smaller, &symbols, jump_mode);
		let mut bigger_unwinding = LazyUnwinding::new::<true>(bigger, &symbols, jump_mode);
		return Ok(is_included_lazily::<true>(
			&mut smaller_unwinding,
			&mut bigger_unwinding,
		));
	}
	let witness = is_included_epsilon_as_symbol_with_witness(&smaller.aut, &bigger.aut);
	Ok((witness.is_none(), witness))
}

/// libmata's `nft::are_equivalent(lhs, rhs, alphabet, jump_mode, {{"algorithm", ...}})`, given the sorted, unique
/// symbols of `alphabet` as in [`is_included_over`]. The naive algorithm compares the flat relations over the
/// symbols of the alphabet only; the antichains ignore it unless they unwind.
///
/// # Errors
///
/// When the levels of an operand are invalid (see [`Nft::validate_levels`]), or [`JumpMode::NoJump`] meets a
/// jump to unwind.
pub fn are_equivalent_over(
	lhs: &Nft,
	rhs: &Nft,
	alphabet_symbols: Option<&[Symbol]>,
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	lhs.validate_levels("are_equivalent")?;
	rhs.validate_levels("are_equivalent")?;
	if lhs.levels.num_levels != rhs.levels.num_levels {
		return Ok(false);
	}
	let letters = alphabet_symbols.map(letters_of);
	let letters = letters.as_deref();
	if algorithm == NftInclusionAlgorithm::Antichains {
		if let Some(symbols) = lazy_alphabet(lhs, rhs, jump_mode, letters) {
			// Both inclusions share the cursors and the distances of each operand.
			let mut lhs_unwinding = LazyUnwinding::new::<false>(lhs, &symbols, jump_mode);
			let mut rhs_unwinding = LazyUnwinding::new::<false>(rhs, &symbols, jump_mode);
			return Ok(
				is_included_lazily::<false>(&mut lhs_unwinding, &mut rhs_unwinding).0
					&& is_included_lazily::<false>(&mut rhs_unwinding, &mut lhs_unwinding).0,
			);
		}
		// EPSILON on a level means "nothing on this tape" and stays a letter.
		return Ok(are_equivalent_epsilon_as_symbol(&lhs.aut, &rhs.aut));
	}
	let has_wildcard = has_dont_care_transition(lhs) || has_dont_care_transition(rhs);
	let symbols = symbols_or_inferred(lhs, rhs, has_wildcard, letters);
	// libmata's `flat`: unwound only where `internal::unwinding_changes` says so.
	let flat = |nft: &Nft| {
		if nft.contains_jump_transitions()
			|| symbols != [DONT_CARE] && has_dont_care_transition(nft)
		{
			nft.to_nfa_update_copy(&symbols, jump_mode)
		} else {
			Ok(nft.aut.clone())
		}
	};
	let (lhs, rhs) = (flat(lhs)?, flat(rhs)?);
	Ok(match alphabet_symbols {
		None => are_equivalent_epsilon_as_symbol_with(&lhs, &rhs, InclusionAlgorithm::Naive),
		Some(symbols) => {
			is_included_within(&lhs, &rhs, symbols) && is_included_within(&rhs, &lhs, symbols)
		}
	})
}

/// libmata's NFA `algorithms::is_included_naive` with an alphabet: the words of `smaller` over the sorted
/// `symbols` are words of `bigger`, EPSILON read as a letter.
fn is_included_within(smaller: &Nfa, bigger: &Nfa, symbols: &[Symbol]) -> bool {
	let outside = smaller.delta.posts().iter().any(|post| {
		post.iter()
			.any(|entry| symbols.binary_search(&entry.symbol).is_err())
	});
	if !outside {
		return nfa_is_included_naive(smaller, bigger);
	}
	let mut restricted = smaller.clone();
	restrict(&mut restricted, symbols);
	nfa_is_included_naive(&restricted, bigger)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A two-level NFT of `(levels, initial, final, transitions)`.
	fn nft(
		levels: &[Level],
		initial: &[State],
		final_: &[State],
		transitions: &[(State, Symbol, State)],
	) -> Nft {
		let mut aut = Nft::with_states(levels.len(), 2);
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
	fn jump_equals_its_unwinding() {
		// (a/a)* by one jump and by two transitions.
		let jump = nft(&[0], &[0], &[0], &[(0, 1, 0)]);
		let unwound = nft(&[0, 1], &[0], &[0], &[(0, 1, 1), (1, 1, 0)]);
		assert!(are_equivalent(&jump, &unwound, JumpMode::RepeatSymbol).unwrap());
		// Under AppendDontCares the jump reads a, then any letter: a/a only of the letters {a}.
		assert!(is_included(&unwound, &jump, JumpMode::AppendDontCares).unwrap());
	}

	#[test]
	fn dont_care_is_wider() {
		let any = nft(
			&[0, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (0, 2, 1), (1, DONT_CARE, 0)],
		);
		let identity = nft(
			&[0, 1, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (1, 1, 0), (0, 2, 2), (2, 2, 0)],
		);
		assert!(is_included(&identity, &any, JumpMode::RepeatSymbol).unwrap());
		assert!(!is_included(&any, &identity, JumpMode::RepeatSymbol).unwrap());
		assert!(!are_equivalent(&any, &identity, JumpMode::RepeatSymbol).unwrap());
	}

	#[test]
	fn unwound_reference_matches_lazy_inclusion_and_replays_its_witness() {
		let any = nft(
			&[0, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (0, 2, 1), (1, DONT_CARE, 0)],
		);
		let identity = nft(
			&[0, 1, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (1, 1, 0), (0, 2, 2), (2, 2, 0)],
		);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			assert_eq!(
				is_included_unwound(&identity, &any, mode).unwrap(),
				is_included(&identity, &any, mode).unwrap()
			);
			let (included, witness) =
				is_included_unwound_with_witness(&any, &identity, mode).unwrap();
			assert!(!included);
			let witness = witness.expect("a counterexample");
			let symbols = [1, 2];
			assert!(
				any.to_nfa_update_copy(&symbols, mode)
					.unwrap()
					.is_in_lang(&witness.word, false)
			);
			assert!(
				!identity
					.to_nfa_update_copy(&symbols, mode)
					.unwrap()
					.is_in_lang(&witness.word, false)
			);
		}
	}

	#[test]
	fn lazy_witness_replays_for_wildcards_in_both_jump_modes() {
		let any = nft(
			&[0, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (0, 2, 1), (1, DONT_CARE, 0)],
		);
		let identity = nft(
			&[0, 1, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (1, 1, 0), (0, 2, 2), (2, 2, 0)],
		);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			assert_eq!(
				is_included_with_witness(&identity, &any, mode).unwrap(),
				(true, None)
			);
			let (included, witness) = is_included_with_witness(&any, &identity, mode).unwrap();
			assert!(!included);
			let witness = witness.expect("a counterexample");
			let words = mk_level_word_from_word(&any, &witness.word).unwrap();
			assert!(is_in_lang(&any, &words, mode).unwrap());
			assert!(!is_in_lang(&identity, &words, mode).unwrap());
			let symbols = [1, 2];
			assert!(
				any.to_nfa_update_copy(&symbols, mode)
					.unwrap()
					.is_in_lang(&witness.word, false)
			);
			assert!(
				!identity
					.to_nfa_update_copy(&symbols, mode)
					.unwrap()
					.is_in_lang(&witness.word, false)
			);
		}
	}

	#[test]
	fn lazy_jump_witness_marks_cursor_path_and_replays() {
		let jump = nft(&[0], &[0], &[0], &[(0, 1, 0)]);
		let jump_only = nft(&[0, 0], &[0], &[1], &[(0, 1, 1)]);
		let empty = nft(&[0], &[0], &[0], &[]);
		let longer = nft(
			&[0, 1, 0, 0],
			&[0],
			&[3],
			&[(0, 1, 1), (1, 1, 2), (2, 1, 3)],
		);
		for mode in [JumpMode::RepeatSymbol, JumpMode::AppendDontCares] {
			let (included, witness) = is_included_with_witness(&jump_only, &longer, mode).unwrap();
			assert!(!included);
			let witness = witness.expect("an initial counterexample");
			assert_eq!(witness.word, [1, 1]);
			assert_eq!(witness.path, [0, State::MAX, 1]);
			let words = mk_level_word_from_word(&jump_only, &witness.word).unwrap();
			assert!(is_in_lang(&jump_only, &words, mode).unwrap());
			assert!(!is_in_lang(&longer, &words, mode).unwrap());
			let (included, witness) = is_included_with_witness(&jump, &empty, mode).unwrap();
			assert!(!included);
			let witness = witness.expect("a counterexample");
			assert_eq!(witness.word, [1, 1]);
			assert_eq!(witness.path, [0, State::MAX, 0]);
			let words = mk_level_word_from_word(&jump, &witness.word).unwrap();
			assert!(is_in_lang(&jump, &words, mode).unwrap());
			assert!(!is_in_lang(&empty, &words, mode).unwrap());
		}
	}

	#[test]
	fn flat_transducers_compare_as_automata() {
		let lhs = nft(&[0, 1], &[0], &[0], &[(0, 1, 1), (1, EPSILON, 0)]);
		let rhs = nft(
			&[0, 1],
			&[0],
			&[0],
			&[(0, 1, 1), (1, EPSILON, 0), (1, 2, 0)],
		);
		assert!(is_included(&lhs, &rhs, JumpMode::RepeatSymbol).unwrap());
		assert!(!is_included(&rhs, &lhs, JumpMode::RepeatSymbol).unwrap());
	}

	#[test]
	fn naive_inclusion_preserves_the_separating_label_and_translates_the_path() {
		let mut lhs = nft(&[0, 0, 0, 0], &[2], &[3], &[(2, 1, 3), (2, 2, 3)]);
		let mut rhs = nft(&[0, 0], &[0], &[1], &[(0, 1, 1)]);
		lhs.levels.num_levels = 1;
		rhs.levels.num_levels = 1;
		assert!(is_included_naive(&rhs, &lhs, JumpMode::RepeatSymbol).unwrap());
		let (included, witness) =
			is_included_naive_with_witness(&lhs, &rhs, JumpMode::RepeatSymbol).unwrap();
		assert!(!included);
		let witness = witness.unwrap();
		assert_eq!(witness.word, [2]);
		assert_eq!(witness.path, [2, 3]);
	}

	#[test]
	fn naive_inclusion_returns_a_replayable_epsilon_witness() {
		let lhs = nft(&[0, 0], &[0], &[1], &[(0, EPSILON, 1)]);
		let rhs = nft(&[0, 0], &[0], &[1], &[(0, DONT_CARE, 1)]);
		for (included, witness) in [
			is_included_naive_with_witness(&lhs, &rhs, JumpMode::AppendDontCares).unwrap(),
			is_included_with_witness(&lhs, &rhs, JumpMode::AppendDontCares).unwrap(),
		] {
			assert!(!included);
			let witness = witness.unwrap();
			let words = mk_level_word_from_word(&lhs, &witness.word).unwrap();
			assert!(is_in_lang(&lhs, &words, JumpMode::AppendDontCares).unwrap());
			assert!(!is_in_lang(&rhs, &words, JumpMode::AppendDontCares).unwrap());
		}
	}

	#[test]
	fn inclusion_is_reflexive_with_epsilon() {
		let aut = nft(&[0, 0], &[0], &[1], &[(0, EPSILON, 1)]);
		assert!(is_included(&aut, &aut, JumpMode::RepeatSymbol).unwrap());
		assert!(are_equivalent(&aut, &aut, JumpMode::RepeatSymbol).unwrap());
		assert!(is_included_naive(&aut, &aut, JumpMode::RepeatSymbol).unwrap());
		assert_eq!(
			is_included_naive_with_witness(&aut, &aut, JumpMode::RepeatSymbol).unwrap(),
			(true, None)
		);
	}

	#[test]
	fn naive_inclusion_accepts_the_same_empty_tuple_after_epsilon_removal() {
		let lhs = nft(&[0, 0], &[0], &[0], &[]);
		let rhs = nft(&[0, 0], &[0], &[1], &[(0, EPSILON, 1)]);
		assert!(is_included(&lhs, &rhs, JumpMode::RepeatSymbol).unwrap());
		assert!(is_included_naive(&lhs, &rhs, JumpMode::RepeatSymbol).unwrap());
		let (included, witness) =
			is_included_naive_with_witness(&lhs, &rhs, JumpMode::RepeatSymbol).unwrap();
		assert!(included && witness.is_none());
	}
}
