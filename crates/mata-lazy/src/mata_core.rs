//! Automata and transducers of the crate `mata-core` as leaves.
//!
//! An [`Nfa`] is a leaf of arity 1, and an [`Nft`] is one with a tape per level. The symbols keep their numbers in both
//! directions, so [`EPSILON`](mata_core::Symbol::EPSILON) is padding and [`DONT_CARE`](mata_core::Symbol::DONT_CARE)
//! is [`ANY`](Symbol::ANY), also in an [`Nfa`]. An [`ExplicitAutomaton`] turns into an [`Nft`] by [`TryFrom`].
//!
//! ```
//! use mata_core::Nfa;
//! use mata_lazy::Formula;
//!
//! let mut formula = Formula::new();
//! let both = formula.leaf(&(&Nfa::from_word(b"ab") | &Nfa::from_word(b"b")))?;
//! let b = formula.leaf(&Nfa::from_word(b"b"))?;
//! // L(both) without L(b).
//! let not_b = formula.complement(b)?;
//! let difference = formula.intersection(both, not_b)?;
//! let witness = formula.find_word(difference)?.expect("ab is left");
//! assert_eq!(witness.tape(0), Some(vec![b'a'.into(), b'b'.into()]));
//! # Ok::<(), mata_lazy::Error>(())
//! ```

use std::collections::HashSet;

use mata_core::nft::InsertError;
use mata_core::{Level, Levels, Nfa, Nft, State};

use crate::{Automaton, ExplicitAutomaton, Symbol};

impl From<mata_core::Symbol> for Symbol {
	fn from(symbol: mata_core::Symbol) -> Symbol {
		Symbol::new(symbol.value())
	}
}

impl From<Symbol> for mata_core::Symbol {
	fn from(symbol: Symbol) -> mata_core::Symbol {
		mata_core::Symbol::new(symbol.value())
	}
}

/// Arity 1. Transitions under epsilon are silent.
impl Automaton for Nfa {
	type State = State;

	fn arity(&self) -> usize {
		1
	}

	fn initial_states(&self) -> impl IntoIterator<Item = State> {
		self.initial.iter().copied()
	}

	fn is_final(&self, state: State) -> bool {
		self.finals.contains(state)
	}

	fn for_each_move(&self, state: State, mut visit: impl FnMut(&[Symbol], State)) {
		for (symbol, target) in self.delta[state].moves() {
			visit(&[symbol.into()], target);
		}
	}
}

/// One tape per level. The transitions from level 0 back to level 0 are one move.
impl Automaton for Nft {
	type State = State;

	fn arity(&self) -> usize {
		self.levels().num_levels()
	}

	fn initial_states(&self) -> impl IntoIterator<Item = State> {
		self.automaton().initial.iter().copied()
	}

	fn is_final(&self, state: State) -> bool {
		self.automaton().finals.contains(state)
	}

	fn for_each_move(&self, state: State, mut visit: impl FnMut(&[Symbol], State)) {
		let mut tuple = Vec::with_capacity(self.arity());
		walk_levels(self, state, &mut tuple, &mut HashSet::new(), &mut visit);
	}
}

/// Follows the transitions from a state of level `tuple.len()` until they return to level 0. A jump reads its symbol on
/// every level that it passes.
///
/// `seen` holds the inner states reached so far with their prefix, and each is walked once. Paths that meet again with
/// the same prefix give the same moves, and there can be exponentially many of them.
fn walk_levels(
	nft: &Nft,
	state: State,
	tuple: &mut Vec<Symbol>,
	seen: &mut HashSet<(State, Vec<Symbol>)>,
	visit: &mut dyn FnMut(&[Symbol], State),
) {
	let level = tuple.len();

	for (symbol, target) in nft.automaton().delta[state].moves() {
		let next = nft.levels().level(target);

		let end = if next == Level::ZERO {
			nft.arity()
		} else {
			next.index()
		};

		tuple.resize(end, symbol.into());

		if next == Level::ZERO {
			visit(tuple, target);
		} else if seen.insert((target, tuple.clone())) {
			walk_levels(nft, target, tuple, seen, visit);
		}

		tuple.truncate(level);
	}
}

/// One level per tape, trimmed as the automaton is. [`ANY`](Symbol::ANY) stays as
/// [`DONT_CARE`](mata_core::Symbol::DONT_CARE).
///
/// A transducer of `mata-core` reads its tapes independently of each other, so for a relation whose words have different
/// lengths it drops the padding. There, `(a, EPSILON)` and then `(EPSILON, b)` is the pair `(a, b)`.
/// [`leaf_over`](crate::Formula::leaf_over) reads the transducer back in lock step, given the alphabets.
///
/// # Errors
///
/// [`InsertError::Level`] if the automaton has no tapes, as a transducer has at least one level.
impl TryFrom<&ExplicitAutomaton> for Nft {
	type Error = InsertError;

	fn try_from(automaton: &ExplicitAutomaton) -> Result<Nft, InsertError> {
		let mut nfa = Nfa::with_states(automaton.num_states());
		let states = nfa.states().collect::<Vec<_>>();

		nfa.initial = automaton
			.initial_states()
			.map(|state| states[state])
			.collect();

		nfa.finals = (0..states.len())
			.filter(|&state| automaton.is_final(state))
			.map(|state| states[state])
			.collect();

		let levels = Levels::new(automaton.arity(), states.iter().map(|_| Level::ZERO));
		let mut nft = Nft::new(nfa, levels)?;
		let mut symbols = Vec::with_capacity(automaton.arity());

		for (state, &source) in states.iter().enumerate() {
			for (tuple, target) in automaton.moves(state) {
				symbols.clear();
				symbols.extend(tuple.iter().copied().map(mata_core::Symbol::from));
				nft.insert_transition(source, &symbols, states[target])?;
			}
		}

		Ok(nft)
	}
}
