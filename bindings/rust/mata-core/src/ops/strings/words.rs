//! Word queries of `applications/strings/strings.cc`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fmt;

use crate::{Nfa, Nft, State, Symbol, Word};

/// The shortest words reaching a final state from each state of an NFA.
#[derive(Debug)]
pub struct ShortestWordsMap<'a> {
	aut: &'a Nfa,
	distances: Vec<State>,
}

impl<'a> ShortestWordsMap<'a> {
	/// Computes the shortest accepting distance of every state.
	#[must_use]
	pub fn new(aut: &'a Nfa) -> Self {
		Self {
			aut,
			distances: aut.distances_to_final(),
		}
	}

	/// The shortest words accepted from `state`, in lexicographic order.
	#[must_use]
	pub fn from_state(&self, state: State) -> BTreeSet<Word> {
		self.from_states(std::iter::once(state))
	}

	/// The shortest words accepted from any of `states`, in lexicographic order.
	#[must_use]
	pub fn from_states(&self, states: impl IntoIterator<Item = State>) -> BTreeSet<Word> {
		let mut shortest_length = State::MAX;
		let mut sources = BTreeSet::new();
		for state in states {
			let Some(&distance) = self.distances.get(state as usize) else {
				continue;
			};
			if distance < shortest_length {
				shortest_length = distance;
				sources.clear();
			}
			if distance == shortest_length {
				sources.insert(state);
			}
		}
		if sources.is_empty() || shortest_length == State::MAX {
			return BTreeSet::new();
		}

		let mut frontier = BTreeMap::from([(Word::new(), sources)]);
		for remaining in (1..=shortest_length).rev() {
			let mut next = BTreeMap::<Word, BTreeSet<State>>::new();
			for (prefix, current_states) in frontier {
				for source in current_states {
					for post in self.aut.delta.state_post(source).iter() {
						let mut word = prefix.clone();
						word.push(post.symbol);
						for &target in &post.targets {
							if self.distances[target as usize] == remaining - 1 {
								next.entry(word.clone()).or_default().insert(target);
							}
						}
					}
				}
			}
			frontier = next;
		}
		frontier.into_keys().collect()
	}
}

/// The shortest accepted words, in lexicographic order.
#[must_use]
pub fn get_shortest_words(nfa: &Nfa) -> BTreeSet<Word> {
	ShortestWordsMap::new(nfa).from_states(nfa.initial.iter())
}

const NO_LONGEST_WORD: State = State::MAX;

/// Longest distances of useful states, or `None` when a useful cycle makes the language infinite.
fn longest_word_lengths(nfa: &Nfa) -> Option<Vec<State>> {
	let useful = nfa.get_useful_states();
	let mut longest = vec![NO_LONGEST_WORD; nfa.num_states()];
	let mut on_stack = vec![false; nfa.num_states()];
	// (state, next symbol post, next target, best completed successor distance).
	let mut stack = Vec::<(State, usize, usize, State)>::new();
	for initial in &nfa.initial {
		if !useful[initial as usize] || longest[initial as usize] != NO_LONGEST_WORD {
			continue;
		}
		on_stack[initial as usize] = true;
		stack.push((initial, 0, 0, 0));
		while let Some(frame) = stack.last_mut() {
			let state = frame.0;
			let post = nfa.delta.state_post(state);
			let mut descend = None;
			while frame.1 < post.len() {
				let symbol_post = &post[frame.1];
				while frame.2 < symbol_post.targets.len() {
					let target = symbol_post.targets[frame.2];
					frame.2 += 1;
					if !useful[target as usize] {
						continue;
					}
					if on_stack[target as usize] {
						return None;
					}
					if longest[target as usize] == NO_LONGEST_WORD {
						descend = Some(target);
						break;
					}
					frame.3 = frame.3.max(longest[target as usize] + 1);
				}
				if descend.is_some() {
					break;
				}
				frame.1 += 1;
				frame.2 = 0;
			}
			if let Some(target) = descend {
				on_stack[target as usize] = true;
				stack.push((target, 0, 0, 0));
				continue;
			}
			let completed = frame.3;
			longest[state as usize] = completed;
			on_stack[state as usize] = false;
			stack.pop();
			if let Some(parent) = stack.last_mut() {
				parent.3 = parent.3.max(completed + 1);
			}
		}
	}
	Some(longest)
}

#[derive(Debug)]
struct LongestFrame {
	states: Vec<State>,
	post_indices: Vec<usize>,
}

impl LongestFrame {
	fn new(states: Vec<State>) -> Self {
		let post_indices = vec![0; states.len()];
		Self {
			states,
			post_indices,
		}
	}
}

/// A lexicographic iterator over the longest accepted words of a finite NFA language.
///
/// Construction checks finiteness and computes all longest distances before the first item.
#[derive(Debug)]
pub struct LongestWords<'a> {
	nfa: &'a Nfa,
	longest: Vec<State>,
	length: State,
	word: Word,
	stack: Vec<LongestFrame>,
	started: bool,
	finished: bool,
}

impl<'a> LongestWords<'a> {
	fn new(nfa: &'a Nfa, longest: Vec<State>) -> Self {
		let mut length = 0;
		let mut initial = Vec::new();
		for state in &nfa.initial {
			let state_length = longest[state as usize];
			if state_length == NO_LONGEST_WORD {
				continue;
			}
			if initial.is_empty() || state_length > length {
				initial.clear();
				length = state_length;
			}
			if state_length == length {
				initial.push(state);
			}
		}
		initial.sort_unstable();
		initial.dedup();
		let finished = initial.is_empty();
		Self {
			nfa,
			longest,
			length,
			word: Vec::with_capacity(length as usize),
			stack: Vec::new(),
			started: false,
			finished,
		}
	}
}

impl Iterator for LongestWords<'_> {
	type Item = Word;

	fn next(&mut self) -> Option<Self::Item> {
		if self.finished {
			return None;
		}
		if !self.started {
			self.started = true;
			if self.length == 0 {
				self.finished = true;
				return Some(Word::new());
			}
			let initial = self
				.nfa
				.initial
				.iter()
				.filter(|&state| self.longest[state as usize] == self.length)
				.collect::<Vec<_>>();
			self.stack.push(LongestFrame::new(initial));
		}
		while !self.stack.is_empty() {
			let depth = self.stack.len() - 1;
			let frame = self.stack.last_mut().expect("nonempty stack");
			self.word.truncate(depth);
			let mut symbol = None;
			for (&state, &post_index) in frame.states.iter().zip(&frame.post_indices) {
				if let Some(post) = self.nfa.delta.state_post(state).get(post_index) {
					symbol = Some(symbol.map_or(post.symbol, |old: Symbol| old.min(post.symbol)));
				}
			}
			let Some(symbol) = symbol else {
				self.stack.pop();
				continue;
			};
			let target_length = self.length - depth as State - 1;
			let mut targets = Vec::new();
			for (&state, post_index) in frame.states.iter().zip(&mut frame.post_indices) {
				let post = &self.nfa.delta.state_post(state)[*post_index];
				if post.symbol != symbol {
					continue;
				}
				targets.extend(
					post.targets
						.iter()
						.filter(|&&target| self.longest[target as usize] == target_length)
						.copied(),
				);
				*post_index += 1;
			}
			if targets.is_empty() {
				continue;
			}
			targets.sort_unstable();
			targets.dedup();
			self.word.push(symbol);
			if target_length == 0 {
				return Some(self.word.clone());
			}
			self.stack.push(LongestFrame::new(targets));
		}
		self.finished = true;
		None
	}
}

/// All longest accepted words, or `None` if the language is infinite.
#[must_use]
pub fn get_longest_words(nfa: &Nfa) -> Option<BTreeSet<Word>> {
	get_longest_words_lazy(nfa).map(Iterator::collect)
}

/// Lazily enumerates the longest accepted words, or returns `None` if the language is infinite.
#[must_use]
pub fn get_longest_words_lazy(nfa: &Nfa) -> Option<LongestWords<'_>> {
	longest_word_lengths(nfa).map(|longest| LongestWords::new(nfa, longest))
}

/// The one-symbol words accepted directly from an initial state to a final state.
#[must_use]
pub fn get_accepted_symbols(nfa: &Nfa) -> BTreeSet<Symbol> {
	let mut accepted = BTreeSet::new();
	for initial in &nfa.initial {
		for post in nfa.delta.state_post(initial).iter() {
			if post
				.targets
				.iter()
				.any(|&target| nfa.final_.contains(target))
			{
				accepted.insert(post.symbol);
			}
		}
	}
	accepted
}

/// Pairs `(u, v)` describing exactly the accepted lengths as `u + k*v`, `k >= 0`.
#[must_use]
pub fn get_word_lengths(aut: &Nfa) -> BTreeSet<(i32, i32)> {
	let mut one_letter = aut.get_one_letter_aut(Symbol::from(b'x'));
	one_letter = crate::ops::four_russians::determinize_four_russians(&one_letter);
	one_letter.trim();
	if one_letter.num_states() == 0 {
		return BTreeSet::new();
	}
	let mut handles = vec![0i32; one_letter.num_states()];
	let mut current = one_letter.initial.iter().next();
	let mut visited = BTreeSet::new();
	let mut count = 0i32;
	let mut loop_size = 0i32;
	let mut loop_start = -1i32;
	while let Some(state) = current {
		visited.insert(state);
		handles[state as usize] = count;
		count += 1;
		current = None;
		let post = one_letter.delta.state_post(state);
		debug_assert!(post.len() <= 1);
		for symbol_post in post.iter() {
			debug_assert_eq!(symbol_post.targets.len(), 1);
			let target = symbol_post.targets[0];
			if visited.contains(&target) {
				loop_start = handles[target as usize];
				loop_size = count - loop_start;
			} else {
				current = Some(target);
			}
		}
	}
	one_letter
		.final_
		.iter()
		.map(|state| {
			let handle = handles[state as usize];
			if handle >= loop_start {
				(handle, loop_size)
			} else {
				(handle, 0)
			}
		})
		.collect()
}

/// Whether the language is exactly `{epsilon}` (where every transition consumes one letter).
#[must_use]
pub fn is_lang_eps(nfa: &Nfa) -> bool {
	let mut trimmed = nfa.clone();
	trimmed.trim();
	!trimmed.initial.is_empty()
		&& trimmed.initial.iter().all(|initial| {
			trimmed.delta.state_post(initial).is_empty() && trimmed.final_.contains(initial)
		})
}

/// Why [`get_words_of_lengths`] rejected its input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WordsOfLengthsError {
	/// The number of requested lengths differs from the number of tapes.
	LengthCount,
	/// The transducer contains jump transitions.
	JumpTransitions,
	/// The requested lengths span too many configurations to index.
	TooManyConfigurations,
}

impl fmt::Display for WordsOfLengthsError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(match self {
			Self::LengthCount => "get_words_of_lengths(): lengths must have one entry per level",
			Self::JumpTransitions => "get_words_of_lengths(): jump transitions are not supported",
			Self::TooManyConfigurations => {
				"get_words_of_lengths(): the lengths span too many configurations"
			}
		})
	}
}

impl Error for WordsOfLengthsError {}

const UNVISITED: usize = usize::MAX;
const SEARCH_ROOT: usize = usize::MAX - 1;
const DENSE_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy)]
struct SearchNode {
	prev: usize,
	symbol: Symbol,
	level: u32,
}

enum SearchNodes {
	Dense(Vec<SearchNode>),
	Sparse(HashMap<usize, SearchNode>),
}

impl SearchNodes {
	fn new(num_configs: usize) -> Self {
		if num_configs <= DENSE_LIMIT {
			Self::Dense(vec![
				SearchNode {
					prev: UNVISITED,
					symbol: crate::EPSILON,
					level: 0,
				};
				num_configs
			])
		} else {
			Self::Sparse(HashMap::new())
		}
	}

	fn visit(&mut self, config: usize, node: SearchNode) -> bool {
		match self {
			Self::Dense(nodes) => {
				if nodes[config].prev != UNVISITED {
					return false;
				}
				nodes[config] = node;
				true
			}
			Self::Sparse(nodes) => nodes.insert(config, node).is_none(),
		}
	}

	fn node(&self, config: usize) -> SearchNode {
		match self {
			Self::Dense(nodes) => nodes[config],
			Self::Sparse(nodes) => nodes[&config],
		}
	}
}

struct ConfigFrame {
	config: usize,
	counts: usize,
	level: u32,
	tape_full: bool,
	post: usize,
	target: usize,
}

fn configuration_radix(
	lengths: &[u32],
	num_states: usize,
) -> Result<(Vec<usize>, usize, usize), WordsOfLengthsError> {
	let mut radix = vec![1usize; lengths.len() + 1];
	for (level, &length) in lengths.iter().enumerate() {
		if length as usize >= UNVISITED {
			return Err(WordsOfLengthsError::TooManyConfigurations);
		}
		let span = length as usize + 1;
		if radix[level] > UNVISITED / span {
			return Err(WordsOfLengthsError::TooManyConfigurations);
		}
		radix[level + 1] = radix[level] * span;
	}
	let num_counts = radix[lengths.len()];
	if num_states > UNVISITED / num_counts {
		return Err(WordsOfLengthsError::TooManyConfigurations);
	}
	Ok((radix, num_counts, num_states * num_counts))
}

fn accepting_words(nodes: &SearchNodes, mut config: usize, num_levels: usize) -> Vec<Word> {
	let mut words = vec![Word::new(); num_levels];
	loop {
		let node = nodes.node(config);
		if node.prev == SEARCH_ROOT {
			break;
		}
		if node.symbol != crate::EPSILON {
			words[node.level as usize].push(node.symbol);
		}
		config = node.prev;
	}
	for word in &mut words {
		word.reverse();
	}
	words
}

/// One accepting tuple whose tape lengths are `lengths`, searched over `(state, tape counts)` configurations.
///
/// `DONT_CARE` is a concrete non-epsilon symbol, just as in libmata's configuration search.
///
/// # Errors
/// If the tape count differs from `lengths`, the NFT has jumps, or the configuration space cannot be indexed.
pub fn get_words_of_lengths(
	nft: &Nft,
	lengths: &[u32],
) -> Result<Option<Vec<Word>>, WordsOfLengthsError> {
	if lengths.len() != nft.levels.num_levels {
		return Err(WordsOfLengthsError::LengthCount);
	}
	if nft.contains_jump_transitions() {
		return Err(WordsOfLengthsError::JumpTransitions);
	}
	if nft.aut.initial.is_empty() || nft.aut.final_.is_empty() {
		return Ok(None);
	}
	let num_levels = lengths.len();
	let (radix, num_counts, num_configs) = configuration_radix(lengths, nft.num_states())?;
	let full_counts = num_counts - 1;
	let mut nodes = SearchNodes::new(num_configs);
	let mut stack = Vec::<ConfigFrame>::new();
	let enter = |config: usize, stack: &mut Vec<ConfigFrame>| {
		let source = (config / num_counts) as State;
		let counts = config % num_counts;
		let level = nft.levels.get(source);
		stack.push(ConfigFrame {
			config,
			counts,
			level,
			tape_full: (counts / radix[level as usize]) % (lengths[level as usize] as usize + 1)
				== lengths[level as usize] as usize,
			post: 0,
			target: 0,
		});
	};
	for initial in &nft.aut.initial {
		let config = initial as usize * num_counts;
		if !nodes.visit(
			config,
			SearchNode {
				prev: SEARCH_ROOT,
				symbol: crate::EPSILON,
				level: 0,
			},
		) {
			continue;
		}
		if full_counts == 0 && nft.aut.final_.contains(initial) {
			return Ok(Some(vec![Word::new(); num_levels]));
		}
		enter(config, &mut stack);
	}
	while let Some(frame) = stack.last_mut() {
		let post = nft
			.aut
			.delta
			.state_post((frame.config / num_counts) as State);
		while frame.post < post.len() {
			let symbol_post = &post[frame.post];
			if frame.target == symbol_post.targets.len()
				|| (symbol_post.symbol != crate::EPSILON && frame.tape_full)
			{
				frame.post += 1;
				frame.target = 0;
			} else {
				break;
			}
		}
		if frame.post == post.len() {
			stack.pop();
			continue;
		}
		let symbol_post = &post[frame.post];
		let symbol = symbol_post.symbol;
		let target = symbol_post.targets[frame.target];
		frame.target += 1;
		let new_counts = if symbol == crate::EPSILON {
			frame.counts
		} else {
			frame.counts + radix[frame.level as usize]
		};
		let new_config = target as usize * num_counts + new_counts;
		if !nodes.visit(
			new_config,
			SearchNode {
				prev: frame.config,
				symbol,
				level: frame.level,
			},
		) {
			continue;
		}
		if new_counts == full_counts && nft.aut.final_.contains(target) {
			return Ok(Some(accepting_words(&nodes, new_config, num_levels)));
		}
		enter(new_config, &mut stack);
	}
	Ok(None)
}
