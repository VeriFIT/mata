//! Symmetry breaking on the top block by ordering interchangeable Ints, the
//! lex-leader constraints of constraint programming.
//!
//! Ints `x_1, ..., x_k` of the top block are interchangeable if every
//! transposition `(x_1 x_i)` maps the conjunction `phi` of the top conjuncts to
//! itself. These transpositions generate every permutation of the `x_i`, so
//! with a model `phi` has every permutation of it, a sorted one among them,
//! and `phi and x_1 <= x_2 <= ... <= x_k` is satisfiable exactly if `phi` is,
//! each of its models a model of `phi`. Classes of disjoint variables sort
//! apart.
//!
//! Renaming every occurrence of variables, bound ones too, by a one to one map
//! `s` gives a formula that holds at `v` exactly where the original holds at
//! `v` after `s`. So a transposition maps `phi` to itself if renaming its
//! hash-consed DAG gives back its root. The renaming only looks nodes up, each
//! built as its constructor would, and stops at the first image that is no
//! node, as no node can have such an image under it. A miss only loses a
//! symmetry.
//!
//! - Only Ints whose atoms look alike are tried together, those with equal
//!   multisets of (relation, absolute constant, width, absolute coefficient)
//!   over the atoms that read them.
//! - Each Int is tried against the first member of each class so far.
//! - A transposition renames the atoms of its pair first, where most fail, then
//!   the other nodes from the first occurrence of the pair in post order.
//! - The transpositions of a query rename at most [`MAX_RENAMED_PER_NODE`]
//!   nodes per node of the conjunction, so finding the classes takes time
//!   linear in its size.

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use super::atom::{Atom, Normal, Relation};
use super::expr::{Node, NodeId, Nodes};
use super::linear::Linear;
use crate::Var;

/// The most nodes that the transpositions of one query rename, per node of its
/// conjunction.
const MAX_RENAMED_PER_NODE: usize = 8;

/// The atoms `x_1 <= x_2 <= ... <= x_k` for each class of interchangeable Ints
/// among `vars` in the conjunction of `conjuncts`.
pub(crate) fn chains(nodes: &mut Nodes, conjuncts: &[NodeId], vars: &[Var]) -> Vec<NodeId> {
	if vars.iter().all(|&var| nodes.is_bool(var)) {
		return Vec::new();
	}

	let root = nodes.and(conjuncts.iter().copied());
	let order = nodes.post_order(root);
	let mut candidates: BTreeMap<Var, Candidate> = vars
		.iter()
		.filter(|&&var| !nodes.is_bool(var))
		.map(|&var| (var, Candidate::default()))
		.collect();

	for (position, &id) in order.iter().enumerate() {
		match &nodes[id] {
			Node::Atom(atom) => {
				for (var, coefficient) in atom.terms() {
					if let Some(candidate) = candidates.get_mut(&var) {
						candidate.signature.push(Shape {
							relation: atom.relation(),
							constant: atom.constant().abs(),
							width: atom.vars().count(),
							coefficient: coefficient.abs(),
						});
						candidate.atoms.push(id);
						candidate.start.get_or_insert(position);
					}
				}
			}
			Node::Quant { vars, .. } => {
				for var in vars {
					if let Some(candidate) = candidates.get_mut(var) {
						candidate.start.get_or_insert(position);
					}
				}
			}
			_ => {}
		}
	}

	for candidate in candidates.values_mut() {
		candidate.signature.sort_unstable();
	}

	let mut groups: BTreeMap<&[Shape], Vec<Var>> = BTreeMap::new();

	for (&var, candidate) in &candidates {
		if !candidate.signature.is_empty() {
			groups.entry(&candidate.signature).or_default().push(var);
		}
	}

	groups.retain(|_, group| group.len() >= 2);
	if groups.is_empty() {
		return Vec::new();
	}

	let formula = Formula {
		order: &order,
		candidates: &candidates,
	};

	let classes = formula.classes(nodes, groups.into_values());

	classes
		.iter()
		.flat_map(|class| class.windows(2))
		.map(|pair| {
			let linear = Linear {
				terms: BTreeMap::from([(pair[0], 1), (pair[1], -1)]),
				constant: 0,
			};

			nodes.atom(&linear, Relation::Le).expect("small numbers")
		})
		.collect()
}

/// What the formula shows of an Int of the top block.
#[derive(Default)]
struct Candidate {
	/// The shape of each atom that reads it.
	signature: Vec<Shape>,
	/// The atoms that read it.
	atoms: Vec<NodeId>,
	/// The position in the post order of the first atom that reads it or block
	/// that binds it.
	start: Option<usize>,
}

/// What an atom shows of a variable that it reads, which a transposition of
/// the variable with another keeps, up to the sign that normalizing an
/// equation gives.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
	relation: Relation,
	constant: i128,
	width: usize,
	coefficient: i128,
}

/// The conjunction of a query, with what a transposition needs to rename it.
struct Formula<'a> {
	/// The nodes of the conjunction, each after its children.
	order: &'a [NodeId],
	candidates: &'a BTreeMap<Var, Candidate>,
}

impl Formula<'_> {
	/// The classes of interchangeable variables in each of `groups`, as far as
	/// [`MAX_RENAMED_PER_NODE`] reaches.
	fn classes(&self, nodes: &Nodes, groups: impl Iterator<Item = Vec<Var>>) -> Vec<Vec<Var>> {
		let mut left = MAX_RENAMED_PER_NODE * self.order.len();
		let mut classes: Vec<Vec<Var>> = Vec::new();

		for group in groups {
			let start = classes.len();

			for var in group {
				let mut joined = false;

				for class in &mut classes[start..] {
					match self.is_symmetric(nodes, [class[0], var], &mut left) {
						Some(true) => {
							class.push(var);
							joined = true;

							break;
						}
						Some(false) => {}
						None => return classes,
					}
				}

				if !joined {
					classes.push(vec![var]);
				}
			}
		}

		classes
	}

	/// Whether swapping `pair` maps the root to itself, or `None` once `left`
	/// nodes are renamed. The atoms of `pair` go first, where most
	/// transpositions fail, then the nodes from the first occurrence of `pair`
	/// on, each after its children.
	fn is_symmetric(&self, nodes: &Nodes, pair: [Var; 2], left: &mut usize) -> Option<bool> {
		let [one, other] = pair.map(|var| &self.candidates[&var]);

		// The images that differ from their nodes.
		let mut moved: FxHashMap<NodeId, NodeId> = FxHashMap::default();

		for &id in one.atoms.iter().chain(&other.atoms) {
			if !rename(nodes, id, pair, &mut moved, left)? {
				return Some(false);
			}
		}

		let start = one
			.start
			.min(other.start)
			.expect("an atom reads each candidate");

		for &id in &self.order[start..] {
			if matches!(nodes[id], Node::Atom(_)) {
				continue;
			}

			if !rename(nodes, id, pair, &mut moved, left)? {
				return Some(false);
			}
		}

		let root = self.order.last().expect("a post order holds its root");

		Some(!moved.contains_key(root))
	}
}

/// Adds the image of `id` under swapping `pair` to `moved` if it differs from
/// `id`. Returns whether the image is a node, or `None` if `left` is 0.
fn rename(
	nodes: &Nodes,
	id: NodeId,
	pair: [Var; 2],
	moved: &mut FxHashMap<NodeId, NodeId>,
	left: &mut usize,
) -> Option<bool> {
	if *left == 0 {
		return None;
	}

	*left -= 1;

	let Some(image) = image(nodes, id, pair, moved) else {
		return Some(false);
	};

	if image != id {
		moved.insert(id, image);
	}

	Some(true)
}

/// The node that swapping `pair` maps `id` to, given the images in `moved` of
/// the nodes under it that move, or `None` if that is no node.
fn image(
	nodes: &Nodes,
	id: NodeId,
	pair: [Var; 2],
	moved: &FxHashMap<NodeId, NodeId>,
) -> Option<NodeId> {
	let swap = |var: Var| match var {
		_ if var == pair[0] => pair[1],
		_ if var == pair[1] => pair[0],
		_ => var,
	};

	let child = |child: &NodeId| moved.get(child).copied().unwrap_or(*child);
	let is_moved = nodes
		.children(id)
		.iter()
		.any(|child| moved.contains_key(child));

	let node = match &nodes[id] {
		Node::Atom(atom) if pair.iter().any(|&var| atom.coefficient(var) != 0) => {
			let linear = atom.linear();
			let linear = Linear {
				terms: linear
					.terms
					.into_iter()
					.map(|(var, coefficient)| (swap(var), coefficient))
					.collect(),
				constant: linear.constant,
			};

			let Some(Normal::Atom(atom)) = Atom::normalize(&linear, atom.relation()) else {
				return None;
			};

			Node::Atom(atom)
		}
		Node::Quant {
			quantifier,
			vars,
			body,
		} if is_moved || vars.iter().any(|var| pair.contains(var)) => {
			let mut vars: Box<[Var]> = vars.iter().copied().map(swap).collect();
			vars.sort_unstable();

			Node::Quant {
				quantifier: *quantifier,
				vars,
				body: child(body),
			}
		}
		_ if !is_moved => return Some(id),
		Node::Not(inner) => Node::Not(child(inner)),
		Node::And(operands) | Node::Or(operands) => {
			let mut operands: Box<[NodeId]> = operands.iter().map(child).collect();
			operands.sort_unstable();

			if matches!(nodes[id], Node::And(_)) {
				Node::And(operands)
			} else {
				Node::Or(operands)
			}
		}
		Node::Iff([lhs, rhs]) => {
			let lhs = child(lhs);
			let rhs = child(rhs);

			Node::Iff([lhs.min(rhs), lhs.max(rhs)])
		}
		Node::Ite(operands) => Node::Ite(operands.map(|operand| child(&operand))),
		Node::Const(_) | Node::Atom(_) | Node::Bool(_) | Node::Quant { .. } => {
			unreachable!("a leaf or a block that does not move")
		}
	};

	nodes.find(&node)
}
