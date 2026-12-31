//! Dead pairs of products. A dead end is a macrostate without moves. A product steps its operands together, so a pair
//! is a dead end once either of its states is, and a dead end that does not accept is dead. The leaves tell which
//! states are dead ends. Products pass that up through their pairs, and the nodes that share their child's states
//! pass it up as they are.
//!
//! A product marks whether each of its pairs is a dead end the first time the pair is asked about, so the marks of
//! its pairs are filled once and in the order of their numbers.

use bit_vec::BitVec;
use typed_index_collections::TiVec;

use super::deep;
use super::exec::{Exec, Op};
use super::post::Post;
use super::store::Store;
use crate::ids::{ExecId, Id, StateId};

/// Which macrostates are dead ends, without moves.
#[derive(Debug)]
pub(crate) struct DeadEnds {
	/// Per node, whether a macrostate may be a dead end, as a leaf below has one.
	nodes: TiVec<ExecId, bool>,
	/// Per product, whether each of its first pairs is a dead end.
	pairs: TiVec<ExecId, BitVec>,
}

impl DeadEnds {
	pub(crate) fn new(exec: &Exec<'_>) -> Self {
		let mut nodes: TiVec<ExecId, bool> = TiVec::with_capacity(exec.nodes.len());

		for node in &exec.nodes {
			let may_end = match &node.op {
				Op::Leaf(leaf) => leaf.has_dead_end,
				&(Op::Intersection(lhs, rhs) | Op::Sync(lhs, rhs, _) | Op::Diagonal(lhs, rhs)) => {
					nodes[lhs] || nodes[rhs]
				}
				&(Op::Identity(child) | Op::Project(child, _) | Op::Transparent(child)) => {
					nodes[child]
				}
				_ => false,
			};

			nodes.push(may_end);
		}

		let pairs = exec.nodes.iter().map(|_| BitVec::new()).collect();

		DeadEnds { nodes, pairs }
	}

	/// Sets `marks` to whether the target of each move of `post`, a post of `node`, is a dead end, or empties it if
	/// none is.
	pub(crate) fn mark_targets(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		post: &Post,
		marks: &mut Vec<bool>,
	) {
		marks.clear();
		if !self.nodes[node] {
			return;
		}

		marks.extend(
			(0..post.len())
				.map(|index| self.is_dead_end(exec, stores, node, post.target(index).state)),
		);

		if !marks.contains(&true) {
			marks.clear();
		}
	}

	fn is_dead_end(
		&mut self,
		exec: &Exec<'_>,
		stores: &TiVec<ExecId, Store>,
		node: ExecId,
		state: StateId,
	) -> bool {
		if !self.nodes[node] {
			return false;
		}

		match &exec.nodes[node].op {
			Op::Leaf(leaf) => leaf.moves(state).len() == 0,
			&(Op::Intersection(lhs, rhs) | Op::Sync(lhs, rhs, _) | Op::Diagonal(lhs, rhs)) => {
				while self.pairs[node].len() <= state.index() {
					let pair = stores[node].pair(StateId::new(self.pairs[node].len()));
					let dead_end = deep(|| {
						self.is_dead_end(exec, stores, lhs, pair.lhs)
							|| self.is_dead_end(exec, stores, rhs, pair.rhs)
					});
					self.pairs[node].push(dead_end);
				}

				self.pairs[node][state.index()]
			}
			&(Op::Identity(child) | Op::Project(child, _) | Op::Transparent(child)) => {
				deep(|| self.is_dead_end(exec, stores, child, state))
			}
			_ => false,
		}
	}
}

/// Per move of the posts of a product's operands, whether its target is a dead end; empty for an operand without
/// such targets.
#[derive(Debug, Default)]
pub(crate) struct DeadEndTargets {
	pub(crate) left: Vec<bool>,
	pub(crate) right: Vec<bool>,
}

impl DeadEndTargets {
	/// The marks if some target is a dead end, so that a join checks its pairs only then.
	pub(crate) fn marked(&self) -> Option<&Self> {
		(!self.left.is_empty() || !self.right.is_empty()).then_some(self)
	}

	/// Whether the pair of the targets of the moves `left` and `right` is dead, as it does not accept and one of the
	/// targets has no moves, so the pair has none either.
	#[inline]
	pub(crate) fn is_dead(&self, left: usize, right: usize, accepting: bool) -> bool {
		!accepting && (self.left.get(left) == Some(&true) || self.right.get(right) == Some(&true))
	}
}
