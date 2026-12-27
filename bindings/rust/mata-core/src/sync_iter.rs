//! [`SyncIter`]: libmata's `SynchronizedExistentialSymbolPostIterator`.

use std::borrow::Cow;

use crate::{State, SymbolPost};

/// Iterates over the symbols of several state posts in increasing order; at each symbol,
/// [`SyncIter::synced`] holds the posts of that symbol.
///
/// Follows libmata's iterator step by step, so that callers that depend on the order of the synchronized
/// posts (their unions do not) see the same one.
#[derive(Debug, Default)]
pub struct SyncIter<'a> {
	positions: Vec<&'a [SymbolPost]>,
	synced: Vec<&'a SymbolPost>,
	next_min: Option<&'a SymbolPost>,
	unify_buffer: Vec<State>,
	unify_words: Vec<u64>,
}

impl<'a> SyncIter<'a> {
	/// An iterator over no posts.
	#[must_use]
	pub fn new() -> Self {
		SyncIter::default()
	}

	/// The iterator over no posts, with the buffers of `self`, for posts that live for `'b`.
	#[must_use]
	pub fn recycle<'b>(self) -> SyncIter<'b> {
		SyncIter {
			positions: recycle_refs(self.positions),
			synced: recycle_refs(self.synced),
			next_min: None,
			unify_buffer: self.unify_buffer,
			unify_words: self.unify_words,
		}
	}

	/// Forgets the posts, keeping the buffers.
	#[inline]
	pub fn reset(&mut self) {
		self.positions.clear();
		self.synced.clear();
		self.next_min = None;
	}

	/// Adds the posts `post` (of one state, sorted by symbol).
	#[inline]
	pub fn push(&mut self, post: &'a [SymbolPost]) {
		let Some(first) = post.first() else { return };
		match self.next_min {
			Some(min) if !self.positions.is_empty() && min.symbol <= first.symbol => {}
			_ => self.next_min = Some(first),
		}
		self.positions.push(post);
	}

	/// Moves to the next symbol; returns whether there is one.
	pub fn advance(&mut self) -> bool {
		let Some(current) = self.next_min else {
			return false;
		};
		let current_symbol = current.symbol;
		self.synced.clear();
		let mut i = 0;
		while i < self.positions.len() {
			let Some((post, rest)) = self.positions[i].split_first() else {
				self.positions.swap_remove(i);
				continue;
			};
			if post.symbol == current_symbol {
				self.synced.push(post);
				self.positions[i] = rest;
				continue;
			}
			// `next_min` is set: the iterator started at it.
			match self.next_min {
				Some(next_min)
					if next_min.symbol <= post.symbol && next_min.symbol != current_symbol => {}
				_ => self.next_min = Some(post),
			}
			i += 1;
		}
		!self.synced.is_empty()
	}

	/// Whether the iterator is at a symbol.
	#[must_use]
	#[inline]
	pub fn is_synchronized(&self) -> bool {
		!self.synced.is_empty()
	}

	/// The posts of the current symbol, in libmata's order.
	#[must_use]
	#[inline]
	pub fn synced(&self) -> &[&'a SymbolPost] {
		&self.synced
	}

	/// The current symbol.
	///
	/// # Panics
	///
	/// When the iterator is not at a symbol.
	#[must_use]
	#[inline]
	pub fn symbol(&self) -> crate::Symbol {
		self.synced[0].symbol
	}

	/// Advances to the first symbol at least `symbol`; returns whether it is `symbol`.
	pub fn synchronize_with(&mut self, symbol: crate::Symbol) -> bool {
		loop {
			if self.is_synchronized() && self.synced[0].symbol >= symbol {
				break;
			}
			if !self.advance() {
				break;
			}
		}
		self.is_synchronized() && self.synced[0].symbol == symbol
	}

	/// The union of the targets of the current posts, sorted.
	pub fn unify_targets(&mut self) -> Vec<State> {
		unite_targets(
			self.synced.iter().map(|post| post.targets.as_slice()),
			&mut self.unify_words,
			&mut self.unify_buffer,
		)
	}

	/// [`Self::unify_targets`], borrowed from the post when a single one is synchronized.
	pub(crate) fn targets(&mut self) -> Cow<'a, [State]> {
		match self.synced[..] {
			[post] => Cow::Borrowed(post.targets.as_slice()),
			_ => Cow::Owned(self.unify_targets()),
		}
	}
}

/// The sorted union of the sorted `sets`, through a bitmap over their span when it is denser than their sizes, else
/// by sorting; `words` and `buffer` are scratch space.
pub(crate) fn unite_targets<'t, I>(
	sets: I,
	words: &mut Vec<u64>,
	buffer: &mut Vec<State>,
) -> Vec<State>
where
	I: ExactSizeIterator<Item = &'t [State]> + Clone,
{
	match sets.len() {
		0 => Vec::new(),
		1 => sets.clone().next().expect("one set").to_vec(),
		2 => {
			let mut pair = sets.clone();
			merge(
				pair.next().expect("two sets"),
				pair.next().expect("two sets"),
			)
		}
		_ => {
			let (mut num, mut min, mut max) = (0usize, State::MAX, 0);
			for set in sets.clone() {
				if let (Some(&first), Some(&last)) = (set.first(), set.last()) {
					num += set.len();
					min = min.min(first);
					max = max.max(last);
				}
			}
			if num == 0 {
				return Vec::new();
			}
			let first_word = (min / 64) as usize;
			let num_words = (max / 64) as usize - first_word + 1;
			if num_words <= num {
				words.clear();
				words.resize(num_words, 0);
				for set in sets {
					for &target in set {
						words[(target / 64) as usize - first_word] |= 1u64 << (target % 64);
					}
				}
				let unique: u32 = words.iter().map(|word| word.count_ones()).sum();
				let mut result = Vec::with_capacity(unique as usize);
				for (i, &word) in words.iter().enumerate() {
					let base = ((first_word + i) * 64) as State;
					let mut bits = word;
					while bits != 0 {
						result.push(base + bits.trailing_zeros());
						bits &= bits - 1;
					}
				}
				result
			} else {
				buffer.clear();
				for set in sets {
					buffer.extend_from_slice(set);
				}
				buffer.sort_unstable();
				buffer.dedup();
				buffer.clone()
			}
		}
	}
}

/// An empty vector of references reusing the allocation of `buffer`.
#[must_use]
pub fn recycle_refs<'b, T: ?Sized>(mut buffer: Vec<&T>) -> Vec<&'b T> {
	buffer.clear();
	// In-place collection keeps the allocation; the iterator yields nothing.
	buffer.into_iter().map(|_| unreachable!()).collect()
}

/// The union of two sorted sets, appended to `out`.
pub fn merge_into(out: &mut Vec<State>, lhs: &[State], rhs: &[State]) {
	let (mut at_lhs, mut at_rhs) = (0, 0);
	while at_lhs < lhs.len() && at_rhs < rhs.len() {
		let (left, right) = (lhs[at_lhs], rhs[at_rhs]);
		match left.cmp(&right) {
			std::cmp::Ordering::Less => {
				out.push(left);
				at_lhs += 1;
			}
			std::cmp::Ordering::Greater => {
				out.push(right);
				at_rhs += 1;
			}
			std::cmp::Ordering::Equal => {
				out.push(left);
				at_lhs += 1;
				at_rhs += 1;
			}
		}
	}
	out.extend_from_slice(&lhs[at_lhs..]);
	out.extend_from_slice(&rhs[at_rhs..]);
}

/// The union of two sorted sets.
#[must_use]
pub fn merge(lhs: &[State], rhs: &[State]) -> Vec<State> {
	let mut result = Vec::with_capacity(lhs.len() + rhs.len());
	let (mut at_lhs, mut at_rhs) = (0, 0);
	while at_lhs < lhs.len() && at_rhs < rhs.len() {
		let (left, right) = (lhs[at_lhs], rhs[at_rhs]);
		match left.cmp(&right) {
			std::cmp::Ordering::Less => {
				result.push(left);
				at_lhs += 1;
			}
			std::cmp::Ordering::Greater => {
				result.push(right);
				at_rhs += 1;
			}
			std::cmp::Ordering::Equal => {
				result.push(left);
				at_lhs += 1;
				at_rhs += 1;
			}
		}
	}
	result.extend_from_slice(&lhs[at_lhs..]);
	result.extend_from_slice(&rhs[at_rhs..]);
	result
}
