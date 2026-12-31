// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! The `nfa:` operations that take more than one call of the library.
//!
//! In a script, epsilon is never a letter of a word.
use std::borrow::Cow;
use std::ops::ControlFlow;

use mata::delta::Entry;
use mata::nfa::{
	ComplementOptions, DotOptions, Epsilon, Minimization, MinimizationOptions, RandomShape,
};
use mata::{Alphabet, Nfa, State, Symbol, Word};
use num_traits::ToPrimitive;
use rand::random;

use crate::number_text;

pub(crate) fn to_mata(nfa: &Nfa, alphabet: &Alphabet) -> String {
	let mut text = String::new();
	nfa.write_mata(alphabet, &mut text)
		.expect("an alphabet names every symbol, and writing to a String cannot fail");

	text
}

pub(crate) fn to_dot(nfa: &Nfa, alphabet: &Alphabet) -> String {
	let mut text = String::new();
	nfa.write_dot(alphabet, DotOptions::default(), &mut text)
		.expect("an alphabet names every symbol, and writing to a String cannot fail");

	text
}

/// `nfa`, or a copy without epsilon transitions if it has some. The states keep their numbers.
pub(crate) fn without_epsilon(nfa: &Nfa) -> Cow<'_, Nfa> {
	if has_epsilon(nfa) {
		Cow::Owned(remove_epsilon(nfa))
	} else {
		Cow::Borrowed(nfa)
	}
}

fn has_epsilon(nfa: &Nfa) -> bool {
	// Epsilon is the largest symbol.
	nfa.used_symbols().last() == Some(&Symbol::EPSILON)
}

/// Whether `nfa` has no initial or no final states.
fn has_no_ends(nfa: &Nfa) -> bool {
	nfa.initial.is_empty() || nfa.finals.is_empty()
}

pub(crate) fn remove_epsilon(nfa: &Nfa) -> Nfa {
	let mut nfa = nfa.clone();
	nfa.remove_epsilon(Symbol::EPSILON);
	nfa.delta.drop_unused_states();

	nfa
}

/// A deterministic automaton for the language of `nfa`, which is a copy if `nfa` is deterministic.
pub(crate) fn as_dfa(nfa: &Nfa) -> Nfa {
	let nfa = without_epsilon(nfa);

	if nfa.is_deterministic() {
		nfa.into_owned()
	} else {
		nfa.determinize()
	}
}

pub(crate) fn concat(lhs: &Nfa, rhs: &Nfa) -> Nfa {
	if has_no_ends(lhs) || has_no_ends(rhs) {
		return Nfa::new();
	}

	let mut concat = if has_epsilon(lhs) || has_epsilon(rhs) {
		let mut concat = lhs.concat_over(rhs, Symbol::EPSILON);
		concat.remove_epsilon(Symbol::EPSILON);

		concat
	} else {
		lhs.concat(rhs)
	};

	concat.delta.drop_unused_states();

	concat
}

/// The concatenation with an epsilon transition from every final state of `lhs` to every initial one of `rhs`.
pub(crate) fn concat_over_epsilon(lhs: &Nfa, rhs: &Nfa) -> Nfa {
	if has_no_ends(lhs) || has_no_ends(rhs) {
		return Nfa::new();
	}

	lhs.concat_over(rhs, Symbol::EPSILON)
}

/// Fails if the result could have more states than there are numbers for.
pub(crate) fn power(nfa: &Nfa, exponent: u32) -> Result<Nfa, String> {
	check_power(nfa.num_states(), exponent)?;
	Ok(nfa.clone().power(exponent))
}

pub(crate) fn check_power(num_states: usize, exponent: u32) -> Result<(), String> {
	let has_room = usize::try_from(exponent)
		.ok()
		.and_then(|exponent| num_states.checked_mul(exponent))
		.is_some_and(|num_states| num_states < State::MAX_STATES);

	if has_room {
		Ok(())
	} else {
		Err("the power has too many states".to_owned())
	}
}

/// The product where both states of a pair have to be final, or one of them if `is_either_final`.
pub(crate) fn product(lhs: &Nfa, rhs: &Nfa, is_either_final: bool, epsilon: Epsilon) -> Nfa {
	if !is_either_final && (has_no_ends(lhs) || has_no_ends(rhs)) {
		return Nfa::new();
	}

	if !is_either_final {
		return lhs.intersection_with(rhs, epsilon).automaton;
	}

	if has_no_ends(lhs) {
		return rhs.clone();
	}

	if has_no_ends(rhs) {
		return lhs.clone();
	}

	let product = lhs.product_with(rhs, epsilon, |left, right| {
		lhs.finals.contains(left) || rhs.finals.contains(right)
	});

	product.automaton
}

pub(crate) fn union_det_complete(lhs: &Nfa, rhs: &Nfa, symbols: &[Symbol]) -> Result<Nfa, String> {
	for nfa in [lhs, rhs] {
		if nfa.initial.is_empty() || !is_deterministic(nfa) {
			return Err("union_det_complete requires deterministic automata".into());
		}

		if is_complete(nfa, symbols) != Ok(true) {
			return Err("union_det_complete requires automata complete over the alphabet".into());
		}
	}

	Ok(product(lhs, rhs, true, Epsilon::Nothing))
}

/// Unlike in the library, an automaton without initial states is deterministic and epsilon is a move without a letter.
pub(crate) fn is_deterministic(nfa: &Nfa) -> bool {
	nfa.initial.len() <= 1 && !has_epsilon(nfa) && nfa.delta.has_unique_targets()
}

pub(crate) fn is_minimal(nfa: &Nfa) -> bool {
	!has_epsilon(nfa) && nfa.is_minimal()
}

pub(crate) fn is_identical(lhs: &Nfa, rhs: &Nfa) -> bool {
	lhs.num_states() == rhs.num_states() && lhs.is_identical(rhs)
}

/// Whether every state that a run can reach has a transition under each of the sorted `symbols`.
///
/// Fails if one of them has a transition under another symbol than these and epsilon.
pub(crate) fn is_complete(nfa: &Nfa, symbols: &[Symbol]) -> Result<bool, String> {
	for state in &nfa.reachable_states() {
		let letters = nfa.delta[state]
			.iter()
			.map(Entry::key)
			.filter(|symbol| !symbol.is_epsilon());

		if let Some(symbol) = letters
			.clone()
			.find(|symbol| symbols.binary_search(symbol).is_err())
		{
			return Err(format!(
				"state {} has a transition over symbol {}, which is outside the given symbols",
				state.index(),
				number_text(symbol)
			));
		}

		if letters.count() < symbols.len() {
			return Ok(false);
		}
	}

	Ok(true)
}

/// Fails unless `nfa` is deterministic.
pub(crate) fn minimize_dfa(nfa: &Nfa) -> Result<Nfa, String> {
	without_epsilon(nfa)
		.minimize_dfa()
		.map(|(minimal, _)| minimal)
		.map_err(|error| error.to_string())
}

pub(crate) fn minimize_by_brzozowski(nfa: &Nfa) -> Nfa {
	let mut minimal = nfa.minimize_with(MinimizationOptions {
		algorithm: Minimization::Brzozowski,
		..MinimizationOptions::default()
	});

	minimal.trim();

	if minimal.initial.is_empty() {
		minimal = Nfa::with_states(1);
		minimal.initial.insert(State::from(0));
	}

	minimal
}

/// Whether `nfa` accepts all words over `symbols`, by antichains, or by its whole complement if `is_naive`.
pub(crate) fn is_universal(nfa: &Nfa, symbols: &[Symbol], is_naive: bool) -> bool {
	if is_naive {
		find_word_from_complement(nfa, symbols).is_none()
	} else {
		nfa.is_universal(symbols)
	}
}

pub(crate) fn find_rejected_word(nfa: &Nfa, symbols: &[Symbol], is_naive: bool) -> Option<Word> {
	if is_naive {
		find_word_from_complement(nfa, symbols)
	} else {
		nfa.find_rejected_word(symbols)
	}
}

/// Whether `bigger` accepts all words of `smaller`, by antichains, or by the whole complement if `is_naive`.
pub(crate) fn is_included_in(smaller: &Nfa, bigger: &Nfa, is_naive: bool) -> bool {
	if !is_naive {
		return smaller.is_included_in(bigger);
	}

	if smaller.finals.is_empty() {
		return true;
	}

	let [smaller, bigger] = [smaller, bigger].map(without_epsilon);

	// The search for a difference stops at the first word, but it determinizes `smaller` too.
	if is_deterministic(&smaller) {
		find_word_of_difference(&smaller, &bigger).is_none()
	} else {
		smaller.is_disjoint_from_with(&complement_for(&bigger, &smaller), Epsilon::Symbol)
	}
}

pub(crate) fn find_word_not_in(smaller: &Nfa, bigger: &Nfa, is_naive: bool) -> Option<Word> {
	if is_naive {
		find_word_not_in_by_complement(smaller, bigger)
	} else {
		smaller.find_word_not_in(bigger)
	}
}

pub(crate) fn is_equivalent(lhs: &Nfa, rhs: &Nfa, is_naive: bool) -> bool {
	is_included_in(lhs, rhs, is_naive) && is_included_in(rhs, lhs, is_naive)
}

/// A word that only one of the automata accepts.
pub(crate) fn find_distinguishing_word(lhs: &Nfa, rhs: &Nfa, is_naive: bool) -> Option<Word> {
	find_word_not_in(lhs, rhs, is_naive).or_else(|| find_word_not_in(rhs, lhs, is_naive))
}

/// A word that `nfa` rejects, by a determinization of the whole automaton.
pub(crate) fn find_word_from_complement(nfa: &Nfa, symbols: &[Symbol]) -> Option<Word> {
	without_epsilon(nfa).find_rejected_word_by_determinization(symbols)
}

fn find_word_not_in_by_complement(smaller: &Nfa, bigger: &Nfa) -> Option<Word> {
	let [smaller, bigger] = [smaller, bigger].map(without_epsilon);

	smaller
		.find_shortest_common_run_with(&complement_for(&bigger, &smaller), Epsilon::Symbol)
		.map(|run| run.word)
}

/// The complement of `nfa` over the symbols of both automata, where epsilon is a letter.
fn complement_for(nfa: &Nfa, other: &Nfa) -> Nfa {
	let mut symbols = [nfa.used_symbols(), other.used_symbols()].concat();
	symbols.sort_unstable();
	symbols.dedup();

	let options = ComplementOptions {
		epsilon: Epsilon::Symbol,
		..ComplementOptions::default()
	};

	nfa.complement_with(&symbols, options)
}

/// A word of `included` that `excluded` rejects, by a difference that is built up to its first final state.
pub(crate) fn find_word_of_difference(included: &Nfa, excluded: &Nfa) -> Option<Word> {
	let [included, excluded] = [included, excluded].map(without_epsilon);
	let difference = included.difference_while(&excluded, Epsilon::Symbol, |new| {
		if new.difference.finals.is_empty() {
			ControlFlow::Continue(())
		} else {
			ControlFlow::Break(())
		}
	});

	difference.find_accepted_word()
}

/// A random automaton by the model of Tabakov and Vardi, with `num_states * ratio` transitions under every symbol and
/// `num_states * density` final states.
pub(crate) fn random_tabakov_vardi(
	num_states: usize,
	num_symbols: usize,
	ratio: f64,
	density: f64,
	seed: Option<u32>,
) -> Result<Nfa, String> {
	if State::new(num_states).is_err() {
		return Err(format!(
			"the number of states must be below {}",
			State::MAX_STATES
		));
	}

	// The symbols count from 0 and stay below epsilon.
	let max_num_symbols = Symbol::EPSILON.value();

	if u32::try_from(num_symbols).is_err() {
		return Err(format!(
			"the alphabet size must be at most {max_num_symbols}"
		));
	}

	if num_states == 0 {
		return Ok(Nfa::new());
	}

	let states = num_states.to_f64().unwrap_or(f64::INFINITY);
	if !(0.0..=states).contains(&ratio) {
		return Err("the transition ratio must be in the range [0, number of states]".into());
	}

	if !(0.0..=1.0).contains(&density) {
		return Err("the final state density must be in the range [0, 1]".into());
	}

	let [num_transitions, num_finals] =
		[ratio, density].map(|share| (states * share).round().to_usize().unwrap_or(usize::MAX));
	let shape = RandomShape {
		num_states,
		num_symbols,
		num_transitions,
		num_finals,
	};

	Ok(Nfa::random(shape, seed.unwrap_or_else(random)))
}

/// `nfa` over UTF-8 bytes as an automaton over characters.
pub(crate) fn decode_utf8(nfa: &Nfa) -> Result<Nfa, String> {
	let decoded = without_epsilon(nfa).decode_utf8();
	decoded.map_err(|error| format!("the automaton is not UTF-8 encoded: {error}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Automata for the empty language, words without epsilon, words with it, and all words over a and b.
	fn automata() -> [Nfa; 5] {
		let letters = (*b"ab").map(Symbol::from);
		let word = Nfa::from_word(b"aba");
		let mut ends_with_a = Nfa::universal(letters).concat(&Nfa::from_word(b"a"));
		ends_with_a.trim();
		let with_epsilon = word.concat_over(&ends_with_a, Symbol::EPSILON);

		[
			Nfa::with_states(2),
			word,
			ends_with_a,
			with_epsilon,
			Nfa::universal(letters),
		]
	}

	#[test]
	fn inclusion_algorithms() {
		let automata = automata();
		assert_eq!(
			automata.each_ref().map(is_deterministic),
			[true, true, false, false, true]
		);

		for smaller in &automata {
			for bigger in &automata {
				let is_included = smaller.is_included_in(bigger);
				assert_eq!(is_included_in(smaller, bigger, false), is_included);
				assert_eq!(is_included_in(smaller, bigger, true), is_included);

				let word = find_word_not_in(smaller, bigger, true);
				assert_eq!(word.is_none(), is_included);
				assert!(word.is_none_or(|word| smaller.accepts(&word) && !bigger.accepts(&word)));
			}
		}
	}
}
