//! Word queries, membership and interval-word enumeration.

use std::borrow::Cow;
use std::collections::{BTreeSet, VecDeque};

use crate::nfaintv::{AlphabetPartition, Interval, IntervalPostEntry, NfaIntv};
pub use crate::ops::word::EpsilonClosureOpt;
use crate::ops::word::PostWorkspace;
use crate::{EPSILON, Run, SmallStateSet, State, Symbol, Word};

fn close_over(aut: &NfaIntv, states: &mut Vec<State>, epsilons: &[Symbol]) {
	let mut seen = vec![false; aut.num_states()];
	let mut worklist = Vec::new();
	for &state in states.iter() {
		if state as usize >= seen.len() {
			seen.resize(state as usize + 1, false);
		}
		if !std::mem::replace(&mut seen[state as usize], true) {
			worklist.push(state);
		}
	}
	while let Some(state) = worklist.pop() {
		for &epsilon in epsilons {
			for &target in aut.post(state, epsilon) {
				if target as usize >= seen.len() {
					seen.resize(target as usize + 1, false);
				}
				if !std::mem::replace(&mut seen[target as usize], true) {
					states.push(target);
					worklist.push(target);
				}
			}
		}
	}
}

fn sorted_unique(states: &mut Vec<State>) {
	states.sort_unstable();
	states.dedup();
}

impl NfaIntv {
	/// The states reachable from `states` over any of `epsilons`, sorted and unique.
	#[must_use]
	pub fn mk_epsilon_closure(&self, states: &[State], epsilons: &[Symbol]) -> Vec<State> {
		let mut result = states.to_vec();
		close_over(self, &mut result, epsilons);
		sorted_unique(&mut result);
		result
	}

	/// The states reached from `states` over `symbol`, with the requested epsilon closures.
	#[must_use]
	pub fn post_states(
		&self,
		states: &[State],
		symbol: Symbol,
		closure: EpsilonClosureOpt,
	) -> Vec<State> {
		let mut sources = states.to_vec();
		if closure.closes_before() {
			close_over(self, &mut sources, &[EPSILON]);
		}
		let mut result = if symbol == EPSILON && closure != EpsilonClosureOpt::None {
			states.to_vec()
		} else {
			Vec::new()
		};
		for state in sources {
			if let Some(targets) = self.delta[state].find(symbol) {
				result.extend_from_slice(targets);
			}
		}
		if closure.closes_after() {
			close_over(self, &mut result, &[EPSILON]);
		}
		sorted_unique(&mut result);
		result
	}

	/// The states reached by `word`; with `use_epsilon`, closed before and after every symbol.
	#[must_use]
	pub fn read_word(&self, word: &[Symbol], use_epsilon: bool) -> Vec<State> {
		let mut current: Vec<_> = self.initial.iter().collect();
		current.sort_unstable();
		if use_epsilon {
			current = self.post_states(&current, EPSILON, EpsilonClosureOpt::Before);
		}
		let closure = if use_epsilon {
			EpsilonClosureOpt::After
		} else {
			EpsilonClosureOpt::None
		};
		for &symbol in word {
			current = self.post_states(&current, symbol, closure);
			if current.is_empty() {
				break;
			}
		}
		current
	}

	/// The state reached from the first initial state by taking the first target of each transition.
	#[must_use]
	pub fn read_word_det(&self, word: &[Symbol]) -> Option<State> {
		let mut state = *self.initial.as_slice().first()?;
		for &symbol in word {
			state = *self.post(state, symbol).first()?;
		}
		Some(state)
	}

	/// Whether `word` is accepted, optionally treating epsilon as the empty word.
	#[must_use]
	pub fn is_in_lang(&self, word: &[Symbol], use_epsilon: bool) -> bool {
		self.read_word(word, use_epsilon)
			.into_iter()
			.any(|state| self.final_.contains(state))
	}

	/// Whether a prefix of `word` is accepted.
	#[must_use]
	pub fn is_in_lang_prefix(&self, word: &[Symbol], use_epsilon: bool) -> bool {
		let mut current: Vec<_> = self.initial.iter().collect();
		current.sort_unstable();
		if use_epsilon {
			current = self.post_states(&current, EPSILON, EpsilonClosureOpt::Before);
		}
		let closure = if use_epsilon {
			EpsilonClosureOpt::After
		} else {
			EpsilonClosureOpt::None
		};
		for &symbol in word {
			if current.iter().any(|&state| self.final_.contains(state)) {
				return true;
			}
			current = self.post_states(&current, symbol, closure);
			if current.is_empty() {
				return false;
			}
		}
		current.iter().any(|&state| self.final_.contains(state))
	}

	/// A word along `path`, taking the lowest symbol of the first interval leading to each next state.
	#[must_use]
	pub fn get_word_for_path(&self, path: &[State]) -> Option<Word> {
		let mut word = Word::with_capacity(path.len().saturating_sub(1));
		for step in path.windows(2) {
			let entry = self.delta[step[0]]
				.iter()
				.find(|entry| entry.targets.contains(step[1]))?;
			word.push(entry.interval.lo);
		}
		Some(word)
	}

	/// A shortest accepting run from `state` according to precomputed distances to final states.
	///
	/// # Panics
	/// When `state` cannot reach a final state according to `distances_to_final`.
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
			let (symbol, target) = self.delta[state]
				.iter()
				.flat_map(|entry| {
					entry
						.targets
						.iter()
						.map(move |&target| (entry.interval.lo, target))
				})
				.find(|&(_, target)| distances_to_final[target as usize] < distance)
				.expect("the state reaches a final state");
			run.word.push(symbol);
			run.path.push(target);
			state = target;
		}
		run
	}

	/// Accepted words as elementary intervals, without enumerating their concrete symbols.
	#[must_use]
	pub fn get_words(&self, max_length: usize) -> BTreeSet<Vec<Interval>> {
		let mut search = IntervalWordSearch::new(Cow::Borrowed(self), max_length, Some(0));
		let mut length = 0;
		let mut done = false;
		let mut words = BTreeSet::new();
		while let Some(word) = next_word(&mut search, &mut length, max_length, &mut done) {
			words.insert(word);
		}
		words
	}

	/// Lazy shortlex interval words over the native interval posts.
	#[must_use]
	pub fn get_words_lazy(&self, max_length: Option<usize>) -> NfaIntvWordsLazy {
		NfaIntvWordsLazy::new(self, max_length)
	}

	/// Some accepted word, found by a depth-first search directly over interval posts; symbols at or above
	/// `first_epsilon` are left out.
	#[must_use]
	pub fn get_word(&self, first_epsilon: Option<Symbol>) -> Option<Word> {
		struct Frame<'a> {
			entries: &'a [IntervalPostEntry],
			entry: usize,
			target: usize,
		}

		if self.initial.is_empty() || self.final_.is_empty() {
			return None;
		}
		if self.initial.iter().any(|state| self.final_.contains(state)) {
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
			let entries = self.delta[initial_state].entries();
			let mut entry = 0;
			while worklist.is_empty() && entry < entries.len() {
				let targets = &entries[entry].targets;
				match targets
					.iter()
					.position(|&target| !searched[target as usize])
				{
					Some(target) => worklist.push(Frame {
						entries,
						entry,
						target,
					}),
					None => entry += 1,
				}
			}
			while let Some(frame) = worklist.last_mut() {
				if frame.entry == frame.entries.len() {
					worklist.pop();
					if let Some(previous) = worklist.last_mut() {
						previous.target += 1;
					}
					continue;
				}
				let targets = &frame.entries[frame.entry].targets;
				let Some(&target) = targets.get(frame.target) else {
					frame.entry += 1;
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
				let target_entries = self.delta[target].entries();
				if target_entries.is_empty() {
					frame.target += 1;
				} else {
					worklist.push(Frame {
						entries: target_entries,
						entry: 0,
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
				.map(|frame| frame.entries[frame.entry].interval.lo)
				.filter(|&symbol| first_epsilon.is_none_or(|epsilon| symbol < epsilon))
				.collect(),
		)
	}

	/// Some accepted word with the fewest labels below `first_epsilon`, found by a 0-1 breadth-first search
	/// directly over interval posts. Only the first ordinary and first omitted symbol of an entry can improve
	/// a distance.
	#[must_use]
	pub fn get_shortest_word(&self, first_epsilon: Option<Symbol>) -> Option<Word> {
		if self.initial.is_empty() || self.final_.is_empty() {
			return None;
		}
		let n = self.num_states();
		let mut worklist = VecDeque::new();
		let mut distance = vec![u64::MAX; n];
		let mut finalized = vec![false; n];
		let mut predecessor = vec![(0, 0); n];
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
			// An omitted-symbol path can still reach another final state for free.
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
			for entry in self.delta[state].entries() {
				let mut relax = |symbol: Symbol, is_epsilon: bool, targets: &[State]| {
					let next_distance = distance[state as usize] + u64::from(!is_epsilon);
					for &target in targets {
						let index = target as usize;
						if finalized[index]
							|| (distance[index] != u64::MAX && distance[index] <= next_distance)
						{
							continue;
						}
						distance[index] = next_distance;
						predecessor[index] = (state, symbol);
						if is_epsilon {
							worklist.push_front(target);
						} else {
							worklist.push_back(target);
						}
					}
				};
				if first_epsilon.is_none_or(|epsilon| entry.interval.lo < epsilon) {
					relax(entry.interval.lo, false, entry.targets.as_slice());
				}
				if let Some(epsilon) = first_epsilon
					&& entry.interval.hi >= epsilon
				{
					relax(
						entry.interval.lo.max(epsilon),
						true,
						entry.targets.as_slice(),
					);
				}
			}
		}
		None
	}

	/// A rejected word over `alphabet`, or the used intervals when it is empty.
	#[must_use]
	pub fn get_word_from_complement(&self, alphabet: &[Interval]) -> Option<Word> {
		super::universal::rejected_word(self, alphabet)
	}

	/// Whether this is a minimal deterministic automaton of its language.
	#[must_use]
	pub fn is_minimal(&self) -> bool {
		super::reduce::is_minimal(self)
	}
}

#[derive(Debug)]
struct FinalDistances {
	distances: Vec<State>,
	extendable: Vec<bool>,
}

impl FinalDistances {
	fn of(aut: &NfaIntv) -> Self {
		let distances =
			super::structural::distances_to_final(&aut.delta, aut.num_states(), &aut.final_);
		let extendable = (0..aut.num_states() as State)
			.map(|state| {
				aut.delta[state].entries().iter().any(|entry| {
					entry
						.targets
						.iter()
						.any(|&target| distances[target as usize] != State::MAX)
				})
			})
			.collect();
		Self {
			distances,
			extendable,
		}
	}
}

#[derive(Debug, Default)]
struct Frame {
	states: Vec<State>,
	next_piece: usize,
	targets: SmallStateSet,
}

impl Frame {
	fn reset(&mut self, states: &[State]) {
		self.states.clear();
		self.states.extend_from_slice(states);
		self.next_piece = 0;
		self.targets.clear();
	}

	fn advance(&mut self, aut: &NfaIntv, pieces: &[Interval]) -> bool {
		while self.next_piece < pieces.len() {
			let piece = pieces[self.next_piece];
			self.next_piece += 1;
			self.targets.clear();
			for &state in &self.states {
				if let Some(targets) = aut.delta[state].find(piece.lo) {
					for &target in targets {
						self.targets.insert(target);
					}
				}
			}
			if !self.targets.is_empty() {
				return true;
			}
		}
		false
	}
}

#[derive(Debug)]
struct IntervalWordSearch<'a> {
	aut: Cow<'a, NfaIntv>,
	distances: FinalDistances,
	pieces: Vec<Interval>,
	max_length: usize,
	length_bound: Option<usize>,
	word: Vec<Interval>,
	macrostate: Vec<State>,
	frames: Vec<Frame>,
	num_frames: usize,
	started: bool,
	cut_off: bool,
}

fn keep_live_states(
	distances: &FinalDistances,
	length_bound: Option<usize>,
	cut_off: &mut bool,
	macrostate: &mut Vec<State>,
	states: &[State],
	length: usize,
) -> bool {
	macrostate.clear();
	for &state in states {
		let distance = distances.distances[state as usize];
		if distance == State::MAX {
			continue;
		}
		if let Some(bound) = length_bound
			&& distance as usize > bound - length
		{
			*cut_off = true;
			continue;
		}
		macrostate.push(state);
	}
	!macrostate.is_empty()
}

impl<'a> IntervalWordSearch<'a> {
	fn new(aut: Cow<'a, NfaIntv>, max_length: usize, length_bound: Option<usize>) -> Self {
		let distances = FinalDistances::of(&aut);
		let partition = AlphabetPartition::new(&[aut.as_ref()], &[]);
		let pieces = (0..partition.size() - 1)
			.map(|number| partition.interval(number as Symbol))
			.chain(std::iter::once(partition.interval(EPSILON)))
			.collect();
		Self {
			aut,
			distances,
			pieces,
			max_length,
			length_bound,
			word: Vec::new(),
			macrostate: Vec::new(),
			frames: Vec::new(),
			num_frames: 0,
			started: false,
			cut_off: false,
		}
	}

	fn restart(&mut self, length_bound: Option<usize>) {
		self.length_bound = length_bound;
		self.word.clear();
		self.num_frames = 0;
		self.started = false;
		self.cut_off = false;
	}

	fn enter(&mut self) -> bool {
		let length = self.word.len();
		if length < self.max_length {
			if self.length_bound == Some(length) {
				if self
					.macrostate
					.iter()
					.any(|&state| self.distances.extendable[state as usize])
				{
					self.cut_off = true;
				}
			} else {
				if self.frames.len() <= self.num_frames {
					self.frames.push(Frame::default());
				}
				self.frames[self.num_frames].reset(&self.macrostate);
				self.num_frames += 1;
			}
		}
		self.macrostate
			.iter()
			.any(|&state| self.aut.final_.contains(state))
			&& self.length_bound.is_none_or(|bound| length == bound)
	}

	fn next(&mut self) -> bool {
		if !self.started {
			self.started = true;
			if keep_live_states(
				&self.distances,
				self.length_bound,
				&mut self.cut_off,
				&mut self.macrostate,
				self.aut.initial.as_slice(),
				0,
			) && self.enter()
			{
				return true;
			}
		}
		while self.num_frames > 0 {
			let depth = self.num_frames - 1;
			self.word.truncate(depth);
			if !self.frames[depth].advance(&self.aut, &self.pieces) {
				self.num_frames -= 1;
				continue;
			}
			let piece = self.pieces[self.frames[depth].next_piece - 1];
			if !keep_live_states(
				&self.distances,
				self.length_bound,
				&mut self.cut_off,
				&mut self.macrostate,
				&self.frames[depth].targets,
				self.num_frames,
			) {
				continue;
			}
			self.word.push(piece);
			if self.enter() {
				return true;
			}
		}
		false
	}
}

fn next_word(
	search: &mut IntervalWordSearch<'_>,
	length: &mut usize,
	length_max: usize,
	done: &mut bool,
) -> Option<Vec<Interval>> {
	while !*done {
		if search.next() {
			return Some(search.word.clone());
		}
		if !search.cut_off || *length >= length_max {
			*done = true;
		} else {
			*length += 1;
			search.restart(Some(*length));
		}
	}
	None
}

/// Owning shortlex interval-word iterator.
#[derive(Debug)]
pub struct NfaIntvWordsLazy {
	search: IntervalWordSearch<'static>,
	length: usize,
	length_max: usize,
	done: bool,
}

impl NfaIntvWordsLazy {
	fn new(aut: &NfaIntv, max_length: Option<usize>) -> Self {
		Self {
			search: IntervalWordSearch::new(
				Cow::Owned(aut.clone()),
				max_length.unwrap_or(usize::MAX),
				Some(0),
			),
			length: 0,
			length_max: max_length.unwrap_or(usize::MAX),
			done: false,
		}
	}
}

impl Iterator for NfaIntvWordsLazy {
	type Item = Vec<Interval>;

	fn next(&mut self) -> Option<Self::Item> {
		next_word(
			&mut self.search,
			&mut self.length,
			self.length_max,
			&mut self.done,
		)
	}
}

/// Reusable post workspace variant, matching the explicit NFA workspace API.
#[must_use]
pub fn post_with_workspace(
	aut: &NfaIntv,
	states: &[State],
	symbol: Symbol,
	closure: EpsilonClosureOpt,
	_workspace: &mut PostWorkspace,
) -> Vec<State> {
	aut.post_states(states, symbol, closure)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn shortest_witness_splits_an_interval_at_first_epsilon() {
		let mut aut = NfaIntv::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_transition(0, Interval::new(1, 10), 1);
		aut.add_transition(1, Interval::singleton(0), 2);

		assert_eq!(aut.get_word(Some(5)), Some(vec![1, 0]));
		assert_eq!(aut.get_shortest_word(None), Some(vec![1, 0]));
		assert_eq!(aut.get_shortest_word(Some(5)), Some(vec![0]));
		assert_eq!(aut.get_shortest_word(Some(1)), Some(vec![0]));
	}

	#[test]
	fn words_use_global_pieces_and_lazy_shortlex_order() {
		let mut aut = NfaIntv::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_transition(0, Interval::new(1, 3), 1);
		aut.add_transition(0, Interval::new(2, 4), 2);
		aut.add_transition(1, Interval::singleton(5), 2);
		aut.add_transition(2, Interval::singleton(5), 2);

		let one_symbol: BTreeSet<_> = [Interval::new(2, 3), Interval::singleton(4)]
			.into_iter()
			.map(|interval| vec![interval])
			.collect();
		assert_eq!(aut.get_words(1), one_symbol);
		let lazy: Vec<_> = aut.get_words_lazy(Some(2)).collect();
		assert!(lazy.windows(2).all(|pair| pair[0].len() <= pair[1].len()));
		assert_eq!(lazy.first().unwrap(), &vec![Interval::new(2, 3)]);
		assert_eq!(
			lazy.iter().cloned().collect::<BTreeSet<_>>(),
			aut.get_words(2)
		);
	}

	#[test]
	fn complement_word_treats_epsilon_as_a_letter() {
		let mut aut = NfaIntv::with_states(2);
		aut.initial.insert(0);
		aut.final_.insert(0);
		aut.add_transition(0, Interval::new(0, 1), 0);
		aut.add_transition(0, Interval::singleton(EPSILON), 1);
		let alphabet = [Interval::new(0, 1), Interval::singleton(EPSILON)];

		assert_eq!(aut.get_word_from_complement(&alphabet), Some(vec![EPSILON]));
		assert_eq!(
			aut.universality_counterexample(
				&alphabet,
				crate::ops::inclusion::UniversalityAlgorithm::Naive
			),
			None
		);
	}

	#[test]
	fn hopcroft_minimality_handles_equivalence_missing_and_epsilon() {
		let mut minimal = NfaIntv::with_states(1);
		minimal.initial.insert(0);
		minimal.final_.insert(0);
		minimal.add_transition(0, Interval::singleton(1), 0);
		assert!(minimal.is_minimal());

		let mut equivalent = NfaIntv::with_states(2);
		equivalent.initial.insert(0);
		equivalent.final_.insert(0);
		equivalent.final_.insert(1);
		equivalent.add_transition(0, Interval::singleton(1), 1);
		equivalent.add_transition(1, Interval::singleton(1), 1);
		assert!(!equivalent.is_minimal());
		let minimized =
			super::super::reduce::minimize_hopcroft(&equivalent).expect("deterministic input");
		assert_eq!(minimized.num_states(), 1);
		assert_eq!(minimized.initial.as_slice(), &[0]);
		assert_eq!(minimized.final_.as_slice(), &[0]);
		assert!(minimized.delta.contains(0, 1, 0));

		let mut incomplete = NfaIntv::with_states(2);
		incomplete.initial.insert(0);
		incomplete.final_.insert(0);
		incomplete.final_.insert(1);
		incomplete.add_transition(0, Interval::singleton(1), 1);
		assert!(incomplete.is_minimal());

		let mut epsilon = NfaIntv::with_states(2);
		epsilon.initial.insert(0);
		epsilon.final_.insert(0);
		epsilon.final_.insert(1);
		epsilon.add_transition(0, Interval::singleton(EPSILON), 1);
		assert!(epsilon.is_minimal());

		let mut empty = NfaIntv::with_states(1);
		empty.initial.insert(0);
		assert!(empty.is_minimal());
	}
}
