//! Reluctant leftmost replacement transducers of `applications/strings/replace.cc`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::fmt;

use crate::nft::{JumpMode, Nft};
use crate::ops::misc::as_dfa_owned;
use crate::ops::regex::re2;
use crate::ops::{determinize, nft_builder, nft_compose_fast, simulation, structural};
use crate::{EPSILON, Nfa, State, Symbol, Word};

/// Internal marker before a regex match.
pub const BEGIN_MARKER: Symbol = EPSILON - 100;
/// Internal marker after a literal match.
pub const END_MARKER: Symbol = EPSILON - 99;

/// Whether to replace the leftmost occurrence or every occurrence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplaceMode {
	/// Replace only the leftmost occurrence.
	Single,
	/// Replace every occurrence from left to right.
	#[default]
	All,
}

/// An invalid replacement request or a failed composition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplaceError(pub String);

impl fmt::Display for ReplaceError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl Error for ReplaceError {}

impl From<String> for ReplaceError {
	fn from(message: String) -> Self {
		Self(message)
	}
}

/// Removes every transition leaving a final state.
#[must_use]
pub fn reluctant_nfa(mut nfa: Nfa) -> Nfa {
	for state in &nfa.final_ {
		nfa.delta.mutable_state_post(state).clear();
	}
	nfa
}

/// The identity over sorted, unique `symbols`, with `num_levels` tapes.
///
/// # Errors
/// If `num_levels` is zero.
pub fn create_identity(symbols: &[Symbol], num_levels: usize) -> Result<Nft, ReplaceError> {
	if num_levels == 0 {
		return Err(ReplaceError("NFT must have at least one level".to_owned()));
	}
	Ok(nft_builder::create_sigma_star_nft_with_symbols(
		symbols, num_levels,
	))
}

/// The identity with every/only the first `from_symbol` replaced by `replacement`.
///
/// # Errors
/// If `symbols` does not contain `from_symbol`.
pub fn create_identity_with_single_symbol_replace(
	symbols: &[Symbol],
	from_symbol: Symbol,
	replacement: &[Symbol],
	replace_mode: ReplaceMode,
) -> Result<Nft, ReplaceError> {
	let mut nft = create_identity(symbols, 2)?;
	let state_lvl1 = {
		let post = nft.aut.delta.state_post(0);
		let Some(symbol_post) = post.find(from_symbol) else {
			return Err(ReplaceError(
				"Alphabet does not contain symbol being replaced.".to_owned(),
			));
		};
		symbol_post.targets[0]
	};
	nft.aut.delta.mutable_state_post(state_lvl1).clear();
	let mut state_lvl1 = state_lvl1;
	let (&last, prefix) = replacement.split_last().unwrap_or((&EPSILON, &[]));
	for &symbol in prefix {
		let state_lvl0 = nft.add_state_with_level(0);
		nft.aut.add_transition(state_lvl1, symbol, state_lvl0);
		state_lvl1 = nft.add_state_with_level(1);
		nft.aut.add_transition(state_lvl0, EPSILON, state_lvl1);
	}
	match replace_mode {
		ReplaceMode::All => {
			nft.aut.add_transition(state_lvl1, last, 0);
		}
		ReplaceMode::Single => {
			let after_replace = nft.add_state_with_level(0);
			nft.aut.add_transition(state_lvl1, last, after_replace);
			nft.insert_identity_symbols(after_replace, symbols, JumpMode::NoJump);
			nft.aut.final_.insert(after_replace);
		}
	}
	Ok(nft)
}

/// Replaces one symbol by another.
///
/// # Errors
/// If `symbols` does not contain `from_symbol`.
pub fn replace_reluctant_single_symbol(
	from_symbol: Symbol,
	replacement: &[Symbol],
	symbols: &[Symbol],
	replace_mode: ReplaceMode,
) -> Result<Nft, ReplaceError> {
	create_identity_with_single_symbol_replace(symbols, from_symbol, replacement, replace_mode)
}

fn is_prefix(prefix: &[Symbol], word: &[Symbol]) -> bool {
	prefix.len() <= word.len() && prefix == &word[..prefix.len()]
}

fn handle_last_symbol_replacement(
	end_marker: Symbol,
	replace_mode: ReplaceMode,
	nft: &mut Nft,
	symbols: &[Symbol],
	state_lvl1: State,
	replacement: Symbol,
) {
	let initial = nft.aut.initial.iter().next().expect("literal initial");
	match replace_mode {
		ReplaceMode::All => nft.aut.add_transition(state_lvl1, replacement, initial),
		ReplaceMode::Single => {
			let state_lvl0 = nft.add_state_with_level(0);
			nft.aut.add_transition(state_lvl1, replacement, state_lvl0);
			nft.insert_identity_symbols(state_lvl0, symbols, JumpMode::RepeatSymbol);
			let marker_state = nft.add_state_with_level(1);
			nft.aut.add_transition(state_lvl0, end_marker, marker_state);
			let final_ = nft.aut.final_.iter().next().expect("literal final");
			nft.aut.add_transition(marker_state, EPSILON, final_);
		}
	}
}

fn add_replacement_transitions(
	replacement: &[Symbol],
	end_marker: Symbol,
	replace_mode: ReplaceMode,
	state_word_pairs: &[(State, Word)],
	nft: &mut Nft,
	symbols: &[Symbol],
) {
	let mut state_lvl0 = state_word_pairs.last().expect("literal states").0;
	if replacement.is_empty() {
		let state_lvl1 = nft.add_state_with_level(1);
		nft.aut.add_transition(state_lvl0, EPSILON, state_lvl1);
		handle_last_symbol_replacement(end_marker, replace_mode, nft, symbols, state_lvl1, EPSILON);
		return;
	}
	for (index, &symbol) in replacement.iter().enumerate() {
		let state_lvl1 = nft.add_state_with_level(1);
		nft.aut.add_transition(state_lvl0, EPSILON, state_lvl1);
		if index + 1 == replacement.len() {
			handle_last_symbol_replacement(
				end_marker,
				replace_mode,
				nft,
				symbols,
				state_lvl1,
				symbol,
			);
		} else {
			state_lvl0 = nft.add_state_with_level(0);
			nft.aut.add_transition(state_lvl1, symbol, state_lvl0);
		}
	}
}

fn add_generic_literal_transitions(
	literal: &[Symbol],
	state_word_pairs: &[(State, Word)],
	nft: &mut Nft,
	symbols: &[Symbol],
) {
	for i in 0..literal.len() {
		let literal_symbol = literal[i];
		let (word_state, subword) = &state_word_pairs[i];
		for &original_symbol in symbols {
			if original_symbol == literal_symbol {
				let middle = nft.add_state_with_level(1);
				nft.aut.add_transition(*word_state, literal_symbol, middle);
				nft.aut
					.add_transition(middle, EPSILON, state_word_pairs[i + 1].0);
				continue;
			}
			let mut extended = subword.clone();
			extended.push(original_symbol);
			let mut suffix_begin = 0;
			let mut target_state = 0;
			while suffix_begin < extended.len() {
				let suffix = &extended[suffix_begin..];
				if is_prefix(suffix, literal) {
					target_state = suffix.len() as State;
					break;
				}
				suffix_begin += 1;
			}
			let mut state_lvl0 = *word_state;
			let mut symbol = original_symbol;
			for (output_index, &output) in extended.iter().enumerate().take(suffix_begin) {
				let state_lvl1 = nft.add_state_with_level(1);
				nft.aut.add_transition(state_lvl0, symbol, state_lvl1);
				symbol = EPSILON;
				if output_index + 1 == suffix_begin {
					nft.aut.add_transition(state_lvl1, output, target_state);
				} else {
					state_lvl0 = nft.add_state_with_level(0);
					nft.aut.add_transition(state_lvl1, output, state_lvl0);
				}
			}
		}
	}
}

fn add_end_marker_transitions_from_literal_states(
	end_marker: Symbol,
	state_word_pairs: &[(State, Word)],
	nft: &mut Nft,
) {
	let final_ = nft.aut.final_.iter().next().expect("literal final");
	if state_word_pairs.len() <= 3 {
		for &(state, ref word) in &state_word_pairs[..state_word_pairs.len() - 1] {
			let output = nft.add_state_with_level(1);
			nft.aut.add_transition(state, end_marker, output);
			nft.aut
				.add_transition(output, word.first().copied().unwrap_or(EPSILON), final_);
		}
		return;
	}
	let mut order = (1..state_word_pairs.len() - 1)
		.map(|index| &state_word_pairs[index])
		.collect::<Vec<_>>();
	order.sort_by(|lhs, rhs| lhs.1.iter().rev().cmp(rhs.1.iter().rev()));
	// (level-one output state, level-zero continuation entry).
	let mut path = Vec::<(State, State)>::new();
	let empty = nft.add_state_with_level(1);
	nft.aut.add_transition(empty, EPSILON, final_);
	nft.aut
		.add_transition(state_word_pairs[0].0, end_marker, empty);
	let mut previous: Option<&Word> = None;
	for &(state, ref word) in order {
		let reversed = word.iter().rev().copied().collect::<Vec<_>>();
		let shared = previous.map_or(0, |old| {
			reversed
				.iter()
				.zip(old.iter().rev())
				.take_while(|(lhs, rhs)| lhs == rhs)
				.count()
		});
		path.truncate(shared);
		for &symbol in &reversed[shared..] {
			let mut continuation = final_;
			if let Some((output, entry)) = path.last_mut() {
				if *entry == final_ {
					*entry = nft.add_state_with_level(0);
					nft.aut.add_transition(*entry, EPSILON, *output);
				}
				continuation = *entry;
			}
			let output = nft.add_state_with_level(1);
			nft.aut.add_transition(output, symbol, continuation);
			path.push((output, final_));
		}
		nft.aut
			.add_transition(state, end_marker, path.last().expect("nonempty tail").0);
		previous = Some(word);
	}
}

fn replace_literal_nft(
	literal: &[Symbol],
	replacement: &[Symbol],
	symbols: &[Symbol],
	end_marker: Symbol,
	replace_mode: ReplaceMode,
) -> Nft {
	let mut nft = Nft::new(2);
	let initial = nft.add_state_with_level(0);
	nft.aut.initial.insert(initial);
	let mut state_word_pairs = vec![(initial, Word::new())];
	for end in 1..=literal.len() {
		state_word_pairs.push((nft.add_state_with_level(0), literal[..end].to_vec()));
	}
	add_generic_literal_transitions(literal, &state_word_pairs, &mut nft, symbols);
	let final_ = nft.add_state_with_level(0);
	nft.aut.final_.insert(final_);
	add_replacement_transitions(
		replacement,
		end_marker,
		replace_mode,
		&state_word_pairs,
		&mut nft,
		symbols,
	);
	add_end_marker_transitions_from_literal_states(end_marker, &state_word_pairs, &mut nft);
	nft
}

/// Reluctant leftmost literal replacement, with SMT-LIB's empty-literal behavior.
///
/// # Errors
/// If composition of the replacement transducers fails.
pub fn replace_reluctant_literal(
	literal: &[Symbol],
	replacement: &[Symbol],
	symbols: &[Symbol],
	replace_mode: ReplaceMode,
	end_marker: Symbol,
) -> Result<Nft, ReplaceError> {
	if replace_mode == ReplaceMode::All && literal.is_empty() {
		return create_identity(symbols, 2);
	}
	let mut nft_end_marker = create_identity(symbols, 2)?;
	let middle = nft_end_marker.add_state_with_level(1);
	let end_marker_state = nft_end_marker.add_state_with_level(0);
	nft_end_marker.aut.add_transition(0, EPSILON, middle);
	nft_end_marker
		.aut
		.add_transition(middle, end_marker, end_marker_state);
	nft_end_marker.aut.final_.clear();
	nft_end_marker.aut.final_.insert(end_marker_state);
	let nft_literal_replace =
		replace_literal_nft(literal, replacement, symbols, end_marker, replace_mode);
	Ok(nft_compose_fast::compose_fast(
		&nft_end_marker,
		&nft_literal_replace,
		1,
		0,
		true,
		JumpMode::RepeatSymbol,
	)?)
}

fn marker_nft(marker_dfa: &Nfa, marker: Symbol) -> Nft {
	let mut dft = nft_builder::from_nfa_with_levels_zero(marker_dfa, 2, false, None);
	let mut epsilon_moves = Vec::new();
	for source in 0..dft.num_states() as State {
		if let Some(post) = dft.aut.delta.state_post(source).find(EPSILON) {
			epsilon_moves.extend(post.targets.iter().map(|&target| (source, target)));
		}
	}
	for (source, target) in epsilon_moves {
		let marker_state = dft.add_state_with_level(1);
		let post = dft
			.aut
			.delta
			.mutable_state_post(source)
			.find_or_insert(EPSILON);
		post.targets.remove(target);
		dft.aut.add_transition(source, EPSILON, marker_state);
		dft.aut.add_transition(marker_state, marker, target);
	}
	dft
}

struct GenericMarkerDfa {
	dfa: Nfa,
	labeling: BTreeMap<State, BTreeSet<State>>,
	labeling_inv: HashMap<Vec<State>, State>,
	worklist: Vec<State>,
}

impl GenericMarkerDfa {
	fn process_source(
		&mut self,
		regex: &Nfa,
		symbols: &[Symbol],
		source: State,
		source_label: &BTreeSet<State>,
	) {
		let generic_initial = regex.initial.iter().next().expect("DFA initial");
		for &symbol in symbols {
			let mut target_label = BTreeSet::from([generic_initial]);
			for &regex_state in source_label {
				if let Some(post) = regex.delta.state_post(regex_state).find(symbol) {
					target_label.extend(post.targets.iter());
				}
			}
			let key = target_label.iter().copied().collect::<Vec<_>>();
			let target = if let Some(&target) = self.labeling_inv.get(&key) {
				target
			} else {
				let target = self.dfa.add_state();
				self.labeling.insert(target, target_label);
				self.labeling_inv.insert(key, target);
				self.worklist.push(target);
				target
			};
			self.dfa.add_transition(source, symbol, target);
		}
		self.dfa.final_.insert(source);
	}
}

fn generic_marker_dfa(mut regex: Nfa, symbols: &[Symbol]) -> Nfa {
	regex = as_dfa_owned(regex);
	let mut dfa = Nfa::new();
	dfa.initial.insert(0);
	dfa.add_state_at(0);
	let initial_label = BTreeSet::from([regex.initial.iter().next().expect("DFA initial")]);
	let labeling = BTreeMap::from([(0, initial_label.clone())]);
	let labeling_inv = HashMap::from([(initial_label.iter().copied().collect::<Vec<_>>(), 0)]);
	let mut marker = GenericMarkerDfa {
		dfa,
		labeling,
		labeling_inv,
		worklist: vec![0],
	};
	while let Some(source) = marker.worklist.pop() {
		let source_label = marker.labeling[&source].clone();
		if source_label
			.iter()
			.any(|&state| regex.final_.contains(state))
		{
			let end_marker_target = marker.dfa.add_state();
			marker
				.dfa
				.add_transition(source, EPSILON, end_marker_target);
			marker.process_source(&regex, symbols, end_marker_target, &source_label);
		} else {
			marker.process_source(&regex, symbols, source, &source_label);
		}
	}
	marker.dfa
}

fn revert_delta(nfa: &Nfa) -> Nfa {
	let mut reverted = structural::revert(nfa);
	std::mem::swap(&mut reverted.initial, &mut reverted.final_);
	reverted
}

fn begin_marker_nfa(regex: &Nfa, symbols: &[Symbol]) -> Nfa {
	let reversed = structural::revert(regex);
	let generic = generic_marker_dfa(reversed, symbols);
	revert_delta(&generic)
}

fn begin_marker_nft(marker_nfa: &Nfa, begin_marker: Symbol) -> Nft {
	let mut nft = marker_nft(marker_nfa, begin_marker);
	let new_initial = nft.add_state_with_level(0);
	for original_final in nft.aut.final_.iter().collect::<Vec<_>>() {
		nft.aut.add_transition(new_initial, EPSILON, original_final);
	}
	nft.aut.final_ = nft.aut.initial.clone();
	nft.aut.initial.clear();
	nft.aut.initial.insert(new_initial);
	nft
}

fn renamed_state(
	state: State,
	renaming: &mut [State],
	result: &mut Nfa,
	worklist: &mut Vec<State>,
) -> State {
	if renaming[state as usize] == State::MAX {
		renaming[state as usize] = result.add_state();
		worklist.push(state);
	}
	renaming[state as usize]
}

fn reluctant_nfa_with_marker(nfa: &Nfa, marker: Symbol, symbols: &[Symbol]) -> Nfa {
	let mut result = Nfa::new();
	let mut renaming = vec![State::MAX; nfa.num_states()];
	let mut worklist = Vec::new();
	for initial in &nfa.initial {
		let renamed = renamed_state(initial, &mut renaming, &mut result, &mut worklist);
		result.initial.insert(renamed);
	}
	while let Some(state) = worklist.pop() {
		let source = renaming[state as usize];
		if nfa.final_.contains(state) {
			result.final_.insert(source);
			continue;
		}
		for post in nfa.delta.state_post(state).iter() {
			if !symbols.contains(&post.symbol) {
				continue;
			}
			for &target in &post.targets {
				let renamed = renamed_state(target, &mut renaming, &mut result, &mut worklist);
				result.add_transition(source, post.symbol, renamed);
			}
		}
		result.add_transition(source, marker, source);
	}
	simulation::reduce(&result)
}

fn reluctant_leftmost_nft(
	nfa: &Nfa,
	symbols: &[Symbol],
	begin_marker: Symbol,
	replacement: &[Symbol],
	replace_mode: ReplaceMode,
) -> Nft {
	let nfa = reluctant_nfa_with_marker(nfa, begin_marker, symbols);
	let mut nft = nft_builder::from_nfa_with_levels_zero(&nfa, 2, true, Some(EPSILON));
	let initial = nft.add_state_with_level(0);
	nft.insert_identity_symbols(initial, symbols, JumpMode::RepeatSymbol);
	let current = nft.add_state_with_level(1);
	nft.aut.add_transition(initial, begin_marker, current);
	let old_initial = nft.aut.initial.clone();
	for target in &old_initial {
		nft.aut.add_transition(current, EPSILON, target);
	}
	let replacement_begin = nft.add_state_with_level(1);
	for regex_final in nft.aut.final_.iter().collect::<Vec<_>>() {
		nft.aut
			.add_transition(regex_final, EPSILON, replacement_begin);
	}
	nft.aut.final_.clear();
	let replacement_end = match replace_mode {
		ReplaceMode::All => initial,
		ReplaceMode::Single => {
			let final_ = nft.add_state_with_level(0);
			nft.aut.final_.insert(final_);
			nft.insert_identity_symbols(final_, symbols, JumpMode::RepeatSymbol);
			nft.insert_word_by_levels(final_, &[vec![begin_marker], vec![EPSILON]], final_);
			final_
		}
	};
	let mut current = replacement_begin;
	for &symbol in &replacement[..replacement.len().saturating_sub(1)] {
		let after_letter = nft.add_state_with_level(0);
		nft.aut.add_transition(current, symbol, after_letter);
		current = nft.add_state_with_level(1);
		nft.aut.add_transition(after_letter, EPSILON, current);
	}
	nft.aut.add_transition(
		current,
		replacement.last().copied().unwrap_or(EPSILON),
		replacement_end,
	);
	nft.aut.initial.clear();
	nft.aut.initial.insert(initial);
	nft.aut.final_.insert(initial);
	nft
}

/// Reluctant leftmost replacement of an RE2 `pattern`, parsed without reduction and then determinized.
///
/// # Errors
/// If RE2 rejects `pattern` or exceeds its memory budget, or if replacement composition fails.
pub fn replace_reluctant_regex_pattern(
	pattern: &[u8],
	replacement: &[Symbol],
	symbols: &[Symbol],
	replace_mode: ReplaceMode,
	begin_marker: Symbol,
) -> Result<Nft, ReplaceError> {
	let aut =
		re2::create_from_regex(pattern, false).map_err(|error| ReplaceError(error.to_string()))?;
	let aut = determinize::determinize(
		&aut,
		determinize::DeterminizationAlgorithm::default(),
		determinize::DeterminizationReduction::default(),
	);
	replace_reluctant_regex(aut, replacement, symbols, replace_mode, begin_marker)
}

/// Reluctant leftmost replacement of the language of `aut`, with SMT-LIB's empty-match behavior.
///
/// # Errors
/// If composition of the replacement transducers fails.
///
/// # Panics
/// If a nonempty automaton has no initial state.
pub fn replace_reluctant_regex(
	mut aut: Nfa,
	replacement: &[Symbol],
	symbols: &[Symbol],
	replace_mode: ReplaceMode,
	begin_marker: Symbol,
) -> Result<Nft, ReplaceError> {
	if aut.is_lang_empty() {
		return create_identity(symbols, 2);
	}
	if replace_mode == ReplaceMode::All {
		aut.unify_initial(true);
		let initial = aut.initial.iter().next().expect("unified initial");
		aut.final_.remove(initial);
	}
	let dft_begin = begin_marker_nft(&begin_marker_nfa(&aut, symbols), begin_marker);
	let replace = reluctant_leftmost_nft(&aut, symbols, begin_marker, replacement, replace_mode);
	Ok(nft_compose_fast::compose_fast(
		&dft_begin,
		&replace,
		1,
		0,
		true,
		JumpMode::RepeatSymbol,
	)?)
}
