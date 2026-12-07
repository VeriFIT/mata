//! Remainders and quotients of terms by constants, as fresh variables with definitions.
//!
//! The division of a linear term `t` by `k` has a remainder variable `r` and a quotient variable `q`, each made when
//! a term first reads it and shared by every division of `t` by `k` or `-k`. Before a formula is decided, the
//! definition of each division it reads is placed at the innermost quantifier that binds a variable of `t`, and its
//! variables join that block, as `exists q, r. def and body` or `forall q, r. def => body`. The two agree because the
//! definition gives every `t` one `q` and one `r`, so no quantifier alternation is added. The divisions of terms over
//! free variables are placed the same way in an existential block at the top.
//!
//! A remainder alone is defined by `t = r (mod |k|)` and `0 <= r < |k|`, which needs no quotient. A quotient alone is
//! defined by `0 <= t - |k|*q < |k|`, and both together by `t = |k|*q + r` and the bounds of `r`.
//!
//! No variable is made when `|k|` divides every coefficient of `t`, since the division is then exact but for the
//! constant of `t`. An atom `r = c` or `r != c` over a remainder alone is placed as the congruence `t = c (mod |k|)`
//! or its negation, which is false or true for a c out of `0..|k|`. When the quotient of `t` is read too, the atom
//! stays, as its definition is placed anyway.

use std::collections::BTreeSet;

use rustc_hash::FxHashMap;
use typed_index_collections::TiVec;

use super::atom::{Modulus, Relation};
use super::expr::{Node, NodeId, Nodes, Quantifier};
use super::linear::Linear;
use crate::{Error, Logic, Var};

/// A division of [`Divisions`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct DivisionId(u32);

impl From<usize> for DivisionId {
	fn from(index: usize) -> DivisionId {
		DivisionId(u32::try_from(index).expect("fewer than 2^32 divisions"))
	}
}

impl From<DivisionId> for usize {
	fn from(id: DivisionId) -> usize {
		id.0 as usize
	}
}

/// The part of a division that a term reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
	Remainder,
	Quotient,
}

/// The variables of a division that terms read.
#[derive(Clone, Copy, Debug)]
enum Parts {
	Remainder(Var),
	Quotient(Var),
	Both { remainder: Var, quotient: Var },
}

impl Parts {
	fn get(self, part: Part) -> Option<Var> {
		match (self, part) {
			(Parts::Remainder(var) | Parts::Both { remainder: var, .. }, Part::Remainder)
			| (Parts::Quotient(var) | Parts::Both { quotient: var, .. }, Part::Quotient) => Some(var),
			_ => None,
		}
	}

	/// The parts with `var` for the part that is missing.
	fn completed(self, var: Var) -> Parts {
		match self {
			Parts::Remainder(remainder) => Parts::Both {
				remainder,
				quotient: var,
			},
			Parts::Quotient(quotient) => Parts::Both {
				remainder: var,
				quotient,
			},
			Parts::Both { .. } => unreachable!("no part is missing"),
		}
	}

	fn vars(self) -> impl Iterator<Item = Var> {
		let (first, second) = match self {
			Parts::Remainder(var) | Parts::Quotient(var) => (var, None),
			Parts::Both {
				remainder,
				quotient,
			} => (remainder, Some(quotient)),
		};

		[first].into_iter().chain(second)
	}
}

#[derive(Debug)]
struct Division {
	dividend: Linear,
	/// The absolute value of the divisor, at least 2.
	size: i128,
	parts: Parts,
}

/// The divisions of a solver.
#[derive(Debug, Default)]
pub(crate) struct Divisions {
	entries: TiVec<DivisionId, Division>,
	by_dividend: FxHashMap<(Linear, i128), DivisionId>,
	by_var: FxHashMap<Var, DivisionId>,
}

/// A node with the definitions placed under it, and the divisions it reads that no quantifier under it binds.
struct Placed {
	node: NodeId,
	reads: BTreeSet<DivisionId>,
}

impl Divisions {
	/// The term of `part` of `dividend` divided by `divisor`, a fresh variable unless the division is exact but for
	/// the constant of `dividend`.
	pub(crate) fn term(
		&mut self,
		logic: &mut Logic,
		nodes: &mut Nodes,
		dividend: Linear,
		divisor: i128,
		part: Part,
	) -> Result<Linear, Error> {
		if divisor == 0 {
			return Err(Error::DivisionByZero);
		}

		let size = divisor.checked_abs().ok_or(Error::Overflow)?;

		if dividend
			.terms
			.values()
			.all(|coefficient| coefficient % size == 0)
		{
			return exact(&dividend, divisor, part).ok_or(Error::Overflow);
		}

		let var = match self.by_dividend.get(&(dividend.clone(), size)) {
			Some(&id) => match self.entries[id].parts.get(part) {
				Some(var) => var,
				None => self.complete(logic, nodes, id, part)?,
			},
			None => self.add(logic, nodes, dividend, size, part)?,
		};

		// The quotient by `-k` is the negated quotient by `k`.
		let sign = if part == Part::Quotient && divisor < 0 {
			-1
		} else {
			1
		};

		Linear::from(var).checked_mul(sign).ok_or(Error::Overflow)
	}

	/// Whether `var` is the remainder or quotient of a division.
	pub(crate) fn defines(&self, var: Var) -> bool {
		self.by_var.contains_key(&var)
	}

	/// `root` with the definitions of the divisions it reads placed.
	pub(crate) fn place(&self, nodes: &mut Nodes, root: NodeId) -> NodeId {
		if self.entries.is_empty() {
			return root;
		}

		let mut placed: FxHashMap<NodeId, Placed> = FxHashMap::default();

		for id in nodes.post_order(root) {
			let children = nodes.children(id);
			let rewritten: Vec<NodeId> = children.iter().map(|child| placed[child].node).collect();
			let mut reads: BTreeSet<DivisionId> = children
				.iter()
				.flat_map(|child| placed[child].reads.iter().copied())
				.collect();

			let node = match &nodes[id] {
				Node::Atom(_) => {
					let node = self.direct(nodes, id).unwrap_or(id);
					if let Node::Atom(placed) = &nodes[node] {
						reads.extend(self.read_by(placed.vars()));
					}

					node
				}
				&Node::Quant {
					quantifier,
					ref vars,
					..
				} => {
					let vars = vars.to_vec();
					let bound = self.bind(&vars, &mut reads);

					self.quantifier(nodes, quantifier, vars, rewritten[0], &bound)
				}
				_ if rewritten == children => id,
				_ => nodes.with_children(id, &rewritten),
			};

			placed.insert(id, Placed { node, reads });
		}

		let top = &placed[&root];

		self.quantifier(nodes, Quantifier::Exists, Vec::new(), top.node, &top.reads)
	}

	/// The congruence that atom `id` is if it compares a remainder alone with a constant.
	fn direct(&self, nodes: &mut Nodes, id: NodeId) -> Option<NodeId> {
		let Node::Atom(atom) = &nodes[id] else {
			return None;
		};

		let equal = match atom.relation() {
			Relation::Eq => true,
			Relation::Ne => false,
			_ => return None,
		};

		let terms: Vec<(Var, i128)> = atom.terms().collect();
		let [(var, 1)] = terms.as_slice() else {
			return None;
		};

		let value = atom.constant();
		let division = &self.entries[*self.by_var.get(var)?];
		let Parts::Remainder(_) = division.parts else {
			return None;
		};

		let holds = if (0..division.size).contains(&value) {
			let modulus = Modulus::new(division.size).expect("a size of at least 2");
			let difference = division
				.dividend
				.clone()
				.checked_add(&Linear::from(-value))?;

			nodes.atom(&difference, Relation::Cong(modulus))?
		} else {
			nodes.constant(false)
		};

		Some(if equal { holds } else { nodes.not(holds) })
	}

	/// The divisions that `vars` read, with the divisions that their dividends read in turn.
	fn read_by(&self, vars: impl Iterator<Item = Var>) -> BTreeSet<DivisionId> {
		let mut reads = BTreeSet::new();
		let mut todo: Vec<Var> = vars.collect();

		while let Some(var) = todo.pop() {
			let Some(&id) = self.by_var.get(&var) else {
				continue;
			};

			if reads.insert(id) {
				todo.extend(self.entries[id].dividend.terms.keys().copied());
			}
		}

		reads
	}

	/// Takes out of `reads` the divisions that a quantifier over `vars` binds, those whose dividend reads one of
	/// `vars` or a variable of a division it binds.
	fn bind(&self, vars: &[Var], reads: &mut BTreeSet<DivisionId>) -> BTreeSet<DivisionId> {
		let mut bound = BTreeSet::new();

		loop {
			let found: Vec<DivisionId> = reads
				.iter()
				.copied()
				.filter(|&id| {
					self.entries[id].dividend.terms.keys().any(|var| {
						vars.contains(var)
							|| self
								.by_var
								.get(var)
								.is_some_and(|read| bound.contains(read))
					})
				})
				.collect();

			if found.is_empty() {
				break;
			}

			for id in found {
				reads.remove(&id);
				bound.insert(id);
			}
		}

		bound
	}

	/// The quantifier over `vars` and the variables of `bound`, whose body is `body` under their definitions.
	fn quantifier(
		&self,
		nodes: &mut Nodes,
		quantifier: Quantifier,
		mut vars: Vec<Var>,
		body: NodeId,
		bound: &BTreeSet<DivisionId>,
	) -> NodeId {
		let definitions: Vec<NodeId> = bound.iter().map(|&id| self.definition(nodes, id)).collect();
		let definition = nodes.and(definitions);
		let body = match quantifier {
			Quantifier::Exists => nodes.and([definition, body]),
			Quantifier::Forall => nodes.implies(definition, body),
		};

		vars.extend(bound.iter().flat_map(|&id| self.entries[id].parts.vars()));
		vars.sort_unstable();

		nodes.quantifier(quantifier, vars.into(), body)
	}

	/// The variable of `part` of a new division of `dividend` by `size`, unless its definition overflows.
	fn add(
		&mut self,
		logic: &mut Logic,
		nodes: &mut Nodes,
		dividend: Linear,
		size: i128,
		part: Part,
	) -> Result<Var, Error> {
		let var = logic.var(part.name());
		let parts = match part {
			Part::Remainder => Parts::Remainder(var),
			Part::Quotient => Parts::Quotient(var),
		};
		definition(nodes, &dividend, size, parts).ok_or(Error::Overflow)?;

		let key = (dividend.clone(), size);
		let id = self.entries.push_and_get_key(Division {
			dividend,
			size,
			parts,
		});
		self.by_dividend.insert(key, id);
		self.by_var.insert(var, id);

		Ok(var)
	}

	/// The variable of `part` of division `id`, which has the other part, unless the definition overflows.
	fn complete(
		&mut self,
		logic: &mut Logic,
		nodes: &mut Nodes,
		id: DivisionId,
		part: Part,
	) -> Result<Var, Error> {
		let var = logic.var(part.name());
		let division = &self.entries[id];
		let parts = division.parts.completed(var);
		definition(nodes, &division.dividend, division.size, parts).ok_or(Error::Overflow)?;

		self.entries[id].parts = parts;
		self.by_var.insert(var, id);

		Ok(var)
	}

	fn definition(&self, nodes: &mut Nodes, id: DivisionId) -> NodeId {
		let division = &self.entries[id];

		definition(nodes, &division.dividend, division.size, division.parts)
			.expect("checked when its variable was made")
	}
}

impl Part {
	/// The name of its variables, for display.
	fn name(self) -> &'static str {
		match self {
			Part::Remainder => "mod",
			Part::Quotient => "div",
		}
	}
}

/// The term of `part` of `dividend` divided by `divisor`, where the divisor divides every coefficient of `dividend`,
/// or `None` on overflow.
fn exact(dividend: &Linear, divisor: i128, part: Part) -> Option<Linear> {
	let remainder = dividend.constant.checked_rem_euclid(divisor)?;

	match part {
		Part::Remainder => Some(Linear::from(remainder)),
		Part::Quotient => Some(Linear {
			terms: dividend
				.terms
				.iter()
				.map(|(&var, &coefficient)| (var, coefficient / divisor))
				.collect(),
			constant: dividend
				.constant
				.checked_sub(remainder)?
				.checked_div(divisor)?,
		}),
	}
}

/// The definition of `parts` of `dividend` divided by `size`, or `None` if its coefficients are too large for an
/// atom.
fn definition(nodes: &mut Nodes, dividend: &Linear, size: i128, parts: Parts) -> Option<NodeId> {
	// `0 <= value < size`, as `-value <= 0` and `value - (size - 1) <= 0`.
	let within = |nodes: &mut Nodes, value: Linear| -> Option<[NodeId; 2]> {
		let low = nodes.atom(&value.clone().checked_mul(-1)?, Relation::Le)?;
		let high = nodes.atom(&value.checked_add(&Linear::from(1 - size))?, Relation::Le)?;

		Some([low, high])
	};

	let minus = |var: Var, factor: i128| Linear::from(var).checked_mul(-factor);

	match parts {
		Parts::Remainder(r) => {
			let modulus = Modulus::new(size).expect("a size of at least 2");
			let difference = dividend.clone().checked_add(&minus(r, 1)?)?;
			let [low, high] = within(nodes, Linear::from(r))?;
			let congruence = nodes.atom(&difference, Relation::Cong(modulus))?;

			Some(nodes.and([congruence, low, high]))
		}
		Parts::Quotient(q) => {
			let bounds = within(nodes, dividend.clone().checked_add(&minus(q, size)?)?)?;

			Some(nodes.and(bounds))
		}
		Parts::Both {
			remainder,
			quotient,
		} => {
			let rest = dividend
				.clone()
				.checked_add(&minus(quotient, size)?)?
				.checked_add(&minus(remainder, 1)?)?;
			let [low, high] = within(nodes, Linear::from(remainder))?;
			let sum = nodes.atom(&rest, Relation::Eq)?;

			Some(nodes.and([sum, low, high]))
		}
	}
}
