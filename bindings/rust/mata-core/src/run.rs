//! [`Word`] and [`Run`]: libmata's `mata::Word` and `mata::Run`.

use crate::{State, Symbol};

/// A finite sequence of symbols (libmata's `mata::Word`).
pub type Word = Vec<Symbol>;

/// A word together with a path through an automaton (libmata's `mata::Run`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Run {
	/// The symbols read along the run.
	pub word: Word,
	/// The states visited along the run.
	pub path: Vec<State>,
}
