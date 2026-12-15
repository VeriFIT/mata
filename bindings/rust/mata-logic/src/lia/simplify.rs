//! Variable elimination on quantifier blocks before a query, and the recipes
//! that give the eliminated variables of the top block their model values.
//!
//! A query decides the top block `exists V. phi`, V the free variables of `phi`
//! and those of the opened top existentials. Every block, innermost first, is
//! rewritten on the conjuncts of its matrix (`forall B. psi` as
//! `not exists B. not psi`) until no rule applies.
//!
//! - Bools. A literal `b` or `not b`, or a definition `b <=> psi` with psi
//!   quantifier-free and not reading `b`, replaces `b`; a `b` of one polarity
//!   becomes that constant.
//! - Unit. `x + t = 0` or `-x + t = 0`, x bound, replaces x by `-t` or `t`;
//!   skipped on capture (a quantifier in the other conjuncts binds x or a
//!   variable of t), on overflow, or if an atom gets too wide.
//! - Divisibility. `k_1*b_1 + ... + k_n*b_n + t REL 0` with no other conjunct
//!   reading the bound `b_j`, `g = gcd(k_1, ..., k_n)`, becomes
//!   `t = 0 (mod g)` for `=`, `t = 0 (mod gcd(g, m))` for a congruence modulo m,
//!   and true otherwise (Bezout).
//! - Implied congruence. Once the rules stop on an inner `exists`, an equation
//!   `k_1*b_1 + ... + k_n*b_n + t = 0` whose bound `b_j` other conjuncts also
//!   read adds the conjunct `t = 0 (mod g)`, or `t = 0 (mod gcd(g, m))` for a
//!   congruence modulo m. It reads only free variables, so it moves out, where
//!   a universal `u` with a coefficient that g does not divide refutes it. Not
//!   on a forall, where it would be a disjunct.
//! - Crossing and Fourier-Motzkin, in [`bounds`].
//! - Series reduction, in [`monotone`].
//! - The infinite test point, in [`limit`].
//! - Assumption. Each atom conjunct is assumed true in the other conjuncts;
//!   `a and not a` is false.
//! - Intervals, in [`intervals`], with implication, in [`imply`].
//! - LP bounds, in [`lp`].
//!
//! An inner block first loses the disjuncts that all its conjuncts share, in
//! [`factor`]. Then its Ints go by test points if all of them do, in
//! [`points`], and the block is miniscoped, in [`scope`]. The top block gets
//! none of these, as its variables are opened.
//!
//! A block equal to an earlier one up to renaming its variables in order gets
//! the earlier result, so equal blocks are rewritten once and a block and the
//! negation of its copy contradict.
//!
//! A variable eliminated from the top block leaves a [`Recipe`] that computes
//! its value from the others. The recipes run last first.

mod bounds;
mod factor;
mod imply;
mod intervals;
mod limit;
mod lp;
mod monotone;
mod points;
mod scope;

use std::collections::BTreeSet;

use num_bigint::BigInt;
use num_integer::{Integer, div_ceil, div_floor, gcd};
use rustc_hash::{FxHashMap, FxHashSet};

use self::bounds::Bounds;
use self::limit::Limit;
use super::atom::{Atom, Modulus, Relation, nearest};
use super::expr::{Node, NodeId, Nodes, Occurrence, Quantifier};
use super::linear::Linear;
use crate::{MAX_DEPTH, Var};

/// How to compute the values of variables that a rule removed from the top block.
pub(crate) enum Recipe {
	/// `var = term`.
	Term { var: Var, term: Linear },
	/// Values of the variables of `own`, whose constant is 0, that make
	/// `own + rest relation 0` hold.
	Solve {
		own: Linear,
		rest: Linear,
		relation: Relation,
	},
	/// A value of a variable within bounds.
	Bounds(Bounds),
	/// The Bool `var` is the value of the quantifier-free `formula`.
	Bool { var: Var, formula: NodeId },
	/// A value of a variable toward an infinity.
	Limit(Limit),
}

/// The top block after the rules, with the recipes of the variables they removed.
pub(crate) struct Simplified {
	pub(crate) conjuncts: Vec<NodeId>,
	pub(crate) recipes: Vec<Recipe>,
}

/// A block `exists vars. conjuncts` under rewriting.
#[derive(Clone)]
struct Block {
	vars: BTreeSet<Var>,
	conjuncts: Vec<NodeId>,
}

/// The positions of the conjuncts of a block that read each of its variables,
/// ascending.
#[derive(Default)]
struct Uses(FxHashMap<Var, Vec<usize>>);

impl Uses {
	/// The positions of the conjuncts that read `var`.
	fn of(&self, var: Var) -> &[usize] {
		self.0.get(&var).map_or(&[], Vec::as_slice)
	}
}

/// A node that holds positively if `positive`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Signed {
	id: NodeId,
	positive: bool,
}

/// A block `quantifier vars. body` and what the rules made of it.
struct Rewritten {
	vars: Box<[Var]>,
	body: NodeId,
	result: NodeId,
}

/// Rewrites the blocks of formulas, each node once.
struct Simplifier<'a> {
	nodes: &'a mut Nodes,
	done: FxHashMap<NodeId, NodeId>,
	free: FxHashMap<NodeId, BTreeSet<Var>>,
	/// The Bool occurrences of the nodes seen so far.
	occurrences: FxHashMap<NodeId, FxHashMap<Var, Occurrence>>,
	/// The [implied](Simplifier::imply) conjuncts of each list of conjuncts.
	implied: FxHashMap<Vec<NodeId>, Vec<NodeId>>,
	/// The blocks rewritten so far, by quantifier, number of variables and
	/// [`shape`](Nodes::shape).
	blocks: FxHashMap<(Quantifier, usize, u64), Vec<Rewritten>>,
}

/// `root` with its blocks rewritten.
pub(crate) fn formula(nodes: &mut Nodes, root: NodeId) -> NodeId {
	Simplifier::new(nodes).node(root)
}

/// The top block over `vars` and `conjuncts` after the rules, `conjuncts` itself
/// if nothing changed.
pub(crate) fn top(nodes: &mut Nodes, conjuncts: &[NodeId], vars: &[Var]) -> Simplified {
	let mut simplifier = Simplifier::new(nodes);
	let rewritten: Vec<NodeId> = conjuncts.iter().map(|&id| simplifier.node(id)).collect();
	let mut block = Block {
		vars: vars.iter().copied().collect(),
		conjuncts: simplifier.conjuncts(&rewritten),
	};

	let mut recipes = Vec::new();
	let fired = simplifier.rules(&mut block, &mut recipes, true);

	let conjuncts = if fired || rewritten != conjuncts {
		block.conjuncts
	} else {
		rewritten
	};

	Simplified { conjuncts, recipes }
}

/// `conjuncts` with a window on each heavy atom, for a query.
pub(crate) fn windowed(nodes: &mut Nodes, conjuncts: &[NodeId]) -> Vec<NodeId> {
	Simplifier::new(nodes).windowed(conjuncts)
}

/// The variables that the inequalities and equations among `conjuncts` confine
/// to at most two values, none if they have no solution.
pub(crate) fn two_valued(nodes: &mut Nodes, conjuncts: &[NodeId]) -> FxHashSet<Var> {
	Simplifier::new(nodes).two_valued(conjuncts)
}

/// Adds the variables that `recipes` removed to `values`, which holds the rest.
///
/// # Errors
///
/// A variable whose value overflows.
pub(crate) fn reconstruct(
	nodes: &Nodes,
	recipes: &[Recipe],
	values: &mut FxHashMap<Var, i128>,
) -> Result<(), Var> {
	for recipe in recipes.iter().rev() {
		match recipe {
			Recipe::Term { var, term } => {
				let value = eval(term, values).ok_or(*var)?;
				values.insert(*var, value);
			}
			Recipe::Solve {
				own,
				rest,
				relation,
			} => {
				let first = *own.terms.keys().next().expect("a removed variable");
				let found = eval(rest, values)
					.and_then(i128::checked_neg)
					.and_then(|target| solve(own, target, *relation))
					.ok_or(first)?;

				values.extend(own.terms.keys().copied().zip(found));
			}
			Recipe::Bounds(bounds) => {
				let value = bounds.value(values).ok_or(bounds.var)?;
				values.insert(bounds.var, value);
			}
			&Recipe::Bool { var, formula } => {
				let value = nodes
					.eval(
						formula,
						&|var| values.get(&var).copied(),
						&FxHashSet::default(),
					)
					.ok_or(var)?;

				values.insert(var, i128::from(value));
			}
			Recipe::Limit(limit) => {
				let value = limit.value(nodes, values).ok_or(limit.var)?;
				values.insert(limit.var, value);
			}
		}
	}

	Ok(())
}

/// The value of `linear`, or `None` if it overflows.
fn eval(linear: &Linear, values: &FxHashMap<Var, i128>) -> Option<i128> {
	linear
		.terms
		.iter()
		.try_fold(linear.constant, |sum, (var, &coefficient)| {
			let value = values.get(var).expect("a variable of the top block");
			sum.checked_add(coefficient.checked_mul(*value)?)
		})
}

/// Values of the variables of `own`, in order, that meet `own relation target`,
/// or `None` if none fits 128 bits. For a congruence modulo m, each value is the
/// representative closest to 0.
fn solve(own: &Linear, target: i128, relation: Relation) -> Option<Vec<i128>> {
	let coefficients: Vec<i128> = own.terms.values().copied().collect();
	let mut values = vec![0; coefficients.len()];
	let first = coefficients[0];

	match relation {
		// `a*b <= target` from the floor of `target / a` down for a positive a,
		// from its ceiling up for a negative a.
		Relation::Le if first > 0 => values[0] = div_floor(target, first),
		Relation::Le => values[0] = div_ceil(target, first),
		Relation::Ne => values[0] = i128::from(target == 0),
		// The coefficients of a congruence are below the modulus and not 0.
		Relation::Incong(modulus) => values[0] = i128::from(target.rem_euclid(modulus.get()) == 0),
		Relation::Eq | Relation::Cong(_) => {
			// A congruence needs only residues, so its products are taken modulo m.
			let product = |value: i128, factor: i128| match relation {
				Relation::Cong(modulus) => {
					let residue = (BigInt::from(value) * factor).mod_floor(&modulus.get().into());
					Some(i128::try_from(residue).expect("below the modulus"))
				}
				_ => value.checked_mul(factor),
			};

			// Bezout coefficients with `sum a*value = g`, the gcd of the
			// coefficients and of the modulus.
			let mut g = 0;

			for (index, &coefficient) in coefficients.iter().enumerate() {
				let bezout = extended(g, coefficient)?;
				for value in &mut values[..index] {
					*value = product(*value, bezout.x)?;
				}

				values[index] = bezout.y;
				g = bezout.value;
			}

			if let Relation::Cong(modulus) = relation {
				let bezout = extended(g, modulus.get())?;
				for value in &mut values {
					*value = product(*value, bezout.x)?;
				}

				g = bezout.value;
			}

			if target % g != 0 {
				return None;
			}

			for value in &mut values {
				*value = product(*value, target / g)?;
			}

			if let Relation::Cong(modulus) = relation {
				for value in &mut values {
					*value = nearest(*value, modulus.get());
				}
			}
		}
	}

	Some(values)
}

/// `value = a*x + b*y` for the inputs `a` and `b` of [`extended`].
#[derive(Clone, Copy)]
struct Bezout {
	value: i128,
	x: i128,
	y: i128,
}

impl Bezout {
	/// `self - quotient*other`, or `None` on overflow.
	fn minus(self, quotient: i128, other: Bezout) -> Option<Bezout> {
		let minus = |own: i128, other: i128| own.checked_sub(quotient.checked_mul(other)?);

		Some(Bezout {
			value: minus(self.value, other.value)?,
			x: minus(self.x, other.x)?,
			y: minus(self.y, other.y)?,
		})
	}
}

/// The gcd of `a` and `b` with its Bezout coefficients, or `None` on overflow.
fn extended(a: i128, b: i128) -> Option<Bezout> {
	let mut previous = Bezout {
		value: a,
		x: 1,
		y: 0,
	};
	let mut current = Bezout {
		value: b,
		x: 0,
		y: 1,
	};

	while current.value != 0 {
		let quotient = previous.value.div_euclid(current.value);
		let next = previous.minus(quotient, current)?;
		previous = current;
		current = next;
	}

	if previous.value < 0 {
		return Some(Bezout {
			value: previous.value.checked_neg()?,
			x: previous.x.checked_neg()?,
			y: previous.y.checked_neg()?,
		});
	}

	Some(previous)
}

impl<'a> Simplifier<'a> {
	fn new(nodes: &'a mut Nodes) -> Simplifier<'a> {
		Simplifier {
			nodes,
			done: FxHashMap::default(),
			free: FxHashMap::default(),
			occurrences: FxHashMap::default(),
			implied: FxHashMap::default(),
			blocks: FxHashMap::default(),
		}
	}

	/// `root` with its blocks rewritten.
	fn node(&mut self, root: NodeId) -> NodeId {
		for id in self
			.nodes
			.post_order_undone(root, |id| self.done.contains_key(&id))
		{
			let node = match &self.nodes[id] {
				&Node::Quant {
					quantifier,
					ref vars,
					body,
				} => {
					let vars = vars.clone();
					self.shared(quantifier, vars, self.done[&body])
				}
				_ => self.nodes.remapped(id, |child| self.done[&child]),
			};

			self.done.insert(id, node);
		}

		self.done[&root]
	}

	/// The block `quantifier vars. body` after the rules and miniscoping, or the
	/// result of an earlier block that it renames.
	fn shared(&mut self, quantifier: Quantifier, vars: Box<[Var]>, body: NodeId) -> NodeId {
		let key = (quantifier, vars.len(), self.nodes.shape(&vars, body));
		let earlier = self
			.blocks
			.get(&key)
			.into_iter()
			.flatten()
			.find(|block| self.nodes.is_renaming(&vars, body, &block.vars, block.body))
			.map(|block| block.result);

		if let Some(result) = earlier {
			return result;
		}

		let result = self.quantifier(quantifier, vars.iter().copied().collect(), body);
		let block = Rewritten { vars, body, result };
		self.blocks.entry(key).or_default().push(block);

		result
	}

	/// The block `quantifier vars. body` after the rules and miniscoping.
	fn quantifier(&mut self, quantifier: Quantifier, vars: BTreeSet<Var>, body: NodeId) -> NodeId {
		let matrix = match quantifier {
			Quantifier::Exists => body,
			Quantifier::Forall => self.nodes.not(body),
		};

		let mut block = Block {
			vars,
			conjuncts: self.conjuncts(&[matrix]),
		};

		self.block(quantifier, &mut block).unwrap_or_else(|| {
			let vars = block.vars.into_iter().collect();
			self.nodes.quantifier(quantifier, vars, body)
		})
	}

	/// `block` under `quantifier` after factoring, the rules, test points and
	/// miniscoping, or `None` if none changed it.
	fn block(&mut self, quantifier: Quantifier, block: &mut Block) -> Option<NodeId> {
		if let Some(factored) = self.factor(quantifier, block) {
			return Some(factored);
		}

		let mut fired = self.rules(block, &mut Vec::new(), false);

		if quantifier == Quantifier::Exists {
			let mut added = FxHashSet::default();
			while self.add_congruence(block, &mut added) {
				fired = true;
				self.rules(block, &mut Vec::new(), false);
			}
		}

		if self.points(block) {
			fired = true;
		}

		if let Some(scoped) = self.scope(quantifier, block) {
			return Some(scoped);
		}

		fired.then(|| self.close(quantifier, block))
	}

	/// The node of `block` under `quantifier`. A forall is built as
	/// `forall B. not a or not b`, which keeps the shape of its body.
	fn close(&mut self, quantifier: Quantifier, block: &Block) -> NodeId {
		let body = match quantifier {
			Quantifier::Exists => self.nodes.and(block.conjuncts.iter().copied()),
			Quantifier::Forall => {
				let negated: Vec<NodeId> = block
					.conjuncts
					.iter()
					.map(|&conjunct| self.nodes.not(conjunct))
					.collect();

				self.nodes.or(negated)
			}
		};

		let free = self.free(body);
		let vars: Box<[Var]> = block.vars.intersection(free).copied().collect();

		self.nodes.quantifier(quantifier, vars, body)
	}

	/// The conjuncts of the conjunction of `ids`, in order, with `not (a or b)`
	/// read as `not a and not b`.
	fn conjuncts(&mut self, ids: &[NodeId]) -> Vec<NodeId> {
		let mut conjuncts = Vec::new();
		let mut stack: Vec<NodeId> = ids.iter().rev().copied().collect();

		while let Some(id) = stack.pop() {
			match &self.nodes[id] {
				Node::And(operands) => stack.extend(operands.iter().rev()),
				Node::Const(true) => {}
				&Node::Not(inner) => match &self.nodes[inner] {
					Node::Or(operands) => {
						let first = stack.len();
						stack.extend(operands.iter().rev());
						for operand in &mut stack[first..] {
							*operand = self.nodes.not(*operand);
						}
					}
					_ => conjuncts.push(id),
				},
				_ => conjuncts.push(id),
			}
		}

		conjuncts
	}

	/// Applies the rules to `block`, the top block if `top`, until none applies,
	/// and whether one did.
	fn rules(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>, top: bool) -> bool {
		let mut fired = false;

		loop {
			if self.bools(block, recipes) {
				fired = true;
				continue;
			}

			if self.unit(block, recipes) {
				fired = true;
				continue;
			}

			// A rule that changes the block returns true, so `uses` holds below.
			let uses = self.uses(block);

			if self.divisibility(block, recipes, &uses) {
				fired = true;
				continue;
			}

			if self.crossing(block) {
				fired = true;
				continue;
			}

			if self.fourier_motzkin(block, recipes, &uses) {
				fired = true;
				continue;
			}

			if self.monotone(block, recipes) {
				fired = true;
				continue;
			}

			if self.limit(block, recipes, top, &uses) {
				fired = true;
				continue;
			}

			if self.assume(block) {
				fired = true;
				continue;
			}

			if self.intervals(block) {
				fired = true;
				continue;
			}

			if self.lp(block) {
				fired = true;
				continue;
			}

			return fired;
		}
	}

	/// Removes a variable of `block` with the coefficient 1 or -1 in an equation.
	fn unit(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>) -> bool {
		for index in 0..block.conjuncts.len() {
			let Node::Atom(atom) = &self.nodes[block.conjuncts[index]] else {
				continue;
			};

			if atom.relation() != Relation::Eq {
				continue;
			}

			let units: Vec<Var> = atom
				.terms()
				.filter(|&(var, coefficient)| {
					coefficient.unsigned_abs() == 1 && block.vars.contains(&var)
				})
				.map(|(var, _)| var)
				.collect();

			for var in units {
				if self.solve_for(block, recipes, index, var) {
					return true;
				}
			}
		}

		false
	}

	/// Removes `var` from `block` by the term that the atom at `index`, with the
	/// coefficient 1 or -1 on `var`, gives it as an equation, and whether it
	/// did. It does not on capture, on overflow, or if an atom gets too wide.
	fn solve_for(
		&mut self,
		block: &mut Block,
		recipes: &mut Vec<Recipe>,
		index: usize,
		var: Var,
	) -> bool {
		let Node::Atom(atom) = &self.nodes[block.conjuncts[index]] else {
			unreachable!("a variable is solved for in an atom");
		};

		// `coefficient*var + rest = 0` gives `var = -coefficient*rest`.
		let coefficient = atom.coefficient(var);
		let mut rest = atom.linear();
		rest.terms.remove(&var);
		let Some(term) = rest.checked_mul(-coefficient) else {
			return false;
		};

		let captured: BTreeSet<Var> = term.terms.keys().copied().chain([var]).collect();
		let mut done = FxHashMap::default();
		let conjuncts = self.rewritten(block, Some(index), var, &captured, |nodes, conjunct| {
			nodes.substitute(conjunct, var, &term, 1, &mut done)
		});

		let Some(conjuncts) = conjuncts else {
			return false;
		};

		block.conjuncts = conjuncts;
		block.vars.remove(&var);
		recipes.push(Recipe::Term { var, term });

		true
	}

	/// Projects away the variables of `block` that only one atom among the
	/// conjuncts reads.
	fn divisibility(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>, uses: &Uses) -> bool {
		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			let Node::Atom(atom) = &self.nodes[conjunct] else {
				continue;
			};

			let own = Linear {
				terms: atom
					.terms()
					.filter(|&(var, _)| uses.of(var).len() == 1)
					.collect(),
				constant: 0,
			};

			if own.terms.is_empty() {
				continue;
			}

			let relation = atom.relation();
			let mut rest = atom.linear();
			rest.terms.retain(|var, _| !own.terms.contains_key(var));

			// The sums of the coefficients times any integers are the multiples
			// of their gcd.
			let g = own
				.terms
				.values()
				.fold(0, |g, coefficient| gcd(g, coefficient.unsigned_abs()));

			let projected = match relation {
				Relation::Eq => self.divisible(&rest, g),
				Relation::Cong(modulus) => {
					self.divisible(&rest, gcd(g, modulus.get().unsigned_abs()))
				}
				Relation::Le | Relation::Ne | Relation::Incong(_) => {
					Some(self.nodes.constant(true))
				}
			};

			let Some(projected) = projected else {
				continue;
			};

			if projected == self.nodes.constant(true) {
				block.conjuncts.remove(index);
			} else {
				block.conjuncts[index] = projected;
			}

			block.vars.retain(|var| !own.terms.contains_key(var));
			recipes.push(Recipe::Solve {
				own,
				rest,
				relation,
			});

			return true;
		}

		false
	}

	/// Adds to `block` a congruence over its free variables that an equation or
	/// congruence among its conjuncts implies and that is not in `added`, and
	/// whether it did.
	fn add_congruence(&mut self, block: &mut Block, added: &mut FxHashSet<NodeId>) -> bool {
		for &conjunct in &block.conjuncts {
			let Node::Atom(atom) = &self.nodes[conjunct] else {
				continue;
			};

			let modulus = match atom.relation() {
				Relation::Eq => 0,
				Relation::Cong(modulus) => modulus.get().unsigned_abs(),
				Relation::Le | Relation::Ne | Relation::Incong(_) => continue,
			};

			// `sum k_j*b_j + rest` over the bound b_j is a multiple of their gcd.
			let mut rest = atom.linear();
			rest.terms.retain(|var, _| !block.vars.contains(var));
			if rest.terms.is_empty() || rest.terms.len() == atom.vars().count() {
				continue;
			}

			let g = atom
				.terms()
				.filter(|(var, _)| block.vars.contains(var))
				.fold(modulus, |g, (_, coefficient)| {
					gcd(g, coefficient.unsigned_abs())
				});

			let Some(implied) = self.divisible(&rest, g) else {
				continue;
			};

			if implied == self.nodes.constant(true) || block.conjuncts.contains(&implied) {
				continue;
			}

			if !added.insert(implied) {
				continue;
			}

			block.conjuncts.push(implied);

			return true;
		}

		false
	}

	/// Assumes the atoms among the conjuncts of `block` in the other conjuncts.
	fn assume(&mut self, block: &mut Block) -> bool {
		let mut known: FxHashMap<NodeId, bool> = FxHashMap::default();
		let mut vars = BTreeSet::new();

		for &conjunct in &block.conjuncts {
			let Node::Atom(atom) = &self.nodes[conjunct] else {
				continue;
			};

			vars.extend(atom.vars());

			if known.get(&conjunct) == Some(&false) {
				block.conjuncts = vec![self.nodes.constant(false)];
				return true;
			}

			let negated = self.nodes.not(conjunct);
			known.insert(conjunct, true);
			known.insert(negated, false);
		}

		if known.is_empty() {
			return false;
		}

		let value = |id, _: &Atom| known.get(&id).copied();
		let mut done = FxHashMap::default();
		let mut fired = false;

		for conjunct in &mut block.conjuncts {
			if matches!(self.nodes[*conjunct], Node::Atom(_)) {
				continue;
			}

			let assumed = self.nodes.assume(*conjunct, value, &vars, &mut done);
			if assumed != *conjunct {
				*conjunct = assumed;
				fired = true;
			}
		}

		if fired {
			block.conjuncts = self.conjuncts(&block.conjuncts);
		}

		fired
	}

	/// The Bool variable of `id` and the value that makes `id` true, if `id` is a
	/// Bool variable or its negation.
	fn literal(&self, id: NodeId) -> Option<(Var, bool)> {
		match self.nodes[id] {
			Node::Bool(var) => Some((var, true)),
			Node::Not(inner) => match self.nodes[inner] {
				Node::Bool(var) => Some((var, false)),
				_ => None,
			},
			_ => None,
		}
	}

	/// Removes a Bool variable of `block` that a literal or a definition among
	/// the conjuncts fixes, or that occurs in one polarity only.
	fn bools(&mut self, block: &mut Block, recipes: &mut Vec<Recipe>) -> bool {
		if !block.vars.iter().any(|&var| self.nodes.is_bool(var)) {
			return false;
		}

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			let Some((var, formula)) = self.definition(block, conjunct) else {
				continue;
			};

			if let Some(conjuncts) = self.replaced(block, Some(index), var, formula) {
				block.conjuncts = conjuncts;
				block.vars.remove(&var);
				recipes.push(Recipe::Bool { var, formula });

				return true;
			}
		}

		let mut occurrences: FxHashMap<Var, Occurrence> = FxHashMap::default();

		for &conjunct in &block.conjuncts {
			self.nodes.occurrences(conjunct, &mut self.occurrences);

			for (&var, &occurrence) in &self.occurrences[&conjunct] {
				occurrences.entry(var).or_default().join(occurrence);
			}
		}

		let pure = occurrences.iter().find(|&(var, occurrence)| {
			block.vars.contains(var) && occurrence.positive != occurrence.negative
		});

		let Some((&var, occurrence)) = pure else {
			return false;
		};

		// The polarity it occurs in makes every conjunct that reads it easiest
		// to satisfy.
		let formula = self.nodes.constant(occurrence.positive);
		block.conjuncts = self
			.replaced(block, None, var, formula)
			.expect("a constant captures no variable");

		block.vars.remove(&var);
		recipes.push(Recipe::Bool { var, formula });

		true
	}

	/// The Bool variable of `block` that `conjunct` defines and the
	/// quantifier-free formula that defines it, if it is a literal or a
	/// definition `b <=> psi` whose psi does not read b.
	fn definition(&mut self, block: &Block, conjunct: NodeId) -> Option<(Var, NodeId)> {
		if let Some((var, value)) = self.literal(conjunct) {
			let formula = self.nodes.constant(value);
			return block.vars.contains(&var).then_some((var, formula));
		}

		// `not (l <=> r)` is `l <=> not r`.
		let (sides, negated) = match self.nodes[conjunct] {
			Node::Iff(sides) => (sides, false),
			Node::Not(inner) => match self.nodes[inner] {
				Node::Iff(sides) => (sides, true),
				_ => return None,
			},
			_ => return None,
		};

		for (own, other) in [(sides[0], sides[1]), (sides[1], sides[0])] {
			let Some((var, value)) = self.literal(own) else {
				continue;
			};

			if !block.vars.contains(&var)
				|| self.free(other).contains(&var)
				|| self.nodes.is_quantified(other)
			{
				continue;
			}

			let formula = if value == negated {
				self.nodes.not(other)
			} else {
				other
			};

			return Some((var, formula));
		}

		None
	}

	/// The conjuncts of `block` but the one at `skip`, with `formula` in place of
	/// the Bool `var`, or `None` if a quantifier would capture a variable.
	fn replaced(
		&mut self,
		block: &Block,
		skip: Option<usize>,
		var: Var,
		formula: NodeId,
	) -> Option<Vec<NodeId>> {
		let captured = self.free(formula).clone();
		let mut done = FxHashMap::default();

		self.rewritten(block, skip, var, &captured, |nodes, conjunct| {
			Some(nodes.replace(conjunct, var, formula, &mut done))
		})
	}

	/// The conjuncts of `block` but the one at `skip`, each that reads `var`
	/// rewritten by `rewrite`, or `None` if a quantifier in one binds a variable
	/// of `captured` or `rewrite` fails.
	fn rewritten(
		&mut self,
		block: &Block,
		skip: Option<usize>,
		var: Var,
		captured: &BTreeSet<Var>,
		mut rewrite: impl FnMut(&mut Nodes, NodeId) -> Option<NodeId>,
	) -> Option<Vec<NodeId>> {
		let mut conjuncts = Vec::with_capacity(block.conjuncts.len());
		let mut checked = FxHashSet::default();

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			if Some(index) == skip {
				continue;
			}

			if !self.free(conjunct).contains(&var) {
				conjuncts.push(conjunct);
				continue;
			}

			if self.nodes.is_capturing(conjunct, captured, &mut checked) {
				return None;
			}

			conjuncts.push(rewrite(self.nodes, conjunct)?);
		}

		Some(self.conjuncts(&conjuncts))
	}

	/// `rest = 0 (mod g)`, or `None` if `rest` is too large for an atom.
	fn divisible(&mut self, rest: &Linear, g: u128) -> Option<NodeId> {
		match Modulus::new(i128::try_from(g).expect("below the coefficients")) {
			Some(modulus) => self.nodes.atom(rest, Relation::Cong(modulus)),
			None => Some(self.nodes.constant(true)),
		}
	}

	/// Pushes the operands of the connective `signed` onto `stack` in the
	/// polarities they occur in, both for the condition of an ite and the sides
	/// of an iff.
	fn push_operands(&self, signed: Signed, stack: &mut Vec<Signed>) {
		let both = |id| [true, false].map(|positive| Signed { id, positive });

		match &self.nodes[signed.id] {
			&Node::Not(inner) => stack.push(Signed {
				id: inner,
				positive: !signed.positive,
			}),
			Node::And(operands) | Node::Or(operands) => {
				stack.extend(operands.iter().map(|&id| Signed { id, ..signed }));
			}
			&Node::Iff([lhs, rhs]) => stack.extend(both(lhs).into_iter().chain(both(rhs))),
			&Node::Ite([condition, then, otherwise]) => {
				let branches = [then, otherwise].map(|id| Signed { id, ..signed });
				stack.extend(both(condition).into_iter().chain(branches));
			}
			Node::Const(_) | Node::Atom(_) | Node::Bool(_) | Node::Quant { .. } => {}
		}
	}

	/// The free variables of `id`.
	fn free(&mut self, id: NodeId) -> &BTreeSet<Var> {
		self.nodes.free_vars(id, &mut self.free);
		&self.free[&id]
	}

	/// The conjuncts of `block` that read each of its variables.
	fn uses(&mut self, block: &Block) -> Uses {
		let mut uses = Uses::default();

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			for &var in self.free(conjunct).intersection(&block.vars) {
				uses.0.entry(var).or_default().push(index);
			}
		}

		uses
	}

	/// The Int variables of `block`.
	fn ints(&self, block: &Block) -> Vec<Var> {
		block
			.vars
			.iter()
			.copied()
			.filter(|&var| !self.nodes.is_bool(var))
			.collect()
	}

	/// Whether a conjunct of `block` is deeper than [`MAX_DEPTH`], which the
	/// rules that recurse skip, like the builder.
	fn is_deep(&self, block: &Block) -> bool {
		block
			.conjuncts
			.iter()
			.any(|&id| self.nodes.depth(id) > MAX_DEPTH)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Logic, Padding};

	/// `forall n. n <= 7 or exists a, b. 3a + 5b = n and a >= 0 and b >= 0`.
	fn every_payable(nodes: &mut Nodes, [n, a, b]: [Var; 3]) -> NodeId {
		let mut sum = Linear::from(0);
		sum.terms.extend([(a, 3), (b, 5), (n, -1)]);
		let sum = nodes.atom(&sum, Relation::Eq).expect("small numbers");
		let [low, a_natural, b_natural] =
			[(n, 1, -7), (a, -1, 0), (b, -1, 0)].map(|(var, sign, constant)| {
				let mut linear = Linear::from(constant);
				linear.terms.insert(var, sign);

				nodes.atom(&linear, Relation::Le).expect("small numbers")
			});
		let coins = nodes.and([sum, a_natural, b_natural]);
		let payable = nodes.quantifier(Quantifier::Exists, [a, b].into(), coins);
		let claim = nodes.or([low, payable]);

		nodes.quantifier(Quantifier::Forall, [n].into(), claim)
	}

	/// `coefficient*var + constant <= 0`.
	fn bound(nodes: &mut Nodes, var: Var, coefficient: i128, constant: i128) -> NodeId {
		let mut linear = Linear::from(constant);
		linear.terms.insert(var, coefficient);

		nodes.atom(&linear, Relation::Le).expect("small numbers")
	}

	#[test]
	fn meeting_bounds() {
		// The bounds of each x meet, which removes it and the equation over all
		// of them. The atoms of the disjunction spend the probes of the simplex,
		// so it fixes no x.
		let mut logic = Logic::new(Padding::Sign);
		let mut nodes = Nodes::default();
		let xs: [Var; 17] = std::array::from_fn(|index| logic.var(format!("x{index}")));
		let z = logic.var("z");

		let coefficients = [2, 3].into_iter().cycle();
		let sum = Linear {
			terms: xs.iter().copied().zip(coefficients).collect(),
			constant: 0,
		};
		let mut conjuncts = vec![nodes.atom(&sum, Relation::Eq).expect("small numbers")];

		for &x in &xs {
			conjuncts.extend([bound(&mut nodes, x, 1, 0), bound(&mut nodes, x, -1, 0)]);
		}

		let either: Vec<NodeId> = (0..2010)
			.map(|index| match index % 2 {
				0 => bound(&mut nodes, z, 1, -10 * index - 1),
				_ => bound(&mut nodes, z, -1, 10 * index + 5),
			})
			.collect();

		let either = nodes.or(either);
		let low = bound(&mut nodes, z, -1, 0);
		let high = bound(&mut nodes, z, 1, -1_000_000);
		conjuncts.extend([low, high, either]);

		let vars: Vec<Var> = xs.iter().copied().chain([z]).collect();
		let simplified = top(&mut nodes, &conjuncts, &vars);
		let read: BTreeSet<Var> = simplified
			.conjuncts
			.iter()
			.flat_map(|&id| nodes.free_vars_of(id))
			.collect();

		assert!(xs.iter().all(|x| !read.contains(x)));
	}

	#[test]
	fn renamed_block() {
		let mut logic = Logic::new(Padding::Sign);
		let first = ["n", "a", "b"].map(|name| logic.var(name));
		let second = ["m", "c", "d"].map(|name| logic.var(name));
		let mut nodes = Nodes::default();
		let first = every_payable(&mut nodes, first);
		let second = every_payable(&mut nodes, second);
		assert_ne!(first, second);

		let mut simplifier = Simplifier::new(&mut nodes);
		let first = simplifier.node(first);
		let second = simplifier.node(second);
		assert_eq!(first, second);
		assert!(simplifier.nodes.is_quantified(first));
	}
}
