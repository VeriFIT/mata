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

use mata_lazy::{Automaton, Symbol};

use super::linear::Linear;
use crate::{ONE, Var, ZERO};

/// Bounds the numbers of an atom, so that `q + s` and `q - s` never overflow.
const BOUND: u128 = 1 << 126;

/// The most variables of an atom. Its automaton reads `2^vars` columns per state,
/// and the logic copies it whole, outside the limits of a query.
pub(crate) const MAX_ATOM_VARS: usize = 16;

/// How an atom compares the sum of `a_i * x_i` with its constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Relation {
	Eq,
	Ne,
	Le,
	Cong(Modulus),
	Incong(Modulus),
}

/// A modulus of a congruence, at least 2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
	Residue { residue: i128, modulus: i128 },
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

		let negated = linear.constant.checked_neg()?;
		let constant = modulus.map_or(negated, |m| negated.rem_euclid(m));
		let terms: Vec<Term> = linear
			.terms
			.iter()
			.map(|(&var, &a)| Term {
				var,
				coefficient: modulus.map_or(a, |m| a.rem_euclid(m)),
			})
			.filter(|term| term.coefficient != 0)
			.collect();

		if terms.is_empty() {
			return Some(Normal::Const(is_satisfied(relation, 0, constant)));
		}

		let sum = terms.iter().try_fold(0_u128, |sum, term| {
			sum.checked_add(term.coefficient.unsigned_abs())
		})?;
		let large = |value: i128| value.unsigned_abs() >= BOUND;
		if sum >= BOUND || large(constant) || modulus.is_some_and(large) {
			return None;
		}

		let gcd = terms
			.iter()
			.fold(modulus.map_or(0, i128::unsigned_abs), |g, term| {
				gcd(g, term.coefficient.unsigned_abs())
			});

		let gcd = i128::try_from(gcd).expect("below the bound");
		let divisible = constant % gcd == 0;

		let relation = match relation {
			Relation::Cong(m) | Relation::Incong(m) => {
				let congruence = matches!(relation, Relation::Cong(_));
				if !divisible {
					return Some(Normal::Const(!congruence));
				}

				match Modulus::new(m.get() / gcd) {
					Some(reduced) if congruence => Relation::Cong(reduced),
					Some(reduced) => Relation::Incong(reduced),
					None => return Some(Normal::Const(congruence)),
				}
			}
			Relation::Eq | Relation::Ne if !divisible => {
				return Some(Normal::Const(relation == Relation::Ne));
			}
			Relation::Eq | Relation::Ne | Relation::Le => relation,
		};

		let constant = if relation == Relation::Le {
			constant.div_euclid(gcd)
		} else {
			constant / gcd
		};

		let flip = matches!(relation, Relation::Eq | Relation::Ne) && terms[0].coefficient < 0;
		let sign = if flip { -1 } else { 1 };
		let terms = terms
			.iter()
			.map(|term| Term {
				var: term.var,
				coefficient: sign * term.coefficient / gcd,
			})
			.collect();

		let atom = Atom {
			relation,
			terms,
			constant: sign * constant,
		};

		Some(Normal::Atom(atom))
	}

	/// The atom that holds exactly where this one does not.
	pub(crate) fn negate(&self) -> Atom {
		match self.relation {
			Relation::Eq => Atom {
				relation: Relation::Ne,
				..self.clone()
			},
			Relation::Ne => Atom {
				relation: Relation::Eq,
				..self.clone()
			},
			Relation::Cong(m) => Atom {
				relation: Relation::Incong(m),
				..self.clone()
			},
			Relation::Incong(m) => Atom {
				relation: Relation::Cong(m),
				..self.clone()
			},
			// `a*x > c` is `-a*x <= -c - 1`, and `-c - 1 = !c` cannot overflow.
			Relation::Le => Atom {
				relation: Relation::Le,
				terms: self
					.terms
					.iter()
					.map(|term| Term {
						var: term.var,
						coefficient: -term.coefficient,
					})
					.collect(),
				constant: !self.constant,
			},
		}
	}

	/// The variables, ascending.
	pub(crate) fn vars(&self) -> impl Iterator<Item = Var> {
		self.terms.iter().map(|term| term.var)
	}

	/// The variables with their coefficients, ascending.
	pub(crate) fn terms(&self) -> impl Iterator<Item = (Var, i128)> + Clone {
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

	/// Whether the atom holds under `values`, or `None` if a variable has no
	/// value or the sum overflows.
	pub(crate) fn eval(&self, values: impl Fn(Var) -> Option<i128>) -> Option<bool> {
		let sum = self.terms.iter().try_fold(0_i128, |sum, term| {
			sum.checked_add(term.coefficient.checked_mul(values(term.var)?)?)
		})?;

		Some(is_satisfied(self.relation, sum, self.constant))
	}

	/// The step from `state` on a column whose bits weigh `sum`.
	fn step(&self, state: State, sum: i128) -> Step {
		match state {
			State::Rest(q) => {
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
				let last = (residue + sum).rem_euclid(modulus) == 0;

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

impl Automaton for Atom {
	type State = State;

	fn arity(&self) -> usize {
		self.terms.len()
	}

	fn initial_states(&self) -> impl IntoIterator<Item = State> {
		let state = match self.relation {
			Relation::Cong(m) | Relation::Incong(m) => State::Residue {
				residue: self.constant,
				modulus: m.get(),
			},
			Relation::Eq | Relation::Ne | Relation::Le => State::Rest(self.constant),
		};

		[state]
	}

	fn is_final(&self, state: State) -> bool {
		state == State::Done
	}

	fn for_each_move(&self, state: State, mut visit: impl FnMut(&[Symbol], State)) {
		match state {
			State::Done => {}
			State::Violated => {
				let any = vec![Symbol::ANY; self.terms.len()];
				visit(&any, State::Violated);
				visit(&any, State::Done);
			}
			State::Rest(_) | State::Residue { .. } => {
				// The columns in Gray code order, so that one bit and one
				// coefficient change per column.
				let mut column = vec![ZERO; self.terms.len()];
				let mut sum = 0;

				for index in 0..1_usize << self.terms.len() {
					if index > 0 {
						let tape = index.trailing_zeros() as usize;
						let a = self.terms[tape].coefficient;

						if column[tape] == ZERO {
							column[tape] = ONE;
							sum += a;
						} else {
							column[tape] = ZERO;
							sum -= a;
						}
					}

					let step = self.step(state, sum);
					if let Some(next) = step.next {
						visit(&column, next);
					}

					if step.last {
						visit(&column, State::Done);
					}
				}
			}
		}
	}
}

/// Whether `sum relation constant`.
fn is_satisfied(relation: Relation, sum: i128, constant: i128) -> bool {
	match relation {
		Relation::Eq => sum == constant,
		Relation::Ne => sum != constant,
		Relation::Le => sum <= constant,
		Relation::Cong(m) => (sum - constant).rem_euclid(m.get()) == 0,
		Relation::Incong(m) => (sum - constant).rem_euclid(m.get()) != 0,
	}
}

/// The residue of `x / 2` modulo `modulus` (halved if even), or `None` if `x` is
/// odd and `modulus` even.
fn halve(x: i128, modulus: i128) -> Option<State> {
	let x = x.rem_euclid(modulus);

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

pub(crate) fn gcd(mut a: u128, mut b: u128) -> u128 {
	while b != 0 {
		(a, b) = (b, a % b);
	}

	a
}

#[cfg(test)]
mod tests {
	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};
	use rustc_hash::FxHashSet;

	use super::*;
	use crate::{Logic, Padding};

	/// The value of a two's complement word, least significant bit first.
	fn value(bits: &[bool]) -> i128 {
		let (&sign, rest) = bits.split_last().expect("a sign bit");
		let magnitude: i128 = rest
			.iter()
			.enumerate()
			.filter(|&(_, &bit)| bit)
			.map(|(position, _)| 1 << position)
			.sum();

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
					let tapes = atom.terms.len();
					let mut prefixes = vec![Prefix {
						words: vec![Vec::new(); tapes],
						states: atom.initial_states().into_iter().collect(),
					}];

					for _ in 1..=4 {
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
							let values = |var: Var| {
								atom.vars()
									.position(|known| known == var)
									.map(|tape| value(&prefix.words[tape]))
							};
							let accepted = prefix.states.iter().any(|&state| atom.is_final(state));
							assert_eq!(
								accepted,
								atom.eval(values).expect("small values"),
								"{atom:?} {:?}",
								prefix.words
							);
						}
					}
				}
			}
		}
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

				for (vx, vy) in (-6..=6).flat_map(|vx| (-6..=6).map(move |vy| (vx, vy))) {
					let values = |var: Var| Some(if var == x { vx } else { vy });
					let expected = is_satisfied(relation, ax * vx + ay * vy + constant, 0);
					let found = match &normal {
						Normal::Const(holds) => *holds,
						Normal::Atom(atom) => atom.eval(values).expect("small"),
					};

					assert_eq!(found, expected, "{linear:?} {relation:?} at ({vx}, {vy})");
				}
			}
		}
	}
}
