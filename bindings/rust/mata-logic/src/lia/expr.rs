//! Formulas as a hash-consed DAG, so equal formulas are one node. The
//! constructors of [`Nodes`] normalize before they intern.
//!
//! - constants fold; `and` and `or` flatten, sort and drop duplicates;
//! - a junction with an operand and its negation is constant, also with
//!   `not (a and b)` or `not (a or b)` against its operands;
//! - `not not a` is `a` and `not` of an atom is the negated atom; any other `not`
//!   stays a node, as the builder pushes negations down by polarity;
//! - `iff` and `ite` with equal or constant parts fold, and an `ite` in a branch
//!   on the same condition collapses.

use std::collections::BTreeSet;
use std::convert;
use std::hash::BuildHasher;
use std::mem;
use std::ops::{BitOr, BitOrAssign, Index, Mul};
use std::slice;

use hashbrown::HashTable;
use num_bigint::BigInt;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use typed_index_collections::TiVec;

use super::atom::{Atom, Interval, MAX_ATOM_VARS, Normal, Relation};
use super::linear::Linear;
use crate::Var;

/// A node of [`Nodes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeId(u32);

impl From<usize> for NodeId {
	fn from(index: usize) -> NodeId {
		NodeId(u32::try_from(index).expect("fewer than 2^32 nodes"))
	}
}

impl From<NodeId> for usize {
	fn from(id: NodeId) -> usize {
		id.0 as usize
	}
}

/// The polarities in which a Bool variable occurs in a formula.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Occurrence {
	pub(crate) positive: bool,
	pub(crate) negative: bool,
}

impl Occurrence {
	const POSITIVE: Occurrence = Occurrence {
		positive: true,
		negative: false,
	};

	const BOTH: Occurrence = Occurrence {
		positive: true,
		negative: true,
	};

	fn negated(self) -> Occurrence {
		Occurrence {
			positive: self.negative,
			negative: self.positive,
		}
	}
}

impl BitOrAssign for Occurrence {
	fn bitor_assign(&mut self, other: Occurrence) {
		self.positive |= other.positive;
		self.negative |= other.negative;
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Quantifier {
	Exists,
	Forall,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Node {
	Const(bool),
	Atom(Atom),
	/// A Bool variable.
	Bool(Var),
	Not(NodeId),
	/// At least two operands, ascending.
	And(Box<[NodeId]>),
	/// At least two operands, ascending.
	Or(Box<[NodeId]>),
	/// The two sides, ascending.
	Iff([NodeId; 2]),
	/// `[condition, then, otherwise]`.
	Ite([NodeId; 3]),
	Quant {
		quantifier: Quantifier,
		/// Ascending.
		vars: Box<[Var]>,
		body: NodeId,
	},
}

impl Node {
	fn children(&self) -> &[NodeId] {
		match self {
			Node::Const(_) | Node::Atom(_) | Node::Bool(_) => &[],
			Node::Not(inner) | Node::Quant { body: inner, .. } => slice::from_ref(inner),
			Node::And(operands) | Node::Or(operands) => operands,
			Node::Iff(sides) => sides,
			Node::Ite(operands) => operands,
		}
	}
}

/// The kinds of nodes that lie under a node, the node included, one bit each.
#[derive(Clone, Copy, Debug, Default)]
struct Below(u8);

impl Below {
	const QUANTIFIER: Below = Below(1);
	const ATOM: Below = Below(2);
	/// A congruence or an incongruence.
	const MODULAR: Below = Below(4);

	fn intersects(self, kinds: Below) -> bool {
		self.0 & kinds.0 != 0
	}
}

impl BitOr for Below {
	type Output = Below;

	fn bitor(self, other: Below) -> Below {
		Below(self.0 | other.0)
	}
}

/// What a node's children tell of it.
#[derive(Clone, Copy, Debug)]
struct Summary {
	/// An upper bound of how deep the props built from the node nest.
	depth: u32,
	below: Below,
}

/// The nodes of all formulas of a solver.
#[derive(Debug, Default)]
pub(crate) struct Nodes {
	arena: TiVec<NodeId, Node>,
	summaries: TiVec<NodeId, Summary>,
	/// The negation of each atom, once both are interned.
	negations: TiVec<NodeId, Option<NodeId>>,
	interned: HashTable<NodeId>,
	/// The Bool variables.
	bools: FxHashSet<Var>,
}

impl Index<NodeId> for Nodes {
	type Output = Node;

	fn index(&self, id: NodeId) -> &Node {
		&self.arena[id]
	}
}

impl Nodes {
	pub(crate) fn depth(&self, id: NodeId) -> u32 {
		self.summaries[id].depth
	}

	pub(crate) fn constant(&mut self, value: bool) -> NodeId {
		self.intern(Node::Const(value))
	}

	pub(crate) fn boolean(&mut self, var: Var) -> NodeId {
		self.bools.insert(var);
		self.intern(Node::Bool(var))
	}

	pub(crate) fn is_bool(&self, var: Var) -> bool {
		self.bools.contains(&var)
	}

	/// `linear relation 0`, or `None` if its numbers are too large for an atom.
	pub(crate) fn atom(&mut self, linear: &Linear, relation: Relation) -> Option<NodeId> {
		let id = match Atom::normalize(linear, relation)? {
			Normal::Const(value) => self.constant(value),
			Normal::Atom(atom) => self.intern(Node::Atom(atom)),
		};

		Some(id)
	}

	/// The atom `id` with the window that `intervals` gives, or `id` if it gets
	/// none.
	pub(crate) fn windowed(&mut self, id: NodeId, intervals: impl Fn(Var) -> Interval) -> NodeId {
		let Node::Atom(atom) = &self.arena[id] else {
			unreachable!("only atoms get windows");
		};

		atom.windowed(intervals)
			.map_or(id, |windowed| self.intern(Node::Atom(windowed)))
	}

	pub(crate) fn not(&mut self, id: NodeId) -> NodeId {
		match &self.arena[id] {
			&Node::Const(value) => self.constant(!value),
			&Node::Not(inner) => inner,
			Node::Atom(atom) => match self.negations[id] {
				Some(negation) => negation,
				None => self.intern(Node::Atom(atom.negate())),
			},
			_ => self.intern(Node::Not(id)),
		}
	}

	pub(crate) fn and(&mut self, operands: impl IntoIterator<Item = NodeId>) -> NodeId {
		self.junction(operands, true)
	}

	pub(crate) fn or(&mut self, operands: impl IntoIterator<Item = NodeId>) -> NodeId {
		self.junction(operands, false)
	}

	pub(crate) fn implies(&mut self, lhs: NodeId, rhs: NodeId) -> NodeId {
		let not_lhs = self.not(lhs);
		self.or([not_lhs, rhs])
	}

	pub(crate) fn iff(&mut self, lhs: NodeId, rhs: NodeId) -> NodeId {
		if lhs == rhs {
			return self.constant(true);
		}

		match (&self.arena[lhs], &self.arena[rhs]) {
			(&Node::Const(value), _) => self.equal_to(rhs, value),
			(_, &Node::Const(value)) => self.equal_to(lhs, value),
			_ => self.intern(Node::Iff([lhs.min(rhs), lhs.max(rhs)])),
		}
	}

	pub(crate) fn ite(&mut self, condition: NodeId, then: NodeId, otherwise: NodeId) -> NodeId {
		if then == otherwise {
			return then;
		}

		// An ite on the same condition in a branch takes the side of that branch.
		if let Node::Ite([inner, inner_then, _]) = self.arena[then]
			&& inner == condition
		{
			return self.ite(condition, inner_then, otherwise);
		}

		if let Node::Ite([inner, _, inner_otherwise]) = self.arena[otherwise]
			&& inner == condition
		{
			return self.ite(condition, then, inner_otherwise);
		}

		match (
			&self.arena[condition],
			&self.arena[then],
			&self.arena[otherwise],
		) {
			(&Node::Const(value), _, _) => {
				if value {
					then
				} else {
					otherwise
				}
			}
			(_, &Node::Const(true), _) => self.or([condition, otherwise]),
			(_, &Node::Const(false), _) => {
				let not_condition = self.not(condition);
				self.and([not_condition, otherwise])
			}
			(_, _, &Node::Const(true)) => {
				let not_condition = self.not(condition);
				self.or([not_condition, then])
			}
			(_, _, &Node::Const(false)) => self.and([condition, then]),
			_ => self.intern(Node::Ite([condition, then, otherwise])),
		}
	}

	pub(crate) fn quantifier(
		&mut self,
		quantifier: Quantifier,
		vars: Box<[Var]>,
		body: NodeId,
	) -> NodeId {
		if vars.is_empty() || matches!(self.arena[body], Node::Const(_)) {
			return body;
		}

		self.intern(Node::Quant {
			quantifier,
			vars,
			body,
		})
	}

	/// The node of the kind of `id` over `children`, through its constructor.
	pub(crate) fn with_children(&mut self, id: NodeId, children: &[NodeId]) -> NodeId {
		match &self.arena[id] {
			Node::Const(_) | Node::Atom(_) | Node::Bool(_) => id,
			Node::Not(_) => self.not(children[0]),
			Node::And(_) => self.and(children.iter().copied()),
			Node::Or(_) => self.or(children.iter().copied()),
			Node::Iff(_) => self.iff(children[0], children[1]),
			Node::Ite(_) => self.ite(children[0], children[1], children[2]),
			&Node::Quant {
				quantifier,
				ref vars,
				..
			} => self.quantifier(quantifier, vars.clone(), children[0]),
		}
	}

	/// The node of the kind of `id` over its children mapped by `map`, or `id` if
	/// none changes.
	pub(crate) fn remapped(&mut self, id: NodeId, map: impl Fn(NodeId) -> NodeId) -> NodeId {
		let children = self.children(id);
		let Some(first) = children.iter().position(|&child| map(child) != child) else {
			return id;
		};

		let mut rewritten = children.to_vec();
		rewritten[first..]
			.iter_mut()
			.for_each(|child| *child = map(*child));

		self.with_children(id, &rewritten)
	}

	/// `root` with `term / divisor` for the free `var`, each atom that reads it
	/// multiplied by `divisor`, or `None` if an atom overflows or the variables
	/// of `term` make it too wide. The `divisor` is positive, divides `term`, and
	/// is 1 if a congruence reads `var`. No quantifier under `root` may bind a
	/// variable of `term`. The nodes in `done` are rewritten already, by the
	/// same substitution.
	pub(crate) fn substitute(
		&mut self,
		root: NodeId,
		var: Var,
		term: &Linear,
		divisor: i128,
		done: &mut FxHashMap<NodeId, NodeId>,
	) -> Option<NodeId> {
		for id in self.post_order_skipping(root, |id| done.contains_key(&id)) {
			let node = match &self.arena[id] {
				Node::Quant { vars, .. } if vars.contains(&var) => id,
				Node::Atom(atom) if atom.coefficient(var) != 0 => {
					let coefficient = atom.coefficient(var);
					let linear = atom
						.rest(var)
						.checked_mul(divisor)?
						.checked_add_scaled(term, coefficient)?;

					if !term.terms.is_empty() && linear.terms.len() > MAX_ATOM_VARS {
						return None;
					}

					self.atom(&linear, atom.relation())?
				}
				_ => self.remapped(id, |child| done[&child]),
			};

			done.insert(id, node);
		}

		Some(done[&root])
	}

	/// Whether `target` is the body that `order` lists in post order with the
	/// bound variables renamed, those of the blocks `from. body` and `to. target`
	/// (of one quantifier) and of the blocks under them paired in post order. The
	/// renaming is one to one, Bool to Bool, and neither renames nor captures a
	/// free variable of `from. body`. The free variables found go to `free`, as
	/// in [`free_vars`](Nodes::free_vars).
	pub(crate) fn is_renaming(
		&mut self,
		from: &[Var],
		order: &[NodeId],
		to: &[Var],
		target: NodeId,
		free: &mut FxHashMap<NodeId, BTreeSet<Var>>,
	) -> bool {
		let sources: Vec<Var> = self.binders(from, order).collect();
		let images: Vec<Var> = self.binders(to, &self.post_order(target)).collect();
		if sources.len() != images.len() {
			return false;
		}

		let mut renaming: FxHashMap<Var, Var> = FxHashMap::default();

		for (&source, &image) in sources.iter().zip(&images) {
			let mapped = *renaming.entry(source).or_insert(image);
			if mapped != image || self.is_bool(source) != self.is_bool(image) {
				return false;
			}
		}

		let distinct: FxHashSet<Var> = renaming.values().copied().collect();
		if distinct.len() != renaming.len() {
			return false;
		}

		let body = *order.last().expect("a body");
		self.free_vars(body, free);
		let is_captured = free[&body].iter().any(|var| {
			!from.contains(var) && (renaming.contains_key(var) || distinct.contains(var))
		});

		!is_captured && self.renamed(order, &renaming) == Some(target)
	}

	/// A hash of the block `vars. body`, with `order` listing the body in post
	/// order, that renaming its bound variables keeps, but for the signs of an
	/// `=` or `!=` atom, which normalizing picks by its first variable.
	pub(crate) fn shape(&self, vars: &[Var], order: &[NodeId]) -> u64 {
		let bound: FxHashSet<Var> = self.binders(vars, order).collect();
		let name = |var: Var| (!bound.contains(&var)).then_some(var);

		order
			.iter()
			.map(|&id| match &self.arena[id] {
				Node::Atom(atom) => {
					let mut terms: Vec<(Option<Var>, i128)> = atom
						.terms()
						.map(|(var, coefficient)| (name(var), coefficient))
						.collect();

					terms.sort_unstable();

					FxBuildHasher.hash_one((atom.relation(), atom.constant(), terms))
				}
				&Node::Bool(var) => FxBuildHasher.hash_one(name(var)),
				Node::Quant {
					quantifier, vars, ..
				} => FxBuildHasher.hash_one((quantifier, vars.len())),
				node => FxBuildHasher.hash_one((mem::discriminant(node), node.children().len())),
			})
			.fold(0, u64::wrapping_add)
	}

	/// `vars` and the variables of the blocks among `order`, in order.
	fn binders<'a>(
		&'a self,
		vars: &'a [Var],
		order: &'a [NodeId],
	) -> impl Iterator<Item = Var> + 'a {
		let inner = order.iter().flat_map(|&id| match &self.arena[id] {
			Node::Quant { vars: bound, .. } => &bound[..],
			_ => &[],
		});

		vars.iter().chain(inner).copied()
	}

	/// The body that `order` lists in post order with each variable, free or
	/// bound, renamed by `renaming`, which is one to one, or `None` if an atom
	/// overflows.
	fn renamed(&mut self, order: &[NodeId], renaming: &FxHashMap<Var, Var>) -> Option<NodeId> {
		let root = *order.last().expect("a body");
		let rename = |var: Var| renaming.get(&var).copied().unwrap_or(var);
		let mut done: FxHashMap<NodeId, NodeId> = FxHashMap::default();

		for &id in order {
			let node = match &self.arena[id] {
				Node::Atom(atom) => self.atom(&atom.renamed(rename), atom.relation())?,
				&Node::Bool(var) => self.boolean(rename(var)),
				&Node::Quant {
					quantifier,
					ref vars,
					body,
				} => {
					let mut vars: Box<[Var]> = vars.iter().copied().map(rename).collect();
					vars.sort_unstable();

					self.quantifier(quantifier, vars, done[&body])
				}
				_ => self.remapped(id, |child| done[&child]),
			};

			done.insert(id, node);
		}

		Some(done[&root])
	}

	/// `root` with `formula` for the free Bool `var`. No quantifier under `root`
	/// may bind a free variable of `formula`. The nodes in `done` are rewritten
	/// already, by the same replacement.
	pub(crate) fn replace(
		&mut self,
		root: NodeId,
		var: Var,
		formula: NodeId,
		done: &mut FxHashMap<NodeId, NodeId>,
	) -> NodeId {
		for id in self.post_order_skipping(root, |id| done.contains_key(&id)) {
			let node = match &self.arena[id] {
				Node::Quant { vars, .. } if vars.contains(&var) => id,
				&Node::Bool(own) if own == var => formula,
				_ => self.remapped(id, |child| done[&child]),
			};

			done.insert(id, node);
		}

		done[&root]
	}

	/// `root` with each of `free`, its free variables, that `values` gives a
	/// value replaced by it, or `None` if a value leaves i128 or an atom
	/// overflows. A Bool value is 1 for true, 0 for false.
	pub(crate) fn instantiate<'v>(
		&mut self,
		root: NodeId,
		free: &BTreeSet<Var>,
		values: impl Fn(Var) -> Option<&'v BigInt>,
	) -> Option<NodeId> {
		debug_assert_eq!(*free, self.free_vars_of(root));

		free.iter().try_fold(root, |node, &var| {
			let Some(value) = values(var) else {
				return Some(node);
			};

			let value = i128::try_from(value).ok()?;
			let mut done = FxHashMap::default();

			if self.is_bool(var) {
				let constant = self.constant(value != 0);
				return Some(self.replace(node, var, constant, &mut done));
			}

			self.substitute(node, var, &Linear::from(value), 1, &mut done)
		})
	}

	/// Whether `root` holds a quantifier.
	pub(crate) fn is_quantified(&self, root: NodeId) -> bool {
		self.summaries[root].below.intersects(Below::QUANTIFIER)
	}

	/// Whether `root` holds a congruence or an incongruence.
	pub(crate) fn is_modular(&self, root: NodeId) -> bool {
		self.summaries[root].below.intersects(Below::MODULAR)
	}

	/// Whether `root` has no atom and no quantifier, only Bools, constants and
	/// connectives.
	pub(crate) fn is_propositional(&self, root: NodeId) -> bool {
		!self.summaries[root]
			.below
			.intersects(Below::QUANTIFIER | Below::ATOM)
	}

	/// `root` with each atom that `known` gives a value replaced by it, except
	/// under a quantifier that binds one of `vars`, the variables of those atoms.
	/// The nodes in `done` are rewritten already, with the same `known`.
	pub(crate) fn assume(
		&mut self,
		root: NodeId,
		known: impl Fn(NodeId, &Atom) -> Option<bool>,
		vars: &BTreeSet<Var>,
		done: &mut FxHashMap<NodeId, NodeId>,
	) -> NodeId {
		for id in self.post_order_skipping(root, |id| done.contains_key(&id)) {
			let node = match &self.arena[id] {
				Node::Atom(atom) => known(id, atom).map_or(id, |value| self.constant(value)),
				Node::Quant { vars: bound, .. } if bound.iter().any(|var| vars.contains(var)) => id,
				_ => self.remapped(id, |child| done[&child]),
			};

			done.insert(id, node);
		}

		done[&root]
	}

	/// Whether a quantifier under `root` binds one of `vars`. No quantifier under
	/// the nodes of `checked` does, and if none under `root` does, its nodes join
	/// them.
	pub(crate) fn is_capturing(
		&self,
		root: NodeId,
		vars: &BTreeSet<Var>,
		checked: &mut FxHashSet<NodeId>,
	) -> bool {
		let order = self.post_order_skipping(root, |id| {
			checked.contains(&id) || !self.summaries[id].below.intersects(Below::QUANTIFIER)
		});

		let capturing = order.iter().any(|&id| {
			matches!(
				&self.arena[id],
				Node::Quant { vars: bound, .. } if bound.iter().any(|var| vars.contains(var))
			)
		});

		if !capturing {
			checked.extend(order);
		}

		capturing
	}

	/// Adds the polarities of the free Bool variables of `root` and of the nodes
	/// under it to `occurrences`, which has those of its nodes and the nodes
	/// under them. A condition of an ite and a side of an iff occur in both.
	pub(crate) fn occurrences(
		&self,
		root: NodeId,
		occurrences: &mut FxHashMap<NodeId, FxHashMap<Var, Occurrence>>,
	) {
		bottom_up(
			root,
			|id| self.children(id),
			occurrences,
			|id, below| {
				let mut own: FxHashMap<Var, Occurrence> = FxHashMap::default();
				let mut add = |child: &NodeId, map: fn(Occurrence) -> Occurrence| {
					for (&var, &occurrence) in &below[child] {
						*own.entry(var).or_default() |= map(occurrence);
					}
				};

				match &self.arena[id] {
					Node::Const(_) | Node::Atom(_) => {}
					&Node::Bool(var) => {
						own.insert(var, Occurrence::POSITIVE);
					}
					Node::Not(inner) => add(inner, Occurrence::negated),
					Node::And(operands) | Node::Or(operands) => {
						for operand in operands {
							add(operand, convert::identity);
						}
					}
					Node::Iff(sides) => {
						for side in sides {
							add(side, |_| Occurrence::BOTH);
						}
					}
					Node::Ite([condition, then, otherwise]) => {
						add(condition, |_| Occurrence::BOTH);
						add(then, convert::identity);
						add(otherwise, convert::identity);
					}
					Node::Quant { vars, body, .. } => {
						add(body, convert::identity);
						own.retain(|var, _| !vars.contains(var));
					}
				}

				own
			},
		);
	}

	/// `root` and every node under it, each after its children.
	pub(crate) fn post_order(&self, root: NodeId) -> Vec<NodeId> {
		self.post_order_skipping(root, |_| false)
	}

	/// The nodes under `root`, itself included, that are not done and that it
	/// reaches through nodes that are not done, each after its children.
	pub(crate) fn post_order_skipping(
		&self,
		root: NodeId,
		is_done: impl Fn(NodeId) -> bool,
	) -> Vec<NodeId> {
		post_order(root, |id| self.children(id), is_done)
	}

	/// Adds the free variables of `root` and of the nodes under it to `free`,
	/// which has those of its nodes and the nodes under them.
	pub(crate) fn free_vars(&self, root: NodeId, free: &mut FxHashMap<NodeId, BTreeSet<Var>>) {
		bottom_up(
			root,
			|id| self.children(id),
			free,
			|id, free| {
				// Children share most of their variables, so each is inserted
				// into the set rather than all sorted.
				let mut vars = BTreeSet::new();

				for child in self.children(id) {
					vars.extend(&free[child]);
				}

				match &self.arena[id] {
					Node::Atom(atom) => vars.extend(atom.vars()),
					&Node::Bool(var) => {
						vars.insert(var);
					}
					Node::Quant { vars: bound, .. } => vars.retain(|var| !bound.contains(var)),
					_ => {}
				}

				vars
			},
		);
	}

	/// The number of nodes under `roots`, the roots included, each counted once.
	pub(crate) fn size(&self, roots: &[NodeId]) -> usize {
		let mut seen = FxHashSet::default();

		for &root in roots {
			let order = self.post_order_skipping(root, |id| seen.contains(&id));
			seen.extend(order);
		}

		seen.len()
	}

	/// The free variables of `root`.
	pub(crate) fn free_vars_of(&self, root: NodeId) -> BTreeSet<Var> {
		let mut free = FxHashMap::default();
		self.free_vars(root, &mut free);

		free.remove(&root).expect("the free variables of the root")
	}

	/// Whether `root` holds under `values`, or `None` if that is not known. An
	/// existential in `opened` holds if its body does, as `values` is a witness.
	pub(crate) fn eval<V: Copy>(
		&self,
		root: NodeId,
		values: impl Fn(Var) -> Option<V>,
		opened: &FxHashSet<NodeId>,
	) -> Option<bool>
	where
		i128: TryFrom<V>,
		BigInt: Mul<V, Output = BigInt>,
	{
		// Only Bools are read outside atoms, as 0 or 1.
		let small = |var| i128::try_from(values(var)?).ok();

		let mut known = FxHashMap::default();
		bottom_up(
			root,
			|id| self.evaluated_children(id, opened),
			&mut known,
			// Exact for atoms, whose sums may leave 128 bits.
			|id, known| match &self.arena[id] {
				Node::Atom(atom) => atom.eval(&values),
				_ => self.eval_node(id, |child| known[child], &small, opened),
			},
		);

		known[&root]
	}

	/// The nodes that evaluating `root` reads with no existential opened, each
	/// after its children.
	pub(crate) fn evaluation_order(&self, root: NodeId) -> Vec<NodeId> {
		let opened = FxHashSet::default();
		post_order(root, |id| self.evaluated_children(id, &opened), |_| false)
	}

	/// A slot per node for the values of [`eval_in_order`](Nodes::eval_in_order).
	pub(crate) fn value_slots(&self) -> TiVec<NodeId, Option<bool>> {
		self.arena.iter().map(|_| None).collect()
	}

	/// Whether the last node of `order`, an
	/// [evaluation order](Nodes::evaluation_order), holds under `values`, or
	/// `None` if that is not known. The slots of `known` of the nodes in `order`
	/// get their values, so one `known` serves any number of evaluations.
	pub(crate) fn eval_in_order(
		&self,
		order: &[NodeId],
		values: impl Fn(Var) -> Option<i128>,
		known: &mut TiVec<NodeId, Option<bool>>,
	) -> Option<bool> {
		let opened = FxHashSet::default();

		for &id in order {
			let value = self.eval_node(id, |child| known[*child], &values, &opened);
			known[id] = value;
		}

		known[*order.last().expect("an evaluated root")]
	}

	/// Whether `root` holds at `values`, or `None` if that is not known, with no
	/// existential opened.
	#[inline]
	pub(crate) fn eval_at(&self, root: NodeId, values: &FxHashMap<Var, BigInt>) -> Option<bool> {
		self.eval(root, |var| values.get(&var), &FxHashSet::default())
	}

	/// The value of `id` under `values`, where `get` gives those of its
	/// evaluated children. An atom whose sum overflows is not known.
	fn eval_node(
		&self,
		id: NodeId,
		get: impl Fn(&NodeId) -> Option<bool>,
		values: &impl Fn(Var) -> Option<i128>,
		opened: &FxHashSet<NodeId>,
	) -> Option<bool> {
		match &self.arena[id] {
			Node::Const(value) => Some(*value),
			Node::Atom(atom) => atom.checked_eval(values),
			&Node::Bool(var) => values(var).map(|value| value != 0),
			Node::Not(inner) => get(inner).map(|value| !value),
			Node::And(operands) => three_valued(operands.iter().map(get), false),
			Node::Or(operands) => three_valued(operands.iter().map(get), true),
			Node::Iff([lhs, rhs]) => Some(get(lhs)? == get(rhs)?),
			Node::Ite([condition, then, otherwise]) => {
				if get(condition)? {
					get(then)
				} else {
					get(otherwise)
				}
			}
			Node::Quant { body, .. } if opened.contains(&id) => get(body),
			Node::Quant { .. } => None,
		}
	}

	/// The children that evaluating `id` reads.
	fn evaluated_children(&self, id: NodeId, opened: &FxHashSet<NodeId>) -> &[NodeId] {
		match &self.arena[id] {
			Node::Quant { .. } if !opened.contains(&id) => &[],
			_ => self.children(id),
		}
	}

	pub(crate) fn children(&self, id: NodeId) -> &[NodeId] {
		self.arena[id].children()
	}

	/// The atoms among `ids`.
	pub(crate) fn atoms(&self, ids: &[NodeId]) -> impl Iterator<Item = &Atom> {
		ids.iter().filter_map(|&id| match &self.arena[id] {
			Node::Atom(atom) => Some(atom),
			_ => None,
		})
	}

	/// `id`, or its negation if `value` is false.
	pub(crate) fn equal_to(&mut self, id: NodeId, value: bool) -> NodeId {
		if value { id } else { self.not(id) }
	}

	/// The conjunction (or disjunction if not `conjunction`) of `operands`.
	fn junction(
		&mut self,
		operands: impl IntoIterator<Item = NodeId>,
		conjunction: bool,
	) -> NodeId {
		let mut flat = Vec::new();

		for operand in operands {
			match &self.arena[operand] {
				&Node::Const(value) if value == conjunction => {}
				Node::Const(_) => return self.constant(!conjunction),
				Node::And(inner) if conjunction => flat.extend_from_slice(inner),
				Node::Or(inner) if !conjunction => flat.extend_from_slice(inner),
				_ => flat.push(operand),
			}
		}

		// A stable sort merges the sorted operands of a flattened junction.
		flat.sort();
		flat.dedup();

		if flat
			.iter()
			.any(|&id| self.is_complemented(id, &flat, conjunction))
		{
			return self.constant(!conjunction);
		}

		match flat.len() {
			0 => self.constant(conjunction),
			1 => flat[0],
			_ if conjunction => self.intern(Node::And(flat.into())),
			_ => self.intern(Node::Or(flat.into())),
		}
	}

	/// Whether operand `id` makes a junction over the sorted `flat` constant.
	fn is_complemented(&self, id: NodeId, flat: &[NodeId], conjunction: bool) -> bool {
		let present = |other: &NodeId| flat.binary_search(other).is_ok();

		match &self.arena[id] {
			Node::Atom(_) => self.negations[id].is_some_and(|negation| present(&negation)),
			Node::Not(inner) => match &self.arena[*inner] {
				_ if present(inner) => true,
				Node::And(operands) if conjunction => operands.iter().all(present),
				Node::And(operands) => operands.iter().any(present),
				Node::Or(operands) if conjunction => operands.iter().any(present),
				Node::Or(operands) => operands.iter().all(present),
				_ => false,
			},
			_ => false,
		}
	}

	/// The negation of the atom `id`, if it is interned.
	pub(crate) fn negation(&self, id: NodeId) -> Option<NodeId> {
		self.negations[id]
	}

	/// The node equal to `node`, if there is one.
	pub(crate) fn find(&self, node: &Node) -> Option<NodeId> {
		let hash = FxBuildHasher.hash_one(node);

		self.interned
			.find(hash, |&id| self.arena[id] == *node)
			.copied()
	}

	fn intern(&mut self, node: Node) -> NodeId {
		let hash = FxBuildHasher.hash_one(&node);
		if let Some(&id) = self.interned.find(hash, |&id| self.arena[id] == node) {
			return id;
		}

		let summary = self.summary_of(&node);
		let negation = match &node {
			Node::Atom(atom) => self.find(&Node::Atom(atom.negate())),
			_ => None,
		};

		let id = self.arena.push_and_get_key(node);
		self.summaries.push(summary);
		self.negations.push(negation);
		if let Some(negation) = negation {
			self.negations[negation] = Some(id);
		}

		self.interned
			.insert_unique(hash, id, |&id| FxBuildHasher.hash_one(&self.arena[id]));

		id
	}

	fn summary_of(&self, node: &Node) -> Summary {
		let (own_depth, own_below) = match node {
			Node::Const(_) | Node::Bool(_) | Node::Not(_) => (1, Below::default()),
			Node::Atom(atom) => match atom.relation() {
				Relation::Cong(_) | Relation::Incong(_) => (1, Below::ATOM | Below::MODULAR),
				Relation::Eq | Relation::Ne | Relation::Le => (1, Below::ATOM),
			},
			// A balanced tree of binary connectives.
			Node::And(operands) | Node::Or(operands) => (
				operands.len().next_power_of_two().trailing_zeros(),
				Below::default(),
			),
			Node::Iff(_) | Node::Ite(_) => (2, Below::default()),
			Node::Quant { .. } => (2, Below::QUANTIFIER),
		};

		let (depth, below) =
			node.children()
				.iter()
				.fold((0, own_below), |(depth, below), &child| {
					let child = self.summaries[child];
					(depth.max(child.depth), below | child.below)
				});

		Summary {
			depth: depth + own_depth,
			below,
		}
	}
}

/// The nodes not done that `children` reaches from `root` through nodes not done,
/// each once, after its children.
fn post_order<'n>(
	root: NodeId,
	children: impl Fn(NodeId) -> &'n [NodeId],
	is_done: impl Fn(NodeId) -> bool,
) -> Vec<NodeId> {
	if is_done(root) {
		return Vec::new();
	}

	let mut order = Vec::new();
	let mut done = FxHashSet::default();
	let mut stack = vec![root];

	while let Some(&id) = stack.last() {
		if done.contains(&id) {
			stack.pop();
			continue;
		}

		let height = stack.len();
		stack.extend(
			children(id)
				.iter()
				.filter(|&&child| !done.contains(&child) && !is_done(child)),
		);

		if stack.len() > height {
			continue;
		}

		stack.pop();
		done.insert(id);
		order.push(id);
	}

	order
}

/// Adds to `values` the `value` of each node that `children` reaches from `root`,
/// children first. A node in `values` keeps its value, and so do the nodes under
/// it, which `values` has too.
fn bottom_up<'n, T>(
	root: NodeId,
	children: impl Fn(NodeId) -> &'n [NodeId],
	values: &mut FxHashMap<NodeId, T>,
	value: impl Fn(NodeId, &FxHashMap<NodeId, T>) -> T,
) {
	for id in post_order(root, children, |id| values.contains_key(&id)) {
		let computed = value(id, values);
		values.insert(id, computed);
	}
}

/// The three-valued conjunction of `values`, or disjunction if `absorbing`.
pub(crate) fn three_valued(
	values: impl IntoIterator<Item = Option<bool>>,
	absorbing: bool,
) -> Option<bool> {
	let mut unknown = false;

	for value in values {
		match value {
			Some(value) if value == absorbing => return Some(absorbing),
			Some(_) => {}
			None => unknown = true,
		}
	}

	(!unknown).then_some(!absorbing)
}

/// The atom `sum a_i * x_i <= constant`, over distinct variables.
#[cfg(test)]
pub(crate) fn at_most(nodes: &mut Nodes, terms: &[(Var, i128)], constant: i128) -> NodeId {
	let linear = Linear {
		terms: terms.iter().copied().filter(|&(_, a)| a != 0).collect(),
		constant: -constant,
	};

	nodes.atom(&linear, Relation::Le).expect("small numbers")
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Logic, Padding};

	#[test]
	fn renaming_capture() {
		let mut logic = Logic::new(Padding::Sign);
		let [y, z, w] = ["y", "z", "w"].map(|name| logic.var(name));
		let mut nodes = Nodes::default();

		let with_w = at_most(&mut nodes, &[(y, -1), (w, -1)], -1);
		let renamed = at_most(&mut nodes, &[(z, -1), (w, -1)], -1);
		let order = nodes.post_order(with_w);
		assert!(nodes.is_renaming(&[y], &order, &[z], renamed, &mut FxHashMap::default()));

		// Renaming y to z in `y + z >= 1` gives `2z >= 1`, which reads the free z
		// as bound.
		let with_z = at_most(&mut nodes, &[(y, -1), (z, -1)], -1);
		let doubled = at_most(&mut nodes, &[(z, -2)], -1);
		let order = nodes.post_order(with_z);
		assert!(!nodes.is_renaming(&[y], &order, &[z], doubled, &mut FxHashMap::default()));
	}
}
