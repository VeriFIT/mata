//! Linear terms over integer variables, with checked arithmetic.

use std::collections::BTreeMap;
use std::iter::Sum;
use std::ops::{Add, Mul, Neg, Sub};

use crate::Var;

/// The sum of `a_i * x_i` plus a constant, with no zero coefficient.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Linear {
	pub(crate) terms: BTreeMap<Var, i128>,
	pub(crate) constant: i128,
}

impl From<Var> for Linear {
	fn from(var: Var) -> Linear {
		Linear {
			terms: BTreeMap::from([(var, 1)]),
			constant: 0,
		}
	}
}

impl From<i128> for Linear {
	fn from(constant: i128) -> Linear {
		Linear {
			terms: BTreeMap::new(),
			constant,
		}
	}
}

impl Linear {
	/// `self + other`, or `None` on overflow.
	pub(crate) fn checked_add(self, other: &Linear) -> Option<Linear> {
		self.checked_add_scaled(other, 1)
	}

	/// `self + factor * other`, or `None` on overflow.
	pub(crate) fn checked_add_scaled(self, other: &Linear, factor: i128) -> Option<Linear> {
		self.combined(other, |own, a| own.checked_add(factor.checked_mul(a)?))
	}

	/// `self - other`, or `None` on overflow.
	pub(crate) fn checked_sub(self, other: &Linear) -> Option<Linear> {
		self.combined(other, i128::checked_sub)
	}

	/// `self` with each coefficient and the constant combined with those of
	/// `other` by `op`, or `None` on overflow.
	fn combined(
		mut self,
		other: &Linear,
		op: impl Fn(i128, i128) -> Option<i128>,
	) -> Option<Linear> {
		for (&var, &a) in &other.terms {
			let own = self.terms.entry(var).or_default();
			*own = op(*own, a)?;
		}

		self.terms.retain(|_, a| *a != 0);
		self.constant = op(self.constant, other.constant)?;

		Some(self)
	}

	/// `factor * self`, or `None` on overflow.
	pub(crate) fn checked_mul(mut self, factor: i128) -> Option<Linear> {
		for a in self.terms.values_mut() {
			*a = a.checked_mul(factor)?;
		}

		self.terms.retain(|_, a| *a != 0);
		self.constant = self.constant.checked_mul(factor)?;

		Some(self)
	}

	/// The value of the term where `value` gives each variable its value, or
	/// `None` if a variable has none or the sum overflows.
	pub(crate) fn value(&self, value: impl Fn(Var) -> Option<i128>) -> Option<i128> {
		self.terms
			.iter()
			.try_fold(self.constant, |sum, (&var, &a)| {
				sum.checked_add(a.checked_mul(value(var)?)?)
			})
	}
}

/// An integer variable of a [`Lia`](super::Lia).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntVar(pub(crate) Var);

impl From<IntVar> for Var {
	fn from(var: IntVar) -> Var {
		var.0
	}
}

/// A linear term over integer variables, the sum of `a_i * x_i` and a constant,
/// built with `+`, `-` and `*` by a constant on either side, or with `sum` over
/// terms, variables or constants.
///
/// The coefficients are exact. A term whose arithmetic leaves 128 bits is
/// overflowed, and comparing it is a
/// [`NumberTooLarge`](crate::Error::NumberTooLarge) error.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct IntTerm(pub(crate) Option<Linear>);

impl From<IntVar> for IntTerm {
	fn from(var: IntVar) -> IntTerm {
		IntTerm(Some(Linear::from(var.0)))
	}
}

impl From<i128> for IntTerm {
	fn from(constant: i128) -> IntTerm {
		IntTerm(Some(Linear::from(constant)))
	}
}

impl From<i64> for IntTerm {
	fn from(constant: i64) -> IntTerm {
		IntTerm::from(i128::from(constant))
	}
}

impl From<i32> for IntTerm {
	fn from(constant: i32) -> IntTerm {
		IntTerm::from(i128::from(constant))
	}
}

impl<T: Into<IntTerm>> Add<T> for IntTerm {
	type Output = IntTerm;

	fn add(self, rhs: T) -> IntTerm {
		let rhs: IntTerm = rhs.into();
		let sum = self
			.0
			.zip(rhs.0)
			.and_then(|(lhs, rhs)| lhs.checked_add(&rhs));

		IntTerm(sum)
	}
}

impl<T: Into<IntTerm>> Sum<T> for IntTerm {
	fn sum<I: Iterator<Item = T>>(terms: I) -> IntTerm {
		terms.fold(IntTerm::from(0), |sum, term| sum + term)
	}
}

impl<T: Into<IntTerm>> Sub<T> for IntTerm {
	type Output = IntTerm;

	fn sub(self, rhs: T) -> IntTerm {
		let rhs: IntTerm = rhs.into();
		let difference = self
			.0
			.zip(rhs.0)
			.and_then(|(lhs, rhs)| lhs.checked_sub(&rhs));

		IntTerm(difference)
	}
}

impl Neg for IntTerm {
	type Output = IntTerm;

	fn neg(self) -> IntTerm {
		self * -1
	}
}

impl Mul<i128> for IntTerm {
	type Output = IntTerm;

	fn mul(self, factor: i128) -> IntTerm {
		IntTerm(self.0.and_then(|linear| linear.checked_mul(factor)))
	}
}

impl<T: Into<IntTerm>> Add<T> for IntVar {
	type Output = IntTerm;

	fn add(self, rhs: T) -> IntTerm {
		IntTerm::from(self) + rhs
	}
}

impl<T: Into<IntTerm>> Sub<T> for IntVar {
	type Output = IntTerm;

	fn sub(self, rhs: T) -> IntTerm {
		IntTerm::from(self) - rhs
	}
}

impl Neg for IntVar {
	type Output = IntTerm;

	fn neg(self) -> IntTerm {
		-IntTerm::from(self)
	}
}

impl Mul<i128> for IntVar {
	type Output = IntTerm;

	fn mul(self, factor: i128) -> IntTerm {
		IntTerm::from(self) * factor
	}
}

impl Mul<IntTerm> for i128 {
	type Output = IntTerm;

	fn mul(self, term: IntTerm) -> IntTerm {
		term * self
	}
}

impl Mul<IntVar> for i128 {
	type Output = IntTerm;

	fn mul(self, var: IntVar) -> IntTerm {
		var * self
	}
}

impl Add<IntTerm> for i128 {
	type Output = IntTerm;

	fn add(self, term: IntTerm) -> IntTerm {
		term + self
	}
}

impl Add<IntVar> for i128 {
	type Output = IntTerm;

	fn add(self, var: IntVar) -> IntTerm {
		var + self
	}
}

impl Sub<IntTerm> for i128 {
	type Output = IntTerm;

	fn sub(self, term: IntTerm) -> IntTerm {
		IntTerm::from(self) - term
	}
}

impl Sub<IntVar> for i128 {
	type Output = IntTerm;

	fn sub(self, var: IntVar) -> IntTerm {
		IntTerm::from(self) - var
	}
}
