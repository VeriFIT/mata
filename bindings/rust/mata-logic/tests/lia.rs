//! Linear integer arithmetic, against known answers, brute force and enumeration.

use std::io::Write;
use std::process::{Command, Stdio};

use mata_lazy::Options;
use mata_logic::Error;
use mata_logic::lia::{Answer, Assignment, Cmp, Expr, IntTerm, IntVar, Lia, Reason};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

fn model(answer: Answer) -> Assignment {
	match answer {
		Answer::Sat(model) => model,
		other => panic!("expected sat, found {other}"),
	}
}

/// `forall n. n >= from => exists a, b >= 0. 3a + 5b = n`, with `n`.
fn coins(lia: &mut Lia, from: i128) -> Result<(IntVar, Expr), Error> {
	let n = lia.int("n");
	let a = lia.int("a");
	let b = lia.int("b");
	let paid = lia.compare(3 * a + 5 * b, Cmp::Eq, n)?;
	let a_natural = lia.compare(a, Cmp::Ge, 0)?;
	let b_natural = lia.compare(b, Cmp::Ge, 0)?;
	let body = lia.and([paid, a_natural, b_natural])?;
	let payable = lia.exists([a, b], body)?;
	let large = lia.compare(n, Cmp::Ge, from)?;
	let claim = lia.implies(large, payable)?;

	Ok((n, claim))
}

#[test]
fn parity() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let even = lia.compare(x, Cmp::Eq, 2 * y)?;
	let odd = lia.compare(x, Cmp::Eq, 2 * y + 1)?;
	let either = lia.or([even, odd])?;
	let some_y = lia.exists([y], either)?;
	let every_x = lia.forall([x], some_y)?;
	assert_eq!(lia.counterexample(every_x, &Options::new())?, Answer::Unsat);

	let both = lia.and([even, odd])?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn coins_from_eight() -> Result<(), Error> {
	let mut lia = Lia::new();
	let (n, claim) = coins(&mut lia, 8)?;
	let every = lia.forall([n], claim)?;
	assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);

	let (n, claim) = coins(&mut lia, 7)?;
	let counterexample = model(lia.counterexample(claim, &Options::new())?);
	assert_eq!(counterexample.get(n), Some(7));

	Ok(())
}

#[test]
fn system_model() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let sum = lia.compare(x + y, Cmp::Eq, 5)?;
	let difference = lia.compare(x - y, Cmp::Eq, 1)?;
	let both = lia.and([sum, difference])?;
	let found = model(lia.check(both, &Options::new())?);
	assert_eq!((found.get(x), found.get(y)), (Some(3), Some(2)));
	assert_eq!(found.to_string(), "x = 3, y = 2");

	let not_x = lia.compare(x, Cmp::Ne, 3)?;
	let not_y = lia.compare(y, Cmp::Ne, 2)?;
	let other = lia.or([not_x, not_y])?;
	let another = lia.and([both, other])?;
	assert_eq!(lia.check(another, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn odd_equation() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let odd = lia.compare(2 * x, Cmp::Eq, 2 * y + 1)?;
	assert_eq!(lia.check(odd, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn alternation() -> Result<(), Error> {
	// forall x exists y forall z. z > y + c => z > x, true for every c (take y = x - c).
	let mut lia = Lia::new();
	let c = lia.int("c");
	let x = lia.int("x");
	let y = lia.int("y");
	let z = lia.int("z");
	let above_y = lia.compare(z, Cmp::Gt, y + c)?;
	let above_x = lia.compare(z, Cmp::Gt, x)?;
	let claim = lia.implies(above_y, above_x)?;
	let every_z = lia.forall([z], claim)?;
	let some_y = lia.exists([y], every_z)?;
	let every_x = lia.forall([x], some_y)?;
	let for_c = lia.forall([c], every_x)?;
	assert_eq!(lia.counterexample(for_c, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn congruences() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let residue = lia.congruent(x, 3, 7)?;
	let low = lia.compare(x, Cmp::Ge, 0)?;
	let high = lia.compare(x, Cmp::Lt, 7)?;
	let unique = lia.and([residue, low, high])?;
	assert_eq!(model(lia.check(unique, &Options::new())?).get(x), Some(3));

	let even = lia.congruent(x, 0, 2)?;
	let odd = lia.not(even)?;
	let twice = lia.compare(x, Cmp::Eq, 2 * y)?;
	let both = lia.and([odd, twice])?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	let equal = lia.congruent(x, y, 0)?;
	let same = lia.compare(x, Cmp::Eq, y)?;
	let iff = lia.iff(equal, same)?;
	assert_eq!(lia.counterexample(iff, &Options::new())?, Answer::Unsat);
	assert_eq!(lia.congruent(x, y, 1)?, lia.constant(true));

	Ok(())
}

#[test]
fn large_values() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let big = lia.compare(x, Cmp::Eq, (1_i128 << 100) + 3)?;
	assert_eq!(
		model(lia.check(big, &Options::new())?).get(x),
		Some((1 << 100) + 3)
	);

	let negative = lia.compare(x, Cmp::Eq, -(1_i128 << 120))?;
	assert_eq!(
		model(lia.check(negative, &Options::new())?).get(x),
		Some(-(1 << 120))
	);

	// y >= x + 2^125 >= 2^126 needs 128 bits.
	let y = lia.int("y");
	let half = lia.compare(x, Cmp::Ge, 1_i128 << 125)?;
	let above = lia.compare(y, Cmp::Ge, x + (1_i128 << 125))?;
	let both = lia.and([half, above])?;
	assert!(matches!(
		lia.check(both, &Options::new()),
		Err(Error::ValueTooLarge { .. })
	));

	Ok(())
}

#[test]
fn errors() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	assert_eq!(
		lia.compare(x * i128::MAX * 2, Cmp::Le, 0),
		Err(Error::Overflow)
	);
	assert_eq!(lia.compare(x, Cmp::Le, 1_i128 << 126), Err(Error::Overflow));
	assert_eq!(lia.congruent(x, 0, u128::MAX), Err(Error::Overflow));

	let mut other = Lia::new();
	let foreign = other.constant(true);
	assert_eq!(lia.not(foreign), Err(Error::ForeignExpr));
	assert_eq!(lia.check(foreign, &Options::new()), Err(Error::ForeignExpr));

	// A chain of equivalences nests two levels per step, a long conjunction is a balanced tree.
	let atoms: Vec<Expr> = (0..600)
		.map(|bound| lia.compare(x, Cmp::Le, bound))
		.collect::<Result<_, _>>()?;

	assert_eq!(
		equivalences(&mut lia, &atoms),
		Err(Error::NestingTooDeep { max: 1000 })
	);
	assert!(lia.and(atoms).is_ok());

	Ok(())
}

/// `a_n <=> (... <=> (a_1 <=> a_0))`.
fn equivalences(lia: &mut Lia, atoms: &[Expr]) -> Result<Expr, Error> {
	let mut chain = atoms[0];
	for &atom in &atoms[1..] {
		chain = lia.iff(atom, chain)?;
	}

	Ok(chain)
}

#[test]
fn unknown() -> Result<(), Error> {
	let mut lia = Lia::new();
	let (n, claim) = coins(&mut lia, 8)?;
	let every = lia.forall([n], claim)?;
	let options = Options::new().max_states(1);
	assert_eq!(
		lia.counterexample(every, &options)?,
		Answer::Unknown(Reason::StateLimit)
	);

	let vars: Vec<IntVar> = (0..17).map(|index| lia.int(format!("x{index}"))).collect();
	let sum = vars.iter().fold(IntTerm::from(0), |sum, &var| sum + var);
	let wide = lia.compare(sum, Cmp::Eq, 1)?;
	assert_eq!(
		lia.check(wide, &Options::new())?,
		Answer::Unknown(Reason::AtomTooWide)
	);

	Ok(())
}

#[test]
fn length_limit() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let large = lia.compare(x, Cmp::Eq, 1_048_576)?;
	let short = Options::new().max_length(8);
	assert_eq!(
		lia.check(large, &short)?,
		Answer::Unknown(Reason::LengthLimit)
	);

	let some_large = lia.exists([x], large)?;
	let no_large = lia.not(some_large)?;
	assert_eq!(
		lia.check(no_large, &short)?,
		Answer::Unknown(Reason::LengthLimit)
	);

	let long = Options::new().max_length(32);
	assert_eq!(model(lia.check(large, &long)?).get(x), Some(1_048_576));
	assert_eq!(lia.check(no_large, &long)?, Answer::Unsat);

	Ok(())
}

#[test]
fn shadowed_existentials() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let five = lia.compare(x, Cmp::Eq, 5)?;
	let three = lia.compare(x, Cmp::Eq, 3)?;
	let four = lia.compare(x, Cmp::Eq, 4)?;
	let some_three = lia.exists([x], three)?;
	let some_four = lia.exists([x], four)?;

	let free_and_bound = lia.and([five, some_three])?;
	assert_eq!(
		model(lia.check(free_and_bound, &Options::new())?).get(x),
		Some(5)
	);

	let apart = lia.and([some_three, some_four])?;
	assert!(matches!(lia.check(apart, &Options::new())?, Answer::Sat(_)));

	let inner = lia.and([three, some_four])?;
	let nested = lia.exists([x], inner)?;
	assert!(matches!(
		lia.check(nested, &Options::new())?,
		Answer::Sat(_)
	));

	let contradiction = lia.and([three, four])?;
	let some_contradiction = lia.exists([x], contradiction)?;
	let still_unsat = lia.and([five, some_contradiction])?;
	assert_eq!(lia.check(still_unsat, &Options::new())?, Answer::Unsat);

	Ok(())
}

// Random formulas over the free variables x0, x1, x2 and up to two bound variables.

const FREE: usize = 3;
const VARS: usize = 5;
/// Bound variables range over -BOUND..=BOUND in the enumerated formulas.
const BOUND: i128 = 3;

#[derive(Clone, Debug)]
enum Tree {
	Compare(Vec<i128>, Cmp, i128),
	Congruent(Vec<i128>, i128, u128),
	Not(Box<Tree>),
	And(Vec<Tree>),
	Or(Vec<Tree>),
	Implies(Box<Tree>, Box<Tree>),
	Iff(Box<Tree>, Box<Tree>),
	Ite(Box<Tree>, Box<Tree>, Box<Tree>),
	Exists(usize, Box<Tree>),
	Forall(usize, Box<Tree>),
}

const CMPS: [Cmp; 6] = [Cmp::Eq, Cmp::Ne, Cmp::Le, Cmp::Lt, Cmp::Ge, Cmp::Gt];

impl Tree {
	/// A random formula over the variables before `scope`; quantifiers bind the next one if `quantifiers`.
	fn random(rng: &mut StdRng, depth: u32, scope: usize, quantifiers: bool) -> Tree {
		let kinds = if depth == 0 {
			2
		} else if quantifiers && scope < VARS {
			10
		} else {
			8
		};

		let sub = |rng: &mut StdRng| {
			Box::new(Tree::random(
				rng,
				depth.saturating_sub(1),
				scope,
				quantifiers,
			))
		};

		match rng.random_range(0..kinds) {
			0 => {
				let coefficients = (0..scope).map(|_| rng.random_range(-3..=3)).collect();
				Tree::Compare(
					coefficients,
					CMPS[rng.random_range(0..6)],
					rng.random_range(-4..=4),
				)
			}
			1 => {
				let coefficients = (0..scope).map(|_| rng.random_range(-3..=3)).collect();
				Tree::Congruent(
					coefficients,
					rng.random_range(-4..=4),
					rng.random_range(0..=5),
				)
			}
			2 => Tree::Not(sub(rng)),
			3 => Tree::And(vec![*sub(rng), *sub(rng)]),
			4 => Tree::Or(vec![*sub(rng), *sub(rng)]),
			5 => Tree::Implies(sub(rng), sub(rng)),
			6 => Tree::Iff(sub(rng), sub(rng)),
			7 => Tree::Ite(sub(rng), sub(rng), sub(rng)),
			kind => {
				let body = Box::new(Tree::random(rng, depth - 1, scope + 1, quantifiers));

				if kind == 8 {
					Tree::Exists(scope, body)
				} else {
					Tree::Forall(scope, body)
				}
			}
		}
	}

	/// The formula, with quantifiers bounded to -BOUND..=BOUND if `bounded`.
	fn build(&self, lia: &mut Lia, vars: &[IntVar], bounded: bool) -> Result<Expr, Error> {
		let term = |coefficients: &[i128]| {
			coefficients
				.iter()
				.zip(vars)
				.fold(IntTerm::from(0), |sum, (&a, &var)| sum + a * var)
		};

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				lia.compare(term(coefficients), *cmp, *constant)
			}
			Tree::Congruent(coefficients, constant, modulus) => {
				lia.congruent(term(coefficients), *constant, *modulus)
			}
			Tree::Not(inner) => {
				let inner = inner.build(lia, vars, bounded)?;

				lia.not(inner)
			}
			Tree::And(operands) | Tree::Or(operands) => {
				let operands = operands
					.iter()
					.map(|operand| operand.build(lia, vars, bounded))
					.collect::<Result<Vec<Expr>, Error>>()?;

				if matches!(self, Tree::And(_)) {
					lia.and(operands)
				} else {
					lia.or(operands)
				}
			}
			Tree::Implies(lhs, rhs) | Tree::Iff(lhs, rhs) => {
				let lhs = lhs.build(lia, vars, bounded)?;
				let rhs = rhs.build(lia, vars, bounded)?;

				if matches!(self, Tree::Implies(..)) {
					lia.implies(lhs, rhs)
				} else {
					lia.iff(lhs, rhs)
				}
			}
			Tree::Ite(condition, then, otherwise) => {
				let condition = condition.build(lia, vars, bounded)?;
				let then = then.build(lia, vars, bounded)?;
				let otherwise = otherwise.build(lia, vars, bounded)?;

				lia.ite(condition, then, otherwise)
			}
			Tree::Exists(var, body) | Tree::Forall(var, body) => {
				let body = body.build(lia, vars, bounded)?;
				let universal = matches!(self, Tree::Forall(..));

				let body = if bounded {
					let low = lia.compare(vars[*var], Cmp::Ge, -BOUND)?;
					let high = lia.compare(vars[*var], Cmp::Le, BOUND)?;
					let range = lia.and([low, high])?;

					if universal {
						lia.implies(range, body)?
					} else {
						lia.and([range, body])?
					}
				} else {
					body
				};

				if universal {
					lia.forall([vars[*var]], body)
				} else {
					lia.exists([vars[*var]], body)
				}
			}
		}
	}

	/// Whether the formula holds, with the quantifiers bounded to -BOUND..=BOUND.
	fn eval(&self, values: &mut [i128; VARS]) -> bool {
		let sum = |coefficients: &[i128], values: &[i128; VARS]| -> i128 {
			coefficients.iter().zip(values).map(|(a, x)| a * x).sum()
		};

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				let lhs = sum(coefficients, values);

				match cmp {
					Cmp::Eq => lhs == *constant,
					Cmp::Ne => lhs != *constant,
					Cmp::Le => lhs <= *constant,
					Cmp::Lt => lhs < *constant,
					Cmp::Ge => lhs >= *constant,
					Cmp::Gt => lhs > *constant,
				}
			}
			Tree::Congruent(coefficients, constant, modulus) => {
				let difference = sum(coefficients, values) - constant;
				match *modulus {
					0 => difference == 0,
					modulus => difference.rem_euclid(i128::try_from(modulus).expect("small")) == 0,
				}
			}
			Tree::Not(inner) => !inner.eval(values),
			Tree::And(operands) => operands.iter().all(|operand| operand.eval(values)),
			Tree::Or(operands) => operands.iter().any(|operand| operand.eval(values)),
			Tree::Implies(lhs, rhs) => !lhs.eval(values) || rhs.eval(values),
			Tree::Iff(lhs, rhs) => lhs.eval(values) == rhs.eval(values),
			Tree::Ite(condition, then, otherwise) => {
				if condition.eval(values) {
					then.eval(values)
				} else {
					otherwise.eval(values)
				}
			}
			Tree::Exists(var, body) | Tree::Forall(var, body) => {
				let saved = values[*var];
				let mut found = Vec::new();
				for value in -BOUND..=BOUND {
					values[*var] = value;
					found.push(body.eval(values));
				}

				values[*var] = saved;

				if matches!(self, Tree::Exists(..)) {
					found.contains(&true)
				} else {
					!found.contains(&false)
				}
			}
		}
	}

	/// The formula in SMT-LIB, the variables named `x0` and up.
	fn smtlib(&self) -> String {
		let term = |coefficients: &[i128]| {
			let products: Vec<String> = coefficients
				.iter()
				.enumerate()
				.map(|(index, &a)| format!("(* {} x{index})", numeral(a)))
				.collect();

			format!("(+ 0 {})", products.join(" "))
		};

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				let (op, negated) = match cmp {
					Cmp::Eq => ("=", false),
					Cmp::Ne => ("=", true),
					Cmp::Le => ("<=", false),
					Cmp::Lt => ("<", false),
					Cmp::Ge => (">=", false),
					Cmp::Gt => (">", false),
				};

				let atom = format!("({op} {} {})", term(coefficients), numeral(*constant));

				if negated {
					format!("(not {atom})")
				} else {
					atom
				}
			}
			Tree::Congruent(coefficients, constant, modulus) => {
				let difference = format!("(- {} {})", term(coefficients), numeral(*constant));
				match modulus {
					0 => format!("(= {difference} 0)"),
					modulus => format!("(= (mod {difference} {modulus}) 0)"),
				}
			}
			Tree::Not(inner) => format!("(not {})", inner.smtlib()),
			Tree::And(operands) | Tree::Or(operands) => {
				let op = if matches!(self, Tree::And(_)) {
					"and"
				} else {
					"or"
				};

				let operands: Vec<String> = operands.iter().map(Tree::smtlib).collect();

				format!("({op} {})", operands.join(" "))
			}
			Tree::Implies(lhs, rhs) => format!("(=> {} {})", lhs.smtlib(), rhs.smtlib()),
			Tree::Iff(lhs, rhs) => format!("(= {} {})", lhs.smtlib(), rhs.smtlib()),
			Tree::Ite(condition, then, otherwise) => {
				format!(
					"(ite {} {} {})",
					condition.smtlib(),
					then.smtlib(),
					otherwise.smtlib()
				)
			}
			Tree::Exists(var, body) => format!("(exists ((x{var} Int)) {})", body.smtlib()),
			Tree::Forall(var, body) => format!("(forall ((x{var} Int)) {})", body.smtlib()),
		}
	}
}

fn numeral(value: i128) -> String {
	if value < 0 {
		format!("(- {})", value.unsigned_abs())
	} else {
		value.to_string()
	}
}

/// The values of the free variables in `model`, 0 for those it does not constrain.
fn free_values(model: &Assignment, vars: &[IntVar]) -> [i128; VARS] {
	let mut values = [0; VARS];
	values
		.iter_mut()
		.zip(&vars[..FREE])
		.for_each(|(value, &var)| *value = model.get(var).unwrap_or(0));

	values
}

/// Every assignment of the free variables in -BOUND..=BOUND.
fn grid() -> Vec<[i128; VARS]> {
	(-BOUND..=BOUND)
		.flat_map(|a| {
			(-BOUND..=BOUND).flat_map(move |b| (-BOUND..=BOUND).map(move |c| [a, b, c, 0, 0]))
		})
		.collect()
}

/// Checks the answer for `tree` against enumeration. A model must satisfy it, unsat must leave no solution on the
/// grid, and pinning the free variables to a grid point must be satisfiable exactly where the formula holds.
fn agrees(rng: &mut StdRng, tree: &Tree) -> Result<(), Error> {
	let mut lia = Lia::new();
	let vars: Vec<IntVar> = (0..VARS)
		.map(|index| lia.int(format!("x{index}")))
		.collect();

	let expr = tree.build(&mut lia, &vars, true)?;

	match lia.check(expr, &Options::new())? {
		Answer::Sat(model) => assert!(
			tree.eval(&mut free_values(&model, &vars)),
			"{tree:?} {model}"
		),
		Answer::Unsat => assert!(
			grid().iter_mut().all(|values| !tree.eval(values)),
			"{tree:?}"
		),
		other => panic!("{other} for {tree:?}"),
	}

	for _ in 0..4 {
		let mut point = [0; VARS];
		for value in &mut point[..FREE] {
			*value = rng.random_range(-BOUND..=BOUND);
		}

		let pins = vars
			.iter()
			.zip(&point[..FREE])
			.map(|(&var, &value)| lia.compare(var, Cmp::Eq, value))
			.collect::<Result<Vec<Expr>, Error>>()?;

		let pinned = lia.and(pins.into_iter().chain([expr]))?;
		let holds = matches!(lia.check(pinned, &Options::new())?, Answer::Sat(_));
		assert_eq!(holds, tree.eval(&mut point), "{tree:?} at {point:?}");
	}

	Ok(())
}

#[test]
fn random_quantifier_free() -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(1);
	for _ in 0..60 {
		let tree = Tree::random(&mut rng, 3, FREE, false);
		agrees(&mut rng, &tree)?;
	}

	Ok(())
}

#[test]
fn random_bounded_quantifiers() -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(2);
	for _ in 0..40 {
		let tree = Tree::random(&mut rng, 3, FREE, true);
		agrees(&mut rng, &tree)?;
	}

	Ok(())
}

/// Random formulas with unbounded quantifiers against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_against_z3() -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(3);

	for _ in 0..200 {
		let tree = Tree::random(&mut rng, 3, FREE, true);
		let mut lia = Lia::new();
		let vars: Vec<IntVar> = (0..VARS)
			.map(|index| lia.int(format!("x{index}")))
			.collect();

		let expr = tree.build(&mut lia, &vars, false)?;
		let ours = lia.check(expr, &Options::new())?;

		let declarations = (0..FREE)
			.map(|index| format!("(declare-const x{index} Int)"))
			.collect::<Vec<String>>()
			.join(" ");

		let script = format!("{declarations}(assert {})(check-sat)", tree.smtlib());
		let mut z3 = Command::new("z3")
			.args(["-smt2", "-T:20", "-in"])
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.spawn()
			.expect("z3 on PATH");

		z3.stdin
			.take()
			.expect("piped")
			.write_all(script.as_bytes())
			.expect("z3 reads the script");

		let output = z3.wait_with_output().expect("z3 answers");
		let theirs = String::from_utf8_lossy(&output.stdout).trim().to_owned();
		if matches!(theirs.as_str(), "sat" | "unsat") {
			assert_eq!(ours.to_string(), theirs, "{script}");
		}
	}

	Ok(())
}
