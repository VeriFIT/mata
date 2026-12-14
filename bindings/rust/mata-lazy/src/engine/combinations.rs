//! The acceptance combinations of several terms.
//!
//! The terms are the branches of one subset construction, whose macrostate tells which branches accept a word. The
//! search goes breadth first through its regions in the order of their least tuples, so it meets every combination
//! first by its least word. A domain is one more branch, and a word ends once no state of it is left. Without one,
//! the search also tracks whether a word read padding, as such a word counts only when a term accepts it.

use std::collections::VecDeque;

use bit_set::BitSet;
use rustc_hash::{FxHashMap, FxHashSet};

use super::Engine;
use super::budget::Limit;
use super::shortlex::SymbolOrder;
use crate::combinations::AcceptanceCombination;
use crate::ids::StateId;
use crate::{Error, Formula, Options, Symbol, Term, Witness};

/// A macrostate of the root, and whether the word to it read padding.
type Position = (StateId, bool);

/// The position a step leaves and the tuple it reads.
type Step = (Position, Box<[Symbol]>);

#[derive(Debug)]
pub(crate) struct CombinationSearch<'f> {
	engine: Engine<'f>,
	/// The branch of each term.
	branch_of: Vec<usize>,
	domain: Option<usize>,
	order: SymbolOrder,
	/// The step that first reached each position, `None` for the initial one.
	reached: FxHashMap<Position, Option<Step>>,
	/// The positions to expand, with the steps to each.
	queue: VecDeque<(Position, usize)>,
	seen: FxHashSet<BitSet>,
	ready: VecDeque<AcceptanceCombination>,
	started: bool,
}

impl<'f> CombinationSearch<'f> {
	pub(crate) fn new(
		formula: &'f Formula,
		terms: &[Term],
		domain: Option<Term>,
		options: &Options,
	) -> Result<CombinationSearch<'f>, Error> {
		let roots = terms
			.iter()
			.chain(&domain)
			.map(|&term| formula.node(term))
			.collect::<Result<Vec<_>, Error>>()?;
		let arity = roots.first().map_or(0, |&node| formula.arities[node]);

		if let Some(&found) = roots
			.iter()
			.map(|&node| &formula.arities[node])
			.find(|&&found| found != arity)
		{
			return Err(Error::Arity {
				operation: "acceptance_combinations",
				expected: arity,
				found,
			});
		}

		let (engine, mut branch_of) = Engine::subset(formula, &roots, arity, options)?;
		let domain = domain.and_then(|_| branch_of.pop());

		Ok(CombinationSearch {
			engine,
			branch_of,
			domain,
			order: SymbolOrder::new(options.shortlex.as_deref().unwrap_or_default())?,
			reached: FxHashMap::default(),
			queue: VecDeque::new(),
			seen: FxHashSet::default(),
			ready: VecDeque::new(),
			started: false,
		})
	}

	pub(crate) fn next_combination(&mut self) -> Result<Option<AcceptanceCombination>, Error> {
		loop {
			if let Some(combination) = self.ready.pop_front() {
				return Ok(Some(combination));
			}

			if !self.started {
				self.started = true;
				let root = self.engine.exec.root;
				let initial = self
					.engine
					.initial_at(root, 0)
					.map_err(|limit| self.engine.limit_error(limit))?;
				self.visit((initial.state, false), None, 0);

				continue;
			}

			let Some((position, depth)) = self.queue.pop_front() else {
				return Ok(None);
			};

			self.expand(position, depth)
				.map_err(|limit| self.engine.limit_error(limit))?;
		}
	}

	/// Visits the successors of `position`, the region of the least tuple first.
	fn expand(&mut self, position: Position, depth: usize) -> Result<(), Limit> {
		let (macrostate, padded) = position;
		self.engine.stopped()?;
		self.engine.stats.explored += 1;
		let post = self.engine.post(self.engine.exec.root, macrostate)?;
		let mut moves: Vec<(Box<[Symbol]>, StateId)> = Vec::with_capacity(post.len());
		let mut regions = post.moves();

		while let Some((region, target)) = regions.next_move() {
			let tuple = region
				.iter()
				.map(|label| {
					label
						.least(None, |symbol| self.order.key(symbol))
						.expect("a region is a set or padding on every tape")
				})
				.collect();

			moves.push((tuple, target.state));
		}

		moves.sort_by(|(lhs, _), (rhs, _)| self.order.compare(lhs, rhs));

		for (tuple, target) in moves {
			// A region is padding on a tape or concrete there, so its least tuple tells which.
			let padded = self.domain.is_none() && (padded || tuple.contains(&Symbol::EPSILON));
			self.visit((target, padded), Some((position, tuple)), depth + 1);
		}

		Ok(())
	}

	/// Adds `position`, reached by `step` in `depth` steps, unless known or out of the domain, and reports a new
	/// combination.
	fn visit(&mut self, position: Position, step: Option<Step>, depth: usize) {
		let (macrostate, padded) = position;
		let store = &self.engine.stores[self.engine.exec.root];
		let members = store.subset(macrostate);

		if self.reached.contains_key(&position)
			|| self.domain.is_some_and(|domain| {
				!members
					.iter()
					.any(|member| member.branch as usize == domain)
			}) {
			return;
		}

		self.reached.insert(position, step);

		// With no state left, every longer word reaches the same.
		if !members.is_empty()
			&& self
				.engine
				.max_length
				.is_none_or(|max_length| depth < max_length)
		{
			self.queue.push_back((position, depth));
		}

		let accepting = store.subset_accepting(macrostate);
		let counts = match self.domain {
			Some(domain) => accepting.contains(domain),
			None => !padded || !accepting.is_empty(),
		};

		if counts {
			let accepted: BitSet = self
				.branch_of
				.iter()
				.enumerate()
				.filter(|&(_, &branch)| accepting.contains(branch))
				.map(|(term, _)| term)
				.collect();

			if self.seen.insert(accepted.clone()) {
				let witness = self.witness(position);
				self.ready
					.push_back(AcceptanceCombination { accepted, witness });
			}
		}
	}

	fn witness(&self, mut position: Position) -> Witness {
		let mut steps = Vec::new();
		while let Some(Some((parent, tuple))) = self.reached.get(&position) {
			steps.push(tuple);
			position = *parent;
		}

		let symbols = steps
			.into_iter()
			.rev()
			.flat_map(|tuple| tuple.iter().copied())
			.collect();

		Witness::new(self.engine.exec.nodes[self.engine.exec.root].arity, symbols)
	}
}
