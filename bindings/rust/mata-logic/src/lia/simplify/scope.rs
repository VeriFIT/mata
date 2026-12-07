//! Miniscoping of an inner block `exists B. c_1 and ... and c_n`, read as its dual for a forall.
//!
//! - The conjuncts that read no variable of B move out of the block.
//! - The others split into blocks that share no variable.
//! - A block over a single disjunction `exists B. (a or b)` becomes `(exists B. a) or (exists B. b)`, and the rules
//!   run on each part.

use std::collections::BTreeSet;

use super::{Block, Simplifier};
use crate::Var;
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

	/// The blocks of the disjuncts of the single conjunct of `block`, or `None` if it is not a disjunction.
	fn split(&mut self, quantifier: Quantifier, block: &Block) -> Option<NodeId> {
		let [conjunct] = block.conjuncts[..] else {
			return None;
		};

		let disjuncts: Vec<NodeId> = match &self.nodes[conjunct] {
			Node::Or(operands) => operands.to_vec(),
			&Node::Not(inner) => match &self.nodes[inner] {
				Node::And(operands) => {
					let operands = operands.clone();

					operands
						.iter()
						.map(|&operand| self.nodes.not(operand))
						.collect()
				}
				_ => return None,
			},
			_ => return None,
		};

		let mut parts = Vec::with_capacity(disjuncts.len());

		for disjunct in disjuncts {
			let mut part = Block {
				vars: block.vars.clone(),
				conjuncts: self.conjuncts(&[disjunct]),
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
}
