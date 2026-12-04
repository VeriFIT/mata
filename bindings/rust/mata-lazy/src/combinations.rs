//! The acceptance combinations of several terms, found lazily.

use bit_set::BitSet;

use crate::engine::CombinationSearch;
use crate::{Error, Witness};

/// A combination of terms that some words are accepted by exactly, from
/// [`acceptance_combinations`](crate::Formula::acceptance_combinations).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct AcceptanceCombination {
	/// The terms that accept, by their places in the list of terms.
	pub accepted: BitSet,
	/// The shortlex-least word that exactly these terms accept, of the words that
	/// [`acceptance_combinations`](crate::Formula::acceptance_combinations) counts.
	pub witness: Witness,
}

/// The acceptance combinations of some terms, from
/// [`acceptance_combinations`](crate::Formula::acceptance_combinations), found one at a time. After an error, the
/// iterator ends.
#[derive(Debug)]
pub struct AcceptanceCombinationIter<'f> {
	pub(crate) search: CombinationSearch<'f>,
	pub(crate) done: bool,
}

impl Iterator for AcceptanceCombinationIter<'_> {
	type Item = Result<AcceptanceCombination, Error>;

	fn next(&mut self) -> Option<Result<AcceptanceCombination, Error>> {
		if self.done {
			return None;
		}

		let next = self.search.next_combination().transpose();
		self.done = !matches!(next, Some(Ok(_)));

		next
	}
}

impl std::iter::FusedIterator for AcceptanceCombinationIter<'_> {}
