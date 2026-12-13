//! Moves over binary tapes as cubes.
//!
//! A node is binary when it has 1 to 64 tapes and each tape reads two symbols. A move of such a node fixes some
//! tapes to one of their two symbols and lets the other tapes read either, so it is a cube of a Karnaugh map. A cube
//! is two bit masks, of the tapes fixed to the first symbol and of those fixed to the second, which takes less memory
//! than labels and which operations combine with bit operations.
//!
//! A product joins two cubes whose letters on the synchronized tapes intersect. Where no cube reads either symbol on
//! those tapes, the join sorts both operands and pairs equal letters. Otherwise it splits both operands on the tape
//! that the most cubes fix, into the cubes that read the first symbol, the second or either, and joins the parts
//! that may intersect, until few pairs are left to try one by one. A complement splits its region likewise, a tape
//! at a time, into the parts that no cube of its members splits, and so does a subset construction below the root,
//! on the tape that the most cubes fix first.

use std::cmp::{Ordering, Reverse};
use std::ops::ControlFlow;
use std::rc::Rc;

use super::post::{TapeLabel, index_u32};
use crate::Symbol;

/// The most tapes of a binary node, one bit each.
const MAX_TAPES: usize = u64::BITS as usize;

/// Up to this many pairs of moves, a join tries every pair.
const NESTED_PAIRS: usize = 64;

/// The most rounds over the tapes that merging the cubes of a target takes.
const COALESCE_ROUNDS: usize = 2;

/// A mask of the lowest `count` bits.
pub(super) fn low_bits(count: usize) -> u64 {
	let count = u32::try_from(count).expect("at most 64 bits");
	u64::MAX.checked_shr(u64::BITS - count).unwrap_or(0)
}

/// The set bits of `mask`, lowest first.
pub(super) fn bits(mut mask: u64) -> impl Iterator<Item = u64> {
	std::iter::from_fn(move || {
		let bit = mask & mask.wrapping_neg();
		mask ^= bit;

		(bit != 0).then_some(bit)
	})
}

/// A move of a binary node. Tape `t` reads its first symbol if bit `t` of `zeros` is set, its second if bit `t` of
/// `ones` is, and either if neither is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Cube {
	pub(super) zeros: u64,
	pub(super) ones: u64,
}

impl Cube {
	/// The cube whose tape `to` is tape `from` of this cube for each pair `(to, from)`, and that reads either on the
	/// other tapes.
	pub(super) fn gather(self, tapes: impl IntoIterator<Item = (usize, usize)>) -> Cube {
		let mut cube = Cube::default();
		for (to, from) in tapes {
			cube.zeros |= (self.zeros >> from & 1) << to;
			cube.ones |= (self.ones >> from & 1) << to;
		}

		cube
	}

	/// The cube on `tapes`, whose tape `t` is tape `tapes[t]` of this cube.
	pub(super) fn project(self, tapes: &[usize]) -> Cube {
		self.gather(tapes.iter().copied().enumerate())
	}

	/// The tapes that the cube fixes to a symbol.
	pub(super) fn fixed(self) -> u64 {
		self.zeros | self.ones
	}

	/// Whether the cubes share a letter.
	pub(super) fn intersects(self, other: Cube) -> bool {
		(self.zeros & other.ones) | (self.ones & other.zeros) == 0
	}

	/// The parts of the cube that read the first and the second symbol of the tape of `bit`, which it does not fix.
	pub(super) fn halves(self, bit: u64) -> [Cube; 2] {
		let zero = Cube {
			zeros: self.zeros | bit,
			..self
		};
		let one = Cube {
			ones: self.ones | bit,
			..self
		};

		[zero, one]
	}

	/// The letters of both cubes, which must intersect.
	pub(super) fn intersection(self, other: Cube) -> Cube {
		Cube {
			zeros: self.zeros | other.zeros,
			ones: self.ones | other.ones,
		}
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
		self.encode_symbols(tuple.iter().copied().map(Some))
	}

	/// The cube of `labels`, if each tape reads one of its symbols, the wildcard or both symbols.
	pub(super) fn encode_labels(&self, labels: &[TapeLabel]) -> Option<Cube> {
		let symbols = labels
			.iter()
			.zip(self.0.iter())
			.map(|(label, symbols)| match label {
				TapeLabel::Simple(symbol) => Some(*symbol),
				TapeLabel::Set(set) => (**set == *symbols).then_some(Symbol::ANY),
			});

		self.encode_symbols(symbols)
	}

	/// The cube of a symbol or the wildcard per tape, if each is one of the tape's symbols or the wildcard.
	fn encode_symbols(&self, tuple: impl Iterator<Item = Option<Symbol>>) -> Option<Cube> {
		let mut cube = Cube::default();

		for (tape, (symbol, symbols)) in tuple.zip(self.0.iter()).enumerate() {
			let symbol = symbol?;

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

/// Merges the cubes of one target, a tape at a time and the last tape first, for up to two rounds over the tapes. Two
/// cubes equal on the other tapes become one that reads either symbol of the tape, as it reads the letters of both.
pub(super) fn coalesce(cubes: &mut Vec<Cube>, tapes: usize) {
	for _ in 0..COALESCE_ROUNDS {
		let before = cubes.len();

		for tape in (0..tapes).rev() {
			let bit = 1 << tape;
			let rest = |cube: Cube| Cube {
				zeros: cube.zeros & !bit,
				ones: cube.ones & !bit,
			};
			cubes.sort_unstable_by_key(|&cube| rest(cube));
			// The kept cube of a run grows to read either symbol once another cube of the run differs on the tape.
			cubes.dedup_by(|cube, kept| {
				if rest(*cube) != rest(*kept) {
					return false;
				}

				if cube != kept {
					*kept = rest(*kept);
				}

				true
			});
		}

		if cubes.len() == before {
			return;
		}
	}
}

/// A move of an operand of a cube join, by its index in the operand's post.
#[derive(Clone, Copy, Debug)]
pub(super) struct Side {
	/// The letters on the synchronized tapes, in the order of their pairs.
	pub(super) key: Cube,
	/// The letters on the tapes of the product.
	pub(super) out: Cube,
	pub(super) index: u32,
}

impl Side {
	/// The sides of `cubes`, with the key and the letters that `key` and `out` take from each.
	pub(super) fn of(
		cubes: &[Cube],
		key: impl Fn(Cube) -> Cube,
		out: impl Fn(Cube) -> Cube,
	) -> Vec<Side> {
		cubes
			.iter()
			.enumerate()
			.map(|(index, &cube)| Side {
				key: key(cube),
				out: out(cube),
				index: index_u32(index),
			})
			.collect()
	}
}

/// Visits each pair of a left and a right side whose keys intersect, until `visit` breaks; `keys` has a bit per
/// synchronized pair.
pub(super) fn join<B>(
	left: &mut [Side],
	right: &mut [Side],
	keys: u64,
	visit: &mut impl FnMut(Side, Side) -> ControlFlow<B>,
) -> ControlFlow<B> {
	// Keys without wildcards intersect only when they are equal.
	if left
		.iter()
		.chain(&*right)
		.all(|side| side.key.fixed() == keys)
	{
		return merge_join(left, right, visit);
	}

	split_join(left, right, keys, visit)
}

/// Sorts both operands by key and visits the pairs of equal keys.
fn merge_join<B>(
	left: &mut [Side],
	right: &mut [Side],
	visit: &mut impl FnMut(Side, Side) -> ControlFlow<B>,
) -> ControlFlow<B> {
	left.sort_unstable_by_key(|side| side.key);
	right.sort_unstable_by_key(|side| side.key);
	let mut lefts = left.chunk_by(|a, b| a.key == b.key).peekable();
	let mut rights = right.chunk_by(|a, b| a.key == b.key).peekable();

	while let (Some(&lhs), Some(&rhs)) = (lefts.peek(), rights.peek()) {
		match lhs[0].key.cmp(&rhs[0].key) {
			Ordering::Less => {
				lefts.next();
			}
			Ordering::Greater => {
				rights.next();
			}
			Ordering::Equal => {
				nested_join(lhs, rhs, visit)?;
				lefts.next();
				rights.next();
			}
		}
	}

	ControlFlow::Continue(())
}

/// Splits both operands on the free key bit that most sides of each fix, and joins the parts that may intersect.
fn split_join<B>(
	left: &mut [Side],
	right: &mut [Side],
	free: u64,
	visit: &mut impl FnMut(Side, Side) -> ControlFlow<B>,
) -> ControlFlow<B> {
	if left.is_empty() || right.is_empty() {
		return ControlFlow::Continue(());
	}

	if left.len().saturating_mul(right.len()) <= NESTED_PAIRS {
		return nested_join(left, right, visit);
	}

	let Some(bit) = split_bit(left, right, free) else {
		return nested_join(left, right, visit);
	};

	let free = free & !bit;
	let (left_zeros, left_fixed) = partition(left, bit);
	let (right_zeros, right_fixed) = partition(right, bit);
	// The parts that may intersect, with the bit fixed to the same symbol or free in one of them.
	let parts = [
		(0..left_zeros, 0..right_zeros),
		(left_zeros..left_fixed, right_zeros..right_fixed),
		(left_fixed..left.len(), 0..right_fixed),
		(0..left_fixed, right_fixed..right.len()),
		(left_fixed..left.len(), right_fixed..right.len()),
	];
	for (lhs, rhs) in parts {
		split_join(&mut left[lhs], &mut right[rhs], free, visit)?;
	}

	ControlFlow::Continue(())
}

/// The free key bit that the most sides of both operands fix, the lowest among ties, if one fixes any.
fn split_bit(left: &[Side], right: &[Side], free: u64) -> Option<u64> {
	let fixing = |sides: &[Side], bit: u64| {
		sides
			.iter()
			.filter(|side| side.key.fixed() & bit != 0)
			.count()
	};

	bits(free)
		.map(|bit| (fixing(left, bit).min(fixing(right, bit)), bit))
		.filter(|&(count, _)| count > 0)
		.min_by_key(|&(count, _)| Reverse(count))
		.map(|(_, bit)| bit)
}

/// Orders the sides with `bit` fixed to the first symbol, then to the second, then free, and returns where the
/// second and the free ones start.
fn partition(sides: &mut [Side], bit: u64) -> (usize, usize) {
	let zeros = partition_by(sides, |side| side.key.zeros & bit != 0);
	let ones = partition_by(&mut sides[zeros..], |side| side.key.ones & bit != 0);

	(zeros, zeros + ones)
}

/// Moves the sides that `first` holds for to the front and returns how many there are.
fn partition_by(sides: &mut [Side], first: impl Fn(&Side) -> bool) -> usize {
	let mut front = 0;

	for index in 0..sides.len() {
		if first(&sides[index]) {
			sides.swap(front, index);
			front += 1;
		}
	}

	front
}

fn nested_join<B>(
	left: &[Side],
	right: &[Side],
	visit: &mut impl FnMut(Side, Side) -> ControlFlow<B>,
) -> ControlFlow<B> {
	for &lhs in left {
		for &rhs in right {
			if lhs.key.intersects(rhs.key) {
				visit(lhs, rhs)?;
			}
		}
	}

	ControlFlow::Continue(())
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeSet;
	use std::ops::ControlFlow;

	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};

	use super::{Cube, Side, coalesce, join, low_bits};

	fn random_side(rng: &mut StdRng, keys: usize, wildcard: f64, index: u32) -> Side {
		let mut key = Cube::default();

		for tape in 0..keys {
			if rng.random_bool(wildcard) {
				continue;
			}

			if rng.random_bool(0.5) {
				key.zeros |= 1 << tape;
			} else {
				key.ones |= 1 << tape;
			}
		}

		Side {
			key,
			out: Cube::default(),
			index,
		}
	}

	/// Whether no tape reads the first symbol in one key and the second in the other.
	fn compatible(lhs: Cube, rhs: Cube, keys: usize) -> bool {
		(0..keys).all(|tape| {
			let reads = |cube: Cube| (cube.zeros >> tape & 1, cube.ones >> tape & 1);

			!matches!(
				(reads(lhs), reads(rhs)),
				((1, 0), (0, 1)) | ((0, 1), (1, 0))
			)
		})
	}

	#[test]
	fn join_pairs() {
		let mut rng = StdRng::seed_from_u64(7);

		for case in 0..400 {
			let keys = rng.random_range(0..=8);
			let wildcard = [0.0, 0.2, 0.6][case % 3];
			let mut left: Vec<Side> = (0..rng.random_range(0..40))
				.map(|index| random_side(&mut rng, keys, wildcard, index))
				.collect();

			let mut right: Vec<Side> = (0..rng.random_range(0..40))
				.map(|index| random_side(&mut rng, keys, wildcard, index))
				.collect();

			let mut expected: Vec<(u32, u32)> = left
				.iter()
				.flat_map(|lhs| right.iter().map(move |rhs| (lhs, rhs)))
				.filter(|(lhs, rhs)| compatible(lhs.key, rhs.key, keys))
				.map(|(lhs, rhs)| (lhs.index, rhs.index))
				.collect();

			expected.sort_unstable();

			let mut found = Vec::new();
			let flow = join(&mut left, &mut right, low_bits(keys), &mut |lhs, rhs| {
				found.push((lhs.index, rhs.index));
				ControlFlow::<()>::Continue(())
			});
			found.sort_unstable();

			assert_eq!(flow, ControlFlow::Continue(()));
			assert_eq!(found, expected, "case {case}");
		}
	}

	/// The letters of `cube` over `tapes` tapes, bit `t` set where tape `t` reads its second symbol.
	fn letters(cube: Cube, tapes: usize) -> impl Iterator<Item = u64> {
		(0..1_u64 << tapes).filter(move |&letter| {
			(0..tapes).all(|tape| match letter >> tape & 1 {
				0 => cube.ones >> tape & 1 == 0,
				_ => cube.zeros >> tape & 1 == 0,
			})
		})
	}

	#[test]
	fn coalesce_letters() {
		let zero = Cube { zeros: 1, ones: 0 };
		let one = Cube { zeros: 0, ones: 1 };
		let mut cubes = vec![zero, one, zero];
		coalesce(&mut cubes, 1);
		assert_eq!(cubes, [Cube::default()]);

		let mut rng = StdRng::seed_from_u64(11);

		for case in 0..400 {
			let tapes = rng.random_range(1..=5);
			let mut cubes: Vec<Cube> = (0..rng.random_range(0..12))
				.map(|_| random_side(&mut rng, tapes, 0.3, 0).key)
				.collect();

			let expected: BTreeSet<u64> = cubes
				.iter()
				.flat_map(|&cube| letters(cube, tapes))
				.collect();

			let count = cubes.len();

			coalesce(&mut cubes, tapes);
			let found: BTreeSet<u64> = cubes
				.iter()
				.flat_map(|&cube| letters(cube, tapes))
				.collect();

			assert!(cubes.len() <= count);
			assert_eq!(found, expected, "case {case}");
		}
	}
}
