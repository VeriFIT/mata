//! Universality and rejected words by direct interval subset constructions.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::nfaintv::{Delta, Interval, IntervalPostEntry, NfaIntv};
use crate::ops::inclusion::UniversalityAlgorithm;
use crate::ops::inclusion::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use crate::{DONT_CARE, EPSILON, State, Symbol, Word};

fn sorted(states: &crate::SparseSet) -> Vec<State> {
	let mut states = states.as_slice().to_vec();
	states.sort_unstable();
	states
}

fn are_disjoint(initial: &crate::SparseSet, final_: &crate::SparseSet) -> bool {
	!initial.iter().any(|state| final_.contains(state))
}

fn touches(hi: Symbol, lo: Symbol) -> bool {
	u64::from(hi) + 1 == u64::from(lo) && lo != EPSILON && lo != DONT_CARE
}

/// A macrostate post cut into ordered pieces on which the union of targets is constant.
#[derive(Default)]
pub(crate) struct MacrostatePost<'a> {
	entries: Vec<&'a IntervalPostEntry>,
	active: Vec<&'a IntervalPostEntry>,
	words: Vec<u64>,
	single_post: bool,
}

impl<'a> MacrostatePost<'a> {
	/// Collects entries before any callback may mutate the macrostate that supplied them.
	pub(crate) fn prepare(&mut self, delta: &'a Delta, macrostate: &[State]) {
		self.entries.clear();
		let mut num_posts = 0;
		for &state in macrostate {
			let entries = delta[state].entries();
			if entries.is_empty() {
				continue;
			}
			num_posts += 1;
			self.entries.extend(entries.iter());
		}
		self.single_post = num_posts == 1;
		if !self.single_post {
			self.entries.sort_unstable_by_key(|entry| entry.interval.lo);
		}
	}

	fn united_targets(&mut self) -> Vec<State> {
		if self.active.len() == 1 {
			return self.active[0].targets.as_slice().to_vec();
		}
		if self.active.len() == 2 {
			return crate::sync_iter::merge(&self.active[0].targets, &self.active[1].targets);
		}
		let num_of_targets = self.active.iter().map(|entry| entry.targets.len()).sum();
		let min_target = self
			.active
			.iter()
			.map(|entry| entry.targets[0])
			.min()
			.expect("an active entry has a target");
		let max_target = self
			.active
			.iter()
			.map(|entry| entry.targets[entry.targets.len() - 1])
			.max()
			.expect("an active entry has a target");
		let first_word = (min_target / 64) as usize;
		let num_words = (max_target / 64) as usize - first_word + 1;
		let mut united = Vec::with_capacity(num_of_targets);
		if num_words <= num_of_targets {
			self.words.clear();
			self.words.resize(num_words, 0);
			for entry in &self.active {
				for &target in &entry.targets {
					self.words[(target / 64) as usize - first_word] |= 1u64 << (target % 64);
				}
			}
			for (index, &word) in self.words.iter().enumerate() {
				let base = ((first_word + index) * 64) as State;
				for bit in 0..64 {
					if word & (1u64 << bit) != 0 {
						united.push(base + bit);
					}
				}
			}
		} else {
			for entry in &self.active {
				united.extend_from_slice(&entry.targets);
			}
			united.sort_unstable();
			united.dedup();
		}
		united
	}

	/// Calls `visit` for each piece until it returns false.
	pub(crate) fn for_each_piece(
		&mut self,
		mut visit: impl FnMut(Interval, Vec<State>) -> bool,
	) -> bool {
		if self.single_post {
			for entry in &self.entries {
				if !visit(entry.interval, entry.targets.as_slice().to_vec()) {
					return false;
				}
			}
			return true;
		}
		self.active.clear();
		let mut pending: Option<(Interval, Vec<State>)> = None;
		let mut next = 0;
		let mut lo = 0;
		while next < self.entries.len() || !self.active.is_empty() {
			if self.active.is_empty() {
				lo = self.entries[next].interval.lo;
			}
			while next < self.entries.len() && self.entries[next].interval.lo <= lo {
				self.active.push(self.entries[next]);
				next += 1;
			}
			let mut hi = self
				.active
				.iter()
				.map(|entry| entry.interval.hi)
				.min()
				.expect("an active entry");
			if next < self.entries.len() {
				hi = hi.min(self.entries[next].interval.lo - 1);
			}
			let targets = self.united_targets();
			if let Some((pending_interval, pending_targets)) = &mut pending
				&& touches(pending_interval.hi, lo)
				&& *pending_targets == targets
			{
				pending_interval.hi = hi;
			} else {
				if let Some((interval, targets)) = pending
					&& !visit(interval, targets)
				{
					return false;
				}
				pending = Some((Interval::new(lo, hi), targets));
			}
			if let Some(next_lo) = hi.checked_add(1) {
				lo = next_lo;
				self.active.retain(|entry| entry.interval.hi >= lo);
			} else {
				self.active.clear();
			}
		}
		pending.is_none_or(|(interval, targets)| visit(interval, targets))
	}
}

fn lowest_unread(
	alphabet: &[Interval],
	next_interval: &mut usize,
	next_symbol: u64,
) -> Option<Symbol> {
	while *next_interval < alphabet.len() && u64::from(alphabet[*next_interval].hi) < next_symbol {
		*next_interval += 1;
	}
	if *next_interval == alphabet.len() {
		None
	} else {
		Some(alphabet[*next_interval].lo.max(next_symbol as Symbol))
	}
}

/// Returns the lowest alphabet symbol with no transition, if one is encountered.
fn read_post(
	post: &mut MacrostatePost,
	alphabet: &[Interval],
	mut on_successor: impl FnMut(Symbol, Vec<State>) -> bool,
) -> Option<Symbol> {
	let mut next_interval = 0;
	let mut next_symbol = 0u64;
	let mut missing = None;
	let finished = post.for_each_piece(|piece, targets| {
		let Some(symbol) = lowest_unread(alphabet, &mut next_interval, next_symbol) else {
			return false;
		};
		if symbol < piece.lo {
			missing = Some(symbol);
			return false;
		}
		next_symbol = u64::from(piece.hi) + 1;
		u64::from(symbol) > u64::from(piece.hi) || on_successor(symbol, targets)
	});
	if finished {
		lowest_unread(alphabet, &mut next_interval, next_symbol)
	} else {
		missing
	}
}

#[derive(Clone, Copy)]
struct Step {
	parent: usize,
	symbol: Symbol,
}

fn write_word(steps: &[Step], node_idx: usize, symbol: Symbol) -> Word {
	let mut word = vec![symbol];
	let mut current = node_idx;
	while steps[current].parent != current {
		word.push(steps[current].symbol);
		current = steps[current].parent;
	}
	word.reverse();
	word
}

fn universal_naive<const RECORD: bool>(
	aut: &NfaIntv,
	alphabet: &[Interval],
	word: &mut Word,
) -> bool {
	if are_disjoint(&aut.initial, &aut.final_) {
		return false;
	}
	let initial = sorted(&aut.initial);
	let mut subset_map = HashMap::from([(initial.clone(), 0usize)]);
	let mut nodes = vec![initial];
	let mut steps = vec![Step {
		parent: 0,
		symbol: 0,
	}];
	let mut worklist = vec![0usize];
	let mut post = MacrostatePost::default();
	while let Some(node_idx) = worklist.pop() {
		post.prepare(&aut.delta, &nodes[node_idx]);
		let mut rejected = None;
		let missing = read_post(&mut post, alphabet, |symbol, targets| {
			let has_final = targets.iter().any(|&state| aut.final_.contains(state));
			let next_idx = nodes.len();
			match subset_map.entry(targets) {
				std::collections::hash_map::Entry::Occupied(_) => true,
				std::collections::hash_map::Entry::Vacant(entry) => {
					let target_set = entry.key().clone();
					entry.insert(next_idx);
					steps.push(Step {
						parent: node_idx,
						symbol,
					});
					if !has_final {
						rejected = Some(symbol);
						return false;
					}
					nodes.push(target_set);
					worklist.push(next_idx);
					true
				}
			}
		});
		if let Some(symbol) = missing.or(rejected) {
			if RECORD {
				*word = write_word(&steps, node_idx, symbol);
			}
			return false;
		}
	}
	true
}

struct UniversalNode {
	bigger_set: Vec<State>,
}

impl Macrostate for UniversalNode {
	fn bigger_set(&self) -> &[State] {
		&self.bigger_set
	}
}

fn universal_antichains<const RECORD: bool>(
	aut: &NfaIntv,
	alphabet: &[Interval],
	word: &mut Word,
) -> bool {
	if are_disjoint(&aut.initial, &aut.final_) {
		return false;
	}
	let initial = sorted(&aut.initial);
	let initial_signature = macrostate_signature(&initial);
	let mut nodes = vec![UniversalNode {
		bigger_set: initial,
	}];
	let mut worklist = vec![0usize];
	let mut processed = ProcessedAntichain::default();
	processed.insert(&nodes, 0, initial_signature);
	let mut steps = Vec::new();
	if RECORD {
		steps.push(Step {
			parent: 0,
			symbol: 0,
		});
	}
	let mut post = MacrostatePost::default();
	while let Some(node_idx) = worklist.pop() {
		if nodes[node_idx].bigger_set.is_empty() {
			continue;
		}
		post.prepare(&aut.delta, &nodes[node_idx].bigger_set);
		let mut rejected = None;
		let missing = read_post(&mut post, alphabet, |symbol, succ_set| {
			if !succ_set.iter().any(|&state| aut.final_.contains(state)) {
				rejected = Some(symbol);
				return false;
			}
			let signature = macrostate_signature(&succ_set);
			if processed.subsumes(&nodes, &succ_set, signature) {
				return true;
			}
			processed.prune(&mut nodes, &succ_set, signature, |node| {
				node.bigger_set.clear();
			});
			let succ_idx = nodes.len();
			nodes.push(UniversalNode {
				bigger_set: succ_set,
			});
			if RECORD {
				steps.push(Step {
					parent: node_idx,
					symbol,
				});
			}
			processed.insert(&nodes, succ_idx, signature);
			worklist.push(succ_idx);
			true
		});
		if let Some(symbol) = missing.or(rejected) {
			if RECORD {
				*word = write_word(&steps, node_idx, symbol);
			}
			return false;
		}
	}
	true
}

fn prepare<'a>(aut: &'a NfaIntv, alphabet: &[Interval]) -> (Cow<'a, NfaIntv>, Vec<Interval>) {
	let mut alphabet = super::resolve_alphabet(aut, alphabet);
	if alphabet
		.last()
		.is_some_and(|interval| interval.is_epsilon())
	{
		alphabet.pop();
	}
	let has_epsilon = aut.delta.posts().iter().any(|post| {
		post.entries()
			.last()
			.is_some_and(|entry| entry.interval.lo == EPSILON)
	});
	if has_epsilon {
		(
			Cow::Owned(super::structural::remove_epsilon(aut, EPSILON)),
			alphabet,
		)
	} else {
		(Cow::Borrowed(aut), alphabet)
	}
}

pub(crate) fn is_universal(
	aut: &NfaIntv,
	alphabet: &[Interval],
	algorithm: UniversalityAlgorithm,
) -> bool {
	let (aut, alphabet) = prepare(aut, alphabet);
	let mut word = Word::new();
	match algorithm {
		UniversalityAlgorithm::Antichains => {
			universal_antichains::<false>(&aut, &alphabet, &mut word)
		}
		UniversalityAlgorithm::Naive => universal_naive::<false>(&aut, &alphabet, &mut word),
	}
}

pub(crate) fn universality_counterexample(
	aut: &NfaIntv,
	alphabet: &[Interval],
	algorithm: UniversalityAlgorithm,
) -> Option<Word> {
	let (aut, alphabet) = prepare(aut, alphabet);
	let mut word = Word::new();
	let universal = match algorithm {
		UniversalityAlgorithm::Antichains => {
			universal_antichains::<true>(&aut, &alphabet, &mut word)
		}
		UniversalityAlgorithm::Naive => universal_naive::<true>(&aut, &alphabet, &mut word),
	};
	(!universal).then_some(word)
}

/// A rejected word with EPSILON treated as an ordinary letter, as in `get_word_from_complement`.
pub(crate) fn rejected_word(aut: &NfaIntv, alphabet: &[Interval]) -> Option<Word> {
	let alphabet = super::resolve_alphabet(aut, alphabet);
	let mut word = Word::new();
	(!universal_naive::<true>(aut, &alphabet, &mut word)).then_some(word)
}
