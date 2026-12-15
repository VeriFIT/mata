//! Series reduction on a bound Int x of a block, which shortens chains of bounds
//! as resistors in series combine.
//!
//! Take a conjunct `x <= u`, with the coefficient 1 on x. If every other atom
//! that reads x gets no less true as x rises, in the polarity it occurs in,
//! then `exists x. x <= u and phi` is phi at `x = u`. A model with x below u
//! stays a model with x raised to u, as each atom only gets truer and `x <= u`
//! still holds. Likewise downwards for `x >= u`. This is Fourier-Motzkin
//! through disjunctions for one opposing bound.
//!
//! An inequality over x gets false either as x rises or as it falls, by the
//! sign of x and its polarity. An equation, a disequation and a congruence can
//! get false either way, and so does each atom under an iff or in the condition
//! of an ite, as it occurs in both polarities. The atoms under a block that
//! binds x count too, which only stops the rule more often.

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Block, Recipe, Signed, Simplifier};
use crate::Var;
use crate::lia::atom::Relation;
use crate::lia::expr::{Node, NodeId};

/// A way that a variable moves.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Direction {
	Up,
	Down,
}

/// The atoms that may get false as a variable moves one way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Against {
	One(NodeId),
	Several,
}

impl Simplifier<'_> {
	/// Removes a variable of `block` at its bound, if each other atom that reads
	/// it gets no less true as it moves to the bound.
	pub(super) fn monotone(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>) -> bool {
		let against = self.against(block);

		for index in 0..block.conjuncts.len() {
			let id = block.conjuncts[index];
			let Node::Atom(atom) = &self.nodes[id] else {
				continue;
			};

			if atom.relation() != Relation::Le {
				continue;
			}

			// `x + t <= 0` bounds x above, so x rises to it, and `-x + t <= 0`
			// below. The bound is among the atoms that get false past it.
			let bounds: Vec<Var> = atom
				.terms()
				.filter_map(|(var, coefficient)| {
					let direction = match coefficient {
						1 => Direction::Up,
						-1 => Direction::Down,
						_ => return None,
					};

					let only =
						block.vars.contains(&var) && against[&(var, direction)] == Against::One(id);

					only.then_some(var)
				})
				.collect();

			for var in bounds {
				if self.solve_for(block, recipes, index, var) {
					return true;
				}
			}
		}

		false
	}

	/// The atoms among the conjuncts of `block`, at any depth, that may get false
	/// as a variable of `block` moves each way.
	fn against(&self, block: &Block) -> FxHashMap<(Var, Direction), Against> {
		let mut against: FxHashMap<(Var, Direction), Against> = FxHashMap::default();
		let mut seen: FxHashSet<Signed> = FxHashSet::default();
		let mut stack: Vec<Signed> = block
			.conjuncts
			.iter()
			.map(|&id| Signed { id, positive: true })
			.collect();

		let both = |id| [true, false].map(|positive| Signed { id, positive });

		while let Some(signed) = stack.pop() {
			if !seen.insert(signed) {
				continue;
			}

			match &self.nodes[signed.id] {
				Node::Const(_) | Node::Bool(_) => {}
				Node::Atom(atom) => {
					for (var, coefficient) in atom.terms() {
						if !block.vars.contains(&var) {
							continue;
						}

						// `a*x + t <= c` in positive polarity gets false as `a*x` grows.
						let directions: &[Direction] = match atom.relation() {
							Relation::Le if (coefficient > 0) == signed.positive => {
								&[Direction::Up]
							}
							Relation::Le => &[Direction::Down],
							_ => &[Direction::Up, Direction::Down],
						};

						for &direction in directions {
							let only = against
								.entry((var, direction))
								.or_insert(Against::One(signed.id));

							if *only != Against::One(signed.id) {
								*only = Against::Several;
							}
						}
					}
				}
				&Node::Not(inner) => stack.push(Signed {
					id: inner,
					positive: !signed.positive,
				}),
				Node::And(operands) | Node::Or(operands) => {
					stack.extend(operands.iter().map(|&id| Signed { id, ..signed }));
				}
				&Node::Iff([lhs, rhs]) => stack.extend(both(lhs).into_iter().chain(both(rhs))),
				&Node::Ite([condition, then, otherwise]) => {
					let branches = [then, otherwise].map(|id| Signed { id, ..signed });
					stack.extend(both(condition).into_iter().chain(branches));
				}
				&Node::Quant { body, .. } => stack.push(Signed { id: body, ..signed }),
			}
		}

		against
	}
}
