//! Linear integer arithmetic (Presburger arithmetic), decided by automata over
//! two's complement encodings in a [`Logic`] with [`Sign`](Padding::Sign)
//! padding.
//!
//! ```
//! use mata_logic::Options;
//! use mata_logic::lia::{Answer, Cmp, Lia};
//!
//! let mut lia = Lia::new();
//! let x = lia.int("x");
//! let y = lia.int("y");
//! let sum = lia.compare(x + y, Cmp::Eq, 5)?;
//! let difference = lia.compare(x - y, Cmp::Eq, 1)?;
//! let both = lia.and([sum, difference])?;
//! let Answer::Sat(model) = lia.check(both, &Options::new())? else { panic!("satisfiable") };
//! assert_eq!((model.get_i128(x), model.get_i128(y)), (Some(3), Some(2)));
//!
//! // forall n. n >= 8 => exists a, b >= 0. 3a + 5b = n
//! let [n, a, b] = ["n", "a", "b"].map(|name| lia.int(name));
//! let paid = lia.compare(3 * a + 5 * b, Cmp::Eq, n)?;
//! let a_natural = lia.compare(a, Cmp::Ge, 0)?;
//! let b_natural = lia.compare(b, Cmp::Ge, 0)?;
//! let body = lia.and([paid, a_natural, b_natural])?;
//! let payable = lia.exists([a, b], body)?;
//! let large = lia.compare(n, Cmp::Ge, 8)?;
//! let claim = lia.implies(large, payable)?;
//! let every = lia.forall([n], claim)?;
//! assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);
//! # Ok::<(), mata_logic::Error>(())
//! ```
//!
//! # Formulas
//!
//! - Terms ([`IntTerm`]) `a_1*x_1 + ... + a_k*x_k + c` over [`IntVar`]s, built
//!   with `+`, `-` and `*` by a constant, and [`rem_euclid`](Lia::rem_euclid)
//!   and [`div_euclid`](Lia::div_euclid) by a constant. A division is a variable
//!   that the solver defines and no model shows.
//! - Atoms [`compare`](Lia::compare), [`congruent`](Lia::congruent), and
//!   [`holds`](Lia::holds) of a [`BoolVar`].
//! - The connectives and quantifiers of [`Lia`]. A quantifier binds integers
//!   and Booleans together, as [`Variable`]s. Integers range over all integers.
//! - Nesting depth at most 1000, where `iff`, `ite` and a quantifier count two
//!   levels and a chain of `and` or `or` counts as a balanced tree.
//!
//! ```
//! use mata_logic::Options;
//! use mata_logic::lia::{Answer, Cmp, Lia};
//!
//! // (forall b. ite(b, x >= 0, x <= 0)) and (zero <=> x = 0)
//! let mut lia = Lia::new();
//! let x = lia.int("x");
//! let [b, zero] = ["b", "zero"].map(|name| lia.bool(name));
//! let picks = lia.holds(b);
//! let above = lia.compare(x, Cmp::Ge, 0)?;
//! let below = lia.compare(x, Cmp::Le, 0)?;
//! let side = lia.ite(picks, above, below)?;
//! let both = lia.forall([b], side)?;
//! let flag = lia.holds(zero);
//! let is_zero = lia.compare(x, Cmp::Eq, 0)?;
//! let named = lia.iff(flag, is_zero)?;
//! let claim = lia.and([both, named])?;
//! let Answer::Sat(model) = lia.check(claim, &Options::new())? else { panic!("satisfiable") };
//! assert_eq!((model.get_i128(x), model.get_bool(zero)), (Some(0), Some(true)));
//! # Ok::<(), mata_logic::Error>(())
//! ```
//!
//! # Answers
//!
//! [`check`](Lia::check) answers
//!
//! - [`Sat`](Answer::Sat) with a model of the free variables and of the
//!   existentials at the top whose variables no other top conjunct reads free,
//!   checked against the quantifier-free part of the formula;
//! - [`Unsat`](Answer::Unsat);
//! - [`Unknown`](Answer::Unknown) if a limit of the options is hit, each limit
//!   per query of the engine, or an atom has more than 16 variables.
//!
//! The integers of a model are [`BigInt`]s of num-bigint, as a model may need
//! more bits than any number of the formula, such as `x_n = 2^n` for the chain
//! `x_0 = 1`, `x_(i+1) = 2*x_i`. [`get_i128`](Assignment::get_i128) reads those
//! that fit an `i128`.
//!
//! # Method
//!
//! ```text
//! check(phi):
//!   place the definitions of the divisions; open the top existentials
//!   m = the inputs at words of one column, if m satisfies phi: return m
//!   add x_1 <= ... <= x_k for each class of interchangeable top Ints
//!   search(top conjuncts)
//!
//! search(C):                        splits on a list, not on the call stack
//!   loop
//!     C = eliminate(C), keeping recipes for the removed variables
//!     f = the split of C, if any:
//!       propositional C: the Bool in the most conjuncts (DPLL)
//!       1 to 10 Bools condition atoms: the one in the most conjuncts
//!       below 12 splits: the atom in the most conjuncts, at least 2
//!     f: C = C + [f], later C + [not f]; continue
//!     d = a or r in C, quantified: C = C - [d] + [a], later C - [d] + [r];
//!       continue
//!     m = evaluate C if propositional, else lazy(G) for each group G of
//!         conjuncts sharing variables
//!     m: run the recipes from this query back to the first; return m
//!     backtrack to the last split with a branch left, or return unsat
//!
//! lazy(G):                          CEGAR over the quantified conjuncts
//!   J = the quantifier-free conjuncts of G, I = []
//!   loop
//!     m = a model of J + I (by search if propositional, else by local
//!         search or a query), or return unsat
//!     for each c in G - J false at m:
//!       c reads only Bools and Ints that J confines to two values, and an
//!       instance is found: I = I + [instance]
//!       else: J = J + [c]
//!     nothing added: return m
//! ```
//!
//! - Elimination, on the top block and every inner one, by unit equations
//!   (`x + t = 0`) unless one turns light atoms heavy, divisibility (Bezout), on
//!   inner existentials the congruences that equations imply on the free
//!   variables, crossing bounds, Fourier-Motzkin where exact, series reduction,
//!   the infinite test point, each atom conjunct assumed in the others,
//!   intervals, bounds by an exact simplex over the inequalities and equations
//!   among the conjuncts, implication between conjuncts, Bool literals and
//!   definitions (`b`, `not b`, `b <=> f`), Bools of one polarity. Inner blocks
//!   also lose the disjuncts that all their conjuncts share and their Ints to
//!   test points if all of them go, and are miniscoped and shared up to
//!   renaming.
//! - A quantified disjunction is split so that its operands are queried apart,
//!   each on its own variables, not as one union over all of them.
//! - `c` is false at `m` by evaluation, else by a query of `c` with `m`
//!   substituted.
//! - An Int that the inequalities and equations of J confine to two values,
//!   narrowed as by the interval rules, encodes a Bool. Over Bools and such
//!   Ints the values of `c` range over a finite box at the models of J, and an
//!   instance rules out the values it was made at, so `c` adds finitely many.
//! - The inputs of a quantifier-free top are its variables that no division
//!   defines. With at most 6 of them and a division, each takes 0 and -1 (a
//!   Bool false and true), the words of one column, with the divisions computed
//!   from them; a query would read the divisions on tapes of their own.
//! - The instance of `c` at `m` is `c` with the variables of each universal
//!   block that `c` is false through at a counterexample (a query of its own).
//!   It is quantifier-free, implied by `c`, and false at `m`.
//! - A closed universal block over a quantified body is first queried at 0,
//!   with its inputs 0, its divisions computed from them and any other variable
//!   0. The instance has no alternation of the block and is implied by it; if
//!   it is false, the instance of the block is `false`.
//! - Local search with critical moves (Cai et al., CAV 2022) moves one variable
//!   at a time so that an atom or Bool of a false conjunct flips, and returns
//!   the point once every conjunct holds. It runs with every unit equation
//!   solved, which helps it where the automata do better with the equation.
//!   All the searches of a check share one budget of evaluated nodes. It is
//!   skipped under a [length limit](Options::max_length).
//! - A query searches a [shortest](mata_lazy::Options::shortest) witness, so
//!   the fewest bits, with no [antichain](mata_lazy::Options::antichain) and its
//!   own [plan](mata_lazy::Options::plan), the
//!   [heuristic](mata_lazy::Heuristic) one with each block under a complement
//!   built explicitly within a budget of states. A block that binds every free
//!   variable of its body is a query of its own.
//!
//! # Encoding
//!
//! - An integer is a two's complement word, least significant bit first, one
//!   tape per variable, all read in lock step.
//! - A Boolean `b` is the atom `b = 1 (mod 2)` on its tape, the value in the
//!   first bit.
//! - An atom `a_1*x_1 + ... + a_k*x_k <= c` (or `=`, `!=`, congruences) is an
//!   automaton whose state is the constant that the unread bits must reach;
//!   `2^k` columns per step.
//! - An atom other than a congruence whose absolute coefficients sum to at
//!   least 1024 is built with the intervals that the light atoms around it give
//!   its variables, and its automaton merges the carries that no value in them
//!   tells apart.
//! - Negations go into the atoms; only quantifier alternations complement.

mod atom;
mod build;
mod define;
mod expr;
mod holds;
mod linear;
mod simplex;
mod simplify;
mod symmetry;
mod walk;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

use itertools::Itertools;
use num_integer::Integer;
use num_traits::Zero;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

pub use num_bigint::BigInt;

pub use self::linear::{IntTerm, IntVar};

use self::atom::{Modulus, Relation};
use self::build::{Builder, Props, Top};
use self::define::{Divisions, Part};
use self::expr::{Node, NodeId, Nodes, Quantifier};
use self::holds::Holds;
use self::simplify::{Simplified, Units};
use crate::{Error, Logic, MAX_DEPTH, Model, Options, Padding, Prop, Var};

/// The most Bools that condition Int atoms in a query for the search to split
/// on them.
const MAX_SPLIT_BOOLS: usize = 10;

/// The depth of splits below which the search splits on atoms.
const MAX_SPLIT_DEPTH: usize = 12;

/// The most inputs of a top whose words of one column a check tries, as it
/// evaluates all `2^n` of them.
const MAX_COLUMN_INPUTS: usize = 6;

/// How [`compare`](Lia::compare) relates two terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmp {
	/// `=`
	Eq,
	/// `!=`
	Ne,
	/// `<=`
	Le,
	/// `<`
	Lt,
	/// `>=`
	Ge,
	/// `>`
	Gt,
}

/// A formula of a [`Lia`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Expr {
	lia: u32,
	node: NodeId,
}

/// A Boolean variable of a [`Lia`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BoolVar(Var);

impl From<BoolVar> for Var {
	fn from(var: BoolVar) -> Var {
		var.0
	}
}

/// A variable of a [`Lia`] as quantifiers bind it, integer or Boolean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Variable {
	/// An integer variable.
	Int(IntVar),
	/// A Boolean variable.
	Bool(BoolVar),
}

impl From<IntVar> for Variable {
	fn from(var: IntVar) -> Variable {
		Variable::Int(var)
	}
}

impl From<BoolVar> for Variable {
	fn from(var: BoolVar) -> Variable {
		Variable::Bool(var)
	}
}

impl From<Variable> for Var {
	fn from(var: Variable) -> Var {
		match var {
			Variable::Int(var) => var.0,
			Variable::Bool(var) => var.0,
		}
	}
}

/// The value of a variable in an [`Assignment`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
	/// The value of an integer variable.
	Int(BigInt),
	/// The value of a Boolean variable.
	Bool(bool),
}

impl fmt::Display for Value {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Value::Int(value) => write!(f, "{value}"),
			Value::Bool(value) => write!(f, "{value}"),
		}
	}
}

/// Values of variables, displayed as `x = 3, y = -2, b = true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Assignment {
	bindings: Vec<Binding>,
}

/// The value of one variable of an [`Assignment`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Binding {
	var: Variable,
	name: String,
	value: Value,
}

impl Assignment {
	/// The value of `var`, if the assignment has it.
	#[must_use]
	pub fn get(&self, var: IntVar) -> Option<&BigInt> {
		match self.value(Variable::Int(var))? {
			Value::Int(value) => Some(value),
			Value::Bool(_) => None,
		}
	}

	/// The value of `var`, if the assignment has it and it fits an `i128`.
	#[must_use]
	pub fn get_i128(&self, var: IntVar) -> Option<i128> {
		self.get(var).and_then(|value| i128::try_from(value).ok())
	}

	/// The value of the Boolean `var`, if the assignment has it.
	#[must_use]
	pub fn get_bool(&self, var: BoolVar) -> Option<bool> {
		match self.value(Variable::Bool(var))? {
			&Value::Bool(value) => Some(value),
			Value::Int(_) => None,
		}
	}

	/// The variables with their names and values, in the order they were made.
	pub fn iter(&self) -> impl ExactSizeIterator<Item = (Variable, &str, &Value)> {
		self.bindings
			.iter()
			.map(|binding| (binding.var, binding.name.as_str(), &binding.value))
	}

	fn value(&self, var: Variable) -> Option<&Value> {
		self.bindings
			.iter()
			.find(|binding| binding.var == var)
			.map(|binding| &binding.value)
	}
}

impl fmt::Display for Assignment {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		for (index, (_, name, value)) in self.iter().enumerate() {
			if index > 0 {
				f.write_str(", ")?;
			}

			write!(f, "{name} = {value}")?;
		}

		Ok(())
	}
}

/// The answer to a satisfiability query.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Answer {
	/// Satisfiable, with a model.
	Sat(Assignment),
	/// Unsatisfiable.
	Unsat,
	/// Not decided.
	Unknown(Reason),
}

impl fmt::Display for Answer {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Answer::Sat(_) => "sat",
			Answer::Unsat => "unsat",
			Answer::Unknown(_) => "unknown",
		})
	}
}

/// Why a query was not decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Reason {
	/// The query hit the time limit of its options.
	TimeLimit,
	/// The query hit the state limit of its options.
	StateLimit,
	/// The query stopped at the length limit of its options without a model, and
	/// a longer one may exist.
	LengthLimit,
	/// An atom has more variables than an automaton can read the columns of.
	AtomTooWide,
}

/// Builds and decides formulas of linear integer arithmetic; see the
/// [module](self).
#[derive(Debug)]
pub struct Lia {
	id: u32,
	logic: Logic,
	nodes: Nodes,
	props: Props,
	divisions: Divisions,
	/// The nodes the local searches of this check may still evaluate.
	walk_budget: usize,
}

impl Default for Lia {
	fn default() -> Lia {
		Lia::new()
	}
}

impl Lia {
	/// A solver without variables.
	#[must_use]
	pub fn new() -> Lia {
		static NEXT_ID: AtomicU32 = AtomicU32::new(0);

		Lia {
			id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
			logic: Logic::new(Padding::Sign),
			nodes: Nodes::default(),
			props: Props::default(),
			divisions: Divisions::default(),
			walk_budget: 0,
		}
	}

	/// The logic that holds the props, for its [`formula`](Logic::formula) and
	/// the names of the variables.
	#[must_use]
	pub fn logic(&self) -> &Logic {
		&self.logic
	}

	/// The logic that holds the props, to combine them with its connectives.
	pub fn logic_mut(&mut self) -> &mut Logic {
		&mut self.logic
	}

	/// A new integer variable. Names are for display only; two variables may
	/// share one.
	pub fn int(&mut self, name: impl Into<String>) -> IntVar {
		IntVar(self.logic.var(name))
	}

	/// A new Boolean variable, named as [`int`](Lia::int) names.
	pub fn bool(&mut self, name: impl Into<String>) -> BoolVar {
		let var = self.logic.var(name);
		self.nodes.boolean(var);

		BoolVar(var)
	}

	/// The formula `var`.
	pub fn holds(&mut self, var: BoolVar) -> Expr {
		let node = self.nodes.boolean(var.0);
		self.wrap(node)
	}

	/// The formula without variables that is `value`.
	pub fn constant(&mut self, value: bool) -> Expr {
		let node = self.nodes.constant(value);
		self.wrap(node)
	}

	/// `lhs cmp rhs`, a constant if the variables of the sides cancel.
	///
	/// # Errors
	///
	/// [`NumberTooLarge`](Error::NumberTooLarge) if a term overflowed, or the
	/// atom's numbers reach `2^126`.
	pub fn compare(
		&mut self,
		lhs: impl Into<IntTerm>,
		cmp: Cmp,
		rhs: impl Into<IntTerm>,
	) -> Result<Expr, Error> {
		let lhs = lhs.into();
		let rhs = rhs.into();

		if let Some((lhs, rhs)) = constant_sides(&lhs, &rhs) {
			let holds = match cmp {
				Cmp::Eq => lhs == rhs,
				Cmp::Ne => lhs != rhs,
				Cmp::Le => lhs <= rhs,
				Cmp::Lt => lhs < rhs,
				Cmp::Ge => lhs >= rhs,
				Cmp::Gt => lhs > rhs,
			};

			return Ok(self.constant(holds));
		}

		// An atom compares with 0; `<` is `<= -1`, and `>=`, `>` swap the sides.
		let (difference, relation) = match cmp {
			Cmp::Eq => (lhs - rhs, Relation::Eq),
			Cmp::Ne => (lhs - rhs, Relation::Ne),
			Cmp::Le => (lhs - rhs, Relation::Le),
			Cmp::Lt => (lhs - rhs + 1, Relation::Le),
			Cmp::Ge => (rhs - lhs, Relation::Le),
			Cmp::Gt => (rhs - lhs + 1, Relation::Le),
		};

		self.atom(&difference, relation)
	}

	/// `lhs = rhs (mod modulus)`, which is `lhs = rhs` for the modulus 0 and true
	/// for 1, and a constant if the variables of the sides cancel.
	///
	/// # Errors
	///
	/// [`NumberTooLarge`](Error::NumberTooLarge) if a term overflowed, or the
	/// modulus or the atom's numbers reach `2^126`.
	pub fn congruent(
		&mut self,
		lhs: impl Into<IntTerm>,
		rhs: impl Into<IntTerm>,
		modulus: u128,
	) -> Result<Expr, Error> {
		let lhs = lhs.into();
		let rhs = rhs.into();

		if let Some((lhs, rhs)) = constant_sides(&lhs, &rhs) {
			let difference = BigInt::from(lhs) - rhs;
			let holds = difference.is_multiple_of(&modulus.into());

			return Ok(self.constant(holds));
		}

		let difference = lhs - rhs;

		match modulus {
			0 => self.atom(&difference, Relation::Eq),
			1 if difference.0.is_none() => Err(Error::NumberTooLarge),
			1 => Ok(self.constant(true)),
			_ => {
				let modulus = i128::try_from(modulus)
					.ok()
					.and_then(Modulus::new)
					.ok_or(Error::NumberTooLarge)?;

				self.atom(&difference, Relation::Cong(modulus))
			}
		}
	}

	/// `dividend mod divisor`, in `0..|divisor|`, as
	/// [`rem_euclid`](i128::rem_euclid) and the `mod` of SMT-LIB.
	///
	/// ```
	/// use mata_logic::Options;
	/// use mata_logic::lia::{Answer, Cmp, Lia};
	///
	/// let mut lia = Lia::new();
	/// let x = lia.int("x");
	/// let remainder = lia.rem_euclid(x, -3)?;
	/// let two = lia.compare(remainder, Cmp::Eq, 2)?;
	/// let negative = lia.compare(x, Cmp::Lt, 0)?;
	/// let both = lia.and([two, negative])?;
	/// let Answer::Sat(model) = lia.check(both, &Options::new())? else { panic!("satisfiable") };
	/// assert_eq!(model.get_i128(x).map(|x| x.rem_euclid(3)), Some(2));
	/// # Ok::<(), mata_logic::Error>(())
	/// ```
	///
	/// # Errors
	///
	/// [`DivisionByZero`](Error::DivisionByZero) if `divisor` is 0, and
	/// [`NumberTooLarge`](Error::NumberTooLarge) if `dividend` overflowed, the
	/// result leaves 128 bits, or the numbers of the definition of the division
	/// reach `2^126` as in [`compare`](Lia::compare). A divisor of every
	/// coefficient of `dividend` needs no definition.
	pub fn rem_euclid(
		&mut self,
		dividend: impl Into<IntTerm>,
		divisor: i128,
	) -> Result<IntTerm, Error> {
		self.division(dividend.into(), divisor, Part::Remainder)
	}

	/// `dividend div divisor`, the quotient whose remainder is in
	/// `0..|divisor|`, as [`div_euclid`](i128::div_euclid) and the `div` of
	/// SMT-LIB.
	///
	/// # Errors
	///
	/// As [`rem_euclid`](Lia::rem_euclid).
	pub fn div_euclid(
		&mut self,
		dividend: impl Into<IntTerm>,
		divisor: i128,
	) -> Result<IntTerm, Error> {
		self.division(dividend.into(), divisor, Part::Quotient)
	}

	/// `not expr`.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn not(&mut self, expr: Expr) -> Result<Expr, Error> {
		let node = self.node(expr)?;
		let node = self.nodes.not(node);

		self.nested(node)
	}

	/// The conjunction of `exprs`, true if there are none.
	///
	/// # Errors
	///
	/// [`ForeignExpr`](Error::ForeignExpr), or
	/// [`NestingTooDeep`](Error::NestingTooDeep).
	pub fn and(&mut self, exprs: impl IntoIterator<Item = Expr>) -> Result<Expr, Error> {
		let nodes = self.nodes_of(exprs)?;
		let node = self.nodes.and(nodes);

		self.nested(node)
	}

	/// The disjunction of `exprs`, false if there are none.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn or(&mut self, exprs: impl IntoIterator<Item = Expr>) -> Result<Expr, Error> {
		let nodes = self.nodes_of(exprs)?;
		let node = self.nodes.or(nodes);

		self.nested(node)
	}

	/// `lhs => rhs`.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn implies(&mut self, lhs: Expr, rhs: Expr) -> Result<Expr, Error> {
		let lhs = self.node(lhs)?;
		let rhs = self.node(rhs)?;
		let node = self.nodes.implies(lhs, rhs);

		self.nested(node)
	}

	/// `lhs <=> rhs`.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn iff(&mut self, lhs: Expr, rhs: Expr) -> Result<Expr, Error> {
		let lhs = self.node(lhs)?;
		let rhs = self.node(rhs)?;
		let node = self.nodes.iff(lhs, rhs);

		self.nested(node)
	}

	/// `then` if `condition` holds, `otherwise` if not.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn ite(&mut self, condition: Expr, then: Expr, otherwise: Expr) -> Result<Expr, Error> {
		let condition = self.node(condition)?;
		let then = self.node(then)?;
		let otherwise = self.node(otherwise)?;
		let node = self.nodes.ite(condition, then, otherwise);

		self.nested(node)
	}

	/// `exists vars. body`, over integer or Boolean variables.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn exists(
		&mut self,
		vars: impl IntoIterator<Item = impl Into<Variable>>,
		body: Expr,
	) -> Result<Expr, Error> {
		self.quantifier(Quantifier::Exists, vars, body)
	}

	/// `forall vars. body`, over integer or Boolean variables.
	///
	/// # Errors
	///
	/// As [`and`](Lia::and).
	pub fn forall(
		&mut self,
		vars: impl IntoIterator<Item = impl Into<Variable>>,
		body: Expr,
	) -> Result<Expr, Error> {
		self.quantifier(Quantifier::Forall, vars, body)
	}

	/// Whether `expr` is satisfiable, with a model if it is. The answer is
	/// [`Unknown`](Answer::Unknown) if a limit of `options` stops a query or an
	/// atom has too many variables.
	///
	/// # Errors
	///
	/// [`ForeignExpr`](Error::ForeignExpr) if `expr` belongs to another solver,
	/// [`NestingTooDeep`](Error::NestingTooDeep) if placing the definitions of
	/// its divisions or rewriting nests it too deep, and
	/// [`WrongModel`](Error::WrongModel) if the model fails the formula, which is
	/// a bug.
	pub fn check(&mut self, expr: Expr, options: &Options) -> Result<Answer, Error> {
		let node = self.node(expr)?;
		self.answer(node, options)
	}

	/// [`check`](Lia::check) of `not expr`, so [`Unsat`](Answer::Unsat) if
	/// `expr` is valid and else an assignment that falsifies it.
	///
	/// # Errors
	///
	/// As [`check`](Lia::check).
	pub fn counterexample(&mut self, expr: Expr, options: &Options) -> Result<Answer, Error> {
		let node = self.node(expr)?;
		let negation = self.nodes.not(node);

		self.answer(negation, options)
	}

	/// The prop of `expr` in [`logic`](Lia::logic), over its free variables.
	///
	/// # Errors
	///
	/// [`ForeignExpr`](Error::ForeignExpr),
	/// [`NestingTooDeep`](Error::NestingTooDeep) as for [`check`](Lia::check),
	/// [`AtomTooWide`](Error::AtomTooWide), and a limit of `options` as
	/// [`Lazy`](Error::Lazy) or [`LengthLimit`](Error::LengthLimit) when it
	/// decides a quantifier block that binds every free variable of its body.
	pub fn prop(&mut self, expr: Expr, options: &Options) -> Result<Prop, Error> {
		let node = self.node(expr)?;
		let node = self.placed(node)?;
		let node = simplify::formula(&mut self.nodes, node);
		let node = self.shallow(node)?;

		let mut builder = Builder {
			logic: &mut self.logic,
			props: &mut self.props,
			options,
		};

		builder.prop(&self.nodes, node)
	}

	fn division(&mut self, dividend: IntTerm, divisor: i128, part: Part) -> Result<IntTerm, Error> {
		let dividend = dividend.0.ok_or(Error::NumberTooLarge)?;
		let term =
			self.divisions
				.term(&mut self.logic, &mut self.nodes, dividend, divisor, part)?;

		Ok(IntTerm(Some(term)))
	}

	fn atom(&mut self, difference: &IntTerm, relation: Relation) -> Result<Expr, Error> {
		let node = difference
			.0
			.as_ref()
			.and_then(|linear| self.nodes.atom(linear, relation))
			.ok_or(Error::NumberTooLarge)?;

		Ok(self.wrap(node))
	}

	fn quantifier(
		&mut self,
		quantifier: Quantifier,
		vars: impl IntoIterator<Item = impl Into<Variable>>,
		body: Expr,
	) -> Result<Expr, Error> {
		let body = self.node(body)?;
		let vars = vars
			.into_iter()
			.map(Into::<Variable>::into)
			.map(Var::from)
			.sorted_unstable()
			.dedup()
			.collect();

		let node = self.nodes.quantifier(quantifier, vars, body);

		self.nested(node)
	}

	fn nodes_of(&self, exprs: impl IntoIterator<Item = Expr>) -> Result<Vec<NodeId>, Error> {
		exprs.into_iter().map(|expr| self.node(expr)).collect()
	}

	fn node(&self, expr: Expr) -> Result<NodeId, Error> {
		if expr.lia == self.id {
			Ok(expr.node)
		} else {
			Err(Error::ForeignExpr)
		}
	}

	/// `node` as an expression, if it does not nest too deep.
	fn nested(&self, node: NodeId) -> Result<Expr, Error> {
		self.shallow(node).map(|node| self.wrap(node))
	}

	/// `node` with the definitions of its divisions placed, if that does not nest
	/// it too deep.
	fn placed(&mut self, node: NodeId) -> Result<NodeId, Error> {
		let node = self
			.divisions
			.multiples(&mut self.logic, &mut self.nodes, node);

		let node = self.divisions.place(&mut self.nodes, node);

		self.shallow(node)
	}

	fn shallow(&self, node: NodeId) -> Result<NodeId, Error> {
		if self.nodes.depth(node) > MAX_DEPTH {
			return Err(Error::NestingTooDeep { max: MAX_DEPTH });
		}

		Ok(node)
	}

	fn wrap(&self, node: NodeId) -> Expr {
		Expr { lia: self.id, node }
	}

	/// The answer for `node`, with the limits as [`Unknown`](Answer::Unknown).
	fn answer(&mut self, node: NodeId, options: &Options) -> Result<Answer, Error> {
		self.walk_budget = walk::BUDGET;

		match self.solve(node, options) {
			Err(Error::Lazy(mata_lazy::Error::TimeLimit { .. })) => {
				Ok(Answer::Unknown(Reason::TimeLimit))
			}
			Err(Error::Lazy(mata_lazy::Error::StateLimit { .. })) => {
				Ok(Answer::Unknown(Reason::StateLimit))
			}
			Err(Error::LengthLimit) => Ok(Answer::Unknown(Reason::LengthLimit)),
			Err(Error::AtomTooWide { .. }) => Ok(Answer::Unknown(Reason::AtomTooWide)),
			result => result,
		}
	}

	fn solve(&mut self, node: NodeId, options: &Options) -> Result<Answer, Error> {
		let node = self.placed(node)?;
		let top = build::open(&self.nodes, node);
		let Some(mut values) = self.witness(node, &top, options)? else {
			return Ok(Answer::Unsat);
		};

		let bindings = self
			.divisions
			.inputs(&top.vars)
			.map(|var| {
				let value = values.remove(&var).expect("a value of each variable");
				self.binding(var, value)
			})
			.collect();

		Ok(Answer::Sat(Assignment { bindings }))
	}

	/// Values of the variables of `top` that satisfy `node`, or `None` if none
	/// do.
	fn witness(
		&mut self,
		node: NodeId,
		top: &Top,
		options: &Options,
	) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		if let Some(values) = self.one_column(node, top) {
			return Ok(Some(values));
		}

		let Some(values) = self.search(&top.conjuncts, &top.vars, options)? else {
			return Ok(None);
		};

		let holds = self.nodes.eval(node, |var| values.get(&var), &top.opened);

		if holds == Holds::No {
			return Err(Error::WrongModel);
		}

		Ok(Some(values))
	}

	/// Values of the variables of `top` that satisfy `node`, with each input a
	/// word of one column and the divisions computed from the inputs, if `top`
	/// qualifies as the [module](self) describes.
	fn one_column(&self, node: NodeId, top: &Top) -> Option<FxHashMap<Var, BigInt>> {
		let inputs: Vec<Var> = self.divisions.inputs(&top.vars).collect();

		if inputs.len() == top.vars.len()
			|| inputs.len() > MAX_COLUMN_INPUTS
			|| top.conjuncts.iter().any(|&id| self.nodes.is_quantified(id))
		{
			return None;
		}

		(0..1_u32 << inputs.len()).find_map(|mask| {
			// A set bit is -1, or true for a Bool.
			let mut values: FxHashMap<Var, i128> = inputs
				.iter()
				.enumerate()
				.map(|(bit, &var)| {
					let value = match (mask >> bit & 1 == 1, self.nodes.is_bool(var)) {
						(false, _) => 0,
						(true, true) => 1,
						(true, false) => -1,
					};

					(var, value)
				})
				.collect();

			self.divisions.evaluate(&mut values);

			let holds = self
				.nodes
				.eval(node, |var| values.get(&var).copied(), &top.opened);

			(holds == Holds::Yes).then(|| widened(values))
		})
	}

	/// Values of `vars` that satisfy `conjuncts`, which read no other free
	/// variable, or `None` if none do.
	fn search(
		&mut self,
		conjuncts: &[NodeId],
		vars: &[Var],
		options: &Options,
	) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		// The splits from `conjuncts` to the current query, on the heap, not the
		// call stack.
		let mut path: Vec<Split> = Vec::new();
		let mut query = conjuncts.to_vec();
		query.extend(symmetry::chains(&mut self.nodes, conjuncts, vars));

		let (mut values, recipes) = loop {
			let Simplified { conjuncts, recipes } =
				simplify::top(&mut self.nodes, &query, vars, Units::Light);

			// The rules and flattening can deepen the assertion.
			let assertion = self.nodes.and(conjuncts.iter().copied());
			self.shallow(assertion)?;

			let propositional = conjuncts.iter().all(|&id| self.nodes.is_propositional(id));

			let formula = if propositional {
				self.most_read(&conjuncts)
			} else {
				self.branching(&conjuncts, vars, path.len())
			};

			if let Some(formula) = formula {
				assert!(
					!matches!(self.nodes[formula], Node::Bool(_))
						|| path
							.iter()
							.all(|split| split.branches != Branches::Cases(formula)),
					"a split Bool is gone from both of its branches"
				);

				query.clone_from(&conjuncts);
				query.push(formula);
				path.push(Split {
					conjuncts,
					recipes,
					branches: Branches::Cases(formula),
					second: false,
				});

				continue;
			}

			// Else a quantified disjunction splits into its first operand and the
			// rest.
			if let Some(index) = conjuncts.iter().position(|&id| {
				matches!(self.nodes[id], Node::Or(_)) && self.nodes.is_quantified(id)
			}) {
				let mut others = conjuncts;
				let disjunction = others.remove(index);
				let operands = self.nodes.children(disjunction).to_vec();
				let rest = self.nodes.or(operands[1..].iter().copied());

				query.clone_from(&others);
				query.push(operands[0]);
				path.push(Split {
					conjuncts: others,
					recipes,
					branches: Branches::Disjunction { rest },
					second: false,
				});

				continue;
			}

			// A propositional query that no split is left for is closed.
			let found = if propositional {
				let holds = self
					.nodes
					.eval_at(assertion, &FxHashMap::default())
					.known()
					.expect("a closed formula");

				holds.then(FxHashMap::default)
			} else {
				self.grouped(&conjuncts, options)?
			};

			if let Some(values) = found {
				break (values, recipes);
			}

			// Backtrack to the last split with a branch left.
			let Some(last) = path.iter().rposition(|split| !split.second) else {
				return Ok(None);
			};

			path.truncate(last + 1);
			let split = &mut path[last];
			split.second = true;
			query.clone_from(&split.conjuncts);

			let otherwise = match split.branches {
				Branches::Cases(formula) => self.nodes.not(formula),
				Branches::Disjunction { rest } => rest,
			};

			query.push(otherwise);
		};

		// A variable that no conjunct reads can take any value.
		for &var in vars {
			values.entry(var).or_default();
		}

		let outward = path.iter().rev().map(|split| &split.recipes);

		for recipes in std::iter::once(&recipes).chain(outward) {
			simplify::reconstruct(&self.nodes, recipes, &mut values)?;
		}

		Ok(Some(values))
	}

	/// The Bool in the most of `conjuncts`, which are propositional, as in DPLL,
	/// or `None` if they are closed.
	fn most_read(&mut self, conjuncts: &[NodeId]) -> Option<NodeId> {
		let counts = conjuncts
			.iter()
			.flat_map(|&conjunct| self.nodes.free_vars_of(conjunct))
			.counts_with_hasher(FxBuildHasher);

		most(counts).map(|var| self.nodes.boolean(var))
	}

	/// The formula to split `conjuncts` on after `depth` splits, a Bool of `vars`
	/// or an atom, if any, as the [module](self) describes.
	fn branching(&mut self, conjuncts: &[NodeId], vars: &[Var], depth: usize) -> Option<NodeId> {
		let mut bools: BTreeMap<Var, usize> = BTreeMap::new();
		let mut atoms: BTreeMap<NodeId, usize> = BTreeMap::new();

		for &conjunct in conjuncts {
			if self.nodes.is_quantified(conjunct) {
				continue;
			}

			let mut own = BTreeSet::new();
			let mut read = BTreeSet::new();

			for id in self.nodes.post_order(conjunct) {
				match self.nodes[id] {
					Node::Atom(_) => {
						own.insert(id);
					}
					Node::Bool(var) => {
						read.insert(var);
					}
					_ => {}
				}
			}

			// A conjunct without atoms reads only Bools, as only atoms read Ints.
			debug_assert_eq!(
				own.is_empty(),
				self.nodes
					.free_vars_of(conjunct)
					.iter()
					.all(|&var| self.nodes.is_bool(var))
			);

			if own.is_empty() {
				continue;
			}

			for var in read {
				if vars.contains(&var) {
					*bools.entry(var).or_default() += 1;
				}
			}

			if depth < MAX_SPLIT_DEPTH {
				// An atom and its negation are one choice.
				for atom in own {
					let negated = self.nodes.not(atom);
					*atoms.entry(atom.min(negated)).or_default() += 1;
				}
			}
		}

		if (1..=MAX_SPLIT_BOOLS).contains(&bools.len()) {
			return most(bools).map(|var| self.nodes.boolean(var));
		}

		most(atoms.into_iter().filter(|&(_, count)| count >= 2))
	}

	/// Values that satisfy `conjuncts`, solved in groups that share no variable,
	/// or `None` if none do.
	fn grouped(
		&mut self,
		conjuncts: &[NodeId],
		options: &Options,
	) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		let mut values = FxHashMap::default();

		for group in groups(&self.nodes, conjuncts) {
			let members: Vec<NodeId> = group
				.indices
				.iter()
				.map(|&index| conjuncts[index])
				.collect();

			let Some(found) = self.lazy(&members, &group.vars, options)? else {
				return Ok(None);
			};

			values.extend(found);
		}

		Ok(Some(values))
	}

	/// Values of `vars` that satisfy `conjuncts`, or `None` if none do.
	fn lazy(
		&mut self,
		conjuncts: &[NodeId],
		vars: &BTreeSet<Var>,
		options: &Options,
	) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		// A quantified conjunct joins the query only once the values falsify it,
		// so a query builds only the blocks it needs; one over Bools and Ints of
		// two values only adds an instance instead.
		let mut joined: Vec<bool> = conjuncts
			.iter()
			.map(|&id| !self.nodes.is_quantified(id))
			.collect();

		// Found when a quantified conjunct first needs them.
		let mut two_valued = None;
		let mut instances = Vec::new();

		loop {
			let query: Vec<NodeId> = conjuncts
				.iter()
				.zip(&joined)
				.filter_map(|(&id, &joined)| joined.then_some(id))
				.chain(instances.iter().copied())
				.collect();

			let Some(mut values) = self.model_of(&query, options)? else {
				return Ok(None);
			};

			// A variable that the query does not read can take any value.
			for &var in vars {
				values.entry(var).or_default();
			}

			let mut refined = false;

			for (&id, joined) in conjuncts.iter().zip(&mut joined) {
				if *joined {
					continue;
				}

				let two_valued =
					two_valued.get_or_insert_with(|| simplify::two_valued(&self.nodes, conjuncts));

				match self.verdict(id, &values, two_valued, options)? {
					Verdict::Holds => continue,
					Verdict::Instance(instance) => {
						let holds = self.nodes.eval_at(instance, &values);

						// So no round finds the same values again.
						assert_eq!(holds, Holds::No, "an instance rules out the values");
						instances.push(instance);
					}
					Verdict::Fails => *joined = true,
				}

				refined = true;
			}

			if !refined {
				return Ok(Some(values));
			}
		}
	}

	/// A model of the conjuncts of `query`, or `None` if they have none. A
	/// variable of `query` that the model leaves out is 0.
	fn model_of(
		&mut self,
		query: &[NodeId],
		options: &Options,
	) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		// An automaton would read all the Bools of a propositional query in one
		// letter, so the search splits on them instead.
		if query.iter().all(|&id| self.nodes.is_propositional(id)) {
			let vars: Vec<Var> = query
				.iter()
				.flat_map(|&id| self.nodes.free_vars_of(id))
				.sorted_unstable()
				.dedup()
				.collect();

			let found = self.search(query, &vars, options)?;

			// A wrong model would come back in every later round.
			if let Some(values) = &found {
				let all = self.nodes.and(query.iter().copied());
				let holds = self.nodes.eval_at(all, values);

				if holds != Holds::Yes {
					return Err(Error::WrongModel);
				}
			}

			return Ok(found);
		}

		// Local search spares the automata, but its models may be longer than a
		// length limit allows.
		if !options.is_length_limited()
			&& let Some(values) = self.walk(query)?
		{
			return Ok(Some(values));
		}

		let Some(model) = self.query(query, options)? else {
			return Ok(None);
		};

		let values = model
			.vars()
			.iter()
			.map(|&var| {
				let bits = model.bits(var).expect("a variable of the model");

				let value = if self.nodes.is_bool(var) {
					BigInt::from(build::is_true(bits))
				} else {
					decode(bits)
				};

				(var, value)
			})
			.collect();

		Ok(Some(values))
	}

	/// A model of the quantifier-free `query` by local search, if it finds one.
	/// The search runs on `query` with every unit equation solved, which
	/// helps it, and the eliminated variables are put back afterwards.
	///
	/// # Errors
	///
	/// [`WrongModel`](Error::WrongModel) if the values put back do not satisfy
	/// `query`, which is a bug.
	fn walk(&mut self, query: &[NodeId]) -> Result<Option<FxHashMap<Var, BigInt>>, Error> {
		let has_unit = query.iter().any(|&id| {
			matches!(&self.nodes[id], Node::Atom(atom) if atom.relation() == Relation::Eq
				&& atom.terms().any(|(_, coefficient)| coefficient.unsigned_abs() == 1))
		});

		if !has_unit {
			let found = walk::model(&self.nodes, query, &mut self.walk_budget);
			return Ok(found.map(widened));
		}

		let vars: Vec<Var> = query
			.iter()
			.flat_map(|&id| self.nodes.free_vars_of(id))
			.sorted_unstable()
			.dedup()
			.collect();

		let Simplified { conjuncts, recipes } =
			simplify::top(&mut self.nodes, query, &vars, Units::All);

		let Some(found) = walk::model(&self.nodes, &conjuncts, &mut self.walk_budget) else {
			return Ok(None);
		};

		let mut values: FxHashMap<Var, BigInt> =
			vars.iter().map(|&var| (var, BigInt::zero())).collect();

		values.extend(widened(found));
		simplify::reconstruct(&self.nodes, &recipes, &mut values)?;

		let all = self.nodes.and(query.iter().copied());

		if self.nodes.eval_at(all, &values) != Holds::Yes {
			return Err(Error::WrongModel);
		}

		Ok(Some(values))
	}

	/// Whether the lazy conjunct `id` holds at `values`, which give all its free
	/// variables, and if not, an instance when its free variables are all Bools
	/// or `two_valued` Ints.
	fn verdict(
		&mut self,
		id: NodeId,
		values: &FxHashMap<Var, BigInt>,
		two_valued: &FxHashSet<Var>,
		options: &Options,
	) -> Result<Verdict, Error> {
		let is_finite = self
			.nodes
			.free_vars_of(id)
			.iter()
			.all(|&var| self.nodes.is_bool(var) || two_valued.contains(&var));

		if is_finite {
			self.instance_of(id, true, values, options)
		} else {
			self.decide(id, values, options)
		}
	}

	/// Whether `id` (or its negation if not `positive`) holds at `values`, which
	/// give all its free variables, and if not, a quantifier-free formula over
	/// them that it implies and `values` falsify, when one is found.
	fn instance_of(
		&mut self,
		id: NodeId,
		positive: bool,
		values: &FxHashMap<Var, BigInt>,
		options: &Options,
	) -> Result<Verdict, Error> {
		let node = self.nodes.equal_to(id, positive);

		if !self.nodes.is_quantified(id) {
			let holds = self
				.nodes
				.eval_at(node, values)
				.known()
				.expect("a closed quantifier-free formula");

			let verdict = if holds {
				Verdict::Holds
			} else {
				Verdict::Instance(node)
			};

			return Ok(verdict);
		}

		match self.nodes[id].clone() {
			Node::Not(inner) => self.instance_of(inner, !positive, values, options),
			Node::And(operands) | Node::Or(operands) => {
				let conjunction = matches!(self.nodes[id], Node::And(_)) == positive;
				let mut instances = Vec::new();

				// A conjunction fails with its first failing operand, and a
				// disjunction only when every operand fails.
				for &operand in &operands {
					match self.instance_of(operand, positive, values, options)? {
						Verdict::Holds if conjunction => {}
						Verdict::Holds => return Ok(Verdict::Holds),
						Verdict::Instance(instance) if conjunction => {
							return Ok(Verdict::Instance(instance));
						}
						Verdict::Instance(instance) => instances.push(instance),
						Verdict::Fails if conjunction => return Ok(Verdict::Fails),
						Verdict::Fails => {}
					}
				}

				if conjunction {
					return Ok(Verdict::Holds);
				}

				let verdict = if instances.len() == operands.len() {
					Verdict::Instance(self.nodes.or(instances))
				} else {
					Verdict::Fails
				};

				Ok(verdict)
			}
			Node::Quant {
				quantifier,
				vars,
				body,
			} if (quantifier == Quantifier::Forall) == positive
				&& !self.nodes.is_quantified(body) =>
			{
				// A counterexample of the universal block is a witness of its
				// negated body, with the free variables fixed.
				let matrix = self.nodes.equal_to(body, positive);
				let free = self.nodes.free_vars_of(matrix);
				let outside = |var: Var| values.get(&var).filter(|_| !vars.contains(&var));
				let Some(closed) = self.nodes.instantiate(matrix, &free, outside) else {
					return self.decide(node, values, options);
				};

				let negated = self.nodes.not(closed);
				let negated = self.placed(negated)?;
				let top = build::open(&self.nodes, negated);
				let Some(found) = self.witness(negated, &top, options)? else {
					return Ok(Verdict::Holds);
				};

				let instance = self
					.nodes
					.instantiate(matrix, &free, bound_values(&vars, &found));

				let verdict = instance.map_or(Verdict::Fails, Verdict::Instance);

				Ok(verdict)
			}
			Node::Quant {
				quantifier,
				vars,
				body,
			} if (quantifier == Quantifier::Forall) == positive
				&& self.nodes.free_vars_of(id).is_empty() =>
			{
				// Without the alternation of the block, its instance at 0 is
				// smaller, and if it fails, so does the block.
				let matrix = self.nodes.equal_to(body, positive);
				let Some(instance) = self.zero_instance(&vars, matrix) else {
					return self.decide(node, values, options);
				};

				if self.is_satisfied(instance, values, options)? {
					return self.decide(node, values, options);
				}

				Ok(Verdict::Instance(self.nodes.constant(false)))
			}
			_ => self.decide(node, values, options),
		}
	}

	/// The instance of `forall vars. matrix` with each input of `vars` 0, a
	/// division of them at its value then, and any other variable 0, or `None`
	/// if an atom overflows.
	fn zero_instance(&mut self, vars: &[Var], matrix: NodeId) -> Option<NodeId> {
		let mut values: FxHashMap<Var, i128> =
			self.divisions.inputs(vars).map(|var| (var, 0)).collect();
		self.divisions.evaluate(&mut values);

		let values = widened(values);
		let free = self.nodes.free_vars_of(matrix);

		self.nodes
			.instantiate(matrix, &free, bound_values(vars, &values))
	}

	/// Whether `node` holds at `values`, with no instance.
	fn decide(
		&mut self,
		node: NodeId,
		values: &FxHashMap<Var, BigInt>,
		options: &Options,
	) -> Result<Verdict, Error> {
		let verdict = if self.is_satisfied(node, values, options)? {
			Verdict::Holds
		} else {
			Verdict::Fails
		};

		Ok(verdict)
	}

	/// Whether `id` holds at `values`, by evaluation or else by a query.
	fn is_satisfied(
		&mut self,
		id: NodeId,
		values: &FxHashMap<Var, BigInt>,
		options: &Options,
	) -> Result<bool, Error> {
		if let Some(holds) = self.nodes.eval_at(id, values).known() {
			return Ok(holds);
		}

		// An atom that overflows, or a value beyond i128, counts as false, so
		// that `id` joins the query.
		let free = self.nodes.free_vars_of(id);
		let Some(closed) = self.nodes.instantiate(id, &free, |var| values.get(&var)) else {
			return Ok(false);
		};

		let closed = simplify::formula(&mut self.nodes, closed);
		let closed = self.shallow(closed)?;

		self.query(&[closed], options).map(|model| model.is_some())
	}

	/// A model of `conjuncts` by a query, with a window on each heavy atom, or
	/// `None` if they have none.
	fn query(&mut self, conjuncts: &[NodeId], options: &Options) -> Result<Option<Model>, Error> {
		let windowed = simplify::windowed(&mut self.nodes, conjuncts);

		let mut builder = Builder {
			logic: &mut self.logic,
			props: &mut self.props,
			options,
		};

		let prop = builder.assertion(&self.nodes, &windowed)?;

		build::model(&self.logic, &prop, options)
	}

	/// The binding of `var` to `value`, which is 1 or 0 for a Bool.
	fn binding(&self, var: Var, value: BigInt) -> Binding {
		let name = self.name(var).to_owned();

		if self.nodes.is_bool(var) {
			Binding {
				var: Variable::Bool(BoolVar(var)),
				name,
				value: Value::Bool(!value.is_zero()),
			}
		} else {
			Binding {
				var: Variable::Int(IntVar(var)),
				name,
				value: Value::Int(value),
			}
		}
	}

	fn name(&self, var: Var) -> &str {
		self.logic.name(var).expect("a variable of the logic")
	}
}

/// A split of the search, which adds one branch to its query and then the
/// other.
struct Split {
	/// The query that the split adds a branch to.
	conjuncts: Vec<NodeId>,
	/// The recipes of the variables that rewriting removed before the split.
	recipes: Vec<simplify::Recipe>,
	branches: Branches,
	/// Whether the search is in the second branch.
	second: bool,
}

/// The formulas that a split adds to its query in turn.
#[derive(PartialEq, Eq)]
enum Branches {
	/// A formula, then its negation.
	Cases(NodeId),
	/// The first operand of a quantified disjunction, which the query no longer
	/// holds, then `rest`, the disjunction of the others.
	Disjunction { rest: NodeId },
}

/// The key with the largest count, the smallest key among equals.
fn most<K: Ord + Copy>(counts: impl IntoIterator<Item = (K, usize)>) -> Option<K> {
	counts
		.into_iter()
		.min_by_key(|&(key, count)| (Reverse(count), key))
		.map(|(key, _)| key)
}

/// The constants of `lhs` and `rhs` if their variables cancel.
fn constant_sides(lhs: &IntTerm, rhs: &IntTerm) -> Option<(i128, i128)> {
	let lhs = lhs.0.as_ref()?;
	let rhs = rhs.0.as_ref()?;

	(lhs.terms == rhs.terms).then_some((lhs.constant, rhs.constant))
}

/// The value from `values` of each of `vars`, 0 for one it lacks, and `None`
/// for any other variable.
fn bound_values<'a>(
	vars: &'a [Var],
	values: &'a FxHashMap<Var, BigInt>,
) -> impl Fn(Var) -> Option<&'a BigInt> {
	static ZERO: BigInt = BigInt::ZERO;
	move |var| {
		vars.contains(&var)
			.then(|| values.get(&var).unwrap_or(&ZERO))
	}
}

/// `values` as model values.
fn widened(values: FxHashMap<Var, i128>) -> FxHashMap<Var, BigInt> {
	values
		.into_iter()
		.map(|(var, value)| (var, BigInt::from(value)))
		.collect()
}

/// Whether a lazy conjunct holds at the values of a query round.
enum Verdict {
	Holds,
	/// A quantifier-free formula that the conjunct implies and the values
	/// falsify.
	Instance(NodeId),
	Fails,
}

/// Conjuncts, by position, that share no variable with the others, and their
/// variables.
struct Group {
	indices: Vec<usize>,
	vars: BTreeSet<Var>,
}

/// The groups of `conjuncts` that share no variable, by their first conjunct.
fn groups(nodes: &Nodes, conjuncts: &[NodeId]) -> Vec<Group> {
	let mut groups: Vec<Group> = Vec::new();

	for (index, &id) in conjuncts.iter().enumerate() {
		let mut group = Group {
			indices: vec![index],
			vars: nodes.free_vars_of(id),
		};

		let joined: Vec<Group> = groups
			.extract_if(.., |other| !other.vars.is_disjoint(&group.vars))
			.collect();

		for other in joined {
			group.indices.extend(other.indices);
			group.vars.extend(other.vars);
		}

		groups.push(group);
	}

	// The order of the conjuncts shapes the conjunction that a query builds.
	for group in &mut groups {
		group.indices.sort_unstable();
	}

	groups.sort_unstable_by_key(|group| group.indices[0]);

	groups
}

/// The value of a two's complement word, low bit first, 0 for the empty word.
fn decode(bits: &[bool]) -> BigInt {
	let Some((&sign, rest)) = bits.split_last() else {
		return BigInt::ZERO;
	};

	// The bits next to the sign that repeat it do not change the value.
	let significant = rest.len() - rest.iter().rev().take_while(|&&bit| bit == sign).count();

	if significant <= 127 {
		let magnitude = rest[..significant]
			.iter()
			.rev()
			.fold(0_i128, |value, &bit| value << 1 | i128::from(bit));

		let value = if sign {
			(-1 << significant) + magnitude
		} else {
			magnitude
		};

		return BigInt::from(value);
	}

	// Bytes low first, the last one filled up with the sign.
	let bytes: Vec<u8> = bits[..=significant]
		.chunks(8)
		.map(|chunk| {
			(0..8).fold(0, |byte, bit| {
				byte | u8::from(chunk.get(bit).copied().unwrap_or(sign)) << bit
			})
		})
		.collect();

	BigInt::from_signed_bytes_le(&bytes)
}

#[cfg(test)]
mod tests {
	use num_bigint::BigInt;
	use num_traits::Signed;

	use super::decode;

	/// The two's complement word of `value` with `len` bits, low bit first.
	fn word(value: &BigInt, len: u64) -> Vec<bool> {
		(0..len).map(|bit| value.bit(bit)).collect()
	}

	#[test]
	fn decoding() {
		let power = |bits: u32| BigInt::from(1) << bits;
		let values = [
			BigInt::ZERO,
			BigInt::from(1),
			BigInt::from(-1),
			power(126),
			-power(126) - 1,
			BigInt::from(i128::MAX),
			BigInt::from(i128::MIN),
			power(127),
			BigInt::from(i128::MIN) - 1,
			power(200) + 5,
			-power(200),
		];

		for value in values {
			let magnitude = if value.is_negative() {
				-&value - 1
			} else {
				value.clone()
			};

			let least = magnitude.bits() + 1;

			for len in [least, 127, 128, 129, 140, 300] {
				if len >= least {
					assert_eq!(decode(&word(&value, len)), value);
				}
			}
		}

		assert_eq!(decode(&[]), BigInt::ZERO);
	}
}
