//! Finite-length and predicate abstractions over elementary interval partitions.

use crate::nfaintv::{AlphabetPartition, NfaIntv};
use crate::ops::abstraction;

pub use crate::ops::abstraction::{Direction, Granularity, Languages};

/// Over-approximation merging states with equal languages up to `length`.
#[must_use]
pub fn collapse_by_length(
	aut: &NfaIntv,
	length: usize,
	languages: Languages,
	direction: Direction,
) -> NfaIntv {
	let partition = AlphabetPartition::new(&[aut], &[]);
	partition.from_nfa(&abstraction::collapse_by_length(
		&partition.to_nfa(aut),
		length,
		languages,
		direction,
	))
}

/// Over-approximation by the states of `predicates`.
#[must_use]
pub fn collapse_by_predicates(
	aut: &NfaIntv,
	predicates: &[NfaIntv],
	granularity: Granularity,
	direction: Direction,
) -> NfaIntv {
	let mut operands = Vec::with_capacity(predicates.len() + 1);
	operands.push(aut);
	operands.extend(predicates);
	let partition = AlphabetPartition::new(&operands, &[]);
	let numbered: Vec<_> = predicates.iter().map(|aut| partition.to_nfa(aut)).collect();
	let numbered_refs: Vec<_> = numbered.iter().collect();
	partition.from_nfa(&abstraction::collapse_by_predicates(
		&partition.to_nfa(aut),
		&numbered_refs,
		granularity,
		direction,
	))
}
