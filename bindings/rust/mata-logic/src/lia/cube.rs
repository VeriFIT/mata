//! The unit cube test of Bromberger and Weidenbach (IJCAR 2016), for a model
//! of a quantifier-free query without automata.
//!
//! Each `a.x <= b` among the conjuncts becomes `2 a.x <= 2 b - |a|_1 + 1`, with
//! `|a|_1` the sum of the absolute coefficients, and each equation stays. The
//! nearest integer point of a rational point of these moves `a.x` by at most
//! `|a|_1 / 2`, to at most `b + 1/2`, so to at most `b`, as `a.x` is an integer
//! there. So a polyhedron that holds a cube of edge 1 yields a point.
//!
//! The point, with 0 for the variables of no inequality, is a model only if
//! every conjunct holds at it, which evaluation checks. Equations,
//! disequations, congruences and the other conjuncts can only make the test
//! fail.

use num_integer::div_floor;
use num_rational::Ratio;
use rustc_hash::{FxHashMap, FxHashSet};

use super::atom::{Atom, Relation};
use super::expr::{Node, NodeId, Nodes};
use super::simplex::{Col, Simplex};
use crate::Var;

/// The most pivots of the simplex.
const MAX_PIVOTS: u64 = 1_000;

/// A model of the conjunction of `query` by the unit cube test, if it finds
/// one.
pub(crate) fn model(nodes: &Nodes, query: &[NodeId]) -> Option<FxHashMap<Var, i128>> {
	if query.iter().any(|&id| nodes.is_quantified(id)) {
		return None;
	}

	let rows: Vec<&Atom> = query
		.iter()
		.filter_map(|&id| match &nodes[id] {
			Node::Atom(atom) if matches!(atom.relation(), Relation::Le | Relation::Eq) => {
				Some(atom)
			}
			_ => None,
		})
		.collect();

	if rows.iter().all(|atom| atom.relation() == Relation::Eq) {
		return None;
	}

	let point = center(&rows)?;
	let value = |var: Var| Some(point.get(&var).copied().unwrap_or(0));
	let holds = query
		.iter()
		.all(|&id| nodes.eval(id, &value, &FxHashSet::default()) == Some(true));

	holds.then_some(point)
}

/// The nearest integer point of a rational point of `rows` tightened as in the
/// [module](self), or `None` if the simplex finds none, gives up or overflows.
fn center(rows: &[&Atom]) -> Option<FxHashMap<Var, i128>> {
	let mut simplex = Simplex::default();
	let mut columns: FxHashMap<Var, Col> = FxHashMap::default();
	let mut bounds = Vec::with_capacity(rows.len());

	// Every column is defined before a bound is set.
	for atom in rows {
		let equation = atom.relation() == Relation::Eq;
		let scale = if equation { 1 } else { 2 };
		let mut terms = Vec::new();

		for (var, a) in atom.terms() {
			let col = *columns.entry(var).or_insert_with(|| simplex.column());
			terms.push((col, a.checked_mul(scale)?));
		}

		let bound = if equation {
			atom.constant()
		} else {
			let weight = atom
				.terms()
				.try_fold(0_i128, |sum, (_, a)| sum.checked_add(a.checked_abs()?))?;

			atom.constant()
				.checked_mul(2)?
				.checked_sub(weight)?
				.checked_add(1)?
		};

		bounds.push((simplex.define(&terms), bound, equation));
	}

	for (col, bound, equation) in bounds {
		if !simplex.assert_upper(col, bound).ok()? {
			return None;
		}

		if equation && !simplex.assert_lower(col, bound).ok()? {
			return None;
		}
	}

	if !simplex.is_feasible(MAX_PIVOTS).ok()? {
		return None;
	}

	columns
		.into_iter()
		.map(|(var, col)| nearest(simplex.value(col)).map(|value| (var, value)))
		.collect()
}

/// The integer nearest to `value`, a half rounded up.
fn nearest(value: Ratio<i128>) -> Option<i128> {
	let numer = value.numer().checked_mul(2)?.checked_add(*value.denom())?;
	let denom = value.denom().checked_mul(2)?;

	Some(div_floor(numer, denom))
}

#[cfg(test)]
mod tests {
	use rand::rngs::StdRng;
	use rand::{RngExt, SeedableRng};

	use super::*;
	use crate::lia::atom::Modulus;
	use crate::lia::linear::Linear;
	use crate::{Logic, Padding};

	/// `sum a_i * x_i <= constant`, as the terms and the constant.
	type Row = (Vec<(Var, i128)>, i128);

	fn at_most(nodes: &mut Nodes, (terms, constant): &Row) -> NodeId {
		let mut linear = Linear::from(-constant);

		for &(var, a) in terms {
			*linear.terms.entry(var).or_default() += a;
		}

		nodes.atom(&linear, Relation::Le).expect("small numbers")
	}

	fn sum(terms: &[(Var, i128)], point: &FxHashMap<Var, i128>) -> i128 {
		terms
			.iter()
			.map(|(var, a)| a * point.get(var).copied().unwrap_or(0))
			.sum()
	}

	#[test]
	fn planted_cube() {
		let mut rng = StdRng::seed_from_u64(7);
		let mut logic = Logic::new(Padding::Sign);
		let vars: Vec<Var> = (0..6).map(|index| logic.var(format!("x{index}"))).collect();

		for _ in 0..500 {
			let center: FxHashMap<Var, i128> = vars
				.iter()
				.map(|&var| (var, rng.random_range(-50..=50)))
				.collect();

			let rows: Vec<Row> = (0..rng.random_range(1..=12))
				.map(|_| {
					let first = (
						vars[rng.random_range(0..vars.len())],
						rng.random_range(1..=9),
					);
					let terms: Vec<(Var, i128)> = vars
						.iter()
						.filter_map(|&var| {
							let a = rng.random_range(-9..=9);
							(var != first.0 && rng.random_bool(0.5)).then_some((var, a))
						})
						.chain([first])
						.collect();

					let weight: i128 = terms.iter().map(|(_, a)| a.abs()).sum();
					let slack = rng.random_range(0..=3);
					let constant = sum(&terms, &center) + (weight + 1) / 2 + slack;

					(terms, constant)
				})
				.collect();

			let mut nodes = Nodes::default();
			let query: Vec<NodeId> = rows.iter().map(|row| at_most(&mut nodes, row)).collect();
			let point = model(&nodes, &query).unwrap_or_else(|| panic!("a model of {rows:?}"));

			for (terms, constant) in &rows {
				assert!(sum(terms, &point) <= *constant, "{rows:?} at {point:?}");
			}
		}
	}

	#[test]
	fn no_model() {
		let mut logic = Logic::new(Padding::Sign);
		let x = logic.var("x");
		let mut nodes = Nodes::default();

		let empty = [(vec![(x, -1)], -1), (vec![(x, 1)], 0)];
		let query: Vec<NodeId> = empty.iter().map(|row| at_most(&mut nodes, row)).collect();
		assert_eq!(model(&nodes, &query), None);

		// A wide box, with `x` both even and odd.
		let mut query: Vec<NodeId> = [(vec![(x, -1)], 100), (vec![(x, 1)], 100)]
			.iter()
			.map(|row| at_most(&mut nodes, row))
			.collect();

		let two = Modulus::new(2).expect("2 is a modulus");

		for constant in [0, -1] {
			let linear = Linear {
				constant,
				..Linear::from(x)
			};

			query.push(
				nodes
					.atom(&linear, Relation::Cong(two))
					.expect("small numbers"),
			);
		}

		assert_eq!(model(&nodes, &query), None);
	}
}
