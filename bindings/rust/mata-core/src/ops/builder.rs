//! Predefined NFA builders (libmata's `nfa::builder`).

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::BuildHasherDefault;

use super::nft_alphabet::NameHasher;
use crate::{EPSILON, Nfa, State, Symbol};

fn parse_symbol(text: &str) -> Option<Symbol> {
	if text == "<eps>" {
		return Some(EPSILON);
	}
	if text.is_empty() || !text.bytes().all(|ch| ch.is_ascii_digit()) {
		return None;
	}
	text.parse().ok()
}

type StateNames<'a> = HashMap<&'a str, State, BuildHasherDefault<NameHasher>>;

fn get_state<'a>(aut: &mut Nfa, names: &mut StateNames<'a>, name: &'a str) -> State {
	*names.entry(name).or_insert_with(|| aut.add_state())
}

/// Reads one `@NFA` or `@NFA-explicit` section with numeric symbols and plain state/symbol names.
/// Returns `None` for input outside that subset or malformed input.
#[must_use]
pub fn parse_explicit_from_mata(input: &str) -> Option<Nfa> {
	use super::nft_parser::{join_continued_lines, next_content_line, tokenize};

	let joined = join_continued_lines(input);
	let mut lines = joined.lines();
	let section = next_content_line(&mut lines)?;
	if section != "@NFA" && section != "@NFA-explicit" {
		return None;
	}
	let mut initial = Vec::new();
	let mut final_ = Vec::new();
	let mut transitions = Vec::new();
	let mut in_body = false;
	let mut tokens = Vec::new();
	while let Some(line) = next_content_line(&mut lines) {
		tokenize(line, &mut tokens)?;
		let Some(first) = tokens.first() else {
			continue;
		};
		if let Some(key) = first.strip_prefix('%') {
			let destination = match key {
				"Initial" => &mut initial,
				"Final" => &mut final_,
				_ => continue,
			};
			if in_body && key == "Initial" {
				return None;
			}
			destination.extend_from_slice(&tokens[1..]);
			continue;
		}
		if tokens.len() != 3 {
			return None;
		}
		in_body = true;
		transitions.push((tokens[0].clone(), tokens[1].clone(), tokens[2].clone()));
	}

	let mut aut = Nfa::new();
	let mut names = StateNames::default();
	for name in &initial {
		let state = get_state(&mut aut, &mut names, name);
		aut.initial.insert(state);
	}
	for (source, label, target) in &transitions {
		let source = get_state(&mut aut, &mut names, source);
		let target = get_state(&mut aut, &mut names, target);
		aut.add_transition(source, parse_symbol(label)?, target);
	}
	for name in &final_ {
		let state = get_state(&mut aut, &mut names, name);
		aut.final_.insert(state);
	}
	Some(aut)
}

/// An invalid Tabakov–Vardi density parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidRandomParameters(pub &'static str);

impl fmt::Display for InvalidRandomParameters {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(self.0)
	}
}

impl std::error::Error for InvalidRandomParameters {}

struct Mt19937 {
	state: [u32; 624],
	index: usize,
}

impl Mt19937 {
	fn new(seed: u32) -> Self {
		let mut state = [0; 624];
		state[0] = seed;
		for i in 1..624 {
			state[i] = 1_812_433_253_u32
				.wrapping_mul(state[i - 1] ^ (state[i - 1] >> 30))
				.wrapping_add(i as u32);
		}
		Self { state, index: 624 }
	}

	fn next(&mut self) -> u32 {
		if self.index == 624 {
			for i in 0..624 {
				let joined =
					(self.state[i] & 0x8000_0000) | (self.state[(i + 1) % 624] & 0x7fff_ffff);
				self.state[i] = self.state[(i + 397) % 624]
					^ (joined >> 1)
					^ if joined & 1 == 1 { 0x9908_b0df } else { 0 };
			}
			self.index = 0;
		}
		let mut value = self.state[self.index];
		self.index += 1;
		value ^= value >> 11;
		value ^= (value << 7) & 0x9d2c_5680;
		value ^= (value << 15) & 0xefc6_0000;
		value ^ (value >> 18)
	}

	/// libstdc++'s `uniform_int_distribution(0, upper)` for an upper below `u32::MAX`.
	fn uniform(&mut self, upper: u32) -> u32 {
		let range = upper + 1;
		let threshold = range.wrapping_neg() % range;
		loop {
			let product = u64::from(self.next()) * u64::from(range);
			if product as u32 >= threshold {
				return (product >> 32) as u32;
			}
		}
	}
	/// libstdc++'s Fisher–Yates shuffle, including its paired-draw optimization.
	fn shuffle(&mut self, states: &mut [State]) {
		if states.len() < 2 {
			return;
		}
		let urange = states.len() - 1;
		if u32::MAX as usize / urange >= urange {
			let mut i = 2;
			if urange.is_multiple_of(2) {
				let other = self.uniform(1) as usize;
				states.swap(2, 1 + other);
				i += 1;
			}
			while i < states.len() {
				let swap_range = i;
				let combined = self.uniform(
					u32::try_from(swap_range * (swap_range + 1) - 1)
						.expect("the cell range was checked"),
				) as usize;
				states.swap(i, 1 + combined / (swap_range + 1));
				states.swap(i + 1, 1 + combined % (swap_range + 1));
				i += 2;
			}
			return;
		}
		for i in 1..states.len() {
			let other = self.uniform(u32::try_from(i).expect("state IDs fit in u32")) as usize;
			states.swap(i, other);
		}
	}
}

fn float_to_usize(value: f64) -> usize {
	usize::try_from(value as i128).expect("validated density produces a nonnegative size")
}

/// Creates a seeded Tabakov–Vardi random NFA with exactly libmata's MT19937 sampling and state numbering.
///
/// # Panics
///
/// When `num_states` or `alphabet_size` exceeds `u32`, or the state-cell arithmetic overflows.
///
/// # Errors
///
/// [`InvalidRandomParameters`] when the transition ratio is negative or above `num_states`, or the final-state
/// density is outside `[0, 1]`.
pub fn create_random_nfa_tabakov_vardi(
	num_states: usize,
	alphabet_size: usize,
	states_transitions_ratio_per_symbol: f64,
	final_state_density: f64,
	seed: u32,
) -> Result<Nfa, InvalidRandomParameters> {
	if num_states == 0 {
		return Ok(Nfa::new());
	}
	if states_transitions_ratio_per_symbol < 0.0
		|| float_to_usize(states_transitions_ratio_per_symbol) > num_states
	{
		return Err(InvalidRandomParameters(
			"Transition density must be in range [0, num_of_states]",
		));
	}
	if !(0.0..=1.0).contains(&final_state_density) {
		return Err(InvalidRandomParameters(
			"Final state density must be in range (0, 1]",
		));
	}

	let mut nfa = Nfa::with_states(num_states);
	nfa.initial.insert(0);
	nfa.final_.insert(0);
	let num_states_id = State::try_from(num_states).expect("state IDs fit in u32");
	let num_states_float = f64::from(num_states_id);
	let mut rng = Mt19937::new(seed);
	let mut states: Vec<State> = (0..num_states_id).collect();
	rng.shuffle(&mut states);
	let num_final = float_to_usize((num_states_float * final_state_density).round());
	for &state in &states[..num_final] {
		nfa.final_.insert(state);
	}

	let num_cells = num_states * num_states;
	if num_cells > u32::MAX as usize {
		return Err(InvalidRandomParameters(
			"The transition cell range exceeds the implemented 32-bit sampler",
		));
	}
	let num_transitions =
		float_to_usize((num_states_float * states_transitions_ratio_per_symbol).round())
			.min(num_cells);
	let use_bitmap = num_cells / 64 <= num_transitions;
	let mut taken_bitmap = vec![false; if use_bitmap { num_cells } else { 0 }];
	let mut taken_set = HashSet::new();
	let mut cells = Vec::with_capacity(num_transitions);
	let alphabet_size = u32::try_from(alphabet_size).expect("symbol IDs fit in u32");
	for symbol in 0..alphabet_size {
		cells.clear();
		taken_set.clear();
		for upper in num_cells - num_transitions..num_cells {
			let candidate =
				rng.uniform(u32::try_from(upper).expect("the cell range was checked")) as usize;
			let candidate_taken = if use_bitmap {
				taken_bitmap[candidate]
			} else {
				taken_set.contains(&candidate)
			};
			let cell = if candidate_taken { upper } else { candidate };
			if use_bitmap {
				taken_bitmap[cell] = true;
			} else {
				taken_set.insert(cell);
			}
			cells.push(cell);
		}
		cells.sort_unstable();
		for &cell in &cells {
			if use_bitmap {
				taken_bitmap[cell] = false;
			}
			nfa.add_transition(
				State::try_from(cell / num_states).expect("state IDs fit in u32"),
				symbol,
				State::try_from(cell % num_states).expect("state IDs fit in u32"),
			);
		}
	}
	Ok(nfa)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn printed_nfa_round_trips_and_bad_input_is_rejected() {
		let mut original = Nfa::with_states(4);
		original.initial.insert(2);
		original.final_.insert(3);
		original.add_transition(2, EPSILON, 0);
		original.add_transition(0, 7, 3);
		original.add_transition(3, EPSILON - 1, 3);
		let parsed =
			parse_explicit_from_mata(&original.print_to_mata()).expect("printed NFA parses");
		assert!(parsed.initial.contains(0) && parsed.final_.contains(2));
		assert!(parsed.delta.contains(0, EPSILON, 1));
		assert!(parsed.delta.contains(1, 7, 2));
		assert!(parsed.delta.contains(2, EPSILON - 1, 2));
		assert!(parse_explicit_from_mata("@NFA\nq0 1 q0\n%Initial q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFA\nq0 1 & 2 q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFA\nq0 <dntcr> q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFA\n%Initial q0\nq0 1 q1\n%Final q1\n").is_some());
	}

	#[test]
	fn seeded_generator_is_reproducible_and_validates_parameters() {
		let first = create_random_nfa_tabakov_vardi(8, 3, 1.5, 0.5, 42).unwrap();
		let second = create_random_nfa_tabakov_vardi(8, 3, 1.5, 0.5, 42).unwrap();
		assert!(first.is_identical(&second));
		assert!(first.initial.contains(0) && first.final_.contains(0));
		assert_eq!(first.final_.len(), 4);
		assert_eq!(first.delta.num_transitions(), 36);
		assert!(create_random_nfa_tabakov_vardi(2, 1, -0.1, 0.5, 0).is_err());
		assert!(create_random_nfa_tabakov_vardi(2, 1, 1.0, 1.1, 0).is_err());
	}
}
