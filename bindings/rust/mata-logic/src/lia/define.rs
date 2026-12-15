//! `t mod k` and `t div k` for a linear `t` and a constant `k`, as fresh
//! variables `r` and `q` with definitions. One `r` and one `q` per `t` and
//! `n = |k|`, each made when first asked for; `t div -k` is `-q`.
//!
//! - `t = r (mod n) and 0 <= r < n` defines `r` alone,
//! - `0 <= t - n*q < n` defines `q` alone,
//! - `t = n*q + r and 0 <= r < n` defines both.
//!
//! [`place`](Divisions::place) puts each definition at the innermost
//! quantifier that binds a variable of `t`, or in an `exists` at the top, as
//! `exists q, r. def and body` under an `exists` and `forall q, r. def => body`
//! under a `forall`. The two agree, as `def` gives every `t` one `q` and one
//! `r`, so no alternation is added.
//!
//! - If `n` divides every coefficient of `t`, the term is exact and no variable
//!   is made.
//! - A definition leaves out a quotient that the formula does not read, unless
//!   the definition of the remainder alone overflows.
//! - `r = c` or `r != c` with `q` not read is placed as `t = c (mod n)` or its
//!   negation, false or true for `c` outside `0..n`.
//!
//! Before that, [`multiples`](Divisions::multiples) rewrites `c*q` as
//! `c/n * (t - r)` when `n` is a power of two that divides the coefficient of
//! every read of `q`, and no dividend reads `q`. The congruence of `r` has
//! about `log n` states, and the bounds of `q` it replaces have carries up to
//! `n`.

use std::collections::BTreeSet;

use itertools::Itertools;
use rustc_hash::{FxHashMap, FxHashSet};
use typed_index_collections::TiVec;

use super::atom::{Atom, Modulus, Relation};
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

impl Part {
	/// The name of its variables, for display.
	fn name(self) -> &'static str {
		match self {
			Part::Remainder => "mod",
			Part::Quotient => "div",
		}
	}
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
			(Parts::Remainder(var), Part::Remainder) | (Parts::Quotient(var), Part::Quotient) => {
				Some(var)
			}
			(Parts::Both { remainder, .. }, Part::Remainder) => Some(remainder),
			(Parts::Both { quotient, .. }, Part::Quotient) => Some(quotient),
			_ => None,
		}
	}

	/// The parts without the quotient if `read` does not hold it.
	fn needed(self, read: &FxHashSet<Var>) -> Parts {
		match self {
			Parts::Both {
				remainder,
				quotient,
			} if !read.contains(&quotient) => Parts::Remainder(remainder),
			parts => parts,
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

impl Division {
	/// Whether [`multiples`](Divisions::multiples) may replace the quotient.
	fn is_replaceable(&self) -> bool {
		self.size.cast_unsigned().is_power_of_two() && self.parts.get(Part::Quotient).is_some()
	}

	/// The definition of `parts` of the division, or `None` if it overflows.
	fn definition(&self, nodes: &mut Nodes, parts: Parts) -> Option<NodeId> {
		// `0 <= value < size`, as `-value <= 0` and `value - (size - 1) <= 0`.
		let within = |nodes: &mut Nodes, value: Linear| -> Option<[NodeId; 2]> {
			let low = nodes.atom(&value.clone().checked_mul(-1)?, Relation::Le)?;
			let high = nodes.atom(
				&value.checked_add(&Linear::from(1 - self.size))?,
				Relation::Le,
			)?;

			Some([low, high])
		};

		let scaled = |var: Var, factor: i128| Linear::from(var).checked_mul(factor);

		match parts {
			Parts::Remainder(r) => {
				let modulus = Modulus::new(self.size).expect("a size of at least 2");
				let difference = self.dividend.clone().checked_add(&scaled(r, -1)?)?;
				let [low, high] = within(nodes, Linear::from(r))?;
				let congruence = nodes.atom(&difference, Relation::Cong(modulus))?;

				Some(nodes.and([congruence, low, high]))
			}
			Parts::Quotient(q) => {
				let bounds = within(
					nodes,
					self.dividend.clone().checked_add(&scaled(q, -self.size)?)?,
				)?;

				Some(nodes.and(bounds))
			}
			Parts::Both {
				remainder,
				quotient,
			} => {
				let rest = self
					.dividend
					.clone()
					.checked_add(&scaled(quotient, -self.size)?)?
					.checked_add(&scaled(remainder, -1)?)?;

				let [low, high] = within(nodes, Linear::from(remainder))?;
				let sum = nodes.atom(&rest, Relation::Eq)?;

				Some(nodes.and([sum, low, high]))
			}
		}
	}

	/// The definition of the parts that `read` holds, with those parts. Where the
	/// remainder alone overflows, both parts fit.
	fn needed_definition(&self, nodes: &mut Nodes, read: &FxHashSet<Var>) -> (NodeId, Parts) {
		[self.parts.needed(read), self.parts]
			.into_iter()
			.find_map(|parts| Some((self.definition(nodes, parts)?, parts)))
			.expect("checked when its variable was made")
	}
}

/// The divisions of a solver.
#[derive(Debug, Default)]
pub(crate) struct Divisions {
	entries: TiVec<DivisionId, Division>,
	by_dividend: FxHashMap<(Linear, i128), DivisionId>,
	by_var: FxHashMap<Var, DivisionId>,
}

/// A node with the definitions placed under it, and the divisions it reads that
/// no quantifier under it binds.
struct Placed {
	node: NodeId,
	reads: BTreeSet<DivisionId>,
}

impl Divisions {
	/// The term of `part` of `dividend` divided by `divisor`.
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

		if dividend
			.terms
			.values()
			.all(|coefficient| coefficient.unsigned_abs() % divisor.unsigned_abs() == 0)
		{
			return exact(&dividend, divisor, part).ok_or(Error::NumberTooLarge);
		}

		let size = divisor.checked_abs().ok_or(Error::NumberTooLarge)?;
		let key = (dividend, size);

		let var = match self.by_dividend.get(&key) {
			Some(&id) => match self.entries[id].parts.get(part) {
				Some(var) => var,
				None => self.complete(logic, nodes, id, part)?,
			},
			None => self.add(logic, nodes, key, part)?,
		};

		let coefficient = if part == Part::Quotient && divisor < 0 {
			-1
		} else {
			1
		};

		let term = Linear {
			terms: [(var, coefficient)].into(),
			constant: 0,
		};

		Ok(term)
	}

	/// The variables of `vars` that no division defines, in order.
	pub(crate) fn inputs(&self, vars: &[Var]) -> impl Iterator<Item = Var> {
		vars.iter()
			.copied()
			.filter(|var| !self.by_var.contains_key(var))
	}

	/// Adds to `values` the parts of each division whose dividend they give a
	/// value, also through the parts of other divisions.
	pub(crate) fn evaluate(&self, values: &mut FxHashMap<Var, i128>) {
		// A dividend reads only parts of earlier divisions.
		for division in &self.entries {
			let Some(dividend) = division.dividend.value(|var| values.get(&var).copied()) else {
				continue;
			};

			let parts = [
				(Part::Remainder, dividend.rem_euclid(division.size)),
				(Part::Quotient, dividend.div_euclid(division.size)),
			];

			for (part, value) in parts {
				if let Some(var) = division.parts.get(part) {
					values.insert(var, value);
				}
			}
		}
	}

	/// `root` with the definitions of the divisions it reads placed.
	pub(crate) fn place(&self, nodes: &mut Nodes, root: NodeId) -> NodeId {
		if self.entries.is_empty() {
			return root;
		}

		let order = nodes.post_order(root);
		let read = self.read_vars(nodes, &order);
		let mut placed: FxHashMap<NodeId, Placed> = FxHashMap::default();

		for id in order {
			let children = nodes.children(id);
			let rewritten: Vec<NodeId> = children.iter().map(|child| placed[child].node).collect();
			let mut reads: BTreeSet<DivisionId> = children
				.iter()
				.flat_map(|child| placed[child].reads.iter().copied())
				.collect();

			let node = match &nodes[id] {
				Node::Atom(_) => {
					let node = self.direct(nodes, id, &read).unwrap_or(id);
					if let Node::Atom(atom) = &nodes[node] {
						reads.extend(self.read_by(atom.vars()));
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

					self.quantifier(nodes, quantifier, vars, rewritten[0], &bound, &read)
				}
				_ if rewritten == children => id,
				_ => nodes.with_children(id, &rewritten),
			};

			placed.insert(id, Placed { node, reads });
		}

		let top = &placed[&root];

		self.quantifier(
			nodes,
			Quantifier::Exists,
			Vec::new(),
			top.node,
			&top.reads,
			&read,
		)
	}

	/// `root` with `c*q` as `c/n * (t - r)` for each quotient `q = t div n` that
	/// it reads only so, with `n` a power of two and `r = t mod n`. A quotient
	/// whose definition with `r` overflows, and an atom that would overflow, keep
	/// `q`.
	pub(crate) fn multiples(
		&mut self,
		logic: &mut Logic,
		nodes: &mut Nodes,
		root: NodeId,
	) -> NodeId {
		if !self.entries.iter().any(Division::is_replaceable) {
			return root;
		}

		let order = nodes.post_order(root);
		let quotients = self.only_multiples(nodes, &order);

		if quotients.is_empty() {
			return root;
		}

		// Each quotient as `(t - r) / n`.
		let mut replaced: FxHashMap<Var, (Linear, i128)> = FxHashMap::default();

		for (var, id) in quotients {
			let dividend = self.entries[id].dividend.clone();
			let size = self.entries[id].size;

			let Ok(remainder) = self.term(logic, nodes, dividend.clone(), size, Part::Remainder)
			else {
				continue;
			};

			let difference = dividend
				.checked_add_scaled(&remainder, -1)
				.expect("the dividend does not read its remainder");

			replaced.insert(var, (difference, size));
		}

		let mut rewritten: FxHashMap<NodeId, NodeId> = FxHashMap::default();

		for id in order {
			let node = match &nodes[id] {
				Node::Atom(atom) if atom.vars().any(|var| replaced.contains_key(&var)) => {
					let relation = atom.relation();
					let linear = atom
						.terms()
						.filter_map(|(var, coefficient)| {
							Some((var, coefficient, replaced.get(&var)?))
						})
						.try_fold(
							atom.linear(),
							|mut linear, (var, coefficient, (difference, size))| {
								linear.terms.remove(&var);
								linear.checked_add_scaled(difference, coefficient / size)
							},
						);

					linear
						.and_then(|linear| nodes.atom(&linear, relation))
						.unwrap_or(id)
				}
				_ => nodes.remapped(id, |child| rewritten[&child]),
			};

			rewritten.insert(id, node);
		}

		rewritten[&root]
	}

	/// The [replaceable](Division::is_replaceable) quotients that the atoms of
	/// `order` read only in multiples of the divisor, and no dividend reads.
	fn only_multiples(&self, nodes: &Nodes, order: &[NodeId]) -> Vec<(Var, DivisionId)> {
		let atoms: Vec<&Atom> = nodes.atoms(order).collect();

		let read: BTreeSet<Var> = atoms.iter().flat_map(|atom| atom.vars()).collect();

		read.into_iter()
			.filter_map(|var| Some((var, *self.by_var.get(&var)?)))
			.filter(|&(var, id)| {
				let division = &self.entries[id];

				division.is_replaceable()
					&& division.parts.get(Part::Quotient) == Some(var)
					&& atoms
						.iter()
						.all(|atom| atom.coefficient(var) % division.size == 0)
					&& self
						.entries
						.iter()
						.all(|other| !other.dividend.terms.contains_key(&var))
			})
			.collect()
	}

	/// The variables that the atoms of `order` read, also through the dividends
	/// of divisions.
	fn read_vars(&self, nodes: &Nodes, order: &[NodeId]) -> FxHashSet<Var> {
		let mut read = FxHashSet::default();
		let mut todo: Vec<Var> = nodes.atoms(order).flat_map(Atom::vars).collect();

		while let Some(var) = todo.pop() {
			if !read.insert(var) {
				continue;
			}

			if let Some(&id) = self.by_var.get(&var) {
				todo.extend(self.entries[id].dividend.terms.keys().copied());
			}
		}

		read
	}

	/// Atom `id` as a congruence if it compares a lone remainder with a constant
	/// and `read` does not hold the quotient.
	fn direct(&self, nodes: &mut Nodes, id: NodeId, read: &FxHashSet<Var>) -> Option<NodeId> {
		let Node::Atom(atom) = &nodes[id] else {
			return None;
		};

		let equal = match atom.relation() {
			Relation::Eq => true,
			Relation::Ne => false,
			_ => return None,
		};

		let Ok((var, 1)) = atom.terms().exactly_one() else {
			return None;
		};

		let value = atom.constant();
		let division = &self.entries[*self.by_var.get(&var)?];
		let Parts::Remainder(_) = division.parts.needed(read) else {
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

		Some(nodes.equal_to(holds, equal))
	}

	/// The divisions that `vars` read, also through their dividends.
	fn read_by(&self, vars: impl IntoIterator<Item = Var>) -> BTreeSet<DivisionId> {
		let mut reads = BTreeSet::new();
		let mut todo: Vec<Var> = vars.into_iter().collect();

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

	/// Takes out of `reads` the divisions that a quantifier over `vars` binds, as
	/// their dividends read one of `vars` or a variable of a bound division.
	fn bind(&self, vars: &[Var], reads: &mut BTreeSet<DivisionId>) -> BTreeSet<DivisionId> {
		let mut bound = BTreeSet::new();

		loop {
			let found: Vec<DivisionId> = reads
				.extract_if(.., |&id| {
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

			bound.extend(found);
		}

		bound
	}

	/// The quantifier over `vars` and `bound`, of `body` under their definitions.
	fn quantifier(
		&self,
		nodes: &mut Nodes,
		quantifier: Quantifier,
		mut vars: Vec<Var>,
		body: NodeId,
		bound: &BTreeSet<DivisionId>,
		read: &FxHashSet<Var>,
	) -> NodeId {
		let (definitions, parts): (Vec<NodeId>, Vec<Parts>) = bound
			.iter()
			.map(|&id| self.entries[id].needed_definition(nodes, read))
			.unzip();

		let definition = nodes.and(definitions);
		let body = match quantifier {
			Quantifier::Exists => nodes.and([definition, body]),
			Quantifier::Forall => nodes.implies(definition, body),
		};

		vars.extend(parts.into_iter().flat_map(Parts::vars));
		vars.sort_unstable();

		nodes.quantifier(quantifier, vars.into(), body)
	}

	/// The variable of `part` of a new division of `dividend` by `size`.
	fn add(
		&mut self,
		logic: &mut Logic,
		nodes: &mut Nodes,
		key: (Linear, i128),
		part: Part,
	) -> Result<Var, Error> {
		let var = logic.var(part.name());
		let parts = match part {
			Part::Remainder => Parts::Remainder(var),
			Part::Quotient => Parts::Quotient(var),
		};

		let (dividend, size) = &key;
		let division = Division {
			dividend: dividend.clone(),
			size: *size,
			parts,
		};
		division
			.definition(nodes, parts)
			.ok_or(Error::NumberTooLarge)?;

		let id = self.entries.push_and_get_key(division);
		self.by_dividend.insert(key, id);
		self.by_var.insert(var, id);

		Ok(var)
	}

	/// The variable of `part` of division `id`, which has the other part.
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
		division
			.definition(nodes, parts)
			.ok_or(Error::NumberTooLarge)?;

		self.entries[id].parts = parts;
		self.by_var.insert(var, id);

		Ok(var)
	}
}

/// The term of `part` of `dividend` divided by `divisor`, where the divisor
/// divides every coefficient of `dividend`, or `None` on overflow.
fn exact(dividend: &Linear, divisor: i128, part: Part) -> Option<Linear> {
	let term = match part {
		// Only the least i128 by -1 wraps, to its remainder 0.
		Part::Remainder => Linear::from(dividend.constant.wrapping_rem_euclid(divisor)),
		Part::Quotient => Linear {
			terms: dividend
				.terms
				.iter()
				.map(|(&var, &coefficient)| Some((var, coefficient.checked_div(divisor)?)))
				.collect::<Option<_>>()?,
			constant: dividend.constant.checked_div_euclid(divisor)?,
		},
	};

	Some(term)
}
