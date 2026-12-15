//! Errors of building and deciding formulas.

use crate::Var;

/// Why building or deciding a formula failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
	/// The variable was not created by this logic.
	#[error("variable {var} is not a variable of this logic")]
	ForeignVar {
		/// The variable.
		var: Var,
	},
	/// A variable given twice.
	#[error("variable {var} is given twice")]
	RepeatedVar {
		/// The variable.
		var: Var,
	},
	/// An atom whose automaton does not have one tape per variable.
	#[error("an automaton of arity {arity} for {vars} variables")]
	AtomArity {
		/// The arity of the automaton.
		arity: usize,
		/// The number of variables.
		vars: usize,
	},
	/// Text that is not a formula of a front-end, such as [`Ws1s::parse`](crate::ws1s::Ws1s::parse).
	#[error("at byte {offset}: {message}")]
	Parse {
		/// The byte offset of the error in the text.
		offset: usize,
		/// What is wrong.
		message: String,
	},
	/// An expression of another [`Lia`](crate::lia::Lia).
	#[error("the expression belongs to another LIA solver")]
	ForeignExpr,
	/// A term, atom or division whose numbers do not fit, such as an
	/// [`IntTerm`](crate::lia::IntTerm) beyond 128 bits or a modulus from
	/// `2^126` up.
	#[error("a coefficient or constant overflows")]
	Overflow,
	/// A division of a term by 0, such as
	/// [`rem_euclid`](crate::lia::Lia::rem_euclid).
	#[error("division by zero")]
	DivisionByZero,
	/// A formula of a [`Lia`](crate::lia::Lia) that nests its connectives and
	/// quantifiers deeper than `max` levels.
	#[error("the formula nests deeper than {max} levels")]
	NestingTooDeep {
		/// The deepest nesting allowed.
		max: u32,
	},
	/// An atom over more than `max` variables, whose automaton would read
	/// `2^vars` columns at each step.
	#[error("an atom over {vars} variables, more than {max}")]
	AtomTooWide {
		/// The number of variables of the atom.
		vars: usize,
		/// The most variables an atom may have.
		max: usize,
	},
	/// A search that stopped at the [length limit](crate::Options::max_length)
	/// of its options without a model, so a longer model may exist.
	#[error("the search stopped at the length limit without a model")]
	LengthLimit,
	/// A value of a model that does not fit 128 bits.
	#[error("the value of {name} does not fit 128 bits")]
	ValueTooLarge {
		/// The name of the variable.
		name: String,
	},
	/// A model that does not satisfy the formula it was found for. This is a bug.
	#[error("the model found does not satisfy the formula")]
	WrongModel,
	/// An error of the formula, including the limits of a query.
	#[error(transparent)]
	Lazy(#[from] mata_lazy::Error),
}
