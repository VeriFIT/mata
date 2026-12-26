//! Replacement transducers over interval alphabets (`applications/strings/replace-intv.cc`).

use std::collections::HashMap;

use crate::nfaintv::{
	DONT_CARE as INTERVAL_DONT_CARE, Interval, IntervalPostBuilder, IntervalPostEntry, NfaIntv,
};
use crate::nftintv::NftIntv;
use crate::ops::determinize::{DeterminizationAlgorithm, DeterminizationReduction};
use crate::ops::nfaintv;
use crate::{EPSILON, SparseSet, State, Symbol};

use super::{ReplaceError, ReplaceMode};

fn check_alphabet(alphabet: &[Interval]) -> Result<(), ReplaceError> {
	for (index, &interval) in alphabet.iter().enumerate() {
		if interval.lo > interval.hi || interval.hi >= INTERVAL_DONT_CARE {
			return Err(ReplaceError(
				"A replace alphabet holds non-empty intervals without DONT_CARE and EPSILON"
					.to_owned(),
			));
		}
		if index > 0 && alphabet[index - 1].hi >= interval.lo {
			return Err(ReplaceError(
				"A replace alphabet holds sorted disjoint intervals".to_owned(),
			));
		}
	}
	Ok(())
}

fn alphabet_contains(alphabet: &[Interval], symbol: Symbol) -> bool {
	let upper = alphabet.partition_point(|interval| interval.lo <= symbol);
	upper > 0 && alphabet[upper - 1].contains(symbol)
}

/// `alphabet` without the sorted, unique `symbols`.
fn remove_symbols(alphabet: &[Interval], symbols: &[Symbol]) -> Vec<Interval> {
	let mut result = Vec::new();
	let mut symbol_index = 0;
	for interval in alphabet {
		let mut lo = u64::from(interval.lo);
		while symbol_index < symbols.len() && symbols[symbol_index] <= interval.hi {
			let symbol = symbols[symbol_index];
			symbol_index += 1;
			if u64::from(symbol) < lo {
				continue;
			}
			if u64::from(symbol) > lo {
				result.push(Interval::new(lo as Symbol, symbol - 1));
			}
			lo = u64::from(symbol) + 1;
		}
		if lo <= u64::from(interval.hi) {
			result.push(Interval::new(lo as Symbol, interval.hi));
		}
	}
	result
}

trait EntryInterval {
	fn entry_interval(&self) -> Interval;
}

impl EntryInterval for Interval {
	fn entry_interval(&self) -> Interval {
		*self
	}
}

impl EntryInterval for IntervalPostEntry {
	fn entry_interval(&self) -> Interval {
		self.interval
	}
}

fn for_each_overlap<L: EntryInterval, R: EntryInterval>(
	lhs: &[L],
	rhs: &[R],
	mut visit: impl FnMut(Interval, &L, &R),
) {
	let mut rhs_begin = 0;
	for lhs_entry in lhs {
		let lhs_interval = lhs_entry.entry_interval();
		while rhs_begin < rhs.len() && rhs[rhs_begin].entry_interval().hi < lhs_interval.lo {
			rhs_begin += 1;
		}
		let mut rhs_index = rhs_begin;
		while rhs_index < rhs.len() && rhs[rhs_index].entry_interval().lo <= lhs_interval.hi {
			let rhs_entry = &rhs[rhs_index];
			let rhs_interval = rhs_entry.entry_interval();
			visit(
				Interval::new(
					lhs_interval.lo.max(rhs_interval.lo),
					lhs_interval.hi.min(rhs_interval.hi),
				),
				lhs_entry,
				rhs_entry,
			);
			rhs_index += 1;
		}
	}
}

#[derive(Default)]
struct TransducerBuilder {
	nft: NftIntv,
	silent_heads: HashMap<State, State>,
}

impl TransducerBuilder {
	fn new() -> Self {
		Self {
			nft: NftIntv::new(2),
			silent_heads: HashMap::new(),
		}
	}

	fn add_state(&mut self) -> State {
		self.nft.add_state_with_level(0)
	}

	fn transduce(&mut self, source: State, read: Interval, output: &[Symbol], target: State) {
		let head = self.output_head(output, target);
		self.nft.add_transition(source, read, head);
	}

	fn output_head(&mut self, output: &[Symbol], target: State) -> State {
		if output.is_empty() {
			if let Some(&head) = self.silent_heads.get(&target) {
				return head;
			}
			let head = self.nft.add_state_with_level(1);
			self.nft
				.add_transition(head, Interval::singleton(EPSILON), target);
			self.silent_heads.insert(target, head);
			return head;
		}
		let head = self.nft.add_state_with_level(1);
		let mut state_lvl1 = head;
		for &symbol in &output[..output.len() - 1] {
			let state_lvl0 = self.nft.add_state_with_level(0);
			self.nft
				.add_transition(state_lvl1, Interval::singleton(symbol), state_lvl0);
			state_lvl1 = self.nft.add_state_with_level(1);
			self.nft
				.add_transition(state_lvl0, Interval::singleton(EPSILON), state_lvl1);
		}
		self.nft.add_transition(
			state_lvl1,
			Interval::singleton(*output.last().expect("nonempty output")),
			target,
		);
		head
	}

	fn cached_output_head(
		&mut self,
		cache: &mut HashMap<State, State>,
		output: &[Symbol],
		target: State,
	) -> State {
		if let Some(&head) = cache.get(&target) {
			return head;
		}
		let head = self.output_head(output, target);
		cache.insert(target, head);
		head
	}

	fn copy(&mut self, source: State, intervals: &[Interval], target: State) {
		for &interval in intervals {
			self.nft.add_transition(source, interval, target);
		}
	}
}

/// The longest literal prefix that is a suffix of `literal[..i] + c`, at most `i`.
fn border(literal: &[Symbol], i: usize, c: Symbol) -> usize {
	for k in (1..=i).rev() {
		if literal[k - 1] == c && literal[..k - 1] == literal[i + 1 - k..i] {
			return k;
		}
	}
	0
}

fn renamed_interval_state(
	state: State,
	renaming: &mut [State],
	matcher: &mut NfaIntv,
	worklist: &mut Vec<State>,
) -> State {
	if renaming[state as usize] == State::MAX {
		renaming[state as usize] = matcher.add_state();
		worklist.push(state);
	}
	renaming[state as usize]
}

fn reluctant_matcher(regex: &NfaIntv, alphabet: &[Interval]) -> NfaIntv {
	let mut matcher = NfaIntv::new();
	let mut renaming = vec![State::MAX; regex.num_states()];
	let mut worklist = Vec::new();
	for initial in &regex.initial {
		let renamed = renamed_interval_state(initial, &mut renaming, &mut matcher, &mut worklist);
		matcher.initial.insert(renamed);
	}
	while let Some(state) = worklist.pop() {
		let source = renaming[state as usize];
		if regex.final_.contains(state) {
			matcher.final_.insert(source);
			continue;
		}
		for_each_overlap(
			regex.delta.state_post(state).entries(),
			alphabet,
			|piece, entry, _| {
				for &target in &entry.targets {
					let renamed =
						renamed_interval_state(target, &mut renaming, &mut matcher, &mut worklist);
					matcher.add_transition(source, piece, renamed);
				}
			},
		);
	}
	matcher.trim();
	matcher
}

/// Marks match starts with epsilon in an NFA that accepts every input word once.
fn begin_marker_nfa_intv(regex: &NfaIntv, alphabet: &[Interval]) -> NfaIntv {
	let mut reversed = nfaintv::revert(regex);
	let start = reversed.add_state();
	let mut post_builder = IntervalPostBuilder::new();
	for initial in &reversed.initial {
		post_builder.add_post(reversed.delta.state_post(initial));
	}
	for &interval in alphabet {
		post_builder.add(interval, start);
	}
	*reversed.delta.mutable_post(start) = post_builder.build();
	if reversed
		.initial
		.iter()
		.any(|state| reversed.final_.contains(state))
	{
		reversed.final_.insert(start);
	}
	reversed.initial.clear();
	reversed.initial.insert(start);
	let mut marked = nfaintv::determinize_with_subset_map(
		&reversed,
		DeterminizationAlgorithm::FourRussians,
		DeterminizationReduction::None,
		Some(alphabet),
	)
	.0;
	let mut accepting = SparseSet::new();
	for state in 0..marked.num_states() as State {
		if !marked.final_.contains(state) {
			accepting.insert(state);
			continue;
		}
		let marked_state = marked.add_state();
		let post = std::mem::take(marked.delta.mutable_post(state));
		*marked.delta.mutable_post(marked_state) = post;
		marked.add_transition(state, Interval::singleton(EPSILON), marked_state);
		accepting.insert(marked_state);
	}
	marked.final_ = accepting;
	nfaintv::revert(&marked)
}

/// Identity over an interval alphabet, with `num_levels` tapes.
///
/// # Errors
/// If `alphabet` is invalid or `num_levels` is zero.
pub fn create_identity_intv(
	alphabet: &[Interval],
	num_levels: usize,
) -> Result<NftIntv, ReplaceError> {
	check_alphabet(alphabet)?;
	if num_levels == 0 {
		return Err(ReplaceError("NFT must have at least one level".to_owned()));
	}
	Ok(crate::ops::nftintv::builder::create_sigma_star_nft_with_intervals(alphabet, num_levels))
}

/// Identity over an interval alphabet with one symbol replaced.
///
/// # Errors
/// If `alphabet` is invalid or does not contain `from_symbol`.
pub fn create_identity_with_single_symbol_replace_intv(
	alphabet: &[Interval],
	from_symbol: Symbol,
	replacement: &[Symbol],
	replace_mode: ReplaceMode,
) -> Result<NftIntv, ReplaceError> {
	check_alphabet(alphabet)?;
	if !alphabet_contains(alphabet, from_symbol) {
		return Err(ReplaceError(
			"Alphabet does not contain symbol being replaced.".to_owned(),
		));
	}
	replace_reluctant_literal_intv(&[from_symbol], replacement, alphabet, replace_mode)
}

/// Reluctant leftmost literal replacement over intervals, without expanding the alphabet.
///
/// # Errors
/// If `alphabet` is invalid.
pub fn replace_reluctant_literal_intv(
	literal: &[Symbol],
	replacement: &[Symbol],
	alphabet: &[Interval],
	replace_mode: ReplaceMode,
) -> Result<NftIntv, ReplaceError> {
	check_alphabet(alphabet)?;
	if literal.is_empty() && replace_mode == ReplaceMode::All {
		return create_identity_intv(alphabet, 2);
	}
	let mut builder = TransducerBuilder::new();
	let literal_size = literal.len();
	for _ in 0..literal_size.max(1) {
		builder.add_state();
	}
	builder.nft.initial.insert(0);
	let mut after_match = 0;
	if replace_mode == ReplaceMode::Single {
		after_match = builder.add_state();
		builder.nft.final_.insert(after_match);
		builder.copy(after_match, alphabet, after_match);
	}
	if literal.is_empty() {
		builder.transduce(0, Interval::singleton(EPSILON), replacement, after_match);
		return Ok(builder.nft);
	}
	builder.nft.final_.insert(0);
	let mut literal_symbols = literal
		.iter()
		.copied()
		.filter(|&symbol| alphabet_contains(alphabet, symbol))
		.collect::<Vec<_>>();
	literal_symbols.sort_unstable();
	literal_symbols.dedup();
	let mut kept_symbols = Vec::new();
	for i in 0..literal_size {
		let buffer = &literal[..i];
		kept_symbols.clear();
		for &symbol in &literal_symbols {
			if symbol == literal[i] {
				if i + 1 == literal_size {
					builder.transduce(
						i as State,
						Interval::singleton(symbol),
						replacement,
						after_match,
					);
				} else {
					builder.transduce(i as State, Interval::singleton(symbol), &[], i as State + 1);
				}
			} else {
				let kept = border(literal, i, symbol);
				if kept > 0 {
					builder.transduce(
						i as State,
						Interval::singleton(symbol),
						&buffer[..buffer.len() - (kept - 1)],
						kept as State,
					);
				} else {
					continue;
				}
			}
			kept_symbols.push(symbol);
		}
		let mut flushed = i as State;
		if i > 0 {
			flushed = builder.add_state();
			builder.nft.final_.insert(flushed);
			builder.transduce(i as State, Interval::singleton(EPSILON), buffer, flushed);
		}
		let removed = remove_symbols(alphabet, &kept_symbols);
		builder.copy(flushed, &removed, 0);
	}
	builder.nft.trim();
	Ok(builder.nft)
}

/// Replaces one symbol over an interval alphabet.
///
/// # Errors
/// If `alphabet` is invalid or does not contain `from_symbol`.
pub fn replace_reluctant_single_symbol_intv(
	from_symbol: Symbol,
	replacement: &[Symbol],
	alphabet: &[Interval],
	replace_mode: ReplaceMode,
) -> Result<NftIntv, ReplaceError> {
	create_identity_with_single_symbol_replace_intv(
		alphabet,
		from_symbol,
		replacement,
		replace_mode,
	)
}

/// Reluctant leftmost regex replacement, as a direct product of the marker and matcher automata.
///
/// # Errors
/// If `alphabet` is invalid.
///
/// # Panics
/// If a nonempty automaton has no initial state.
pub fn replace_reluctant_regex_intv(
	mut aut: NfaIntv,
	replacement: &[Symbol],
	alphabet: &[Interval],
	replace_mode: ReplaceMode,
) -> Result<NftIntv, ReplaceError> {
	check_alphabet(alphabet)?;
	if aut.is_lang_empty() {
		return create_identity_intv(alphabet, 2);
	}
	aut = nfaintv::as_dfa(&aut);
	if replace_mode == ReplaceMode::All {
		aut.unify_initial(true);
		let initial = aut.initial.iter().next().expect("unified initial");
		aut.final_.remove(initial);
	}
	let matcher = reluctant_matcher(&aut, alphabet);
	if matcher.initial.is_empty() {
		return create_identity_intv(alphabet, 2);
	}
	let marker_nfa = begin_marker_nfa_intv(&aut, alphabet);
	Ok(regex_product(
		&marker_nfa,
		&matcher,
		replacement,
		replace_mode,
	))
}

fn regex_product(
	marker_nfa: &NfaIntv,
	matcher: &NfaIntv,
	replacement: &[Symbol],
	replace_mode: ReplaceMode,
) -> NftIntv {
	let matcher_initial = matcher.initial.iter().next().expect("matcher initial");
	let num_matcher_states = matcher.num_states() as State;
	let copying = num_matcher_states;
	let copying_after_match = num_matcher_states + 1;
	let after_replacement = if replace_mode == ReplaceMode::All {
		copying
	} else {
		copying_after_match
	};
	let mut builder = TransducerBuilder::new();
	let mut product_states = HashMap::<(State, State), State>::new();
	let mut worklist = Vec::<((State, State), State)>::new();
	let mut get_state = |key: (State, State),
	                     builder: &mut TransducerBuilder,
	                     worklist: &mut Vec<((State, State), State)>| {
		if let Some(&state) = product_states.get(&key) {
			return state;
		}
		let state = builder.add_state();
		product_states.insert(key, state);
		worklist.push((key, state));
		state
	};
	let mut replacement_heads = HashMap::<State, State>::new();
	for initial in &marker_nfa.initial {
		let state = get_state((initial, copying), &mut builder, &mut worklist);
		builder.nft.initial.insert(state);
	}
	while let Some(((marker_state, phase), source)) = worklist.pop() {
		let marker_post = marker_nfa.delta.state_post(marker_state);
		if phase >= copying {
			if marker_nfa.final_.contains(marker_state) {
				builder.nft.final_.insert(source);
			}
			for entry in marker_post {
				if entry.interval.lo == EPSILON {
					let next_phase = if phase == copying {
						matcher_initial
					} else {
						copying_after_match
					};
					for &target in &entry.targets {
						let target = get_state((target, next_phase), &mut builder, &mut worklist);
						builder.transduce(source, Interval::singleton(EPSILON), &[], target);
					}
				} else {
					for &target in &entry.targets {
						let target = get_state((target, phase), &mut builder, &mut worklist);
						builder.nft.add_transition(source, entry.interval, target);
					}
				}
			}
		} else if matcher.final_.contains(phase) {
			let target = get_state(
				(marker_state, after_replacement),
				&mut builder,
				&mut worklist,
			);
			let replacement_head =
				builder.cached_output_head(&mut replacement_heads, replacement, target);
			builder
				.nft
				.add_transition(source, Interval::singleton(EPSILON), replacement_head);
		} else {
			for entry in marker_post {
				if entry.interval.lo != EPSILON {
					continue;
				}
				for &target in &entry.targets {
					let target = get_state((target, phase), &mut builder, &mut worklist);
					builder.transduce(source, Interval::singleton(EPSILON), &[], target);
				}
			}
			for_each_overlap(
				marker_post.entries(),
				matcher.delta.state_post(phase).entries(),
				|piece, marker_entry, matcher_entry| {
					if marker_entry.interval.lo == EPSILON {
						return;
					}
					for &marker_target in &marker_entry.targets {
						for &matcher_target in &matcher_entry.targets {
							let target = get_state(
								(marker_target, matcher_target),
								&mut builder,
								&mut worklist,
							);
							builder.transduce(source, piece, &[], target);
						}
					}
				},
			);
		}
	}
	builder.nft.trim();
	builder.nft
}
