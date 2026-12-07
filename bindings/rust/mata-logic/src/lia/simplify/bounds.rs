//! Rules on inequalities.
//!
//! - Crossing. Single-variable bounds `x <= c` and `x >= d` with `d > c` make the block false, and with `d = c` they
//!   become `x = c`.
//! - Fourier-Motzkin. A bound variable that only inequalities read is removed by the pairwise sums of its lower and
//!   upper bounds, where these have the integer solutions of the real ones. That holds for a pair `a*x >= l` and
//!   `b*x <= u` if a or b is 1, or if `b*l - a*u` is a constant c with c > 0 or `c + (a - 1)*(b - 1) <= 0`, where the
//!   real and the dark shadow of the Omega test agree. A variable bounded on one side only loses its bounds, and may
//!   then also be read by one congruence, which holds again a modulus further away.

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use super::{Block, Recipe, Simplifier, eval};
use crate::Var;
use crate::lia::atom::{MAX_ATOM_VARS, Relation};
use crate::lia::expr::{Node, NodeId};
use crate::lia::linear::Linear;

/// The most inequalities that one Fourier-Motzkin step makes.
const MAX_PAIRS: usize = 16;

/// `coefficient*var >= rest` for a lower bound and `coefficient*var <= rest` for an upper one, with a positive
/// coefficient.
struct Bound {
	coefficient: i128,
	rest: Linear,
}

/// The bounds of a variable that a rule removed, and the step that keeps its other atoms.
pub(crate) struct Bounds {
	pub(super) var: Var,
	step: i128,
	lowers: Vec<Bound>,
	uppers: Vec<Bound>,
}

/// The highest lower and the lowest upper single-variable bound of a variable, and the conjuncts of its bounds.
#[derive(Default)]
struct Range {
	lower: Option<i128>,
	upper: Option<i128>,
	bounds: Vec<usize>,
}

/// The atoms that read a variable, if all are inequalities but at most one congruence.
struct Readers {
	inequalities: Vec<usize>,
	lowers: Vec<Bound>,
	uppers: Vec<Bound>,
	modulus: Option<i128>,
}

impl Bounds {
	/// The value of the variable, the least within the bounds that differs from its value in `values` by a multiple
	/// of the step, or `None` on overflow.
	pub(super) fn value(&self, values: &FxHashMap<Var, i128>) -> Option<i128> {
		let start = *values.get(&self.var).expect("a variable of the top block");
		let limits = |bounds: &[Bound]| -> Option<Vec<(i128, i128)>> {
			bounds
				.iter()
				.map(|bound| Some((eval(&bound.rest, values)?, bound.coefficient)))
				.collect()
		};

		let lowest = limits(&self.lowers)?
			.into_iter()
			.map(|(rest, coefficient)| {
				rest.div_euclid(coefficient) + i128::from(rest.rem_euclid(coefficient) != 0)
			})
			.max();
		let highest = limits(&self.uppers)?
			.into_iter()
			.map(|(rest, coefficient)| rest.div_euclid(coefficient))
			.min();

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
	/// Makes `block` false if single-variable bounds cross, and turns bounds that meet into an equation.
	pub(super) fn crossing(&mut self, block: &mut Block) -> bool {
		let mut ranges: BTreeMap<Var, Range> = BTreeMap::new();

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			let Node::Atom(atom) = &self.nodes[conjunct] else {
				continue;
			};

			if atom.relation() != Relation::Le {
				continue;
			}

			let [(var, coefficient)] = atom.terms().collect::<Vec<_>>()[..] else {
				continue;
			};

			// A normalized bound is `x + c <= 0` or `-x + c <= 0`.
			let constant = atom.linear().constant;
			let range = ranges.entry(var).or_default();
			range.bounds.push(index);

			if coefficient > 0 {
				range.upper = Some(range.upper.map_or(-constant, |upper| upper.min(-constant)));
			} else {
				range.lower = Some(range.lower.map_or(constant, |lower| lower.max(constant)));
			}
		}

		for (var, range) in ranges {
			let (Some(lower), Some(upper)) = (range.lower, range.upper) else {
				continue;
			};

			if lower > upper {
				block.conjuncts = vec![self.nodes.constant(false)];

				return true;
			}

			if lower == upper {
				let equation = Linear::from(var)
					.checked_add(&Linear::from(-lower))
					.and_then(|linear| self.nodes.atom(&linear, Relation::Eq));
				let Some(equation) = equation else {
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
	pub(super) fn fourier_motzkin(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>) -> bool {
		let vars: Vec<Var> = block.vars.iter().copied().collect();

		for var in vars {
			let Some(readers) = self.readers(block, var) else {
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

	/// The atoms among the conjuncts of `block` that read `var`, if they are inequalities, at least one, and at most
	/// one congruence.
	fn readers(&mut self, block: &Block, var: Var) -> Option<Readers> {
		let mut readers = Readers {
			inequalities: Vec::new(),
			lowers: Vec::new(),
			uppers: Vec::new(),
			modulus: None,
		};

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			if !self.free(conjunct).contains(&var) {
				continue;
			}

			let Node::Atom(atom) = &self.nodes[conjunct] else {
				return None;
			};

			match atom.relation() {
				Relation::Le => {
					// `k*var + rest <= 0` is `k*var <= -rest` for a positive k and `-k*var >= rest` otherwise.
					let coefficient = atom.coefficient(var);
					let mut rest = atom.linear();
					rest.terms.remove(&var);
					readers.inequalities.push(index);

					if coefficient > 0 {
						readers.uppers.push(Bound {
							coefficient,
							rest: rest.checked_mul(-1)?,
						});
					} else {
						readers.lowers.push(Bound {
							coefficient: -coefficient,
							rest,
						});
					}
				}
				Relation::Cong(modulus) | Relation::Incong(modulus)
					if readers.modulus.is_none() =>
				{
					readers.modulus = Some(modulus.get());
				}
				_ => return None,
			}
		}

		(!readers.inequalities.is_empty()).then_some(readers)
	}

	/// The pairwise sums of `lowers` and `uppers`, or `None` if they are too many or too wide, overflow, or are not
	/// exact.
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
					.checked_add(&upper.rest.clone().checked_mul(-lower.coefficient)?)?;
				let dark = (lower.coefficient - 1).checked_mul(upper.coefficient - 1)?;
				let window = linear.terms.is_empty()
					&& (linear.constant > 0 || linear.constant.checked_add(dark)? <= 0);
				if (dark != 0 && !window) || linear.terms.len() > MAX_ATOM_VARS {
					return None;
				}

				shadow.push(self.nodes.atom(&linear, Relation::Le)?);
			}
		}

		Some(shadow)
	}
}
