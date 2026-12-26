//! The algorithm-selecting entry points of `src/nfa/inclusion.cc`: `mata::nfa::is_included` and
//! `mata::nfa::are_equivalent` with an `"algorithm"` parameter, and `algorithms::are_equivalent_epsilon_as_symbol`
//! with its `compute_equivalence`.

use super::hkc::{is_included_hkc, is_included_hkc_with_witness};
use super::{
	distances_to_final, epsilon_free, is_included_antichains,
	is_included_epsilon_as_symbol_with_witness,
};
use crate::ops::lang_difference::is_included_naive_with_witness;
use crate::{Nfa, Run};

/// An inclusion algorithm (the `"algorithm"` parameter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InclusionAlgorithm {
	/// `"antichains"`, the default.
	Antichains,
	/// `"hkc"`: bisimulation up to congruence.
	Hkc,
	/// `"naive"`: lazy language difference.
	Naive,
}

/// libmata's `compute_equivalence(lhs, rhs, alphabet, algo, nullptr)`: inclusion both ways, the distances
/// computed once for the antichains.
fn compute_equivalence(lhs: &Nfa, rhs: &Nfa, algorithm: InclusionAlgorithm) -> bool {
	match algorithm {
		InclusionAlgorithm::Antichains => {
			let distances_lhs = distances_to_final(lhs);
			let distances_rhs = distances_to_final(rhs);
			is_included_antichains(lhs, rhs, &distances_lhs, &distances_rhs, None)
				&& is_included_antichains(rhs, lhs, &distances_rhs, &distances_lhs, None)
		}
		InclusionAlgorithm::Hkc => is_included_hkc(lhs, rhs) && is_included_hkc(rhs, lhs),
		InclusionAlgorithm::Naive => {
			crate::ops::lang_difference::is_included_naive(lhs, rhs)
				&& crate::ops::lang_difference::is_included_naive(rhs, lhs)
		}
	}
}

/// The counterexample of `algorithm` for `smaller ⊆ bigger`, reading epsilon as an ordinary symbol, or `None`
/// when included.
fn inclusion_witness(smaller: &Nfa, bigger: &Nfa, algorithm: InclusionAlgorithm) -> Option<Run> {
	match algorithm {
		InclusionAlgorithm::Antichains => {
			is_included_epsilon_as_symbol_with_witness(smaller, bigger)
		}
		InclusionAlgorithm::Hkc => is_included_hkc_with_witness(smaller, bigger),
		InclusionAlgorithm::Naive => is_included_naive_with_witness(smaller, bigger),
	}
}

/// libmata's `compute_equivalence(lhs, rhs, alphabet, algo, &cex)`: a word of `lhs` rejected by `rhs`, else one of
/// `rhs` rejected by `lhs`, else `None`.
fn equivalence_witness(lhs: &Nfa, rhs: &Nfa, algorithm: InclusionAlgorithm) -> Option<Run> {
	if algorithm == InclusionAlgorithm::Antichains {
		return super::are_equivalent_epsilon_as_symbol_with_witness(lhs, rhs);
	}
	inclusion_witness(lhs, rhs, algorithm).or_else(|| inclusion_witness(rhs, lhs, algorithm))
}

/// libmata's `algorithms::are_equivalent_epsilon_as_symbol_with(lhs, rhs, nullptr, {{"algorithm", ...}})`: language
/// equivalence reading epsilon as an ordinary symbol.
#[must_use]
pub fn are_equivalent_epsilon_as_symbol_with(
	lhs: &Nfa,
	rhs: &Nfa,
	algorithm: InclusionAlgorithm,
) -> bool {
	compute_equivalence(lhs, rhs, algorithm)
}

/// libmata's `mata::nfa::is_included(smaller, bigger, nullptr, nullptr, {{"algorithm", ...}})`: epsilon
/// transitions removed first.
#[must_use]
pub fn is_included_with(smaller: &Nfa, bigger: &Nfa, algorithm: InclusionAlgorithm) -> bool {
	let smaller = epsilon_free(smaller);
	let bigger = epsilon_free(bigger);
	match algorithm {
		InclusionAlgorithm::Antichains => {
			let distances_smaller = distances_to_final(&smaller);
			let distances_bigger = distances_to_final(&bigger);
			is_included_antichains(
				&smaller,
				&bigger,
				&distances_smaller,
				&distances_bigger,
				None,
			)
		}
		InclusionAlgorithm::Hkc => is_included_hkc(&smaller, &bigger),
		InclusionAlgorithm::Naive => {
			crate::ops::lang_difference::is_included_naive(&smaller, &bigger)
		}
	}
}

/// libmata's `mata::nfa::are_equivalent(lhs, rhs, nullptr, {{"algorithm", ...}})`: epsilon transitions removed
/// first.
#[must_use]
pub fn are_equivalent_with(lhs: &Nfa, rhs: &Nfa, algorithm: InclusionAlgorithm) -> bool {
	compute_equivalence(&epsilon_free(lhs), &epsilon_free(rhs), algorithm)
}

/// libmata's `algorithms::are_equivalent_epsilon_as_symbol(lhs, rhs, nullptr, {{"algorithm", ...}}, &cex)`: a word
/// accepted by exactly one operand, reading epsilon as an ordinary symbol, or `None` when equivalent.
#[must_use]
pub fn are_equivalent_epsilon_as_symbol_witness_with(
	lhs: &Nfa,
	rhs: &Nfa,
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	equivalence_witness(lhs, rhs, algorithm)
}

/// libmata's `mata::nfa::is_included(smaller, bigger, &cex, nullptr, {{"algorithm", ...}})`: a counterexample run
/// through the epsilon-free `smaller`, or `None` when included.
#[must_use]
pub fn is_included_witness_with(
	smaller: &Nfa,
	bigger: &Nfa,
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	inclusion_witness(&epsilon_free(smaller), &epsilon_free(bigger), algorithm)
}

/// libmata's `mata::nfa::are_equivalent(lhs, rhs, nullptr, {{"algorithm", ...}}, &cex)`: a word accepted by
/// exactly one operand after epsilon removal, or `None` when equivalent.
#[must_use]
pub fn are_equivalent_witness_with(
	lhs: &Nfa,
	rhs: &Nfa,
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	equivalence_witness(&epsilon_free(lhs), &epsilon_free(rhs), algorithm)
}

#[cfg(test)]
mod tests {
	use super::{
		InclusionAlgorithm, are_equivalent_epsilon_as_symbol_with,
		are_equivalent_epsilon_as_symbol_witness_with, are_equivalent_with,
		are_equivalent_witness_with, is_included_witness_with,
	};
	use crate::{EPSILON, Nfa};
	use InclusionAlgorithm::{Antichains, Hkc, Naive};

	#[test]
	fn epsilon_as_symbol_distinguishes_epsilon_edge_from_empty_word() {
		let mut lhs = Nfa::with_states(2);
		lhs.initial.insert(0);
		lhs.final_.insert(1);
		lhs.add_transition(0, EPSILON, 1);
		let mut rhs = Nfa::with_states(1);
		rhs.initial.insert(0);
		rhs.final_.insert(0);
		for algorithm in [InclusionAlgorithm::Antichains, InclusionAlgorithm::Hkc] {
			assert!(are_equivalent_with(&lhs, &rhs, algorithm));
			assert!(!are_equivalent_epsilon_as_symbol_with(
				&lhs, &rhs, algorithm
			));
		}
	}

	/// `{0 -1-> 1 -2-> 2}` with 2 final, and `bigger` reading `1` into a final state.
	fn chain() -> (Nfa, Nfa) {
		let mut smaller = Nfa::new();
		smaller.initial.insert(0);
		smaller.final_.insert(2);
		smaller.add_transition(0, 1, 1);
		smaller.add_transition(1, 2, 2);
		let mut bigger = Nfa::new();
		bigger.initial.insert(0);
		bigger.final_.insert(1);
		bigger.add_transition(0, 1, 1);
		(smaller, bigger)
	}

	/// `(a|b)*` over {1, 2} with `extra` reading `3` from a second initial state into a final one.
	fn star(extra: bool) -> Nfa {
		let mut aut = Nfa::with_states(1);
		aut.initial.insert(0);
		aut.final_.insert(0);
		aut.add_transition(0, 1, 0);
		aut.add_transition(0, 2, 0);
		if extra {
			aut.initial.insert(1);
			aut.add_transition(1, 3, 2);
			aut.add_transition(2, 1, 0);
		}
		aut
	}

	/// The witness replays its path through `aut` over its word and ends in a final state.
	fn replays(aut: &Nfa, run: &crate::Run) -> bool {
		run.path.len() == run.word.len() + 1
			&& aut.initial.contains(run.path[0])
			&& aut.final_.contains(*run.path.last().unwrap())
			&& run
				.word
				.iter()
				.zip(run.path.windows(2))
				.all(|(&symbol, step)| aut.delta.contains(step[0], symbol, step[1]))
	}

	#[test]
	fn hkc_inclusion_witness_is_accepted_by_smaller_only() {
		let (smaller, bigger) = chain();
		for algorithm in [Antichains, Hkc, Naive] {
			let witness =
				is_included_witness_with(&smaller, &bigger, algorithm).expect("counterexample");
			assert_eq!(witness.word, vec![1, 2]);
			assert!(smaller.is_in_lang(&witness.word, false));
			assert!(!bigger.is_in_lang(&witness.word, false));
			assert!(is_included_witness_with(&smaller, &star(false), algorithm).is_none());
			assert!(is_included_witness_with(&bigger, &smaller, algorithm).is_some());
		}
		let witness = is_included_witness_with(&smaller, &bigger, Hkc).unwrap();
		assert_eq!(witness.path, vec![0, 1, 2]);
		// The failure is found at the initial pair: the empty word.
		let witness = is_included_witness_with(&star(false), &chain().0, Hkc).unwrap();
		assert_eq!((witness.word, witness.path), (vec![], vec![0]));
		// The parent macrostate {0, 1} holds several states; the run starts in the one reading `3`.
		let witness = is_included_witness_with(&star(true), &star(false), Hkc).unwrap();
		assert!(replays(&star(true), &witness));
		assert!(!star(false).is_in_lang(&witness.word, false));
		assert_eq!(witness.word[0], 3);
	}

	#[test]
	fn hkc_equivalence_witness_is_accepted_by_exactly_one_operand() {
		let (lhs, rhs) = chain();
		// The last pair is included one way only, so its witness comes from the second direction.
		let pairs = [
			(&lhs, &rhs),
			(&rhs, &lhs),
			(&star(true), &star(false)),
			(&lhs, &star(false)),
		];
		for (lhs, rhs) in pairs {
			for algorithm in [Antichains, Hkc, Naive] {
				for witness in [
					are_equivalent_witness_with(lhs, rhs, algorithm),
					are_equivalent_epsilon_as_symbol_witness_with(lhs, rhs, algorithm),
				] {
					let witness = witness.expect("counterexample");
					assert_ne!(
						lhs.is_in_lang(&witness.word, false),
						rhs.is_in_lang(&witness.word, false)
					);
				}
			}
			assert!(are_equivalent_witness_with(lhs, lhs, Hkc).is_none());
		}
	}

	#[test]
	fn hkc_witness_after_epsilon_removal() {
		// ε 1: equivalent to the single word `1` only once epsilon is silent.
		let mut lhs = Nfa::with_states(3);
		lhs.initial.insert(0);
		lhs.final_.insert(2);
		lhs.add_transition(0, EPSILON, 1);
		lhs.add_transition(1, 1, 2);
		let mut rhs = Nfa::with_states(2);
		rhs.initial.insert(0);
		rhs.final_.insert(1);
		rhs.add_transition(0, 1, 1);
		assert!(are_equivalent_witness_with(&lhs, &rhs, Hkc).is_none());
		let witness = are_equivalent_epsilon_as_symbol_witness_with(&lhs, &rhs, Hkc).unwrap();
		assert_eq!(witness.word, vec![EPSILON, 1]);
		assert!(replays(&lhs, &witness));
	}
}
