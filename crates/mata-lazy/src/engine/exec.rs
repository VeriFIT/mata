//! The execution DAG of one query, which is the formula after rewrites, with shared subterms merged.
//!
//! The rewrites keep the relation.
//! - complements are pushed down to leaves and non-Boolean nodes (De Morgan, and `¬¬X = X` for an `X`
//!   without padding, as a complement has no padded words);
//! - `op(id(A), id(B)) = id(op(A, B))` for union and intersection;
//! - projections fold, `project(id(L), [i]) = L`, `project(id(L), [0, 1] or [1, 0]) = id(L)`, and a projection
//!   to all tapes in order is dropped;
//! - `project(id(U) ∩ X, [i])` becomes one diagonal node, or `U ∩ X'` when `X` is a sync product of a tape of
//!   each operand, where `X'` also synchronizes those two tapes, so it builds only the moves that the diagonal keeps;
//! - `op(X, X) = X`, `prefixes(prefixes(X)) = prefixes(X)`, and structurally equal nodes are built once;
//! - the operand of the smaller bound on its macrostates goes left, and an automatic intersection reassociates,
//!   `(A ∩ B) ∩ C` becoming the cheapest of the three pairwise shapes;
//! - a composition chain is re-associated to minimize its estimated intermediate macrostate bounds, without
//!   changing the order of the relations;
//! - a union whose branches are all live-deterministic, and whose choice of a branch a product above pairs with
//!   another union's, becomes a subset construction, whose sets then hold at most one state with moves per branch,
//!   so the product does not multiply their branches. A node is live-deterministic when a word keeps at most one
//!   run in it that can go on. Such nodes are the leaves that pass `is_live_deterministic`, complements, subset
//!   constructions, identities of such nodes, and intersections, diagonals and sync products that keep every tape of
//!   two such nodes;
//! - a tree of sync products that keep every tape of their operands (natural joins) is flattened from the top, to at
//!   most 16 operands, and joined again pairwise. Each step joins the two parts that share a tape, where two do, whose
//!   join reads the fewest tapes, then synchronizes the most, then has the smallest bound.
//!
//! Explicit nodes and nodes with a fixed operand order stop composition-chain and join flattening.
//!
//! Explicit nodes stop the rewrites from looking into them. The query's annotations make nodes explicit, keep
//! explicit nodes of the formula lazy, and fix the operand order of an intersection (not one that De Morgan
//! turns into a union) or of a synchronized product.

use std::cell::OnceCell;
use std::cmp::{Ordering, Reverse};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, VecDeque, btree_map};
use std::ops::Deref;
use std::sync::Arc;

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use typed_index_collections::TiVec;

use super::deep;
use crate::formula::{Formula, Node, Pad, ResultTape, SyncSpec, TapePair};
use crate::ids::{ExecId, Id, LeafId, NodeId};
use crate::leaf::Leaf;
use crate::plan::{Annotations, Order};
use crate::{ExplicitOptions, Tape};

/// A leaf of the formula, or an explicit node that the query built.
#[derive(Clone, Debug)]
pub(crate) enum LeafRef<'f> {
	Borrowed(&'f Leaf),
	Shared(Arc<Leaf>),
}

impl Deref for LeafRef<'_> {
	type Target = Leaf;

	fn deref(&self) -> &Leaf {
		match self {
			LeafRef::Borrowed(leaf) => leaf,
			LeafRef::Shared(leaf) => leaf,
		}
	}
}

#[derive(Clone, Debug)]
pub(crate) enum Op<'f> {
	Leaf(LeafRef<'f>),
	/// Nested unions flattened into one node, cheaper branches first.
	Union(Arc<[ExecId]>),
	Intersection(ExecId, ExecId),
	Complement(ExecId),
	Identity(ExecId),
	Project(ExecId, Arc<[usize]>),
	/// `{w | w·p^k ∈ child}`; its macrostates are a state of the child and the number of the last step read
	/// (see [`PadSteps`](super::pad::PadSteps)).
	PadClosure(ExecId, Arc<Pad>),
	Sync(ExecId, ExecId, Arc<SyncSpec>),
	/// `{w | w ∈ lhs, (w, w) ∈ rhs}`, with pair macrostates.
	Diagonal(ExecId, ExecId),
	/// Replaced by a leaf, or by [`Transparent`](Op::Transparent), before the search.
	Explicit {
		child: ExecId,
		options: ExplicitOptions,
		origin: NodeId,
	},
	/// An explicit node that stayed lazy, whose macrostates are its child's.
	Transparent(ExecId),
	/// The prefix closure, whose macrostates are its child's, accepting when they reach an accepting one.
	Prefixes(ExecId),
	/// The subset construction over the branches, each state tagged with its branch. The root of
	/// [`acceptance_combinations`](crate::Formula::acceptance_combinations) is one, and so is a union of
	/// live-deterministic branches that a product multiplies.
	Subset(Arc<[ExecId]>),
}

impl Op<'_> {
	pub(crate) fn children(&self) -> impl Iterator<Item = ExecId> {
		let (operands, branches): ([Option<ExecId>; 2], &[ExecId]) = match self {
			Op::Leaf(_) => ([None, None], &[]),
			Op::Union(branches) | Op::Subset(branches) => ([None, None], branches),
			Op::Intersection(a, b) | Op::Sync(a, b, _) | Op::Diagonal(a, b) => {
				([Some(*a), Some(*b)], &[])
			}
			Op::Complement(a)
			| Op::Identity(a)
			| Op::Project(a, _)
			| Op::PadClosure(a, _)
			| Op::Explicit { child: a, .. }
			| Op::Transparent(a)
			| Op::Prefixes(a) => ([Some(*a), None], &[]),
		};

		operands
			.into_iter()
			.flatten()
			.chain(branches.iter().copied())
	}

	/// The child whose macrostates this node shares, if any.
	pub(crate) fn transparent_child(&self) -> Option<ExecId> {
		match *self {
			Op::Identity(child)
			| Op::Project(child, _)
			| Op::Transparent(child)
			| Op::Prefixes(child) => Some(child),
			_ => None,
		}
	}
}

#[derive(Debug)]
pub(crate) struct ExecNode<'f> {
	pub(crate) op: Op<'f>,
	pub(crate) arity: usize,
}

#[derive(Debug)]
pub(crate) struct Exec<'f> {
	/// Children come before their parents.
	pub(crate) nodes: TiVec<ExecId, ExecNode<'f>>,
	pub(crate) root: ExecId,
	pub(crate) reachable: TiVec<ExecId, bool>,
	/// The node of each source node that has one, by source node.
	pub(crate) sources: Vec<(NodeId, ExecId)>,
}

impl Exec<'_> {
	/// `node` and the children whose macrostates it shares, down to their owner.
	pub(crate) fn sharing(&self, node: ExecId) -> impl Iterator<Item = ExecId> {
		std::iter::successors(Some(node), |&node| self.nodes[node].op.transparent_child())
	}

	/// The node that owns the macrostates of `node`.
	pub(crate) fn owner(&self, node: ExecId) -> ExecId {
		self.sharing(node).last().unwrap_or(node)
	}
}

/// A source node in one of three forms; `Inner` is a node marked explicit by the query, without the mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Form {
	Inner,
	Plain,
	Negated,
}

type Src = (NodeId, Form);

fn plain(node: NodeId) -> Src {
	(node, Form::Plain)
}

#[derive(Clone, Copy, Debug)]
enum Boolean {
	Union,
	Intersection,
}

impl Boolean {
	/// The operation that De Morgan's laws swap with this one.
	fn dual(self) -> Boolean {
		match self {
			Boolean::Union => Boolean::Intersection,
			Boolean::Intersection => Boolean::Union,
		}
	}
}

/// The most operands of a flattened natural join, as joining them costs the cube of their number.
const JOIN_OPERANDS: usize = 16;

/// An operand of a natural join, with the tape of the join's result that each of its tapes reads.
#[derive(Debug)]
struct JoinOperand {
	src: Src,
	columns: Box<[usize]>,
}

/// A node of the DAG in a natural join, with the result tape that each of its tapes reads.
struct Joined {
	node: ExecId,
	columns: Vec<usize>,
}

/// What a source node in one form becomes in the DAG.
#[derive(Debug)]
enum Decision {
	Alias(Src),
	Leaf(LeafId),
	Complement(Src),
	/// The operation, its operands, and whether their order is fixed.
	Boolean(Boolean, Src, Src, bool),
	IdentityOf(Boolean, Src, Src, bool),
	Identity(Src),
	Project(Src, Arc<[usize]>),
	PadClosure(Src, Arc<Pad>),
	Diagonal(Src, Src),
	/// `U ∩ X'` for the diagonal of `U` and a sync product, with the product's two tapes synchronized.
	DiagonalSync(Src, Src, Src, Arc<SyncSpec>),
	Sync(Src, Src, Arc<SyncSpec>),
	/// Binary compositions in their original order; explicit and fixed-order nodes are opaque.
	CompositionChain(Box<[Src]>, Arc<SyncSpec>),
	/// The operands of nested natural joins; explicit and fixed-order nodes are opaque.
	Join(Box<[JoinOperand]>),
	Explicit(Src, ExplicitOptions, NodeId),
	Prefixes(Src),
}

impl Decision {
	fn deps(&self) -> Vec<Src> {
		match self {
			Decision::Leaf(_) => Vec::new(),
			Decision::Alias(s)
			| Decision::Complement(s)
			| Decision::Identity(s)
			| Decision::Project(s, _)
			| Decision::PadClosure(s, _)
			| Decision::Explicit(s, ..)
			| Decision::Prefixes(s) => vec![*s],
			Decision::Boolean(_, a, b, _)
			| Decision::IdentityOf(_, a, b, _)
			| Decision::Diagonal(a, b)
			| Decision::Sync(a, b, _) => vec![*a, *b],
			Decision::CompositionChain(leaves, _) => leaves.to_vec(),
			Decision::Join(operands) => operands.iter().map(|operand| operand.src).collect(),
			Decision::DiagonalSync(u, a, b, _) => vec![*u, *a, *b],
		}
	}
}

struct Rewriter<'a> {
	formula: &'a Formula,
	annotations: &'a Annotations,
}

impl Rewriter<'_> {
	fn is_marked(&self, node: NodeId) -> bool {
		self.annotations.explicit.contains_key(&node)
			&& !matches!(self.formula.nodes[node], Node::Explicit(..))
	}

	fn order(&self, node: NodeId) -> Order {
		self.annotations
			.order
			.get(&node)
			.copied()
			.unwrap_or_default()
	}

	fn identity_child(&self, node: NodeId) -> Option<NodeId> {
		match self.formula.nodes[node] {
			Node::Identity(child) if !self.is_marked(node) => Some(child),
			_ => None,
		}
	}

	/// The decision of every source node that `roots` depend on, in an order where dependencies come first (a
	/// smaller node, or the same node in an earlier form).
	fn decide_all(&self, roots: &[NodeId]) -> BTreeMap<Src, Decision> {
		let mut decisions = BTreeMap::new();
		let mut stack: Vec<Src> = roots.iter().map(|&root| plain(root)).collect();
		while let Some(src) = stack.pop() {
			if let btree_map::Entry::Vacant(entry) = decisions.entry(src) {
				let decision = self.decide(src);
				stack.extend(decision.deps());
				entry.insert(decision);
			}
		}

		decisions
	}

	fn decide(&self, (node, form): Src) -> Decision {
		if self.is_marked(node) {
			match form {
				Form::Plain => {
					let options = self.annotations.explicit[&node];

					return Decision::Explicit((node, Form::Inner), options, node);
				}
				Form::Negated => return Decision::Complement(plain(node)),
				Form::Inner => {}
			}
		}

		let negated = form == Form::Negated;

		match &self.formula.nodes[node] {
			Node::Explicit(child, _) if self.annotations.lazy.contains(&node) => {
				Decision::Alias((*child, form))
			}
			Node::Complement(child) if negated && self.formula.pads[*child] => {
				Decision::Complement(plain(node))
			}
			Node::Complement(child) => {
				Decision::Alias((*child, if negated { Form::Plain } else { Form::Negated }))
			}
			Node::Union(a, b) => self.decide_boolean(Boolean::Union, *a, *b, negated, Order::Auto),
			Node::Intersection(a, b) => {
				let order = self.order(node);

				self.decide_boolean(Boolean::Intersection, *a, *b, negated, order)
			}
			_ if negated => Decision::Complement(plain(node)),
			Node::Leaf(leaf) => Decision::Leaf(*leaf),
			Node::Identity(child) => Decision::Identity(plain(*child)),
			Node::Project(child, tapes) => self.decide_project(*child, tapes),
			Node::PadClosure(child, pad) => Decision::PadClosure(plain(*child), Arc::clone(pad)),
			Node::Sync(a, b, spec) if self.order(node) == Order::Auto && spec.is_composition() => {
				self.decide_composition(*a, *b, spec)
			}
			Node::Sync(a, b, spec) if self.order(node) == Order::Swapped => {
				Decision::Sync(plain(*b), plain(*a), Arc::new(spec.swapped()))
			}
			Node::Sync(a, b, spec) if self.is_join(node, *a, *b, spec) => {
				self.decide_join(node, *a, *b, spec)
			}
			Node::Sync(a, b, spec) => Decision::Sync(plain(*a), plain(*b), Arc::clone(spec)),
			Node::Explicit(child, options) => {
				let options = self.annotations.explicit.get(&node).unwrap_or(options);

				Decision::Explicit(plain(*child), *options, node)
			}
			Node::Prefixes(child) => Decision::Prefixes(plain(*child)),
		}
	}

	fn composition_parts(&self, node: NodeId) -> Option<(NodeId, NodeId, &Arc<SyncSpec>)> {
		if self.is_marked(node) || self.order(node) != Order::Auto {
			return None;
		}

		match &self.formula.nodes[node] {
			Node::Sync(a, b, spec)
				if spec.is_composition()
					&& self.formula.arities[*a] == 2
					&& self.formula.arities[*b] == 2 =>
			{
				Some((*a, *b, spec))
			}
			_ => None,
		}
	}

	/// Flattens a chain without changing the order of its relations. Only a canonical composition may be opened;
	/// all other operands are opaque leaves.
	fn decide_composition(&self, a: NodeId, b: NodeId, spec: &Arc<SyncSpec>) -> Decision {
		let mut pending = vec![b, a];
		let mut leaves = Vec::new();
		while let Some(node) = pending.pop() {
			if let Some((a, b, _)) = self.composition_parts(node) {
				pending.extend([b, a]);
			} else {
				leaves.push(plain(node));
			}
		}

		if leaves.len() > 2 {
			Decision::CompositionChain(leaves.into(), Arc::clone(spec))
		} else {
			Decision::Sync(plain(a), plain(b), Arc::clone(spec))
		}
	}

	/// Whether the sync product `node` of `a` and `b` by `spec` is a natural join that no order annotation fixes, one
	/// that keeps every tape of both operands.
	fn is_join(&self, node: NodeId, a: NodeId, b: NodeId, spec: &SyncSpec) -> bool {
		self.order(node) == Order::Auto
			&& spec.kept_tapes() == self.formula.arities[a] + self.formula.arities[b]
	}

	/// The operands of `node` if it is a natural join that no annotation touches.
	fn join_parts(&self, node: NodeId) -> Option<(NodeId, NodeId, &SyncSpec)> {
		match &self.formula.nodes[node] {
			Node::Sync(a, b, spec) if self.is_join(node, *a, *b, spec) && !self.is_marked(node) => {
				Some((*a, *b, spec))
			}
			_ => None,
		}
	}

	/// The result tape that each tape of `a` and of `b` reads in their natural join by `spec`, whose own tapes read
	/// `columns`.
	fn operand_columns(
		&self,
		a: NodeId,
		b: NodeId,
		spec: &SyncSpec,
		columns: &[usize],
	) -> (Vec<usize>, Vec<usize>) {
		let mut lhs = vec![0; self.formula.arities[a]];
		let mut rhs = vec![0; self.formula.arities[b]];

		for (tape, &column) in spec.layout.iter().zip(columns) {
			let (i, j) = match tape.source {
				Tape::Lhs(i) => (Some(i), tape.peer),
				Tape::Rhs(j) => (tape.peer, Some(j)),
			};

			if let Some(i) = i {
				lhs[i] = column;
			}

			if let Some(j) = j {
				rhs[j] = column;
			}
		}

		(lhs, rhs)
	}

	/// Flattens the natural joins below the natural join `node` that no annotation touches into their operands, each
	/// with the result tape that each of its tapes reads.
	fn decide_join(&self, node: NodeId, a: NodeId, b: NodeId, spec: &Arc<SyncSpec>) -> Decision {
		let columns: Vec<usize> = (0..self.formula.arities[node]).collect();
		let (lhs, rhs) = self.operand_columns(a, b, spec, &columns);
		let mut pending = VecDeque::from([(a, lhs), (b, rhs)]);
		let mut operands = Vec::new();
		// A relation joined again on the same tapes adds nothing.
		let mut seen = FxHashSet::default();

		// Top down, so that the joins left whole are joined on their own.
		while let Some((at, columns)) = pending.pop_front() {
			if !seen.insert((at, columns.clone())) {
				continue;
			}

			let room = operands.len() + pending.len() + 2 <= JOIN_OPERANDS;

			match self.join_parts(at) {
				Some((left, right, inner)) if room => {
					let (lhs, rhs) = self.operand_columns(left, right, inner, &columns);
					pending.extend([(left, lhs), (right, rhs)]);
				}
				_ => operands.push(JoinOperand {
					src: plain(at),
					columns: columns.into(),
				}),
			}
		}

		if operands.len() > 2 {
			Decision::Join(operands.into())
		} else {
			Decision::Sync(plain(a), plain(b), Arc::clone(spec))
		}
	}

	fn decide_boolean(
		&self,
		op: Boolean,
		a: NodeId,
		b: NodeId,
		negated: bool,
		order: Order,
	) -> Decision {
		if negated {
			return Decision::Boolean(op.dual(), (a, Form::Negated), (b, Form::Negated), false);
		}

		let (a, b) = if order == Order::Swapped {
			(b, a)
		} else {
			(a, b)
		};
		let fixed = order != Order::Auto;

		match (self.identity_child(a), self.identity_child(b)) {
			(Some(lhs), Some(rhs)) => Decision::IdentityOf(op, plain(lhs), plain(rhs), fixed),
			_ => Decision::Boolean(op, plain(a), plain(b), fixed),
		}
	}

	fn decide_project(&self, child: NodeId, tapes: &Arc<[usize]>) -> Decision {
		let mut base = child;
		let mut kept = Arc::clone(tapes);
		while !self.is_marked(base)
			&& let Node::Project(inner, inner_tapes) = &self.formula.nodes[base]
		{
			kept = kept.iter().map(|&tape| inner_tapes[tape]).collect();
			base = *inner;
		}

		if let Some(language) = self.identity_child(base) {
			match kept.len() {
				1 => return Decision::Alias(plain(language)),
				2 => return Decision::Alias(plain(base)),
				_ => {}
			}
		}

		if kept.iter().copied().eq(0..self.formula.arities[base]) {
			return Decision::Alias(plain(base));
		}

		if kept.len() == 1
			&& !self.is_marked(base)
			&& self.order(base) == Order::Auto
			&& let Node::Intersection(p, q) = self.formula.nodes[base]
			&& self.formula.arities[base] == 2
		{
			if let Some(u) = self.identity_child(p) {
				return self.decide_diagonal(u, q);
			}

			if let Some(u) = self.identity_child(q) {
				return self.decide_diagonal(u, p);
			}
		}

		Decision::Project(plain(base), kept)
	}

	/// `{w | w ∈ u, (w, w) ∈ x}`.
	fn decide_diagonal(&self, u: NodeId, x: NodeId) -> Decision {
		if !self.is_marked(x)
			&& self.order(x) == Order::Auto
			&& let Node::Sync(a, b, spec) = &self.formula.nodes[x]
			&& let [first, second] = *spec.layout
			&& first.peer.is_none()
			&& second.peer.is_none()
			&& let (Tape::Lhs(lhs), Tape::Rhs(rhs)) | (Tape::Rhs(rhs), Tape::Lhs(lhs)) =
				(first.source, second.source)
		{
			let spec = SyncSpec {
				pairs: spec
					.pairs
					.iter()
					.copied()
					.chain([TapePair { lhs, rhs }])
					.collect(),
				layout: [ResultTape {
					source: Tape::Lhs(lhs),
					peer: Some(rhs),
				}]
				.into(),
			};

			return Decision::DiagonalSync(plain(u), plain(*a), plain(*b), Arc::new(spec));
		}

		Decision::Diagonal(plain(u), plain(x))
	}
}

/// The structure of a node, by which equal nodes are built once.
#[derive(PartialEq, Eq, Hash)]
enum Key {
	Leaf(LeafId),
	Union(Arc<[ExecId]>),
	Intersection(ExecId, ExecId),
	/// An intersection whose operands an annotation ordered.
	OrderedIntersection(ExecId, ExecId),
	Complement(ExecId),
	Identity(ExecId),
	Project(ExecId, Arc<[usize]>),
	PadClosure(ExecId, Arc<Pad>),
	Sync(ExecId, ExecId, Arc<SyncSpec>),
	Diagonal(ExecId, ExecId),
	Explicit(ExecId, NodeId),
	Prefixes(ExecId),
	Subset(Arc<[ExecId]>),
}

/// A bound on the number of macrostates, and the depth, to order operands: the smaller bound goes left, depth only
/// breaking ties, as a shallower operand can still be the larger one in a product join.
#[derive(Clone, Copy)]
struct Cost {
	depth: u32,
	log_states: f64,
}

impl Cost {
	/// The cost of a product of `self` and `other`.
	fn product(self, other: Cost) -> Cost {
		Cost {
			depth: self.depth.max(other.depth) + 1,
			log_states: self.log_states + other.log_states,
		}
	}
}

impl Ord for Cost {
	fn cmp(&self, other: &Cost) -> Ordering {
		self.log_states
			.total_cmp(&other.log_states)
			.then(self.depth.cmp(&other.depth))
	}
}

impl PartialOrd for Cost {
	fn partial_cmp(&self, other: &Cost) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl PartialEq for Cost {
	fn eq(&self, other: &Cost) -> bool {
		self.cmp(other).is_eq()
	}
}

impl Eq for Cost {}

#[derive(Default)]
struct Emitter<'f> {
	nodes: TiVec<ExecId, ExecNode<'f>>,
	costs: TiVec<ExecId, Cost>,
	pads: TiVec<ExecId, bool>,
	/// Whether each node is live-deterministic, which makes a union over it a subset construction. Only unions ask,
	/// so a formula without them never scans its leaves.
	deterministic: TiVec<ExecId, OnceCell<bool>>,
	interned: FxHashMap<Key, ExecId>,
	/// Intersections already reassociated, so that the pairwise shape they chose is not reassociated again.
	reassociated: FxHashSet<ExecId>,
	/// Intersections whose operands an annotation ordered, which keep the shape the plan chose in a reassociation.
	ordered: FxHashSet<ExecId>,
}

impl<'f> Emitter<'f> {
	fn emit(&mut self, key: Key, op: Op<'f>, arity: usize, cost: Cost) -> ExecId {
		match self.interned.entry(key) {
			Entry::Occupied(entry) => *entry.get(),
			Entry::Vacant(entry) => {
				let pads = match &op {
					Op::Leaf(leaf) => leaf.has_padding,
					Op::Complement(_) => false,
					op => op.children().any(|child| self.pads[child]),
				};

				self.pads.push(pads);
				self.deterministic.push(OnceCell::new());
				let id = self.nodes.push_and_get_key(ExecNode { op, arity });
				self.costs.push(cost);

				*entry.insert(id)
			}
		}
	}

	/// The node of `decision`, whose dependencies are `built`.
	fn emit_decision(
		&mut self,
		formula: &'f Formula,
		built: &FxHashMap<Src, ExecId>,
		decision: &Decision,
		multiplied: bool,
	) -> ExecId {
		match decision {
			Decision::Alias(src) => built[src],
			Decision::Leaf(index) => self.leaf(*index, &formula.leaves[*index]),
			Decision::Complement(src) => self.complement(built[src]),
			Decision::Boolean(op, a, b, fixed) => {
				self.boolean(*op, built[a], built[b], *fixed, multiplied)
			}
			Decision::IdentityOf(op, lhs, rhs, fixed) => {
				let inner = self.boolean(*op, built[lhs], built[rhs], *fixed, multiplied);

				self.identity(inner)
			}
			Decision::Identity(src) => self.identity(built[src]),
			Decision::Project(src, tapes) => self.project(built[src], tapes),
			Decision::PadClosure(src, pad) => self.pad_closure(built[src], pad),
			Decision::Diagonal(u, x) => self.diagonal(built[u], built[x]),
			Decision::DiagonalSync(u, a, b, spec) => {
				let synced = self.sync(built[a], built[b], spec);

				self.intersection(built[u], synced, false)
			}
			Decision::Sync(a, b, spec) => self.sync(built[a], built[b], spec),
			Decision::CompositionChain(leaves, spec) => {
				let leaves: Vec<ExecId> = leaves.iter().map(|src| built[src]).collect();

				self.compose_chain(&leaves, spec)
			}
			Decision::Join(operands) => self.join(operands, built),
			Decision::Prefixes(src) => self.prefixes(built[src]),
			Decision::Explicit(src, options, origin) => {
				self.explicit(built[src], *options, *origin)
			}
		}
	}

	fn unary_cost(&self, child: ExecId) -> Cost {
		let cost = self.costs[child];

		Cost {
			depth: cost.depth + 1,
			log_states: cost.log_states,
		}
	}

	fn product_cost(&self, a: ExecId, b: ExecId) -> Cost {
		self.costs[a].product(self.costs[b])
	}

	fn leaf(&mut self, index: LeafId, leaf: &'f Leaf) -> ExecId {
		let states = u32::try_from(leaf.num_states().max(1)).unwrap_or(u32::MAX);
		let cost = Cost {
			depth: 0,
			log_states: f64::from(states).log2(),
		};
		let op = Op::Leaf(LeafRef::Borrowed(leaf));

		self.emit(Key::Leaf(index), op, leaf.arity(), cost)
	}

	/// `fixed` keeps the order of the operands of an intersection. An automatic one reassociates over an
	/// intersection on the left, `(A ∩ B) ∩ C` becoming the cheapest of the three pairwise shapes, below.
	/// `multiplied` is for a union, see [`union_of`](Emitter::union_of).
	fn boolean(
		&mut self,
		op: Boolean,
		a: ExecId,
		b: ExecId,
		fixed: bool,
		multiplied: bool,
	) -> ExecId {
		match op {
			Boolean::Union => self.union(a, b, multiplied),
			Boolean::Intersection if fixed => self.intersection(a, b, true),
			Boolean::Intersection => self.associative_intersection(a, b),
		}
	}

	/// The intersection of `a` and `b`, the cheaper operand left. An intersection on the left reassociates:
	/// `(A ∩ B) ∩ C` becomes the cheapest of `(A ∩ B) ∩ C`, `(A ∩ C) ∩ B` and `(B ∩ C) ∩ A`, by the bound on the
	/// macrostates of the outer product, as the join of a product explores each left move against the right ones,
	/// so the pairwise shape decides what gets built, not the nesting of the formula. An annotated operand keeps
	/// the shape the plan chose, an intersection whose operands the plan ordered keeps its grouping, and a
	/// reassociated subterm is not reassociated again (which would undo it).
	fn associative_intersection(&mut self, a: ExecId, b: ExecId) -> ExecId {
		if let Op::Intersection(c, d) = self.nodes[a].op.clone()
			&& !self.reassociated.contains(&a)
			&& !self.ordered.contains(&a)
			&& let Some((left, right)) = [
				(a, b),
				(self.intersection(c, b, false), d),
				(self.intersection(d, b, false), c),
			]
			.into_iter()
			.min_by_key(|&(outer, inner)| self.product_cost(outer, inner))
			&& !self.annotated(left)
			&& !self.annotated(right)
		{
			self.reassociated.insert(left);

			return self.intersection(left, right, false);
		}

		self.intersection(a, b, false)
	}

	/// `fixed` keeps the order of the operands, which otherwise puts the cheaper one left.
	fn intersection(&mut self, a: ExecId, b: ExecId, fixed: bool) -> ExecId {
		if a == b {
			return a;
		}

		let (a, b, key) = if fixed {
			(a, b, Key::OrderedIntersection(a, b))
		} else if self.costs[a] <= self.costs[b] {
			(a, b, Key::Intersection(a.min(b), a.max(b)))
		} else {
			(b, a, Key::Intersection(a.min(b), a.max(b)))
		};

		let cost = self.product_cost(a, b);
		let arity = self.nodes[a].arity;
		let id = self.emit(key, Op::Intersection(a, b), arity, cost);

		if fixed {
			self.ordered.insert(id);
		}

		id
	}

	/// Whether any annotation of the query touches `node`, so that its shape is the plan's choice: a leaf and an
	/// intersection are fine to reassociate around, an inner node is not (its plan may rely on its position, as
	/// `Order` does, and its cost feeds the outer one).
	fn annotated(&self, node: ExecId) -> bool {
		!matches!(&self.nodes[node].op, Op::Leaf(_) | Op::Intersection(..))
	}

	fn is_deterministic(&self, node: ExecId) -> bool {
		*self.deterministic[node].get_or_init(|| {
			deep(|| match &self.nodes[node].op {
				Op::Leaf(leaf) => leaf.is_live_deterministic(),
				Op::Complement(_) | Op::Subset(_) => true,
				Op::Identity(child) => self.is_deterministic(*child),
				Op::Intersection(a, b) | Op::Diagonal(a, b) => {
					self.is_deterministic(*a) && self.is_deterministic(*b)
				}
				Op::Sync(a, b, spec) => {
					spec.kept_tapes() == self.nodes[*a].arity + self.nodes[*b].arity
						&& self.is_deterministic(*a)
						&& self.is_deterministic(*b)
				}
				_ => false,
			})
		})
	}

	/// The branches that `node` adds to a union above it.
	fn push_branches(&self, node: ExecId, branches: &mut Vec<ExecId>) {
		match &self.nodes[node].op {
			Op::Union(inner) | Op::Subset(inner) => branches.extend_from_slice(inner),
			_ => branches.push(node),
		}
	}

	fn union(&mut self, a: ExecId, b: ExecId, multiplied: bool) -> ExecId {
		let mut branches = Vec::new();
		self.push_branches(a, &mut branches);
		self.push_branches(b, &mut branches);

		self.union_of(branches, multiplied)
	}

	/// One union node over `branches`, as a chain of binary unions would copy every macrostate into each union
	/// above it. Over live-deterministic branches that a product multiplies (`multiplied`) it is a subset
	/// construction, as tagged branches there would meet each branch of the other union. Elsewhere it stays tagged,
	/// with at most one macrostate per member of each set that the subset construction would reach, whose sets
	/// can be exponentially many.
	fn union_of(&mut self, mut branches: Vec<ExecId>, multiplied: bool) -> ExecId {
		branches.sort_unstable();
		branches.dedup();
		if let [only] = branches[..] {
			return only;
		}

		let costs = branches.iter().map(|&node| self.costs[node]);
		let depth = costs.clone().map(|cost| cost.depth).max().unwrap_or(0) + 1;
		let arity = self.nodes[branches[0]].arity;

		if multiplied && branches.iter().all(|&branch| self.is_deterministic(branch)) {
			// Up to one macrostate per choice of a state in each branch.
			let cost = Cost {
				depth,
				log_states: costs.map(|cost| cost.log_states).sum(),
			};
			let branches: Arc<[ExecId]> = branches.into();

			return self.emit(
				Key::Subset(Arc::clone(&branches)),
				Op::Subset(branches),
				arity,
				cost,
			);
		}

		let key = Key::Union(branches.as_slice().into());
		let cost = Cost {
			depth,
			log_states: log2_sum(costs.map(|cost| cost.log_states)),
		};
		branches.sort_by_key(|&branch| self.costs[branch]);

		self.emit(key, Op::Union(branches.into()), arity, cost)
	}

	fn identity(&mut self, child: ExecId) -> ExecId {
		let cost = self.unary_cost(child);

		self.emit(Key::Identity(child), Op::Identity(child), 2, cost)
	}

	fn prefixes(&mut self, child: ExecId) -> ExecId {
		if matches!(self.nodes[child].op, Op::Prefixes(_)) {
			return child;
		}

		let cost = self.unary_cost(child);
		let arity = self.nodes[child].arity;

		self.emit(Key::Prefixes(child), Op::Prefixes(child), arity, cost)
	}

	fn complement(&mut self, child: ExecId) -> ExecId {
		if let Op::Complement(inner) = self.nodes[child].op
			&& !self.pads[inner]
		{
			return inner;
		}

		let mut cost = self.unary_cost(child);
		// Up to one macrostate per set of the child's states.
		cost.log_states = cost.log_states.exp2();
		let arity = self.nodes[child].arity;

		self.emit(Key::Complement(child), Op::Complement(child), arity, cost)
	}

	fn pad_closure(&mut self, child: ExecId, pad: &Arc<Pad>) -> ExecId {
		let cost = self.unary_cost(child);
		let key = Key::PadClosure(child, Arc::clone(pad));
		let op = Op::PadClosure(child, Arc::clone(pad));
		let arity = self.nodes[child].arity;

		self.emit(key, op, arity, cost)
	}

	fn project(&mut self, child: ExecId, tapes: &Arc<[usize]>) -> ExecId {
		let cost = self.unary_cost(child);
		let key = Key::Project(child, Arc::clone(tapes));
		let op = Op::Project(child, Arc::clone(tapes));

		self.emit(key, op, tapes.len(), cost)
	}

	fn diagonal(&mut self, u: ExecId, x: ExecId) -> ExecId {
		let cost = self.product_cost(u, x);

		self.emit(Key::Diagonal(u, x), Op::Diagonal(u, x), 1, cost)
	}

	/// Composes the relations in `leaves`, from left to right, minimizing the sum of estimated macrostate bounds of
	/// every composition below the root. This is optimal under [`Cost`], not necessarily for actual lazy exploration.
	fn compose_chain(&mut self, leaves: &[ExecId], spec: &Arc<SyncSpec>) -> ExecId {
		debug_assert!(leaves.len() >= 3);
		let costs: Vec<Cost> = leaves.iter().map(|&leaf| self.costs[leaf]).collect();
		let best = associate_chain(&costs);

		// Only the compositions of the cheapest tree are built, each after its parts.
		let last = leaves.len() - 1;
		let mut parts = vec![(0, last)];
		let mut next = 0;

		while let Some(&(start, end)) = parts.get(next) {
			let split = best[start][end].split;
			parts.extend(
				[(start, split - 1), (split, end)]
					.into_iter()
					.filter(|(start, end)| start < end),
			);
			next += 1;
		}

		let mut trees: Vec<Vec<ExecId>> = leaves
			.iter()
			.map(|&leaf| vec![leaf; leaves.len()])
			.collect();

		for &(start, end) in parts.iter().rev() {
			let split = best[start][end].split;
			trees[start][end] = self.sync(trees[start][split - 1], trees[split][end], spec);
		}

		trees[0][last]
	}

	/// The natural join of `operands`, whose nodes are `built`, joined pairwise. Each step joins the two parts that
	/// share a tape, where two do, whose join reads the fewest tapes, then synchronizes the most, then has the smallest
	/// bound, as operands that read the same tapes reach far fewer pairs of states than the bound. The result reads the
	/// tapes in order.
	fn join(&mut self, operands: &[JoinOperand], built: &FxHashMap<Src, ExecId>) -> ExecId {
		let mut parts: Vec<Joined> = operands
			.iter()
			.map(|operand| Joined {
				node: built[&operand.src],
				columns: operand.columns.to_vec(),
			})
			.collect();

		while parts.len() > 1 {
			let pairs = (1..parts.len()).flat_map(|j| (0..j).map(move |i| (i, j)));
			let (i, j) = pairs
				.min_by_key(|&(i, j)| {
					let a = &parts[i];
					let b = &parts[j];
					let shared = a
						.columns
						.iter()
						.filter(|column| b.columns.contains(column))
						.count();

					(
						shared == 0,
						a.columns.len() + b.columns.len() - shared,
						Reverse(shared),
						self.product_cost(a.node, b.node),
					)
				})
				.expect("at least two parts");

			let b = parts.swap_remove(j);
			let a = parts.swap_remove(i);

			let joined = if self.costs[a.node] <= self.costs[b.node] {
				self.join_step(&a, &b)
			} else {
				self.join_step(&b, &a)
			};

			parts.push(joined);
		}

		parts.pop().expect("a join has operands").node
	}

	/// The natural join of `a` and `b`, `a` on the left.
	fn join_step(&mut self, a: &Joined, b: &Joined) -> Joined {
		let position = |tapes: &[usize], column: usize| tapes.iter().position(|&c| c == column);
		let mut columns: Vec<usize> = a.columns.iter().chain(&b.columns).copied().collect();

		columns.sort_unstable();
		columns.dedup();

		let pairs = a
			.columns
			.iter()
			.enumerate()
			.filter_map(|(lhs, &column)| {
				position(&b.columns, column).map(|rhs| TapePair { lhs, rhs })
			})
			.collect();

		let layout = columns
			.iter()
			.map(|&column| match position(&a.columns, column) {
				Some(lhs) => ResultTape {
					source: Tape::Lhs(lhs),
					peer: position(&b.columns, column),
				},
				None => ResultTape {
					source: Tape::Rhs(position(&b.columns, column).expect("a tape of b")),
					peer: None,
				},
			})
			.collect();

		let spec = Arc::new(SyncSpec { pairs, layout });
		let node = self.sync(a.node, b.node, &spec);

		Joined { node, columns }
	}

	fn sync(&mut self, a: ExecId, b: ExecId, spec: &Arc<SyncSpec>) -> ExecId {
		let cost = self.product_cost(a, b);
		let key = Key::Sync(a, b, Arc::clone(spec));
		let op = Op::Sync(a, b, Arc::clone(spec));

		self.emit(key, op, spec.layout.len(), cost)
	}

	fn explicit(&mut self, child: ExecId, options: ExplicitOptions, origin: NodeId) -> ExecId {
		// The outer node adds nothing, unless the inner one may stay lazy at fewer states than it allows.
		if let Op::Explicit { options: inner, .. } = self.nodes[child].op
			&& inner
				.max_states
				.is_none_or(|inner| options.max_states.is_some_and(|outer| outer <= inner))
		{
			return child;
		}

		let cost = self.unary_cost(child);
		let op = Op::Explicit {
			child,
			options,
			origin,
		};
		let arity = self.nodes[child].arity;

		self.emit(Key::Explicit(child, origin), op, arity, cost)
	}
}

/// One way to compose the relations `start..=end` of a chain, `start..split` then `split..=end`.
#[derive(Clone, Copy)]
struct Choice {
	/// log2 of the sum of the bounds of the compositions below its own, none for a single relation.
	work: f64,
	cost: Cost,
	/// 0 for a single relation.
	split: usize,
}

/// For every interval `start..=end` of a chain of relations that cost `costs`, the way to compose it with the least
/// work and then the least depth, at `[start][end]`.
fn associate_chain(costs: &[Cost]) -> Vec<Vec<Choice>> {
	let mut best: Vec<Vec<Choice>> = costs
		.iter()
		.map(|&cost| {
			let single = Choice {
				work: f64::NEG_INFINITY,
				cost,
				split: 0,
			};

			vec![single; costs.len()]
		})
		.collect();

	// The bound of a composition, which the work of one above it counts.
	let bound = |choice: Choice| {
		if choice.split == 0 {
			f64::NEG_INFINITY
		} else {
			choice.cost.log_states
		}
	};

	for len in 2..=costs.len() {
		for start in 0..=costs.len() - len {
			let end = start + len - 1;

			for split in start + 1..=end {
				let left = best[start][split - 1];
				let right = best[split][end];
				let candidate = Choice {
					work: log2_sum([left.work, right.work, bound(left), bound(right)].into_iter()),
					cost: left.cost.product(right.cost),
					split,
				};
				let current = best[start][end];
				if split == start + 1
					|| candidate
						.work
						.total_cmp(&current.work)
						.then(candidate.cost.depth.cmp(&current.cost.depth))
						.is_lt()
				{
					best[start][end] = candidate;
				}
			}
		}
	}

	best
}

/// `log2(Σ 2^x)` over `logs`, taken relative to the largest so that it does not overflow.
fn log2_sum(logs: impl Iterator<Item = f64> + Clone) -> f64 {
	let max = logs.clone().fold(f64::NEG_INFINITY, f64::max);
	if max.is_infinite() {
		return max;
	}

	max + logs.map(|log| (log - max).exp2()).sum::<f64>().log2()
}

/// Builds the execution DAG of `root`, with the query's `annotations`.
pub(crate) fn build<'f>(formula: &'f Formula, root: NodeId, annotations: &Annotations) -> Exec<'f> {
	let (emitter, built) = emit(formula, &[root], annotations);
	let root = built[&plain(root)];

	finish(emitter, root, &built)
}

/// The DAG of the subset construction over `roots`, of `arity` tapes, and the branch of each root. Roots that
/// build the same node share a branch.
pub(crate) fn build_subset<'f>(
	formula: &'f Formula,
	roots: &[NodeId],
	arity: usize,
	annotations: &Annotations,
) -> (Exec<'f>, Vec<usize>) {
	let (mut emitter, built) = emit(formula, roots, annotations);
	let mut branches: IndexSet<ExecId, FxBuildHasher> = IndexSet::default();
	let branch_of = roots
		.iter()
		.map(|&root| branches.insert_full(built[&plain(root)]).0)
		.collect();
	let branches: Arc<[ExecId]> = branches.into_iter().collect();
	// No operand order to decide above the root.
	let cost = Cost {
		depth: 0,
		log_states: 0.0,
	};
	let root = emitter.emit(
		Key::Subset(Arc::clone(&branches)),
		Op::Subset(branches),
		arity,
		cost,
	);

	(finish(emitter, root, &built), branch_of)
}

/// The nodes of `roots`, with equal subterms built once, and the node of each source node.
fn emit<'f>(
	formula: &'f Formula,
	roots: &[NodeId],
	annotations: &Annotations,
) -> (Emitter<'f>, FxHashMap<Src, ExecId>) {
	let decisions = Rewriter {
		formula,
		annotations,
	}
	.decide_all(roots);
	let aliases = aliases(&decisions);
	let resolve = |src: Src| aliases.get(&src).copied().unwrap_or(src);
	let roots: Vec<Src> = roots.iter().map(|&root| resolve(plain(root))).collect();
	let inner_unions = inner_unions(&decisions, &aliases, &roots);
	let multiplied = multiplied_unions(&decisions);
	let mut emitter = Emitter::default();
	let mut built = FxHashMap::default();
	// The branches of the unions that only one union above uses, which get no node of their own.
	let mut pending: FxHashMap<Src, Vec<ExecId>> = FxHashMap::default();
	for (&src, decision) in &decisions {
		let Decision::Boolean(Boolean::Union, a, b, _) = decision else {
			// The union above an alias of a pending union takes its branches.
			if !(matches!(decision, Decision::Alias(_)) && inner_unions.contains(&resolve(src))) {
				let id =
					emitter.emit_decision(formula, &built, decision, multiplied.contains(&src));
				built.insert(src, id);
			}

			continue;
		};

		let [first, second] = [a, b].map(|operand| {
			pending.remove(&resolve(*operand)).unwrap_or_else(|| {
				let mut branches = Vec::new();
				emitter.push_branches(built[operand], &mut branches);

				branches
			})
		});

		// The larger list takes the smaller, so that a chain of unions costs no more than sorting its branches.
		let (mut branches, smaller) = if first.len() >= second.len() {
			(first, second)
		} else {
			(second, first)
		};

		branches.extend(smaller);
		if inner_unions.contains(&src) {
			pending.insert(src, branches);
		} else {
			built.insert(src, emitter.union_of(branches, multiplied.contains(&src)));
		}
	}

	(emitter, built)
}

/// The DAG of `root`, without the nodes emitted after it.
fn finish<'f>(emitter: Emitter<'f>, root: ExecId, built: &FxHashMap<Src, ExecId>) -> Exec<'f> {
	let mut nodes = emitter.nodes;
	nodes.truncate(root.index() + 1);
	let reachable = reachable(&nodes, root);
	let mut sources: Vec<(NodeId, ExecId)> = built
		.iter()
		.filter(|&(&(_, form), &id)| form == Form::Plain && id <= root && reachable[id])
		.map(|(&(node, _), &id)| (node, id))
		.collect();
	sources.sort_unstable();

	Exec {
		nodes,
		root,
		reachable,
		sources,
	}
}

/// The node that each alias stands for, past chains of aliases.
fn aliases(decisions: &BTreeMap<Src, Decision>) -> FxHashMap<Src, Src> {
	let mut aliases = FxHashMap::default();
	for (&src, decision) in decisions {
		if let Decision::Alias(target) = decision {
			let target = aliases.get(target).copied().unwrap_or(*target);
			aliases.insert(src, target);
		}
	}

	aliases
}

/// The unions, other than `roots`, whose only user is one union, counting the users of their aliases.
fn inner_unions(
	decisions: &BTreeMap<Src, Decision>,
	aliases: &FxHashMap<Src, Src>,
	roots: &[Src],
) -> FxHashSet<Src> {
	let mut users: FxHashMap<Src, (usize, bool)> = FxHashMap::default();
	for decision in decisions.values() {
		if matches!(decision, Decision::Alias(_)) {
			continue;
		}

		let by_union = matches!(decision, Decision::Boolean(Boolean::Union, ..));
		for dep in decision.deps() {
			let dep = aliases.get(&dep).copied().unwrap_or(dep);
			let (count, all_unions) = users.entry(dep).or_insert((0, true));
			*count += 1;
			*all_unions &= by_union;
		}
	}

	decisions
		.iter()
		.filter(|&(&src, decision)| {
			matches!(decision, Decision::Boolean(Boolean::Union, ..))
				&& !roots.contains(&src)
				&& users.get(&src) == Some(&(1, true))
		})
		.map(|(&src, _)| src)
		.collect()
}

/// The source nodes whose initial macrostates a product above pairs with those of a union, through the nodes that
/// keep their child's initial macrostates. A tagged union among them would pair each of its branches with each
/// branch of the other union.
fn multiplied_unions(decisions: &BTreeMap<Src, Decision>) -> FxHashSet<Src> {
	let is_union = |decision: &Decision| {
		matches!(
			decision,
			Decision::Boolean(Boolean::Union, ..) | Decision::IdentityOf(Boolean::Union, ..)
		)
	};
	if !decisions.values().any(is_union) {
		return FxHashSet::default();
	}

	// The nodes whose initial macrostates hold a union's choice of a branch, children first.
	let mut choosing = FxHashSet::default();

	for (&src, decision) in decisions {
		// A complement has one initial set of its child's states.
		let chooses = is_union(decision)
			|| (!matches!(decision, Decision::Complement(_))
				&& decision.deps().iter().any(|dep| choosing.contains(dep)));

		if chooses {
			choosing.insert(src);
		}
	}

	// Parents first.
	let mut multiplied = FxHashSet::default();

	for (&src, decision) in decisions.iter().rev() {
		let product = match decision {
			Decision::Leaf(_) | Decision::Complement(_) => continue,
			Decision::Boolean(op, ..) | Decision::IdentityOf(op, ..) => {
				matches!(op, Boolean::Intersection)
			}
			Decision::Diagonal(..)
			| Decision::DiagonalSync(..)
			| Decision::Sync(..)
			| Decision::CompositionChain(..)
			| Decision::Join(_) => true,
			_ => false,
		};

		let above = multiplied.contains(&src);
		let mut deps = decision.deps();
		// An intersection of a node with itself is that node.
		if matches!(decision, Decision::Boolean(..) | Decision::IdentityOf(..)) {
			deps.dedup();
		}

		for (index, &dep) in deps.iter().enumerate() {
			// The same node twice, as in a composition of a relation with itself, pairs its choices as well.
			let paired = product
				&& deps
					.iter()
					.enumerate()
					.any(|(other, src)| other != index && choosing.contains(src));
			if above || paired {
				multiplied.insert(dep);
			}
		}
	}

	multiplied
}

/// Whether `from` reaches each of `nodes[..=from]`, where children come before their parents.
pub(crate) fn reachable(nodes: &TiVec<ExecId, ExecNode<'_>>, from: ExecId) -> TiVec<ExecId, bool> {
	let mut reachable = TiVec::from(vec![false; from.index() + 1]);
	reachable[from] = true;
	for node in reachable.keys().rev() {
		if reachable[node] {
			for child in nodes[node].op.children() {
				reachable[child] = true;
			}
		}
	}

	reachable
}

#[cfg(test)]
mod tests {
	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};

	use super::{Choice, Cost, Exec, Op, associate_chain, build};
	use crate::ids::{ExecId, NodeId};
	use crate::plan::Annotations;
	use crate::{Annotation, Automaton, Error, Formula, Options, Order, Plan, Symbol, Tape, Term};

	/// The empty word.
	struct Epsilon;

	impl Automaton for Epsilon {
		type State = ();

		fn arity(&self) -> usize {
			1
		}

		fn initial_states(&self) -> impl IntoIterator<Item = ()> {
			[()]
		}

		fn is_final(&self, (): ()) -> bool {
			true
		}

		fn for_each_move(&self, (): (), _: impl FnMut(&[Symbol], ())) {}
	}

	/// The words 0 and 1, each from its own initial state.
	struct TwoStarts;

	impl Automaton for TwoStarts {
		type State = u8;

		fn arity(&self) -> usize {
			1
		}

		fn initial_states(&self) -> impl IntoIterator<Item = u8> {
			[0, 1]
		}

		fn is_final(&self, state: u8) -> bool {
			state == 2
		}

		fn for_each_move(&self, state: u8, mut visit: impl FnMut(&[Symbol], u8)) {
			if state < 2 {
				visit(&[Symbol::from(state)], 2);
			}
		}
	}

	const LEAVES: usize = 100;

	/// The branches that union nodes hold, and those that subset nodes hold.
	#[derive(Debug, Default, PartialEq, Eq)]
	struct Branches {
		unions: usize,
		subsets: usize,
	}

	/// The branches that the union nodes of the DAG of `root` hold, and those that its subset nodes hold.
	fn branches(formula: &Formula, root: Term) -> Branches {
		let root = formula.node(root).expect("a term of the formula");
		let exec = build(formula, root, &Annotations::default());
		let mut branches = Branches::default();

		for node in &exec.nodes {
			match &node.op {
				Op::Union(inner) => branches.unions += inner.len(),
				Op::Subset(inner) => branches.subsets += inner.len(),
				_ => {}
			}
		}

		branches
	}

	/// The branches of a chain of unions of `LEAVES` copies of `leaf`, each union under a projection that is
	/// dropped, and intersected with a union of two more copies when `multiplied`.
	fn chain_branches(leaf: &impl Automaton, multiplied: bool) -> Branches {
		let mut formula = Formula::new();
		let mut root = formula.leaf(leaf).expect("a unary leaf");

		for _ in 1..LEAVES {
			let leaf = formula.leaf(leaf).expect("a unary leaf");
			let union = formula.union(root, leaf).expect("unary operands");
			root = formula
				.project(union, &[0])
				.expect("tape 0 of a unary term");
		}

		if multiplied {
			let lhs = formula.leaf(leaf).expect("a unary leaf");
			let rhs = formula.leaf(leaf).expect("a unary leaf");
			let other = formula.union(lhs, rhs).expect("unary operands");
			root = formula.intersection(root, other).expect("unary operands");
		}

		branches(&formula, root)
	}

	fn tagged(unions: usize) -> Branches {
		Branches { unions, subsets: 0 }
	}

	fn subsets(subsets: usize) -> Branches {
		Branches { unions: 0, subsets }
	}

	#[test]
	fn a_chain_of_unions_through_dropped_projections_holds_each_branch_once() {
		assert_eq!(chain_branches(&TwoStarts, false), tagged(LEAVES));
		assert_eq!(chain_branches(&TwoStarts, true), tagged(LEAVES + 2));
		assert_eq!(chain_branches(&Epsilon, false), tagged(LEAVES));
		assert_eq!(chain_branches(&Epsilon, true), subsets(LEAVES + 2));
	}

	#[test]
	fn multiplied_subsets() -> Result<(), Error> {
		let mut formula = Formula::new();
		let leaves = (0..6)
			.map(|_| formula.leaf(&Epsilon))
			.collect::<Result<Vec<Term>, Error>>()?;

		let u = formula.union(leaves[0], leaves[1])?;
		let v = formula.union(leaves[2], leaves[3])?;

		let lone = formula.intersection(u, leaves[4])?;
		assert_eq!(branches(&formula, lone), tagged(2));

		// An intersection of a union with itself is that union.
		let itself = formula.intersection(u, u)?;
		assert_eq!(branches(&formula, itself), tagged(2));

		let paired = formula.intersection(lone, v)?;
		assert_eq!(branches(&formula, paired), subsets(4));

		// A complement takes one set of its child's states, so it chooses no branch.
		let prefixes = formula.prefixes(u)?;
		let complement = formula.complement(prefixes)?;
		let apart = formula.intersection(complement, v)?;
		assert_eq!(branches(&formula, apart), tagged(4));

		// A union in a branch of a multiplied union is multiplied as well.
		let branch = formula.union(lone, leaves[5])?;
		let nested = formula.intersection(branch, v)?;
		assert_eq!(branches(&formula, nested), subsets(6));

		// A composition of a relation with itself pairs its choices as well.
		let lhs = formula.leaf(&Relation { states: 1 })?;
		let rhs = formula.leaf(&Relation { states: 1 })?;
		let relation = formula.union(lhs, rhs)?;
		let twice = formula.compose(relation, relation)?;
		assert_eq!(branches(&formula, twice), subsets(2));

		Ok(())
	}

	struct Relation {
		states: u32,
	}

	impl Automaton for Relation {
		type State = u32;

		fn arity(&self) -> usize {
			2
		}

		fn initial_states(&self) -> impl IntoIterator<Item = u32> {
			[0]
		}

		fn is_final(&self, _: u32) -> bool {
			true
		}

		fn for_each_move(&self, _: u32, mut visit: impl FnMut(&[Symbol], u32)) {
			for target in 0..self.states {
				visit(&[Symbol::new(0), Symbol::new(0)], target);
			}
		}
	}

	fn composition(sizes: &[u32]) -> (Formula, crate::Term, crate::Term) {
		let mut formula = Formula::new();
		let mut root = formula
			.leaf(&Relation { states: sizes[0] })
			.expect("a sized relation");
		let mut inner = root;
		for (index, &states) in sizes[1..].iter().enumerate() {
			let next = formula
				.leaf(&Relation { states })
				.expect("a sized relation");
			root = formula.compose(root, next).expect("binary relations");
			if index == 0 {
				inner = root;
			}
		}

		(formula, root, inner)
	}

	/// A chain of `states` final states reading 0 on each of `arity` tapes.
	struct Chain {
		states: u32,
		arity: usize,
	}

	impl Automaton for Chain {
		type State = u32;

		fn arity(&self) -> usize {
			self.arity
		}

		fn initial_states(&self) -> impl IntoIterator<Item = u32> {
			[0]
		}

		fn is_final(&self, _: u32) -> bool {
			true
		}

		fn for_each_move(&self, state: u32, mut visit: impl FnMut(&[Symbol], u32)) {
			if state + 1 < self.states {
				visit(&vec![Symbol::new(0); self.arity], state + 1);
			}
		}
	}

	/// The natural join of `operands` in a left-deep tree, each with the tapes of the result it reads, its root, and
	/// the join of the first two.
	fn join(operands: &[(u32, &[usize])]) -> (Formula, NodeId, Term) {
		let mut formula = Formula::new();
		let mut leaf = |states: u32, arity: usize| {
			formula
				.leaf(&Chain { states, arity })
				.expect("a chain leaf")
		};

		let leaves: Vec<Term> = operands
			.iter()
			.map(|&(states, columns)| leaf(states, columns.len()))
			.collect();

		let mut root = leaves[0];
		let mut inner = None;
		let mut joined = operands[0].1.to_vec();

		for (&(_, columns), &next) in operands[1..].iter().zip(&leaves[1..]) {
			let synchronized: Vec<(usize, usize)> = joined
				.iter()
				.enumerate()
				.filter_map(|(i, column)| columns.iter().position(|c| c == column).map(|j| (i, j)))
				.collect();

			let mut layout: Vec<Tape> = (0..joined.len()).map(Tape::Lhs).collect();

			for (j, column) in columns.iter().enumerate() {
				if !joined.contains(column) {
					layout.push(Tape::Rhs(j));
					joined.push(*column);
				}
			}

			root = formula
				.sync_product(root, next, &synchronized, &layout)
				.expect("a natural join");

			inner.get_or_insert(root);
		}

		let node = formula.node(root).expect("a product term");
		let inner = inner.expect("at least two operands");

		(formula, node, inner)
	}

	/// Whether `exec` has a sync product of a leaf of `a` states and one of `b` states.
	fn is_joined(exec: &Exec<'_>, a: usize, b: usize) -> bool {
		let states = |id: ExecId| match &exec.nodes[id].op {
			Op::Leaf(leaf) => Some(leaf.num_states()),
			_ => None,
		};

		exec.nodes.iter().any(|node| {
			let Op::Sync(lhs, rhs, _) = &node.op else {
				return false;
			};

			let leaves = [states(*lhs), states(*rhs)];

			leaves == [Some(a), Some(b)] || leaves == [Some(b), Some(a)]
		})
	}

	#[test]
	fn cartesian_last() {
		let (formula, root, _) = join(&[(1, &[0]), (2, &[1]), (4, &[0, 2, 3])]);
		let exec = build(&formula, root, &Annotations::default());

		let Op::Sync(a, b, spec) = &exec.nodes[exec.root].op else {
			panic!("a product root")
		};

		let children = [a, b].map(|&child| &exec.nodes[child].op);

		assert!(spec.pairs.is_empty());
		assert!(
			children
				.iter()
				.any(|op| matches!(op, Op::Sync(_, _, inner) if !inner.pairs.is_empty()))
		);
	}

	#[test]
	fn fewest_tapes_first() {
		let (formula, root, _) = join(&[(2, &[0, 1, 2]), (64, &[0, 1]), (64, &[0])]);
		let exec = build(&formula, root, &Annotations::default());

		assert!(is_joined(&exec, 64, 64));
	}

	#[test]
	fn more_shared_tapes_first() {
		let (formula, root, _) = join(&[(64, &[0, 1, 2]), (2, &[0]), (16, &[1, 2])]);
		let exec = build(&formula, root, &Annotations::default());

		assert!(is_joined(&exec, 64, 16));
	}

	#[test]
	fn fixed_order_and_explicit_joins_are_join_boundaries() {
		let (formula, root, inner) = join(&[(64, &[0, 1, 2]), (2, &[0]), (16, &[1, 2])]);
		let options = Options::new()
			.plan(Plan::new().annotate(inner, Annotation::lazy().order(Order::AsWritten)));

		let annotations = Annotations::new(&formula, &options).expect("an order annotation");
		let exec = build(&formula, root, &annotations);

		assert!(is_joined(&exec, 64, 2));
		assert!(!is_joined(&exec, 64, 16));

		let annotations =
			Annotations::new(&formula, &Options::new().explicit(inner)).expect("an eager node");
		let exec = build(&formula, root, &annotations);

		assert!(
			exec.nodes
				.iter()
				.any(|node| matches!(node.op, Op::Explicit { .. }))
		);
		assert!(!is_joined(&exec, 64, 16));
	}

	#[test]
	fn composition_association_keeps_the_cheapest_inner_product() {
		for (sizes, inner_right) in [([256, 16, 1], true), ([1, 16, 256], false)] {
			let (formula, root, _) = composition(&sizes);
			let root = formula.node(root).expect("a composition term");
			let exec = build(&formula, root, &Annotations::default());
			let Op::Sync(left, right, _) = &exec.nodes[exec.root].op else {
				panic!("a composition root")
			};

			let inner = if inner_right { right } else { left };
			let outer = if inner_right { left } else { right };
			assert!(matches!(exec.nodes[*outer].op, Op::Leaf(_)), "{sizes:?}");
			assert!(matches!(exec.nodes[*inner].op, Op::Sync(..)), "{sizes:?}");
		}
	}

	/// The sum of the sizes below the root, for every way to compose a chain of relations of `sizes` states.
	fn associations(sizes: &[u32]) -> Vec<u128> {
		if sizes.len() == 1 {
			return vec![0];
		}

		let bound = |part: &[u32]| {
			if part.len() > 1 {
				part.iter().copied().map(u128::from).product()
			} else {
				0
			}
		};
		let mut sums = Vec::new();

		for split in 1..sizes.len() {
			let (left, right) = sizes.split_at(split);

			for below_left in associations(left) {
				for below_right in associations(right) {
					sums.push(below_left + below_right + bound(left) + bound(right));
				}
			}
		}

		sums
	}

	/// The sum of the sizes below the root of the composition that `best` chooses for `sizes`.
	fn chosen(best: &[Vec<Choice>], sizes: &[u32]) -> u128 {
		let bound = |start: usize, end: usize| {
			sizes[start..=end]
				.iter()
				.copied()
				.map(u128::from)
				.product::<u128>()
		};
		let mut sum = 0;
		let mut parts = vec![(0, sizes.len() - 1)];

		while let Some((start, end)) = parts.pop() {
			let split = best[start][end].split;

			for (start, end) in [(start, split - 1), (split, end)] {
				if start < end {
					sum += bound(start, end);
					parts.push((start, end));
				}
			}
		}

		sum
	}

	#[test]
	fn cheapest_chain() {
		let mut rng = StdRng::seed_from_u64(0);

		for _ in 0..500 {
			let sizes: Vec<u32> = (0..rng.random_range(3..=8))
				.map(|_| rng.random_range(1..=16))
				.collect();

			let costs: Vec<Cost> = sizes
				.iter()
				.map(|&size| Cost {
					depth: 0,
					log_states: f64::from(size).log2(),
				})
				.collect();

			let cheapest = associations(&sizes).into_iter().min();
			assert_eq!(
				Some(chosen(&associate_chain(&costs), &sizes)),
				cheapest,
				"{sizes:?}"
			);
		}
	}

	#[test]
	fn fixed_order_and_explicit_compositions_are_association_boundaries() {
		let (formula, root, inner) = composition(&[256, 16, 1]);
		let options = Options::new()
			.plan(Plan::new().annotate(inner, Annotation::lazy().order(Order::AsWritten)));
		let annotations = Annotations::new(&formula, &options).expect("an order annotation");
		let root = formula.node(root).expect("a composition term");
		let exec = build(&formula, root, &annotations);
		let Op::Sync(left, _, _) = &exec.nodes[exec.root].op else {
			panic!("a composition root")
		};
		assert!(matches!(exec.nodes[*left].op, Op::Sync(..)));

		let annotations =
			Annotations::new(&formula, &Options::new().explicit(inner)).expect("an eager node");
		let exec = build(&formula, root, &annotations);
		let Op::Sync(left, _, _) = &exec.nodes[exec.root].op else {
			panic!("a composition root")
		};
		assert!(matches!(exec.nodes[*left].op, Op::Explicit { .. }));
	}

	#[test]
	fn only_composition_roots_are_reassociated() {
		let (mut formula, _, inner) = composition(&[256, 16, 1]);
		let last = formula
			.leaf(&Relation { states: 1 })
			.expect("a sized relation");
		let root = formula
			.compose_on(inner, last, &[])
			.expect("a product without synchronization");
		let root = formula.node(root).expect("a product term");
		let exec = build(&formula, root, &Annotations::default());
		let Op::Sync(left, _, _) = &exec.nodes[exec.root].op else {
			panic!("a product root")
		};
		assert!(matches!(exec.nodes[*left].op, Op::Sync(..)));
	}
}
