//! Rules that read the intervals that the inequalities and equations among the
//! conjuncts of a block give its variables.
//!
//! The intervals come from the `<=` and `=` atoms among the conjuncts, each
//! narrowed by the others. Each rule replaces a formula by one that is equivalent
//! where those atoms hold, so the block keeps its models, or adds a bound that
//! keeps a model if there is one.
//!
//! - Decide. An atom that the intervals decide becomes a constant, and a block
//!   whose intervals are empty becomes false. The then branch of an `ite` also
//!   has the atoms of its condition, and the else branch the negated condition if
//!   it is an atom.
//! - Linearize. A congruence `t = c (mod m)` whose term lies in `[L, U]` becomes
//!   the disjunction of `t = v` over the `v` in `[L, U]` with `v = c (mod m)`, if
//!   there are at most [`MAX_VALUES`] of them. A congruence keeps one state per
//!   residue modulo the odd part of m, so two or more equations need an odd part
//!   of at least [`MIN_ODD`]. The coefficients of t are taken closest to 0, which
//!   gives the narrowest interval.
//! - Eliminate. Of two congruences among the conjuncts, `p = 0 (mod m)` and
//!   `r = 0 (mod n)`, r becomes `r - k*c*p = 0 (mod n)` if that drops a variable,
//!   where `c = n / gcd(m, n)`, since `c*p = 0 (mod n)` holds where p does and k
//!   is chosen to cancel a coefficient. An incongruence is reduced the same way.
//! - Window. A variable x of the block whose congruences repeat with a period P,
//!   whose atoms over x alone are all constant above U, and whose other atoms are
//!   inequalities that do not get truer as x grows, gets the conjunct
//!   `x <= U + P`. A model with a larger x stays a model with x - P, so a model
//!   is kept if there is one. The same holds downwards. The bounds are tried once
//!   the other rules no longer fire, and kept only if one of them then does,
//!   since otherwise they only add states.
//!
//! The rules recurse into the conjuncts, so like the builder they skip a block
//! with a conjunct deeper than [`MAX_DEPTH`].

use std::collections::BTreeMap;

use rustc_hash::{FxHashMap, FxHashSet};

use super::{Block, Simplifier, extended};
use crate::lia::atom::{Atom, Relation, gcd};
use crate::lia::expr::{Node, NodeId};
use crate::lia::linear::Linear;
use crate::{MAX_DEPTH, Var};

/// The most equations a congruence becomes.
pub(super) const MAX_VALUES: usize = 4;

/// The least odd part of a modulus whose congruence becomes 2 or more equations.
const MIN_ODD: i128 = 64;

/// The most rounds of narrowing the intervals by the inequalities.
const NARROW_ROUNDS: usize = 20;

/// The integers from `low` to `high`, with `None` for an infinite end.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Interval {
	low: Option<i128>,
	high: Option<i128>,
}

/// The intervals of variables, where a variable without one is unbounded.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Intervals(BTreeMap<Var, Interval>);

impl Intervals {
	fn get(&self, var: Var) -> Interval {
		self.0.get(&var).copied().unwrap_or_default()
	}

	/// The interval of `sum a_i * x_i`, an end that overflows taken as infinite.
	fn range(&self, terms: impl IntoIterator<Item = (Var, i128)>) -> Interval {
		let zero = Interval {
			low: Some(0),
			high: Some(0),
		};

		terms.into_iter().fold(zero, |sum, (var, coefficient)| {
			let interval = self.get(var);
			let add = |sum: Option<i128>, end: Option<i128>| {
				sum?.checked_add(coefficient.checked_mul(end?)?)
			};

			if coefficient < 0 {
				Interval {
					low: add(sum.low, interval.high),
					high: add(sum.high, interval.low),
				}
			} else {
				Interval {
					low: add(sum.low, interval.low),
					high: add(sum.high, interval.high),
				}
			}
		})
	}

	/// The intervals narrowed by the `<=` and `=` atoms among `atoms`, or `None`
	/// if that leaves a variable no value.
	fn narrowed<'a>(mut self, atoms: impl IntoIterator<Item = &'a Atom>) -> Option<Intervals> {
		let mut rows = Vec::new();

		for atom in atoms {
			match atom.relation() {
				Relation::Le => rows.push(atom.linear()),
				Relation::Eq => {
					let linear = atom.linear();
					rows.extend(linear.clone().checked_mul(-1));
					rows.push(linear);
				}
				Relation::Ne | Relation::Cong(_) | Relation::Incong(_) => {}
			}
		}

		for _ in 0..NARROW_ROUNDS {
			let mut changed = false;

			for row in &rows {
				for (&var, &coefficient) in &row.terms {
					// `coefficient*var <= -(constant + the least of the other terms)`.
					let others = row.terms.iter().filter(|&(&other, _)| other != var);
					let Some(limit) = self
						.range(others.map(|(&other, &b)| (other, b)))
						.low
						.and_then(|least| least.checked_add(row.constant))
						.and_then(i128::checked_neg)
					else {
						continue;
					};

					let interval = self.0.entry(var).or_default();

					if coefficient > 0 {
						let high = limit.div_euclid(coefficient);
						if interval.high.is_none_or(|old| high < old) {
							interval.high = Some(high);
							changed = true;
						}
					} else if let Some(low) = limit.div_euclid(-coefficient).checked_neg()
						&& interval.low.is_none_or(|old| low > old)
					{
						interval.low = Some(low);
						changed = true;
					}

					if interval
						.low
						.zip(interval.high)
						.is_some_and(|(low, high)| low > high)
					{
						return None;
					}
				}
			}

			if !changed {
				break;
			}
		}

		Some(self)
	}
}

/// Intervals that hold where nodes are rewritten, with the number that equal
/// intervals share in a [`Memo`].
struct Context {
	intervals: Intervals,
	number: usize,
}

/// A node rewritten in the context with `context` as its number.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Visit {
	id: NodeId,
	context: usize,
}

/// The nodes rewritten by one application of the rules, each once per context.
#[derive(Default)]
struct Memo {
	numbers: FxHashMap<Intervals, usize>,
	rewritten: FxHashMap<Visit, NodeId>,
}

impl Memo {
	fn context(&mut self, intervals: Intervals) -> Context {
		let next = self.numbers.len();
		let number = *self.numbers.entry(intervals.clone()).or_insert(next);

		Context { intervals, number }
	}
}

/// A congruence or incongruence among the conjuncts, for the elimination.
struct Congruence {
	index: usize,
	id: NodeId,
	modulus: i128,
}

/// A conjunct and the atom that replaces it.
struct Reduction {
	index: usize,
	id: NodeId,
}

/// How a variable occurs in a formula, for the window rule.
struct Occurrences {
	/// The lcm of the periods of the congruences.
	period: i128,
	/// The cut points of the atoms over the variable alone.
	cut: Option<Cut>,
	/// Whether a growing variable makes an inequality over other variables truer.
	up: bool,
	/// Whether a shrinking variable makes such an inequality truer.
	down: bool,
	/// Whether another atom reads the variable.
	other: bool,
}

/// The values of a variable below `low` and above `high` that keep the atoms over
/// it alone constant.
#[derive(Clone, Copy)]
struct Cut {
	low: i128,
	high: i128,
}

/// A node that holds positively if `positive`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Signed {
	id: NodeId,
	positive: bool,
}

impl Simplifier<'_> {
	/// Applies the rules of this module to the conjuncts of `block`, and whether
	/// one did.
	pub(super) fn bounded(&mut self, block: &mut Block) -> bool {
		// Scope splits a block over a single disjunction, and the rules then run
		// on each part. A bound added here would stop that split.
		if let [conjunct] = block.conjuncts[..]
			&& self.disjuncts(conjunct).is_some()
		{
			return false;
		}

		if block
			.conjuncts
			.iter()
			.any(|&id| self.nodes.depth(id) > MAX_DEPTH)
		{
			return false;
		}

		let conjuncts = self.conjunction(
			&block.conjuncts,
			&Intervals::default(),
			&mut Memo::default(),
		);

		if conjuncts != block.conjuncts {
			block.conjuncts = conjuncts;
			return true;
		}

		self.window(block)
	}

	/// The conjuncts of the conjunction of `ids` with the rules applied, where
	/// `outer` holds.
	fn conjunction(&mut self, ids: &[NodeId], outer: &Intervals, memo: &mut Memo) -> Vec<NodeId> {
		let mut conjuncts = self.conjuncts(ids);
		self.imply(&mut conjuncts);
		let Some(inner) = outer.clone().narrowed(self.atoms(&conjuncts)) else {
			return vec![self.nodes.constant(false)];
		};

		self.eliminate(&mut conjuncts);

		let context = memo.context(inner);
		let mut rewritten = Vec::with_capacity(conjuncts.len());

		for &id in &conjuncts {
			// The atoms that give the intervals stay.
			let kept = matches!(&self.nodes[id], Node::Atom(atom)
				if matches!(atom.relation(), Relation::Le | Relation::Eq));

			let node = if kept {
				id
			} else {
				self.under(id, &context, memo)
			};

			rewritten.push(node);
		}

		let rewritten = self.conjuncts(&rewritten);

		if rewritten
			.iter()
			.any(|&id| self.nodes[id] == Node::Const(false))
		{
			return vec![self.nodes.constant(false)];
		}

		rewritten
	}

	/// The atoms among `ids`.
	fn atoms<'a>(&'a self, ids: &'a [NodeId]) -> impl Iterator<Item = &'a Atom> {
		ids.iter().filter_map(|&id| match &self.nodes[id] {
			Node::Atom(atom) => Some(atom),
			_ => None,
		})
	}

	/// `id` with the rules applied in `context`. A block under `id` stays, since
	/// the blocks are rewritten innermost first.
	fn under(&mut self, id: NodeId, context: &Context, memo: &mut Memo) -> NodeId {
		let visit = Visit {
			id,
			context: context.number,
		};
		if let Some(&rewritten) = memo.rewritten.get(&visit) {
			return rewritten;
		}

		let rewritten = match &self.nodes[id] {
			Node::Const(_) | Node::Bool(_) | Node::Quant { .. } => id,
			Node::Atom(_) => self.decided(id, &context.intervals),
			&Node::Not(inner) => {
				let inner = self.under(inner, context, memo);
				self.nodes.not(inner)
			}
			Node::And(_) => {
				let conjuncts = self.conjunction(&[id], &context.intervals, memo);
				self.nodes.and(conjuncts)
			}
			Node::Or(operands) => {
				let operands = operands.to_vec();
				let rewritten: Vec<NodeId> = operands
					.into_iter()
					.map(|operand| self.under(operand, context, memo))
					.collect();

				self.nodes.or(rewritten)
			}
			&Node::Iff([lhs, rhs]) => {
				let lhs = self.under(lhs, context, memo);
				let rhs = self.under(rhs, context, memo);

				self.nodes.iff(lhs, rhs)
			}
			&Node::Ite([condition, then, otherwise]) => {
				let condition = self.under(condition, context, memo);
				let assumed = self.conjuncts(&[condition]);
				let then = self.branch(then, &assumed, context, memo);
				let negated = self.nodes.not(condition);
				let otherwise = self.branch(otherwise, &[negated], context, memo);

				self.nodes.ite(condition, then, otherwise)
			}
		};

		memo.rewritten.insert(visit, rewritten);

		rewritten
	}

	/// `id` with the rules applied in `context` narrowed by the atoms among
	/// `assumed`.
	fn branch(
		&mut self,
		id: NodeId,
		assumed: &[NodeId],
		context: &Context,
		memo: &mut Memo,
	) -> NodeId {
		match context.intervals.clone().narrowed(self.atoms(assumed)) {
			Some(narrowed) => {
				let narrowed = memo.context(narrowed);
				self.under(id, &narrowed, memo)
			}
			None => self.under(id, context, memo),
		}
	}

	/// The atom `id`, decided or linearized where `intervals` hold.
	fn decided(&mut self, id: NodeId, intervals: &Intervals) -> NodeId {
		let Node::Atom(atom) = &self.nodes[id] else {
			return id;
		};

		// The atom compares `sum` with `constant`.
		let constant = atom.constant();
		let sum = intervals.range(atom.terms());
		let below = sum.high.is_some_and(|high| high < constant);
		let above = sum.low.is_some_and(|low| low > constant);
		let fixed = sum.low == Some(constant) && sum.high == Some(constant);

		let value = match atom.relation() {
			Relation::Le => {
				(sum.high.is_some_and(|high| high <= constant) || above).then_some(!above)
			}
			Relation::Eq => (fixed || below || above).then_some(fixed),
			Relation::Ne => (fixed || below || above).then_some(!fixed),
			Relation::Cong(modulus) => {
				return self.linearized(id, modulus.get(), intervals).unwrap_or(id);
			}
			// An incongruence has the terms and the constant of its negation.
			Relation::Incong(modulus) => {
				return self
					.linearized(id, modulus.get(), intervals)
					.map_or(id, |congruence| self.nodes.not(congruence));
			}
		};

		value.map_or(id, |value| self.nodes.constant(value))
	}

	/// The congruence modulo `modulus` of the terms and the constant of the atom
	/// `id`, as a disjunction of equations where `intervals` hold, or `None` if
	/// it stays.
	fn linearized(&mut self, id: NodeId, modulus: i128, intervals: &Intervals) -> Option<NodeId> {
		let Node::Atom(atom) = &self.nodes[id] else {
			return None;
		};

		let terms: BTreeMap<Var, i128> = atom
			.terms()
			.map(|(var, coefficient)| (var, nearest(coefficient, modulus)))
			.collect();

		let target = atom.constant();
		let sum = intervals.range(terms.iter().map(|(&var, &coefficient)| (var, coefficient)));
		let low = sum.low?;
		let high = sum.high?;
		let first = low.checked_add(target.checked_sub(low)?.rem_euclid(modulus))?;

		if first > high {
			return Some(self.nodes.constant(false));
		}

		if low == high {
			return Some(self.nodes.constant(true));
		}

		let count = high.checked_sub(first)? / modulus + 1;
		if count > MAX_VALUES as i128 || (count > 1 && odd_part(modulus) < MIN_ODD) {
			return None;
		}

		let equations = (0..count)
			.map(|step| {
				// `step*modulus` is at most `high - first`.
				let linear = Linear {
					terms: terms.clone(),
					constant: (first + step * modulus).checked_neg()?,
				};

				self.nodes.atom(&linear, Relation::Eq)
			})
			.collect::<Option<Vec<NodeId>>>()?;

		Some(self.nodes.or(equations))
	}

	/// Reduces the congruences among `conjuncts` by each other while that drops
	/// variables.
	fn eliminate(&mut self, conjuncts: &mut [NodeId]) {
		while let Some(reduction) = self.reduction(conjuncts) {
			conjuncts[reduction.index] = reduction.id;
		}
	}

	/// A congruence among `conjuncts` reduced by another to drop a variable.
	fn reduction(&mut self, conjuncts: &[NodeId]) -> Option<Reduction> {
		let congruences: Vec<Congruence> = conjuncts
			.iter()
			.enumerate()
			.filter_map(|(index, &id)| match &self.nodes[id] {
				Node::Atom(atom) => match atom.relation() {
					Relation::Cong(modulus) | Relation::Incong(modulus) => Some(Congruence {
						index,
						id,
						modulus: modulus.get(),
					}),
					_ => None,
				},
				_ => None,
			})
			.collect();

		for pivot in &congruences {
			let Node::Atom(atom) = &self.nodes[pivot.id] else {
				continue;
			};

			if !matches!(atom.relation(), Relation::Cong(_)) {
				continue;
			}

			let pivot_linear = atom.linear();

			for target in &congruences {
				if target.index == pivot.index {
					continue;
				}

				// `scale*p = 0 (mod n)` holds where p does.
				let modulus = target.modulus;
				let scale = modulus / gcd_i128(pivot.modulus, modulus);
				let Some(lifted) = pivot_linear.clone().checked_mul(scale) else {
					continue;
				};

				let Node::Atom(atom) = &self.nodes[target.id] else {
					continue;
				};

				let relation = atom.relation();
				let width = atom.terms().count();
				let target_linear = atom.linear();

				for (&var, &a) in &lifted.terms {
					let a = a.rem_euclid(modulus);
					let b = target_linear.terms.get(&var).copied().unwrap_or(0);
					let common = gcd_i128(a, modulus);

					if b == 0 || b % common != 0 || common == modulus {
						continue;
					}

					// `factor*a = b (mod n)`, so `r - factor*scale*p` drops var.
					let Some(factor) = extended(a / common, modulus / common)
						.and_then(|bezout| bezout.x.checked_mul(b / common))
					else {
						continue;
					};

					let factor = factor.rem_euclid(modulus / common);
					let Some(reduced) = lifted
						.clone()
						.checked_mul(-factor)
						.and_then(|product| target_linear.clone().checked_add(&product))
						.and_then(|linear| self.nodes.atom(&linear, relation))
					else {
						continue;
					};

					let fewer = match &self.nodes[reduced] {
						Node::Atom(atom) => atom.terms().count() < width,
						_ => true,
					};

					if fewer {
						return Some(Reduction {
							index: target.index,
							id: reduced,
						});
					}
				}
			}
		}

		None
	}

	/// Adds the window bounds of the variables of `block` if a rule then fires,
	/// and whether it did.
	fn window(&mut self, block: &mut Block) -> bool {
		let intervals = Intervals::default()
			.narrowed(self.atoms(&block.conjuncts))
			.unwrap_or_default();

		let mut added = Vec::new();

		for &var in &block.vars {
			let mut occurrences = Occurrences {
				period: 1,
				cut: None,
				up: false,
				down: false,
				other: false,
			};
			let mut seen = FxHashSet::default();

			for &id in &block.conjuncts {
				let signed = Signed { id, positive: true };
				self.occurrences(signed, var, &mut occurrences, &mut seen);
			}

			let Some(cut) = occurrences.cut else {
				continue;
			};

			if occurrences.other || occurrences.period == 1 {
				continue;
			}

			let interval = intervals.get(var);

			if !occurrences.up
				&& let Some(top) = cut.high.checked_add(occurrences.period)
				&& interval.high.is_none_or(|high| high > top)
				&& let Some(linear) = at_most(var, top)
			{
				added.extend(self.nodes.atom(&linear, Relation::Le));
			}

			if !occurrences.down
				&& let Some(bottom) = cut.low.checked_sub(occurrences.period)
				&& interval.low.is_none_or(|low| low < bottom)
			{
				added.extend(self.nodes.atom(&at_least(var, bottom), Relation::Le));
			}
		}

		if added.is_empty() {
			return false;
		}

		let bounded: Vec<NodeId> = block.conjuncts.iter().copied().chain(added).collect();
		let rewritten = self.conjunction(&bounded, &Intervals::default(), &mut Memo::default());
		// A bound that implication drops again is no change.
		if rewritten == self.conjuncts(&bounded) || rewritten == block.conjuncts {
			return false;
		}

		block.conjuncts = rewritten;

		true
	}

	/// Records how `var` occurs in `signed`.
	fn occurrences(
		&self,
		signed: Signed,
		var: Var,
		occurrences: &mut Occurrences,
		seen: &mut FxHashSet<Signed>,
	) {
		if occurrences.other || !seen.insert(signed) {
			return;
		}

		let both = |id| [true, false].map(|positive| Signed { id, positive });

		match &self.nodes[signed.id] {
			Node::Const(_) | Node::Bool(_) => {}
			Node::Atom(atom) => occurrences.atom(atom, var, signed.positive),
			&Node::Not(inner) => {
				let inner = Signed {
					id: inner,
					positive: !signed.positive,
				};
				self.occurrences(inner, var, occurrences, seen);
			}
			Node::And(operands) | Node::Or(operands) => {
				for &id in operands {
					let operand = Signed { id, ..signed };
					self.occurrences(operand, var, occurrences, seen);
				}
			}
			&Node::Iff([lhs, rhs]) => {
				for side in both(lhs).into_iter().chain(both(rhs)) {
					self.occurrences(side, var, occurrences, seen);
				}
			}
			&Node::Ite([condition, then, otherwise]) => {
				let branches = [then, otherwise].map(|id| Signed { id, ..signed });
				for part in both(condition).into_iter().chain(branches) {
					self.occurrences(part, var, occurrences, seen);
				}
			}
			Node::Quant { vars, body, .. } => {
				if !vars.contains(&var) {
					let body = Signed {
						id: *body,
						..signed
					};
					self.occurrences(body, var, occurrences, seen);
				}
			}
		}
	}
}

impl Occurrences {
	fn cut(&mut self, low: i128, high: i128) {
		let cut = self.cut.get_or_insert(Cut { low, high });
		cut.low = cut.low.min(low);
		cut.high = cut.high.max(high);
	}

	/// Records how `var` occurs in `atom`, which holds positively if `positive`.
	fn atom(&mut self, atom: &Atom, var: Var, positive: bool) {
		let coefficient = atom.coefficient(var);
		if coefficient == 0 {
			return;
		}

		// The atom compares `coefficient*var + rest` with `constant`.
		let constant = atom.constant();
		let alone = atom.terms().count() == 1;

		match atom.relation() {
			Relation::Cong(modulus) | Relation::Incong(modulus) => {
				let modulus = modulus.get();
				let period = modulus / gcd_i128(coefficient, modulus);
				let lcm = (self.period / gcd_i128(self.period, period)).checked_mul(period);

				match lcm {
					Some(lcm) => self.period = lcm,
					None => self.other = true,
				}
			}
			// `coefficient*var <= constant` changes at the floor or the ceiling
			// of `constant / coefficient`.
			Relation::Le if alone && coefficient > 0 => {
				let edge = constant.div_euclid(coefficient);
				self.cut(edge + 1, edge);
			}
			Relation::Le if alone => {
				let edge = -(constant.div_euclid(-coefficient));
				self.cut(edge, edge - 1);
			}
			Relation::Eq | Relation::Ne if alone => {
				if constant % coefficient == 0 {
					let value = constant / coefficient;
					self.cut(value, value);
				}
			}
			Relation::Le if (coefficient > 0) == positive => self.down = true,
			Relation::Le => self.up = true,
			Relation::Eq | Relation::Ne => self.other = true,
		}
	}
}

/// `var - value <= 0`, or `None` if `-value` overflows.
fn at_most(var: Var, value: i128) -> Option<Linear> {
	Some(Linear {
		terms: [(var, 1)].into(),
		constant: value.checked_neg()?,
	})
}

/// `value - var <= 0`.
fn at_least(var: Var, value: i128) -> Linear {
	Linear {
		terms: [(var, -1)].into(),
		constant: value,
	}
}

/// The representative of `a` modulo `m` closest to 0.
fn nearest(a: i128, m: i128) -> i128 {
	let a = a.rem_euclid(m);
	if a > m - a { a - m } else { a }
}

/// `m` without its factors 2.
fn odd_part(m: i128) -> i128 {
	m >> m.trailing_zeros()
}

/// The gcd of `a` and `b`, one of which is positive.
fn gcd_i128(a: i128, b: i128) -> i128 {
	i128::try_from(gcd(a.unsigned_abs(), b.unsigned_abs())).expect("at most the positive input")
}
