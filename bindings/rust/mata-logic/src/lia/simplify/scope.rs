//! Miniscoping of an inner block `exists B. c_1 and ... and c_n`, read as its dual for a forall.
//!
//! - The conjuncts that read no variable of B move out of the block.
//! - The others split into blocks that share no variable.
//! - A block over a single disjunction `exists B. (a or b)` becomes `(exists B. a) or (exists B. b)`, and the rules
//!   run on each part. So does a block `exists B. (e_1 or ... or e_k) and rest`
//!   whose disjunction holds at most [`MAX_VALUES`] equations, each with the
//!   coefficient 1 or -1 on a variable of B, which Unit then removes.

use std::collections::BTreeSet;

use super::intervals::MAX_VALUES;
use super::{Block, Simplifier};
use crate::Var;
use crate::lia::atom::Relation;
use crate::lia::expr::{Node, NodeId, Quantifier};

impl Simplifier<'_> {
	/// `block` under `quantifier` miniscoped, or `None` if it does not split.
	pub(super) fn scope(&mut self, quantifier: Quantifier, block: &Block) -> Option<NodeId> {
		let mut outside = Vec::new();
		let mut components: Vec<Block> = Vec::new();

		for &conjunct in &block.conjuncts {
			let mut vars: BTreeSet<Var> = self
				.free(conjunct)
				.intersection(&block.vars)
				.copied()
				.collect();

			if vars.is_empty() {
				outside.push(conjunct);

				continue;
			}

			let mut conjuncts = vec![conjunct];
			let (joined, apart): (Vec<Block>, Vec<Block>) = components
				.into_iter()
				.partition(|component| !component.vars.is_disjoint(&vars));
			components = apart;

			for component in joined {
				vars.extend(component.vars);
				conjuncts.extend(component.conjuncts);
			}

			components.push(Block { vars, conjuncts });
		}

		if outside.is_empty() {
			return match components.as_slice() {
				[component] => self.split(quantifier, component),
				_ if components.len() > 1 => Some(self.parts(quantifier, outside, components)),
				_ => None,
			};
		}

		Some(self.parts(quantifier, outside, components))
	}

	/// The junction of the conjuncts `outside` and the blocks of `components`.
	fn parts(
		&mut self,
		quantifier: Quantifier,
		outside: Vec<NodeId>,
		components: Vec<Block>,
	) -> NodeId {
		let mut parts = Vec::with_capacity(outside.len() + components.len());

		for conjunct in outside {
			parts.push(match quantifier {
				Quantifier::Exists => conjunct,
				Quantifier::Forall => self.nodes.not(conjunct),
			});
		}

		for component in components {
			let part = self
				.scope(quantifier, &component)
				.unwrap_or_else(|| self.close(quantifier, &component));
			parts.push(part);
		}

		match quantifier {
			Quantifier::Exists => self.nodes.and(parts),
			Quantifier::Forall => self.nodes.or(parts),
		}
	}

	/// The blocks of `block` with a conjunct replaced by each of its disjuncts, or
	/// `None` if no conjunct splits. That is the single conjunct, or a disjunction
	/// of unit equations.
	fn split(&mut self, quantifier: Quantifier, block: &Block) -> Option<NodeId> {
		let index = match block.conjuncts[..] {
			[_] => 0,
			_ => self.units(block)?,
		};
		let disjuncts = self.disjuncts(block.conjuncts[index])?;

		let mut parts = Vec::with_capacity(disjuncts.len());

		for disjunct in disjuncts {
			let mut conjuncts = block.conjuncts.clone();
			conjuncts[index] = disjunct;
			let mut part = Block {
				vars: block.vars.clone(),
				conjuncts: self.conjuncts(&conjuncts),
			};
			let node = self
				.block(quantifier, &mut part)
				.unwrap_or_else(|| self.close(quantifier, &part));
			parts.push(node);
		}

		Some(match quantifier {
			Quantifier::Exists => self.nodes.or(parts),
			Quantifier::Forall => self.nodes.and(parts),
		})
	}

	/// The disjuncts of `id`, or `None` if it is not a disjunction.
	pub(super) fn disjuncts(&mut self, id: NodeId) -> Option<Vec<NodeId>> {
		match &self.nodes[id] {
			Node::Or(operands) => Some(operands.to_vec()),
			&Node::Not(inner) => match &self.nodes[inner] {
				Node::And(operands) => {
					let operands = operands.clone();
					let negated = operands
						.iter()
						.map(|&operand| self.nodes.not(operand))
						.collect();

					Some(negated)
				}
				_ => None,
			},
			_ => None,
		}
	}

	/// The index of a conjunct of `block` that is a disjunction of at most
	/// [`MAX_VALUES`] equations, each with the coefficient 1 or -1 on a variable of
	/// the block.
	fn units(&self, block: &Block) -> Option<usize> {
		block.conjuncts.iter().position(|&id| {
			let Node::Or(operands) = &self.nodes[id] else {
				return false;
			};

			operands.len() <= MAX_VALUES
				&& operands.iter().all(|&operand| {
					matches!(&self.nodes[operand], Node::Atom(atom)
					if atom.relation() == Relation::Eq
						&& atom.terms().any(|(var, coefficient)| {
							coefficient.unsigned_abs() == 1 && block.vars.contains(&var)
						}))
				})
		})
	}
}
