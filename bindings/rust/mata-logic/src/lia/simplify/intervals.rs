//! Rules on the intervals that the `<=` and `=` atoms among the conjuncts of a
//! block give its variables, each atom narrowed by the others. Each rewrite is
//! an equivalence where those atoms hold, except Window, which keeps a model.
//!
//! A node is rewritten once per context, the intervals that hold where it
//! occurs, so a node shared by several contexts can split into several. If the
//! rules leave the block with more nodes than it had, they run again with each
//! compound node in the outermost context, as a dataflow analysis joins paths.
//! Every other context narrows that one, so the rewrite is still an
//! equivalence where its own context holds. Atoms keep their own contexts.
//!
//! - Decide. An atom that the intervals decide becomes a constant; empty
//!   intervals make the block false. In `ite(c, a, b)`, `a` also has the atoms
//!   of `c`, and `b` has `not c` if that is an atom.
//! - Linearize. `t = c (mod m)` with `t` in `[L, U]` becomes
//!   `t = v_1 or ... or t = v_n` over the `v_i` in `[L, U]` with
//!   `v_i = c (mod m)`, if `n <= MAX_VALUES`, and `n <= 1` unless the odd part
//!   of m, the states a congruence keeps, is at least [`MIN_ODD`]. The
//!   coefficients of `t` are taken modulo m closest to 0, for the narrowest
//!   `[L, U]`.
//! - Eliminate. For congruences `p = 0 (mod m)` and `r = 0 (mod n)` (or an
//!   incongruence r), r becomes `r - k*c*p = 0 (mod n)` with
//!   `c = n / gcd(m, n)`, so that `c*p = 0 (mod n)`, and k cancelling a
//!   variable of r.
//! - Window. An x with congruence period `P > 1`, atoms over x alone constant
//!   above U, and other atoms only inequalities not truer as x grows, gets
//!   `x <= U + P` (a model with a larger x stays one with `x - P`); the same
//!   downwards. Tried once the other rules stop, kept only if one then fires.
//!
//! Atom windows are no rule but the last step before a query is built. Each
//! [heavy](Atom::is_heavy) atom gets the intervals that the light atoms of its
//! conjunctions give as its window, in an ite branch also those of the
//! condition, without those of the variables of a quantifier between. Only
//! light atoms give intervals, so no window rests on another.
//!
//! The rules recurse, so like the builder they skip a block with a conjunct
//! deeper than [`MAX_DEPTH`](crate::MAX_DEPTH).

use std::collections::BTreeMap;

use num_integer::{div_ceil, div_floor, gcd};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{Block, Signed, Simplifier, extended};
use crate::Var;
use crate::lia::atom::{Atom, Interval, Relation, nearest};
use crate::lia::expr::{Node, NodeId};
use crate::lia::linear::Linear;

/// The most equations a congruence becomes.
pub(super) const MAX_VALUES: usize = 4;

/// The least odd part of a modulus whose congruence becomes 2 or more equations.
const MIN_ODD: i128 = 64;

/// The most rounds of narrowing the intervals by the inequalities.
const NARROW_ROUNDS: usize = 20;

/// The intervals of variables, where a variable without one is unbounded.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
struct Intervals(BTreeMap<Var, Interval>);

impl Intervals {
	fn get(&self, var: Var) -> Interval {
		self.0.get(&var).copied().unwrap_or_default()
	}

	/// The interval of `sum a_i * x_i`, an end that overflows taken as infinite.
	fn range(&self, terms: impl IntoIterator<Item = (Var, i128)>) -> Interval {
		Interval::sum(
			terms
				.into_iter()
				.map(|(var, coefficient)| (coefficient, self.get(var))),
		)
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
						let high = div_floor(limit, coefficient);
						if interval.high.is_none_or(|old| high < old) {
							interval.high = Some(high);
							changed = true;
						}
					} else {
						let low = div_ceil(limit, coefficient);
						if interval.low.is_none_or(|old| low > old) {
							interval.low = Some(low);
							changed = true;
						}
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
	/// Whether compound nodes are rewritten in the first context, the
	/// outermost, instead of their own.
	joined: bool,
	/// The intervals of the first context.
	first: Intervals,
}

impl Memo {
	fn context(&mut self, intervals: Intervals) -> Context {
		if self.numbers.is_empty() {
			self.first = intervals.clone();
		}

		let next = self.numbers.len();
		let number = *self.numbers.entry(intervals.clone()).or_insert(next);

		Context { intervals, number }
	}
}

/// A congruence or incongruence among the conjuncts, for the elimination.
struct Congruence {
	index: usize,
	linear: Linear,
	relation: Relation,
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

impl Simplifier<'_> {
	/// Applies the rules of this module to the conjuncts of `block`, and whether
	/// one did.
	pub(super) fn intervals(&mut self, block: &mut Block) -> bool {
		// Scope splits a block over a single disjunction, and the rules then run
		// on each part. A bound added here would stop that split.
		if let [conjunct] = block.conjuncts[..]
			&& self.disjuncts(conjunct).is_some()
		{
			return false;
		}

		if self.is_deep(block) {
			return false;
		}

		let mut conjuncts = self.conjunction(
			&block.conjuncts,
			&Intervals::default(),
			&mut Memo::default(),
		);

		if conjuncts != block.conjuncts
			&& self.nodes.size(&conjuncts) > self.nodes.size(&block.conjuncts)
		{
			let mut joined = Memo {
				joined: true,
				..Memo::default()
			};

			conjuncts = self.conjunction(&block.conjuncts, &Intervals::default(), &mut joined);
		}

		if conjuncts != block.conjuncts {
			block.conjuncts = conjuncts;
			return true;
		}

		self.window(block)
	}

	/// The conjuncts of the conjunction of `ids` with the rules applied, where
	/// `outer` holds.
	fn conjunction(&mut self, ids: &[NodeId], outer: &Intervals, memo: &mut Memo) -> Vec<NodeId> {
		let conjuncts = self.conjuncts(ids);
		let mut conjuncts = self.imply(&conjuncts);
		let Some(inner) = outer.clone().narrowed(self.atoms(&conjuncts)) else {
			return vec![self.nodes.constant(false)];
		};

		self.eliminate(&mut conjuncts);

		let context = memo.context(inner);
		let mut rewritten = Vec::with_capacity(conjuncts.len());

		for &id in &conjuncts {
			// The atoms that give the intervals stay.
			let node = if is_constraint(&self.nodes[id]) {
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

		let compound = matches!(
			self.nodes[id],
			Node::Not(_) | Node::And(_) | Node::Or(_) | Node::Iff(_) | Node::Ite(_)
		);

		if memo.joined && compound && context.number != 0 {
			let first = memo.context(memo.first.clone());
			let rewritten = self.under(id, &first, memo);
			memo.rewritten.insert(visit, rewritten);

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

	/// `ids` with a window on each heavy atom.
	pub(super) fn windowed(&mut self, ids: &[NodeId]) -> Vec<NodeId> {
		self.windowed_conjunction(ids, &Intervals::default(), &mut Memo::default())
	}

	/// The variables that the `<=` and `=` atoms among `ids` confine to at most
	/// two values, none if they leave a variable no value.
	pub(super) fn two_valued(&self, ids: &[NodeId]) -> FxHashSet<Var> {
		let Some(intervals) = Intervals::default().narrowed(self.atoms(ids)) else {
			return FxHashSet::default();
		};

		intervals
			.0
			.into_iter()
			.filter(|(_, interval)| {
				interval
					.low
					.zip(interval.high)
					.and_then(|(low, high)| high.checked_sub(low))
					.is_some_and(|width| width <= 1)
			})
			.map(|(var, _)| var)
			.collect()
	}

	/// The conjuncts `ids` with windows, where `outer` holds.
	fn windowed_conjunction(
		&mut self,
		ids: &[NodeId],
		outer: &Intervals,
		memo: &mut Memo,
	) -> Vec<NodeId> {
		let light = self.atoms(ids).filter(|atom| !atom.is_heavy());
		let Some(inner) = outer.clone().narrowed(light) else {
			return ids.to_vec();
		};

		let context = memo.context(inner);

		ids.iter()
			.map(|&id| self.windowed_node(id, &context, memo))
			.collect()
	}

	/// `id` with windows in `context`.
	fn windowed_node(&mut self, id: NodeId, context: &Context, memo: &mut Memo) -> NodeId {
		let visit = Visit {
			id,
			context: context.number,
		};
		if let Some(&rewritten) = memo.rewritten.get(&visit) {
			return rewritten;
		}

		let rewritten = match &self.nodes[id] {
			Node::Atom(atom) if atom.is_heavy() => {
				self.nodes.windowed(id, |var| context.intervals.get(var))
			}
			Node::Const(_) | Node::Bool(_) | Node::Atom(_) => id,
			&Node::Not(inner) => {
				let inner = self.windowed_node(inner, context, memo);
				self.nodes.not(inner)
			}
			Node::And(operands) => {
				let operands = operands.to_vec();
				let conjuncts = self.windowed_conjunction(&operands, &context.intervals, memo);

				self.nodes.and(conjuncts)
			}
			Node::Or(operands) => {
				let operands = operands.to_vec();
				let rewritten: Vec<NodeId> = operands
					.into_iter()
					.map(|operand| self.windowed_node(operand, context, memo))
					.collect();

				self.nodes.or(rewritten)
			}
			&Node::Iff([lhs, rhs]) => {
				let lhs = self.windowed_node(lhs, context, memo);
				let rhs = self.windowed_node(rhs, context, memo);

				self.nodes.iff(lhs, rhs)
			}
			&Node::Ite([condition, then, otherwise]) => {
				let windowed = self.windowed_node(condition, context, memo);
				let holds = self.conjuncts(&[condition]);
				let negated = self.nodes.not(condition);
				let fails = self.conjuncts(&[negated]);
				let then = self.windowed_branch(then, &holds, context, memo);
				let otherwise = self.windowed_branch(otherwise, &fails, context, memo);

				self.nodes.ite(windowed, then, otherwise)
			}
			&Node::Quant {
				quantifier,
				ref vars,
				body,
			} => {
				let vars = vars.clone();
				let mut intervals = context.intervals.clone();
				intervals.0.retain(|var, _| !vars.contains(var));
				let inner = memo.context(intervals);
				let body = self.windowed_node(body, &inner, memo);

				self.nodes.quantifier(quantifier, vars, body)
			}
		};

		memo.rewritten.insert(visit, rewritten);

		rewritten
	}

	/// `id` with windows in `context` narrowed by the light atoms among
	/// `assumed`.
	fn windowed_branch(
		&mut self,
		id: NodeId,
		assumed: &[NodeId],
		context: &Context,
		memo: &mut Memo,
	) -> NodeId {
		let light = self.atoms(assumed).filter(|atom| !atom.is_heavy());

		match context.intervals.clone().narrowed(light) {
			Some(narrowed) => {
				let narrowed = memo.context(narrowed);
				self.windowed_node(id, &narrowed, memo)
			}
			None => self.windowed_node(id, context, memo),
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
			Relation::Cong(modulus) | Relation::Incong(modulus) => {
				let range = intervals.range(nearest_terms(atom, modulus.get()));
				return self.linearized(id, range).unwrap_or(id);
			}
		};

		value.map_or(id, |value| self.nodes.constant(value))
	}

	/// The congruence `id` as a disjunction of equations, or the incongruence
	/// `id` as its negation, where its [nearest terms](nearest_terms) sum to a
	/// value in `range`, or `None` if it stays.
	pub(super) fn linearized(&mut self, id: NodeId, range: Interval) -> Option<NodeId> {
		let Node::Atom(atom) = &self.nodes[id] else {
			return None;
		};

		// An incongruence has the terms and the constant of its negation.
		let (modulus, holds) = match atom.relation() {
			Relation::Cong(modulus) => (modulus.get(), true),
			Relation::Incong(modulus) => (modulus.get(), false),
			Relation::Eq | Relation::Ne | Relation::Le => return None,
		};

		let terms: BTreeMap<Var, i128> = nearest_terms(atom, modulus).collect();
		let target = atom.constant();
		let low = range.low?;
		let high = range.high?;
		let first = low.checked_add(target.checked_sub(low)?.rem_euclid(modulus))?;

		let congruence = if first > high {
			self.nodes.constant(false)
		} else if low == high {
			self.nodes.constant(true)
		} else {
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

			self.nodes.or(equations)
		};

		Some(self.nodes.equal_to(congruence, holds))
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
					relation @ (Relation::Cong(modulus) | Relation::Incong(modulus)) => {
						Some(Congruence {
							index,
							linear: atom.linear(),
							relation,
							modulus: modulus.get(),
						})
					}
					_ => None,
				},
				_ => None,
			})
			.collect();

		let pivots = congruences
			.iter()
			.filter(|pivot| matches!(pivot.relation, Relation::Cong(_)));

		for pivot in pivots {
			for target in &congruences {
				if target.index == pivot.index {
					continue;
				}

				// `scale*p = 0 (mod n)` holds where p does.
				let modulus = target.modulus;
				let scale = modulus / gcd(pivot.modulus, modulus);
				let Some(lifted) = pivot.linear.clone().checked_mul(scale) else {
					continue;
				};

				for (&var, &a) in &lifted.terms {
					let a = a.rem_euclid(modulus);
					let b = target.linear.terms.get(&var).copied().unwrap_or(0);
					let common = gcd(a, modulus);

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
						.and_then(|product| target.linear.clone().checked_add(&product))
						.and_then(|linear| self.nodes.atom(&linear, target.relation))
					else {
						continue;
					};

					let fewer = match &self.nodes[reduced] {
						Node::Atom(atom) => atom.terms().count() < target.linear.terms.len(),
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
		// Only a congruence or an incongruence gives a variable a period above 1.
		if !block.conjuncts.iter().any(|&id| self.nodes.is_modular(id)) {
			return false;
		}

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
				&& let Some(linear) = minus(var, top)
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
				let period = modulus / gcd(coefficient, modulus);
				let lcm = (self.period / gcd(self.period, period)).checked_mul(period);

				match lcm {
					Some(lcm) => self.period = lcm,
					None => self.other = true,
				}
			}
			// `coefficient*var <= constant` changes at the floor or the ceiling
			// of `constant / coefficient`.
			Relation::Le if alone && coefficient > 0 => {
				let edge = div_floor(constant, coefficient);
				self.cut(edge + 1, edge);
			}
			Relation::Le if alone => {
				let edge = div_ceil(constant, coefficient);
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

/// Whether `node` is a `<=` or `=` atom, one that gives intervals.
pub(super) fn is_constraint(node: &Node) -> bool {
	matches!(node, Node::Atom(atom) if matches!(atom.relation(), Relation::Le | Relation::Eq))
}

/// The terms of `atom` with their coefficients taken modulo `modulus` closest
/// to 0.
pub(super) fn nearest_terms(atom: &Atom, modulus: i128) -> impl Iterator<Item = (Var, i128)> {
	atom.terms()
		.map(move |(var, coefficient)| (var, nearest(coefficient, modulus)))
}

/// `var - value`, or `None` if `-value` overflows.
pub(super) fn minus(var: Var, value: i128) -> Option<Linear> {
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

/// `m` without its factors 2.
fn odd_part(m: i128) -> i128 {
	m >> m.trailing_zeros()
}
