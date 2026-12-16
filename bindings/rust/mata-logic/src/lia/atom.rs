//! Atoms `a_1*x_1 + ... + a_k*x_k REL c` as automata over the two's complement
//! columns of their variables, least significant bit first. A column weighs
//! `s`, the sum of the `a_i` whose bit is 1, or `-s` as the sign column, the
//! last one.
//!
//! - `Rest(q)` holds the value `q` that the unread bits must give, at first `c`.
//!   - `=` goes to `Rest((q - s) / 2)` if `q - s` is even, and accepts at the
//!     sign column if `q + s = 0`.
//!   - `!=` goes as `=`, or to `Violated` if `q - s` is odd, and accepts at the
//!     sign column if `q + s != 0`.
//!   - `<=` goes to `Rest(floor((q - s) / 2))`, and accepts at the sign column
//!     if `q + s >= 0`.
//! - `Residue(r, m)` of a congruence, at first `r = c`, goes to `r - s` halved
//!   modulo m, which halves an even m and dies on an odd `r - s` with an even
//!   m, and accepts at the sign column if `r + s = 0 (mod m)`. An incongruence
//!   goes to `Violated` where the congruence dies, and accepts at the sign
//!   column where the congruence does not.
//! - `Violated` means the atom holds. It reads any column and accepts at the
//!   sign column.
//! - `Done` is the only final state, reached after the sign column.
//!
//! A windowed atom has an interval of each variable that holds wherever the
//! atom is read, and accepts exactly the encodings of its solutions within
//! them. After k columns the unread bits of `x_i` give `x_i >> k`, in its
//! interval shifted right by k, so the sum that a carry q is compared with
//! lies in a known set S. `Windowed(k, q)` steps as `Rest(q)`, and each carry
//! after the column goes through its class at level `k + 1`.
//!
//! - Ends. `<=` holds for every value in S if `q >= max S` and fails if
//!   `q < min S`. `=` fails outside `[min S, max S]`, where `!=` holds.
//! - Lattice. The terms with an infinite end, and then the finite ones with
//!   the largest absolute coefficients, have a gcd g. If g >= 3 and the other
//!   coefficients, taken modulo g closest to 0, span `[wmin, wmax]` with
//!   `wmax - wmin < g - 1`, S lies in `g*Z + [wmin, wmax]`. With
//!   `q - wmin = g*Q + rho`, `<=` keeps `g*Q + wmax` for q if
//!   `rho >= wmax - wmin`, as no value in S lies between them, and `=` fails if
//!   `rho > wmax - wmin`. The least carry over the choices of g whose absolute
//!   value is at most `2^126` stays.
//! - The level stops one past the bits of the largest finite end, from where
//!   the shifted intervals stay the same.
//! - Bits. Where both ends of an interval shifted right by k agree, every
//!   value in it has the same bit k, and `Windowed(k, q)` reads only that bit
//!   on its tape.

use std::array;
use std::cmp::Reverse;
use std::ops::Mul;

use mata_lazy::{Automaton, Symbol};
use num_bigint::BigInt;
use num_integer::{Integer, gcd};
use num_traits::{Euclid, PrimInt, Signed, Zero};
use rustc_hash::FxHashMap;

use super::holds::Holds;
use super::linear::Linear;
use crate::{ONE, Var, ZERO};

/// Bounds the numbers of an atom and the carries of its window, so that
/// `q + s` and `q - s` never overflow.
const BOUND: u128 = 1 << 126;

/// The most variables of an atom. Its automaton reads `2^vars` columns per state,
/// and the logic copies it whole, outside the limits of a query.
pub(crate) const MAX_ATOM_VARS: usize = 16;

/// The least sum of the absolute coefficients of an atom that a query builds
/// with a window, about the number of carries that its automaton keeps.
const MIN_WINDOW_WEIGHT: i128 = 1024;

/// How an atom compares the sum of `a_i * x_i` with its constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Relation {
	Eq,
	Ne,
	Le,
	Cong(Modulus),
	Incong(Modulus),
}

/// A modulus of a congruence, at least 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Modulus(i128);

impl Modulus {
	/// `m`, if it is at least 2.
	pub(crate) fn new(m: i128) -> Option<Modulus> {
		(m >= 2).then_some(Modulus(m))
	}

	pub(crate) fn get(self) -> i128 {
		self.0
	}
}

/// `sum a_i * x_i REL constant` in normal form, with
///
/// - the variables ascending, no zero coefficient, all divided by their gcd,
/// - a positive first coefficient for `=` and `!=`,
/// - the coefficients and the constant of a congruence in `0..m`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Atom {
	relation: Relation,
	terms: Box<[Term]>,
	constant: i128,
	/// The intervals of the variables, in the order of the terms, that hold
	/// wherever the atom is read. Its automaton is exact only within them.
	window: Option<Box<[Interval]>>,
}

/// The integers from `low` to `high`, with `None` for an infinite end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Interval {
	pub(crate) low: Option<i128>,
	pub(crate) high: Option<i128>,
}

/// What a window tells of every carry after some columns.
struct Lattices {
	/// The columns read, at most the top level of the window.
	level: u8,
	/// The interval of the sum that a carry is compared with.
	sum: Interval,
	/// Each `g*Z + [wmin, wmax]` that holds that sum, in the order of the
	/// [module](self).
	splits: Vec<Lattice>,
}

/// The lattice `g*Z + [wmin, wmax]`, with `wmax - wmin < g - 1`.
struct Lattice {
	g: i128,
	wmin: i128,
	wmax: i128,
}

/// What a window makes of a carry.
enum Class {
	/// The `<=` holds for every value in the window.
	True,
	/// The `=` or `<=` fails for every value in the window.
	False,
	/// The least carry that no value in the window tells from the given one.
	Carry(i128),
}

/// One `a_i * x_i` of an atom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Term {
	var: Var,
	coefficient: i128,
}

/// An atom after normalization, or the constant it turned out to be.
#[derive(Debug)]
pub(crate) enum Normal {
	Const(bool),
	Atom(Atom),
}

/// A state of an atom's automaton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum State {
	Rest(i128),
	/// A carry of a windowed atom after `level` columns.
	Windowed {
		level: u8,
		rest: i128,
	},
	Residue {
		residue: i128,
		modulus: i128,
	},
	Violated,
	Done,
}

/// The moves of a state on one column.
struct Step {
	/// The state after the column, if the word can go on.
	next: Option<State>,
	/// Whether the column can be the sign column, the last one.
	last: bool,
}

impl Atom {
	/// `linear relation 0`, normalized, or `None` if its numbers reach `2^126`.
	pub(crate) fn normalize(linear: &Linear, relation: Relation) -> Option<Normal> {
		let modulus = match relation {
			Relation::Cong(m) | Relation::Incong(m) => Some(m.get()),
			Relation::Eq | Relation::Ne | Relation::Le => None,
		};

		let terms: Vec<Term> = linear
			.terms
			.iter()
			.map(|(&var, &a)| Term {
				var,
				coefficient: modulus.map_or(a, |m| a.rem_euclid(m)),
			})
			.filter(|term| term.coefficient != 0)
			.collect();

		// `0 REL -c` is `c REL 0`, which needs no negation.
		if terms.is_empty() {
			let holds = is_satisfied(relation, linear.constant, 0)
				.known()
				.expect("an i128 modulus");

			return Some(Normal::Const(holds));
		}

		let negated = linear.constant.checked_neg()?;
		let constant = modulus.map_or(negated, |m| negated.rem_euclid(m));

		let sum = terms
			.iter()
			.map(|term| term.coefficient.unsigned_abs())
			.try_fold(0_u128, u128::checked_add)?;

		let is_large = |value: i128| value.unsigned_abs() >= BOUND;
		if sum >= BOUND || is_large(constant) || modulus.is_some_and(is_large) {
			return None;
		}

		let g = terms
			.iter()
			.map(|term| term.coefficient)
			.fold(modulus.unwrap_or(0), gcd);

		let divisible = constant % g == 0;
		let reduced =
			|m: Modulus| Modulus::new(m.get() / g).expect("g divides a coefficient in 1..m");

		let relation = match relation {
			Relation::Cong(_) | Relation::Incong(_) if !divisible => {
				return Some(Normal::Const(matches!(relation, Relation::Incong(_))));
			}
			Relation::Cong(m) => Relation::Cong(reduced(m)),
			Relation::Incong(m) => Relation::Incong(reduced(m)),
			Relation::Eq | Relation::Ne if !divisible => {
				return Some(Normal::Const(relation == Relation::Ne));
			}
			Relation::Eq | Relation::Ne | Relation::Le => relation,
		};

		let constant = if relation == Relation::Le {
			constant.div_euclid(g)
		} else {
			constant / g
		};

		let flip = matches!(relation, Relation::Eq | Relation::Ne) && terms[0].coefficient < 0;
		let sign = if flip { -1 } else { 1 };
		let terms = terms
			.into_iter()
			.map(|term| Term {
				coefficient: sign * term.coefficient / g,
				..term
			})
			.collect();

		let atom = Atom {
			relation,
			terms,
			constant: sign * constant,
			window: None,
		};

		Some(Normal::Atom(atom))
	}

	/// The atom that holds exactly where this one does not.
	pub(crate) fn negate(&self) -> Atom {
		let relation = match self.relation {
			Relation::Eq => Relation::Ne,
			Relation::Ne => Relation::Eq,
			Relation::Cong(m) => Relation::Incong(m),
			Relation::Incong(m) => Relation::Cong(m),
			// `a*x > c` is `-a*x <= -c - 1`, and `-c - 1 = !c` cannot overflow.
			Relation::Le => {
				return Atom {
					relation: Relation::Le,
					terms: self
						.terms
						.iter()
						.map(|term| Term {
							coefficient: -term.coefficient,
							..*term
						})
						.collect(),
					constant: !self.constant,
					window: self.window.clone(),
				};
			}
		};

		Atom {
			relation,
			..self.clone()
		}
	}

	/// The variables, ascending.
	pub(crate) fn vars(&self) -> impl ExactSizeIterator<Item = Var> {
		self.terms.iter().map(|term| term.var)
	}

	/// The variables with their coefficients, ascending.
	pub(crate) fn terms(&self) -> impl ExactSizeIterator<Item = (Var, i128)> + Clone {
		self.terms.iter().map(|term| (term.var, term.coefficient))
	}

	/// The coefficient of `var`, 0 if the atom does not read it.
	pub(crate) fn coefficient(&self, var: Var) -> i128 {
		self.terms
			.binary_search_by_key(&var, |term| term.var)
			.map_or(0, |index| self.terms[index].coefficient)
	}

	pub(crate) fn relation(&self) -> Relation {
		self.relation
	}

	/// The constant that the sum is compared with.
	pub(crate) fn constant(&self) -> i128 {
		self.constant
	}

	/// The atom as `linear relation 0`.
	pub(crate) fn linear(&self) -> Linear {
		Linear {
			terms: self.terms().collect(),
			constant: -self.constant,
		}
	}

	/// The atom as `linear relation 0` without the term of `var`.
	pub(crate) fn rest(&self, var: Var) -> Linear {
		Linear {
			terms: self.terms().filter(|&(other, _)| other != var).collect(),
			constant: -self.constant,
		}
	}

	/// The atom as `linear relation 0` with each variable renamed by `rename`.
	pub(crate) fn renamed(&self, rename: impl Fn(Var) -> Var) -> Linear {
		Linear {
			terms: self
				.terms()
				.map(|(var, coefficient)| (rename(var), coefficient))
				.collect(),
			constant: -self.constant,
		}
	}

	/// Whether the atom holds under `values`, unknown if a variable has no value.
	pub(crate) fn eval<V>(&self, values: impl Fn(Var) -> Option<V>) -> Holds
	where
		i128: TryFrom<V>,
		BigInt: Mul<V, Output = BigInt>,
	{
		// Exact where the checked sum fails, on an overflow, a value beyond i128
		// or a missing value.
		self.checked_eval(|var| i128::try_from(values(var)?).ok())
			.or_else(|| self.eval_exact(values))
	}

	/// Whether the atom holds under `values`, unknown if a variable has no value
	/// or the sum overflows. The walk takes it, as there an atom that is not
	/// known only counts as not true.
	pub(crate) fn checked_eval(&self, values: impl Fn(Var) -> Option<i128>) -> Holds {
		// In i64 where nothing leaves it, which gives the same value faster.
		self.checked_eval_in::<i64>(&values)
			.or_else(|| self.checked_eval_in::<i128>(&values))
	}

	/// [`checked_eval`](Atom::checked_eval) in `T`, also unknown if a number
	/// leaves `T`.
	fn checked_eval_in<T: PrimInt + Euclid>(&self, values: impl Fn(Var) -> Option<i128>) -> Holds {
		let Some(sum) = self.checked_sum::<T>(values) else {
			return Holds::Unknown;
		};

		let Some(constant) = T::from(self.constant) else {
			return Holds::Unknown;
		};

		is_satisfied(self.relation, sum, constant)
	}

	/// [`eval`](Atom::eval) in exact arithmetic, for a sum or value beyond i128.
	fn eval_exact<V>(&self, values: impl Fn(Var) -> Option<V>) -> Holds
	where
		BigInt: Mul<V, Output = BigInt>,
	{
		let difference = self
			.terms
			.iter()
			.try_fold(-BigInt::from(self.constant), |sum, term| {
				Some(sum + BigInt::from(term.coefficient) * values(term.var)?)
			});

		let Some(difference) = difference else {
			return Holds::Unknown;
		};

		let holds = match self.relation {
			Relation::Eq => difference.is_zero(),
			Relation::Ne => !difference.is_zero(),
			Relation::Le => !difference.is_positive(),
			Relation::Cong(m) => difference.is_multiple_of(&m.get().into()),
			Relation::Incong(m) => !difference.is_multiple_of(&m.get().into()),
		};

		Holds::from(holds)
	}

	/// The sum of `a_i * x_i` under `values`, or `None` if a variable has no
	/// value or the sum overflows.
	pub(crate) fn sum(&self, values: impl Fn(Var) -> Option<i128>) -> Option<i128> {
		// In i64 where it does not overflow, which gives the same sum faster.
		self.checked_sum::<i64>(&values)
			.map(i128::from)
			.or_else(|| self.checked_sum::<i128>(&values))
	}

	/// The sum in `T`, or `None` if a variable has no value or a number or the
	/// sum leaves `T`.
	fn checked_sum<T: PrimInt>(&self, values: impl Fn(Var) -> Option<i128>) -> Option<T> {
		self.terms.iter().try_fold(T::zero(), |sum, term| {
			let a = T::from(term.coefficient)?;
			let x = T::from(values(term.var)?)?;

			sum.checked_add(&a.checked_mul(&x)?)
		})
	}

	/// Whether the atom holds where its [sum](Atom::sum) is `sum`.
	pub(crate) fn is_satisfied_by(&self, sum: i128) -> bool {
		is_satisfied(self.relation, sum, self.constant)
			.known()
			.expect("an i128 modulus")
	}

	/// The sum of the absolute coefficients, below `2^126`.
	pub(crate) fn weight(&self) -> i128 {
		self.terms.iter().map(|term| term.coefficient.abs()).sum()
	}

	/// Whether the [weight](Atom::weight) is at least [`MIN_WINDOW_WEIGHT`], so
	/// that a query builds the atom with a window.
	pub(crate) fn is_heavy(&self) -> bool {
		self.weight() >= MIN_WINDOW_WEIGHT
	}

	/// The atom with the intervals that `intervals` gives its variables as its
	/// window, or `None` for a congruence or if no interval has an end.
	pub(crate) fn windowed(&self, intervals: impl Fn(Var) -> Interval) -> Option<Atom> {
		if matches!(self.relation, Relation::Cong(_) | Relation::Incong(_)) {
			return None;
		}

		let window: Box<[Interval]> = self.vars().map(intervals).collect();

		if window
			.iter()
			.all(|&interval| interval == Interval::default())
		{
			return None;
		}

		Some(Atom {
			window: Some(window),
			..self.clone()
		})
	}

	/// What the window tells of the carries after `level` columns.
	fn lattices(&self, level: u8) -> Lattices {
		let window = self.window.as_deref().expect("a windowed atom");
		let level = level.min(top_level(window));
		let mut shifted: Vec<(i128, Interval)> = self
			.terms
			.iter()
			.zip(window)
			.map(|(term, interval)| (term.coefficient, interval.shifted(level)))
			.collect();

		let sum = Interval::sum(shifted.iter().copied());

		// Infinite ends first, then by falling absolute coefficient.
		shifted.sort_by_key(|&(a, interval)| (interval.is_finite(), Reverse(a.unsigned_abs())));
		let infinite = shifted.partition_point(|(_, interval)| !interval.is_finite());
		let mut splits = Vec::new();
		let mut g = 0;

		// The lattice of each split is `shifted[..split]`, the others the rest.
		for split in 1..shifted.len() {
			g = gcd(g, shifted[split - 1].0);

			// A gcd below 3 tells only the parity, which the next column checks,
			// and the gcd only falls as the lattice grows.
			if g < 3 {
				break;
			}

			if split < infinite {
				continue;
			}

			let reduced = shifted[split..]
				.iter()
				.map(|&(a, interval)| (nearest(a, g), interval));

			let span = Interval::sum(reduced);
			if let (Some(wmin), Some(wmax)) = (span.low, span.high)
				&& wmax.checked_sub(wmin).is_some_and(|width| width < g - 1)
			{
				splits.push(Lattice { g, wmin, wmax });
			}
		}

		Lattices { level, sum, splits }
	}

	/// The state of the carry `q` of a windowed atom under `lattices`, or `None`
	/// if the atom fails there.
	fn windowed_state(&self, lattices: &Lattices, q: i128) -> Option<State> {
		match self.class(lattices, q) {
			Class::True => Some(State::Violated),
			Class::False if self.relation == Relation::Ne => Some(State::Violated),
			Class::False => None,
			Class::Carry(rest) => Some(State::Windowed {
				level: lattices.level,
				rest,
			}),
		}
	}

	/// The class of the carry `q` under `lattices`.
	fn class(&self, lattices: &Lattices, q: i128) -> Class {
		let equation = self.relation != Relation::Le;
		let below = lattices.sum.low.is_some_and(|low| q < low);
		let above = lattices.sum.high.is_some_and(|high| q > high);

		if below || (equation && above) {
			return Class::False;
		}

		if !equation && lattices.sum.high.is_some_and(|high| q >= high) {
			return Class::True;
		}

		let mut least = q;

		for lattice in &lattices.splits {
			let Some(offset) = q.checked_sub(lattice.wmin) else {
				continue;
			};

			let width = lattice.wmax - lattice.wmin;
			let quotient = offset.div_euclid(lattice.g);
			let rho = offset.rem_euclid(lattice.g);

			if equation && rho > width {
				return Class::False;
			}

			if !equation
				&& rho >= width
				&& let Some(carry) = quotient
					.checked_mul(lattice.g)
					.and_then(|base| base.checked_add(lattice.wmax))
				&& carry.unsigned_abs() <= BOUND
			{
				least = least.min(carry);
			}
		}

		Class::Carry(least)
	}

	/// The step from `state` on a column whose bits weigh `sum`, taken modulo
	/// the modulus of a residue. A windowed carry steps as a plain one.
	fn step(&self, state: State, sum: i128) -> Step {
		match state {
			State::Rest(q) | State::Windowed { rest: q, .. } => {
				let even = (q - sum) % 2 == 0;

				match self.relation {
					Relation::Eq => Step {
						next: even.then_some(State::Rest((q - sum) / 2)),
						last: q + sum == 0,
					},
					Relation::Ne => {
						let next = if even {
							State::Rest((q - sum) / 2)
						} else {
							State::Violated
						};

						Step {
							next: Some(next),
							last: q + sum != 0,
						}
					}
					Relation::Le => Step {
						next: Some(State::Rest((q - sum).div_euclid(2))),
						last: q + sum >= 0,
					},
					Relation::Cong(_) | Relation::Incong(_) => {
						unreachable!("congruences have residues")
					}
				}
			}
			State::Residue { residue, modulus } => {
				let next = halve(residue - sum, modulus);
				let last = residue + sum == 0 || residue + sum == modulus;

				match self.relation {
					Relation::Cong(_) => Step { next, last },
					Relation::Incong(_) => Step {
						next: Some(next.unwrap_or(State::Violated)),
						last: !last,
					},
					Relation::Eq | Relation::Ne | Relation::Le => {
						unreachable!("only congruences have residues")
					}
				}
			}
			State::Violated | State::Done => unreachable!("handled by the caller"),
		}
	}
}

impl Interval {
	/// The interval of `sum a_i * x_i` for the pairs of `a_i` and the interval of
	/// `x_i`, an end that overflows taken as infinite.
	pub(crate) fn sum(terms: impl IntoIterator<Item = (i128, Interval)>) -> Interval {
		let zero = Interval {
			low: Some(0),
			high: Some(0),
		};

		terms
			.into_iter()
			.fold(zero, |sum, (coefficient, interval)| {
				let add = |sum: Option<i128>, end: Option<i128>| {
					sum?.checked_add(coefficient.checked_mul(end?)?)
				};

				let (low, high) = if coefficient < 0 {
					(interval.high, interval.low)
				} else {
					(interval.low, interval.high)
				};

				Interval {
					low: add(sum.low, low),
					high: add(sum.high, high),
				}
			})
	}

	/// The interval of `x >> shift` for the x in this one.
	fn shifted(self, shift: u8) -> Interval {
		Interval {
			low: self.low.map(|low| low >> shift),
			high: self.high.map(|high| high >> shift),
		}
	}

	fn is_finite(self) -> bool {
		self.low.is_some() && self.high.is_some()
	}
}

impl Automaton for Atom {
	type State = State;

	fn arity(&self) -> usize {
		self.terms.len()
	}

	fn initial_states(&self) -> impl IntoIterator<Item = State> {
		match self.relation {
			Relation::Cong(m) | Relation::Incong(m) => Some(State::Residue {
				residue: self.constant,
				modulus: m.get(),
			}),
			Relation::Eq | Relation::Ne | Relation::Le if self.window.is_some() => {
				self.windowed_state(&self.lattices(0), self.constant)
			}
			Relation::Eq | Relation::Ne | Relation::Le => Some(State::Rest(self.constant)),
		}
	}

	fn is_final(&self, state: State) -> bool {
		state == State::Done
	}

	fn for_each_move(&self, state: State, mut visit: impl FnMut(&[Symbol], State)) {
		let arity = self.terms.len();

		match state {
			State::Done => {}
			State::Violated => {
				let any = [Symbol::ANY; MAX_ATOM_VARS];
				visit(&any[..arity], State::Violated);
				visit(&any[..arity], State::Done);
			}
			State::Rest(_) | State::Windowed { .. } | State::Residue { .. } => {
				// The windowed states of the carries after the column, which
				// several columns share, and what the window tells of them.
				let mut windowed: FxHashMap<i128, Option<State>> = FxHashMap::default();
				let mut lattices = None;
				// The columns in Gray code order, so that one bit and one
				// coefficient change per column.
				let mut column = [ZERO; MAX_ATOM_VARS];
				let mut sum = 0;
				// A residue sums the coefficients modulo its modulus, which
				// spares `step` two remainders per column.
				let modulus = match state {
					State::Residue { modulus, .. } => Some(modulus),
					_ => None,
				};

				let mut coefficients = [0; MAX_ATOM_VARS];
				for (reduced, term) in coefficients.iter_mut().zip(&self.terms) {
					*reduced = modulus.map_or(term.coefficient, |m| term.coefficient % m);
				}

				// The tapes whose bit the window leaves open, the first `open` of
				// `free`. The others keep the bit that every value of their
				// interval has here.
				let mut free: [usize; MAX_ATOM_VARS] = array::from_fn(|tape| tape);
				let mut open = arity;

				if let State::Windowed { level, .. } = state {
					let window = self.window.as_deref().expect("a windowed atom");
					open = 0;

					for (tape, interval) in window.iter().enumerate() {
						match (interval.low, interval.high) {
							(Some(low), Some(high)) if low >> level == high >> level => {
								if (low >> level) & 1 == 1 {
									column[tape] = ONE;
									sum += self.terms[tape].coefficient;
								}
							}
							_ => {
								free[open] = tape;
								open += 1;
							}
						}
					}
				}

				for index in 0..1_usize << open {
					if index > 0 {
						let tape = free[index.trailing_zeros() as usize];
						let a = coefficients[tape];

						if column[tape] == ZERO {
							column[tape] = ONE;
							sum += a;
						} else {
							column[tape] = ZERO;
							sum -= a;
						}

						if let Some(m) = modulus {
							if sum < 0 {
								sum += m;
							} else if sum >= m {
								sum -= m;
							}
						}
					}

					let step = self.step(state, sum);

					let next = match (state, step.next) {
						(State::Windowed { level, .. }, Some(State::Rest(rest))) => {
							*windowed.entry(rest).or_insert_with(|| {
								let lattices =
									lattices.get_or_insert_with(|| self.lattices(level + 1));

								self.windowed_state(lattices, rest)
							})
						}
						(_, next) => next,
					};

					if let Some(next) = next {
						visit(&column[..arity], next);
					}

					if step.last {
						visit(&column[..arity], State::Done);
					}
				}
			}
		}
	}
}

/// Whether `sum relation constant`, unknown if the modulus leaves `T`.
fn is_satisfied<T: PrimInt + Euclid>(relation: Relation, sum: T, constant: T) -> Holds {
	// Residues, since `sum - constant` may overflow.
	let holds = match relation {
		Relation::Eq => sum == constant,
		Relation::Ne => sum != constant,
		Relation::Le => sum <= constant,
		Relation::Cong(m) | Relation::Incong(m) => {
			let Some(m) = T::from(m.get()) else {
				return Holds::Unknown;
			};

			let equal = sum.rem_euclid(&m) == constant.rem_euclid(&m);

			equal == matches!(relation, Relation::Cong(_))
		}
	};

	Holds::from(holds)
}

/// The level from which a window shifted right stays the same, one past the
/// bits of its largest finite end.
fn top_level(window: &[Interval]) -> u8 {
	let bits = |end: i128| {
		let magnitude = if end < 0 { !end } else { end };
		i128::BITS - magnitude.leading_zeros()
	};

	let most = window
		.iter()
		.flat_map(|interval| [interval.low, interval.high])
		.flatten()
		.map(bits)
		.max()
		.unwrap_or(0);

	// A shift by 128 bits overflows.
	u8::try_from(most.min(126) + 1).expect("below 128")
}

/// The representative of `a` modulo `m` closest to 0.
pub(crate) fn nearest(a: i128, m: i128) -> i128 {
	let a = a.rem_euclid(m);
	if a > m - a { a - m } else { a }
}

/// The residue of `x / 2` modulo `modulus` (halved if even), or `None` if `x` is
/// odd and `modulus` even, for `x` in `-modulus..modulus`.
fn halve(x: i128, modulus: i128) -> Option<State> {
	let x = if x < 0 { x + modulus } else { x };

	if modulus % 2 == 1 {
		// Multiplying by the inverse of 2 modulo an odd modulus gives x/2 if x is
		// even, (x + m)/2 otherwise.
		let residue = if x % 2 == 0 {
			x / 2
		} else {
			x.midpoint(modulus)
		};

		Some(State::Residue { residue, modulus })
	} else if x % 2 == 0 {
		let residue = x / 2;
		let modulus = modulus / 2;

		Some(State::Residue { residue, modulus })
	} else {
		None
	}
}

#[cfg(test)]
mod tests {
	use itertools::iproduct;
	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};
	use rustc_hash::FxHashSet;

	use super::*;
	use crate::{Logic, Padding};

	/// The value of a two's complement word, least significant bit first.
	fn value(bits: &[bool]) -> i128 {
		let (&sign, rest) = bits.split_last().expect("a sign bit");
		let magnitude = rest
			.iter()
			.enumerate()
			.filter(|&(_, &bit)| bit)
			.map(|(position, _)| 1 << position)
			.sum::<i128>();

		if sign {
			magnitude - (1 << rest.len())
		} else {
			magnitude
		}
	}

	/// A word per tape, all of one length, and the states that they reach.
	struct Prefix {
		words: Vec<Vec<bool>>,
		states: FxHashSet<State>,
	}

	/// The states after one more column, `bits` with one bit per tape.
	fn step_all(atom: &Atom, states: &FxHashSet<State>, bits: &[bool]) -> FxHashSet<State> {
		let mut next = FxHashSet::default();

		for &state in states {
			atom.for_each_move(state, |symbols, target| {
				let matches = symbols.iter().zip(bits).all(|(&symbol, &bit)| {
					symbol == Symbol::ANY || symbol == if bit { ONE } else { ZERO }
				});
				if matches {
					next.insert(target);
				}
			});
		}

		next
	}

	/// Asserts that `atom` accepts exactly the encodings of its solutions among
	/// the words of 1 to `length` columns whose values `inside` keeps.
	fn assert_encodings(atom: &Atom, length: usize, inside: impl Fn(&[i128]) -> bool) {
		let tapes = atom.terms.len();
		let mut prefixes = vec![Prefix {
			words: vec![Vec::new(); tapes],
			states: atom.initial_states().into_iter().collect(),
		}];

		for _ in 1..=length {
			prefixes = prefixes
				.iter()
				.flat_map(|prefix| {
					(0..1_u32 << tapes).map(move |code| {
						let bits: Vec<bool> =
							(0..tapes).map(|tape| code >> tape & 1 == 1).collect();
						let words = prefix
							.words
							.iter()
							.zip(&bits)
							.map(|(word, &bit)| [word.as_slice(), &[bit]].concat())
							.collect();

						Prefix {
							words,
							states: step_all(atom, &prefix.states, &bits),
						}
					})
				})
				.collect();

			for prefix in &prefixes {
				let values: Vec<i128> = prefix.words.iter().map(Vec::as_slice).map(value).collect();
				if !inside(&values) {
					continue;
				}

				let accepted = prefix.states.iter().any(|&state| atom.is_final(state));
				let value_of = |var: Var| {
					atom.vars()
						.position(|known| known == var)
						.map(|tape| values[tape])
				};
				assert_eq!(
					Holds::from(accepted),
					atom.eval(value_of),
					"{atom:?} {:?}",
					prefix.words
				);
			}
		}
	}

	/// Atoms and their negations accept exactly the encodings of their solutions.
	#[test]
	fn encodings() {
		let mut rng = StdRng::seed_from_u64(7);
		let mut logic = Logic::new(Padding::Sign);
		let vars: Vec<Var> = (0..3).map(|index| logic.var(format!("x{index}"))).collect();

		for _ in 0..100 {
			let tapes = rng.random_range(1..=3);
			let linear = Linear {
				terms: (0..tapes)
					.map(|tape| {
						let sign = if rng.random_bool(0.5) { 1 } else { -1 };
						(vars[tape], sign * rng.random_range(1..=5))
					})
					.collect(),
				constant: rng.random_range(-9..=9),
			};
			let modulus = Modulus::new(rng.random_range(2..=12)).expect("at least 2");
			let relations = [
				Relation::Eq,
				Relation::Ne,
				Relation::Le,
				Relation::Cong(modulus),
				Relation::Incong(modulus),
			];

			for relation in relations {
				let Some(Normal::Atom(atom)) = Atom::normalize(&linear, relation) else {
					continue;
				};

				for atom in &[atom.negate(), atom] {
					assert_encodings(atom, 4, |_| true);
				}
			}
		}
	}

	/// Windowed atoms and their negations accept exactly the encodings of their
	/// solutions within the window.
	#[test]
	fn windowed_encodings() {
		let mut rng = StdRng::seed_from_u64(13);
		let mut logic = Logic::new(Padding::Sign);
		let vars: Vec<Var> = (0..3).map(|index| logic.var(format!("x{index}"))).collect();

		for round in 0..300 {
			let tapes = rng.random_range(1..=3);
			let largest = if round % 2 == 0 { 64 } else { 9 };
			let linear = Linear {
				terms: (0..tapes)
					.map(|tape| {
						let sign = if rng.random_bool(0.5) { 1 } else { -1 };
						(vars[tape], sign * rng.random_range(1..=largest))
					})
					.collect(),
				constant: rng.random_range(-70..=70),
			};
			let intervals: Vec<Interval> = (0..3)
				.map(|_| {
					let a = rng.random_range(-12..=12);
					let b = rng.random_range(-12..=12);

					Interval {
						low: rng.random_bool(0.7).then_some(a.min(b)),
						high: rng.random_bool(0.7).then_some(a.max(b)),
					}
				})
				.collect();
			let interval = |var: Var| {
				let index = vars.iter().position(|&known| known == var);
				intervals[index.expect("a variable of the round")]
			};

			for relation in [Relation::Eq, Relation::Ne, Relation::Le] {
				let Some(Normal::Atom(atom)) = Atom::normalize(&linear, relation) else {
					continue;
				};

				let Some(windowed) = atom.windowed(interval) else {
					continue;
				};

				for atom in &[windowed.negate(), windowed] {
					let inside = |values: &[i128]| {
						atom.vars().zip(values).all(|(var, &value)| {
							let interval = interval(var);

							interval.low.is_none_or(|low| value >= low)
								&& interval.high.is_none_or(|high| value <= high)
						})
					};
					assert_encodings(atom, 5, inside);
				}
			}
		}
	}

	/// `g*x + y <= -g` with y in [1, 2] is `x <= -2`. The window lowers a carry
	/// to near `-2^127`, past the bound.
	#[test]
	fn windowed_extremes() {
		let mut logic = Logic::new(Padding::Sign);
		let x = logic.var("x");
		let y = logic.var("y");
		let g = (1_i128 << 126) - 2;
		let linear = Linear {
			terms: [(x, g), (y, 1)].into(),
			constant: g,
		};
		let Some(Normal::Atom(atom)) = Atom::normalize(&linear, Relation::Le) else {
			panic!("an atom");
		};

		let interval = |var: Var| {
			if var == y {
				Interval {
					low: Some(1),
					high: Some(2),
				}
			} else {
				Interval::default()
			}
		};

		let windowed = atom.windowed(interval).expect("y has ends");
		let inside = |values: &[i128]| {
			windowed
				.vars()
				.zip(values)
				.all(|(var, value)| var != y || (1..=2).contains(value))
		};
		assert_encodings(&windowed, 2, inside);
	}

	/// The normalized atom holds exactly where `linear relation 0` does.
	#[test]
	fn normalization() {
		let mut rng = StdRng::seed_from_u64(11);
		let mut logic = Logic::new(Padding::Sign);
		let x = logic.var("x");
		let y = logic.var("y");

		for _ in 0..500 {
			let ax = rng.random_range(-12..=12);
			let ay = rng.random_range(-12..=12);
			let constant = rng.random_range(-30..=30);
			let linear = Linear {
				terms: [(x, ax), (y, ay)]
					.into_iter()
					.filter(|&(_, a)| a != 0)
					.collect(),
				constant,
			};
			let modulus = Modulus::new(rng.random_range(2..=16)).expect("at least 2");

			for relation in [
				Relation::Eq,
				Relation::Ne,
				Relation::Le,
				Relation::Cong(modulus),
				Relation::Incong(modulus),
			] {
				let normal = Atom::normalize(&linear, relation).expect("small");

				for (vx, vy) in iproduct!(-6..=6, -6..=6) {
					let sum = ax * vx + ay * vy + constant;

					let expected = match relation {
						Relation::Eq => sum == 0,
						Relation::Ne => sum != 0,
						Relation::Le => sum <= 0,
						Relation::Cong(m) => sum.rem_euclid(m.get()) == 0,
						Relation::Incong(m) => sum.rem_euclid(m.get()) != 0,
					};

					let values = |var: Var| Some(if var == x { vx } else { vy });
					let found = match &normal {
						Normal::Const(holds) => Holds::from(*holds),
						Normal::Atom(atom) => atom.eval(values),
					};

					assert_eq!(
						found,
						Holds::from(expected),
						"{linear:?} {relation:?} at ({vx}, {vy})"
					);
				}
			}
		}
	}
}
