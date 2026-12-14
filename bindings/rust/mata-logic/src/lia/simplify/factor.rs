//! Factoring of an inner block `exists B. c_1 and ... and c_n` (a forall by
//! duality), n >= 2, whose conjuncts are disjunctions that all have the
//! disjuncts `d_1, ..., d_k`, none of which reads a variable of B. With
//! `c_j = d_1 or ... or d_k or r_j`, distributivity gives
//!
//! `d_1 or ... or d_k or exists B. r_1 and ... and r_n`,
//!
//! and the block of the rests goes through the rules on its own. Under forall,
//! a matrix `(S and G_1) or ... or (S and G_n)` so keeps one copy of S outside
//! the block, where the test points would copy S into each instance.

use super::{Block, Simplifier};
use crate::lia::expr::{NodeId, Quantifier};

impl Simplifier<'_> {
	/// `block` under `quantifier` with the disjuncts that all its conjuncts share
	/// and that read no variable of it taken out, or `None` if there are none.
	pub(super) fn factor(&mut self, quantifier: Quantifier, block: &Block) -> Option<NodeId> {
		let [first, others @ ..] = &block.conjuncts[..] else {
			return None;
		};

		if others.is_empty() {
			return None;
		}

		let mut lists = vec![self.disjuncts(*first)?];
		let mut common: Vec<NodeId> = lists[0]
			.iter()
			.copied()
			.filter(|&disjunct| self.free(disjunct).is_disjoint(&block.vars))
			.collect();

		for &conjunct in others {
			if common.is_empty() {
				return None;
			}

			let disjuncts = self.disjuncts(conjunct)?;
			common.retain(|disjunct| disjuncts.contains(disjunct));
			lists.push(disjuncts);
		}

		if common.is_empty() {
			return None;
		}

		let rests: Vec<NodeId> = lists
			.into_iter()
			.map(|disjuncts| {
				let rest = disjuncts
					.into_iter()
					.filter(|disjunct| !common.contains(disjunct));

				self.nodes.or(rest)
			})
			.collect();

		let mut inner = Block {
			vars: block.vars.clone(),
			conjuncts: self.conjuncts(&rests),
		};
		let inner = self
			.block(quantifier, &mut inner)
			.unwrap_or_else(|| self.close(quantifier, &inner));

		let factored = match quantifier {
			Quantifier::Exists => {
				common.push(inner);
				self.nodes.or(common)
			}
			Quantifier::Forall => {
				let mut parts: Vec<NodeId> = common
					.iter()
					.map(|&disjunct| self.nodes.not(disjunct))
					.collect();

				parts.push(inner);

				self.nodes.and(parts)
			}
		};

		Some(factored)
	}
}
