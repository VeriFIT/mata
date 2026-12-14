//! The subset construction over several branches, each state tagged with its branch.
//!
//! A macrostate is the set of tagged states that a word reaches, minimized per branch, so one word reaches one
//! macrostate. The post splits the tapes into regions as a complement does, and padding is a part of its own on every
//! tape where a move reads it. A step that pads every tape is a step like any other.
//!
//! The root of `acceptance_combinations` is a subset construction, and so is a union of live-deterministic branches
//! in a formula. Below the root, a region that no move covers reaches no set.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::mem;
use std::ops::Range;
use std::rc::Rc;

use bit_set::BitSet;
use rustc_hash::FxHashMap;

use super::budget::Limit;
use super::cube::{Cube, bits};
use super::exec::Op;
use super::post::{Post, TapeLabel, Target};
use super::store::Tagged;
use super::{Engine, deep};
use crate::Symbol;
use crate::ids::{ExecId, StateId};

/// A move of a member of a set, with the member's branch.
#[derive(Clone, Copy)]
struct BranchMove<'a> {
	branch: u32,
	tuple: &'a [TapeLabel],
	target: Target,
}

/// A move of a member of a binary set as a cube, with the member's branch.
#[derive(Clone, Copy, Debug)]
pub(super) struct BranchCube {
	branch: u32,
	cube: Cube,
	target: Target,
}

impl Engine<'_> {
	pub(super) fn subset_post(
		&mut self,
		node: ExecId,
		branches: &[ExecId],
		state: StateId,
	) -> Result<Post, Limit> {
		let arity = self.exec.nodes[node].arity;
		let members = self.stores[node].subset(state).to_vec();
		let posts = members
			.iter()
			.map(|member| {
				Ok((
					member.branch,
					self.post(branches[member.branch as usize], member.state)?,
				))
			})
			.collect::<Result<Vec<(u32, Rc<Post>)>, Limit>>()?;

		if let Some(post) = self.cube_subset(node, branches, &posts)? {
			return Ok(post);
		}

		let labelled: Vec<(u32, Cow<'_, Post>)> = posts
			.iter()
			.map(|(branch, post)| (*branch, post.labelled()))
			.collect();

		let moves = labelled.iter().flat_map(|(branch, post)| {
			post.iter()
				.map(move |(tuple, target)| (*branch, tuple, target))
		});

		// On one tape, the moves of a branch to the same state merge, so that they split no region.
		let merged;

		let active: Vec<BranchMove<'_>> = if arity == 1 {
			merged = merge(moves);
			merged
				.iter()
				.map(|(branch, tuple, target)| BranchMove {
					branch: *branch,
					tuple,
					target: *target,
				})
				.collect()
		} else {
			moves
				.map(|(branch, tuple, target)| BranchMove {
					branch,
					tuple,
					target,
				})
				.collect()
		};

		let mut region = vec![TapeLabel::Simple(Symbol::EPSILON); arity];
		let mut post = Post::new(arity);
		let start = self.stores[node].len();
		self.subset_region(node, &mut region, &active, 0, start, &mut post)?;
		self.budget.add(self.stores[node].len() - start);

		Ok(post)
	}

	/// Splits the tapes from `tape` on into parts that each active move covers or misses, and adds a move per region.
	fn subset_region(
		&mut self,
		node: ExecId,
		region: &mut [TapeLabel],
		active: &[BranchMove<'_>],
		tape: usize,
		start: usize,
		post: &mut Post,
	) -> Result<(), Limit> {
		self.budget.step(self.stores[node].len() - start);
		if self.budget.passed() {
			return Ok(());
		}

		// The empty set accepts nothing, and only the root of `acceptance_combinations` reports the words to it.
		if active.is_empty() && node != self.exec.root {
			return Ok(());
		}

		if tape == region.len() {
			let members = active
				.iter()
				.map(|active_move| (active_move.branch, active_move.target))
				.collect();
			let target = self.subset_target(node, members);
			post.push_labels(region, target);

			return Ok(());
		}

		let universe = Rc::clone(self.alphabets.universe(node, tape));
		let mut parts: Vec<Rc<[Symbol]>> = Vec::new();
		if !universe.is_empty() {
			parts.push(universe);
		}

		for active_move in active {
			let mut next = Vec::with_capacity(parts.len() + 1);

			for part in parts {
				match active_move.tuple[tape].split(&part) {
					Some(split) => next.extend([split.covered, split.uncovered]),
					None => next.push(part),
				}
			}

			parts = next;
		}

		let mut labels: Vec<TapeLabel> = parts.into_iter().map(TapeLabel::Set).collect();
		let padding = TapeLabel::Simple(Symbol::EPSILON);

		// A padded word that reaches no state never counts, so padding is a part only where a move reads it.
		if active
			.iter()
			.any(|active_move| active_move.tuple[tape].intersects(&padding))
		{
			labels.push(padding);
		}

		for label in labels {
			let next: Vec<BranchMove<'_>> = active
				.iter()
				.filter(|active_move| active_move.tuple[tape].intersects(&label))
				.copied()
				.collect();
			region[tape] = label;
			deep(|| self.subset_region(node, region, &next, tape + 1, start, post))?;
			if self.budget.passed() {
				break;
			}
		}

		Ok(())
	}

	/// The subset post by splitting cubes, where the node is binary and below the root, and the moves of its members are
	/// cubes. The root of `acceptance_combinations` reports the words that reach no member, which this skips.
	fn cube_subset(
		&mut self,
		node: ExecId,
		branches: &[ExecId],
		posts: &[(u32, Rc<Post>)],
	) -> Result<Option<Post>, Limit> {
		let Some(binary) = &self.binary[node] else {
			return Ok(None);
		};

		if node == self.exec.root {
			return Ok(None);
		}

		// Taken out while the region splits, as the split borrows the engine.
		let mut stack = mem::take(&mut self.join_buffers.branch_cubes);
		stack.clear();

		for (branch, post) in posts {
			let Some(cubes) = self.binary[branches[*branch as usize]]
				.as_ref()
				.and_then(|tapes| post.encoded(tapes))
			else {
				self.join_buffers.branch_cubes = stack;
				return Ok(None);
			};

			let moves = cubes.iter().zip(post.targets());
			stack.extend(moves.map(|(&cube, target)| BranchCube {
				branch: *branch,
				cube,
				target,
			}));
		}

		let binary = binary.clone();
		let start = self.stores[node].len();
		let mut moves = Vec::new();
		let members = 0..stack.len();
		let split = self.subset_cubes(
			node,
			Cube::default(),
			members,
			&mut stack,
			start,
			&mut moves,
		);
		self.join_buffers.branch_cubes = stack;
		split?;
		self.budget.add(self.stores[node].len() - start);

		let post = Post::coalesced(binary, &mut moves, &mut self.join_buffers.cube_group);

		Ok(Some(post))
	}

	/// Splits `region` on the tape that the most active moves fix and it does not, and adds a move per part that no
	/// active move splits. The active moves are `stack[active]`, and each part pushes its own above them.
	fn subset_cubes(
		&mut self,
		node: ExecId,
		region: Cube,
		active: Range<usize>,
		stack: &mut Vec<BranchCube>,
		start: usize,
		moves: &mut Vec<(Cube, Target)>,
	) -> Result<(), Limit> {
		self.budget.step(self.stores[node].len() - start);
		// The empty set accepts nothing.
		if self.budget.passed() || active.is_empty() {
			return Ok(());
		}

		let cubes = &stack[active.clone()];
		let fixed = cubes
			.iter()
			.fold(0, |fixed, branch_cube| fixed | branch_cube.cube.fixed());

		let fixing = |bit: u64| {
			cubes
				.iter()
				.filter(|branch_cube| branch_cube.cube.fixed() & bit != 0)
				.count()
		};
		let Some(bit) = bits(fixed & !region.fixed()).min_by_key(|&bit| Reverse(fixing(bit)))
		else {
			let members = cubes
				.iter()
				.map(|branch_cube| (branch_cube.branch, branch_cube.target))
				.collect();

			let target = self.subset_target(node, members);
			moves.push((region, target));

			return Ok(());
		};

		for part in region.halves(bit) {
			let next = stack.len();

			for index in active.clone() {
				if stack[index].cube.intersects(part) {
					stack.push(stack[index]);
				}
			}

			deep(|| self.subset_cubes(node, part, next..stack.len(), stack, start, moves))?;
			stack.truncate(next);
			if self.budget.passed() {
				break;
			}
		}

		Ok(())
	}

	/// The set of `members`, minimized per branch, and whether a member accepts.
	pub(super) fn subset_target(
		&mut self,
		node: ExecId,
		mut members: Vec<(u32, Target)>,
	) -> Target {
		let Op::Subset(branches) = self.exec.nodes[node].op.clone() else {
			unreachable!("only a subset builds sets of tagged states")
		};

		members.sort_unstable_by_key(|&(branch, member)| (branch, member.state));
		let mut accepting = BitSet::new();
		let mut tagged = Vec::with_capacity(members.len());

		for group in members.chunk_by(|lhs, rhs| lhs.0 == rhs.0) {
			let branch = group[0].0;
			if group.iter().any(|(_, member)| member.accepting) {
				accepting.insert(branch as usize);
			}

			// Within the branch only, as a state below one of another branch still decides its own branch.
			let mut states: Vec<StateId> = group.iter().map(|(_, member)| member.state).collect();
			self.subsumption.minimize(
				&self.exec,
				&self.stores,
				branches[branch as usize],
				&mut states,
			);
			tagged.extend(states.into_iter().map(|state| Tagged { branch, state }));
		}

		let accepts = !accepting.is_empty();
		let state = self.stores[node].intern_subset(&tagged, accepting);

		Target {
			state,
			accepting: accepts,
		}
	}
}

/// The moves of one tape, those of a branch to the same state as one, apart from padding.
fn merge<'p>(
	moves: impl Iterator<Item = (u32, &'p [TapeLabel], Target)>,
) -> Vec<(u32, [TapeLabel; 1], Target)> {
	let mut merged: Vec<(u32, [TapeLabel; 1], Target)> = Vec::new();
	// The symbols of each, `None` once one reads the wildcard.
	let mut letters: FxHashMap<Tagged, (Option<Vec<Symbol>>, bool)> = FxHashMap::default();

	for (branch, tuple, target) in moves {
		if tuple[0] == TapeLabel::Simple(Symbol::EPSILON) {
			merged.push((branch, [tuple[0].clone()], target));

			continue;
		}

		let (symbols, _) = letters
			.entry(Tagged {
				branch,
				state: target.state,
			})
			.or_insert((Some(Vec::new()), target.accepting));

		match (&tuple[0], symbols.as_mut()) {
			(_, None) | (TapeLabel::Simple(Symbol::ANY), _) => *symbols = None,
			(TapeLabel::Simple(symbol), Some(symbols)) => symbols.push(*symbol),
			(TapeLabel::Set(set), Some(symbols)) => symbols.extend_from_slice(set),
		}
	}

	merged.extend(letters.into_iter().map(|(member, (symbols, accepting))| {
		let label = symbols.map_or(TapeLabel::Simple(Symbol::ANY), |mut symbols| {
			symbols.sort_unstable();
			symbols.dedup();

			TapeLabel::Set(symbols.into())
		});
		let target = Target {
			state: member.state,
			accepting,
		};

		(member.branch, [label], target)
	}));

	merged
}
