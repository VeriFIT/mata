//! NFA operations composed from determinization, trimming, reversal and partition refinement.

use crate::{Nfa, Symbol};

use super::determinize::determinize_within_symbols;
use super::four_russians::determinize_four_russians;
use super::minimize::{NondeterministicInput, minimize_hopcroft};
use super::misc::finish_brzozowski_complement;
use super::structural::{revert, without_epsilon};

fn has_other_symbols(aut: &Nfa, symbols: &[Symbol]) -> bool {
	aut.delta.posts().iter().any(|post| {
		post.iter()
			.any(|entry| symbols.binary_search(&entry.symbol).is_err())
	})
}

pub(crate) fn restrict(aut: &mut Nfa, symbols: &[Symbol]) {
	for post in aut.delta.posts_mut() {
		post.retain(|entry| symbols.binary_search(&entry.symbol).is_ok());
	}
}

/// Complements `aut` over the sorted, unique `symbols`, as libmata's `complement_classical`.
/// Transitions with symbols outside the alphabet are discarded.
#[must_use]
pub fn complement_classical(aut: &Nfa, symbols: &[Symbol]) -> Nfa {
	let mut result = if aut.is_deterministic() {
		let mut result = aut.clone();
		result.delta.grow_to(result.num_states());
		restrict(&mut result, symbols);
		result
	} else if has_other_symbols(aut, symbols) {
		let mut restricted = aut.clone();
		restrict(&mut restricted, symbols);
		determinize_four_russians(&restricted)
	} else {
		determinize_four_russians(aut)
	};
	result.trim();
	result.complement_deterministic(symbols, None);
	result
}

/// The algorithm used to complement an NFA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComplementAlgorithm {
	/// Determinize, complete and swap finality.
	Classical,
	/// Brzozowski minimization before completion.
	Brzozowski,
}

/// Complements `aut` over the sorted, unique `symbols` with the selected algorithm.
#[must_use]
pub fn complement(aut: &Nfa, symbols: &[Symbol], algorithm: ComplementAlgorithm) -> Nfa {
	match algorithm {
		ComplementAlgorithm::Classical => complement_classical(aut, symbols),
		ComplementAlgorithm::Brzozowski => super::misc::complement_brzozowski(aut, symbols),
	}
}

/// Complements `aut` over the sorted, unique `symbols`, treating epsilon transitions as empty-word moves.
/// Returns `None` if either a determinization or the result (including any sink) exceeds `max_states`.
#[must_use]
pub fn complement_within(
	aut: &Nfa,
	symbols: &[Symbol],
	algorithm: ComplementAlgorithm,
	max_states: usize,
) -> Option<Nfa> {
	if max_states == 0 {
		return None;
	}
	let input = without_epsilon(aut);
	let result = match algorithm {
		ComplementAlgorithm::Classical if input.is_deterministic() => {
			complement_classical(&input, symbols)
		}
		ComplementAlgorithm::Classical => {
			let mut result = determinize_within_symbols(&input, max_states, Some(symbols))?;
			result.trim();
			result.complement_deterministic(symbols, None);
			result
		}
		ComplementAlgorithm::Brzozowski => {
			finish_brzozowski_complement(brzozowski_within(&input, max_states)?, symbols)
		}
	};
	(result.num_states() <= max_states).then_some(result)
}

/// Minimizes a possibly nondeterministic automaton by determinization and Hopcroft refinement.
///
/// # Panics
/// If the determinization produces a nondeterministic result.
#[must_use]
pub fn minimize_hopcroft_nondet(aut: &Nfa) -> Nfa {
	let mut deterministic = aut.clone();
	if !aut.is_deterministic() {
		deterministic.trim();
		deterministic = determinize_four_russians(&deterministic);
	}
	minimize_normalized(deterministic)
}

fn minimize_normalized(deterministic: Nfa) -> Nfa {
	let deterministic = trimmed_with_initial(deterministic);
	if deterministic.final_.is_empty() {
		return deterministic;
	}
	minimize_hopcroft(&deterministic).expect("determinized input")
}

fn trimmed_with_initial(mut aut: Nfa) -> Nfa {
	aut.trim();
	if aut.initial.is_empty() {
		let initial = aut.add_state();
		aut.initial.insert(initial);
	}
	aut
}

/// Minimizes `aut` using libmata's default algorithm.
#[must_use]
pub fn minimize_auto(aut: &Nfa) -> Nfa {
	minimize_hopcroft_nondet(aut)
}

/// The algorithm used to minimize an NFA.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimizeAlgorithm {
	/// libmata's default, currently Hopcroft with determinization as needed.
	#[default]
	Auto,
	/// Hopcroft with determinization as needed.
	HopcroftNondet,
	/// Direct Hopcroft refinement of a trimmed DFA.
	Hopcroft,
	/// Two reversal/determinization rounds.
	Brzozowski,
}

/// Minimizes `aut` with the selected algorithm (libmata's parameterized `mata::nfa::minimize`).
///
/// # Errors
///
/// [`NondeterministicInput`] when [`MinimizeAlgorithm::Hopcroft`] receives a
/// nondeterministic input.
pub fn minimize(aut: &Nfa, algorithm: MinimizeAlgorithm) -> Result<Nfa, NondeterministicInput> {
	match algorithm {
		MinimizeAlgorithm::Auto | MinimizeAlgorithm::HopcroftNondet => {
			Ok(minimize_hopcroft_nondet(aut))
		}
		MinimizeAlgorithm::Hopcroft => minimize_hopcroft(aut),
		MinimizeAlgorithm::Brzozowski => Ok(minimize_brzozowski(aut)),
	}
}

/// Minimizes `aut`, treating epsilon transitions as empty-word moves.
/// Returns `Ok(None)` if any determinization or the result exceeds `max_states`.
///
/// # Errors
///
/// [`NondeterministicInput`] when direct Hopcroft receives a nondeterministic automaton after epsilon removal.
pub fn minimize_within(
	aut: &Nfa,
	algorithm: MinimizeAlgorithm,
	max_states: usize,
) -> Result<Option<Nfa>, NondeterministicInput> {
	if max_states == 0 && algorithm != MinimizeAlgorithm::Hopcroft {
		return Ok(None);
	}
	let input = without_epsilon(aut);
	let result = match algorithm {
		MinimizeAlgorithm::Hopcroft => minimize_hopcroft(&input)?,
		MinimizeAlgorithm::Auto | MinimizeAlgorithm::HopcroftNondet => {
			if input.is_deterministic() {
				minimize_normalized(input.into_owned())
			} else {
				let trimmed = input.trim_between(None, None).0;
				let Some(deterministic) = determinize_within_symbols(&trimmed, max_states, None)
				else {
					return Ok(None);
				};
				minimize_normalized(deterministic)
			}
		}
		MinimizeAlgorithm::Brzozowski => {
			let Some(deterministic) = brzozowski_within(&input, max_states) else {
				return Ok(None);
			};
			trimmed_with_initial(deterministic)
		}
	};
	Ok((result.num_states() <= max_states).then_some(result))
}

fn brzozowski_within(aut: &Nfa, max_states: usize) -> Option<Nfa> {
	let reversed = determinize_within_symbols(&revert(aut), max_states, None)?;
	determinize_within_symbols(&revert(&reversed), max_states, None)
}

/// Minimizes `aut` by Brzozowski's algorithm, as libmata's `minimize_brzozowski`.
#[must_use]
pub fn minimize_brzozowski(aut: &Nfa) -> Nfa {
	let reversed = determinize_four_russians(&revert(aut));
	determinize_four_russians(&revert(&reversed))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn restrict_before_determinizing_complement() {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_transition(0, 9, 1);
		aut.add_transition(0, 9, 2);
		let complement = complement_classical(&aut, &[1]);
		assert_eq!(complement.num_states(), 1);
		assert!(complement.final_.contains(0));
		assert!(complement.delta.contains(0, 1, 0));
		assert_eq!(complement.delta.num_transitions(), 1);
	}

	#[test]
	fn empty_language_has_one_nonaccepting_state_after_minimization() {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(2);
		let minimized = minimize_auto(&aut);
		assert_eq!(minimized.num_states(), 1);
		assert_eq!(minimized.initial.as_slice(), &[0]);
		assert!(minimized.is_lang_empty());
	}

	#[test]
	fn bounded_complement_counts_the_sink() {
		let aut = Nfa::from_word(&[1, 2]);
		for algorithm in [
			ComplementAlgorithm::Classical,
			ComplementAlgorithm::Brzozowski,
		] {
			assert!(complement_within(&aut, &[1, 2], algorithm, 3).is_none());
			let result = complement_within(&aut, &[1, 2], algorithm, 4).unwrap();
			assert!(!result.is_in_lang(&[1, 2], false));
			assert!(result.is_in_lang(&[2, 1], false));
			assert!(result.is_in_lang(&[], false));
		}
	}

	#[test]
	fn bounded_classical_complement_ignores_outside_symbols_before_determinizing() {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(2);
		aut.add_transition(0, 9, 1);
		aut.add_transition(0, 9, 2);
		assert!(complement_within(&aut, &[1], ComplementAlgorithm::Brzozowski, 1).is_none());
		let complement = complement_within(&aut, &[1], ComplementAlgorithm::Classical, 1).unwrap();
		assert!(complement.is_in_lang(&[1, 1, 1], false));
		assert!(!complement.is_in_lang(&[9], false));
	}

	#[test]
	fn bounded_hopcroft_trims_dead_branches_before_determinizing() {
		let mut aut = Nfa::from_word(&[1]);
		aut.add_transition(0, 1, 2);
		aut.add_transition(2, 2, 3);
		aut.add_transition(3, 2, 4);
		assert!(minimize_within(&aut, MinimizeAlgorithm::Hopcroft, 2).is_err());
		assert!(
			minimize_within(&aut, MinimizeAlgorithm::HopcroftNondet, 1)
				.unwrap()
				.is_none()
		);
		let result = minimize_within(&aut, MinimizeAlgorithm::HopcroftNondet, 2)
			.unwrap()
			.unwrap();
		assert!(result.is_in_lang(&[1], false));
		assert!(!result.is_in_lang(&[1, 2], false));
	}

	#[test]
	fn bounded_brzozowski_counts_the_reversed_dfa_even_if_the_result_fits() {
		let mut aut = Nfa::from_word(&[1, 1, 1, 1]);
		for state in 0..3 {
			aut.add_transition(state, 2, state + 1);
		}
		for symbol in [1, 2] {
			aut.add_transition(4, symbol, 4);
		}
		assert!(
			minimize_within(&aut, MinimizeAlgorithm::Hopcroft, 5)
				.unwrap()
				.is_some()
		);
		assert!(
			minimize_within(&aut, MinimizeAlgorithm::Brzozowski, 15)
				.unwrap()
				.is_none()
		);
		let result = minimize_within(&aut, MinimizeAlgorithm::Brzozowski, 16)
			.unwrap()
			.unwrap();
		assert!(result.is_in_lang(&[2, 2, 2, 1], false));
		assert!(!result.is_in_lang(&[1, 1, 1, 2], false));
	}
}
