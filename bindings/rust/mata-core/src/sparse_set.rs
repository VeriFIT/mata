//! [`SparseSet`]: libmata's `utils::SparseSet<State>`, the initial and final states of an automaton.

use crate::State;

/// A set of states as a dense array of its elements and a sparse index from states to their positions.
///
/// As in libmata, iteration follows the dense array (insertion order, changed by removals), and the domain
/// size only grows (see [`SparseSet::truncate`]): it is how far the set has ever reached, which counts
/// towards the number of states of an automaton.
#[derive(Clone, Default, Debug)]
pub struct SparseSet {
	dense: Vec<State>,
	sparse: Vec<State>,
}

impl SparseSet {
	/// The empty set.
	#[must_use]
	pub const fn new() -> Self {
		SparseSet {
			dense: Vec::new(),
			sparse: Vec::new(),
		}
	}

	/// The number of elements.
	#[must_use]
	#[inline]
	pub fn len(&self) -> usize {
		self.dense.len()
	}

	/// Whether the set is empty.
	#[must_use]
	#[inline]
	pub fn is_empty(&self) -> bool {
		self.dense.is_empty()
	}

	/// One past the largest state the set has been able to hold.
	#[must_use]
	#[inline]
	pub fn domain_size(&self) -> usize {
		self.sparse.len()
	}

	/// The elements in the order of the dense array.
	#[must_use]
	#[inline]
	pub fn as_slice(&self) -> &[State] {
		&self.dense
	}

	/// Iterates over the elements in the order of the dense array.
	#[inline]
	pub fn iter(&self) -> std::iter::Copied<std::slice::Iter<'_, State>> {
		self.dense.iter().copied()
	}

	/// Whether `state` is in the set.
	#[must_use]
	#[inline]
	pub fn contains(&self, state: State) -> bool {
		match self.sparse.get(state as usize) {
			Some(&index) => self
				.dense
				.get(index as usize)
				.is_some_and(|&element| element == state),
			None => false,
		}
	}

	/// Grows the domain to `domain_size`.
	pub fn reserve(&mut self, domain_size: usize) {
		if domain_size > self.sparse.len() {
			self.sparse.resize(domain_size, 0);
		}
	}

	/// Appends a disjoint range, preserving both sets' iteration order.
	pub(crate) fn append_shifted(&mut self, other: &Self, offset: State, domain_size: usize) {
		debug_assert!(self.iter().all(|state| state < offset));
		self.reserve(domain_size);
		self.dense.reserve(other.len());
		for state in other {
			let state = offset + state;
			self.sparse[state as usize] = self.dense.len() as State;
			self.dense.push(state);
		}
	}

	/// Inserts `state`.
	#[inline]
	pub fn insert(&mut self, state: State) {
		if !self.contains(state) {
			if state as usize >= self.sparse.len() {
				self.reserve(state as usize + 1);
			}
			self.sparse[state as usize] = self.dense.len() as State;
			self.dense.push(state);
		}
	}

	/// Removes `state`, moving the last element of the dense array to its place.
	pub fn remove(&mut self, state: State) {
		if self.contains(state)
			&& let Some(&last) = self.dense.last()
		{
			let index = self.sparse[state as usize];
			self.dense[index as usize] = last;
			self.sparse[last as usize] = index;
			self.dense.pop();
		}
	}

	/// Removes every element, keeping the domain size.
	#[inline]
	pub fn clear(&mut self) {
		self.dense.clear();
	}

	/// Keeps only the elements for which `keep` holds, as libmata's `filter`.
	pub fn retain(&mut self, mut keep: impl FnMut(State) -> bool) {
		let mut i = 0;
		while i < self.dense.len() {
			while i < self.dense.len() && !keep(self.dense[i]) {
				self.remove(self.dense[i]);
			}
			i += 1;
		}
	}

	/// Sorts the dense array.
	pub fn sort(&mut self) {
		self.dense.sort_unstable();
		for (i, &state) in self.dense.iter().enumerate() {
			self.sparse[state as usize] = i as State;
		}
	}

	/// Renames every element by `renaming`, as libmata's `rename`.
	pub fn rename(&mut self, mut renaming: impl FnMut(State) -> State) {
		for i in 0..self.dense.len() {
			let renamed = renaming(self.dense[i]);
			if self.dense[i] != renamed {
				self.dense[i] = renamed;
				if renamed as usize >= self.sparse.len() {
					self.reserve(renamed as usize + 1);
				}
				self.sparse[renamed as usize] = i as State;
			}
		}
	}

	/// The largest element, or 0 for the empty set.
	#[must_use]
	pub fn max(&self) -> State {
		self.dense.iter().copied().max().unwrap_or(0)
	}

	/// Shrinks the domain to one past the largest element.
	pub fn truncate(&mut self) {
		let domain_size = if self.dense.is_empty() {
			0
		} else {
			self.max() as usize + 1
		};
		self.sparse.truncate(domain_size);
	}
}

impl<'a> IntoIterator for &'a SparseSet {
	type Item = State;
	type IntoIter = std::iter::Copied<std::slice::Iter<'a, State>>;

	fn into_iter(self) -> Self::IntoIter {
		self.iter()
	}
}

impl FromIterator<State> for SparseSet {
	fn from_iter<I: IntoIterator<Item = State>>(iter: I) -> Self {
		let mut set = SparseSet::new();
		for state in iter {
			set.insert(state);
		}
		set
	}
}

#[cfg(test)]
mod tests {
	use super::SparseSet;

	#[test]
	fn removal_moves_the_last_element() {
		let mut set: SparseSet = [4, 1, 7, 2].into_iter().collect();
		set.remove(1);
		assert_eq!(set.as_slice(), &[4, 2, 7]);
		assert!(!set.contains(1) && set.contains(2));
		assert_eq!(set.domain_size(), 8);
		set.retain(|q| q != 4);
		assert_eq!(set.as_slice(), &[7, 2]);
		set.truncate();
		assert_eq!(set.domain_size(), 8);
	}
}
