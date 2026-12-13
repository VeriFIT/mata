//! Moves over binary tapes as cubes.
//!
//! A node is binary when it has 1 to 64 tapes and each tape reads two symbols. A move of such a node fixes some
//! tapes to one of their two symbols and lets the other tapes read either, so it is a cube of a Karnaugh map. A cube
//! is two bit masks, of the tapes fixed to the first symbol and of those fixed to the second, which takes less memory
//! than labels and which operations combine with bit operations.

use std::rc::Rc;

use super::post::TapeLabel;
use crate::Symbol;

/// The most tapes of a binary node, one bit each.
const MAX_TAPES: usize = u64::BITS as usize;

/// A move of a binary node. Tape `t` reads its first symbol if bit `t` of `zeros` is set, its second if bit `t` of
/// `ones` is, and either if neither is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Cube {
	pub(super) zeros: u64,
	pub(super) ones: u64,
}

impl Cube {
	/// The cube on `tapes`, whose tape `t` is tape `tapes[t]` of this cube.
	pub(super) fn project(self, tapes: &[usize]) -> Cube {
		let mut cube = Cube::default();
		for (to, &from) in tapes.iter().enumerate() {
			cube.zeros |= (self.zeros >> from & 1) << to;
			cube.ones |= (self.ones >> from & 1) << to;
		}

		cube
	}
}

/// The two symbols of each tape of a binary node, ascending.
#[derive(Clone, Debug)]
pub(crate) struct BinaryTapes(Rc<[[Symbol; 2]]>);

impl BinaryTapes {
	/// The symbols of the tapes, if there are 1 to 64 tapes and each reads two symbols.
	pub(super) fn new<'u>(
		universes: impl ExactSizeIterator<Item = &'u Rc<[Symbol]>>,
	) -> Option<BinaryTapes> {
		if !(1..=MAX_TAPES).contains(&universes.len()) {
			return None;
		}

		universes
			.map(|universe| <[Symbol; 2]>::try_from(&universe[..]).ok())
			.collect::<Option<Rc<[_]>>>()
			.map(BinaryTapes)
	}

	pub(super) fn len(&self) -> usize {
		self.0.len()
	}

	/// The cube of `tuple`, if each tape reads one of its symbols or the wildcard.
	pub(super) fn encode(&self, tuple: &[Symbol]) -> Option<Cube> {
		let mut cube = Cube::default();

		for (tape, (&symbol, symbols)) in tuple.iter().zip(self.0.iter()).enumerate() {
			if symbol == symbols[0] {
				cube.zeros |= 1 << tape;
			} else if symbol == symbols[1] {
				cube.ones |= 1 << tape;
			} else if symbol != Symbol::ANY {
				return None;
			}
		}

		Some(cube)
	}

	/// The symbol that `cube` reads on `tape`, or the wildcard if it reads either.
	#[inline]
	pub(super) fn symbol(&self, cube: Cube, tape: usize) -> Symbol {
		let bit = 1 << tape;

		if cube.zeros & bit != 0 {
			self.0[tape][0]
		} else if cube.ones & bit != 0 {
			self.0[tape][1]
		} else {
			Symbol::ANY
		}
	}

	/// The labels of `cube`, simple on every tape.
	pub(super) fn labels(&self, cube: Cube) -> impl Iterator<Item = TapeLabel> {
		(0..self.len()).map(move |tape| TapeLabel::Simple(self.symbol(cube, tape)))
	}
}
