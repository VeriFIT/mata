//! A general simplex over exact rationals in the style of Dutertre and de Moura
//! (CAV 2006). The tableau holds rows `basic = sum a_j * x_j`, every column may
//! have integer bounds that come and go with levels, and Bland's rule makes each
//! search end.
//!
//! An overflow stops an operation halfway and leaves the values broken, so after
//! one the simplex must not be asked again.

use itertools::{EitherOrBoth, Itertools};
use num_rational::Ratio;
use num_traits::{CheckedAdd, CheckedDiv, CheckedMul, CheckedSub, Signed, Zero};
use typed_index_collections::TiVec;

/// A column of the tableau.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Col(u32);

impl From<usize> for Col {
	fn from(index: usize) -> Col {
		Col(u32::try_from(index).expect("fewer than 2^32 columns"))
	}
}

impl From<Col> for usize {
	fn from(col: Col) -> usize {
		col.0 as usize
	}
}

/// An operation outgrew 128 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Overflow;

/// Why a search gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GaveUp {
	Overflow,
	Pivots,
}

impl From<Overflow> for GaveUp {
	fn from(_: Overflow) -> GaveUp {
		GaveUp::Overflow
	}
}

#[derive(Default)]
struct Column {
	lower: Option<i128>,
	upper: Option<i128>,
	value: Ratio<i128>,
	/// The row it is basic in.
	row: Option<usize>,
}

struct Row {
	basic: Col,
	/// Nonbasic columns, ascending, no zero coefficient.
	terms: Vec<(Col, Ratio<i128>)>,
}

/// How far the entering column of an optimization step moves.
#[derive(Clone, Copy)]
struct Step {
	length: Ratio<i128>,
	stop: Stop,
}

/// The bound that stops the entering column.
#[derive(Clone, Copy)]
enum Stop {
	/// Its own.
	Own,
	/// The one of the basic column of `row`, where the entering column has the
	/// coefficient `b`.
	Row { row: usize, b: Ratio<i128> },
}

/// A bound as it was before a level changed it.
enum Undo {
	Lower(Col, Option<i128>),
	Upper(Col, Option<i128>),
}

impl Column {
	/// Whether the column is below its upper bound, above its lower one if not
	/// `up`.
	fn is_movable(&self, up: bool) -> bool {
		if up {
			self.upper
				.is_none_or(|upper| self.value < Ratio::from(upper))
		} else {
			self.lower
				.is_none_or(|lower| self.value > Ratio::from(lower))
		}
	}

	/// How far the column can move up within its bounds, down if not `up`, or
	/// `None` if as far as it likes.
	fn room(&self, up: bool) -> Result<Option<Ratio<i128>>, Overflow> {
		let room = if up {
			self.upper
				.map(|upper| Ratio::from(upper).checked_sub(&self.value))
		} else {
			self.lower
				.map(|lower| self.value.checked_sub(&Ratio::from(lower)))
		};

		room.map(|room| room.ok_or(Overflow)).transpose()
	}
}

/// The tableau, its bounds and their history.
#[derive(Default)]
pub(crate) struct Simplex {
	columns: TiVec<Col, Column>,
	rows: Vec<Row>,
	trail: Vec<Undo>,
	marks: Vec<usize>,
	/// Whether a bound changed since the last feasible search.
	dirty: bool,
	pivots: u64,
}

impl Simplex {
	pub(crate) fn column(&mut self) -> Col {
		self.columns.push_and_get_key(Column::default())
	}

	/// A column defined as `sum a_j * x_j` over columns that are not basic yet,
	/// before any bound is set.
	pub(crate) fn define(&mut self, terms: impl IntoIterator<Item = (Col, i128)>) -> Col {
		let basic = self.column();
		let mut terms: Vec<(Col, Ratio<i128>)> = terms
			.into_iter()
			.map(|(col, a)| (col, Ratio::from(a)))
			.collect();

		terms.sort_unstable_by_key(|&(col, _)| col);
		debug_assert!(
			terms
				.iter()
				.all(|&(col, _)| self.columns[col].row.is_none())
		);

		self.columns[basic].row = Some(self.rows.len());
		self.rows.push(Row { basic, terms });

		basic
	}

	/// The value of `col`, within the bounds after a feasible search.
	pub(crate) fn value(&self, col: Col) -> Ratio<i128> {
		self.columns[col].value
	}

	/// Opens a level of bounds.
	pub(crate) fn push(&mut self) {
		self.marks.push(self.trail.len());
	}

	/// Undoes the bounds of the last level.
	pub(crate) fn pop(&mut self) {
		let mark = self.marks.pop().expect("an open level");

		for undo in self.trail.drain(mark..).rev() {
			match undo {
				Undo::Lower(col, bound) => self.columns[col].lower = bound,
				Undo::Upper(col, bound) => self.columns[col].upper = bound,
			}
		}
	}

	/// Sets `low <= col <= high`, or returns false if that crosses a bound of
	/// `col`.
	pub(crate) fn assert_bounds(
		&mut self,
		col: Col,
		low: Option<i128>,
		high: Option<i128>,
	) -> Result<bool, Overflow> {
		if let Some(low) = low
			&& !self.assert_lower(col, low)?
		{
			return Ok(false);
		}

		if let Some(high) = high
			&& !self.assert_upper(col, high)?
		{
			return Ok(false);
		}

		Ok(true)
	}

	/// Sets `col <= value`, or returns false if the lower bound of `col` is above
	/// `value`.
	fn assert_upper(&mut self, col: Col, value: i128) -> Result<bool, Overflow> {
		let column = &self.columns[col];
		if column.upper.is_some_and(|upper| upper <= value) {
			return Ok(true);
		}

		if column.lower.is_some_and(|lower| lower > value) {
			return Ok(false);
		}

		self.trail.push(Undo::Upper(col, column.upper));
		self.columns[col].upper = Some(value);
		self.dirty = true;

		let value = Ratio::from(value);
		if self.columns[col].row.is_none() && self.columns[col].value > value {
			self.update(col, value)?;
		}

		Ok(true)
	}

	/// Sets `col >= value`, or returns false if the upper bound of `col` is below
	/// `value`.
	fn assert_lower(&mut self, col: Col, value: i128) -> Result<bool, Overflow> {
		let column = &self.columns[col];
		if column.lower.is_some_and(|lower| lower >= value) {
			return Ok(true);
		}

		if column.upper.is_some_and(|upper| upper < value) {
			return Ok(false);
		}

		self.trail.push(Undo::Lower(col, column.lower));
		self.columns[col].lower = Some(value);
		self.dirty = true;

		let value = Ratio::from(value);
		if self.columns[col].row.is_none() && self.columns[col].value < value {
			self.update(col, value)?;
		}

		Ok(true)
	}

	/// Moves the nonbasic `col` to `value`, and the basic columns with it.
	fn update(&mut self, col: Col, value: Ratio<i128>) -> Result<(), Overflow> {
		let delta = value
			.checked_sub(&self.columns[col].value)
			.ok_or(Overflow)?;

		for row in &self.rows {
			if let Some(a) = coefficient(&row.terms, col) {
				let basic = &mut self.columns[row.basic];
				basic.value = a
					.checked_mul(&delta)
					.and_then(|step| basic.value.checked_add(&step))
					.ok_or(Overflow)?;
			}
		}

		self.columns[col].value = value;

		Ok(())
	}

	/// Whether values within all bounds exist, which it then moves the columns
	/// to. Gives up after `max_pivots` pivots.
	pub(crate) fn is_feasible(&mut self, max_pivots: u64) -> Result<bool, GaveUp> {
		if !self.dirty {
			return Ok(true);
		}

		let limit = self.pivots + max_pivots;

		loop {
			if self.pivots >= limit {
				return Err(GaveUp::Pivots);
			}

			let violated = self.columns.iter().find_map(|column| {
				let row = column.row?;

				if let Some(lower) = column.lower
					&& column.value < Ratio::from(lower)
				{
					Some((row, true, lower))
				} else if let Some(upper) = column.upper
					&& column.value > Ratio::from(upper)
				{
					Some((row, false, upper))
				} else {
					None
				}
			});

			let Some((row, increase, target)) = violated else {
				self.dirty = false;
				return Ok(true);
			};

			// Bland's rule, the entering column of the smallest index.
			let entering = self.rows[row]
				.terms
				.iter()
				.find(|&&(col, a)| self.columns[col].is_movable(a.is_positive() == increase));

			// The other columns of the row hold the basic one back.
			let Some(&(entering, a)) = entering else {
				return Ok(false);
			};

			self.pivot_and_update(row, entering, a, Ratio::from(target))?;
		}
	}

	/// The largest value of `col` (the least if not `up`) within the bounds,
	/// starting from values within them, or `None` if it is unbounded. Gives up
	/// after `max_pivots` pivots. The values then reach it.
	pub(crate) fn optimize(
		&mut self,
		col: Col,
		up: bool,
		max_pivots: u64,
	) -> Result<Option<Ratio<i128>>, GaveUp> {
		let limit = self.pivots + max_pivots;

		loop {
			if self.pivots >= limit {
				return Err(GaveUp::Pivots);
			}

			// Bland's rule, the nonbasic column of the smallest index whose move
			// takes the objective up.
			let entering = match self.columns[col].row {
				Some(row) => self.rows[row].terms.iter().find_map(|&(term, a)| {
					let increase = a.is_positive() == up;

					self.columns[term]
						.is_movable(increase)
						.then_some((term, increase))
				}),
				None => self.columns[col].is_movable(up).then_some((col, up)),
			};

			let Some((entering, increase)) = entering else {
				return Ok(Some(self.columns[col].value));
			};

			// The entering column moves as far as every bound allows, the row
			// that stops it first with ties to the smallest basic column.
			let mut best = self.columns[entering].room(increase)?.map(|length| Step {
				length,
				stop: Stop::Own,
			});

			for (index, row) in self.rows.iter().enumerate() {
				let Some(b) = coefficient(&row.terms, entering) else {
					continue;
				};

				let basic = &self.columns[row.basic];
				let Some(room) = basic.room(b.is_positive() == increase)? else {
					continue;
				};

				let rate = if b.is_positive() {
					b
				} else {
					checked_neg(b).ok_or(Overflow)?
				};

				let length = room.checked_div(&rate).ok_or(Overflow)?;
				let better = best.is_none_or(|least| {
					let smaller = matches!(
						least.stop,
						Stop::Row { row: other, .. } if row.basic < self.rows[other].basic
					);

					length < least.length || (length == least.length && smaller)
				});

				if better {
					best = Some(Step {
						length,
						stop: Stop::Row { row: index, b },
					});
				}
			}

			let Some(step) = best else {
				return Ok(None);
			};

			match step.stop {
				Stop::Own => {
					let value = self.columns[entering].value;

					let moved = if increase {
						value.checked_add(&step.length)
					} else {
						value.checked_sub(&step.length)
					};

					self.update(entering, moved.ok_or(Overflow)?)?;
				}
				Stop::Row { row, b } => {
					let basic = self.rows[row].basic;

					let target = if b.is_positive() == increase {
						self.columns[basic].upper
					} else {
						self.columns[basic].lower
					};

					let target = target.expect("a limiting bound");
					self.pivot_and_update(row, entering, b, Ratio::from(target))?;
				}
			}
		}
	}

	/// Sets the basic column of `row` to `target` through `entering`, of
	/// coefficient `a` there, then makes `entering` basic in its place.
	fn pivot_and_update(
		&mut self,
		row: usize,
		entering: Col,
		a: Ratio<i128>,
		target: Ratio<i128>,
	) -> Result<(), Overflow> {
		self.pivots += 1;

		let basic = self.rows[row].basic;
		let inverse = Ratio::ONE.checked_div(&a).ok_or(Overflow)?;
		let theta = target
			.checked_sub(&self.columns[basic].value)
			.and_then(|delta| delta.checked_mul(&inverse))
			.ok_or(Overflow)?;

		self.columns[basic].value = target;
		self.columns[entering].value = self.columns[entering]
			.value
			.checked_add(&theta)
			.ok_or(Overflow)?;

		// entering = (basic - sum of the others) / a
		let negated = checked_neg(inverse).ok_or(Overflow)?;
		let mut terms = Vec::with_capacity(self.rows[row].terms.len());

		for &(col, c) in &self.rows[row].terms {
			if col != entering {
				terms.push((col, c.checked_mul(&negated).ok_or(Overflow)?));
			}
		}

		let place = terms.partition_point(|&(col, _)| col < basic);
		terms.insert(place, (basic, inverse));

		// Each other row moves its basic column with `entering` and reads the
		// pivot row in its place.
		for (index, other) in self.rows.iter_mut().enumerate() {
			if index == row {
				continue;
			}

			let Some(b) = coefficient(&other.terms, entering) else {
				continue;
			};

			let moved = &mut self.columns[other.basic];
			moved.value = b
				.checked_mul(&theta)
				.and_then(|step| moved.value.checked_add(&step))
				.ok_or(Overflow)?;

			other.terms = combine(&other.terms, entering, b, &terms)?;
		}

		self.rows[row] = Row {
			basic: entering,
			terms,
		};

		self.columns[basic].row = None;
		self.columns[entering].row = Some(row);

		Ok(())
	}
}

/// `-value`, or `None` if the numerator is the least `i128`, as num-rational
/// has no checked negation. Negating keeps the ratio reduced.
fn checked_neg(value: Ratio<i128>) -> Option<Ratio<i128>> {
	let numer = value.numer().checked_neg()?;
	Some(Ratio::new_raw(numer, *value.denom()))
}

fn coefficient(terms: &[(Col, Ratio<i128>)], col: Col) -> Option<Ratio<i128>> {
	terms
		.binary_search_by_key(&col, |&(own, _)| own)
		.ok()
		.map(|index| terms[index].1)
}

/// `terms` with `col`, of coefficient `b`, replaced by `b * by`.
fn combine(
	terms: &[(Col, Ratio<i128>)],
	col: Col,
	b: Ratio<i128>,
	by: &[(Col, Ratio<i128>)],
) -> Result<Vec<(Col, Ratio<i128>)>, Overflow> {
	let mut merged = Vec::with_capacity(terms.len() + by.len());
	let others = terms.iter().filter(|&&(own, _)| own != col);

	for pair in others.merge_join_by(by, |left, right| left.0.cmp(&right.0)) {
		let term = match pair {
			EitherOrBoth::Left(&term) => term,
			EitherOrBoth::Right(&(own, c)) => (own, b.checked_mul(&c).ok_or(Overflow)?),
			EitherOrBoth::Both(&(own, c), &(_, d)) => {
				let sum = b.checked_mul(&d).and_then(|bd| c.checked_add(&bd));
				(own, sum.ok_or(Overflow)?)
			}
		};

		if !term.1.is_zero() {
			merged.push(term);
		}
	}

	Ok(merged)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn feasible_and_infeasible() -> Result<(), GaveUp> {
		let mut simplex = Simplex::default();
		let x = simplex.column();
		let y = simplex.column();
		let sum = simplex.define([(x, 1), (y, 1)]);
		let difference = simplex.define([(x, 1), (y, -1)]);

		assert!(simplex.assert_lower(sum, 4)?);
		assert!(simplex.assert_upper(difference, 0)?);
		assert!(simplex.assert_upper(x, 1)?);
		assert!(simplex.is_feasible(100)?);

		simplex.push();
		assert!(simplex.assert_upper(y, 2)?);
		assert!(!simplex.is_feasible(100)?);
		simplex.pop();
		assert!(simplex.is_feasible(100)?);

		simplex.push();
		assert!(!simplex.assert_lower(x, 2)?);
		simplex.pop();

		assert_eq!(simplex.optimize(y, false, 100)?, Some(Ratio::from(3)));
		assert_eq!(simplex.optimize(y, true, 100)?, None);
		assert_eq!(simplex.optimize(difference, false, 100)?, None);

		Ok(())
	}

	#[test]
	fn optimum() -> Result<(), GaveUp> {
		let mut simplex = Simplex::default();
		let x = simplex.column();
		let y = simplex.column();
		let first = simplex.define([(x, 2), (y, 1)]);
		let second = simplex.define([(x, 1), (y, -1)]);
		let sum = simplex.define([(x, 1), (y, 1)]);

		assert!(simplex.assert_upper(first, 7)?);
		assert!(simplex.assert_upper(second, 1)?);
		assert!(simplex.assert_lower(x, 0)?);
		assert!(simplex.assert_lower(y, 0)?);
		assert!(simplex.assert_upper(y, 5)?);
		assert!(simplex.is_feasible(100)?);

		assert_eq!(simplex.optimize(y, true, 100)?, Some(Ratio::from(5)));

		let eight_thirds = Ratio::new(8, 3);
		assert_eq!(simplex.optimize(x, true, 100)?, Some(eight_thirds));
		assert_eq!(simplex.optimize(sum, true, 100)?, Some(Ratio::from(6)));
		assert_eq!(simplex.optimize(second, false, 100)?, Some(Ratio::from(-5)));

		Ok(())
	}

	#[test]
	fn overflow() -> Result<(), GaveUp> {
		let mut simplex = Simplex::default();
		let x = simplex.column();
		let scaled = simplex.define([(x, i128::MAX)]);

		assert!(simplex.assert_upper(x, 2)?);
		assert!(simplex.is_feasible(100)?);
		assert_eq!(simplex.optimize(scaled, true, 100), Err(GaveUp::Overflow));

		Ok(())
	}
}
