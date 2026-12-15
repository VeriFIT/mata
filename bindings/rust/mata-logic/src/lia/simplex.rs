//! A general simplex over exact rationals in the style of Dutertre and de Moura
//! (CAV 2006). The tableau holds rows `basic = sum a_j * x_j`, every column may
//! have integer bounds that come and go with levels, and Bland's rule makes each
//! search end.
//!
//! An overflow stops an operation halfway and leaves the values broken, so after
//! one the simplex must not be asked again.
//!
//! The tableau computes in i64 while its numbers fit, where the same steps give
//! the same values as in i128. After an overflow in i64 it replays the
//! operations so far in i128 and goes on there.

use itertools::{EitherOrBoth, Itertools};
use num_integer::Integer;
use num_rational::Ratio;
use num_traits::{
	CheckedAdd, CheckedDiv, CheckedMul, CheckedNeg, CheckedSub, One, PrimInt, Signed, Zero,
};
use typed_index_collections::TiVec;

/// The integers of a tableau.
trait Int: PrimInt + Signed + Integer + CheckedNeg + Into<i128> {}

impl<T: PrimInt + Signed + Integer + CheckedNeg + Into<i128>> Int for T {}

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

struct Column<T> {
	lower: Option<T>,
	upper: Option<T>,
	value: Ratio<T>,
	/// The row it is basic in.
	row: Option<usize>,
}

struct Row<T> {
	basic: Col,
	/// Nonbasic columns, ascending, no zero coefficient.
	terms: Vec<(Col, Ratio<T>)>,
}

/// How far the entering column of an optimization step moves.
#[derive(Clone, Copy)]
struct Step<T> {
	length: Ratio<T>,
	stop: Stop<T>,
}

/// The bound that stops the entering column.
#[derive(Clone, Copy)]
enum Stop<T> {
	/// Its own.
	Own,
	/// The one of the basic column of `row`, where the entering column has the
	/// coefficient `b`.
	Row { row: usize, b: Ratio<T> },
}

/// A bound as it was before a level changed it.
enum Undo<T> {
	Lower(Col, Option<T>),
	Upper(Col, Option<T>),
}

/// An operation on the simplex, kept to replay it in i128.
enum Op {
	Column,
	Define(Vec<(Col, i128)>),
	Push,
	Pop,
	Bounds(Col, Option<i128>, Option<i128>),
	Feasible(u64),
	Optimize(Col, bool, u64),
}

/// The simplex, in i64 until an operation overflows there.
pub(crate) struct Simplex {
	tableau: Width,
}

enum Width {
	/// The tableau and the operations that built it.
	Narrow(Tableau<i64>, Vec<Op>),
	Wide(Tableau<i128>),
}

impl Default for Simplex {
	fn default() -> Simplex {
		Simplex {
			tableau: Width::Narrow(Tableau::default(), Vec::new()),
		}
	}
}

impl Simplex {
	pub(crate) fn column(&mut self) -> Col {
		match &mut self.tableau {
			Width::Narrow(tableau, ops) => {
				ops.push(Op::Column);
				tableau.column()
			}
			Width::Wide(tableau) => tableau.column(),
		}
	}

	/// A column defined as `sum a_j * x_j` over columns that are not basic yet,
	/// before any bound is set.
	pub(crate) fn define(&mut self, terms: impl IntoIterator<Item = (Col, i128)>) -> Col {
		let terms: Vec<(Col, i128)> = terms.into_iter().collect();
		let defined = self.run(
			|| Op::Define(terms.clone()),
			|tableau| tableau.define(terms.iter().copied()).map_err(GaveUp::from),
			|tableau| tableau.define(terms.iter().copied()).map_err(GaveUp::from),
		);

		defined.expect("i128 coefficients fit i128")
	}

	/// The value of `col`, within the bounds after a feasible search.
	pub(crate) fn value(&self, col: Col) -> Ratio<i128> {
		match &self.tableau {
			Width::Narrow(tableau, _) => widen(tableau.value(col)),
			Width::Wide(tableau) => tableau.value(col),
		}
	}

	/// Opens a level of bounds.
	pub(crate) fn push(&mut self) {
		match &mut self.tableau {
			Width::Narrow(tableau, ops) => {
				ops.push(Op::Push);
				tableau.push();
			}
			Width::Wide(tableau) => tableau.push(),
		}
	}

	/// Undoes the bounds of the last level.
	pub(crate) fn pop(&mut self) {
		match &mut self.tableau {
			Width::Narrow(tableau, ops) => {
				ops.push(Op::Pop);
				tableau.pop();
			}
			Width::Wide(tableau) => tableau.pop(),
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
		let asserted = self.run(
			|| Op::Bounds(col, low, high),
			|tableau| tableau.assert_bounds(col, low, high).map_err(GaveUp::from),
			|tableau| tableau.assert_bounds(col, low, high).map_err(GaveUp::from),
		);

		asserted.map_err(|_| Overflow)
	}

	/// Whether values within all bounds exist, which it then moves the columns
	/// to. Gives up after `max_pivots` pivots.
	pub(crate) fn is_feasible(&mut self, max_pivots: u64) -> Result<bool, GaveUp> {
		self.run(
			|| Op::Feasible(max_pivots),
			|tableau| tableau.is_feasible(max_pivots),
			|tableau| tableau.is_feasible(max_pivots),
		)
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
		self.run(
			|| Op::Optimize(col, up, max_pivots),
			|tableau| Ok(tableau.optimize(col, up, max_pivots)?.map(widen)),
			|tableau| tableau.optimize(col, up, max_pivots),
		)
	}

	/// The answer of `narrow` in i64, which logs the operation from `op`, or if
	/// that overflows, of `wide` in i128 after the operations so far.
	fn run<R>(
		&mut self,
		op: impl FnOnce() -> Op,
		narrow: impl FnOnce(&mut Tableau<i64>) -> Result<R, GaveUp>,
		wide: impl FnOnce(&mut Tableau<i128>) -> Result<R, GaveUp>,
	) -> Result<R, GaveUp> {
		if let Width::Narrow(tableau, ops) = &mut self.tableau {
			match narrow(tableau) {
				Err(GaveUp::Overflow) => {}
				answer => {
					ops.push(op());
					return answer;
				}
			}

			self.tableau = Width::Wide(Tableau::replayed(ops));
		}

		let Width::Wide(tableau) = &mut self.tableau else {
			unreachable!("widened above");
		};

		wide(tableau)
	}
}

/// `value` in i128.
fn widen(value: Ratio<i64>) -> Ratio<i128> {
	Ratio::new_raw((*value.numer()).into(), (*value.denom()).into())
}

impl<T: Int> Column<T> {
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
	fn room(&self, up: bool) -> Result<Option<Ratio<T>>, Overflow> {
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
struct Tableau<T> {
	columns: TiVec<Col, Column<T>>,
	rows: Vec<Row<T>>,
	trail: Vec<Undo<T>>,
	marks: Vec<usize>,
	/// Whether a bound changed since the last feasible search.
	dirty: bool,
	pivots: u64,
}

impl Tableau<i128> {
	/// The tableau after `ops`, which fit i64 and so give the same in i128.
	fn replayed(ops: &[Op]) -> Tableau<i128> {
		let mut tableau = Tableau::default();

		for op in ops {
			if tableau.apply(op) == Err(GaveUp::Overflow) {
				unreachable!("an operation that fits i64 fits i128");
			}
		}

		tableau
	}
}

impl<T: Int> Tableau<T> {
	/// Applies `op`, its answer dropped.
	fn apply(&mut self, op: &Op) -> Result<(), GaveUp> {
		match *op {
			Op::Column => {
				self.column();
			}
			Op::Define(ref terms) => {
				self.define(terms.iter().copied())?;
			}
			Op::Push => self.push(),
			Op::Pop => self.pop(),
			Op::Bounds(col, low, high) => {
				self.assert_bounds(col, low, high)?;
			}
			Op::Feasible(max_pivots) => {
				self.is_feasible(max_pivots)?;
			}
			Op::Optimize(col, up, max_pivots) => {
				self.optimize(col, up, max_pivots)?;
			}
		}

		Ok(())
	}

	fn column(&mut self) -> Col {
		self.columns.push_and_get_key(Column {
			lower: None,
			upper: None,
			value: Ratio::zero(),
			row: None,
		})
	}

	fn define(&mut self, terms: impl IntoIterator<Item = (Col, i128)>) -> Result<Col, Overflow> {
		let mut terms: Vec<(Col, Ratio<T>)> = terms
			.into_iter()
			.map(|(col, a)| Ok((col, Ratio::from(narrow::<T>(a)?))))
			.collect::<Result<_, Overflow>>()?;

		let basic = self.column();

		terms.sort_unstable_by_key(|&(col, _)| col);
		debug_assert!(
			terms
				.iter()
				.all(|&(col, _)| self.columns[col].row.is_none())
		);

		self.columns[basic].row = Some(self.rows.len());
		self.rows.push(Row { basic, terms });

		Ok(basic)
	}

	fn value(&self, col: Col) -> Ratio<T> {
		self.columns[col].value
	}

	fn push(&mut self) {
		self.marks.push(self.trail.len());
	}

	fn pop(&mut self) {
		let mark = self.marks.pop().expect("an open level");

		for undo in self.trail.drain(mark..).rev() {
			match undo {
				Undo::Lower(col, bound) => self.columns[col].lower = bound,
				Undo::Upper(col, bound) => self.columns[col].upper = bound,
			}
		}
	}

	fn assert_bounds(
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
		let value: T = narrow(value)?;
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
		let value: T = narrow(value)?;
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
	fn update(&mut self, col: Col, value: Ratio<T>) -> Result<(), Overflow> {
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

	fn is_feasible(&mut self, max_pivots: u64) -> Result<bool, GaveUp> {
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

	fn optimize(
		&mut self,
		col: Col,
		up: bool,
		max_pivots: u64,
	) -> Result<Option<Ratio<T>>, GaveUp> {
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
		a: Ratio<T>,
		target: Ratio<T>,
	) -> Result<(), Overflow> {
		self.pivots += 1;

		let basic = self.rows[row].basic;
		let inverse = Ratio::one().checked_div(&a).ok_or(Overflow)?;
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

/// `value` in `T`.
fn narrow<T: Int>(value: i128) -> Result<T, Overflow> {
	T::from(value).ok_or(Overflow)
}

/// `-value`, or `None` if the numerator is the least `T`, as num-rational has
/// no checked negation. Negating keeps the ratio reduced.
fn checked_neg<T: Int>(value: Ratio<T>) -> Option<Ratio<T>> {
	let numer = value.numer().checked_neg()?;
	Some(Ratio::new_raw(numer, *value.denom()))
}

fn coefficient<T: Int>(terms: &[(Col, Ratio<T>)], col: Col) -> Option<Ratio<T>> {
	terms
		.binary_search_by_key(&col, |&(own, _)| own)
		.ok()
		.map(|index| terms[index].1)
}

/// `terms` with `col`, of coefficient `b`, replaced by `b * by`.
fn combine<T: Int>(
	terms: &[(Col, Ratio<T>)],
	col: Col,
	b: Ratio<T>,
	by: &[(Col, Ratio<T>)],
) -> Result<Vec<(Col, Ratio<T>)>, Overflow> {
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
	use rand::rngs::StdRng;
	use rand::seq::IndexedRandom;
	use rand::{RngExt, SeedableRng};

	use super::*;

	#[test]
	fn feasible_and_infeasible() -> Result<(), GaveUp> {
		let mut simplex = Simplex::default();
		let x = simplex.column();
		let y = simplex.column();
		let sum = simplex.define([(x, 1), (y, 1)]);
		let difference = simplex.define([(x, 1), (y, -1)]);

		assert!(simplex.assert_bounds(sum, Some(4), None)?);
		assert!(simplex.assert_bounds(difference, None, Some(0))?);
		assert!(simplex.assert_bounds(x, None, Some(1))?);
		assert!(simplex.is_feasible(100)?);

		simplex.push();
		assert!(simplex.assert_bounds(y, None, Some(2))?);
		assert!(!simplex.is_feasible(100)?);
		simplex.pop();
		assert!(simplex.is_feasible(100)?);

		simplex.push();
		assert!(!simplex.assert_bounds(x, Some(2), None)?);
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

		assert!(simplex.assert_bounds(first, None, Some(7))?);
		assert!(simplex.assert_bounds(second, None, Some(1))?);
		assert!(simplex.assert_bounds(x, Some(0), None)?);
		assert!(simplex.assert_bounds(y, Some(0), None)?);
		assert!(simplex.assert_bounds(y, None, Some(5))?);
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

		assert!(simplex.assert_bounds(x, None, Some(2))?);
		assert!(simplex.is_feasible(100)?);
		assert_eq!(simplex.optimize(scaled, true, 100), Err(GaveUp::Overflow));

		Ok(())
	}

	/// A number below `2^bits` in magnitude.
	fn number(rng: &mut StdRng, bits: u32) -> i128 {
		let magnitude = rng.random_range(0..1_i128 << bits);

		if rng.random_bool(0.5) {
			-magnitude
		} else {
			magnitude
		}
	}

	/// Runs that widen in the middle of a search answer as a tableau in i128.
	#[test]
	fn widening() {
		let mut rng = StdRng::seed_from_u64(1);

		for _ in 0..300 {
			let mut simplex = Simplex::default();
			let mut wide = Tableau::<i128>::default();
			let free: Vec<Col> = (0..4)
				.map(|_| {
					wide.column();
					simplex.column()
				})
				.collect();

			let bits = rng.random_range(4..=34);
			let mut cols = free.clone();

			for _ in 0..3 {
				let terms: Vec<(Col, i128)> = free
					.iter()
					.filter_map(|&col| {
						let a = number(&mut rng, bits);
						(a != 0 && rng.random_bool(0.7)).then_some((col, a))
					})
					.collect();

				cols.push(simplex.define(terms.iter().copied()));
				wide.define(terms).expect("i128 coefficients");
			}

			let mut depth = 0;
			let mut feasible = false;

			for _ in 0..40 {
				let col = *cols.choose(&mut rng).expect("columns");
				let max_pivots = rng.random_range(1..=20);

				match rng.random_range(0..10) {
					0 if depth < 3 => {
						simplex.push();
						wide.push();
						depth += 1;
					}
					1 if depth > 0 => {
						simplex.pop();
						wide.pop();
						depth -= 1;
					}
					2..=5 => {
						let low = rng.random_bool(0.6).then(|| number(&mut rng, bits + 2));
						let high = rng.random_bool(0.6).then(|| number(&mut rng, bits + 2));
						let asserted = simplex.assert_bounds(col, low, high);
						assert_eq!(asserted, wide.assert_bounds(col, low, high));

						if asserted.is_err() {
							break;
						}

						feasible = false;
					}
					6 | 7 => {
						let answer = simplex.is_feasible(max_pivots);
						assert_eq!(answer, wide.is_feasible(max_pivots));

						if answer == Err(GaveUp::Overflow) {
							break;
						}

						feasible = answer == Ok(true);
					}
					_ if feasible => {
						let up = rng.random_bool(0.5);
						let optimum = simplex.optimize(col, up, max_pivots);
						assert_eq!(optimum, wide.optimize(col, up, max_pivots));

						if optimum == Err(GaveUp::Overflow) {
							break;
						}
					}
					_ => {}
				}

				for &col in &cols {
					assert_eq!(simplex.value(col), wide.value(col));
				}
			}
		}
	}
}
