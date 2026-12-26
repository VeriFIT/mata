//! Tuple-word posts, membership and word enumeration on interval NFTs.

use std::collections::{BTreeSet, VecDeque};
use std::mem::ManuallyDrop;

use crate::nfaintv::{Interval, IntervalPost};
use crate::nftintv::NftIntv;
use crate::ops::nft_product;
use crate::ops::nft_word::{
	self, PostOptions, PostQuery, PostResult, SingleStepPost, WordQueryError, WordSearchTarget,
};
use crate::{DONT_CARE, EPSILON, JumpMode, SmallStateSet, State, Symbol, Word};

use super::partition::{AlphabetPartition, JumpClasses};

pub use crate::ops::nft_word::{EarlyExit, UnsupportedJumpMode};

impl WordSearchTarget for NftIntv {
	fn num_states(&self) -> usize {
		NftIntv::num_states(self)
	}
	fn levels(&self) -> &crate::Levels {
		&self.levels
	}
	fn is_final(&self, state: State) -> bool {
		self.final_.contains(state)
	}
	fn has_no_transitions(&self) -> bool {
		self.delta.is_empty()
	}
	fn for_each_move(
		&self,
		query: &PostQuery<'_>,
		positions: &[usize],
		state: State,
		symbol_filter: Option<Symbol>,
		expand: &mut dyn FnMut(Symbol, &SmallStateSet) -> bool,
	) {
		let post = &self.delta[state];
		match symbol_filter {
			None => {
				// libmata's `IntervalMoves`: the generic lower bound and each concrete input within a wide
				// interval are candidate symbols; the search tries them and deduplicates configurations.
				let mut inputs = Vec::new();
				let mut inputs_collected = false;
				for entry in post.entries() {
					if entry.interval.lo == entry.interval.hi {
						if expand(entry.interval.lo, &entry.targets) {
							return;
						}
						continue;
					}
					if !inputs_collected {
						inputs_collected = true;
						if query.jump_mode != JumpMode::AppendDontCares {
							for used in query.num_of_used_below[self.levels.get(state) as usize]
								..query.used_levels.len()
							{
								let word = query.used_words[used];
								if positions[used] < word.len() && word[positions[used]] < DONT_CARE
								{
									inputs.push(word[positions[used]]);
								}
							}
							inputs.sort_unstable();
							inputs.dedup();
						}
					}
					let mut generic = entry.interval.lo;
					for &input in &inputs {
						if input < entry.interval.lo {
							continue;
						}
						if input > entry.interval.hi {
							break;
						}
						if generic < input && expand(generic, &entry.targets) {
							return;
						}
						if expand(input, &entry.targets) {
							return;
						}
						generic = input;
					}
					if generic <= entry.interval.hi && expand(generic, &entry.targets) {
						return;
					}
				}
			}
			Some(symbol) => {
				if let Some(targets) = post.find(EPSILON)
					&& expand(EPSILON, targets)
				{
					return;
				}
				if symbol != EPSILON {
					if let Some(targets) = post.find(symbol)
						&& expand(symbol, targets)
					{
						return;
					}
					if let Some(targets) = post.find(DONT_CARE) {
						expand(DONT_CARE, targets);
					}
				}
			}
		}
	}
}

impl SingleStepPost for IntervalPost {
	fn has_epsilon(&self) -> bool {
		self.entries()
			.last()
			.is_some_and(|entry| entry.interval.hi == EPSILON)
	}

	fn targets(&self, symbol: Symbol) -> Option<&SmallStateSet> {
		self.find(symbol)
	}

	fn all_targets(&self) -> impl Iterator<Item = &SmallStateSet> {
		self.entries().iter().map(|entry| &entry.targets)
	}
}

/// Owning shortlex interval-word iterator. The boxed NFT keeps the explicit lazy search's borrow alive.
#[derive(Debug)]
pub struct NftIntvWordsLazy {
	_nft: Box<crate::Nft>,
	search: ManuallyDrop<nft_word::NftWordsLazy<'static>>,
	partition: AlphabetPartition,
}

impl NftIntvWordsLazy {
	fn new(aut: &NftIntv, max_length: Option<usize>, jump_mode: JumpMode) -> Self {
		let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Labels);
		let nft = Box::new(partition.to_nft(aut));
		// SAFETY: the boxed allocation remains at a stable address until `drop`, which destroys `search` first.
		let borrowed: &'static crate::Nft = unsafe { &*std::ptr::from_ref(nft.as_ref()) };
		let search = ManuallyDrop::new(borrowed.get_words_lazy(max_length, jump_mode));
		Self {
			_nft: nft,
			search,
			partition,
		}
	}
}

impl Iterator for NftIntvWordsLazy {
	type Item = Result<Vec<Interval>, UnsupportedJumpMode>;

	fn next(&mut self) -> Option<Self::Item> {
		self.search
			.next()
			.map(|word| word.map(|word| self.partition.to_interval_word(&word)))
	}
}

impl Drop for NftIntvWordsLazy {
	fn drop(&mut self) {
		// SAFETY: `search` was initialized once and is dropped exactly once, before `nft`.
		unsafe { ManuallyDrop::drop(&mut self.search) };
	}
}

/// General multiword post with tape selection and optional early exit.
///
/// # Errors
/// When tape counts differ, a source is not level zero, or a mapped level is invalid.
pub fn post_words(
	aut: &NftIntv,
	states: &[State],
	words: &[Vec<Symbol>],
	options: PostOptions<'_>,
	epsilon_closure_after: bool,
	jump_mode: JumpMode,
	early_exit: Option<nft_word::EarlyExit<'_>>,
) -> Result<PostResult, WordQueryError> {
	if words.len() != aut.levels.num_levels {
		return Err(WordQueryError(format!(
			"Invalid number of tracks. Expected {}.",
			aut.levels.num_levels
		)));
	}
	if states.iter().any(|&state| aut.levels.get(state) != 0) {
		return Err(WordQueryError(
			"post: source states must be on level 0".to_owned(),
		));
	}
	// The direct interval search skips the partition, whose jump splitting is proportional to the symbols.
	let (owned, mask) = nft_word::resolve_post_options(aut.levels.num_levels, words, options)?;
	let words: &[Vec<Symbol>] = owned.as_deref().unwrap_or(words);
	let stop = nft_word::PostStop {
		at_final: false,
		match_prefix: false,
		early_exit,
	};
	let (result, _) = nft_word::post_by_words(
		aut,
		states,
		words,
		&mask,
		epsilon_closure_after,
		jump_mode,
		stop,
	);
	Ok(result)
}

/// Exact or prefix tuple-word membership with concrete input symbols.
///
/// # Errors
/// When `words` does not contain one word per tape.
pub fn is_in_lang_by_levels(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	match_prefix: bool,
	jump_mode: JumpMode,
	has_epsilon_cycles: bool,
) -> Result<bool, WordQueryError> {
	if words.len() != aut.levels.num_levels {
		return Err(WordQueryError(format!(
			"Invalid number of tracks. Expected {}.",
			aut.levels.num_levels
		)));
	}
	if matches!(jump_mode, JumpMode::RepeatSymbol | JumpMode::NoJump) && !has_epsilon_cycles {
		let has_literal_epsilon = words.iter().any(|word| word.contains(&EPSILON));
		if (!has_literal_epsilon || !aut.contains_jump_transitions())
			&& let Some(accepted) = repeat_symbol_membership(aut, words, match_prefix)
		{
			return Ok(accepted);
		}
	}
	Ok(reaches_final_by_levels_intv(
		aut,
		words,
		match_prefix,
		jump_mode,
	))
}

/// Direct general membership search on intervals, avoiding the partition construction.
fn reaches_final_by_levels_intv(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	match_prefix: bool,
	jump_mode: JumpMode,
) -> bool {
	let mut initial: Vec<State> = aut.initial.as_slice().to_vec();
	initial.sort_unstable();
	let mask = vec![true; words.len()];
	let stop = nft_word::PostStop {
		at_final: true,
		match_prefix,
		early_exit: None,
	};
	let (_, stopped) = nft_word::post_by_words(aut, &initial, words, &mask, true, jump_mode, stop);
	stopped
}

/// Direct interval membership without building a partition (libmata's `is_in_lang_by_levels_repeat_symbol`).
/// Returns `None` when the configuration bound proves repeated expansion and the general search must run.
#[allow(clippy::too_many_lines)] // Direct port of the C++ construction; splitting it would obscure the correspondence.
fn repeat_symbol_membership(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	match_prefix: bool,
) -> Option<bool> {
	let mut max_num_configurations = aut.num_states() as u64 + 1;
	for word in words {
		let radix = word.len() as u64 + 1;
		if max_num_configurations > u64::MAX / radix {
			max_num_configurations = u64::MAX;
			break;
		}
		max_num_configurations *= radix;
	}
	let words_match = |positions: &[usize]| {
		match_prefix
			|| positions
				.iter()
				.zip(words)
				.all(|(&position, word)| position == word.len())
	};
	let zero = vec![0; words.len()];
	if aut.initial.iter().any(|state| aut.final_.contains(state)) && words_match(&zero) {
		return Some(true);
	}
	let mut worklist = VecDeque::new();
	for state in &aut.initial {
		worklist.push_back((state, zero.clone()));
	}
	let mut expanded = 0u64;
	while let Some((state, positions)) = worklist.pop_front() {
		if expanded == max_num_configurations {
			return None;
		}
		expanded += 1;
		let level = aut.levels.get(state) as usize;
		let post = &aut.delta[state];
		if let Some(targets) = post.find(EPSILON) {
			for &target in targets {
				if aut.levels.get(target) == 0
					&& aut.final_.contains(target)
					&& words_match(&positions)
				{
					return Some(true);
				}
				worklist.push_back((target, positions.clone()));
			}
		}
		if positions[level] == words[level].len() {
			continue;
		}
		let current_symbol = words[level][positions[level]];

		// A wide interval fixes its symbol on the first ordinary input it meets; later levels must repeat it.
		let mut handle_entry = |entry: &crate::nfaintv::IntervalPostEntry, positions: &[usize]| {
			let mut accepted = false;
			for &target in &entry.targets {
				let target_level = aut.levels.get(target) as usize;
				let mut next = positions.to_vec();
				let mut symbol =
					(entry.interval.lo == entry.interval.hi).then_some(entry.interval.lo);
				let mut failed = false;
				let mut loop_level = level;
				loop {
					if loop_level == target_level && !(level == 0 && target_level == 0) {
						break;
					}
					if next[loop_level] == words[loop_level].len() {
						failed = true;
						break;
					}
					let input = words[loop_level][next[loop_level]];
					if let Some(sym) = symbol {
						if !nft_product::symbols_match(sym, input) {
							failed = true;
							break;
						}
					} else if input == EPSILON
						|| (input != DONT_CARE
							&& (input < entry.interval.lo || input > entry.interval.hi))
					{
						failed = true;
						break;
					} else if input != DONT_CARE {
						symbol = Some(input);
					}
					next[loop_level] += 1;
					loop_level = (loop_level + 1) % words.len();
					if level == 0 && target_level == 0 && loop_level == 0 {
						break;
					}
				}
				if failed {
					continue;
				}
				if target_level == 0 && aut.final_.contains(target) && words_match(&next) {
					accepted = true;
					break;
				}
				worklist.push_back((target, next));
			}
			accepted
		};

		if current_symbol == DONT_CARE {
			for entry in post.entries() {
				if entry.interval.lo == EPSILON {
					continue;
				}
				if handle_entry(entry, &positions) {
					return Some(true);
				}
			}
		}
		if current_symbol != EPSILON
			&& let Some(entry) = post
				.entries()
				.iter()
				.find(|entry| entry.interval.contains(DONT_CARE))
			&& handle_entry(entry, &positions)
		{
			return Some(true);
		}
		if let Some(entry) = post
			.entries()
			.iter()
			.find(|entry| entry.interval.contains(current_symbol))
			&& handle_entry(entry, &positions)
		{
			return Some(true);
		}
	}
	Some(false)
}

/// Exact tuple-word membership.
///
/// # Errors
/// When `words` does not contain one word per tape.
pub fn is_in_lang(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
) -> Result<bool, WordQueryError> {
	is_in_lang_by_levels(aut, words, false, jump_mode, true)
}

/// Prefix tuple-word membership.
///
/// # Errors
/// When `words` does not contain one word per tape.
pub fn is_in_lang_prefix_by_levels(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
	has_epsilon_cycles: bool,
) -> Result<bool, WordQueryError> {
	is_in_lang_by_levels(aut, words, true, jump_mode, has_epsilon_cycles)
}

/// Reads concrete tape words and returns reachable level-zero states.
///
/// # Errors
/// When `words` does not contain one word per tape.
pub fn read_word_by_levels(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
	jump_mode: JumpMode,
) -> Result<SmallStateSet, WordQueryError> {
	if words.len() != aut.levels.num_levels {
		return Err(WordQueryError(format!(
			"Invalid number of tracks. Expected {}.",
			aut.levels.num_levels
		)));
	}
	if let Some(states) =
		nft_word::read_word_single_step(&aut.levels, aut.initial.as_slice(), words, |state| {
			&aut.delta[state]
		}) {
		return Ok(states);
	}
	// The direct interval search skips the partition, whose jump splitting is proportional to the symbols.
	let initial = {
		let mut initial: Vec<State> = aut.initial.as_slice().to_vec();
		initial.sort_unstable();
		initial
	};
	let mask = vec![true; words.len()];
	let stop = nft_word::PostStop {
		at_final: false,
		match_prefix: false,
		early_exit: None,
	};
	let (result, _) = nft_word::post_by_words(aut, &initial, words, &mask, true, jump_mode, stop);
	Ok(result.states)
}

/// Reads a flat concrete tape-interleaved word.
///
/// # Errors
/// When the flat word cannot be split into complete tape rounds.
pub fn read_word(
	aut: &NftIntv,
	word: &[Symbol],
	jump_mode: JumpMode,
) -> Result<SmallStateSet, WordQueryError> {
	let words = aut.mk_level_word_from_word(word)?;
	read_word_by_levels(aut, &words, jump_mode)
}

/// Accepted flat words of elementary intervals. Repeated positions originating in one jump remain correlated.
///
/// # Errors
/// Under `NoJump`, when a transition spanning multiple tapes is encountered.
pub fn get_words(
	aut: &NftIntv,
	max_length: Option<usize>,
	jump_mode: JumpMode,
) -> Result<BTreeSet<Vec<Interval>>, UnsupportedJumpMode> {
	let partition = AlphabetPartition::new(&[aut], &[], JumpClasses::Labels);
	let nft = partition.to_nft(aut);
	Ok(nft
		.get_words(max_length, jump_mode)?
		.into_iter()
		.map(|word| partition.to_interval_word(&word))
		.collect())
}

/// Lazy shortlex interval words, owning the numbered automaton so no symbol enumeration is needed.
#[must_use]
pub fn get_words_lazy(
	aut: &NftIntv,
	max_length: Option<usize>,
	jump_mode: JumpMode,
) -> NftIntvWordsLazy {
	NftIntvWordsLazy::new(aut, max_length, jump_mode)
}

/// Splits a flat word into tape words.
///
/// # Errors
/// When the flat length is not a whole number of rounds.
pub fn mk_level_word_from_word(
	aut: &NftIntv,
	word: &[Symbol],
) -> Result<Vec<Word>, WordQueryError> {
	aut.mk_level_word_from_word(word)
}

/// Concatenates tape words into a flat word.
///
/// # Errors
/// When `words` does not contain one word per tape.
pub fn mk_word_from_level_word(
	aut: &NftIntv,
	words: &[Vec<Symbol>],
) -> Result<Word, WordQueryError> {
	aut.mk_word_from_level_word(words)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn lazy_words_match_the_bounded_eager_search() {
		let aut =
			super::super::builder::create_sigma_star_nft_with_intervals(&[Interval::new(1, 2)], 2);
		let expected: Vec<_> = get_words(&aut, Some(3), JumpMode::RepeatSymbol)
			.expect("repeat jumps")
			.into_iter()
			.collect();
		let actual: Vec<_> = get_words_lazy(&aut, Some(3), JumpMode::RepeatSymbol)
			.map(|word| word.expect("repeat jumps"))
			.collect();
		assert_eq!(actual, expected);
	}

	#[test]
	fn direct_membership_correlates_wide_jumps_and_skips_epsilon_links() {
		let mut aut = NftIntv::with_states(1, 2);
		aut.initial.insert(0);
		let middle = aut.add_state_with_level(1);
		aut.add_transition(0, Interval::new(1, 3), middle);
		let finish = aut.add_state();
		aut.add_transition(middle, Interval::singleton(1), finish);
		aut.final_.insert(finish);
		for (words, expected) in [
			(vec![vec![2], vec![2]], false),
			(vec![vec![2], vec![1]], true),
			(vec![vec![2], vec![EPSILON]], false),
			(vec![vec![2], vec![]], false),
		] {
			assert_eq!(
				is_in_lang_by_levels(&aut, &words, false, JumpMode::RepeatSymbol, true)
					.expect("valid tapes"),
				expected,
				"words {words:?}"
			);
		}
	}

	#[test]
	fn post_words_translates_level_words() {
		let mut aut = NftIntv::with_states(1, 2);
		aut.initial.insert(0);
		let middle = aut.add_state_with_level(1);
		aut.add_transition(0, Interval::new(5, 7), middle);
		let finish = aut.add_state();
		aut.add_transition(middle, Interval::singleton(5), finish);
		aut.final_.insert(finish);
		// A level word is a concrete symbol; before the direct search it went through the partition as a
		// class number, and a class with a different index silently read another symbol (or none).
		let options = PostOptions::Levels(&[(0, vec![5]), (1, vec![5])]);
		assert_eq!(
			post_words(
				&aut,
				&[0],
				&[vec![], vec![]],
				options,
				true,
				JumpMode::RepeatSymbol,
				None
			)
			.expect("valid tapes")
			.states,
			SmallStateSet::from_sorted(&[finish]),
		);
	}

	#[test]
	fn direct_read_word_by_levels_correlates_the_partitioned_search() {
		let mut aut = NftIntv::with_states(1, 2);
		aut.initial.insert(0);
		let middle = aut.add_state_with_level(1);
		aut.add_transition(0, Interval::new(1, 3), middle);
		let finish = aut.add_state();
		aut.add_transition(middle, Interval::singleton(1), finish);
		aut.final_.insert(finish);
		for words in [&[vec![2], vec![1]], &[vec![1], vec![2]]] {
			let partition = super::super::partition::AlphabetPartition::new(
				&[&aut],
				&[],
				super::super::partition::JumpClasses::Singletons,
			);
			let nft = partition.to_nft(&aut);
			let numbered: Vec<_> = words
				.iter()
				.map(|word| partition.to_number_word(word))
				.collect();
			assert_eq!(
				read_word_by_levels(&aut, words, JumpMode::RepeatSymbol).expect("valid tapes"),
				crate::ops::nft_word::read_word_by_levels(&nft, &numbered, JumpMode::RepeatSymbol)
					.expect("valid tapes"),
				"words {words:?}"
			);
		}
	}

	#[test]
	fn read_word_unites_wide_interval_frontiers_and_closes_epsilon() {
		let mut aut = NftIntv::with_states(1, 2);
		aut.initial.insert(0);
		let middles: Vec<_> = (0..40).map(|_| aut.add_state_with_level(1)).collect();
		let ends: Vec<_> = (0..40).map(|_| aut.add_state()).collect();
		for middle in middles {
			aut.add_transition(0, Interval::new(1, 1_000_000), middle);
			for &end in &ends {
				aut.add_transition(middle, Interval::new(3, 5), end);
			}
		}
		for first in [1, 1_000_000, DONT_CARE] {
			let reached =
				read_word_by_levels(&aut, &[vec![first], vec![4]], JumpMode::NoJump).unwrap();
			assert_eq!(reached.as_slice(), ends);
		}
		let words = [vec![1], vec![2]];
		assert!(
			read_word_by_levels(&aut, &words, JumpMode::NoJump)
				.unwrap()
				.is_empty()
		);

		let mut expected = ends;
		let finish = aut.add_state();
		aut.add_transition(expected[0], Interval::singleton(EPSILON), finish);
		expected.push(finish);
		let reached =
			read_word_by_levels(&aut, &[vec![1], vec![4]], JumpMode::RepeatSymbol).unwrap();
		assert_eq!(reached.as_slice(), expected);
	}

	#[test]
	fn direct_membership_handles_epsilon_jumps_and_literal_markers() {
		let mut aut = NftIntv::with_states(1, 2);
		aut.initial.insert(0);
		aut.add_transition(0, Interval::singleton(EPSILON), 0);
		let finish = aut.add_state();
		aut.add_transition(0, Interval::singleton(1), finish);
		aut.final_.insert(finish);
		for (words, expected) in [
			(vec![vec![1], vec![1]], true),
			(vec![vec![EPSILON], vec![EPSILON]], false),
			(vec![vec![], vec![]], false),
			(vec![vec![1], vec![2]], false),
		] {
			assert_eq!(
				is_in_lang_by_levels(&aut, &words, false, JumpMode::RepeatSymbol, false)
					.expect("valid tapes"),
				expected,
				"words {words:?}"
			);
		}
	}
}
