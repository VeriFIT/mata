//! Local search for a model of a quantifier-free query, with the critical
//! moves of Cai et al. (CAV 2022), so that a satisfiable query with an easy
//! model spares the automata.
//!
//! The search starts at 0 and in each step picks a false conjunct. A move sets
//! one variable of an atom or Bool under it so that this leaf changes its
//! value. The step takes the move that leaves the fewest conjuncts false, or
//! with probability 3/10 a random one, which gets the search out of local
//! minima. A point counts only if every conjunct holds at it, so a point found
//! is a model.
//!
//! The search starts over at 0 when no move is left, as values that grew past
//! 128 bits leave none, and after a run of evaluated nodes that doubles with
//! each restart. It gives up when it has evaluated a budget of nodes. One
//! budget serves all the queries of a check, so a formula that the search does
//! not suit costs one failed search.

use fastrand::Rng;
use num_integer::{Integer, div_ceil, div_floor};
use rustc_hash::{FxHashMap, FxHashSet};

use super::atom::{Atom, Relation};
use super::expr::{Node, NodeId, Nodes};
use crate::Var;

/// The nodes that the searches of one check may evaluate.
pub(crate) const BUDGET: usize = 2_000_000;

/// The nodes evaluated before the first timed restart.
const RESTART: usize = 100_000;

/// Above this many moves a step takes a random one rather than score them.
const SCORED: usize = 64;

/// A model of `query`, if the search finds one within `budget` evaluated nodes,
/// which it takes off `budget`.
pub(crate) fn model(
	nodes: &Nodes,
	query: &[NodeId],
	budget: &mut usize,
) -> Option<FxHashMap<Var, i128>> {
	if *budget == 0 || query.iter().any(|&id| nodes.is_quantified(id)) {
		return None;
	}

	let mut search = Search::new(nodes, query);
	let found = search.run(*budget);
	*budget = budget.saturating_sub(search.spent);

	found.then_some(search.values)
}

struct Search<'a> {
	nodes: &'a Nodes,
	query: &'a [NodeId],
	/// The atoms and Bools under each conjunct.
	leaves: Vec<Vec<NodeId>>,
	/// The conjuncts that read each variable.
	readers: FxHashMap<Var, Vec<usize>>,
	sizes: Vec<usize>,
	values: FxHashMap<Var, i128>,
	holds: Vec<bool>,
	spent: usize,
	rng: Rng,
}

impl<'a> Search<'a> {
	fn new(nodes: &'a Nodes, query: &'a [NodeId]) -> Search<'a> {
		let mut free = FxHashMap::default();
		for &id in query {
			nodes.free_vars(id, &mut free);
		}

		let mut readers: FxHashMap<Var, Vec<usize>> = FxHashMap::default();

		for (index, id) in query.iter().enumerate() {
			for &var in &free[id] {
				readers.entry(var).or_default().push(index);
			}
		}

		let leaves = query
			.iter()
			.map(|&id| {
				nodes
					.post_order(id)
					.into_iter()
					.filter(|&node| matches!(nodes[node], Node::Atom(_) | Node::Bool(_)))
					.collect()
			})
			.collect();

		let values: FxHashMap<Var, i128> = readers.keys().map(|&var| (var, 0)).collect();
		let holds = query.iter().map(|&id| holds(nodes, id, &values)).collect();
		let sizes: Vec<usize> = query.iter().map(|&id| nodes.size(&[id])).collect();
		let spent = sizes.iter().sum();

		Search {
			nodes,
			query,
			leaves,
			readers,
			sizes,
			values,
			holds,
			spent,
			rng: Rng::with_seed(0),
		}
	}

	/// Whether the search reaches a model within `budget` evaluated nodes.
	fn run(&mut self, budget: usize) -> bool {
		let mut run = RESTART;
		let mut started = self.spent;

		while self.spent <= budget {
			if self.spent - started > run {
				self.restart();
				run *= 2;
				started = self.spent;
			}

			let false_ones: Vec<usize> = (0..self.query.len())
				.filter(|&index| !self.holds[index])
				.collect();

			if false_ones.is_empty() {
				return true;
			}

			let chosen = false_ones[self.rng.usize(..false_ones.len())];
			let moves = self.moves(chosen);
			if moves.is_empty() {
				self.restart();
				continue;
			}

			let (var, value) = if moves.len() > SCORED || self.rng.f64() < 0.3 {
				moves[self.rng.usize(..moves.len())]
			} else {
				self.best(&moves)
			};

			self.values.insert(var, value);
			for &index in &self.readers[&var] {
				self.spent += self.sizes[index];
				self.holds[index] = holds(self.nodes, self.query[index], &self.values);
			}
		}

		false
	}

	/// Back to the point 0.
	fn restart(&mut self) {
		for value in self.values.values_mut() {
			*value = 0;
		}

		for (index, &id) in self.query.iter().enumerate() {
			self.spent += self.sizes[index];
			self.holds[index] = holds(self.nodes, id, &self.values);
		}
	}

	/// The moves that flip a leaf of conjunct `index`.
	fn moves(&mut self, index: usize) -> Vec<(Var, i128)> {
		let mut moves = Vec::new();

		for &leaf in &self.leaves[index] {
			match &self.nodes[leaf] {
				Node::Atom(atom) => {
					let up = self.rng.bool();
					flips(atom, &self.values, up, &mut moves);
				}
				&Node::Bool(var) => moves.push((var, i128::from(self.values[&var] == 0))),
				_ => {}
			}
		}

		moves
	}

	/// The move that leaves the fewest conjuncts false, ties broken at random.
	fn best(&mut self, moves: &[(Var, i128)]) -> (Var, i128) {
		let mut best = moves[0];
		let mut least = i64::MAX;
		let mut ties = 0_u32;

		for &(var, value) in moves {
			let old = self.values.insert(var, value).unwrap_or(0);
			let mut change = 0_i64;

			for &index in &self.readers[&var] {
				self.spent += self.sizes[index];

				match (
					self.holds[index],
					holds(self.nodes, self.query[index], &self.values),
				) {
					(true, false) => change += 1,
					(false, true) => change -= 1,
					_ => {}
				}
			}

			self.values.insert(var, old);

			if change < least {
				best = (var, value);
				least = change;
				ties = 1;
			} else if change == least {
				ties += 1;
				if self.rng.u32(..ties) == 0 {
					best = (var, value);
				}
			}
		}

		best
	}
}

/// Whether conjunct `id` holds at `values`, which give every variable it reads.
fn holds(nodes: &Nodes, id: NodeId, values: &FxHashMap<Var, i128>) -> bool {
	let value = |var| values.get(&var).copied();

	// A bare atom, the common conjunct, skips the bookkeeping of a tree walk.
	let holds = match &nodes[id] {
		Node::Atom(atom) => atom.eval(value),
		_ => nodes.eval(id, &value, &FxHashSet::default()),
	};

	holds == Some(true)
}

/// The moves that set one variable of `atom` so that the atom flips. An
/// equation or congruence breaks by a step of 1, up or down as `up` says.
fn flips(atom: &Atom, values: &FxHashMap<Var, i128>, up: bool, moves: &mut Vec<(Var, i128)>) {
	let value = |var: Var| values.get(&var).copied().unwrap_or(0);
	let Some(sum) = atom.terms().try_fold(0_i128, |sum, (var, a)| {
		sum.checked_add(a.checked_mul(value(var))?)
	}) else {
		return;
	};

	let c = atom.constant();
	let step = if up { 1 } else { -1 };
	let holds = atom.eval(|var| Some(value(var))) == Some(true);

	for (var, a) in atom.terms() {
		let x = value(var);
		let Some(rest) = a.checked_mul(x).and_then(|ax| sum.checked_sub(ax)) else {
			continue;
		};

		// The new `x` with `a x + rest` on the other side of `c`.
		let new = match (atom.relation(), holds) {
			(Relation::Le, false) => c.checked_sub(rest).map(|d| {
				if a > 0 {
					div_floor(d, a)
				} else {
					div_ceil(d, a)
				}
			}),
			(Relation::Le, true) => c.checked_add(1).and_then(|c| c.checked_sub(rest)).map(|d| {
				if a > 0 {
					div_ceil(d, a)
				} else {
					div_floor(d, a)
				}
			}),
			(Relation::Eq, false) | (Relation::Ne, true) => {
				c.checked_sub(rest).filter(|d| d % a == 0).map(|d| d / a)
			}
			(Relation::Cong(m), false) | (Relation::Incong(m), true) => c
				.checked_sub(sum)
				.and_then(|d| shift(a, d, m.get()))
				.and_then(|delta| x.checked_add(delta)),
			(Relation::Eq | Relation::Cong(_), true)
			| (Relation::Ne | Relation::Incong(_), false) => x.checked_add(step),
		};

		if let Some(new) = new
			&& new != x
		{
			moves.push((var, new));
		}
	}
}

/// The least `delta >= 0` with `a * delta = d (mod m)`, if any.
fn shift(a: i128, d: i128, m: i128) -> Option<i128> {
	let a = a.rem_euclid(m);
	let d = d.rem_euclid(m);
	let g = a.gcd(&m);
	if d % g != 0 {
		return None;
	}

	let m = m / g;
	let inverse = (a / g).extended_gcd(&m).x.rem_euclid(m);

	inverse.checked_mul(d / g).map(|delta| delta.rem_euclid(m))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn shift_solves() {
		for m in 2..=12_i128 {
			for a in -13..=13 {
				for d in -13..=13 {
					let solvable = (0..m).any(|delta| (a * delta - d).rem_euclid(m) == 0);

					match shift(a, d, m) {
						Some(delta) => {
							assert!((0..m).contains(&delta));
							assert_eq!((a * delta - d).rem_euclid(m), 0);
							assert!((0..delta).all(|less| (a * less - d).rem_euclid(m) != 0));
						}
						None => assert!(!solvable, "a={a} d={d} m={m}"),
					}
				}
			}
		}
	}
}
