//! Printing an NFA as a regular expression (libmata's `src/nfa/regex-writer.cc`).
//!
//! The automaton is converted by state elimination (Brzozowski and McCluskey): its transitions get labelled by
//! regexes and its states are removed one by one, each time relabelling the transitions around the removed
//! state, until one transition from a new initial state to a new final state is left. The removals follow the
//! weights of Delgado and Morais, which estimate by how much the removal of a state makes the labels longer.
//!
//! Symbols are printed as the Unicode characters of their values; libmata's translation through an alphabet
//! is not ported.

pub mod re2;

mod cxx_sort;
mod store;
mod text;

use std::collections::BinaryHeap;
use std::fmt;

use self::store::{NO_REGEX, Regex, Regexes, UNBOUNDED};
use self::text::{CharRange, MAX_SMT_CHAR, is_unicode_scalar_value};
use super::composite::minimize_auto;
use super::four_russians::determinize_four_russians_with_callback;
use super::reduce::{ReductionAlgorithm, ReductionDirection, reduce};
use super::structural::revert;
use crate::{EPSILON, Nfa, State, Symbol};

/// What [`Nfa::print_to_regex`] optimizes for (libmata's `RegexPrintMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegexPrintMode {
	/// The conversion time: a regex for a program to read.
	#[default]
	Fast,
	/// The length and the legibility of the regex: a regex for a human to read. Takes longer.
	Readable,
}

/// Why a regex could not be printed; libmata throws `std::invalid_argument` for the symbol errors and
/// `std::length_error` for the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegexError {
	/// A symbol is larger than U+10FFFF or a surrogate.
	NotUnicodeScalarValue(Symbol),
	/// A symbol is above U+2FFFF, which SMT-LIB 2.7 strings cannot hold.
	OutsideSmtlibRange(Symbol),
	/// Construction combined more than two million edge pairs and regexes.
	WorkBudget,
	/// The regex would be longer than 64 MiB.
	OutputBudget,
	/// The regex has more parts than 32-bit numbers count.
	TooLarge,
}

impl RegexError {
	/// Whether libmata reports the error as `std::invalid_argument` (otherwise as `std::length_error`).
	#[must_use]
	pub fn is_invalid_argument(self) -> bool {
		matches!(
			self,
			RegexError::NotUnicodeScalarValue(_) | RegexError::OutsideSmtlibRange(_)
		)
	}
}

impl fmt::Display for RegexError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			RegexError::NotUnicodeScalarValue(symbol) => {
				write!(
					f,
					"print_to_regex: symbol {symbol} is not a Unicode scalar value"
				)
			}
			RegexError::OutsideSmtlibRange(_) => {
				f.write_str("print_to_smtlib_regex: symbol exceeds the SMT-LIB character range")
			}
			RegexError::WorkBudget => {
				f.write_str("print_to_regex: construction work budget exceeded")
			}
			RegexError::OutputBudget => f.write_str("print_to_regex: output budget exceeded"),
			RegexError::TooLarge => f.write_str("print_to_regex: the regex is too large"),
		}
	}
}

impl std::error::Error for RegexError {}

/// Why construction stopped: an error, or the storage limit of readable printing, which falls back to the fast
/// regex.
#[derive(Debug)]
enum Stop {
	Error(RegexError),
	Storage,
}

impl From<RegexError> for Stop {
	fn from(error: RegexError) -> Self {
		Stop::Error(error)
	}
}

/// The size of the longest regex printed.
const OUTPUT_LIMIT: u64 = 64 * 1024 * 1024;

/// The printed regex.
#[derive(Debug, Default)]
struct Output {
	text: String,
}

impl Output {
	fn check_size(size: u64) -> Result<(), RegexError> {
		if size > OUTPUT_LIMIT {
			return Err(RegexError::OutputBudget);
		}
		Ok(())
	}

	fn flush_block(&self) -> Result<(), RegexError> {
		Self::check_size(self.text.len() as u64)
	}
}

/// The regex of the empty language: a character class without characters, as there is no syntax for it.
const EMPTY_LANGUAGE: &str = r"[^\s\S]";

impl Nfa {
	/// The language as a regular expression in RE2 syntax (libmata's `Nfa::print_to_regex(mode, nullptr)`).
	///
	/// The syntax is restricted to characters, escapes, character classes, groups, '|', '*', '+', '?' and
	/// counted repetitions. The empty word alone is `()`, the empty language `[^\s\S]`. A symbol is the
	/// Unicode scalar value of its value; [`EPSILON`] is the empty word.
	///
	/// # Errors
	///
	/// When a symbol is not a Unicode scalar value, construction exhausts its budget, or the regex would be
	/// longer than 64 MiB.
	pub fn print_to_regex(&self, mode: RegexPrintMode) -> Result<String, RegexError> {
		write_regex(self, mode, false)
	}

	/// The language as an SMT-LIB 2.7 `UnicodeStrings` regular expression term (libmata's
	/// `Nfa::print_to_smtlib_regex(mode, nullptr)`).
	///
	/// As [`Nfa::print_to_regex`], except that symbols above U+2FFFF are rejected, and readable printing
	/// selects by the RE2 lengths.
	///
	/// # Errors
	///
	/// As [`Nfa::print_to_regex`], and when a symbol is above U+2FFFF.
	pub fn print_to_smtlib_regex(&self, mode: RegexPrintMode) -> Result<String, RegexError> {
		write_regex(self, mode, true)
	}
}

/// The character of `symbol`.
fn char_of(symbol: Symbol, smtlib: bool) -> Result<u32, RegexError> {
	if !is_unicode_scalar_value(symbol) {
		return Err(RegexError::NotUnicodeScalarValue(symbol));
	}
	if smtlib && symbol > MAX_SMT_CHAR {
		return Err(RegexError::OutsideSmtlibRange(symbol));
	}
	Ok(symbol)
}

#[derive(Clone, Copy, Debug)]
struct Edge {
	target: State,
	label: Regex,
}

/// The useful states of an automaton with at most one transition between two states, labelled by a regex.
///
/// A new initial state `source()` leads to the initial states and the final states lead to a new final state
/// `sink()`, both by the empty word.
#[derive(Clone, Debug, Default)]
struct LabelledAutomaton {
	/// The transitions from each state, sorted by target.
	out: Vec<Vec<Edge>>,
	/// The sources of the transitions to each state except itself, sorted.
	in_: Vec<Vec<State>>,
	is_initial: Vec<bool>,
	is_final: Vec<bool>,
}

impl LabelledAutomaton {
	fn num_of_states(&self) -> usize {
		self.is_initial.len()
	}

	fn source(&self) -> State {
		self.num_of_states() as State
	}

	fn sink(&self) -> State {
		self.num_of_states() as State + 1
	}
}

fn label_by_regexes(
	aut: &Nfa,
	smtlib: bool,
	regexes: &mut Regexes,
) -> Result<LabelledAutomaton, Stop> {
	let useful = aut.get_useful_states();
	let mut renaming = vec![0; useful.len()];
	let mut num_of_states = 0;
	for (state, &is_useful) in useful.iter().enumerate() {
		if is_useful {
			renaming[state] = num_of_states as State;
			num_of_states += 1;
		}
	}
	let mut result = LabelledAutomaton::default();
	if num_of_states == 0 {
		return Ok(result);
	}
	result.out.resize(num_of_states + 2, Vec::new());
	result.in_.resize(num_of_states + 2, Vec::new());
	result.is_initial.resize(num_of_states, false);
	result.is_final.resize(num_of_states, false);
	let sink = result.sink();

	let mut moves = Moves::default();
	for state in 0..useful.len() {
		if !useful[state] {
			continue;
		}
		let source = renaming[state];
		moves.collect(aut, state as State, &useful, &renaming, smtlib)?;
		moves.label(source, &mut result, regexes)?;
		if aut.final_.contains(state as State) {
			result.is_final[source as usize] = true;
			result.out[source as usize].push(Edge {
				target: sink,
				label: Regexes::EPSILON,
			});
			result.in_[sink as usize].push(source);
		}
	}
	for initial in &aut.initial {
		if (initial as usize) < useful.len() && useful[initial as usize] {
			result.is_initial[renaming[initial as usize] as usize] = true;
		}
	}
	let source = result.source();
	for state in 0..num_of_states as State {
		if result.is_initial[state as usize] {
			result.out[source as usize].push(Edge {
				target: state,
				label: Regexes::EPSILON,
			});
			result.in_[state as usize].push(source);
		}
	}
	Ok(result)
}

/// The transitions from one state, merged into one edge per target.
#[derive(Debug, Default)]
struct Moves {
	/// The targets and the characters of the transitions over characters.
	characters: Vec<(State, u32)>,
	/// The targets of the transitions over [`EPSILON`], sorted.
	epsilon_targets: Vec<State>,
	ranges: Vec<CharRange>,
}

impl Moves {
	/// Collects the transitions from `state` to useful states, renamed.
	fn collect(
		&mut self,
		aut: &Nfa,
		state: State,
		useful: &[bool],
		renaming: &[State],
		smtlib: bool,
	) -> Result<(), RegexError> {
		self.characters.clear();
		self.epsilon_targets.clear();
		for symbol_post in aut.delta.state_post(state).iter() {
			let mut symbol_character = None;
			for &target in &symbol_post.targets {
				if !useful[target as usize] {
					continue;
				}
				if symbol_post.symbol == EPSILON {
					self.epsilon_targets.push(renaming[target as usize]);
				} else {
					let character = match symbol_character {
						Some(character) => character,
						None => *symbol_character.insert(char_of(symbol_post.symbol, smtlib)?),
					};
					self.characters.push((renaming[target as usize], character));
				}
			}
		}
		self.characters.sort_unstable();
		Ok(())
	}

	/// Adds the edges of the collected transitions from `source` to `result`.
	fn label(
		&mut self,
		source: State,
		result: &mut LabelledAutomaton,
		regexes: &mut Regexes,
	) -> Result<(), Stop> {
		let (moves, epsilon_targets) = (&self.characters, &self.epsilon_targets);
		let (mut next_move, mut epsilon) = (0, 0);
		while next_move < moves.len() || epsilon < epsilon_targets.len() {
			let mut target = if next_move < moves.len() {
				moves[next_move].0
			} else {
				epsilon_targets[epsilon]
			};
			if epsilon < epsilon_targets.len() {
				target = target.min(epsilon_targets[epsilon]);
			}
			let mut label = NO_REGEX;
			self.ranges.clear();
			while next_move < moves.len() && moves[next_move].0 == target {
				let character = moves[next_move].1;
				match self.ranges.last_mut() {
					Some(last) if character <= last.high + 1 => last.high = character,
					_ => self.ranges.push(CharRange {
						low: character,
						high: character,
					}),
				}
				next_move += 1;
			}
			if !self.ranges.is_empty() {
				label = regexes.chars(&self.ranges)?;
			}
			if epsilon < epsilon_targets.len() && epsilon_targets[epsilon] == target {
				label = if label == NO_REGEX {
					Regexes::EPSILON
				} else {
					regexes.alternate(label, Regexes::EPSILON)?
				};
				epsilon += 1;
			}
			result.out[source as usize].push(Edge { target, label });
			if target != source {
				result.in_[target as usize].push(source);
			}
		}
		Ok(())
	}
}

/// The order in which the states are eliminated.
#[derive(Clone, Copy, Debug, Default)]
struct Order {
	/// Eliminate the initial states after the other ones.
	initial_last: bool,
	/// Eliminate the final states after the other ones.
	final_last: bool,
	/// When not 0, the weights of the states are multiplied by random factors made from the seed.
	seed: u64,
}

/// A state in the elimination queue: by its tier, then its weight, then its number and version, as libmata's
/// `std::tuple`.
#[derive(Clone, Copy, Debug)]
struct Entry {
	last: bool,
	key: f64,
	state: State,
	version: u32,
}

impl PartialEq for Entry {
	fn eq(&self, other: &Self) -> bool {
		self.cmp(other) == std::cmp::Ordering::Equal
	}
}

impl Eq for Entry {}

impl PartialOrd for Entry {
	fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for Entry {
	/// Reversed, so that the largest entry of a `BinaryHeap` is the smallest tuple.
	fn cmp(&self, other: &Self) -> std::cmp::Ordering {
		other
			.last
			.cmp(&self.last)
			.then_with(|| {
				other
					.key
					.partial_cmp(&self.key)
					.unwrap_or(std::cmp::Ordering::Equal)
			})
			.then_with(|| other.state.cmp(&self.state))
			.then_with(|| other.version.cmp(&self.version))
	}
}

/// Eliminates the states of an automaton labelled by regexes.
struct Elimination<'a> {
	aut: LabelledAutomaton,
	regexes: &'a mut Regexes,
}

impl Elimination<'_> {
	/// The regex of the automaton: the label of the transition left from its source to its sink.
	fn run(mut self, order: Order) -> Result<Regex, Stop> {
		let num_of_states = self.aut.num_of_states();
		let mut versions = vec![0_u32; num_of_states];
		let mut random = order.seed;
		let mut queue = BinaryHeap::new();
		let push = |this: &Self,
		            queue: &mut BinaryHeap<Entry>,
		            random: &mut u64,
		            state: State,
		            version: u32| {
			let mut key = this.weight(state);
			if order.seed != 0 {
				// SplitMix64.
				*random = random.wrapping_add(0x9E37_79B9_7F4A_7C15);
				let mut mixed = *random;
				mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
				mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
				mixed ^= mixed >> 31;
				#[allow(clippy::cast_precision_loss)]
				let factor = (mixed >> 11) as f64 / (1_u64 << 53) as f64;
				key *= 1.0 + factor;
			}
			let last = (order.initial_last && this.aut.is_initial[state as usize])
				|| (order.final_last && this.aut.is_final[state as usize]);
			queue.push(Entry {
				last,
				key,
				state,
				version,
			});
		};
		for state in 0..num_of_states as State {
			push(&self, &mut queue, &mut random, state, 0);
		}

		let mut neighbours: Vec<State> = Vec::new();
		let mut buffers = Buffers::default();
		while let Some(entry) = queue.pop() {
			let state = entry.state;
			if entry.version != versions[state as usize] {
				continue;
			}
			neighbours.clear();
			neighbours.extend_from_slice(&self.aut.in_[state as usize]);
			neighbours.extend(self.aut.out[state as usize].iter().map(|edge| edge.target));
			self.eliminate(state, &mut buffers)?;
			for &neighbour in &neighbours {
				if (neighbour as usize) < num_of_states && neighbour != state {
					versions[neighbour as usize] += 1;
					push(
						&self,
						&mut queue,
						&mut random,
						neighbour,
						versions[neighbour as usize],
					);
				}
			}
		}
		let from_source = &self.aut.out[self.aut.source() as usize];
		Ok(from_source.first().map_or(NO_REGEX, |edge| edge.label))
	}

	/// The weight of Delgado and Morais: by how much the labels get longer when `state` is eliminated.
	#[allow(clippy::cast_precision_loss)]
	fn weight(&self, state: State) -> f64 {
		let in_ = &self.aut.in_[state as usize];
		let out = &self.aut.out[state as usize];
		let mut in_length = 0.0;
		let mut out_length = 0.0;
		let mut loop_length = 0.0;
		for &source in in_ {
			in_length += self.regexes.length(self.label(source, state)) as f64;
		}
		for edge in out {
			let length = self.regexes.length(edge.label) as f64;
			if edge.target == state {
				loop_length += length;
			} else {
				out_length += length;
			}
		}
		let num_of_in = in_.len() as f64;
		let num_of_out = out.len() as f64 - if loop_length > 0.0 { 1.0 } else { 0.0 };
		in_length * (num_of_out - 1.0)
			+ out_length * (num_of_in - 1.0)
			+ loop_length * (num_of_in * num_of_out - 1.0)
	}

	fn label(&self, source: State, target: State) -> Regex {
		let out = &self.aut.out[source as usize];
		out[out.partition_point(|edge| edge.target < target)].label
	}

	/// Removes `state`: every pair of a transition to it and a transition from it becomes one transition,
	/// labelled by the two labels with the star of the label of the loop on `state` between them.
	fn eliminate(&mut self, state: State, buffers: &mut Buffers) -> Result<(), Stop> {
		let mut out = std::mem::take(&mut self.aut.out[state as usize]);
		let in_ = std::mem::take(&mut self.aut.in_[state as usize]);

		let mut loop_label = Regexes::EPSILON;
		let at = out.partition_point(|edge| edge.target < state);
		if at < out.len() && out[at].target == state {
			loop_label = self.regexes.repeat(out[at].label, 0, UNBOUNDED)?;
			out.remove(at);
		}
		for edge in &mut out {
			edge.label = self.regexes.concat(loop_label, edge.label)?;
		}

		let merged = &mut buffers.merged;
		for &source in &in_ {
			let source_out = &mut self.aut.out[source as usize];
			let at = source_out.partition_point(|edge| edge.target < state);
			let prefix = source_out[at].label;
			source_out.remove(at);
			merged.clear();
			merged.reserve(source_out.len() + out.len());
			let mut old = 0;
			for edge in &out {
				self.regexes.charge_work()?;
				while old < source_out.len() && source_out[old].target < edge.target {
					merged.push(source_out[old]);
					old += 1;
				}
				let mut through = self.regexes.concat(prefix, edge.label)?;
				if old < source_out.len() && source_out[old].target == edge.target {
					through = self.regexes.alternate(source_out[old].label, through)?;
					old += 1;
				}
				merged.push(Edge {
					target: edge.target,
					label: through,
				});
			}
			merged.extend_from_slice(&source_out[old..]);
			std::mem::swap(source_out, merged);
		}

		let sources = &mut buffers.sources;
		for edge in &out {
			let target_in = &mut self.aut.in_[edge.target as usize];
			sources.clear();
			sources.reserve(target_in.len() + in_.len());
			set_union(target_in, &in_, sources);
			sources.retain(|&source| source != state && source != edge.target);
			std::mem::swap(target_in, sources);
		}
		Ok(())
	}
}

/// Scratch vectors of [`Elimination::eliminate`].
#[derive(Debug, Default)]
struct Buffers {
	merged: Vec<Edge>,
	sources: Vec<State>,
}

/// `std::set_union` of the sorted `lhs` and `rhs` into `out`.
fn set_union(lhs: &[State], rhs: &[State], out: &mut Vec<State>) {
	let (mut i, mut j) = (0, 0);
	while i < lhs.len() && j < rhs.len() {
		match lhs[i].cmp(&rhs[j]) {
			std::cmp::Ordering::Less => {
				out.push(lhs[i]);
				i += 1;
			}
			std::cmp::Ordering::Greater => {
				out.push(rhs[j]);
				j += 1;
			}
			std::cmp::Ordering::Equal => {
				out.push(lhs[i]);
				i += 1;
				j += 1;
			}
		}
	}
	out.extend_from_slice(&lhs[i..]);
	out.extend_from_slice(&rhs[j..]);
}

/// The minimal deterministic automaton of `aut`, unless determinization makes more than `max_states` states.
fn minimize_within(aut: &Nfa, max_states: usize) -> Option<Nfa> {
	let mut within = true;
	let determinized = determinize_four_russians_with_callback(aut, |result, _, _| {
		within = result.num_states() <= max_states;
		within
	});
	within.then(|| minimize_auto(&determinized))
}

/// The shortest regex found for `aut` by eliminating equivalent automata in several orders.
fn find_short_regex(aut: &Nfa, smtlib: bool, regexes: &mut Regexes) -> Result<Regex, Stop> {
	/// An equivalent automaton is only made of an automaton with at most this many states.
	const MAX_STATES_TO_REBUILD: usize = 256;
	const NUM_OF_RANDOM_ORDERS: u64 = 24;

	let mut automata = vec![label_by_regexes(aut, smtlib, regexes)?];
	if automata[0].num_of_states() <= MAX_STATES_TO_REBUILD {
		// Automata of the same language: a smaller nondeterministic one, the minimal deterministic one, and
		// the minimal one deterministic backwards. Which of them has the shortest regex depends on the language.
		let mut plain = aut.clone();
		plain.trim();
		plain.remove_epsilon(EPSILON);
		let max_states = 4 * plain.num_states() + 16;
		let reduced = reduce(
			&plain,
			ReductionAlgorithm::Simulation,
			ReductionDirection::Forward,
		);
		automata.push(label_by_regexes(&reduced, smtlib, regexes)?);
		if let Some(minimal) = minimize_within(&plain, max_states) {
			automata.push(label_by_regexes(&minimal, smtlib, regexes)?);
		}
		if let Some(minimal) = minimize_within(&revert(&plain), max_states) {
			automata.push(label_by_regexes(&revert(&minimal), smtlib, regexes)?);
		}
	}

	let mut shortest = NO_REGEX;
	let mut eliminate = |regexes: &mut Regexes, labelled: &LabelledAutomaton, order: Order| {
		let regex = Elimination {
			aut: labelled.clone(),
			regexes: &mut *regexes,
		}
		.run(order)?;
		if shortest == NO_REGEX || regexes.length(regex) < regexes.length(shortest) {
			shortest = regex;
		}
		Ok::<(), Stop>(())
	};
	for labelled in &automata {
		for initial_last in [true, false] {
			for final_last in [false, true] {
				eliminate(
					regexes,
					labelled,
					Order {
						initial_last,
						final_last,
						seed: 0,
					},
				)?;
			}
		}
	}
	for seed in 1..=NUM_OF_RANDOM_ORDERS {
		for labelled in &automata {
			eliminate(
				regexes,
				labelled,
				Order {
					seed,
					..Order::default()
				},
			)?;
		}
	}
	Ok(shortest)
}

fn write_regex(aut: &Nfa, mode: RegexPrintMode, smtlib: bool) -> Result<String, RegexError> {
	if aut.is_lang_empty() {
		return Ok(if smtlib { "re.none" } else { EMPTY_LANGUAGE }.to_owned());
	}
	let stopped = |stop: Stop| match stop {
		Stop::Error(error) => error,
		Stop::Storage => unreachable!("only polishing limits storage"),
	};
	let mut plain = Regexes::new(false);
	let labelled = label_by_regexes(aut, smtlib, &mut plain).map_err(stopped)?;
	let fast = Elimination {
		aut: labelled,
		regexes: &mut plain,
	}
	.run(Order {
		initial_last: true,
		..Order::default()
	})
	.map_err(stopped)?;
	let print = |regexes: &Regexes, regex: Regex| {
		let mut output = Output::default();
		if smtlib {
			regexes.print_smtlib(regex, &mut output)?;
		} else {
			Output::check_size(regexes.length(regex))?;
			regexes.print(regex, &mut output)?;
			debug_assert_eq!(output.text.len() as u64, regexes.length(regex));
		}
		Ok(output.text)
	};
	if mode == RegexPrintMode::Fast {
		return print(&plain, fast);
	}
	let mut polished = Regexes::new(true);
	let readable = match find_short_regex(aut, smtlib, &mut polished) {
		Ok(regex) => Some(regex),
		// The fast candidate remains available.
		Err(Stop::Storage | Stop::Error(RegexError::WorkBudget)) => None,
		Err(Stop::Error(error)) => return Err(error),
	};
	match readable {
		Some(readable) if plain.length(fast) >= polished.length(readable) => {
			print(&polished, readable)
		}
		_ => print(&plain, fast),
	}
}

#[cfg(test)]
mod tests;
