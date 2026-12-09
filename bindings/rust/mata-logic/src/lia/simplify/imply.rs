//! Imply. A conjunct that another conjunct implies goes, since a query multiplies
//! the states of its conjuncts and the lazy join builds each one it joins.
//!
//! The implication is read from the structure of the two formulas, with
//! negations pushed down: a conjunction implies what one of its operands implies
//! and a disjunction what all of them imply, a formula implies a conjunction that
//! it implies operand by operand and a disjunction with an operand that it
//! implies, a block implies a block of the same quantifier and as many variables
//! whose body its body implies with the variables paired in order, and an atom
//! implies another over the same sum that is looser (see [`atom_implies`]). Each
//! conjunct gets at most [`MAX_STEPS`] steps, so the rule misses implications but
//! never drops a conjunct that another one does not imply. A conjunct that
//! implies the negation of another makes the conjunction false.

use std::borrow::Cow;

use crate::Var;
use crate::lia::atom::{Atom, Modulus, Relation};
use crate::lia::expr::{Node, NodeId, Quantifier};

use super::Simplifier;

/// The most steps that the conjuncts spend on implying one conjunct.
const MAX_STEPS: usize = 1024;

/// A node, or its negation if not `positive`.
#[derive(Clone, Copy)]
struct Signed {
	id: NodeId,
	positive: bool,
}

/// A signed node with its negation pushed one level down.
enum View<'a> {
	Const(bool),
	Atom(Cow<'a, Atom>),
	/// The operands, conjoined if `and`, else disjoined.
	Operands {
		and: bool,
		operands: &'a [NodeId],
		positive: bool,
	},
	Block {
		quantifier: Quantifier,
		vars: &'a [Var],
		body: Signed,
	},
	/// A node that only equals itself here.
	Opaque,
}

/// The bound variables of the implying side paired with those of the implied side.
struct Renaming(Vec<(Var, Var)>);

impl Renaming {
	fn is_identity(&self) -> bool {
		self.0.iter().all(|(from, to)| from == to)
	}

	/// The terms of `atom` with its variables renamed, ascending, or `None` if a variable of `atom` that is not
	/// renamed is bound on the other side.
	fn terms(&self, atom: &Atom) -> Option<Vec<(Var, i128)>> {
		let mut terms = Vec::with_capacity(atom.vars().count());

		for (var, coefficient) in atom.terms() {
			let renamed = match self.0.iter().rev().find(|(from, _)| *from == var) {
				Some(&(_, to)) => to,
				None if self.0.iter().any(|&(_, to)| to == var) => return None,
				None => var,
			};
			terms.push((renamed, coefficient));
		}

		terms.sort_unstable();

		Some(terms)
	}
}

impl Simplifier<'_> {
	/// Removes each conjunct that another one implies, of two that imply each
	/// other the later one, or makes the conjunction false if a conjunct implies
	/// the negation of another.
	pub(super) fn imply(&mut self, conjuncts: &mut Vec<NodeId>) {
		let mut kept = vec![true; conjuncts.len()];
		let mut contradiction = false;

		'conjuncts: for (index, &id) in conjuncts.iter().enumerate() {
			let mut steps = MAX_STEPS;

			for (by, &other) in conjuncts.iter().enumerate() {
				if by == index || !kept[by] {
					continue;
				}

				let other = Signed {
					id: other,
					positive: true,
				};
				let mut implies = |positive| {
					self.implies(
						other,
						Signed { id, positive },
						&mut Renaming(Vec::new()),
						&mut steps,
					)
				};

				if implies(false) {
					contradiction = true;
					break 'conjuncts;
				}

				if implies(true) {
					kept[index] = false;
					break;
				}
			}
		}

		if contradiction {
			*conjuncts = vec![self.nodes.constant(false)];
			return;
		}

		let mut kept = kept.into_iter();
		conjuncts.retain(|_| kept.next().expect("a flag per conjunct"));
	}

	/// Whether `p` implies `q` by the rules of the module, reading the bound
	/// variables of `p` through `renaming`; false once `steps` run out.
	fn implies(&self, p: Signed, q: Signed, renaming: &mut Renaming, steps: &mut usize) -> bool {
		if *steps == 0 {
			return false;
		}

		*steps -= 1;

		if p.id == q.id && p.positive == q.positive && renaming.is_identity() {
			return true;
		}

		match (self.view(p), self.view(q)) {
			(View::Const(false), _) | (_, View::Const(true)) => true,
			(
				_,
				View::Operands {
					and: true,
					operands,
					positive,
				},
			) => operands
				.iter()
				.all(|&id| self.implies(p, Signed { id, positive }, renaming, steps)),
			(
				View::Operands {
					and: false,
					operands,
					positive,
				},
				_,
			) => operands
				.iter()
				.all(|&id| self.implies(Signed { id, positive }, q, renaming, steps)),
			(View::Atom(p), View::Atom(q)) if renaming.0.is_empty() => {
				atom_implies(&p, p.terms(), &q)
			}
			(View::Atom(p), View::Atom(q)) => renaming
				.terms(&p)
				.is_some_and(|terms| atom_implies(&p, terms.iter().copied(), &q)),
			(
				View::Block {
					quantifier,
					vars,
					body,
				},
				View::Block {
					quantifier: other,
					vars: others,
					body: other_body,
				},
			) if quantifier == other && vars.len() == others.len() => {
				let depth = renaming.0.len();
				renaming
					.0
					.extend(vars.iter().copied().zip(others.iter().copied()));
				let implies = self.implies(body, other_body, renaming, steps);
				renaming.0.truncate(depth);

				implies
			}
			(p_view, q_view) => {
				let some_operand_of_q = matches!(q_view, View::Operands { and: false, .. });
				let some_operand_of_p = matches!(p_view, View::Operands { and: true, .. });

				(some_operand_of_q
					&& self
						.operands(q)
						.iter()
						.any(|&q| self.implies(p, q, renaming, steps)))
					|| (some_operand_of_p
						&& self
							.operands(p)
							.iter()
							.any(|&p| self.implies(p, q, renaming, steps)))
			}
		}
	}

	/// The signed operands of a conjunction or disjunction.
	fn operands(&self, signed: Signed) -> Vec<Signed> {
		match self.view(signed) {
			View::Operands {
				operands, positive, ..
			} => operands.iter().map(|&id| Signed { id, positive }).collect(),
			_ => Vec::new(),
		}
	}

	fn view(&self, signed: Signed) -> View<'_> {
		let positive = signed.positive;

		match &self.nodes[signed.id] {
			&Node::Const(value) => View::Const(value == positive),
			Node::Atom(atom) if positive => View::Atom(Cow::Borrowed(atom)),
			Node::Atom(atom) => View::Atom(Cow::Owned(atom.negate())),
			&Node::Not(inner) => self.view(Signed {
				id: inner,
				positive: !positive,
			}),
			Node::And(operands) => View::Operands {
				and: positive,
				operands,
				positive,
			},
			Node::Or(operands) => View::Operands {
				and: !positive,
				operands,
				positive,
			},
			Node::Quant {
				quantifier,
				vars,
				body,
			} => View::Block {
				quantifier: match (quantifier, positive) {
					(quantifier, true) => *quantifier,
					(Quantifier::Exists, false) => Quantifier::Forall,
					(Quantifier::Forall, false) => Quantifier::Exists,
				},
				vars,
				body: Signed {
					id: *body,
					positive,
				},
			},
			Node::Bool(_) | Node::Iff(_) | Node::Ite(_) => View::Opaque,
		}
	}
}

/// Whether `atom`, whose terms renamed are `terms`, implies `other`: over the
/// same sum, `t <= c` implies `t <= d` for `d >= c` and `t != d` for `d > c`,
/// `t = c` implies `t <= d` for `d >= c` and `t != d` for `d != c`, a congruence
/// modulo m implies one modulo a divisor of m with the same residue, as an
/// incongruence modulo a divisor of m implies one modulo m; an atom implies
/// itself.
fn atom_implies(
	atom: &Atom,
	terms: impl Iterator<Item = (Var, i128)> + Clone,
	other: &Atom,
) -> bool {
	let same = other.terms().eq(terms.clone());
	let negated = other
		.terms()
		.eq(terms.map(|(var, coefficient)| (var, -coefficient)));
	let (constant, bound) = (atom.constant(), other.constant());
	let divides = |divisor: Modulus, modulus: Modulus| modulus.get() % divisor.get() == 0;

	match (atom.relation(), other.relation()) {
		(Relation::Le, Relation::Le) => same && constant <= bound,
		(Relation::Le, Relation::Ne) => {
			(same && bound > constant) || (negated && bound < -constant)
		}
		(Relation::Eq, Relation::Le) => {
			(same && constant <= bound) || (negated && -constant <= bound)
		}
		(Relation::Eq, Relation::Ne) => same && constant != bound,
		(Relation::Cong(modulus), Relation::Cong(divisor)) => {
			same && divides(divisor, modulus) && constant % divisor.get() == bound
		}
		(Relation::Cong(modulus), Relation::Incong(divisor)) => {
			same && divides(divisor, modulus) && constant % divisor.get() != bound
		}
		(Relation::Incong(divisor), Relation::Incong(modulus)) => {
			same && divides(divisor, modulus) && bound % divisor.get() == constant
		}
		(relation, other) => relation == other && same && constant == bound,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::lia::expr::Nodes;
	use crate::lia::linear::Linear;
	use crate::{Logic, Padding};

	/// `sum a_i * x_i <= constant`.
	fn at_most(nodes: &mut Nodes, terms: &[(Var, i128)], constant: i128) -> NodeId {
		let mut linear = Linear::from(-constant);

		for &(var, coefficient) in terms {
			*linear.terms.entry(var).or_default() += coefficient;
		}

		nodes.atom(&linear, Relation::Le).expect("small numbers")
	}

	fn exists(nodes: &mut Nodes, var: Var, conjuncts: &[NodeId]) -> NodeId {
		let body = nodes.and(conjuncts.iter().copied());

		nodes.quantifier(Quantifier::Exists, [var].into(), body)
	}

	#[test]
	fn implied_block() {
		let mut logic = Logic::new(Padding::Sign);
		let [w, x, y, z] = ["w", "x", "y", "z"].map(|name| logic.var(name));
		let mut nodes = Nodes::default();

		// `exists y. x + y <= 1 and y >= 0` is `x <= 1`.
		let sum = at_most(&mut nodes, &[(x, 1), (y, 1)], 1);
		let natural = at_most(&mut nodes, &[(y, -1)], 0);
		let narrow = exists(&mut nodes, y, &[sum, natural]);
		// `exists z. x + z <= 2 and z >= -1` is `x <= 3`.
		let sum = at_most(&mut nodes, &[(x, 1), (z, 1)], 2);
		let above = at_most(&mut nodes, &[(z, -1)], 1);
		let wide = exists(&mut nodes, z, &[sum, above]);
		// `exists z. w + z <= 0 and z >= 0` is `w <= 0`.
		let sum = at_most(&mut nodes, &[(w, 1), (z, 1)], 0);
		let natural = at_most(&mut nodes, &[(z, -1)], 0);
		let apart = exists(&mut nodes, z, &[sum, natural]);

		let mut conjuncts = vec![wide, narrow, apart];
		Simplifier::new(&mut nodes).imply(&mut conjuncts);
		assert_eq!(conjuncts, [narrow, apart]);

		let not_wide = nodes.not(wide);
		let mut conjuncts = vec![narrow, not_wide];
		Simplifier::new(&mut nodes).imply(&mut conjuncts);
		assert_eq!(conjuncts, [nodes.constant(false)]);
	}

	#[test]
	fn free_not_bound() {
		let mut logic = Logic::new(Padding::Sign);
		let [y, z] = ["y", "z"].map(|name| logic.var(name));
		let mut nodes = Nodes::default();

		// `exists y. y <= 0 and z >= 5` is `z >= 5`, and `exists z. z >= 5 and z <= 0` is false.
		let low = at_most(&mut nodes, &[(y, 1)], 0);
		let free = at_most(&mut nodes, &[(z, -1)], -5);
		let holds = exists(&mut nodes, y, &[low, free]);
		let low = at_most(&mut nodes, &[(z, 1)], 0);
		let empty = exists(&mut nodes, z, &[free, low]);

		let mut conjuncts = vec![holds, empty];
		Simplifier::new(&mut nodes).imply(&mut conjuncts);
		assert_eq!(conjuncts, [holds, empty]);
	}
}
