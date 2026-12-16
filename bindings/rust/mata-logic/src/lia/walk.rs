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
//! each such restart. It gives up when it has evaluated a budget of nodes, or
//! at once if a conjunct without atoms and Bools is false, since no move
//! changes it. One budget serves all the queries of a check, so a formula that
//! the search does not suit costs one failed search.

use std::mem;

use fastrand::Rng;
use itertools::Itertools;
use num_integer::{Integer, div_ceil, div_floor};
use num_traits::{CheckedRem, Euclid, PrimInt, Signed};
use rustc_hash::FxHashMap;
use typed_index_collections::TiVec;

use super::atom::{Atom, Relation};
use super::expr::{Node, NodeId, Nodes};
use super::holds::Holds;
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

	let constant_false = search
		.conjuncts
		.iter()
		.any(|conjunct| !conjunct.holds && conjunct.leaves.is_empty());

	if constant_false {
		return None;
	}

	let found = search.run(*budget);
	*budget = budget.saturating_sub(search.spent);

	found.then(|| {
		search
			.readers
			.keys()
			.map(|&var| (var, search.values[var.index()]))
			.collect()
	})
}

/// `var` set to `value`.
#[derive(Clone, Copy)]
struct Move {
	var: Var,
	value: i128,
}

/// A conjunct of the query.
struct Conjunct {
	id: NodeId,
	/// The nodes that evaluating it reads, children first.
	order: Vec<NodeId>,
	/// The atoms and Bools under it.
	leaves: Vec<NodeId>,
	/// Its number of nodes, what an evaluation costs.
	size: usize,
	/// Whether it holds at the current point.
	holds: bool,
}

struct Search<'a> {
	nodes: &'a Nodes,
	conjuncts: Vec<Conjunct>,
	/// The conjuncts that read each variable.
	readers: FxHashMap<Var, Vec<usize>>,
	/// The value of each variable by its index, 0 for those of no conjunct.
	values: Vec<i128>,
	/// The false conjuncts and the moves of a step, kept to reuse their memory.
	false_ones: Vec<usize>,
	moves: Vec<Move>,
	/// The value of each node in its latest evaluation.
	slots: TiVec<NodeId, Holds>,
	spent: usize,
	rng: Rng,
}

impl<'a> Search<'a> {
	fn new(nodes: &'a Nodes, query: &[NodeId]) -> Search<'a> {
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

		let conjuncts = query
			.iter()
			.map(|&id| {
				let order = nodes.post_order(id);
				let size = order.len();
				let leaves = order
					.into_iter()
					.filter(|&node| matches!(nodes[node], Node::Atom(_) | Node::Bool(_)))
					.collect();

				Conjunct {
					id,
					order: nodes.evaluation_order(id),
					leaves,
					size,
					holds: false,
				}
			})
			.collect();

		let vars = readers.keys().map(|var| var.index() + 1).max().unwrap_or(0);
		let mut search = Search {
			nodes,
			conjuncts,
			readers,
			values: vec![0; vars],
			false_ones: Vec::new(),
			moves: Vec::new(),
			slots: nodes.value_slots(),
			spent: 0,
			rng: Rng::with_seed(0),
		};

		search.restart();

		search
	}

	/// Whether the search reaches a model within `budget` evaluated nodes.
	fn run(&mut self, budget: usize) -> bool {
		let mut length = RESTART;
		let mut started = self.spent;

		while self.spent <= budget {
			if self.spent - started > length {
				self.restart();
				length *= 2;
				started = self.spent;
			}

			self.false_ones.clear();
			self.false_ones
				.extend(self.conjuncts.iter().positions(|conjunct| !conjunct.holds));

			let Some(&chosen) = self.rng.choice(&self.false_ones) else {
				return true;
			};

			self.collect_moves(chosen);
			if self.moves.is_empty() {
				self.restart();
				continue;
			}

			let Move { var, value } = if self.moves.len() > SCORED || self.rng.f64() < 0.3 {
				*self.rng.choice(&self.moves).expect("a move")
			} else {
				self.best()
			};

			self.values[var.index()] = value;

			for &index in &self.readers[&var] {
				let conjunct = &mut self.conjuncts[index];
				self.spent += conjunct.size;
				conjunct.holds = is_true(self.nodes, conjunct, &self.values, &mut self.slots);
			}
		}

		false
	}

	/// Back to the point 0.
	fn restart(&mut self) {
		self.values.fill(0);

		for conjunct in &mut self.conjuncts {
			self.spent += conjunct.size;
			conjunct.holds = is_true(self.nodes, conjunct, &self.values, &mut self.slots);
		}
	}

	/// Sets `moves` to the moves that flip a leaf of conjunct `index`.
	fn collect_moves(&mut self, index: usize) {
		self.moves.clear();

		for &leaf in &self.conjuncts[index].leaves {
			match &self.nodes[leaf] {
				Node::Atom(atom) => {
					let up = self.rng.bool();
					flips(atom, &self.values, up, &mut self.moves);
				}
				&Node::Bool(var) => self.moves.push(Move {
					var,
					value: i128::from(self.values[var.index()] == 0),
				}),
				_ => {}
			}
		}
	}

	/// The move of `moves` that leaves the fewest conjuncts false, ties broken
	/// at random.
	fn best(&mut self) -> Move {
		let mut best = self.moves[0];
		let mut least = i64::MAX;
		let mut ties = 0_u32;

		for &candidate in &self.moves {
			let old = mem::replace(&mut self.values[candidate.var.index()], candidate.value);

			let mut change = 0_i64;

			for &index in &self.readers[&candidate.var] {
				let conjunct = &self.conjuncts[index];
				self.spent += conjunct.size;

				match (
					conjunct.holds,
					is_true(self.nodes, conjunct, &self.values, &mut self.slots),
				) {
					(true, false) => change += 1,
					(false, true) => change -= 1,
					_ => {}
				}
			}

			self.values[candidate.var.index()] = old;

			if change < least {
				best = candidate;
				least = change;
				ties = 1;
			} else if change == least {
				ties += 1;
				if self.rng.u32(..ties) == 0 {
					best = candidate;
				}
			}
		}

		best
	}
}

/// Whether `conjunct` holds at `values`, by variable index, which give every
/// variable it reads. Its nodes get their values in `slots`.
fn is_true(
	nodes: &Nodes,
	conjunct: &Conjunct,
	values: &[i128],
	slots: &mut TiVec<NodeId, Holds>,
) -> bool {
	let value = |var: Var| Some(values[var.index()]);

	// A bare atom, the common conjunct, skips the bookkeeping of a tree walk.
	let holds = match &nodes[conjunct.id] {
		Node::Atom(atom) => atom.checked_eval(value),
		_ => nodes.eval_in_order(&conjunct.order, value, slots),
	};

	holds == Holds::Yes
}

/// The moves that set one variable of `atom` so that the atom flips. A true
/// equation or congruence, or a false disequation or incongruence, flips by a
/// step of 1, up or down as `up` says.
fn flips(atom: &Atom, values: &[i128], up: bool, moves: &mut Vec<Move>) {
	let value = |var: Var| values[var.index()];
	let Some(sum) = atom.sum(|var| Some(value(var))) else {
		return;
	};

	let holds = atom.is_satisfied_by(sum);

	for (var, a) in atom.terms() {
		let x = value(var);

		// In i64 where nothing leaves it, which gives the same value faster.
		let new = flip::<i64>(atom, holds, sum, a, x, up)
			.or_else(|| flip::<i128>(atom, holds, sum, a, x, up));

		if let Some(new) = new
			&& new != x
		{
			moves.push(Move { var, value: new });
		}
	}
}

/// The new `x` of the term `a * x` with which `atom`, of value `holds` and sum
/// `sum`, flips, in `T`, or `None` if there is none or a number leaves `T`.
fn flip<T>(atom: &Atom, holds: bool, sum: i128, a: i128, x: i128, up: bool) -> Option<i128>
where
	T: PrimInt + Signed + Integer + Euclid + CheckedRem + Into<i128>,
{
	let sum = T::from(sum)?;
	let a = T::from(a)?;
	let x = T::from(x)?;
	let c = T::from(atom.constant())?;
	let rest = a.checked_mul(&x).and_then(|ax| sum.checked_sub(&ax))?;
	let one = T::one();
	let step = if up { one } else { -one };

	// The new `x` with `a x + rest` on the other side of `c`.
	let new = match (atom.relation(), holds) {
		(Relation::Le, false) => c
			.checked_sub(&rest)
			.and_then(|d| quotient(d, a, a.is_positive())),
		(Relation::Le, true) => c
			.checked_add(&one)
			.and_then(|c| c.checked_sub(&rest))
			.and_then(|d| quotient(d, a, a.is_negative())),
		(Relation::Eq, false) | (Relation::Ne, true) => c
			.checked_sub(&rest)
			.filter(|d| d.checked_rem(&a) == Some(T::zero()))
			.map(|d| d / a),
		(Relation::Cong(m), false) | (Relation::Incong(m), true) => c
			.checked_sub(&sum)
			.and_then(|d| shift(a, d, T::from(m.get())?))
			.and_then(|delta| x.checked_add(&delta)),
		(Relation::Eq | Relation::Cong(_), true) | (Relation::Ne | Relation::Incong(_), false) => {
			x.checked_add(&step)
		}
	};

	new.map(Into::into)
}

/// `d / a` rounded down if `floor`, else up, or `None` for the least `T` by
/// -1, whose quotient leaves `T`.
fn quotient<T: PrimInt + Signed + Integer>(d: T, a: T, floor: bool) -> Option<T> {
	if d == T::min_value() && a == -T::one() {
		return None;
	}

	let quotient = if floor {
		div_floor(d, a)
	} else {
		div_ceil(d, a)
	};

	Some(quotient)
}

/// The least `delta >= 0` with `a * delta = d (mod m)`, if any.
fn shift<T: PrimInt + Integer + Euclid>(a: T, d: T, m: T) -> Option<T> {
	let a = a.rem_euclid(&m);
	let d = d.rem_euclid(&m);
	let g = a.gcd(&m);
	if d % g != T::zero() {
		return None;
	}

	let m = m / g;
	let inverse = (a / g).extended_gcd(&m).x.rem_euclid(&m);

	inverse
		.checked_mul(&(d / g))
		.map(|delta| delta.rem_euclid(&m))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::lia::atom::Normal;
	use crate::lia::expr::at_most;
	use crate::lia::linear::Linear;
	use crate::{Logic, Padding};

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

	/// `-x + (2^125 + 1) y <= -(2^126 - 2)` fails at x = 0 and y = 2, where only
	/// `x = 2^127` would make it hold.
	#[test]
	fn flip_extremes() {
		let mut logic = Logic::new(Padding::Sign);
		let x = logic.var("x");
		let y = logic.var("y");
		let linear = Linear {
			terms: [(x, -1), (y, (1 << 125) + 1)].into(),
			constant: (1 << 126) - 2,
		};
		let Some(Normal::Atom(atom)) = Atom::normalize(&linear, Relation::Le) else {
			panic!("an atom");
		};

		let mut values = vec![0; x.index().max(y.index()) + 1];
		values[y.index()] = 2;
		let mut moves = Vec::new();
		flips(&atom, &values, true, &mut moves);

		let found: Vec<(Var, i128)> = moves.iter().map(|step| (step.var, step.value)).collect();
		assert_eq!(found, [(y, -2)]);
	}

	#[test]
	fn false_conjunct() {
		let mut logic = Logic::new(Padding::Sign);
		let x = logic.var("x");
		let mut nodes = Nodes::default();
		let below = at_most(&mut nodes, &[(x, 1)], -1);
		let never = nodes.constant(false);
		let mut budget = BUDGET;

		assert_eq!(model(&nodes, &[below, never], &mut budget), None);
		assert_eq!(budget, BUDGET);
	}
}
