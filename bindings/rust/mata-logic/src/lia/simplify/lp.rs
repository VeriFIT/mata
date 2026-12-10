//! LP bounds. The `<=` and `=` atoms among the conjuncts of a block, at least
//! two, span a polyhedron P over the rationals that holds every integer point
//! where they hold. An exact simplex over P rewrites the other atoms of the
//! block outside its inner blocks. A term takes integer values at integer
//! points, so each rewrite is an equivalence where the conjuncts hold.
//!
//! - Refute. If P has no rational point, the block is false.
//! - Decide. `t <= c` is true if P has no point with `t >= c + 1`, and false if
//!   it has none with `t <= c`. `t = c` is false if P has no point with
//!   `t = c`, and true if it has none with `t <= c - 1` and none with
//!   `t >= c + 1`. A disequation is the negation of its equation.
//! - Linearize. A congruence over t, its coefficients taken modulo m closest to
//!   0, becomes equations over the range of t on P as in
//!   [`intervals`](super::intervals). Each end of the range is the optimum of t
//!   rounded inward, kept only if P has no point beyond it.
//! - Fix. A variable of the block whose range on P is one integer k gets the
//!   conjunct `x = k`, which the unit rule then removes.
//!
//! A check gives up after [`MAX_PIVOTS`] pivots, and one application of the
//! rule makes at most [`MAX_PROBES`] checks of a bound on P. After an overflow
//! every later check gives up.

use std::collections::BTreeMap;

use num_integer::{div_ceil, div_floor};
use rustc_hash::{FxHashMap, FxHashSet};

use super::intervals::{is_constraint, minus, nearest_terms};
use super::{Block, Simplifier};
use crate::Var;
use crate::lia::atom::{Atom, Interval, Relation};
use crate::lia::expr::{Node, NodeId};
use crate::lia::simplex::{Col, GaveUp, Overflow, Simplex};

/// The most pivots of one simplex check.
const MAX_PIVOTS: u64 = 5_000;

/// The most probes of one application of the rule.
const MAX_PROBES: usize = 4_000;

/// A simplex over the variables and the terms of a block.
#[derive(Default)]
struct Lp {
	simplex: Simplex,
	vars: FxHashMap<Var, Col>,
	terms: FxHashMap<BTreeMap<Var, i128>, Col>,
	probes: usize,
	/// Whether the simplex overflowed, which left its values broken.
	overflowed: bool,
}

/// An atom to decide, with the column of its terms.
struct Candidate {
	id: NodeId,
	col: Col,
	relation: Relation,
	constant: i128,
}

impl Lp {
	/// The column of the sum of `terms`, defined at its first use.
	fn column(&mut self, terms: BTreeMap<Var, i128>) -> Col {
		if let Some(&col) = self.terms.get(&terms) {
			return col;
		}

		let row: Vec<(Col, i128)> = terms
			.iter()
			.map(|(&var, &a)| {
				let col = *self
					.vars
					.entry(var)
					.or_insert_with(|| self.simplex.column());

				(col, a)
			})
			.collect();

		let col = self.simplex.define(&row);
		self.terms.insert(terms, col);

		col
	}

	/// The result of `call` on the simplex, or `None` if it gives up.
	fn run<T>(&mut self, call: impl FnOnce(&mut Simplex) -> Result<T, GaveUp>) -> Option<T> {
		if self.overflowed {
			return None;
		}

		let result = call(&mut self.simplex);
		self.overflowed = matches!(result, Err(GaveUp::Overflow));

		result.ok()
	}

	/// Whether P has no point with `low <= col <= high`, false if the simplex
	/// gives up or the probes ran out.
	fn is_outside(&mut self, col: Col, low: Option<i128>, high: Option<i128>) -> bool {
		if self.probes == MAX_PROBES {
			return false;
		}

		self.probes += 1;
		let within = self.run(|simplex| {
			simplex.push();
			let within = is_feasible_within(simplex, col, low, high);
			simplex.pop();

			within
		});

		within == Some(false)
	}

	/// The value of `col <= c` on P, if P decides it.
	fn at_most(&mut self, col: Col, c: i128) -> Option<bool> {
		if let Some(above) = c.checked_add(1)
			&& self.is_outside(col, Some(above), None)
		{
			Some(true)
		} else if self.is_outside(col, None, Some(c)) {
			Some(false)
		} else {
			None
		}
	}

	/// The value of `col = c` on P, if P decides it.
	fn equal(&mut self, col: Col, c: i128) -> Option<bool> {
		if self.is_outside(col, Some(c), Some(c)) {
			Some(false)
		} else if let Some(below) = c.checked_sub(1)
			&& let Some(above) = c.checked_add(1)
			&& self.is_outside(col, None, Some(below))
			&& self.is_outside(col, Some(above), None)
		{
			Some(true)
		} else {
			None
		}
	}

	/// The integers that `col` takes on P, each end rounded inward and checked,
	/// and infinite where it is unbounded or unknown.
	fn range(&mut self, col: Col) -> Interval {
		let high = self.end(col, true);
		let low = self.end(col, false);

		Interval { low, high }
	}

	/// The largest integer that `col` takes on P, the least if not `up`.
	fn end(&mut self, col: Col, up: bool) -> Option<i128> {
		let optimum = self.run(|simplex| {
			if simplex.is_feasible(MAX_PIVOTS)? {
				simplex.optimize(col, up, MAX_PIVOTS)
			} else {
				Ok(None)
			}
		})??;

		if up {
			let bound = div_floor(*optimum.numer(), *optimum.denom());
			let beyond = bound.checked_add(1)?;

			self.is_outside(col, Some(beyond), None).then_some(bound)
		} else {
			let bound = div_ceil(*optimum.numer(), *optimum.denom());
			let beyond = bound.checked_sub(1)?;

			self.is_outside(col, None, Some(beyond)).then_some(bound)
		}
	}
}

/// Whether the simplex has a point within its bounds and `low <= col <= high`,
/// which it adds to the bounds.
fn is_feasible_within(
	simplex: &mut Simplex,
	col: Col,
	low: Option<i128>,
	high: Option<i128>,
) -> Result<bool, GaveUp> {
	if !bound(simplex, col, low, high)? {
		return Ok(false);
	}

	simplex.is_feasible(MAX_PIVOTS)
}

/// Sets `low <= col <= high`, or returns false if that crosses a bound of `col`.
fn bound(
	simplex: &mut Simplex,
	col: Col,
	low: Option<i128>,
	high: Option<i128>,
) -> Result<bool, Overflow> {
	if let Some(low) = low
		&& !simplex.assert_lower(col, low)?
	{
		return Ok(false);
	}

	if let Some(high) = high
		&& !simplex.assert_upper(col, high)?
	{
		return Ok(false);
	}

	Ok(true)
}

impl Simplifier<'_> {
	/// Applies the rules of this module to the conjuncts of `block`, and whether
	/// one did.
	pub(super) fn lp(&mut self, block: &mut Block) -> bool {
		if self.is_deep(block) {
			return false;
		}

		let constraints: Vec<NodeId> = block
			.conjuncts
			.iter()
			.copied()
			.filter(|&id| is_constraint(&self.nodes[id]))
			.collect();

		if constraints.len() < 2 {
			return false;
		}

		// Every column is defined before a bound is set.
		let mut lp = Lp::default();
		let rows: Vec<(Col, &Atom)> = constraints
			.iter()
			.map(|&id| {
				let Node::Atom(atom) = &self.nodes[id] else {
					unreachable!("a constraint is an atom");
				};

				(lp.column(atom.terms().collect()), atom)
			})
			.collect();

		let candidates = self.lp_candidates(block, &mut lp);

		let feasible = lp.run(|simplex| {
			for &(col, atom) in &rows {
				let high = atom.constant();
				let low = (atom.relation() == Relation::Eq).then_some(high);
				if !bound(simplex, col, low, Some(high))? {
					return Ok(false);
				}
			}

			simplex.is_feasible(MAX_PIVOTS)
		});

		match feasible {
			Some(true) => {}
			Some(false) => {
				block.conjuncts = vec![self.nodes.constant(false)];
				return true;
			}
			None => return false,
		}

		let decided = self.lp_decided(&mut lp, &candidates);
		let fixed = self.lp_fixed(&mut lp, block);

		if decided.is_empty() && fixed.is_empty() {
			return false;
		}

		let mut memo = FxHashMap::default();
		let rewritten: Vec<NodeId> = block
			.conjuncts
			.iter()
			.map(|&id| {
				if is_constraint(&self.nodes[id]) {
					id
				} else {
					self.decide_under(id, &decided, &mut memo)
				}
			})
			.chain(fixed)
			.collect();

		let conjuncts = self.conjuncts(&rewritten);
		if conjuncts == block.conjuncts {
			return false;
		}

		let falsity = self.nodes.constant(false);
		block.conjuncts = if conjuncts.contains(&falsity) {
			vec![falsity]
		} else {
			conjuncts
		};

		true
	}

	/// The atoms among `candidates` that P decides or linearizes, with what
	/// they become.
	fn lp_decided(&mut self, lp: &mut Lp, candidates: &[Candidate]) -> FxHashMap<NodeId, NodeId> {
		let mut decided = FxHashMap::default();

		for candidate in candidates {
			let col = candidate.col;
			let c = candidate.constant;

			let node = match candidate.relation {
				Relation::Le => lp.at_most(col, c).map(|value| self.nodes.constant(value)),
				Relation::Eq => lp.equal(col, c).map(|equal| self.nodes.constant(equal)),
				Relation::Ne => lp.equal(col, c).map(|equal| self.nodes.constant(!equal)),
				Relation::Cong(_) | Relation::Incong(_) => {
					let range = lp.range(col);
					self.linearized(candidate.id, range)
				}
			};

			if let Some(node) = node {
				decided.insert(candidate.id, node);
			}
		}

		decided
	}

	/// The equations `x = k` of the variables of `block` that P fixes, except
	/// those already among its conjuncts.
	fn lp_fixed(&mut self, lp: &mut Lp, block: &Block) -> Vec<NodeId> {
		let pinned: Vec<(Var, Col)> = lp
			.vars
			.iter()
			.filter(|(var, _)| block.vars.contains(var))
			.map(|(&var, &col)| (var, col))
			.collect();

		let mut fixed = Vec::new();

		for (var, col) in pinned {
			let range = lp.range(col);

			if let Some(value) = range.low
				&& range.high == Some(value)
				&& let Some(linear) = minus(var, value)
				&& let Some(equation) = self.nodes.atom(&linear, Relation::Eq)
				&& !block.conjuncts.contains(&equation)
			{
				fixed.push(equation);
			}
		}

		fixed
	}

	/// The atoms to decide, outside the atoms of P and the inner blocks of
	/// `block`, over variables of P, with their columns in `lp`.
	fn lp_candidates(&self, block: &Block, lp: &mut Lp) -> Vec<Candidate> {
		let mut candidates = Vec::new();
		let mut seen = FxHashSet::default();
		let mut stack: Vec<NodeId> = block
			.conjuncts
			.iter()
			.copied()
			.filter(|&id| !is_constraint(&self.nodes[id]))
			.collect();

		while let Some(id) = stack.pop() {
			if !seen.insert(id) {
				continue;
			}

			match &self.nodes[id] {
				Node::Atom(atom) => {
					if !atom.vars().all(|var| lp.vars.contains_key(&var)) {
						continue;
					}

					// A congruence is linearized over its coefficients closest
					// to 0.
					let terms = match atom.relation() {
						Relation::Cong(modulus) | Relation::Incong(modulus) => {
							nearest_terms(atom, modulus.get()).collect()
						}
						Relation::Le | Relation::Eq | Relation::Ne => atom.terms().collect(),
					};

					candidates.push(Candidate {
						id,
						col: lp.column(terms),
						relation: atom.relation(),
						constant: atom.constant(),
					});
				}
				Node::Quant { .. } | Node::Const(_) | Node::Bool(_) => {}
				_ => stack.extend_from_slice(self.nodes.children(id)),
			}
		}

		candidates
	}

	/// `id` with the atoms of `decided` replaced, outside its inner blocks.
	fn decide_under(
		&mut self,
		id: NodeId,
		decided: &FxHashMap<NodeId, NodeId>,
		memo: &mut FxHashMap<NodeId, NodeId>,
	) -> NodeId {
		if let Some(&node) = decided.get(&id).or_else(|| memo.get(&id)) {
			return node;
		}

		let node = match &self.nodes[id] {
			Node::Atom(_) | Node::Quant { .. } | Node::Const(_) | Node::Bool(_) => id,
			_ => {
				let children = self.nodes.children(id).to_vec();
				let rewritten: Vec<NodeId> = children
					.iter()
					.map(|&child| self.decide_under(child, decided, memo))
					.collect();

				if rewritten == children {
					id
				} else {
					self.nodes.with_children(id, &rewritten)
				}
			}
		};

		memo.insert(id, node);

		node
	}
}
