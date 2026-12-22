//! Inclusion, equivalence, complement and universality of interval NFTs.

use crate::nfaintv::Interval;
use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::{nft_complement, nft_inclusion};
use crate::{DONT_CARE, JumpMode, Run};

use super::partition::{AlphabetPartition, JumpClasses};

pub use crate::ops::nft_inclusion::NftInclusionAlgorithm;

fn numbered<'a>(
	smaller: &'a NftIntv,
	bigger: &'a NftIntv,
	alphabet: &[Interval],
) -> (AlphabetPartition, crate::Nft, crate::Nft) {
	let partition = AlphabetPartition::new(&[smaller, bigger], alphabet, JumpClasses::Singletons);
	let lhs = partition.to_nft(smaller);
	let rhs = partition.to_nft(bigger);
	(partition, lhs, rhs)
}

/// Language inclusion over the symbols used by both operands.
///
/// libmata's `nftintv::is_included` runs `nft::is_included` with the default `"antichains"` algorithm even when
/// an operand uses EPSILON, which stays a letter there; it never redirects to the naive whole-round inclusion.
///
/// # Errors
/// When an operand has invalid levels.
pub fn is_included(
	smaller: &NftIntv,
	bigger: &NftIntv,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	is_included_over(
		smaller,
		bigger,
		&[],
		NftInclusionAlgorithm::Antichains,
		jump_mode,
	)
}

/// Inclusion with a concrete counterexample when inclusion fails.
///
/// # Errors
/// When an operand has invalid levels.
pub fn is_included_with_witness(
	smaller: &NftIntv,
	bigger: &NftIntv,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	let (partition, smaller, bigger) = numbered(smaller, bigger, &[]);
	let (included, witness) = nft_inclusion::is_included_antichains_with_witness_over(
		&smaller, &bigger, jump_mode, None,
	)?;
	Ok((
		included,
		witness.map(|mut run| {
			run.word = partition.to_word(&run.word);
			run
		}),
	))
}

/// Inclusion by complementation and intersection.
///
/// # Errors
/// When levels are invalid or the operands cannot be intersected.
pub fn is_included_naive(
	smaller: &NftIntv,
	bigger: &NftIntv,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let (_, smaller, bigger) = numbered(smaller, bigger, &[]);
	nft_inclusion::is_included_naive(&smaller, &bigger, jump_mode)
}

/// Naive inclusion with a concrete counterexample.
///
/// # Errors
/// When levels are invalid or the operands cannot be intersected.
pub fn is_included_naive_with_witness(
	smaller: &NftIntv,
	bigger: &NftIntv,
	jump_mode: JumpMode,
) -> Result<(bool, Option<Run>), InvalidLevels> {
	let (partition, smaller, bigger) = numbered(smaller, bigger, &[]);
	let (included, witness) =
		nft_inclusion::is_included_naive_with_witness(&smaller, &bigger, jump_mode)?;
	Ok((
		included,
		witness.map(|mut run| {
			run.word = partition.to_word(&run.word);
			run
		}),
	))
}

/// Antichain inclusion over an optional interval alphabet.
///
/// # Errors
/// When an operand has invalid levels.
pub fn is_included_antichains(
	smaller: &NftIntv,
	bigger: &NftIntv,
	alphabet: &[Interval],
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	is_included_over(
		smaller,
		bigger,
		alphabet,
		NftInclusionAlgorithm::Antichains,
		jump_mode,
	)
}

/// Eagerly unwound antichain inclusion.
///
/// # Errors
/// When levels are invalid or `NoJump` meets a jump.
pub fn is_included_antichains_unwound(
	smaller: &NftIntv,
	bigger: &NftIntv,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let (_, smaller, bigger) = numbered(smaller, bigger, &[]);
	nft_inclusion::is_included_unwound(&smaller, &bigger, jump_mode)
}

/// Inclusion with an explicit interval alphabet and algorithm.
///
/// # Errors
/// When levels are invalid or the operands cannot be intersected.
pub fn is_included_over(
	smaller: &NftIntv,
	bigger: &NftIntv,
	alphabet: &[Interval],
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let (partition, smaller, bigger) = numbered(smaller, bigger, alphabet);
	let numbered_alphabet = (!alphabet.is_empty()).then(|| partition.to_numbers(alphabet));
	nft_inclusion::is_included_over(
		&smaller,
		&bigger,
		numbered_alphabet.as_deref(),
		algorithm,
		jump_mode,
	)
}

/// Language equivalence over the symbols used by both operands.
///
/// # Errors
/// When an operand has invalid levels.
pub fn are_equivalent(
	lhs: &NftIntv,
	rhs: &NftIntv,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let (_, lhs, rhs) = numbered(lhs, rhs, &[]);
	nft_inclusion::are_equivalent(&lhs, &rhs, jump_mode)
}

/// Language equivalence over an explicit interval alphabet.
///
/// # Errors
/// When levels are invalid or unwinding is impossible under `NoJump`.
pub fn are_equivalent_over(
	lhs: &NftIntv,
	rhs: &NftIntv,
	alphabet: &[Interval],
	algorithm: NftInclusionAlgorithm,
	jump_mode: JumpMode,
) -> Result<bool, InvalidLevels> {
	let (partition, lhs, rhs) = numbered(lhs, rhs, alphabet);
	let numbered_alphabet = (!alphabet.is_empty()).then(|| partition.to_numbers(alphabet));
	nft_inclusion::are_equivalent_over(
		&lhs,
		&rhs,
		numbered_alphabet.as_deref(),
		algorithm,
		jump_mode,
	)
}

fn ordinary_used(aut: &NftIntv) -> Vec<Interval> {
	aut.get_used_intervals()
		.into_iter()
		.filter(|interval| interval.lo < DONT_CARE)
		.map(|interval| Interval::new(interval.lo, interval.hi.min(DONT_CARE - 1)))
		.collect()
}

fn universal_alphabet(aut: &NftIntv, alphabet: &[Interval]) -> Vec<Interval> {
	if alphabet.is_empty() {
		aut.get_used_intervals()
	} else {
		alphabet.to_vec()
	}
}

/// Complement over `alphabet`, or the ordinary used symbols when empty.
///
/// # Errors
/// When the operand has invalid levels.
pub fn complement(aut: &NftIntv, alphabet: &[Interval]) -> Result<NftIntv, InvalidLevels> {
	let alphabet = if alphabet.is_empty() {
		ordinary_used(aut)
	} else {
		alphabet.to_vec()
	};
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	let result =
		nft_complement::complement(&partition.to_nft(aut), &partition.to_numbers(&alphabet))?;
	Ok(partition.from_nft(&result))
}

/// Classical determinization/completion complement.
///
/// # Errors
/// When the operand has invalid levels.
///
/// # Panics
/// When minimization during determinization is requested.
pub fn complement_classical(
	aut: &NftIntv,
	alphabet: &[Interval],
	minimize_during_determinization: bool,
) -> Result<NftIntv, InvalidLevels> {
	assert!(
		!minimize_during_determinization,
		"minimization during determinization is unsupported"
	);
	let alphabet = universal_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	let result =
		nft_complement::complement(&partition.to_nft(aut), &partition.to_numbers(&alphabet))?;
	Ok(partition.from_nft(&result))
}

/// Universality over an interval alphabet, defaulting to all used labels.
///
/// # Errors
/// When the operand has invalid levels.
pub fn is_universal(aut: &NftIntv, alphabet: &[Interval]) -> Result<bool, InvalidLevels> {
	let alphabet = universal_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	nft_complement::is_universal(&partition.to_nft(aut), &partition.to_numbers(&alphabet))
}

/// Universality with a concrete rejected word on failure.
///
/// # Errors
/// When the operand has invalid levels.
pub fn is_universal_with_witness(
	aut: &NftIntv,
	alphabet: &[Interval],
) -> Result<(bool, Option<crate::Word>), InvalidLevels> {
	let alphabet = universal_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	let (universal, witness) = nft_complement::is_universal_with_witness(
		&partition.to_nft(aut),
		&partition.to_numbers(&alphabet),
	)?;
	Ok((universal, witness.map(|word| partition.to_word(&word))))
}

/// Universality by classical complementation and emptiness.
///
/// # Errors
/// When the operand has invalid levels.
pub fn is_universal_naive(aut: &NftIntv, alphabet: &[Interval]) -> Result<bool, InvalidLevels> {
	let alphabet = universal_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	nft_complement::is_universal_naive(&partition.to_nft(aut), &partition.to_numbers(&alphabet))
}

/// Naive universality with a concrete counterexample run.
///
/// # Errors
/// When the operand has invalid levels.
pub fn is_universal_naive_with_witness(
	aut: &NftIntv,
	alphabet: &[Interval],
) -> Result<(bool, Option<Run>), InvalidLevels> {
	let alphabet = universal_alphabet(aut, alphabet);
	let partition = AlphabetPartition::new(&[aut], &alphabet, JumpClasses::Singletons);
	let (universal, witness) = nft_complement::is_universal_naive_with_witness(
		&partition.to_nft(aut),
		&partition.to_numbers(&alphabet),
	)?;
	Ok((
		universal,
		witness.map(|mut run| {
			run.word = partition.to_word(&run.word);
			run
		}),
	))
}

impl NftIntv {
	/// Checks universality over `alphabet`, or all used labels when empty.
	///
	/// # Errors
	/// When the operand has invalid levels.
	pub fn is_universal(&self, alphabet: &[Interval]) -> Result<bool, InvalidLevels> {
		is_universal(self, alphabet)
	}
}
