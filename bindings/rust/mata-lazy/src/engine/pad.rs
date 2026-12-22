//! Pad closures: the words of the child that reach a final state when padding steps follow.
//!
//! A macrostate of a pad closure is a [`Tagged`] state of the child. Its branch
//! is 0 for a [`Step`](Pad::Step) pad. For a [`Last`](Pad::Last) pad it is 1 if
//! the macrostate accepts and 0 if not, as its successors do not depend on the
//! last step. A target accepts if the child's accepts, or if a final state is
//! reachable from it on the padding step alone. The steps are interned in
//! [`PadSteps`], so this is computed once per state and step.

use indexmap::IndexSet;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::Engine;
use super::budget::Limit;
use super::post::{Post, TapeLabel, Target, for_each_concrete};
use super::store::Tagged;
use crate::Symbol;
use crate::formula::Pad;
use crate::ids::{ExecId, StateId};

/// The last steps that the macrostates of a [`Pad::Last`] closure remember, and what padding reaches.
#[derive(Debug, Default)]
pub(crate) struct PadSteps {
	steps: IndexSet<Box<[Symbol]>, FxBuildHasher>,
	/// Whether a final state of the child is reachable from a state on the padding step of a branch.
	reaches: FxHashMap<(StateId, u32), bool>,
}

/// Whether a symbolic move label includes a tape reading `step`.
fn reads(tuple: &[TapeLabel], step: &[Symbol]) -> bool {
	tuple
		.iter()
		.zip(step)
		.all(|(read, &padded)| match (read, padded) {
			(TapeLabel::Simple(Symbol::EPSILON), Symbol::ANY)
			| (TapeLabel::Simple(Symbol::ANY) | TapeLabel::Set(_), Symbol::EPSILON) => false,
			(_, Symbol::ANY) => true,
			(TapeLabel::Simple(read), padded) => *read == padded || *read == Symbol::ANY,
			(TapeLabel::Set(symbols), padded) => symbols.binary_search(&padded).is_ok(),
		})
}

impl Engine<'_> {
	/// The padding step of `branch` of the pad closure `node`, if it has one.
	fn pad_step(&self, node: ExecId, pad: &Pad, branch: u32) -> Option<Box<[Symbol]>> {
		match pad {
			Pad::Step(step) => Some(step.clone()),
			Pad::Last => {
				let index = usize::try_from(branch.checked_sub(1)?).expect("a u32 fits in usize");

				Some(self.pad_steps[node].steps[index].clone())
			}
		}
	}

	/// Whether a final state of `child` is reachable from `state` in one or more
	/// padding steps of `branch`, and false if `branch` has no padding step.
	fn pad_reaches(
		&mut self,
		node: ExecId,
		child: ExecId,
		pad: &Pad,
		branch: u32,
		state: StateId,
	) -> Result<bool, Limit> {
		if let Some(&known) = self.pad_steps[node].reaches.get(&(state, branch)) {
			return Ok(known);
		}

		let Some(step) = self.pad_step(node, pad, branch) else {
			return Ok(false);
		};

		let mut seen = FxHashSet::default();
		seen.insert(state);
		let mut stack = vec![state];
		while let Some(from) = stack.pop() {
			let post = self.post(child, from)?;
			let mut moves = post.moves();

			while let Some((tuple, target)) = moves.next_move() {
				// A long walk runs inside one post or initial macrostate, past any limit checked around it.
				self.budget.step(0);
				self.stopped()?;

				if !reads(tuple, &step) {
					continue;
				}

				if target.accepting {
					self.pad_steps[node].reaches.insert((state, branch), true);

					return Ok(true);
				}

				if !seen.insert(target.state) {
					continue;
				}

				// A state known not to reach a final one has nothing to explore.
				if self.pad_steps[node].reaches.get(&(target.state, branch)) != Some(&false) {
					stack.push(target.state);
				}
			}
		}

		// Nothing reachable from the states seen accepts on the step either.
		let reaches = &mut self.pad_steps[node].reaches;
		reaches.extend(seen.into_iter().map(|seen| ((seen, branch), false)));

		Ok(false)
	}

	/// The macrostate of `node` for the child's `target` in `branch`.
	pub(super) fn pad_target(
		&mut self,
		node: ExecId,
		child: ExecId,
		pad: &Pad,
		branch: u32,
		target: Target,
	) -> Result<Target, Limit> {
		let accepting = if target.accepting {
			true
		} else {
			self.pad_reaches(node, child, pad, branch, target.state)?
		};

		// The successors of a last-step macrostate do not depend on its step, so
		// only whether it accepts tags it.
		let tag = match pad {
			Pad::Step(_) => branch,
			Pad::Last => u32::from(accepting),
		};

		let state = self.stores[node].intern_tagged(Tagged {
			branch: tag,
			state: target.state,
		});

		Ok(Target { state, accepting })
	}

	pub(super) fn pad_closure_post(
		&mut self,
		node: ExecId,
		child: ExecId,
		pad: &Pad,
		state: StateId,
	) -> Result<Post, Limit> {
		let Tagged { branch, state } = self.stores[node].tagged(state);
		let child_post = self.post(child, state)?;
		let arity = self.exec.nodes[node].arity;
		let start = self.stores[node].len();

		let post = match pad {
			Pad::Step(_) => {
				child_post.retargeted(|target| self.pad_target(node, child, pad, branch, target))?
			}
			Pad::Last => {
				let mut post = Post::with_capacity(arity, child_post.len());
				// Last-step reachability branches on exact steps, so symbolic dimensions expand incrementally.
				let universes: Vec<_> = (0..arity)
					.map(|tape| self.alphabets.universe(node, tape).clone())
					.collect();

				let mut moves = child_post.moves();

				while let Some((tuple, target)) = moves.next_move() {
					for_each_concrete(&universes, tuple, |step| {
						self.budget.step(self.stores[node].len() - start);
						self.stopped()?;
						let steps = &mut self.pad_steps[node].steps;
						let index = steps
							.get_index_of(step)
							.unwrap_or_else(|| steps.insert_full(step.into()).0);

						let branch = u32::try_from(index + 1).expect("fewer than 2^32 steps");
						post.push(step, self.pad_target(node, child, pad, branch, target)?);

						Ok(())
					})?;
				}

				post.dedup();

				post
			}
		};

		self.budget.add(self.stores[node].len() - start);

		Ok(post)
	}
}
