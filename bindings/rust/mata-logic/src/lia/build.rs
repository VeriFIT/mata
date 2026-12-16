//! Props of formulas, built once per node and polarity.
//!
//! - negations go into the atoms, so only quantifier alternations complement;
//! - `iff` and `ite` expand to `and` and `or`, over both polarities of the sides
//!   of an `iff` and of the condition of an `ite`;
//! - a block that binds every free variable of its body is decided right away,
//!   under the options of the query.

use std::ops::Not;

use itertools::Itertools;
use mata_lazy::{Annotation, Heuristic, NodeKind, Plan, PlanView, Policy};
use rustc_hash::{FxHashMap, FxHashSet};

use super::atom::{Atom, MAX_ATOM_VARS, Modulus, Normal, Relation};
use super::expr::{Junction, Node, NodeId, Nodes, Quantifier};
use super::linear::Linear;
use crate::{Error, Logic, Model, Options, Prop, Var};

/// The most states of a complemented quantifier block that a query builds
/// explicitly. A larger block stays lazy.
const BLOCK_STATES: usize = 65_536;

/// Whether a node is built as it is or negated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Polarity {
	Positive,
	Negative,
}

impl Not for Polarity {
	type Output = Polarity;

	fn not(self) -> Polarity {
		match self {
			Polarity::Positive => Polarity::Negative,
			Polarity::Negative => Polarity::Positive,
		}
	}
}

/// The props built so far, by node and polarity.
pub(crate) type Props = FxHashMap<(NodeId, Polarity), Prop>;

/// Builds the props of nodes in a logic.
pub(crate) struct Builder<'a> {
	pub(crate) logic: &'a mut Logic,
	pub(crate) props: &'a mut Props,
	pub(crate) options: &'a Options,
}

/// The conjuncts at the top of a formula, with the existentials there opened.
pub(crate) struct Top {
	pub(crate) conjuncts: Vec<NodeId>,
	pub(crate) opened: FxHashSet<NodeId>,
	/// The free variables and those of the opened existentials, ascending.
	pub(crate) vars: Vec<Var>,
}

enum Task {
	Enter(NodeId, Polarity),
	Exit(NodeId, Polarity),
}

/// The conjuncts at the top of `root`, with the existentials there opened unless
/// another conjunct has one of their variables free.
pub(crate) fn open(nodes: &Nodes, root: NodeId) -> Top {
	let mut free = FxHashMap::default();
	nodes.free_vars(root, &mut free);

	let mut conjuncts = Vec::new();
	let mut opened = FxHashSet::default();
	let mut vars: Vec<Var> = free[&root].iter().copied().collect();
	let mut open = vec![root];

	while let Some(id) = open.pop() {
		match &nodes[id] {
			Node::And(operands) => open.extend_from_slice(operands),
			Node::Quant {
				quantifier: Quantifier::Exists,
				vars: bound,
				body,
			} if !conjuncts
				.iter()
				.chain(&open)
				.any(|other| bound.iter().any(|var| free[other].contains(var))) =>
			{
				opened.insert(id);
				vars.extend_from_slice(bound);
				open.push(*body);
			}
			_ => conjuncts.push(id),
		}
	}

	// A block can rebind a variable of an opened block around it.
	vars.sort_unstable();
	vars.dedup();

	Top {
		conjuncts,
		opened,
		vars,
	}
}

impl Builder<'_> {
	/// The prop of the conjunction of `conjuncts`.
	pub(crate) fn assertion(&mut self, nodes: &Nodes, conjuncts: &[NodeId]) -> Result<Prop, Error> {
		let props = conjuncts
			.iter()
			.map(|&id| self.prop(nodes, id))
			.collect::<Result<_, _>>()?;

		self.balanced(props, Junction::And)
	}

	/// The prop of `root`.
	pub(crate) fn prop(&mut self, nodes: &Nodes, root: NodeId) -> Result<Prop, Error> {
		let mut tasks = vec![Task::Enter(root, Polarity::Positive)];

		while let Some(task) = tasks.pop() {
			match task {
				Task::Enter(id, polarity) => {
					if self.props.contains_key(&(id, polarity)) {
						continue;
					}

					tasks.push(Task::Exit(id, polarity));
					tasks.extend(
						operands(nodes, id, polarity)
							.into_iter()
							.filter(|key| !self.props.contains_key(key))
							.map(|(child, polarity)| Task::Enter(child, polarity)),
					);
				}
				Task::Exit(id, polarity) => {
					if !self.props.contains_key(&(id, polarity)) {
						let prop = self.combine(nodes, id, polarity)?;
						self.props.insert((id, polarity), prop);
					}
				}
			}
		}

		Ok(self.get(root, Polarity::Positive))
	}

	/// The prop of `id` under `polarity`, from the props of its operands.
	fn combine(&mut self, nodes: &Nodes, id: NodeId, polarity: Polarity) -> Result<Prop, Error> {
		let positive = polarity == Polarity::Positive;

		match &nodes[id] {
			Node::Const(value) => self.logic.constant(*value == positive),
			Node::Atom(atom) => self.atom(atom, polarity),
			&Node::Bool(var) => self.atom(&truth(var), polarity),
			Node::Not(inner) => Ok(self.get(*inner, !polarity)),
			Node::And(operands) | Node::Or(operands) => {
				let junction = if matches!(nodes[id], Node::And(_)) == positive {
					Junction::And
				} else {
					Junction::Or
				};

				let props = operands
					.iter()
					.map(|&operand| self.get(operand, polarity))
					.collect();

				self.balanced(props, junction)
			}
			// `l <=> r` is `(l and r) or (not l and not r)`, and its negation
			// swaps the polarity of `r`.
			Node::Iff([lhs, rhs]) => {
				let lhs_true = &self.props[&(*lhs, Polarity::Positive)];
				let lhs_false = &self.props[&(*lhs, Polarity::Negative)];
				let rhs_same = &self.props[&(*rhs, polarity)];
				let rhs_other = &self.props[&(*rhs, !polarity)];

				let same = self.logic.and(lhs_true, rhs_same)?;
				let other = self.logic.and(lhs_false, rhs_other)?;

				self.logic.or(&same, &other)
			}
			Node::Ite([condition, then, otherwise]) => {
				let holds = &self.props[&(*condition, Polarity::Positive)];
				let fails = &self.props[&(*condition, Polarity::Negative)];
				let then = &self.props[&(*then, polarity)];
				let otherwise = &self.props[&(*otherwise, polarity)];

				let then = self.logic.and(holds, then)?;
				let otherwise = self.logic.and(fails, otherwise)?;

				self.logic.or(&then, &otherwise)
			}
			Node::Quant {
				quantifier,
				vars,
				body,
			} => {
				let body = self.get(*body, body_polarity(*quantifier));
				// A positive existential and a negative universal are the block,
				// the others its negation.
				let negated = (*quantifier == Quantifier::Exists) != positive;

				self.block(&body, vars, negated)
			}
		}
	}

	fn get(&self, id: NodeId, polarity: Polarity) -> Prop {
		self.props[&(id, polarity)].clone()
	}

	fn atom(&mut self, atom: &Atom, polarity: Polarity) -> Result<Prop, Error> {
		let vars: Vec<Var> = atom.vars().collect();

		if vars.len() > MAX_ATOM_VARS {
			return Err(Error::AtomTooWide {
				vars: vars.len(),
				max: MAX_ATOM_VARS,
			});
		}

		match polarity {
			Polarity::Positive => self.logic.atom(atom, &vars),
			Polarity::Negative => self.logic.atom(&atom.negate(), &vars),
		}
	}

	/// `exists vars. body`, negated if `negated`, decided right away if it binds
	/// every free variable of `body`.
	fn block(&mut self, body: &Prop, vars: &[Var], negated: bool) -> Result<Prop, Error> {
		if !body.vars().is_empty() && body.vars().iter().all(|var| vars.contains(var)) {
			let holds = model(self.logic, body, self.options)?.is_some();
			return self.logic.constant(holds != negated);
		}

		let block = self.logic.exists(body, vars)?;

		if negated {
			self.logic.not(&block)
		} else {
			Ok(block)
		}
	}

	/// The balanced `junction` of `props`.
	fn balanced(&mut self, props: Vec<Prop>, junction: Junction) -> Result<Prop, Error> {
		let joined = props.into_iter().map(Ok).tree_reduce(|lhs, rhs| {
			let lhs = lhs?;
			let rhs = rhs?;

			match junction {
				Junction::And => self.logic.and(&lhs, &rhs),
				Junction::Or => self.logic.or(&lhs, &rhs),
			}
		});

		joined.unwrap_or_else(|| self.logic.constant(junction.unit()))
	}
}

/// A model of `prop` under `options`, a shortest one, with the [`plan`] of its
/// quantifier blocks.
pub(crate) fn model(logic: &Logic, prop: &Prop, options: &Options) -> Result<Option<Model>, Error> {
	let view = logic.formula().view(prop.term())?;
	// The fewest steps for the fewest bits, and no antichain, whose comparisons
	// cost more than they save on products of atoms.
	let options = options
		.lazy()
		.clone()
		.shortest(true)
		.antichain(false)
		.plan(plan(&view));

	logic.search(prop, &options)
}

/// The [heuristic](Heuristic) plan, with each quantifier block that a complement
/// reads built explicitly, and so reduced, within [`BLOCK_STATES`].
fn plan(view: &PlanView) -> Plan {
	let block = Annotation::eager_within(BLOCK_STATES);

	// A quantifier block is the pad closure of a projection.
	view.nodes
		.iter()
		.filter(|node| node.kind == NodeKind::Complement)
		.filter_map(|node| node.children.first().and_then(|&child| view.node(child)))
		.filter(|operand| operand.kind == NodeKind::PadClosure)
		.fold(Heuristic::new().plan(view), |plan, operand| {
			plan.annotate(operand.term, block)
		})
}

/// The operands that building `id` under `polarity` needs, with their polarities.
fn operands(nodes: &Nodes, id: NodeId, polarity: Polarity) -> Vec<(NodeId, Polarity)> {
	match &nodes[id] {
		Node::Const(_) | Node::Atom(_) | Node::Bool(_) => Vec::new(),
		Node::Not(inner) => vec![(*inner, !polarity)],
		Node::And(operands) | Node::Or(operands) => operands
			.iter()
			.map(|&operand| (operand, polarity))
			.collect(),
		Node::Iff([lhs, rhs]) => vec![
			(*lhs, Polarity::Positive),
			(*lhs, Polarity::Negative),
			(*rhs, polarity),
			(*rhs, !polarity),
		],
		Node::Ite([condition, then, otherwise]) => vec![
			(*condition, Polarity::Positive),
			(*condition, Polarity::Negative),
			(*then, polarity),
			(*otherwise, polarity),
		],
		Node::Quant {
			quantifier, body, ..
		} => vec![(*body, body_polarity(*quantifier))],
	}
}

/// `var = 1 (mod 2)`, the atom of the Bool `var`, true where its first bit is 1.
fn truth(var: Var) -> Atom {
	let linear = Linear {
		constant: -1,
		..Linear::from(var)
	};

	let modulus = Modulus::new(2).expect("2 is a modulus");

	let Some(Normal::Atom(atom)) = Atom::normalize(&linear, Relation::Cong(modulus)) else {
		unreachable!("an atom over one variable");
	};

	atom
}

/// Whether the word `bits` of a Bool variable, low bit first, means true.
pub(crate) fn is_true(bits: &[bool]) -> bool {
	bits.first() == Some(&true)
}

/// The polarity of a quantifier body, as `forall x. p` is `not exists x. not p`.
fn body_polarity(quantifier: Quantifier) -> Polarity {
	match quantifier {
		Quantifier::Exists => Polarity::Positive,
		Quantifier::Forall => Polarity::Negative,
	}
}

#[cfg(test)]
mod tests {
	use itertools::Itertools;

	/// The junctions that [`balanced`](super::Builder::balanced) builds are as
	/// high as [`depth`](crate::lia::expr::Nodes::depth) counts them.
	#[test]
	fn balanced_height() {
		for n in 1_u32..=64 {
			let height = (0..n)
				.map(|_| 0)
				.tree_reduce(|lhs: u32, rhs| lhs.max(rhs) + 1);

			assert_eq!(
				height,
				Some(n.next_power_of_two().trailing_zeros()),
				"n = {n}"
			);
		}
	}
}
