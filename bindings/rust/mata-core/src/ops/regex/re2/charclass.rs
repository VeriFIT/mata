//! RE2's `CharClassBuilder` and `CharClass` (`re2/regexp.cc`): a set of runes as sorted, disjoint and
//! non-adjacent ranges, with bitmaps of the ASCII letters it contains.

use super::{RUNE_MAX, Rune};

const ALPHA_MASK: u32 = (1 << 26) - 1;

/// A set of runes; RE2's builder and its finished class share the representation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CharClass {
	ranges: Vec<(Rune, Rune)>,
	nrunes: i32,
	upper: u32,
	lower: u32,
}

impl CharClass {
	pub(super) fn ranges(&self) -> &[(Rune, Rune)] {
		&self.ranges
	}

	/// The number of runes.
	pub(super) fn size(&self) -> i32 {
		self.nrunes
	}

	pub(super) fn is_empty(&self) -> bool {
		self.ranges.is_empty()
	}

	pub(super) fn is_full(&self) -> bool {
		self.nrunes == RUNE_MAX + 1
	}

	/// Whether the class behaves the same on A-Z as on a-z.
	pub(super) fn folds_ascii(&self) -> bool {
		((self.upper ^ self.lower) & ALPHA_MASK) == 0
	}

	/// The index of the range containing `r`.
	fn find(&self, r: Rune) -> Option<usize> {
		let index = self.ranges.partition_point(|&(_, hi)| hi < r);
		(index < self.ranges.len() && self.ranges[index].0 <= r).then_some(index)
	}

	pub(super) fn contains(&self, r: Rune) -> bool {
		self.find(r).is_some()
	}

	/// Adds `lo-hi`; returns whether the class got bigger.
	pub(super) fn add_range(&mut self, lo: Rune, hi: Rune) -> bool {
		if hi < lo {
			return false;
		}
		if lo <= Rune::from(b'z') && hi >= Rune::from(b'A') {
			let lo1 = lo.max(Rune::from(b'A'));
			let hi1 = hi.min(Rune::from(b'Z'));
			if lo1 <= hi1 {
				self.upper |= ((1u32 << (hi1 - lo1 + 1)) - 1) << (lo1 - Rune::from(b'A'));
			}
			let lo1 = lo.max(Rune::from(b'a'));
			let hi1 = hi.min(Rune::from(b'z'));
			if lo1 <= hi1 {
				self.lower |= ((1u32 << (hi1 - lo1 + 1)) - 1) << (lo1 - Rune::from(b'a'));
			}
		}
		if let Some(index) = self.find(lo)
			&& hi <= self.ranges[index].1
		{
			return false;
		}
		// The ranges overlapping or abutting lo-hi merge with it.
		let first = self
			.ranges
			.partition_point(|&(_, range_hi)| range_hi < lo - 1);
		let mut last = first;
		let (mut new_lo, mut new_hi) = (lo, hi);
		while last < self.ranges.len() && self.ranges[last].0 <= hi.saturating_add(1) {
			let (range_lo, range_hi) = self.ranges[last];
			self.nrunes -= range_hi - range_lo + 1;
			new_lo = new_lo.min(range_lo);
			new_hi = new_hi.max(range_hi);
			last += 1;
		}
		self.nrunes += new_hi - new_lo + 1;
		self.ranges.splice(first..last, [(new_lo, new_hi)]);
		true
	}

	pub(super) fn add_char_class(&mut self, other: &CharClass) {
		for &(lo, hi) in &other.ranges {
			self.add_range(lo, hi);
		}
	}

	pub(super) fn remove_above(&mut self, r: Rune) {
		if r >= RUNE_MAX {
			return;
		}
		if r < Rune::from(b'z') {
			if r < Rune::from(b'a') {
				self.lower = 0;
			} else {
				self.lower &= ALPHA_MASK >> (Rune::from(b'z') - r);
			}
		}
		if r < Rune::from(b'Z') {
			if r < Rune::from(b'A') {
				self.upper = 0;
			} else {
				self.upper &= ALPHA_MASK >> (Rune::from(b'Z') - r);
			}
		}
		while let Some(&(lo, hi)) = self.ranges.last() {
			if hi <= r {
				break;
			}
			self.ranges.pop();
			self.nrunes -= hi - lo + 1;
			if lo <= r {
				self.ranges.push((lo, r));
				self.nrunes += r - lo + 1;
			}
		}
	}

	pub(super) fn negate(&mut self) {
		let mut negated = Vec::with_capacity(self.ranges.len() + 1);
		let mut next_lo = 0;
		for &(lo, hi) in &self.ranges {
			// The ranges are neither adjacent nor overlapping, so only the first one can leave no gap.
			if lo > next_lo {
				negated.push((next_lo, lo - 1));
			}
			next_lo = hi + 1;
		}
		if next_lo <= RUNE_MAX {
			negated.push((next_lo, RUNE_MAX));
		}
		self.ranges = negated;
		self.upper = ALPHA_MASK & !self.upper;
		self.lower = ALPHA_MASK & !self.lower;
		self.nrunes = RUNE_MAX + 1 - self.nrunes;
	}
}
