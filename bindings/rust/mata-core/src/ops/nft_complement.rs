//! NFT complement and universality: libmata's `mata::nft::complement` (algorithm "classical", over given
//! symbols), `Nft::make_complete`, and `Nft::is_universal` (algorithm "antichains"), each with the subsets of
//! `JumpSubsets` where they apply and the unwound copy otherwise.

use hashbrown::HashTable;

use crate::hash::hash_range;
use crate::nft::InvalidLevels;
use crate::ops::nft_determinize::determinize;
use crate::ops::nft_jump_subsets::{JumpSubsets, Successors};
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
/// `symbols`.
fn unwound(aut: &Nft, symbols: &[Symbol]) -> Result<Nft, InvalidLevels> {
	let mut unwound = aut.clone();
	unwound.levels.levels.resize(aut.num_states(), 0);
	unwound.unwind_jumps_in_place(symbols, JumpMode::RepeatSymbol)?;
	Ok(unwound)
}

/// The determinization of `aut` completed over `symbols`, built over the unwound copy of `aut` (libmata's
/// `determinize_unwound`).
fn determinize_unwound(aut: &Nft, symbols: &[Symbol]) -> Result<Nft, InvalidLevels> {
	let mut result = determinize(&unwound(aut, symbols)?);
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
		places: Vec<State>,
	) -> State {
		if places.is_empty() {
			// Sparse transducers with large alphabets take most of their moves to these sinks.
			return *self.empty[level as usize].get_or_insert_with(|| {
				let state = result.add_state_with_level(level);
				self.sets.push(places);
				self.worklist.push(state);
				state
			});
		}
		let hash = hash_range(&places);
		let sets = &self.sets;
		let map = &mut self.maps[level as usize];
		if let Some(&(found, _)) = map.find(hash, |&(id, key_hash)| {
			key_hash == hash && sets[id as usize] == places
		}) {
			return found;
		}
		let state = result.add_state_with_level(level);
		if level == 0 && subsets.has_final(&places) {
			result.aut.final_.insert(state);
		}
		map.insert_unique(hash, (state, hash), |&(_, hash)| hash);
		self.sets.push(places);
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
	let initial_res = states.state_of(&mut result, &subsets, 0, initial);
	result.aut.initial.insert(initial_res);

	let mut successors: Successors = Vec::new();
	while let Some(source) = states.worklist.pop() {
		let level = result.levels.get(source);
		subsets.successors(&states.sets[source as usize], level, false, &mut successors);
		let mut post = Vec::with_capacity(successors.len());
		let next_level = if level + 1 == num_levels {
			0
		} else {
			level + 1
		};
		let may_skip = next_level != 0 && symbols.len() <= 1;
		for (letter, mut targets) in successors.drain(..) {
			let mut target_level = next_level;
			if may_skip && subsets.reads_only(&targets, letter) {
				let event_level = subsets.next_event_level(&targets, target_level);
				targets = subsets.follow(&targets, event_level, letter);
				target_level = if event_level == num_levels {
					0
				} else {
					event_level
				};
			}
			post.push(SymbolPost::single(
				letter,
				states.state_of(&mut result, &subsets, target_level, targets),
			));
		}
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
	let mut result = if JumpSubsets::applies(aut, &symbols) {
		determinize_jumps(aut, &symbols)
	} else {
		determinize_unwound(aut, &symbols)?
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

fn has_epsilon(nft: &Nft) -> bool {
	nft.aut
		.delta
		.posts()
		.iter()
		.any(|post| post.last().is_some_and(|entry| entry.symbol == EPSILON))
}

pub(super) fn flat_post(aut: &crate::Nfa, states: &[State], symbol: Symbol) -> Vec<State> {
	let mut result = Vec::new();
	for &state in states {
		let post = aut.delta.state_post(state);
		if symbol == DONT_CARE {
			for symbol_post in post.iter().filter(|post| post.symbol != EPSILON) {
				result.extend_from_slice(&symbol_post.targets);
			}
			continue;
		}
		if let Some(symbol_post) = post.find(symbol) {
			result.extend_from_slice(&symbol_post.targets);
		}
		if symbol != EPSILON
			&& let Some(symbol_post) = post.find(DONT_CARE)
		{
			result.extend_from_slice(&symbol_post.targets);
		}
	}
	result.sort_unstable();
	result.dedup();
	result
}

/// Universality of whole rounds over the epsilon-free flat language; node `.1` is the next tape index.
fn is_universal_flat<const WITNESS: bool>(
	nft: &Nft,
	symbols: &[Symbol],
) -> Result<(bool, Option<Word>), InvalidLevels> {
	type Node = (Vec<State>, usize);
	type Predecessor = Option<(Node, Symbol)>;
	let mut aut = nft.to_nfa_update_copy(symbols, JumpMode::RepeatSymbol)?;
	aut.remove_epsilon(EPSILON);
	let num_levels = nft.levels.num_levels;
	let mut initial = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let initial: Node = (initial, 0);
	let mut worklist = vec![initial.clone()];
	let mut seen = std::collections::HashSet::from([initial.clone()]);
	let mut predecessors = WITNESS.then(|| std::collections::HashMap::from([(initial, None)]));
	while let Some(ref node @ (ref states, level)) = worklist.pop() {
		if level == 0 && !states.iter().any(|state| aut.final_.contains(*state)) {
			if !WITNESS {
				return Ok((false, None));
			}
			let mut word = Vec::new();
			let mut cursor = (*node).clone();
			let predecessors = predecessors.as_mut().expect("witness predecessors");
			while let Some(Some((previous, symbol))) = predecessors.remove(&cursor) {
				word.push(symbol);
				cursor = previous;
			}
			word.reverse();
			return Ok((false, Some(word)));
		}
		for &symbol in symbols {
			let next: Node = (flat_post(&aut, states, symbol), (level + 1) % num_levels);
			if !seen.insert(next.clone()) {
				continue;
			}
			if WITNESS {
				let predecessor: Predecessor = Some(((*node).clone(), symbol));
				predecessors
					.as_mut()
					.expect("witness predecessors")
					.insert(next.clone(), predecessor);
			}
			worklist.push(next);
		}
	}
	Ok((true, None))
}

/// Checks universality by complementing over `alphabet_symbols` and testing emptiness.
///
/// # Errors
///
/// See [`complement`].
pub fn is_universal_naive(nft: &Nft, alphabet_symbols: &[Symbol]) -> Result<bool, InvalidLevels> {
	if has_epsilon(nft) {
		let mut symbols = letters_of(alphabet_symbols);
		symbols.retain(|&symbol| symbol != EPSILON);
		return is_universal_flat::<false>(nft, &symbols).map(|(answer, _)| answer);
	}
	Ok(complement(nft, alphabet_symbols)?.aut.is_lang_empty())
}

/// Checks universality by complementation, returning a shortest accepting run of the complement when
/// nonuniversal. The path names states of the complement, not of `nft`; with EPSILON, only the word is returned.
///
/// # Errors
///
/// See [`complement`].
pub fn is_universal_naive_with_witness(
	nft: &Nft,
	alphabet_symbols: &[Symbol],
) -> Result<(bool, Option<Run>), InvalidLevels> {
	if has_epsilon(nft) {
		let mut symbols = letters_of(alphabet_symbols);
		symbols.retain(|&symbol| symbol != EPSILON);
		let (answer, word) = is_universal_flat::<true>(nft, &symbols)?;
		return Ok((
			answer,
			word.map(|word| Run {
				word,
				path: Vec::new(),
			}),
		));
	}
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

/// Whether sorted `subset` is included in sorted `superset`.
fn includes(superset: &[State], subset: &[State]) -> bool {
	if subset.len() > superset.len() {
		return false;
	}
	let mut at = 0;
	for &state in subset {
		match superset[at..].binary_search(&state) {
			Ok(found) => at += found + 1,
			Err(_) => return false,
		}
	}
	true
}

/// Inserts `succ` into the antichains `processed` and `worklist`: the elements it subsumes go, keeping the order of
/// the others.
fn insert_minimal<T: Clone>(
	processed: &mut Vec<T>,
	worklist: &mut Vec<T>,
	succ: T,
	subsumes: impl Fn(&T, &T) -> bool,
) {
	processed.retain(|other| !subsumes(&succ, other));
	processed.push(succ.clone());
	worklist.retain(|other| !subsumes(&succ, other));
	worklist.push(succ);
}

/// libmata's `Nft::is_universal(alphabet)` with the default parameters ("antichains") over the sorted
/// `alphabet_symbols`, and a rejected flat word when it is not universal.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn is_universal_with_witness(
	nft: &Nft,
	alphabet_symbols: &[Symbol],
) -> Result<(bool, Option<Word>), InvalidLevels> {
	if has_epsilon(nft) {
		let (answer, run) = is_universal_naive_with_witness(nft, alphabet_symbols)?;
		return Ok((answer, run.map(|run| run.word)));
	}
	is_universal_impl::<true>(nft, alphabet_symbols)
}

/// libmata's `Nft::is_universal(alphabet)`, without a counterexample. With EPSILON, uses the whole-round naive
/// subset search instead of treating EPSILON as a literal tape symbol.
///
/// # Errors
///
/// See [`Nft::validate_levels`].
pub fn is_universal(nft: &Nft, alphabet_symbols: &[Symbol]) -> Result<bool, InvalidLevels> {
	if has_epsilon(nft) {
		return is_universal_naive(nft, alphabet_symbols);
	}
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
	if symbols != [DONT_CARE] && JumpSubsets::applies(nft, &symbols) {
		return Ok(is_universal_jumps::<WITNESS>(nft, &symbols));
	}
	let aut = unwound(nft, &symbols)?;
	Ok(is_universal_unwound::<WITNESS>(&aut, &symbols))
}

/// One macrostate reached over `symbol`; `None` is the initial state.
type UnwoundPredecessor = Option<(Vec<State>, Symbol)>;

fn finish_witness(
	mut word: Word,
	symbol: Symbol,
	num_levels: usize,
	initial_symbol: Symbol,
) -> Word {
	word.push(symbol);
	word.reverse();
	// A counterexample contains whole rounds of the tapes.
	while !word.len().is_multiple_of(num_levels) {
		word.push(initial_symbol);
	}
	word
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
	let subsumes = |lhs: &Vec<State>, rhs: &Vec<State>| includes(rhs, lhs);
	if !aut
		.aut
		.initial
		.iter()
		.any(|state| aut.aut.final_.contains(state))
	{
		return (false, WITNESS.then(Vec::new));
	}
	let mut initial = aut.aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let has_transitions = !aut.aut.delta.is_empty();
	let mut worklist = vec![initial.clone()];
	let mut processed = vec![initial.clone()];
	let mut paths = WITNESS.then(|| {
		let mut paths: std::collections::HashMap<Vec<State>, UnwoundPredecessor> =
			std::collections::HashMap::default();
		paths.insert(initial.clone(), UnwoundPredecessor::None);
		paths
	});
	while let Some(state) = worklist.pop() {
		for &symbol in symbols {
			let succ = if has_transitions {
				post(aut, &state, symbol)
			} else {
				Vec::new()
			};
			// An empty macrostate rejects every continuation; otherwise only a round boundary must accept.
			if succ.is_empty()
				|| (aut.levels.get(succ[0]) == 0
					&& !succ.iter().any(|&state| aut.aut.final_.contains(state)))
			{
				let witness = WITNESS.then(|| {
					let mut trav = state;
					let mut word = Word::new();
					while let Some((predecessor, label)) =
						paths.as_mut().expect("witness paths")[&trav].clone()
					{
						word.push(label);
						trav = predecessor;
					}
					finish_witness(word, symbol, aut.levels.num_levels, symbols[0])
				});
				return (false, witness);
			}
			if processed
				.iter()
				.any(|anti_state| subsumes(anti_state, &succ))
			{
				continue;
			}
			insert_minimal(&mut processed, &mut worklist, succ.clone(), subsumes);
			if WITNESS {
				paths
					.as_mut()
					.expect("witness paths")
					.insert(succ, Some((state.clone(), symbol)));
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
	type Node = (Level, Vec<State>);
	type Segment = (Symbol, Symbol, usize);
	let subsumes = |lhs: &Node, rhs: &Node| lhs.0 == rhs.0 && includes(&rhs.1, &lhs.1);

	if !nft
		.aut
		.initial
		.iter()
		.any(|state| nft.aut.final_.contains(state))
	{
		return (false, WITNESS.then(Vec::new));
	}
	let num_levels = nft.levels.num_levels as Level;
	let mut subsets = JumpSubsets::new(nft, symbols);
	let mut initial = nft.aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let initial: Node = (0, initial);
	let mut worklist = vec![initial.clone()];
	let mut processed = vec![initial.clone()];
	let mut paths = WITNESS.then(|| {
		let mut paths = std::collections::HashMap::<Node, Option<(Node, Segment)>>::new();
		paths.insert(initial, Option::<(Node, Segment)>::None);
		paths
	});
	let mut successors: Successors = Vec::new();
	let mut steps: Vec<(Segment, Node)> = Vec::new();
	while let Some(ref node @ (level, ref places)) = worklist.pop() {
		steps.clear();
		let event_level = subsets.next_event_level(places, level);
		let length = (event_level - level) as usize;
		let reached_level = if event_level == num_levels {
			0
		} else {
			event_level
		};
		if length > 1 && symbols.len() > 1 {
			steps.push((
				(symbols[1], symbols[0], length),
				(reached_level, subsets.follow_wildcards(places, event_level)),
			));
		} else if length > 1 {
			for &symbol in symbols {
				steps.push((
					(symbol, symbol, length),
					(reached_level, subsets.follow(places, event_level, symbol)),
				));
			}
		} else {
			subsets.successors(places, level, true, &mut successors);
			steps.extend(
				successors
					.drain(..)
					.map(|(symbol, targets)| ((symbol, symbol, 1), (reached_level, targets))),
			);
		}

		for (segment @ (first, _, _), succ) in steps.drain(..) {
			// An empty subset rejects every continuation; otherwise only a round boundary must accept.
			if succ.1.is_empty() || (succ.0 == 0 && !subsets.has_final(&succ.1)) {
				let witness = WITNESS.then(|| {
					let mut trav = node.clone();
					let mut word = Word::new();
					while let Some(Some((predecessor, (first, rest, length)))) =
						paths.as_mut().expect("witness paths").remove(&trav)
					{
						word.push(first);
						word.resize(word.len() + length - 1, rest);
						trav = predecessor;
					}
					word.push(first);
					word.reverse();
					while !word.len().is_multiple_of(nft.levels.num_levels) {
						word.push(symbols[0]);
					}
					word
				});
				return (false, witness);
			}
			if processed.iter().any(|anti_node| subsumes(anti_node, &succ)) {
				continue;
			}
			insert_minimal(&mut processed, &mut worklist, succ.clone(), subsumes);
			if WITNESS {
				paths
					.as_mut()
					.expect("witness paths")
					.insert(succ, Some((node.clone(), segment)));
			}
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
	fn naive_universality_skips_epsilon_in_the_rejected_tuple() {
		let mut nft = Nft::with_states(2, 2);
		nft.aut.initial.insert(0);
		nft.aut.final_.insert(1);
		nft.aut.delta.add(0, EPSILON, 1);
		assert!(!is_universal(&nft, &[7]).unwrap());
		let (default_universal, default_witness) = is_universal_with_witness(&nft, &[7]).unwrap();
		assert!(!default_universal);
		assert_ne!(default_witness.unwrap(), [] as [u32; 0]);
		assert!(!is_universal_naive(&nft, &[7]).unwrap());
		let (universal, witness) = is_universal_naive_with_witness(&nft, &[7]).unwrap();
		assert!(!universal);
		let word = witness.unwrap().word;
		assert_ne!(word, [] as [u32; 0]);
		let words = mk_level_word_from_word(&nft, &word).unwrap();
		assert!(!is_in_lang(&nft, &words, JumpMode::RepeatSymbol).unwrap());
	}
}
