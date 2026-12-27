//! Inclusion, equivalence, universality and complement through elementary interval partitions.

use std::borrow::Cow;

use crate::nfaintv::{AlphabetPartition, Interval, NfaIntv};
use crate::ops::determinize::{DeterminizationAlgorithm, DeterminizationReduction};
use crate::ops::inclusion;
use crate::ops::{composite, lang_difference};
use crate::{Run, Word};

pub use crate::ops::composite::ComplementAlgorithm;
pub use crate::ops::inclusion::{InclusionAlgorithm, UniversalityAlgorithm};

fn ordinary_complement_alphabet(aut: &NfaIntv, alphabet: &[Interval]) -> Vec<Interval> {
	let mut result = super::resolve_alphabet(aut, alphabet);
	if alphabet.is_empty() && result.last().is_some_and(|interval| interval.is_epsilon()) {
		result.pop();
	}
	result
}

fn map_run(partition: &AlphabetPartition, mut run: Run) -> Run {
	run.word = partition.to_word(&run.word);
	run
}

fn map_word(partition: &AlphabetPartition, word: &[crate::Symbol]) -> Word {
	partition.to_word(word)
}

/// Complement by determinization, restriction to `alphabet`, completion and finality swapping.
#[must_use]
pub fn complement_classical(aut: &NfaIntv, alphabet: &[Interval]) -> NfaIntv {
	let alphabet = super::resolve_alphabet(aut, alphabet);
	let mut result = if aut.is_deterministic() {
		let mut result = aut.clone();
		super::restrict_to(&mut result, &alphabet);
		result
	} else {
		super::determinize_restricted(
			aut,
			&alphabet,
			DeterminizationAlgorithm::FourRussians,
			DeterminizationReduction::None,
		)
	};
	result.trim();
	result.complement_deterministic(&alphabet, None);
	result
}

/// Complement by Brzozowski minimization and completion.
#[must_use]
pub fn complement_brzozowski(aut: &NfaIntv, alphabet: &[Interval]) -> NfaIntv {
	let alphabet = super::resolve_alphabet(aut, alphabet);
	let mut result = super::minimize_brzozowski(aut);
	super::restrict_to(&mut result, &alphabet);
	let sink = (result.final_.is_empty() && !result.initial.is_empty())
		.then(|| result.initial.as_slice()[0]);
	result.complement_deterministic(&alphabet, sink);
	result
}

/// Complement over `alphabet`, defaulting to the ordinary intervals used by `aut`.
#[must_use]
pub fn complement(aut: &NfaIntv, alphabet: &[Interval], algorithm: ComplementAlgorithm) -> NfaIntv {
	let alphabet = ordinary_complement_alphabet(aut, alphabet);
	match algorithm {
		ComplementAlgorithm::Classical => complement_classical(aut, &alphabet),
		ComplementAlgorithm::Brzozowski => complement_brzozowski(aut, &alphabet),
	}
}

/// Bounded complement treating epsilon as the empty word.
#[must_use]
pub fn complement_within(
	aut: &NfaIntv,
	alphabet: &[Interval],
	algorithm: ComplementAlgorithm,
	max_states: usize,
) -> Option<NfaIntv> {
	let alphabet = ordinary_complement_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet);
	let numbered = partition.to_symbols(&alphabet);
	composite::complement_within(&partition.to_nfa(aut), &numbered, algorithm, max_states)
		.map(|result| partition.from_nfa(&result))
}

fn naive_alphabet(alphabet: &[Interval]) -> Vec<Interval> {
	if alphabet.is_empty() {
		return Vec::new();
	}
	let mut alphabet = super::normalize_intervals(alphabet.to_vec());
	if alphabet
		.last()
		.is_some_and(|interval| interval.is_epsilon())
	{
		alphabet.pop();
	}
	alphabet
}

fn epsilon_free(aut: &NfaIntv) -> Cow<'_, NfaIntv> {
	let has_epsilon = aut.delta.posts().iter().any(|post| {
		post.entries()
			.last()
			.is_some_and(|entry| entry.interval.lo == crate::EPSILON)
	});
	if has_epsilon {
		Cow::Owned(super::structural::remove_epsilon(aut, crate::EPSILON))
	} else {
		Cow::Borrowed(aut)
	}
}

/// Inclusion after epsilon removal. `alphabet` is immaterial to antichains, as in libmata.
#[must_use]
pub fn is_included(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> bool {
	if algorithm == InclusionAlgorithm::Antichains {
		return super::antichain::is_included_antichains(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			None,
		);
	}
	if algorithm == InclusionAlgorithm::Naive {
		return super::antichain::is_included_naive(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			&naive_alphabet(alphabet),
			None,
		);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		return super::hkc::is_included_hkc(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			&[],
			None,
		);
	}
	let partition = AlphabetPartition::new(&[smaller, bigger], alphabet);
	inclusion::is_included_with(
		&partition.to_nfa(smaller),
		&partition.to_nfa(bigger),
		algorithm,
	)
}

/// Inclusion with a counterexample run through the smaller automaton.
#[must_use]
pub fn is_included_with_witness(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	if algorithm == InclusionAlgorithm::Antichains {
		let mut witness = Run::default();
		let included = super::antichain::is_included_antichains(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			Some(&mut witness),
		);
		return (!included).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Naive {
		let mut witness = Run::default();
		let included = super::antichain::is_included_naive(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			&naive_alphabet(alphabet),
			Some(&mut witness),
		);
		return (!included).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		let mut witness = Run::default();
		let included = super::hkc::is_included_hkc(
			&epsilon_free(smaller),
			&epsilon_free(bigger),
			&[],
			Some(&mut witness),
		);
		return (!included).then_some(witness);
	}
	let partition = AlphabetPartition::new(&[smaller, bigger], alphabet);
	inclusion::is_included_witness_with(
		&partition.to_nfa(smaller),
		&partition.to_nfa(bigger),
		algorithm,
	)
	.map(|run| map_run(&partition, run))
}

/// Antichain inclusion over the intervals used by both operands.
#[must_use]
pub fn is_included_antichains(smaller: &NfaIntv, bigger: &NfaIntv) -> bool {
	is_included(smaller, bigger, &[], InclusionAlgorithm::Antichains)
}

/// Antichain inclusion with a counterexample when it fails.
#[must_use]
pub fn is_included_antichains_with_witness(smaller: &NfaIntv, bigger: &NfaIntv) -> Option<Run> {
	is_included_with_witness(smaller, bigger, &[], InclusionAlgorithm::Antichains)
}

/// Inclusion by complementation and intersection.
#[must_use]
pub fn is_included_naive(smaller: &NfaIntv, bigger: &NfaIntv, alphabet: &[Interval]) -> bool {
	is_included(smaller, bigger, alphabet, InclusionAlgorithm::Naive)
}

/// Naive inclusion with a counterexample when it fails.
#[must_use]
pub fn is_included_naive_with_witness(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	alphabet: &[Interval],
) -> Option<Run> {
	is_included_with_witness(smaller, bigger, alphabet, InclusionAlgorithm::Naive)
}

/// Inclusion by bisimulation up to congruence.
#[must_use]
pub fn is_included_hkc(smaller: &NfaIntv, bigger: &NfaIntv, alphabet: &[Interval]) -> bool {
	is_included(smaller, bigger, alphabet, InclusionAlgorithm::Hkc)
}

/// HKC inclusion with a counterexample when it fails.
#[must_use]
pub fn is_included_hkc_with_witness(
	smaller: &NfaIntv,
	bigger: &NfaIntv,
	alphabet: &[Interval],
) -> Option<Run> {
	is_included_with_witness(smaller, bigger, alphabet, InclusionAlgorithm::Hkc)
}

/// Equivalence after epsilon removal.
#[must_use]
pub fn are_equivalent(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> bool {
	if algorithm == InclusionAlgorithm::Antichains {
		return super::antichain::are_equivalent_antichains(
			&epsilon_free(lhs),
			&epsilon_free(rhs),
			None,
		);
	}
	if algorithm == InclusionAlgorithm::Naive {
		return super::antichain::are_equivalent_naive(
			&epsilon_free(lhs),
			&epsilon_free(rhs),
			&naive_alphabet(alphabet),
			None,
		);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		return super::hkc::are_equivalent_hkc(&epsilon_free(lhs), &epsilon_free(rhs), None);
	}
	let partition = AlphabetPartition::new(&[lhs, rhs], alphabet);
	inclusion::are_equivalent_with(&partition.to_nfa(lhs), &partition.to_nfa(rhs), algorithm)
}

/// Equivalence with a word of the symmetric difference.
#[must_use]
pub fn are_equivalent_with_witness(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	if algorithm == InclusionAlgorithm::Antichains {
		let mut witness = Run::default();
		let equivalent = super::antichain::are_equivalent_antichains(
			&epsilon_free(lhs),
			&epsilon_free(rhs),
			Some(&mut witness),
		);
		return (!equivalent).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Naive {
		let mut witness = Run::default();
		let equivalent = super::antichain::are_equivalent_naive(
			&epsilon_free(lhs),
			&epsilon_free(rhs),
			&naive_alphabet(alphabet),
			Some(&mut witness),
		);
		return (!equivalent).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		let mut witness = Run::default();
		let equivalent = super::hkc::are_equivalent_hkc(
			&epsilon_free(lhs),
			&epsilon_free(rhs),
			Some(&mut witness),
		);
		return (!equivalent).then_some(witness);
	}
	let partition = AlphabetPartition::new(&[lhs, rhs], alphabet);
	inclusion::are_equivalent_witness_with(
		&partition.to_nfa(lhs),
		&partition.to_nfa(rhs),
		algorithm,
	)
	.map(|run| map_run(&partition, run))
}

/// Equivalence reading [`crate::EPSILON`] as an ordinary symbol.
#[must_use]
pub fn are_equivalent_epsilon_as_symbol(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> bool {
	if algorithm == InclusionAlgorithm::Antichains {
		return super::antichain::are_equivalent_antichains(lhs, rhs, None);
	}
	if algorithm == InclusionAlgorithm::Naive {
		return super::antichain::are_equivalent_naive(lhs, rhs, alphabet, None);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		return super::hkc::are_equivalent_hkc(lhs, rhs, None);
	}
	let partition = AlphabetPartition::new(&[lhs, rhs], alphabet);
	inclusion::are_equivalent_epsilon_as_symbol_with(
		&partition.to_nfa(lhs),
		&partition.to_nfa(rhs),
		algorithm,
	)
}

/// Epsilon-as-symbol equivalence with a word of the symmetric difference.
#[must_use]
pub fn are_equivalent_epsilon_as_symbol_with_witness(
	lhs: &NfaIntv,
	rhs: &NfaIntv,
	alphabet: &[Interval],
	algorithm: InclusionAlgorithm,
) -> Option<Run> {
	if algorithm == InclusionAlgorithm::Antichains {
		let mut witness = Run::default();
		let equivalent = super::antichain::are_equivalent_antichains(lhs, rhs, Some(&mut witness));
		return (!equivalent).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Naive {
		let mut witness = Run::default();
		let equivalent =
			super::antichain::are_equivalent_naive(lhs, rhs, alphabet, Some(&mut witness));
		return (!equivalent).then_some(witness);
	}
	if algorithm == InclusionAlgorithm::Hkc {
		let mut witness = Run::default();
		let equivalent = super::hkc::are_equivalent_hkc(lhs, rhs, Some(&mut witness));
		return (!equivalent).then_some(witness);
	}
	let partition = AlphabetPartition::new(&[lhs, rhs], alphabet);
	inclusion::are_equivalent_epsilon_as_symbol_witness_with(
		&partition.to_nfa(lhs),
		&partition.to_nfa(rhs),
		algorithm,
	)
	.map(|run| map_run(&partition, run))
}

/// Universality after epsilon removal and removal of epsilon from the alphabet.
#[must_use]
pub fn is_universal(
	aut: &NfaIntv,
	alphabet: &[Interval],
	algorithm: UniversalityAlgorithm,
) -> bool {
	super::universal::is_universal(aut, alphabet, algorithm)
}

/// A rejected word, or `None` when `aut` is universal.
#[must_use]
pub fn universality_counterexample(
	aut: &NfaIntv,
	alphabet: &[Interval],
	algorithm: UniversalityAlgorithm,
) -> Option<Word> {
	super::universal::universality_counterexample(aut, alphabet, algorithm)
}

/// Universality by the antichain subset construction.
#[must_use]
pub fn is_universal_antichains(aut: &NfaIntv, alphabet: &[Interval]) -> bool {
	is_universal(aut, alphabet, UniversalityAlgorithm::Antichains)
}

/// Universality by a lazy complement search.
#[must_use]
pub fn is_universal_naive(aut: &NfaIntv, alphabet: &[Interval]) -> bool {
	is_universal(aut, alphabet, UniversalityAlgorithm::Naive)
}

/// The lazy automaton of `included` minus `excluded`.
#[must_use]
pub fn lang_difference(included: &NfaIntv, excluded: &NfaIntv) -> NfaIntv {
	let partition = AlphabetPartition::new(&[included, excluded], &[]);
	partition.from_nfa(&lang_difference::lang_difference(
		&partition.to_nfa(included),
		&partition.to_nfa(excluded),
	))
}

/// Language difference with a discovery callback receiving interval partial results.
#[must_use]
pub fn lang_difference_with_callback(
	included: &NfaIntv,
	excluded: &NfaIntv,
	mut discover: impl FnMut(
		&NfaIntv,
		&NfaIntv,
		&[crate::State],
		&[crate::State],
		crate::State,
		&NfaIntv,
	) -> bool,
) -> NfaIntv {
	let partition = AlphabetPartition::new(&[included, excluded], &[]);
	let result = lang_difference::lang_difference_with_callback(
		&partition.to_nfa(included),
		&partition.to_nfa(excluded),
		|partial, state, included_states, excluded_states| {
			discover(
				included,
				excluded,
				included_states,
				excluded_states,
				state,
				&partition.from_nfa(partial),
			)
		},
	);
	partition.from_nfa(&result)
}

/// A word accepted by `included` and rejected by `excluded`.
#[must_use]
pub fn get_word_from_lang_difference(included: &NfaIntv, excluded: &NfaIntv) -> Option<Word> {
	let partition = AlphabetPartition::new(&[included, excluded], &[]);
	lang_difference::get_word_from_lang_difference(
		&partition.to_nfa(included),
		&partition.to_nfa(excluded),
	)
	.map(|word| map_word(&partition, &word))
}

/// Bounded language difference treating epsilon as the empty word.
#[must_use]
pub fn difference_within(
	included: &NfaIntv,
	excluded: &NfaIntv,
	max_states: usize,
) -> Option<NfaIntv> {
	let partition = AlphabetPartition::new(&[included, excluded], &[]);
	lang_difference::difference_within(
		&partition.to_nfa(included),
		&partition.to_nfa(excluded),
		max_states,
	)
	.map(|result| partition.from_nfa(&result))
}

impl NfaIntv {
	/// Checks universality over `alphabet`, or all used intervals when empty.
	#[must_use]
	pub fn is_universal(&self, alphabet: &[Interval], algorithm: UniversalityAlgorithm) -> bool {
		is_universal(self, alphabet, algorithm)
	}

	/// A rejected word over `alphabet`, or `None` for a universal language.
	#[must_use]
	pub fn universality_counterexample(
		&self,
		alphabet: &[Interval],
		algorithm: UniversalityAlgorithm,
	) -> Option<Word> {
		universality_counterexample(self, alphabet, algorithm)
	}
}
