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
//!   variable of t), on overflow, if an atom gets too wide, or, when only
//!   [light](Units::Light) ones are solved, if the conjuncts it rewrites get
//!   more heavy atoms. The automata of the equation and the light atoms are
//!   far smaller than those of the heavy atoms.
//! - Divisibility. `k_1*b_1 + ... + k_n*b_n + t REL 0` with no other conjunct
//!   reading the bound `b_j`, `g = gcd(k_1, ..., k_n)`, becomes `t = 0 (mod g)`
//!   for `=`, `t = 0 (mod gcd(g, m))` for a congruence modulo m, and true
//!   otherwise (Bezout).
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
use num_integer::{Integer, gcd};
use num_traits::Zero;
use rustc_hash::{FxHashMap, FxHashSet};

pub(crate) use self::intervals::two_valued;

use self::bounds::Bounds;
use self::limit::Limit;
use super::atom::{Atom, Modulus, Relation, nearest};
use super::expr::{Node, NodeId, Nodes, Occurrence, Quantifier};
use super::holds::Holds;
use super::linear::Linear;
use crate::{Error, MAX_DEPTH, Var};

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

/// What a rule did to a block.
enum Change {
	/// It rewrote the conjuncts.
	Rewrote,
	/// It made a recipe that gives a variable its value.
	Solved(Recipe),
}

/// Which unit equations the rules solve.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Units {
	/// Every one.
	All,
	/// Those whose solution gives the conjuncts it rewrites no more heavy atoms.
	Light,
}

/// A block `exists vars. conjuncts` under rewriting.
#[derive(Clone)]
struct Block {
	vars: BTreeSet<Var>,
	conjuncts: Vec<NodeId>,
}

/// Where a block sits in the formula.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
	/// The top block, whose variables the model gives values.
	Top,
	/// A block under a quantifier.
	Inner,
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

/// A node in a polarity, negated if not `positive`.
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
	units: Units,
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

/// The top block over `vars` and `conjuncts` after the rules, which solve
/// `units`, or `conjuncts` itself if nothing changed.
pub(crate) fn top(
	nodes: &mut Nodes,
	conjuncts: &[NodeId],
	vars: &[Var],
	units: Units,
) -> Simplified {
	let mut simplifier = Simplifier {
		units,
		..Simplifier::new(nodes)
	};

	let rewritten: Vec<NodeId> = conjuncts.iter().map(|&id| simplifier.node(id)).collect();
	let mut block = Block {
		vars: vars.iter().copied().collect(),
		conjuncts: simplifier.conjuncts(&rewritten),
	};

	let recipes = simplifier.rules(&mut block, Level::Top);

	let conjuncts = if recipes.is_some() || rewritten != conjuncts {
		block.conjuncts
	} else {
		rewritten
	};

	let recipes = recipes.unwrap_or_default();

	Simplified { conjuncts, recipes }
}

/// `conjuncts` with a window on each heavy atom, for a query.
pub(crate) fn windowed(nodes: &mut Nodes, conjuncts: &[NodeId]) -> Vec<NodeId> {
	Simplifier::new(nodes).windowed(conjuncts)
}

/// Adds the variables that `recipes` removed to `values`, which holds the rest.
///
/// # Errors
///
/// [`WrongModel`](Error::WrongModel) if `values` do not meet a recipe, which
/// is a bug.
pub(crate) fn reconstruct(
	nodes: &Nodes,
	recipes: &[Recipe],
	values: &mut FxHashMap<Var, BigInt>,
) -> Result<(), Error> {
	for recipe in recipes.iter().rev() {
		match recipe {
			&Recipe::Term { var, ref term } => {
				let value = eval(term, values);
				values.insert(var, value);
			}
			Recipe::Solve {
				own,
				rest,
				relation,
			} => {
				let found = solve(own, &-eval(rest, values), *relation).ok_or(Error::WrongModel)?;
				values.extend(own.terms.keys().copied().zip(found));
			}
			Recipe::Bounds(bounds) => {
				let value = bounds.value(values);
				values.insert(bounds.var, value);
			}
			&Recipe::Bool { var, formula } => {
				let value = nodes
					.eval_at(formula, values)
					.known()
					.ok_or(Error::WrongModel)?;

				values.insert(var, BigInt::from(value));
			}
			Recipe::Limit(limit) => {
				let value = limit.value(nodes, values).ok_or(Error::WrongModel)?;
				values.insert(limit.var, value);
			}
		}
	}

	Ok(())
}

/// The value of `linear` at `values`, which give all its variables.
fn eval(linear: &Linear, values: &FxHashMap<Var, BigInt>) -> BigInt {
	linear
		.terms
		.iter()
		.fold(BigInt::from(linear.constant), |sum, (var, &coefficient)| {
			let value = values.get(var).expect("a variable of the top block");
			sum + BigInt::from(coefficient) * value
		})
}

/// Values of the variables of `own`, in order, that meet `own relation target`,
/// or `None` if there are none. For a congruence modulo m, each value is the
/// representative closest to 0, and for an equation, each but the last modulo
/// the last coefficient.
fn solve(own: &Linear, target: &BigInt, relation: Relation) -> Option<Vec<BigInt>> {
	let first = *own.terms.values().next().expect("a removed variable");
	let mut values = vec![BigInt::ZERO; own.terms.len()];

	match relation {
		// `a*b <= target` from the floor of `target / a` down for a positive a,
		// and from its ceiling up for a negative a, and from the end of i128 if
		// that is past it, so that values stay in i128 where they can.
		Relation::Le if first > 0 => {
			values[0] = target.div_floor(&first.into()).min(i128::MAX.into());
		}
		Relation::Le => values[0] = target.div_ceil(&first.into()).max(i128::MIN.into()),
		Relation::Ne => values[0] = BigInt::from(target.is_zero()),
		// The coefficients of a congruence are below the modulus and not 0.
		Relation::Incong(modulus) => {
			values[0] = BigInt::from(target.is_multiple_of(&modulus.get().into()));
		}
		// The others solve their congruence modulo the last coefficient, and the
		// last takes the rest.
		Relation::Eq => {
			let mut others = own.clone();
			let (_, last) = others.terms.pop_last().expect("a removed variable");

			values = match Modulus::new(last.abs()) {
				Some(modulus) if !others.terms.is_empty() => {
					solve(&others, target, Relation::Cong(modulus))?
				}
				_ => vec![BigInt::ZERO; others.terms.len()],
			};

			let rest: BigInt = others
				.terms
				.values()
				.zip(&values)
				.map(|(&a, value)| BigInt::from(a) * value)
				.sum();

			let (quotient, remainder) = (target - rest).div_rem(&last.into());
			if !remainder.is_zero() {
				return None;
			}

			values.push(quotient);
		}
		Relation::Cong(modulus) => {
			let m = modulus.get();
			let residue = |value: BigInt| {
				i128::try_from(value.mod_floor(&m.into())).expect("below the modulus")
			};

			// Only residues matter, so the products are taken modulo m.
			let product = |value: i128, factor: i128| residue(BigInt::from(value) * factor);

			// Bezout coefficients with `sum a*residue = g`, the gcd of the
			// coefficients and of the modulus.
			let mut residues = vec![0; own.terms.len()];
			let mut g = 0;

			for (index, &coefficient) in own.terms.values().enumerate() {
				let bezout = extended(g, coefficient)?;
				for value in &mut residues[..index] {
					*value = product(*value, bezout.x);
				}

				residues[index] = bezout.y;
				g = bezout.value;
			}

			let bezout = extended(g, m)?;
			for value in &mut residues {
				*value = product(*value, bezout.x);
			}

			g = bezout.value;

			if !target.is_multiple_of(&g.into()) {
				return None;
			}

			let factor = residue(target / g);
			values = residues
				.into_iter()
				.map(|value| BigInt::from(nearest(product(value, factor), m)))
				.collect();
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
		let difference = Bezout {
			value: minus(self.value, other.value)?,
			x: minus(self.x, other.x)?,
			y: minus(self.y, other.y)?,
		};

		Some(difference)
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
		let negated = Bezout {
			value: previous.value.checked_neg()?,
			x: previous.x.checked_neg()?,
			y: previous.y.checked_neg()?,
		};

		return Some(negated);
	}

	Some(previous)
}

impl<'a> Simplifier<'a> {
	fn new(nodes: &'a mut Nodes) -> Simplifier<'a> {
		Simplifier {
			nodes,
			units: Units::Light,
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
			.post_order_skipping(root, |id| self.done.contains_key(&id))
		{
			let node = match &self.nodes[id] {
				&Node::Quant {
					quantifier,
					ref vars,
					body,
				} => self.shared(quantifier, vars.clone(), self.done[&body]),
				_ => self.nodes.remapped(id, |child| self.done[&child]),
			};

			self.done.insert(id, node);
		}

		self.done[&root]
	}

	/// The block `quantifier vars. body` after the rules and miniscoping, or the
	/// result of an earlier block that it renames.
	fn shared(&mut self, quantifier: Quantifier, vars: Box<[Var]>, body: NodeId) -> NodeId {
		let order = self.nodes.post_order(body);
		let key = (quantifier, vars.len(), self.nodes.shape(&vars, &order));
		let earlier = self
			.blocks
			.get(&key)
			.into_iter()
			.flatten()
			.find(|block| {
				self.nodes
					.is_renaming(&vars, &order, &block.vars, block.body, &mut self.free)
			})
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

	/// `block` under `quantifier` after factoring, the rules, implied
	/// congruences, test points and miniscoping, or `None` if none changed it.
	fn block(&mut self, quantifier: Quantifier, block: &mut Block) -> Option<NodeId> {
		if let Some(factored) = self.factor(quantifier, block) {
			return Some(factored);
		}

		let mut fired = self.rules(block, Level::Inner).is_some();

		if quantifier == Quantifier::Exists {
			let mut added = FxHashSet::default();
			while self.add_congruence(block, &mut added) {
				fired = true;
				self.rules(block, Level::Inner);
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

	/// The node of `block` under `quantifier` after [`block`](Simplifier::block).
	fn rewrite(&mut self, quantifier: Quantifier, mut block: Block) -> NodeId {
		self.block(quantifier, &mut block)
			.unwrap_or_else(|| self.close(quantifier, &block))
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

	/// Applies the rules to `block`, at `level`, until none applies, and the
	/// recipes they made, or `None` if none applied.
	fn rules(&mut self, block: &mut Block, level: Level) -> Option<Vec<Recipe>> {
		let mut fired = false;
		let mut recipes = Vec::new();

		while let Some(change) = self.rule(block, level) {
			fired = true;

			if let Change::Solved(recipe) = change {
				recipes.push(recipe);
			}
		}

		fired.then_some(recipes)
	}

	/// Applies the first rule that changes `block`, and what it did.
	fn rule(&mut self, block: &mut Block, level: Level) -> Option<Change> {
		if let Some(recipe) = self.bools(block) {
			return Some(Change::Solved(recipe));
		}

		if let Some(recipe) = self.unit(block) {
			return Some(Change::Solved(recipe));
		}

		// A rule that changes the block returns at once, so `uses` holds below.
		let uses = self.uses(block);

		if let Some(recipe) = self.divisibility(block, &uses) {
			return Some(Change::Solved(recipe));
		}

		if self.crossing(block) {
			return Some(Change::Rewrote);
		}

		if let Some(recipe) = self.fourier_motzkin(block, &uses) {
			return Some(Change::Solved(recipe));
		}

		if let Some(recipe) = self.monotone(block) {
			return Some(Change::Solved(recipe));
		}

		if let Some(recipe) = self.limit(block, level, &uses) {
			return Some(Change::Solved(recipe));
		}

		let rewrote = self.assume(block) || self.intervals(block) || self.lp(block);

		rewrote.then_some(Change::Rewrote)
	}

	/// Removes a variable of `block` with the coefficient 1 or -1 in an equation.
	fn unit(&mut self, block: &mut Block) -> Option<Recipe> {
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
				if let Some(recipe) = self.solve_for(block, index, var) {
					return Some(recipe);
				}
			}
		}

		None
	}

	/// Removes `var` from `block` by the term that the atom at `index`, with the
	/// coefficient 1 or -1 on `var`, gives it as an equation, and its recipe.
	fn solve_for(&mut self, block: &mut Block, index: usize, var: Var) -> Option<Recipe> {
		let Node::Atom(atom) = &self.nodes[block.conjuncts[index]] else {
			unreachable!("a variable is solved for in an atom");
		};

		// `coefficient*var + rest = 0` gives `var = -coefficient*rest`.
		let coefficient = atom.coefficient(var);
		let term = atom.rest(var).checked_mul(-coefficient)?;

		let captured: BTreeSet<Var> = term.terms.keys().copied().chain([var]).collect();
		let mut done = FxHashMap::default();
		let heavy = |nodes: &Nodes, id| matches!(&nodes[id], Node::Atom(atom) if atom.is_heavy());
		let mut before = 0;
		let mut after = 0;

		let conjuncts = self.rewritten(block, Some(index), var, &captured, |nodes, conjunct| {
			let rewritten = nodes.substitute(conjunct, var, &term, 1, &mut done)?;
			before += usize::from(heavy(nodes, conjunct));
			after += usize::from(heavy(nodes, rewritten));

			Some(rewritten)
		})?;

		if self.units == Units::Light && after > before {
			return None;
		}

		block.conjuncts = conjuncts;
		block.vars.remove(&var);

		Some(Recipe::Term { var, term })
	}

	/// Projects away the variables of `block` that only one atom among the
	/// conjuncts reads.
	fn divisibility(&mut self, block: &mut Block, uses: &Uses) -> Option<Recipe> {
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
			let g = own.terms.values().copied().fold(0, gcd);

			let projected = match relation {
				Relation::Eq => self.divisible(&rest, g),
				Relation::Cong(modulus) => self.divisible(&rest, gcd(g, modulus.get())),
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

			return Some(Recipe::Solve {
				own,
				rest,
				relation,
			});
		}

		None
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
				Relation::Cong(modulus) => modulus.get(),
				Relation::Le | Relation::Ne | Relation::Incong(_) => continue,
			};

			// `rest = -sum k_j*b_j` over the bound b_j (modulo m for a
			// congruence), a multiple of their gcd.
			let mut rest = atom.linear();
			rest.terms.retain(|var, _| !block.vars.contains(var));
			if rest.terms.is_empty() || rest.terms.len() == atom.vars().len() {
				continue;
			}

			let g = atom
				.terms()
				.filter(|(var, _)| block.vars.contains(var))
				.map(|(_, coefficient)| coefficient)
				.fold(modulus, gcd);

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

		let value = |id, _: &Atom| Holds::from(known.get(&id).copied());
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
	fn bools(&mut self, block: &mut Block) -> Option<Recipe> {
		if !block.vars.iter().any(|&var| self.nodes.is_bool(var)) {
			return None;
		}

		for (index, &conjunct) in block.conjuncts.iter().enumerate() {
			let Some((var, formula)) = self.definition(block, conjunct) else {
				continue;
			};

			if let Some(conjuncts) = self.replaced(block, Some(index), var, formula) {
				block.conjuncts = conjuncts;
				block.vars.remove(&var);

				return Some(Recipe::Bool { var, formula });
			}
		}

		let mut polarities: FxHashMap<Var, Occurrence> = FxHashMap::default();

		for &conjunct in &block.conjuncts {
			self.nodes.occurrences(conjunct, &mut self.occurrences);

			for (&var, &occurrence) in &self.occurrences[&conjunct] {
				*polarities.entry(var).or_default() |= occurrence;
			}
		}

		let pure = polarities.iter().find(|&(var, occurrence)| {
			block.vars.contains(var) && occurrence.positive != occurrence.negative
		});

		let (&var, occurrence) = pure?;

		// The polarity it occurs in makes every conjunct that reads it easiest
		// to satisfy.
		let formula = self.nodes.constant(occurrence.positive);
		block.conjuncts = self
			.replaced(block, None, var, formula)
			.expect("a constant captures no variable");

		block.vars.remove(&var);

		Some(Recipe::Bool { var, formula })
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

			let formula = self.nodes.equal_to(other, value != negated);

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

			// An atom reads the variables of its terms, with no set to build.
			let reads = match &self.nodes[conjunct] {
				Node::Atom(atom) => atom.coefficient(var) != 0,
				_ => self.free(conjunct).contains(&var),
			};

			if !reads {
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
	fn divisible(&mut self, rest: &Linear, g: i128) -> Option<NodeId> {
		match Modulus::new(g) {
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
			&Node::Iff(sides) => stack.extend(sides.into_iter().flat_map(both)),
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
	use crate::lia::expr::at_most;
	use crate::{Logic, Padding};

	/// `forall n. n <= 7 or exists a, b. 3a + 5b = n and a >= 0 and b >= 0`.
	fn every_payable(nodes: &mut Nodes, [n, a, b]: [Var; 3]) -> NodeId {
		let sum = Linear {
			terms: [(a, 3), (b, 5), (n, -1)].into(),
			constant: 0,
		};
		let sum = nodes.atom(&sum, Relation::Eq).expect("small numbers");
		let low = at_most(nodes, &[(n, 1)], 7);
		let a_natural = at_most(nodes, &[(a, -1)], 0);
		let b_natural = at_most(nodes, &[(b, -1)], 0);

		let coins = nodes.and([sum, a_natural, b_natural]);
		let payable = nodes.quantifier(Quantifier::Exists, [a, b].into(), coins);
		let claim = nodes.or([low, payable]);

		nodes.quantifier(Quantifier::Forall, [n].into(), claim)
	}

	#[test]
	fn meeting_bounds() {
		// The disjunction uses up the simplex probes, so only bounds fix the xs.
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
			conjuncts.extend([
				at_most(&mut nodes, &[(x, 1)], 0),
				at_most(&mut nodes, &[(x, -1)], 0),
			]);
		}

		let either: Vec<NodeId> = (0..2010)
			.map(|index| match index % 2 {
				0 => at_most(&mut nodes, &[(z, 1)], 10 * index + 1),
				_ => at_most(&mut nodes, &[(z, -1)], -10 * index - 5),
			})
			.collect();

		let either = nodes.or(either);
		let low = at_most(&mut nodes, &[(z, -1)], 0);
		let high = at_most(&mut nodes, &[(z, 1)], 1_000_000);
		conjuncts.extend([low, high, either]);

		let vars: Vec<Var> = xs.iter().copied().chain([z]).collect();
		let simplified = top(&mut nodes, &conjuncts, &vars, Units::Light);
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
		let first_vars = ["n", "a", "b"].map(|name| logic.var(name));
		let second_vars = ["m", "c", "d"].map(|name| logic.var(name));

		let mut nodes = Nodes::default();
		let first = every_payable(&mut nodes, first_vars);
		let second = every_payable(&mut nodes, second_vars);
		assert_ne!(first, second);

		let mut simplifier = Simplifier::new(&mut nodes);
		let first = simplifier.node(first);
		let second = simplifier.node(second);
		assert_eq!(first, second);
		assert!(simplifier.nodes.is_quantified(first));
	}
}
