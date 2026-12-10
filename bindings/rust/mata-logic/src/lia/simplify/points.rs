//! Test points (Loos-Weispfenning) for the Ints of an inner block.
//!
//! Each atom over an Int x of the block acts, in the polarity it occurs in, as
//!
//! - an upper bound `a*x <= u` with `a > 0`, which holds for x small enough,
//! - a lower bound `a*x >= l`, which holds for x large enough,
//! - a disequation, which fails at one x at most,
//! - or an equation, an upper and a lower bound at once.
//!
//! A congruence over x stops the rule, and so does x under an iff, an ite or a
//! quantifier.
//!
//! With k disequations, `exists x. phi` is phi at x = +inf, each atom at its
//! limit as in [`limit`](super::limit), or phi at one of the points
//! `floor(u / a) - j`, `0 <= j <= k`, of an upper bound. Take a solution x0. If
//! no upper bound holds at x0, phi holds at +inf, since phi is monotone in its
//! atoms taken in their polarity and each atom that holds at x0 holds there.
//! Otherwise let U be the least `floor(u / a)` of the upper bounds that hold at
//! x0. Either x0 is a point of U, as for an equation that holds at x0, or all
//! k + 1 points of U lie in (x0, U]. There each bound that holds at x0 still
//! holds, and one of the points avoids every disequation. Dually with the lower
//! bounds, the points `ceil(l / a) + j` and -inf. The rule takes the side with
//! fewer points.
//!
//! The point `floor(u / a)` is `(u - r) / a` under `u - r = 0 (mod a)`, one copy
//! for each `0 <= r < a`, with each atom over x multiplied by a.
//!
//! The rule applies only to an inner block, and only if it removes every Int,
//! since a block that stays only grows. The other rules run after each variable,
//! and the copies of the block are at most [`MAX_COPIES`] in all. On the top
//! block the model would need the copy that holds.

use std::collections::BTreeSet;

use rustc_hash::{FxHashMap, FxHashSet};

use super::bounds::Bound;
use super::limit::Infinity;
use super::{Block, Signed, Simplifier};
use crate::Var;
use crate::lia::atom::{Modulus, Relation};
use crate::lia::expr::{Node, NodeId};
use crate::lia::linear::Linear;

/// The most copies of a block that its test points make in all.
const MAX_COPIES: usize = 32;

/// The atoms over a variable with the polarities they occur in, by how they
/// bound it.
#[derive(Default)]
struct Sides {
	uppers: BTreeSet<Signed>,
	lowers: BTreeSet<Signed>,
	unequal: BTreeSet<Signed>,
}

/// The test point `x = term / divisor`, where `divisor` divides `term`.
struct Point {
	term: Linear,
	divisor: i128,
}

impl Simplifier<'_> {
	/// Removes the Ints of the inner `block` by test points if that removes all
	/// of them, and whether it did.
	pub(super) fn points(&mut self, block: &mut Block) -> bool {
		let mut trial = block.clone();
		let mut budget = MAX_COPIES;
		let mut removed = false;

		while let Some(copies) = self.test_points(&mut trial, budget) {
			removed = true;
			budget /= copies;
			self.rules(&mut trial, &mut Vec::new(), false);
		}

		if !removed || !self.ints(&trial).is_empty() {
			return false;
		}

		*block = trial;

		true
	}

	/// Removes an Int of `block` by at most `budget` copies of its conjuncts,
	/// and the number of copies.
	fn test_points(&mut self, block: &mut Block, budget: usize) -> Option<usize> {
		for var in self.ints(block) {
			let Some(sides) = self.sides(&block.conjuncts, var) else {
				continue;
			};

			let Some(copies) = self.copies(block, var, &sides, budget) else {
				continue;
			};

			let count = copies.len();
			let disjunction = self.nodes.or(copies);
			block.conjuncts = self.conjuncts(&[disjunction]);
			block.vars.remove(&var);

			return Some(count);
		}

		None
	}

	/// The atoms over `var` in `conjuncts` by how they bound it, or `None` if
	/// none reads it, or one is a congruence or lies under an iff, an ite or a
	/// quantifier.
	fn sides(&mut self, conjuncts: &[NodeId], var: Var) -> Option<Sides> {
		let mut found = Sides::default();
		let mut seen: FxHashSet<Signed> = FxHashSet::default();
		let mut stack: Vec<Signed> = conjuncts
			.iter()
			.map(|&id| Signed { id, positive: true })
			.collect();

		while let Some(signed) = stack.pop() {
			if !self.free(signed.id).contains(&var) {
				continue;
			}

			if !seen.insert(signed) {
				continue;
			}

			match &self.nodes[signed.id] {
				// `not (a*x <= t)` is `-a*x <= -t - 1`.
				Node::Atom(atom) => match (atom.relation(), signed.positive) {
					(Relation::Le, positive) if (atom.coefficient(var) > 0) == positive => {
						found.uppers.insert(signed);
					}
					(Relation::Le, _) => {
						found.lowers.insert(signed);
					}
					(Relation::Eq, true) | (Relation::Ne, false) => {
						found.uppers.insert(signed);
						found.lowers.insert(signed);
					}
					(Relation::Ne, true) | (Relation::Eq, false) => {
						found.unequal.insert(signed);
					}
					(Relation::Cong(_) | Relation::Incong(_), _) => return None,
				},
				&Node::Not(inner) => stack.push(Signed {
					id: inner,
					positive: !signed.positive,
				}),
				Node::And(operands) | Node::Or(operands) => {
					stack.extend(operands.iter().map(|&id| Signed {
						id,
						positive: signed.positive,
					}));
				}
				_ => return None,
			}
		}

		let read =
			!(found.uppers.is_empty() && found.lowers.is_empty() && found.unequal.is_empty());

		read.then_some(found)
	}

	/// The conjunctions of the conjuncts of `block` at the test points of `var`
	/// on the side with fewer of them, the infinite point first, or `None` if
	/// they are more than `budget` or an atom overflows or gets too wide.
	fn copies(
		&mut self,
		block: &Block,
		var: Var,
		sides: &Sides,
		budget: usize,
	) -> Option<Vec<NodeId>> {
		let unequal = i128::try_from(sides.unequal.len()).ok()?;
		let (toward, points) = [
			(Infinity::Plus, &sides.uppers),
			(Infinity::Minus, &sides.lowers),
		]
		.into_iter()
		.filter_map(|(toward, side)| {
			let points = self.side_points(side, var, toward, unequal, budget - 1)?;
			Some((toward, points))
		})
		.min_by_key(|(_, points)| points.len())?;

		let mut done = FxHashMap::default();
		let limits: Vec<NodeId> = block
			.conjuncts
			.iter()
			.map(|&id| self.at_limit(id, var, toward, &mut done))
			.collect();

		let mut copies = vec![self.nodes.and(limits)];

		for point in points {
			let mut done = FxHashMap::default();
			let mut substituted = block
				.conjuncts
				.iter()
				.map(|&id| {
					self.nodes
						.substitute(id, var, &point.term, point.divisor, &mut done)
				})
				.collect::<Option<Vec<NodeId>>>()?;

			if let Some(modulus) = Modulus::new(point.divisor) {
				substituted.push(self.nodes.atom(&point.term, Relation::Cong(modulus))?);
			}

			copies.push(self.nodes.and(substituted));
		}

		Some(copies)
	}

	/// The test points of the bounds in `side`, which fail toward `toward`, each
	/// with `unequal` more points away from it, or `None` if they are more than
	/// `most` or overflow.
	fn side_points(
		&self,
		side: &BTreeSet<Signed>,
		var: Var,
		toward: Infinity,
		unequal: i128,
		most: usize,
	) -> Option<Vec<Point>> {
		let mut points = Vec::new();

		for signed in side {
			let Node::Atom(atom) = &self.nodes[signed.id] else {
				unreachable!("bounds are atoms");
			};

			let bound = if signed.positive {
				Bound::new(atom, var)
			} else {
				Bound::new(&atom.negate(), var)
			}?;

			// The last x with `a*x <= u` is `(u - r) / a` for the r in `0..a`
			// that makes it exact, and the first with `a*x >= l` is
			// `(l + r) / a`.
			for r in 0..bound.coefficient {
				for j in 0..=unequal {
					if points.len() == most {
						return None;
					}

					let step = bound.coefficient.checked_mul(j)?;
					let mut term = bound.rest.clone();
					term.constant = term
						.constant
						.checked_sub(toward.sign() * r)?
						.checked_sub(toward.sign() * step)?;

					points.push(Point {
						term,
						divisor: bound.coefficient,
					});
				}
			}
		}

		Some(points)
	}
}
