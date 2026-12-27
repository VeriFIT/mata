//! NFT complement and universality: libmata's `mata::nft::complement` (algorithm "classical", over given
//! symbols), `Nft::make_complete`, and `Nft::is_universal` (algorithm "antichains"), each with the subsets of
//! `JumpSubsets` where they apply and the unwound copy otherwise.

use std::borrow::Cow;

use hashbrown::HashTable;

use crate::hash::hash_range;
use crate::nft::InvalidLevels;
use crate::ops::inclusion::antichain::{Macrostate, ProcessedAntichain, macrostate_signature};
use crate::ops::inclusion::are_disjoint;
use crate::ops::nft_determinize::determinize;
use crate::ops::nft_jump_subsets::{JumpSubsets, Unwinding};
use crate::run::{Run, Word};
use crate::{
	DONT_CARE, EPSILON, JumpMode, Level, Nft, SparseSet, State, StatePost, Symbol, SymbolPost,
};

/// `symbols` without a [`DONT_CARE`] next to other symbols, which is no letter (libmata's `internal::letters_of`).
#[must_use]
pub fn letters_of(symbols: &[Symbol]) -> Vec<Symbol> {
	if symbols.len() > 1 {
		symbols
			.iter()
			.copied()
			.filter(|&symbol| symbol != DONT_CARE)
			.collect()
	} else {
		symbols.to_vec()
	}
}

/// `aut` with its level vector cut or padded to its states and its jumps and [`DONT_CARE`] unwound over
/// `symbols`, copied only when that changes something. `unwinding` is [`JumpSubsets::unwinding`] of both.
fn unwound<'a>(
	aut: &'a Nft,
	symbols: &[Symbol],
	unwinding: Unwinding,
) -> Result<Cow<'a, Nft>, InvalidLevels> {
	if unwinding == Unwinding::Nothing && aut.levels.levels.len() == aut.num_states() {
		return Ok(Cow::Borrowed(aut));
	}
	let mut unwound = aut.clone();
	unwound.levels.levels.resize(aut.num_states(), 0);
	unwound.unwind_jumps_in_place(symbols, JumpMode::RepeatSymbol)?;
	Ok(Cow::Owned(unwound))
}

/// The determinization of `aut` completed over `symbols`, built over the unwound copy of `aut` (libmata's
/// `determinize_unwound`).
fn determinize_unwound(
	aut: &Nft,
	symbols: &[Symbol],
	unwinding: Unwinding,
) -> Result<Nft, InvalidLevels> {
	let unwound = unwound(aut, symbols, unwinding)?;
	let mut result = determinize(&unwound);
	result.make_complete(symbols, None);
	Ok(result)
}

/// The subsets of each level, stored once by result state, and the states still to explore.
struct SubsetStates {
	sets: Vec<Vec<State>>,
	maps: Vec<HashTable<(State, u64)>>,
	empty: Vec<Option<State>>,
	worklist: Vec<State>,
}

impl SubsetStates {
	fn state_of(
		&mut self,
		result: &mut Nft,
		subsets: &JumpSubsets<'_>,
		level: Level,
		places: &[State],
	) -> State {
		if places.is_empty() {
			// Sparse transducers with large alphabets take most of their moves to these sinks.
			return *self.empty[level as usize].get_or_insert_with(|| {
				let state = result.add_state_with_level(level);
				self.sets.push(Vec::new());
				self.worklist.push(state);
				state
			});
		}
		let hash = hash_range(places);
		let sets = &self.sets;
		let map = &mut self.maps[level as usize];
		if let Some(&(found, _)) = map.find(hash, |&(id, key_hash)| {
			key_hash == hash && sets[id as usize] == places
		}) {
			return found;
		}
		let state = result.add_state_with_level(level);
		if level == 0 && subsets.has_final(places) {
			result.aut.final_.insert(state);
		}
		map.insert_unique(hash, (state, hash), |&(_, hash)| hash);
		self.sets.push(places.to_vec());
		self.worklist.push(state);
		state
	}
}

/// The same transducer as [`determinize_unwound`], up to the states it does not need, built over the subsets of
/// [`JumpSubsets`] (libmata's `determinize_jumps`).
fn determinize_jumps(aut: &Nft, symbols: &[Symbol]) -> Nft {
	let mut result = Nft::new(aut.levels.num_levels);
	if aut.aut.initial.is_empty() {
		return result;
	}
	let num_levels = aut.levels.num_levels as Level;
	let mut subsets = JumpSubsets::new(aut, symbols);
	let mut states = SubsetStates {
		sets: Vec::new(),
		maps: (0..num_levels).map(|_| HashTable::new()).collect(),
		empty: vec![None; num_levels as usize],
		worklist: Vec::new(),
	};
	let mut initial = aut.aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let initial_res = states.state_of(&mut result, &subsets, 0, &initial);
	result.aut.initial.insert(initial_res);

	while let Some(source) = states.worklist.pop() {
		let level = result.levels.get(source);
		subsets.gather(&states.sets[source as usize], level);
		let mut post = Vec::with_capacity(symbols.len());
		let next_level = if level + 1 == num_levels {
			0
		} else {
			level + 1
		};
		let may_skip = next_level != 0 && symbols.len() <= 1;
		subsets.for_each_successor(false, |subsets, letter, targets| {
			let target = if may_skip && subsets.reads_only(targets, letter) {
				let event_level = subsets.next_event_level(targets, next_level);
				let targets = subsets.follow(targets, event_level, letter);
				let target_level = if event_level == num_levels {
					0
				} else {
					event_level
				};
				states.state_of(&mut result, subsets, target_level, &targets)
			} else {
				states.state_of(&mut result, subsets, next_level, targets)
			};
			post.push(SymbolPost::single(letter, target));
		});
		*result.aut.delta.mutable_state_post(source) = StatePost(post);
	}
	result
}

/// The transducer of every tuple over `symbols` with `num_levels` levels: a level ring reading one symbol per
/// transition, and epsilon edges from each level to every later one and to level 0.
fn universal(num_levels: usize, symbols: &[Symbol]) -> Nft {
	let mut universal = Nft::with_states(num_levels, num_levels);
	for level_state in 0..num_levels as State {
		universal.levels.levels[level_state as usize] = level_state;
		for &symbol in symbols {
			universal
				.aut
				.delta
				.add(level_state, symbol, (level_state + 1) % num_levels as State);
		}
		for target in 0..num_levels as State {
			if target != level_state && (target == 0 || target > level_state) {
				universal.aut.delta.add(level_state, EPSILON, target);
			}
		}
	}
	universal.aut.initial.insert(0);
	universal.aut.final_.insert(0);
	universal
}

/// libmata's `mata::nft::complement(nft, symbols)` with the default parameters ("classical", no minimization): the
/// complete deterministic transducer over the letters of the sorted `requested_symbols` with the finality of its
/// level-0 states flipped.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn complement(aut: &Nft, requested_symbols: &[Symbol]) -> Result<Nft, InvalidLevels> {
	// A DONT_CARE next to other symbols is no letter: the result is complete over the others only.
	let symbols = letters_of(requested_symbols);
	let unwinding = JumpSubsets::unwinding(aut, &symbols);
	let mut result = if unwinding == Unwinding::Subsets {
		determinize_jumps(aut, &symbols)
	} else {
		determinize_unwound(aut, &symbols, unwinding)?
	};
	// An automaton with no initial states accepts the empty language: its complement is the universal language.
	if result.aut.initial.is_empty() {
		return Ok(universal(aut.levels.num_levels, &symbols));
	}
	let num_states = result.num_states();
	let mut new_final = SparseSet::default();
	for state in 0..num_states as State {
		if result.levels.get(state) == 0 && !result.aut.final_.contains(state) {
			new_final.insert(state);
		}
	}
	result.aut.final_ = new_final;
	Ok(result)
}

/// Checks universality by complementing over `alphabet_symbols` and testing emptiness.
///
/// # Errors
///
/// See [`complement`].
pub fn is_universal_naive(nft: &Nft, alphabet_symbols: &[Symbol]) -> Result<bool, InvalidLevels> {
	Ok(complement(nft, alphabet_symbols)?.aut.is_lang_empty())
}

/// Checks universality by complementation, returning a shortest accepting run of the complement when
/// nonuniversal. The path names states of the complement, not of `nft`.
///
/// # Errors
///
/// See [`complement`].
pub fn is_universal_naive_with_witness(
	nft: &Nft,
	alphabet_symbols: &[Symbol],
) -> Result<(bool, Option<Run>), InvalidLevels> {
	let witness = accepting_run(&complement(nft, alphabet_symbols)?);
	Ok((witness.is_none(), witness))
}

/// The span of a transition in a valid NFT.
pub(super) fn span(nft: &Nft, source: State, target: State) -> usize {
	let target_level = nft.levels.get(target) as usize;
	let end = if target_level == 0 {
		nft.levels.num_levels
	} else {
		target_level
	};
	end - nft.levels.get(source) as usize
}

/// Repeats the first transition's symbol for every level traversed, as libmata's `get_word_for_path`.
pub(super) fn repeat_word_for_path(nft: &Nft, path: &[State]) -> Option<Word> {
	let mut word = Vec::new();
	for step in path.windows(2) {
		let (source, target) = (step[0], step[1]);
		let symbol = nft
			.aut
			.delta
			.state_post(source)
			.iter()
			.find(|post| post.targets.contains(target))?
			.symbol;
		word.extend(std::iter::repeat_n(symbol, span(nft, source, target)));
	}
	Some(word)
}

/// A shortest accepting path in the transition graph, with the repeated symbols of its transitions.
pub(super) fn accepting_run(nft: &Nft) -> Option<Run> {
	let mut parents = vec![State::MAX; nft.num_states()];
	let mut queue: Vec<State> = nft.aut.initial.iter().collect();
	for &state in &queue {
		parents[state as usize] = state;
	}
	let mut head = 0;
	while let Some(&state) = queue.get(head) {
		head += 1;
		if nft.aut.final_.contains(state) {
			let mut path = vec![state];
			let mut node = state;
			while parents[node as usize] != node {
				node = parents[node as usize];
				path.push(node);
			}
			path.reverse();
			let word = repeat_word_for_path(nft, &path).expect("path of transitions");
			return Some(Run { word, path });
		}
		for post in nft.aut.delta.state_post(state).iter() {
			for &target in &post.targets {
				if parents[target as usize] == State::MAX {
					parents[target as usize] = state;
					queue.push(target);
				}
			}
		}
	}
	None
}

/// libmata's `Nft::is_universal(alphabet)` with the default parameters ("antichains") over the sorted
/// `alphabet_symbols`, and a rejected flat word when it is not universal. EPSILON is an ordinary letter.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn is_universal_with_witness(
	nft: &Nft,
	alphabet_symbols: &[Symbol],
) -> Result<(bool, Option<Word>), InvalidLevels> {
	is_universal_impl::<true>(nft, alphabet_symbols)
}

/// [`is_universal_with_witness`] without the rejected word.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn is_universal(nft: &Nft, alphabet_symbols: &[Symbol]) -> Result<bool, InvalidLevels> {
	is_universal_impl::<false>(nft, alphabet_symbols).map(|(answer, _)| answer)
}

fn is_universal_impl<const WITNESS: bool>(
	nft: &Nft,
	alphabet_symbols: &[Symbol],
) -> Result<(bool, Option<Word>), InvalidLevels> {
	// A DONT_CARE next to other symbols is no letter.
	let symbols = letters_of(alphabet_symbols);
	// The subsets read jumps and DONT_CARE as the unwinding does; the unwound copy is left to the transducers they
	//  do not cover, and to the alphabet {DONT_CARE}, whose letter post() reads as any symbol.
	let unwinding = JumpSubsets::unwinding(nft, &symbols);
	if symbols != [DONT_CARE] && unwinding == Unwinding::Subsets {
		return Ok(is_universal_jumps::<WITNESS>(nft, &symbols));
	}
	let aut = unwound(nft, &symbols, unwinding)?;
	Ok(is_universal_unwound::<WITNESS>(&aut, &symbols))
}

/// A word read from one macrostate to the next: `first`, then `rest` on each of the other `length - 1` levels.
#[derive(Clone, Copy)]
struct Segment {
	first: Symbol,
	rest: Symbol,
	length: usize,
}

impl Segment {
	fn letter(symbol: Symbol) -> Self {
		Segment {
			first: symbol,
			rest: symbol,
			length: 1,
		}
	}
}

/// A macrostate of the universality check, emptied when dominated.
struct UniversalNode {
	level: Level,
	states: Vec<State>,
}

impl Macrostate for UniversalNode {
	#[inline]
	fn bigger_set(&self) -> &[State] {
		&self.states
	}
}

/// The depth-first antichain search of the universality checks.
struct UniversalSearch<const WITNESS: bool> {
	nodes: Vec<UniversalNode>,
	worklist: Vec<usize>,
	/// The minimal macrostates of each level: those of different levels never dominate each other.
	processed: Vec<ProcessedAntichain>,
	/// The parent of node `i + 1` and the word read from it; only recorded for a witness.
	steps: Vec<(usize, Segment)>,
}

impl<const WITNESS: bool> UniversalSearch<WITNESS> {
	/// The search from the `initial` states, all on level 0.
	fn new(initial: &SparseSet, num_levels: usize) -> Self {
		let mut states = initial.as_slice().to_vec();
		states.sort_unstable();
		let mut search = UniversalSearch {
			nodes: Vec::new(),
			worklist: Vec::new(),
			processed: vec![ProcessedAntichain::default(); num_levels],
			steps: Vec::new(),
		};
		let signature = macrostate_signature(&states);
		search.push(0, states, signature);
		search
	}

	fn push(&mut self, level: Level, states: Vec<State>, signature: u64) {
		let node = self.nodes.len();
		self.nodes.push(UniversalNode { level, states });
		self.processed[level as usize].insert(&self.nodes, node, signature);
		self.worklist.push(node);
	}

	/// The next macrostate to explore and its level. Its states are copied to `states`, since a successor may
	/// dominate and empty it.
	fn pop(&mut self, states: &mut Vec<State>) -> Option<(usize, Level)> {
		while let Some(node) = self.worklist.pop() {
			let UniversalNode {
				level,
				states: node_states,
			} = &self.nodes[node];
			if !node_states.is_empty() {
				states.clone_from(node_states);
				return Some((node, *level));
			}
		}
		None
	}

	/// Adds the nonempty macrostate `states` on `level`, read by `segment` from `parent`, unless dominated.
	fn add(&mut self, parent: usize, segment: Segment, level: Level, states: Vec<State>) {
		let signature = macrostate_signature(&states);
		let processed = &mut self.processed[level as usize];
		if processed.subsumes(&self.nodes, &states, signature) {
			return;
		}
		processed.prune(&mut self.nodes, &states, signature, |dominated| {
			dominated.states = Vec::new();
		});
		if WITNESS {
			self.steps.push((parent, segment));
		}
		self.push(level, states, signature);
	}

	/// The word of whole rounds rejected after `segment` from `node`, filled up with `padding`.
	fn rejected_word(&self, mut node: usize, segment: Segment, padding: Symbol) -> Option<Word> {
		if !WITNESS {
			return None;
		}
		let mut segments = vec![segment];
		while node != 0 {
			let (parent, segment) = self.steps[node - 1];
			segments.push(segment);
			node = parent;
		}
		let mut word = Word::new();
		for segment in segments.iter().rev() {
			word.push(segment.first);
			word.resize(word.len() + segment.length - 1, segment.rest);
		}
		word.resize(word.len().next_multiple_of(self.processed.len()), padding);
		Some(word)
	}
}

/// The sorted union of the targets of `states` over `symbol` (libmata's `Nft::post` without an epsilon closure):
/// a [`DONT_CARE`] transition also reads `symbol` unless it is [`EPSILON`]; `symbol` [`DONT_CARE`] reads every
/// transition but the epsilon ones.
fn post(aut: &Nft, states: &[State], symbol: Symbol) -> Vec<State> {
	let mut result = Vec::new();
	for &state in states {
		let state_post = aut.aut.delta.state_post(state);
		if symbol == DONT_CARE {
			for symbol_post in state_post.iter() {
				if symbol_post.symbol != EPSILON {
					result.extend_from_slice(&symbol_post.targets);
				}
			}
			continue;
		}
		if let Some(symbol_post) = state_post.find(symbol) {
			result.extend_from_slice(&symbol_post.targets);
		}
		if symbol != EPSILON
			&& let Some(symbol_post) = state_post.find(DONT_CARE)
		{
			result.extend_from_slice(&symbol_post.targets);
		}
	}
	result.sort_unstable();
	result.dedup();
	result
}

/// libmata's `algorithms::is_universal_antichains` on the unwound transducer `aut`: every macrostate lies on one
/// level, and only those on level 0 have to hold a final state.
fn is_universal_unwound<const WITNESS: bool>(
	aut: &Nft,
	symbols: &[Symbol],
) -> (bool, Option<Word>) {
	if are_disjoint(&aut.aut.initial, &aut.aut.final_) {
		return (false, WITNESS.then(Vec::new));
	}
	let mut search = UniversalSearch::<WITNESS>::new(&aut.aut.initial, aut.levels.num_levels);
	let mut states = Vec::new();
	while let Some((node, _)) = search.pop(&mut states) {
		for &symbol in symbols {
			let succ = post(aut, &states, symbol);
			let segment = Segment::letter(symbol);
			// An empty macrostate rejects every continuation; otherwise only a round boundary must accept.
			let level = succ.first().map(|&state| aut.levels.get(state));
			match level {
				Some(level)
					if level != 0 || succ.iter().any(|&state| aut.aut.final_.contains(state)) =>
				{
					search.add(node, segment, level, succ);
				}
				_ => return (false, search.rejected_word(node, segment, symbols[0])),
			}
		}
	}
	(true, None)
}

/// libmata's `is_universal_jumps`: the antichain universality check over the subsets of [`JumpSubsets`].
///
/// A subset of cursors only is moved to its next event at once. Up to there, a word repeating one letter keeps the
/// cursors reading it; any other word, which exists for two symbols and two levels, keeps only the wildcard
/// cursors, a subset of what every word keeps, so that subset alone decides universality from there.
fn is_universal_jumps<const WITNESS: bool>(nft: &Nft, symbols: &[Symbol]) -> (bool, Option<Word>) {
	if are_disjoint(&nft.aut.initial, &nft.aut.final_) {
		return (false, WITNESS.then(Vec::new));
	}
	let num_levels = nft.levels.num_levels as Level;
	let mut subsets = JumpSubsets::new(nft, symbols);
	let mut search = UniversalSearch::<WITNESS>::new(&nft.aut.initial, nft.levels.num_levels);
	let mut places = Vec::new();
	let mut steps: Vec<(Segment, Vec<State>)> = Vec::new();
	while let Some((node, level)) = search.pop(&mut places) {
		let event_level = subsets.next_event_level(&places, level);
		let length = (event_level - level) as usize;
		let reached_level = if event_level == num_levels {
			0
		} else {
			event_level
		};
		if length > 1 && symbols.len() > 1 {
			let segment = Segment {
				first: symbols[1],
				rest: symbols[0],
				length,
			};
			steps.push((segment, subsets.follow_wildcards(&places, event_level)));
		} else if length > 1 {
			for &symbol in symbols {
				let segment = Segment {
					first: symbol,
					rest: symbol,
					length,
				};
				steps.push((segment, subsets.follow(&places, event_level, symbol)));
			}
		} else {
			subsets.gather(&places, level);
			subsets.for_each_successor(true, |_, symbol, targets| {
				steps.push((Segment::letter(symbol), targets.to_vec()));
			});
		}

		for (segment, succ) in steps.drain(..) {
			// An empty subset rejects every continuation; otherwise only a round boundary must accept.
			if succ.is_empty() || (reached_level == 0 && !subsets.has_final(&succ)) {
				return (false, search.rejected_word(node, segment, symbols[0]));
			}
			search.add(node, segment, reached_level, succ);
		}
	}
	(true, None)
}

#[cfg(test)]
mod tests {
	use super::{
		DONT_CARE, EPSILON, Nft, complement, is_universal, is_universal_naive,
		is_universal_naive_with_witness, is_universal_with_witness, repeat_word_for_path,
	};
	use crate::ops::nft_word::{is_in_lang, mk_level_word_from_word};
	use crate::{JumpMode, Symbol};

	fn assert_witness(nft: &Nft, symbols: &[Symbol], expected: &[Symbol]) {
		let (answer, witness) = is_universal_with_witness(nft, symbols).expect("valid levels");
		assert!(!answer);
		assert_eq!(witness.as_deref(), Some(expected));
		let words = mk_level_word_from_word(nft, expected).expect("whole rounds");
		assert!(!is_in_lang(nft, &words, JumpMode::RepeatSymbol).expect("one word per tape"));
	}

	#[test]
	fn complement_keeps_wildcard_and_concrete_successors_separate_from_foreign_letters() {
		let (low, foreign, high) = (7, 8, DONT_CARE - 1);
		let mut nft = Nft::with_states(3, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.levels.set(1, 1);
		nft.levels.set(2, 1);
		nft.aut.delta.add(0, DONT_CARE, 1);
		nft.aut.delta.add(1, high, 0);
		nft.aut.delta.add(0, high, 2);
		nft.aut.delta.add(2, low, 0);
		nft.aut.delta.add(0, foreign, 0);

		let result = complement(&nft, &[low, high]).unwrap();
		for (word, accepted) in [
			([low, low], true),
			([low, high], false),
			([high, low], false),
			([high, high], false),
			([foreign, foreign], false),
			([foreign, high], true),
		] {
			let words = mk_level_word_from_word(&result, &word).unwrap();
			assert_eq!(
				is_in_lang(&result, &words, JumpMode::RepeatSymbol).unwrap(),
				accepted,
				"{word:?}"
			);
		}
	}

	#[test]
	fn complement_without_initial_states_has_one_initial_level_and_epsilon_switches() {
		let result = complement(&Nft::new(3), &[2]).expect("valid levels");
		assert_eq!(result.levels.levels, [0, 1, 2]);
		assert_eq!(result.aut.initial.as_slice(), &[0]);
		assert_eq!(result.aut.final_.as_slice(), &[0]);
		assert!(result.aut.delta.contains(1, 2, 2));
		assert!(result.aut.delta.contains(1, EPSILON, 2));
		assert!(result.aut.delta.contains(2, EPSILON, 0));
	}

	#[test]
	fn no_final_initial_state_rejects_the_empty_word() {
		let mut nft = Nft::with_states(2, 2);
		nft.levels.set(1, 1);
		nft.aut.initial.insert(0);
		nft.aut.delta.add(0, 7, 1);
		nft.aut.delta.add(1, 7, 0);
		assert_witness(&nft, &[7], &[]);
	}

	#[test]
	fn universality_across_a_long_jump_requires_mixed_letters_too() {
		let mut nft = Nft::with_states(1, 4);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		for symbol in [1, 2] {
			nft.aut.delta.add(0, symbol, 0);
		}
		assert_witness(&nft, &[1, 2], &[2, 2, 1, 1]);
		nft.aut.delta.add(0, DONT_CARE, 0);
		let (answer, witness) =
			is_universal_with_witness(&nft, &[1, 2, DONT_CARE]).expect("valid levels");
		assert!(answer && witness.is_none());
	}

	#[test]
	fn universality_witness_reads_its_letters_in_order() {
		// Rejects 1 2 and accepts 2 1, over single steps and next to a jump.
		let mut nft = Nft::with_states(2, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.delta.add(0, 1, 1);
		nft.aut.delta.add(0, 2, 0);
		nft.aut.delta.add(1, 1, 1);
		assert_witness(&nft, &[1, 2], &[1, 2]);

		let mut nft = Nft::with_states(3, 2);
		nft.levels.set(1, 1);
		nft.levels.set(2, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.delta.add(0, 1, 1);
		nft.aut.delta.add(1, 1, 0);
		nft.aut.delta.add(0, 2, 0);
		nft.aut.delta.add(0, 2, 2);
		nft.aut.delta.add(2, 1, 0);
		assert_witness(&nft, &[1, 2], &[1, 2]);
	}

	#[test]
	fn universality_explores_a_macrostate_dominated_by_its_successor() {
		// {0} over 1 dominates {0, 1}, which still has to read 2.
		let mut nft = Nft::with_states(2, 1);
		for state in [0, 1] {
			nft.aut.initial.insert(state);
			nft.aut.final_.insert(state);
			nft.aut.delta.add(state, 1 + state, state);
		}
		assert_witness(&nft, &[1, 2], &[2, 1]);
	}

	#[test]
	fn naive_universality_returns_a_run_of_the_complement() {
		let mut nft = Nft::with_states(1, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.delta.add(0, 7, 0);
		assert!(is_universal_naive(&nft, &[7]).unwrap());
		let (universal, witness) = is_universal_naive_with_witness(&nft, &[7, 8]).unwrap();
		assert!(!universal);
		let run = witness.unwrap();
		assert_eq!(run.word.len(), 2);
		assert!(run.word.contains(&8));
		let complement = complement(&nft, &[7, 8]).unwrap();
		assert!(complement.aut.initial.contains(run.path[0]));
		assert!(complement.aut.final_.contains(*run.path.last().unwrap()));
		assert_eq!(repeat_word_for_path(&complement, &run.path), Some(run.word));
	}

	#[test]
	fn universality_keeps_the_tapes_of_epsilon_apart() {
		// (77, epsilon)* rejects (7, 7), which differs from an accepted word only by EPSILON.
		let mut nft = Nft::with_states(4, 2);
		nft.levels.set(1, 1);
		nft.levels.set(3, 1);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(0);
		nft.aut.delta.add(0, 7, 1);
		nft.aut.delta.add(1, EPSILON, 2);
		nft.aut.delta.add(2, 7, 3);
		nft.aut.delta.add(3, EPSILON, 0);
		assert!(!is_universal(&nft, &[7]).unwrap());
		assert!(!is_universal_naive(&nft, &[7]).unwrap());
		assert_witness(&nft, &[7], &[7, 7]);
		let (universal, run) = is_universal_naive_with_witness(&nft, &[7]).unwrap();
		assert!(!universal);
		assert_eq!(run.unwrap().word, [7, 7]);
	}
}
