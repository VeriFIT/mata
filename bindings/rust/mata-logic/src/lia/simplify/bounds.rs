//! Rules on inequalities.
//!
//! - Crossing. `x <= c and x >= d` is false for `d > c`, and `x = c` for
//!   `d = c`.
//! - Fourier-Motzkin on a bound x that only inequalities read, at most
//!   [`MAX_PAIRS`] pairs. Each pair `a*x >= l`, `b*x <= u` gives
//!   `b*l - a*u <= 0`. Applied only where exact over the integers, that is for
//!   `a = 1` or `b = 1`, or for a constant `c = b*l - a*u` with `c > 0` or
//!   `c + (a - 1)*(b - 1) <= 0` (the real and the dark shadow agree).
//! - A one-sided x loses its bounds, also when one congruence reads it, which
//!   x keeps by moving a multiple of the modulus.

use std::collections::BTreeMap;

use itertools::Itertools;
use num_integer::{div_ceil, div_floor};
use rustc_hash::FxHashMap;

use super::intervals::minus;
use super::{Block, Recipe, Simplifier, Uses, eval};
use crate::Var;
use crate::lia::atom::{Atom, MAX_ATOM_VARS, Relation};
use crate::lia::expr::{Node, NodeId};
use crate::lia::linear::Linear;

/// The most inequalities that one Fourier-Motzkin step makes.
const MAX_PAIRS: usize = 16;

/// `coefficient*var >= rest` for a lower bound and `coefficient*var <= rest` for
/// an upper one, with a positive coefficient.
pub(super) struct Bound {
	pub(super) coefficient: i128,
	pub(super) rest: Linear,
}

/// The bounds of a variable that a rule removed, and the step that keeps its
/// other atoms.
pub(crate) struct Bounds {
	pub(super) var: Var,
	step: i128,
	lowers: Vec<Bound>,
	uppers: Vec<Bound>,
}

/// The highest lower and the lowest upper single-variable bound of a variable,
/// and the conjuncts of its bounds.
#[derive(Default)]
struct Range {
	lower: Option<i128>,
	upper: Option<i128>,
	bounds: Vec<usize>,
}

/// The atoms that read a variable, all inequalities but at most one congruence.
#[derive(Default)]
struct Readers {
	inequalities: Vec<usize>,
	lowers: Vec<Bound>,
	uppers: Vec<Bound>,
	modulus: Option<i128>,
}

impl Bound {
	/// `atom`, an inequality or an equation that reads `var`, as a bound on
	/// `var`, or `None` on overflow.
	pub(super) fn new(atom: &Atom, var: Var) -> Option<Bound> {
		// `k*var + rest <= 0` is `k*var <= -rest` for a positive k and
		// `-k*var >= rest` otherwise.
		let coefficient = atom.coefficient(var);

		Some(Bound {
			coefficient: coefficient.checked_abs()?,
			rest: atom.rest(var).checked_mul(-coefficient.signum())?,
		})
	}
}

impl Bounds {
	/// The value of the variable, one that differs from its value in `values` by
	/// a multiple of the step, or `None` on overflow. It is the least within the
	/// bounds, or the greatest without a lower bound.
	pub(super) fn value(&self, values: &FxHashMap<Var, i128>) -> Option<i128> {
		let start = *values.get(&self.var).expect("a variable of the top block");
		let limits = |bounds: &[Bound], round: fn(i128, i128) -> i128| -> Option<Vec<i128>> {
			bounds
				.iter()
				.map(|bound| Some(round(eval(&bound.rest, values)?, bound.coefficient)))
				.collect()
		};

		let lowest = limits(&self.lowers, div_ceil)?.into_iter().max();
		let highest = limits(&self.uppers, div_floor)?.into_iter().min();

		match (lowest, highest) {
			(Some(lowest), _) => {
				lowest.checked_add(start.checked_sub(lowest)?.rem_euclid(self.step))
			}
			(None, Some(highest)) => {
				highest.checked_sub(highest.checked_sub(start)?.rem_euclid(self.step))
			}
			(None, None) => Some(start),
		}
	}
}

impl Simplifier<'_> {
	/// Makes `block` false if single-variable bounds cross, and turns bounds that
	/// meet into an equation.
	pub(super) fn crossing(&mut self, block: &mut Block) -> bool {
		let mut ranges: BTreeMap<Var, Range> = BTreeMap::new();

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			let Node::Atom(atom) = &self.nodes[conjunct] else {
				continue;
			};

			if atom.relation() != Relation::Le {
				continue;
			}

			let Ok((var, coefficient)) = atom.terms().exactly_one() else {
				continue;
			};

			// A normalized bound is `x <= c` or `-x <= c`.
			let constant = atom.constant();
			let range = ranges.entry(var).or_default();
			range.bounds.push(index);

			if coefficient > 0 {
				range.upper = Some(range.upper.unwrap_or(constant).min(constant));
			} else {
				range.lower = Some(range.lower.unwrap_or(-constant).max(-constant));
			}
		}

		for (var, range) in ranges {
			let Some((lower, upper)) = range.lower.zip(range.upper) else {
				continue;
			};

			if lower > upper {
				block.conjuncts = vec![self.nodes.constant(false)];
				return true;
			}

			if lower == upper {
				let Some(equation) =
					minus(var, lower).and_then(|linear| self.nodes.atom(&linear, Relation::Eq))
				else {
					continue;
				};

				block.conjuncts = block
					.conjuncts
					.iter()
					.enumerate()
					.filter(|(index, _)| !range.bounds.contains(index))
					.map(|(_, &conjunct)| conjunct)
					.chain([equation])
					.collect();

				return true;
			}
		}

		false
	}

	/// Removes a variable of `block` by Fourier-Motzkin where that is exact.
	pub(super) fn fourier_motzkin(
		&mut self,
		block: &mut Block,
		recipes: &mut Vec<Recipe>,
		uses: &Uses,
	) -> bool {
		for &var in &block.vars {
			let Some(readers) = self.readers(block, uses, var) else {
				continue;
			};

			if readers.modulus.is_some() && !readers.lowers.is_empty() && !readers.uppers.is_empty()
			{
				continue;
			}

			let Some(shadow) = self.shadow(&readers.lowers, &readers.uppers) else {
				continue;
			};

			let kept: Vec<NodeId> = block
				.conjuncts
				.iter()
				.enumerate()
				.filter(|(index, _)| !readers.inequalities.contains(index))
				.map(|(_, &conjunct)| conjunct)
				.chain(shadow)
				.collect();

			block.conjuncts = self.conjuncts(&kept);

			// The congruence stays, so the variable stays.
			if readers.modulus.is_none() {
				block.vars.remove(&var);
			}

			recipes.push(Recipe::Bounds(Bounds {
				var,
				step: readers.modulus.unwrap_or(1),
				lowers: readers.lowers,
				uppers: readers.uppers,
			}));

			return true;
		}

		false
	}

	/// The atoms among the conjuncts of `block` that read `var`, if they are
	/// inequalities, at least one, and at most one congruence.
	fn readers(&self, block: &Block, uses: &Uses, var: Var) -> Option<Readers> {
		let atom = |index: usize| match &self.nodes[block.conjuncts[index]] {
			Node::Atom(atom) => Some(atom),
			_ => None,
		};

		let mut readers = Readers::default();

		for &index in uses.of(var) {
			match atom(index)?.relation() {
				Relation::Le => readers.inequalities.push(index),
				Relation::Cong(modulus) | Relation::Incong(modulus)
					if readers.modulus.is_none() =>
				{
					readers.modulus = Some(modulus.get());
				}
				_ => return None,
			}
		}

		if readers.inequalities.is_empty() {
			return None;
		}

		// The bounds allocate, so they wait until every reader qualifies.
		for &index in &readers.inequalities {
			let atom = atom(index).expect("an inequality");
			let bound = Bound::new(atom, var)?;

			if atom.coefficient(var) > 0 {
				readers.uppers.push(bound);
			} else {
				readers.lowers.push(bound);
			}
		}

		Some(readers)
	}

	/// The pairwise sums of `lowers` and `uppers`, or `None` if they are too many
	/// or too wide, overflow, or are not exact.
	fn shadow(&mut self, lowers: &[Bound], uppers: &[Bound]) -> Option<Vec<NodeId>> {
		if lowers.len() * uppers.len() > MAX_PAIRS {
			return None;
		}

		let mut shadow = Vec::new();

		for lower in lowers {
			for upper in uppers {
				// `a*x >= l` and `b*x <= u` give `b*l - a*u <= 0`.
				let linear = lower
					.rest
					.clone()
					.checked_mul(upper.coefficient)?
					.checked_add_scaled(&upper.rest, -lower.coefficient)?;

				let dark = (lower.coefficient - 1).checked_mul(upper.coefficient - 1)?;
				let exact = dark == 0
					|| (linear.terms.is_empty()
						&& (linear.constant > 0 || linear.constant.checked_add(dark)? <= 0));
				if !exact || linear.terms.len() > MAX_ATOM_VARS {
					return None;
				}

				shadow.push(self.nodes.atom(&linear, Relation::Le)?);
			}
		}

		Some(shadow)
	}
}
