//! The infinite test point (Loos-Weispfenning) on a bound Int x of a block.
//!
//! As x goes to `d*inf`, d = 1 or -1, `a*x + t <= c` tends to true for
//! `a*d < 0` and to false for `a*d > 0`, `=` to false and `!=` to true, at any
//! values of the other variables. A congruence has no limit, and neither has an
//! atom that reads a variable bound between the block and the atom, as the
//! point from which it keeps its limit depends on that variable.
//!
//! - Drop. If the conjuncts that read x evaluate to true, three-valued, with
//!   each atom that has a limit at its limit and every other atom unknown, they
//!   hold for every x far enough out at any values of the other variables. So
//!   `exists x. C and R` is `R`.
//! - Pure. If every atom over x has a limit and occurs only in the polarity
//!   that its limit makes true (not in an iff or the condition of an ite), the
//!   conjuncts are monotone toward the limits. `C(x)` implies `C(lim)` for
//!   every x, and `C(lim)` implies `C(x)` for every x far enough out, so
//!   `exists x. C and R` is `C(lim) and R`.
//!
//! The recipe of x tries 1, 2, 4 and so on toward the infinity until the
//! conjuncts that read x hold, which they do by the first power above `|c - t|`
//! for every atom `a*x + t REL c` over x, where each atom is at its limit. The
//! recipe evaluates the conjuncts, so on the top block the rule skips a
//! variable that a quantified conjunct reads. A variable that only atoms read
//! is left to Fourier-Motzkin.

use std::collections::BTreeSet;

use itertools::Itertools;
use num_bigint::BigInt;
use rustc_hash::{FxHashMap, FxHashSet};

use super::{Block, Recipe, Signed, Simplifier, Uses, eval};
use crate::Var;
use crate::lia::atom::{Atom, Relation};
use crate::lia::expr::{Node, NodeId, Nodes, three_valued};

/// The infinity that a variable goes to.
#[derive(Clone, Copy)]
pub(super) enum Infinity {
	Plus,
	Minus,
}

impl Infinity {
	pub(super) fn sign(self) -> i128 {
		match self {
			Infinity::Plus => 1,
			Infinity::Minus => -1,
		}
	}
}

/// A variable that the rule removed toward an infinity, with the conjuncts that
/// read it.
pub(crate) struct Limit {
	pub(super) var: Var,
	toward: Infinity,
	conjuncts: Vec<NodeId>,
}

impl Limit {
	/// The first of 1, 2, 4, ... toward the infinity that makes the conjuncts
	/// hold with `values` for the other variables, or `None` if they still fail
	/// where every atom over the variable is at its limit.
	pub(super) fn value(&self, nodes: &Nodes, values: &FxHashMap<Var, BigInt>) -> Option<BigInt> {
		let holds = |candidate: &BigInt| {
			let value = |var: Var| {
				if var == self.var {
					Some(candidate)
				} else {
					values.get(&var)
				}
			};

			self.conjuncts
				.iter()
				.all(|&id| nodes.eval(id, value, &FxHashSet::default()) == Some(true))
		};

		let last = self
			.conjuncts
			.iter()
			.flat_map(|&id| nodes.post_order(id))
			.filter_map(|id| match &nodes[id] {
				Node::Atom(atom) if atom.coefficient(self.var) != 0 => {
					Some(eval(&atom.rest(self.var), values).bits())
				}
				_ => None,
			})
			.max()
			.unwrap_or(0);

		// The end of i128 comes before 2^127, so that values stay in i128 where
		// they can.
		let end = match self.toward {
			Infinity::Plus => i128::MAX,
			Infinity::Minus => i128::MIN,
		};

		let power = |bits| BigInt::from(self.toward.sign()) << bits;

		(0..=last.min(126))
			.map(power)
			.chain((last >= 127).then(|| BigInt::from(end)))
			.chain((127..=last).map(power))
			.dedup()
			.find(|candidate| holds(candidate))
	}
}

/// The limit of `atom` as `var` goes to `toward`, or `None` if it has none or
/// does not read `var`.
fn atom_limit(atom: &Atom, var: Var, toward: Infinity) -> Option<bool> {
	let coefficient = atom.coefficient(var);
	if coefficient == 0 {
		return None;
	}

	let sign = coefficient.signum() * toward.sign();

	match atom.relation() {
		Relation::Le => Some(sign < 0),
		Relation::Eq => Some(false),
		Relation::Ne => Some(true),
		Relation::Cong(_) | Relation::Incong(_) => None,
	}
}

/// A walk over the conjuncts that read a variable as it goes to an infinity.
struct Walk<'n> {
	nodes: &'n Nodes,
	var: Var,
	toward: Infinity,
	/// The values at the limit of the nodes under no binder.
	values: FxHashMap<NodeId, Option<bool>>,
	/// The nodes and polarities that the purity walk entered, each entered once
	/// under no binder.
	pure: FxHashSet<Signed>,
}

impl Walk<'_> {
	/// The limit of `atom` if it reads the variable and none of `binders`.
	fn limit(&self, atom: &Atom, binders: &BTreeSet<Var>) -> Option<bool> {
		if atom.vars().any(|var| binders.contains(&var)) {
			return None;
		}

		atom_limit(atom, self.var, self.toward)
	}

	/// Whether `id` holds at the limit, or `None` if that is not known, with
	/// `binders` bound between the block and `id`.
	fn value(&mut self, id: NodeId, binders: &BTreeSet<Var>) -> Option<bool> {
		if binders.is_empty()
			&& let Some(&known) = self.values.get(&id)
		{
			return known;
		}

		let nodes = self.nodes;

		let value = match &nodes[id] {
			&Node::Const(value) => Some(value),
			Node::Bool(_) => None,
			Node::Atom(atom) => self.limit(atom, binders),
			&Node::Not(inner) => self.value(inner, binders).map(|value| !value),
			Node::And(operands) | Node::Or(operands) => three_valued(
				operands.iter().map(|&operand| self.value(operand, binders)),
				matches!(nodes[id], Node::Or(_)),
			),
			&Node::Iff([lhs, rhs]) => {
				let lhs = self.value(lhs, binders);
				let rhs = self.value(rhs, binders);

				lhs.zip(rhs).map(|(lhs, rhs)| lhs == rhs)
			}
			&Node::Ite([condition, then, otherwise]) => {
				let then = self.value(then, binders);
				let otherwise = self.value(otherwise, binders);

				match self.value(condition, binders) {
					Some(true) => then,
					Some(false) => otherwise,
					None if then == otherwise => then,
					None => None,
				}
			}
			Node::Quant { vars, .. } if vars.contains(&self.var) => None,
			// A block whose body is known at every value of its variables is too.
			Node::Quant { vars, body, .. } => {
				let inner: BTreeSet<Var> = binders.iter().chain(vars).copied().collect();
				self.value(*body, &inner)
			}
		};

		if binders.is_empty() {
			self.values.insert(id, value);
		}

		value
	}

	/// Whether each atom over the variable under `id`, which holds if
	/// `positive`, has a limit and occurs only where it makes it hold, with
	/// `binders` bound between the block and `id`.
	fn is_pure(&mut self, id: NodeId, positive: bool, binders: &BTreeSet<Var>) -> bool {
		let fresh = self.pure.insert(Signed { id, positive });
		if !fresh && binders.is_empty() {
			return true;
		}

		let nodes = self.nodes;

		match &nodes[id] {
			Node::Const(_) | Node::Bool(_) => true,
			Node::Atom(atom) => {
				atom.coefficient(self.var) == 0 || self.limit(atom, binders) == Some(positive)
			}
			&Node::Not(inner) => self.is_pure(inner, !positive, binders),
			Node::And(operands) | Node::Or(operands) => operands
				.iter()
				.all(|&operand| self.is_pure(operand, positive, binders)),
			Node::Iff(sides) => sides.iter().all(|&side| {
				self.is_pure(side, true, binders) && self.is_pure(side, false, binders)
			}),
			&Node::Ite([condition, then, otherwise]) => {
				self.is_pure(condition, true, binders)
					&& self.is_pure(condition, false, binders)
					&& self.is_pure(then, positive, binders)
					&& self.is_pure(otherwise, positive, binders)
			}
			Node::Quant { vars, .. } if vars.contains(&self.var) => true,
			Node::Quant { vars, body, .. } => {
				let inner: BTreeSet<Var> = binders.iter().chain(vars).copied().collect();
				self.is_pure(*body, positive, &inner)
			}
		}
	}
}

impl Simplifier<'_> {
	/// Removes a bound Int of `block` toward an infinity, the top block if
	/// `top`, with the conjuncts that read it if they hold there, or else with
	/// its atoms replaced by their limits if it is pure.
	pub(super) fn limit(
		&mut self,
		block: &mut Block,
		recipes: &mut Vec<Recipe>,
		top: bool,
		uses: &Uses,
	) -> bool {
		let no_binders = BTreeSet::new();

		for var in self.ints(block) {
			let readers: Vec<NodeId> = uses
				.of(var)
				.iter()
				.map(|&index| block.conjuncts[index])
				.collect();

			if readers
				.iter()
				.all(|&id| matches!(self.nodes[id], Node::Atom(_)))
			{
				continue;
			}

			if top && readers.iter().any(|&id| self.nodes.is_quantified(id)) {
				continue;
			}

			for toward in [Infinity::Plus, Infinity::Minus] {
				let mut walk = Walk {
					nodes: self.nodes,
					var,
					toward,
					values: FxHashMap::default(),
					pure: FxHashSet::default(),
				};

				if readers
					.iter()
					.all(|&id| walk.value(id, &no_binders) == Some(true))
				{
					block.conjuncts.retain(|id| !readers.contains(id));
				} else if readers
					.iter()
					.all(|&id| walk.is_pure(id, true, &no_binders))
				{
					let mut done = FxHashMap::default();
					let limits: Vec<NodeId> = block
						.conjuncts
						.iter()
						.map(|&id| {
							if readers.contains(&id) {
								self.at_limit(id, var, toward, &mut done)
							} else {
								id
							}
						})
						.collect();

					block.conjuncts = self.conjuncts(&limits);
				} else {
					continue;
				}

				block.vars.remove(&var);
				recipes.push(Recipe::Limit(Limit {
					var,
					toward,
					conjuncts: readers,
				}));

				return true;
			}
		}

		false
	}

	/// `root` with each atom over `var` replaced by its limit toward `toward`.
	/// Each such atom outside a block that binds `var` has a limit and reads no
	/// variable bound under `root`. The nodes in `done` have theirs already.
	pub(super) fn at_limit(
		&mut self,
		root: NodeId,
		var: Var,
		toward: Infinity,
		done: &mut FxHashMap<NodeId, NodeId>,
	) -> NodeId {
		let limit = |_, atom: &Atom| atom_limit(atom, var, toward);
		self.nodes.assume(root, limit, &BTreeSet::from([var]), done)
	}
}
