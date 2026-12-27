//! Word and run queries: epsilon closures and posts (libmata's `Nfa::mk_epsilon_closure`, `Nfa::post`),
//! reading words (`Nfa::read_word`, `Nfa::read_word_det`), membership (`Nfa::is_in_lang`,
//! `Nfa::is_in_lang_prefix`), runs (`Nfa::get_word_for_path`,
//! `Nfa::get_shortest_accepting_run_from_state`), witnesses (`Nfa::get_word`, `Nfa::get_shortest_word`), and
//! word enumeration (`Nfa::get_words`, `Nfa::get_words_lazy`) from `src/nfa/nfa.cc` and
//! `src/nfa/operations.cc`.

use std::collections::{BTreeSet, VecDeque};

use super::inclusion::distances_to_final;
use crate::run::{Run, Word};
use crate::sync_iter::SyncIter;
use crate::{EPSILON, Nfa, State, Symbol, SymbolPost};

/// Where an epsilon closure is applied around a transition step (libmata's `EpsilonClosureOpt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EpsilonClosureOpt {
	/// No epsilon closure.
	None,
	/// The closure of the source states before the step.
	Before,
	/// The closure of the targets after the step.
	After,
	/// Both closures.
	BeforeAndAfter,
}

impl EpsilonClosureOpt {
	/// Whether the source states are closed before the step (libmata's `closes_before`).
	#[must_use]
	pub fn closes_before(self) -> bool {
		matches!(
			self,
			EpsilonClosureOpt::Before | EpsilonClosureOpt::BeforeAndAfter
		)
	}

	/// Whether the targets are closed after the step (libmata's `closes_after`).
	#[must_use]
	pub fn closes_after(self) -> bool {
		matches!(
			self,
			EpsilonClosureOpt::After | EpsilonClosureOpt::BeforeAndAfter
		)
	}
}

/// The visited states of one epsilon closure.
pub(crate) trait VisitedSet: Default {
	/// Starts a closure over an automaton of `num_states` states, seeded with `seeds` states.
	fn begin(&mut self, num_states: usize, seeds: usize);
	/// Marks `state`; returns whether it was unmarked.
	fn mark(&mut self, state: State) -> bool;
}

/// A stamp per state, reset in constant time by an epoch: the first closure allocates the stamps, later ones
/// cost their own size. The visited set of a reused [`PostWorkspace`].
#[derive(Debug, Default)]
pub(crate) struct EpochStamps {
	stamps: Vec<u32>,
	epoch: u32,
}

impl VisitedSet for EpochStamps {
	fn begin(&mut self, num_states: usize, _seeds: usize) {
		if self.stamps.len() < num_states {
			self.stamps.resize(num_states, 0);
		}
		self.epoch = self.epoch.wrapping_add(1);
		if self.epoch == 0 {
			self.stamps.fill(0);
			self.epoch = 1;
		}
	}

	#[inline]
	fn mark(&mut self, state: State) -> bool {
		let index = state as usize;
		if index >= self.stamps.len() {
			self.stamps.resize(index + 1, 0);
		}
		let stamp = &mut self.stamps[index];
		let fresh = *stamp != self.epoch;
		*stamp = self.epoch;
		fresh
	}
}

/// The empty slot of a [`ClosureTable`]; no automaton has that many states.
const NO_STATE: State = State::MAX;

/// An open-addressed table sized to the closure, at most half full (libmata's visited table of
/// `close_over_epsilons`): a one-off closure costs its own size, not the number of states.
#[derive(Debug, Default)]
pub(crate) struct ClosureTable {
	slots: Vec<State>,
	len: usize,
}

impl ClosureTable {
	/// The slot holding `state`, or the empty slot where it belongs.
	#[inline]
	fn slot_of(slots: &[State], state: State) -> usize {
		let shift = u64::BITS - slots.len().trailing_zeros();
		let mask = slots.len() - 1;
		let mut slot = (u64::from(state).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> shift) as usize;
		while slots[slot] != NO_STATE && slots[slot] != state {
			slot = (slot + 1) & mask;
		}
		slot
	}
}

impl VisitedSet for ClosureTable {
	fn begin(&mut self, _num_states: usize, seeds: usize) {
		let size = (2 * seeds).max(16).next_power_of_two();
		self.slots.clear();
		self.slots.resize(size, NO_STATE);
		self.len = 0;
	}

	#[inline]
	fn mark(&mut self, state: State) -> bool {
		let slot = Self::slot_of(&self.slots, state);
		if self.slots[slot] == state {
			return false;
		}
		self.slots[slot] = state;
		self.len += 1;
		if 2 * self.len > self.slots.len() {
			let grown = vec![NO_STATE; 2 * self.slots.len()];
			let old = std::mem::replace(&mut self.slots, grown);
			for state in old.into_iter().filter(|&state| state != NO_STATE) {
				let slot = Self::slot_of(&self.slots, state);
				self.slots[slot] = state;
			}
		}
		true
	}
}

/// The buffers of a post or an epsilon closure over the visited set `V`.
#[derive(Debug, Default)]
pub(crate) struct ClosureBuffers<V> {
	visited: V,
	worklist: Vec<State>,
	sources: Vec<State>,
}

/// The buffers of a call without a workspace: nothing is allocated up front, and the visited set follows the
/// closure.
pub(crate) type OneShot = ClosureBuffers<ClosureTable>;

/// Reusable buffers of [`Nfa::post_with_workspace`], [`Nfa::epsilon_closure_with_workspace`] and their
/// [`Nft`](crate::Nft) counterparts, so that a loop of steps allocates once (libmata's `PostWorkspace`).
///
/// The first closure allocates a stamp per state of the automaton; later closures, over automata of at most
/// as many states, cost their own size. A workspace serves one call at a time and may move between
/// automata.
#[derive(Debug, Default)]
pub struct PostWorkspace(ClosureBuffers<EpochStamps>);

impl PostWorkspace {
	/// An empty workspace; nothing is allocated until the first closure.
	#[must_use]
	pub fn new() -> Self {
		Self::default()
	}

	pub(crate) fn buffers(&mut self) -> &mut ClosureBuffers<EpochStamps> {
		&mut self.0
	}
}

/// The post of `epsilon` in `post`; libmata looks only at the last post for its own epsilon.
#[inline]
fn epsilon_post(post: &[SymbolPost], epsilon: Symbol) -> Option<&SymbolPost> {
	if epsilon == EPSILON {
		post.last()
			.filter(|symbol_post| symbol_post.symbol == EPSILON)
	} else {
		post.binary_search_by(|symbol_post| symbol_post.symbol.cmp(&epsilon))
			.ok()
			.map(|index| &post[index])
	}
}

/// A state not reached yet by the 0-1 breadth-first search of [`Nfa::get_shortest_word`].
const UNSEEN: u64 = u64::MAX;

/// Sorts and deduplicates `states` (libmata's `StateSet` construction).
fn sort_unique(states: &mut Vec<State>) {
	if !states.is_sorted() {
		states.sort_unstable();
	}
	states.dedup();
}

impl Nfa {
	/// Appends to `closure` every state reachable from it over `epsilons` not in it yet (libmata's
	/// `close_over_epsilons`; an empty `epsilons` means [`EPSILON`]).
	fn close_over_epsilons<V: VisitedSet>(
		&self,
		epsilons: &[Symbol],
		closure: &mut Vec<State>,
		visited: &mut V,
		worklist: &mut Vec<State>,
	) {
		let epsilons = if epsilons.is_empty() {
			&[EPSILON][..]
		} else {
			epsilons
		};
		visited.begin(self.num_states(), closure.len());
		worklist.clear();
		for &state in closure.iter() {
			visited.mark(state);
			worklist.push(state);
		}
		while let Some(state) = worklist.pop() {
			let post = self.delta.state_post(state);
			for &epsilon in epsilons {
				let Some(symbol_post) = epsilon_post(post, epsilon) else {
					continue;
				};
				for &target in &symbol_post.targets {
					if visited.mark(target) {
						closure.push(target);
						worklist.push(target);
					}
				}
			}
		}
	}

	/// `closure` closed over `epsilons`, sorted and unique; an empty `epsilons` closes over nothing.
	pub(crate) fn epsilon_closure_in<V: VisitedSet>(
		&self,
		mut closure: Vec<State>,
		epsilons: &[Symbol],
		buffers: &mut ClosureBuffers<V>,
	) -> Vec<State> {
		if !epsilons.is_empty() {
			self.close_over_epsilons(
				epsilons,
				&mut closure,
				&mut buffers.visited,
				&mut buffers.worklist,
			);
		}
		sort_unique(&mut closure);
		closure
	}

	/// The states reachable from `states` over the transitions over `epsilons`, sorted and unique
	/// (libmata's `Nfa::mk_epsilon_closure`); an empty `epsilons` selects no symbol and returns `states`.
	#[must_use]
	pub fn epsilon_closure(&self, states: &[State], epsilons: &[Symbol]) -> Vec<State> {
		self.epsilon_closure_in(states.to_vec(), epsilons, &mut OneShot::default())
	}

	/// [`Nfa::epsilon_closure`] reusing the buffers of `workspace` (libmata's `Nfa::mk_epsilon_closure` with a
	/// `PostWorkspace`).
	#[must_use]
	pub fn epsilon_closure_with_workspace(
		&self,
		states: &[State],
		epsilons: &[Symbol],
		workspace: &mut PostWorkspace,
	) -> Vec<State> {
		self.epsilon_closure_in(states.to_vec(), epsilons, &mut workspace.0)
	}

	/// The states reachable from the sorted `states` over `symbol`, with the epsilon closures `opt` over
	/// [`EPSILON`], sorted and unique (libmata's `Nfa::post`).
	#[must_use]
	pub fn post(&self, states: &[State], symbol: Symbol, opt: EpsilonClosureOpt) -> Vec<State> {
		self.post_in(states, symbol, opt, &mut OneShot::default())
	}

	/// [`Nfa::post`] reusing the buffers of `workspace` (libmata's `Nfa::post` with a `PostWorkspace`).
	#[must_use]
	pub fn post_with_workspace(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		workspace: &mut PostWorkspace,
	) -> Vec<State> {
		self.post_in(states, symbol, opt, &mut workspace.0)
	}

	fn post_in<V: VisitedSet>(
		&self,
		states: &[State],
		symbol: Symbol,
		opt: EpsilonClosureOpt,
		buffers: &mut ClosureBuffers<V>,
	) -> Vec<State> {
		let ClosureBuffers {
			visited,
			worklist,
			sources,
		} = buffers;
		let step_sources: &[State] = if opt.closes_before() {
			sources.clear();
			sources.extend_from_slice(states);
			self.close_over_epsilons(&[EPSILON], sources, visited, worklist);
			sources
		} else {
			states
		};
		// Stepping over epsilon with a closure requested reaches the input states as well.
		let mut gathered = if symbol == EPSILON && opt != EpsilonClosureOpt::None {
			states.to_vec()
		} else {
			Vec::new()
		};
		for &state in step_sources {
			if let Some(symbol_post) = self.delta.state_post(state).find(symbol) {
				gathered.extend_from_slice(&symbol_post.targets);
			}
		}
		if opt.closes_after() {
			self.close_over_epsilons(&[EPSILON], &mut gathered, visited, worklist);
		}
		sort_unique(&mut gathered);
		gathered
	}

	/// The initial states, sorted (libmata's `StateSet` of the initial states).
	fn sorted_initial(&self) -> Vec<State> {
		let mut initial = self.initial.as_slice().to_vec();
		initial.sort_unstable();
		initial
	}

	/// The states reached by `word`, sorted; with `use_epsilon`, closed over [`EPSILON`] before and after
	/// every symbol (libmata's `Nfa::read_word`).
	#[must_use]
	pub fn read_word(&self, word: &[Symbol], use_epsilon: bool) -> Vec<State> {
		let mut workspace = PostWorkspace::new();
		let mut current = self.sorted_initial();
		if use_epsilon {
			current = self.post_with_workspace(
				&current,
				EPSILON,
				EpsilonClosureOpt::Before,
				&mut workspace,
			);
		}
		let opt = if use_epsilon {
			EpsilonClosureOpt::After
		} else {
			EpsilonClosureOpt::None
		};
		for &symbol in word {
			current = self.post_with_workspace(&current, symbol, opt, &mut workspace);
			if current.is_empty() {
				break;
			}
		}
		current
	}

	/// The state reached by `word` from the first initial state, following the first target of every
	/// transition (libmata's `Nfa::read_word_det`).
	#[must_use]
	pub fn read_word_det(&self, word: &[Symbol]) -> Option<State> {
		let mut state = self.initial.iter().next()?;
		for &symbol in word {
			state = *self.delta.state_post(state).find(symbol)?.targets.first()?;
		}
		Some(state)
	}

	/// Whether a final state is among `states`.
	fn holds_final(&self, states: &[State]) -> bool {
		states.iter().any(|&state| self.final_.contains(state))
	}

	/// Whether `word` is accepted; with `use_epsilon`, over the epsilon closures (libmata's
	/// `Nfa::is_in_lang` without `match_prefix`).
	#[must_use]
	pub fn is_in_lang(&self, word: &[Symbol], use_epsilon: bool) -> bool {
		if !use_epsilon && self.initial.len() == 1 {
			// While every post has one target, the run is unique; on the first nondeterministic post the
			// subset walk continues from the state reached.
			let mut state = self.initial.as_slice()[0];
			let mut prefix_len = 0;
			while prefix_len < word.len() {
				let Some(symbol_post) = self.delta.state_post(state).find(word[prefix_len]) else {
					return false;
				};
				if symbol_post.targets.len() > 1 {
					break;
				}
				let Some(&target) = symbol_post.targets.first() else {
					return false;
				};
				state = target;
				prefix_len += 1;
			}
			if prefix_len == word.len() {
				return self.final_.contains(state);
			}
			let mut workspace = PostWorkspace::new();
			let mut current = vec![state];
			for &symbol in &word[prefix_len..] {
				current = self.post_with_workspace(
					&current,
					symbol,
					EpsilonClosureOpt::None,
					&mut workspace,
				);
				if current.is_empty() {
					return false;
				}
			}
			return self.holds_final(&current);
		}
		self.holds_final(&self.read_word(word, use_epsilon))
	}

	/// Whether a prefix of `word` is accepted (libmata's `Nfa::is_in_lang_prefix`).
	#[must_use]
	pub fn is_in_lang_prefix(&self, word: &[Symbol], use_epsilon: bool) -> bool {
		let mut workspace = PostWorkspace::new();
		let mut current = self.sorted_initial();
		if use_epsilon {
			current = self.post_with_workspace(
				&current,
				EPSILON,
				EpsilonClosureOpt::Before,
				&mut workspace,
			);
		}
		let opt = if use_epsilon {
			EpsilonClosureOpt::After
		} else {
			EpsilonClosureOpt::None
		};
		for &symbol in word {
			if self.holds_final(&current) {
				return true;
			}
			current = self.post_with_workspace(&current, symbol, opt, &mut workspace);
			if current.is_empty() {
				return false;
			}
		}
		self.holds_final(&current)
	}

	/// The word along `path`, taking at each step the smallest symbol with the next state as a target, or
	/// `None` when two consecutive states are not connected (libmata's `Nfa::get_word_for_path`, whose
	/// `false` flag is `None`).
	#[must_use]
	pub fn get_word_for_path(&self, path: &[State]) -> Option<Word> {
		let mut word = Word::with_capacity(path.len().saturating_sub(1));
		for step in path.windows(2) {
			let (source, target) = (step[0], step[1]);
			let symbol_post = self
				.delta
				.state_post(source)
				.iter()
				.find(|symbol_post| symbol_post.targets.contains(target))?;
			word.push(symbol_post.symbol);
		}
		Some(word)
	}

	/// The length of a shortest path from each state to a final state, or `State::MAX`; one entry more
	/// than states (libmata's `distances_to_final`).
	#[must_use]
	pub fn distances_to_final(&self) -> Vec<State> {
		distances_to_final(self)
	}

	/// A shortest accepting run from `state`, following at each step the first transition, by symbol and
	/// target, that gets closer to a final state (libmata's `Nfa::get_shortest_accepting_run_from_state`).
	///
	/// # Panics
	///
	/// When `state` cannot reach a final state by `distances_to_final`; libmata loops forever then.
	#[must_use]
	pub fn get_shortest_accepting_run_from_state(
		&self,
		mut state: State,
		distances_to_final: &[State],
	) -> Run {
		let mut run = Run {
			word: Word::new(),
			path: vec![state],
		};
		while !self.final_.contains(state) {
			let distance = distances_to_final[state as usize];
			let (symbol, target) = self
				.delta
				.state_post(state)
				.iter()
				.flat_map(|symbol_post| {
					symbol_post
						.targets
						.iter()
						.map(move |&target| (symbol_post.symbol, target))
				})
				.find(|&(_, target)| distances_to_final[target as usize] < distance)
				.expect("the state reaches a final state");
			run.word.push(symbol);
			run.path.push(target);
			state = target;
		}
		run
	}

	/// Every accepted word of length at most `max_length` (libmata's `Nfa::get_words`).
	#[must_use]
	pub fn get_words(&self, max_length: usize) -> BTreeSet<Word> {
		let distances = FinalDistances::of(self);
		let mut search = WordSearch::new(self, max_length, None);
		let mut words = BTreeSet::new();
		while search.next(&distances) {
			words.insert(search.word.clone());
		}
		words
	}

	/// The accepted words of length at most `max_length` (unbounded with `None`) in shortlex order, found
	/// lazily, length by length (libmata's `Nfa::get_words_lazy`).
	#[must_use]
	pub fn get_words_lazy(&self, max_length: Option<usize>) -> WordsLazy<'_> {
		WordsLazy {
			distances: FinalDistances::of(self),
			search: WordSearch::new(self, max_length.unwrap_or(usize::MAX), Some(0)),
			length: 0,
			length_max: max_length.unwrap_or(usize::MAX),
			done: false,
		}
	}

	/// A shortest accepting run in transition count, or `None` if the language is empty.
	/// The word contains the transition labels, including epsilon.
	///
	/// # Panics
	///
	/// If the reconstructed path contains a pair of states with no transition between them.
	#[must_use]
	pub fn get_accepting_run(&self) -> Option<Run> {
		let num_states = self.num_states();
		let mut predecessors = vec![State::MAX; num_states];
		let mut worklist = Vec::new();
		for state in &self.initial {
			if (state as usize) < num_states && predecessors[state as usize] == State::MAX {
				predecessors[state as usize] = state;
				worklist.push(state);
			}
		}
		let mut head = 0;
		while let Some(&state) = worklist.get(head) {
			head += 1;
			if self.final_.contains(state) {
				let mut path = vec![state];
				let mut at = state;
				while predecessors[at as usize] != at {
					at = predecessors[at as usize];
					path.push(at);
				}
				path.reverse();
				let word = self
					.get_word_for_path(&path)
					.expect("an accepting path has symbols");
				return Some(Run { word, path });
			}
			for symbol_post in self.delta.state_post(state).iter() {
				for &target in &symbol_post.targets {
					if predecessors[target as usize] == State::MAX {
						predecessors[target as usize] = state;
						worklist.push(target);
					}
				}
			}
		}
		None
	}

	/// Some accepted word, found by a depth-first search; symbols at or above `first_epsilon` are left out
	/// (libmata's `Nfa::get_word`).
	#[must_use]
	pub fn get_word(&self, first_epsilon: Option<Symbol>) -> Option<Word> {
		/// A state post under search: the post, the current symbol post, and the current target.
		struct Frame<'a> {
			post: &'a [SymbolPost],
			symbol_post: usize,
			target: usize,
		}

		if self.initial.is_empty() || self.final_.is_empty() {
			return None;
		}
		if self.holds_final(self.initial.as_slice()) {
			return Some(Word::new());
		}
		let mut searched = vec![false; self.num_states()];
		let mut worklist: Vec<Frame<'_>> = Vec::new();
		let mut final_found = false;
		for initial_state in &self.initial {
			if searched[initial_state as usize] {
				continue;
			}
			searched[initial_state as usize] = true;
			let post = self.delta.state_post(initial_state).as_slice();
			// The first symbol post with an unsearched target, at that target.
			let mut symbol_post = 0;
			while worklist.is_empty() && symbol_post < post.len() {
				let targets = &post[symbol_post].targets;
				match targets
					.iter()
					.position(|&target| !searched[target as usize])
				{
					Some(target) => worklist.push(Frame {
						post,
						symbol_post,
						target,
					}),
					None => symbol_post += 1,
				}
			}
			while let Some(frame) = worklist.last_mut() {
				if frame.symbol_post == frame.post.len() {
					worklist.pop();
					if let Some(previous) = worklist.last_mut() {
						previous.target += 1;
					}
					continue;
				}
				let targets = &frame.post[frame.symbol_post].targets;
				let Some(&target) = targets.get(frame.target) else {
					frame.symbol_post += 1;
					frame.target = 0;
					continue;
				};
				if searched[target as usize] {
					frame.target += 1;
					continue;
				}
				if self.final_.contains(target) {
					final_found = true;
					break;
				}
				searched[target as usize] = true;
				let target_post = self.delta.state_post(target).as_slice();
				if target_post.is_empty() {
					frame.target += 1;
				} else {
					worklist.push(Frame {
						post: target_post,
						symbol_post: 0,
						target: 0,
					});
				}
			}
			if final_found {
				break;
			}
		}
		if !final_found {
			return None;
		}
		Some(
			worklist
				.iter()
				.map(|frame| frame.post[frame.symbol_post].symbol)
				.filter(|&symbol| first_epsilon.is_none_or(|epsilon| symbol < epsilon))
				.collect(),
		)
	}

	/// An accepted word with the fewest symbols below `first_epsilon`, found by a 0-1 breadth-first search
	/// in which the transitions at or above `first_epsilon` cost nothing (libmata's `Nfa::get_shortest_word`).
	#[must_use]
	pub fn get_shortest_word(&self, first_epsilon: Option<Symbol>) -> Option<Word> {
		if self.initial.is_empty() || self.final_.is_empty() {
			return None;
		}
		let n = self.num_states();
		let mut worklist: VecDeque<State> = VecDeque::new();
		let mut distance = vec![UNSEEN; n];
		let mut finalized = vec![false; n];
		// The predecessor state and the symbol of the transition from it.
		let mut predecessor: Vec<(State, Symbol)> = vec![(0, 0); n];
		for initial_state in &self.initial {
			distance[initial_state as usize] = 0;
			predecessor[initial_state as usize] = (initial_state, 0);
			worklist.push_back(initial_state);
			if self.final_.contains(initial_state) {
				return Some(Word::new());
			}
		}
		while let Some(state) = worklist.pop_front() {
			if finalized[state as usize] {
				continue;
			}
			finalized[state as usize] = true;
			// Finalized rather than returned on discovery: an epsilon path can still reach another final
			// state for free.
			if self.final_.contains(state) {
				let mut word = Word::new();
				let mut backtrack = state;
				while predecessor[backtrack as usize].0 != backtrack {
					let (previous, symbol) = predecessor[backtrack as usize];
					if first_epsilon.is_none_or(|epsilon| symbol < epsilon) {
						word.push(symbol);
					}
					backtrack = previous;
				}
				word.reverse();
				return Some(word);
			}
			for symbol_post in self.delta.state_post(state).iter() {
				let is_epsilon = first_epsilon.is_some_and(|epsilon| symbol_post.symbol >= epsilon);
				let next_distance = distance[state as usize] + u64::from(!is_epsilon);
				for &target in &symbol_post.targets {
					let index = target as usize;
					if finalized[index]
						|| (distance[index] != UNSEEN && distance[index] <= next_distance)
					{
						continue;
					}
					distance[index] = next_distance;
					predecessor[index] = (state, symbol_post.symbol);
					if is_epsilon {
						worklist.push_front(target);
					} else {
						worklist.push_back(target);
					}
				}
			}
		}
		None
	}
}

/// How far every state is from acceptance (libmata's `FinalDistances` of the word search).
#[derive(Debug)]
struct FinalDistances {
	/// The length of a shortest word from each state to a final state, or `State::MAX`.
	distances: Vec<State>,
	/// Whether each state has a transition to a state from which a final state is reachable.
	extendable: Vec<bool>,
}

impl FinalDistances {
	fn of(nfa: &Nfa) -> Self {
		let distances = distances_to_final(nfa);
		let extendable = (0..nfa.num_states() as State)
			.map(|state| {
				nfa.delta.state_post(state).iter().any(|symbol_post| {
					symbol_post
						.targets
						.iter()
						.any(|&target| distances[target as usize] != State::MAX)
				})
			})
			.collect();
		FinalDistances {
			distances,
			extendable,
		}
	}
}

/// The search behind [`Nfa::get_words`] and [`Nfa::get_words_lazy`] (libmata's `WordSearch`): depth-first
/// over macrostates in lexicographic order of words, keeping only the states that can still reach a final
/// state within the length bound.
#[derive(Debug)]
struct WordSearch<'a> {
	nfa: &'a Nfa,
	max_length: usize,
	length_bound: Option<usize>,
	/// The word of the current node; its length is the depth.
	word: Word,
	/// The macrostate of the node being entered.
	macrostate: Vec<State>,
	/// One synchronized iterator per depth; the first `num_frames` are active.
	frames: Vec<SyncIter<'a>>,
	num_frames: usize,
	started: bool,
	cut_off: bool,
}

impl<'a> WordSearch<'a> {
	fn new(nfa: &'a Nfa, max_length: usize, length_bound: Option<usize>) -> Self {
		WordSearch {
			nfa,
			max_length,
			length_bound,
			word: Word::new(),
			macrostate: Vec::new(),
			frames: Vec::new(),
			num_frames: 0,
			started: false,
			cut_off: false,
		}
	}

	/// Starts the search anew with the bound `length_bound`, keeping the buffers.
	fn restart(&mut self, length_bound: Option<usize>) {
		self.length_bound = length_bound;
		self.word.clear();
		self.num_frames = 0;
		self.started = false;
		self.cut_off = false;
	}

	/// Moves to the next accepted word, in `self.word`; returns whether there is one.
	fn next(&mut self, distances: &FinalDistances) -> bool {
		if !self.started {
			self.started = true;
			let initial = self.nfa.sorted_initial();
			if self.keep_live_states(distances, &initial, 0) && self.enter(distances) {
				return true;
			}
		}
		while self.num_frames > 0 {
			let depth = self.num_frames - 1;
			self.word.truncate(depth);
			let frame = &mut self.frames[depth];
			if !frame.advance() {
				self.num_frames -= 1;
				continue;
			}
			let targets = frame.unify_targets();
			let symbol = frame.symbol();
			if !self.keep_live_states(distances, &targets, self.num_frames) {
				continue;
			}
			self.word.push(symbol);
			if self.enter(distances) {
				return true;
			}
		}
		false
	}

	/// Keeps in the macrostate the `states` that can still be accepted within the bound after a word of
	/// `length`; returns whether any is left.
	fn keep_live_states(
		&mut self,
		distances: &FinalDistances,
		states: &[State],
		length: usize,
	) -> bool {
		self.macrostate.clear();
		for &state in states {
			let distance = distances.distances[state as usize];
			if distance == State::MAX {
				continue;
			}
			if let Some(bound) = self.length_bound
				&& distance as usize > bound - length
			{
				self.cut_off = true;
				continue;
			}
			self.macrostate.push(state);
		}
		!self.macrostate.is_empty()
	}

	/// Enters the node of the word and the macrostate; returns whether the word is to be reported.
	fn enter(&mut self, distances: &FinalDistances) -> bool {
		let length = self.word.len();
		if length < self.max_length {
			if self.length_bound == Some(length) {
				// Every successor is longer than the bound; only record whether there is one.
				if self
					.macrostate
					.iter()
					.any(|&state| distances.extendable[state as usize])
				{
					self.cut_off = true;
				}
			} else {
				if self.frames.len() <= self.num_frames {
					self.frames.push(SyncIter::new());
				}
				let frame = &mut self.frames[self.num_frames];
				frame.reset();
				for &state in &self.macrostate {
					frame.push(self.nfa.delta.state_post(state));
				}
				self.num_frames += 1;
			}
		}
		self.nfa.holds_final(&self.macrostate)
			&& self.length_bound.is_none_or(|bound| length == bound)
	}
}

/// The iterator of [`Nfa::get_words_lazy`]: every length is searched in its own bounded depth-first pass,
/// so the words come in shortlex order and the iterator ends once no longer word can be accepted.
#[derive(Debug)]
pub struct WordsLazy<'a> {
	distances: FinalDistances,
	search: WordSearch<'a>,
	length: usize,
	length_max: usize,
	done: bool,
}

impl Iterator for WordsLazy<'_> {
	type Item = Word;

	fn next(&mut self) -> Option<Word> {
		while !self.done {
			if self.search.next(&self.distances) {
				return Some(self.search.word.clone());
			}
			if !self.search.cut_off || self.length >= self.length_max {
				self.done = true;
			} else {
				self.length += 1;
				self.search.restart(Some(self.length));
			}
		}
		None
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The automaton of `transitions` with the initial and final states given.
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
		aut.delta.grow_to(aut.num_states());
		aut
	}

	#[test]
	fn closure_over_custom_epsilons() {
		let aut = nfa(
			&[0],
			&[4],
			&[(0, 7, 1), (1, 8, 2), (2, 7, 0), (2, 1, 3), (3, EPSILON, 4)],
		);
		assert_eq!(aut.epsilon_closure(&[0], &[7]), vec![0, 1]);
		assert_eq!(aut.epsilon_closure(&[0], &[7, 8]), vec![0, 1, 2]);
		assert_eq!(aut.epsilon_closure(&[3], &[EPSILON]), vec![3, 4]);
		// No symbols selected: no closure, as in libmata.
		assert_eq!(aut.epsilon_closure(&[0], &[]), vec![0]);
	}

	#[test]
	fn posts_with_closures() {
		// The example of libmata's `EpsilonClosureOpt`: 0 -ε-> 1 -a-> 2 -ε-> 3.
		let aut = nfa(&[0], &[3], &[(0, EPSILON, 1), (1, 1, 2), (2, EPSILON, 3)]);
		assert_eq!(
			aut.post(&[0], 1, EpsilonClosureOpt::None),
			Vec::<State>::new()
		);
		assert_eq!(aut.post(&[0], 1, EpsilonClosureOpt::Before), vec![2]);
		assert_eq!(
			aut.post(&[0], 1, EpsilonClosureOpt::After),
			Vec::<State>::new()
		);
		assert_eq!(
			aut.post(&[0], 1, EpsilonClosureOpt::BeforeAndAfter),
			vec![2, 3]
		);
		assert_eq!(aut.post(&[0], EPSILON, EpsilonClosureOpt::None), vec![1]);
		assert_eq!(
			aut.post(&[0], EPSILON, EpsilonClosureOpt::After),
			vec![0, 1]
		);
		assert!(aut.is_in_lang(&[1], true));
		assert!(!aut.is_in_lang(&[1], false));
		assert_eq!(aut.read_word(&[], true), vec![0, 1]);
	}

	#[test]
	fn workspace_reuse_across_automata_and_large_closures() {
		// An epsilon chain 0 -ε-> 1 ... -ε-> 39 with 39 -a-> 0: the closure outgrows the one-off table.
		let mut chain: Vec<(State, Symbol, State)> = (0..39).map(|q| (q, EPSILON, q + 1)).collect();
		chain.push((39, 1, 0));
		let big = nfa(&[0], &[39], &chain);
		let small = nfa(&[0], &[3], &[(0, EPSILON, 1), (1, 1, 2), (2, EPSILON, 3)]);
		let all: Vec<State> = (0..40).collect();
		assert_eq!(big.epsilon_closure(&[0], &[EPSILON]), all);
		assert_eq!(big.post(&[39], 1, EpsilonClosureOpt::After), all);
		let mut workspace = PostWorkspace::new();
		for _ in 0..2 {
			for aut in [&big, &small] {
				for states in [&[0][..], &[1, 2], &[39]] {
					assert_eq!(
						aut.epsilon_closure_with_workspace(states, &[EPSILON], &mut workspace),
						aut.epsilon_closure(states, &[EPSILON])
					);
					for opt in [
						EpsilonClosureOpt::None,
						EpsilonClosureOpt::Before,
						EpsilonClosureOpt::After,
						EpsilonClosureOpt::BeforeAndAfter,
					] {
						for symbol in [1, EPSILON] {
							assert_eq!(
								aut.post_with_workspace(states, symbol, opt, &mut workspace),
								aut.post(states, symbol, opt)
							);
						}
					}
				}
			}
		}
		assert_eq!(
			small.post_with_workspace(&[0], 1, EpsilonClosureOpt::BeforeAndAfter, &mut workspace),
			vec![2, 3]
		);
	}

	#[test]
	fn empty_word_and_multiple_initial_states() {
		let aut = nfa(&[2, 0], &[3], &[(0, 1, 1), (2, 1, 1), (2, 1, 3), (1, 2, 3)]);
		assert!(!aut.is_in_lang(&[], false));
		assert!(aut.is_in_lang(&[1], false));
		assert!(aut.is_in_lang(&[1, 2], false));
		assert_eq!(aut.read_word(&[1], false), vec![1, 3]);
		assert_eq!(aut.read_word(&[], false), vec![0, 2]);
		// The first initial state of the dense order, and the first target.
		assert_eq!(aut.read_word_det(&[1]), Some(1));
		assert_eq!(aut.read_word_det(&[2]), None);
		assert_eq!(aut.get_shortest_word(None), Some(vec![1]));
		let accepting_initial = nfa(&[0, 1], &[1], &[]);
		assert_eq!(accepting_initial.get_word(None), Some(vec![]));
		assert_eq!(accepting_initial.get_shortest_word(None), Some(vec![]));
		assert!(accepting_initial.is_in_lang(&[], false));
		assert!(accepting_initial.is_in_lang_prefix(&[5, 5], false));
		assert_eq!(accepting_initial.get_words(3), BTreeSet::from([vec![]]));
		let empty = nfa(&[], &[0], &[]);
		assert_eq!(empty.get_word(None), None);
		assert_eq!(empty.get_shortest_word(None), None);
		assert!(!empty.is_in_lang(&[], false));
		assert_eq!(empty.read_word_det(&[]), None);
	}

	#[test]
	fn loops_and_prefixes() {
		// (ab)*: an accepting loop.
		let aut = nfa(&[0], &[0], &[(0, 1, 1), (1, 2, 0)]);
		assert!(aut.is_in_lang(&[1, 2, 1, 2], false));
		assert!(!aut.is_in_lang(&[1, 2, 1], false));
		assert!(aut.is_in_lang_prefix(&[1, 2, 1], false));
		assert!(aut.is_in_lang_prefix(&[3], false));
		let nonempty = nfa(&[0], &[2], &[(0, 1, 1), (1, 2, 0), (1, 3, 2)]);
		assert!(!nonempty.is_in_lang_prefix(&[1, 2, 2], false));
		assert!(nonempty.is_in_lang_prefix(&[1, 3, 3], false));
		let words: Vec<Word> = aut.get_words_lazy(Some(6)).collect();
		assert_eq!(
			words,
			vec![vec![], vec![1, 2], vec![1, 2, 1, 2], vec![1, 2, 1, 2, 1, 2]]
		);
		assert_eq!(aut.get_words(6), words.iter().cloned().collect());
		assert_eq!(aut.get_words_lazy(None).take(3).count(), 3);
	}

	#[test]
	fn lazy_words_are_shortlex_and_end_on_finite_languages() {
		let aut = nfa(
			&[0],
			&[3, 2],
			&[(0, 2, 1), (0, 1, 2), (1, 1, 3), (2, 1, 3), (2, 2, 2)],
		);
		let lazy: Vec<Word> = aut.get_words_lazy(Some(4)).collect();
		let mut shortlex = lazy.clone();
		shortlex.sort_by(|lhs, rhs| lhs.len().cmp(&rhs.len()).then_with(|| lhs.cmp(rhs)));
		assert_eq!(lazy, shortlex);
		assert_eq!(aut.get_words(4), lazy.iter().cloned().collect());
		let finite = nfa(&[0], &[2], &[(0, 1, 1), (1, 2, 2), (0, 3, 2), (1, 4, 3)]);
		assert_eq!(
			finite.get_words_lazy(None).collect::<Vec<_>>(),
			vec![vec![3], vec![1, 2]]
		);
	}

	#[test]
	fn witnesses_replay() {
		let aut = nfa(
			&[0, 5],
			&[4],
			&[
				(0, 3, 1),
				(1, 1, 1),
				(1, 2, 2),
				(2, EPSILON, 3),
				(3, 1, 4),
				(0, 2, 3),
				(5, 9, 5),
			],
		);
		let word = aut.get_word(Some(EPSILON)).expect("nonempty");
		assert!(aut.is_in_lang(&word, true));
		let shortest = aut.get_shortest_word(Some(EPSILON)).expect("nonempty");
		assert_eq!(shortest, vec![2, 1]);
		assert!(aut.is_in_lang(&shortest, true));
		for word in aut.get_words(4) {
			assert!(aut.is_in_lang(&word, false));
		}
		let distances = aut.distances_to_final();
		let run = aut.get_shortest_accepting_run_from_state(0, &distances);
		assert_eq!(run.word.len(), distances[0] as usize);
		assert!(aut.final_.contains(*run.path.last().expect("a path")));
		assert_eq!(aut.get_word_for_path(&run.path), Some(run.word.clone()));
		assert!(aut.is_in_lang(&run.word, false));
		assert_eq!(aut.get_word_for_path(&[0, 4]), None);
		assert_eq!(aut.get_word_for_path(&[]), Some(vec![]));
		assert_eq!(aut.get_word_for_path(&[7]), Some(vec![]));
	}
}
