//! The shortlex-least witness, searched breadth first a level at a time.
//!
//! Macrostates that one word reaches form a group, whose moves are sorted together by their least tuples, so the
//! first accepting move gives the least word. A member of the antichain is found before the macrostates it prunes,
//! so its word is not greater, and a member dropped later is still expanded.

use std::cmp::Ordering;

use rustc_hash::FxHashMap;

use super::budget::Limit;
use super::post::Target;
use super::{Engine, Reached, Search, Step, Work};
use crate::ids::StateId;
use crate::{Error, Symbol, Witness};

#[derive(Debug)]
pub(crate) struct SymbolOrder {
	positions: FxHashMap<Symbol, u32>,
}

impl SymbolOrder {
	pub(crate) fn new(symbols: &[Symbol]) -> Result<SymbolOrder, Error> {
		if let Some(&symbol) = symbols.iter().find(|symbol| !symbol.is_concrete()) {
			return Err(Error::ReservedSymbol { symbol });
		}

		let mut positions = FxHashMap::default();

		for &symbol in symbols {
			let next = u32::try_from(positions.len())
				.expect("fewer concrete symbols than values of a `u32`");
			positions.entry(symbol).or_insert(next);
		}

		Ok(SymbolOrder { positions })
	}

	pub(super) fn key(&self, symbol: Symbol) -> (u8, u32) {
		if symbol == Symbol::EPSILON {
			(0, 0)
		} else if let Some(&position) = self.positions.get(&symbol) {
			(1, position)
		} else {
			(2, symbol.value())
		}
	}

	pub(super) fn compare(&self, lhs: &[Symbol], rhs: &[Symbol]) -> Ordering {
		lhs.iter()
			.map(|&symbol| self.key(symbol))
			.cmp(rhs.iter().map(|&symbol| self.key(symbol)))
	}
}

/// A move of a group, with the least tuple of its label.
struct Move {
	tuple: Vec<Symbol>,
	parent: StateId,
	target: Target,
}

impl<'f> Engine<'f> {
	/// Expands the initial macrostates in the work a level at a time, until a move accepts.
	pub(super) fn expand_shortlex(
		&mut self,
		search: &mut Search<'f>,
		order: &SymbolOrder,
	) -> Result<Option<Witness>, Limit> {
		let root = self.exec.root;
		let wildcards: Vec<Option<Symbol>> = (0..self.exec.nodes[root].arity)
			.map(|tape| {
				self.alphabets
					.universe(root, tape)
					.iter()
					.copied()
					.min_by_key(|&symbol| order.key(symbol))
			})
			.collect();

		let Work::Stack(stack) = &mut search.work else {
			unreachable!("a shortlex search takes its initial macrostates as listed")
		};
		let initial: Vec<StateId> = stack.drain(..).map(|(state, _)| state).collect();
		// An empty group would count as left unexpanded at a bound of 0.
		let mut groups: Vec<Vec<StateId>> = if initial.is_empty() {
			Vec::new()
		} else {
			vec![initial]
		};
		let mut moves: Vec<Move> = Vec::new();
		let mut depth = 0;

		while !groups.is_empty() {
			if self
				.max_length
				.is_some_and(|max_length| depth >= max_length)
			{
				search.bounded = true;

				return Ok(None);
			}

			let mut next: Vec<Vec<StateId>> = Vec::new();

			for group in &groups {
				moves.clear();

				for &state in group {
					self.budget.step(0);
					self.stopped()?;

					let post = self.post(root, state)?;
					self.stats.explored += 1;
					let mut post_moves = post.moves();

					while let Some((labels, target)) = post_moves.next_move() {
						let tuple = labels
							.iter()
							.zip(&wildcards)
							.map(|(label, &wildcard)| {
								label
									.least(wildcard, |symbol| order.key(symbol))
									.unwrap_or(Symbol::ANY)
							})
							.collect();

						moves.push(Move {
							tuple,
							parent: state,
							target,
						});
					}
				}

				moves.sort_by(|lhs, rhs| order.compare(&lhs.tuple, &rhs.tuple));

				if let Some(accepting) = moves.iter().find(|candidate| candidate.target.accepting) {
					return Ok(Some(self.witness(
						&search.reached,
						&search.tuples,
						accepting.parent,
						&accepting.tuple,
					)));
				}

				// Targets that one tuple reaches from the group share a word, so they form one group.
				let mut previous: Option<&[Symbol]> = None;
				for candidate in &moves {
					if search.reached.contains_key(&candidate.target.state) {
						continue;
					}

					search.reached.insert(
						candidate.target.state,
						Reached {
							step: Some(Step {
								parent: candidate.parent,
								offset: search.tuples.len(),
							}),
							depth: depth + 1,
						},
					);
					search.tuples.extend_from_slice(&candidate.tuple);
					if !self.admit(search, candidate.target.state, depth + 1) {
						continue;
					}

					if previous != Some(candidate.tuple.as_slice()) {
						next.push(Vec::new());
						previous = Some(&candidate.tuple);
					}

					next.last_mut()
						.expect("a group was started for this tuple")
						.push(candidate.target.state);
					self.stopped()?;
				}
			}

			groups = next;
			depth += 1;
		}

		Ok(None)
	}
}
