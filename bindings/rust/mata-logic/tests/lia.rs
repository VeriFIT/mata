//! Linear integer arithmetic, against known answers, enumeration and z3.

use std::fmt;
use std::io::Write;
use std::ops::{Add, Mul};
use std::process::{Command, Stdio};

use itertools::{Itertools, iproduct, izip};
use mata_logic::lia::{
	Answer, Assignment, BigInt, BoolVar, Cmp, Expr, IntTerm, IntVar, Lia, Reason, Value, Variable,
};
use mata_logic::{Error, Options};
use num_integer::gcd;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::seq::index::sample;
use rand::{RngExt, SeedableRng};

fn model(answer: Answer) -> Assignment {
	match answer {
		Answer::Sat(model) => model,
		other => panic!("expected sat, found {other}"),
	}
}

/// The value of `var` in `model`, 0 if the model leaves it out.
fn int(model: &Assignment, var: IntVar) -> i128 {
	model
		.get(var)
		.map_or(0, |value| i128::try_from(value).expect("a value of i128"))
}

/// `count` integer variables named `prefix0` and up.
fn ints(lia: &mut Lia, prefix: &str, count: usize) -> Vec<IntVar> {
	(0..count)
		.map(|index| lia.int(format!("{prefix}{index}")))
		.collect()
}

/// `exists a, b >= 0. 3a + 5b = n`.
fn payable(lia: &mut Lia, n: IntVar) -> Result<Expr, Error> {
	let a = lia.int("a");
	let b = lia.int("b");
	let paid = lia.compare(3 * a + 5 * b, Cmp::Eq, n)?;
	let a_natural = lia.compare(a, Cmp::Ge, 0)?;
	let b_natural = lia.compare(b, Cmp::Ge, 0)?;
	let body = lia.and([paid, a_natural, b_natural])?;

	lia.exists([a, b], body)
}

/// `n >= from => payable(n)`, with `n`.
fn coins(lia: &mut Lia, from: i128) -> Result<(IntVar, Expr), Error> {
	let n = lia.int("n");
	let payable = payable(lia, n)?;
	let large = lia.compare(n, Cmp::Ge, from)?;
	let claim = lia.implies(large, payable)?;

	Ok((n, claim))
}

/// `forall n. n >= from => exists a, b >= 0. 3a + 5b = n`.
fn every_payable(lia: &mut Lia, from: i128) -> Result<Expr, Error> {
	let (n, claim) = coins(lia, from)?;
	lia.forall([n], claim)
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
	let every = every_payable(&mut lia, 8)?;
	assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);

	let (n, claim) = coins(&mut lia, 7)?;
	let counterexample = model(lia.counterexample(claim, &Options::new())?);
	assert_eq!(counterexample.get_i128(n), Some(7));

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
	assert_eq!((found.get_i128(x), found.get_i128(y)), (Some(3), Some(2)));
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
	// `forall x exists y forall z. z > y + c => z > x` holds for every c, with
	// `y = x - c`.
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
	assert_eq!(
		model(lia.check(unique, &Options::new())?).get_i128(x),
		Some(3)
	);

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
		model(lia.check(big, &Options::new())?).get_i128(x),
		Some((1 << 100) + 3)
	);

	let negative = lia.compare(x, Cmp::Eq, -(1_i128 << 120))?;
	assert_eq!(
		model(lia.check(negative, &Options::new())?).get_i128(x),
		Some(-(1 << 120))
	);

	// `z >= 2y >= 2^127` takes z past i128, with or without z even.
	let y = lia.int("y");
	let z = lia.int("z");
	let half = lia.compare(x, Cmp::Ge, 1_i128 << 125)?;
	let above = lia.compare(y, Cmp::Ge, x + (1_i128 << 125))?;
	let double = lia.compare(z, Cmp::Ge, 2 * y)?;
	let removed = lia.and([half, above, double])?;
	let even = lia.congruent(z, 0, 2)?;
	let searched = lia.and([removed, even])?;

	let least = BigInt::from(1) << 125;

	for (all, modulus) in [(removed, 1), (searched, 2)] {
		let found = model(lia.check(all, &Options::new())?);
		let [x, y, z] = [x, y, z].map(|var| found.get(var).expect("a free variable"));
		assert!(*x >= least && *y >= x + &least && *z >= y * 2, "{found}");
		assert_eq!(z % modulus, BigInt::ZERO, "{found}");
	}

	Ok(())
}

/// `x_0 = 1` and `x_(i+1) = 2*x_i` for i below `n`, with `x_0` to `x_n`.
fn doubling(lia: &mut Lia, n: usize) -> Result<(Vec<IntVar>, Expr), Error> {
	let xs = ints(lia, "x", n + 1);
	let first = lia.compare(xs[0], Cmp::Eq, 1)?;
	let links = xs
		.iter()
		.tuple_windows()
		.map(|(&x, &next)| lia.compare(next, Cmp::Eq, 2 * x))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let chain = lia.and(links.into_iter().chain([first]))?;

	Ok((xs, chain))
}

#[test]
fn doubling_chain() -> Result<(), Error> {
	for (n, opened) in iproduct!([130, 200], [false, true]) {
		let mut lia = Lia::new();
		let (xs, chain) = doubling(&mut lia, n)?;

		let claim = if opened {
			lia.exists(xs.iter().copied(), chain)?
		} else {
			chain
		};

		let found = model(lia.check(claim, &Options::new())?);

		for (i, &x) in xs.iter().enumerate() {
			assert_eq!(found.get(x), Some(&(BigInt::from(1) << i)), "{found}");
		}
	}

	Ok(())
}

#[test]
fn huge_negative() -> Result<(), Error> {
	// x <= -2y - 2z <= -2^127 and x = 0 (mod 3) put x below the least i128.
	let mut lia = Lia::new();
	let [x, y, z, threes, fives] = ["x", "y", "z", "threes", "fives"].map(|name| lia.int(name));
	let low_y = lia.compare(y, Cmp::Ge, 1_i128 << 125)?;
	let low_z = lia.compare(z, Cmp::Ge, 1_i128 << 125)?;
	let below = lia.compare(x, Cmp::Le, -2 * y - 2 * z)?;
	let third = lia.congruent(x, 0, 3)?;
	let negative_threes = lia.compare(threes, Cmp::Lt, 0)?;
	let negative_fives = lia.compare(fives, Cmp::Lt, 0)?;
	let other = lia.compare(3 * threes + 5 * fives, Cmp::Ne, x)?;
	let body = lia.or([negative_threes, negative_fives, other])?;
	let gap = lia.forall([threes, fives], body)?;
	let all = lia.and([low_y, low_z, below, third, gap])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get(var).expect("a free variable"));
	let least = BigInt::from(1) << 125;
	assert!(*y >= least && *z >= least && *x <= (y + z) * -2, "{found}");
	assert_eq!(x % 3, BigInt::ZERO, "{found}");

	Ok(())
}

#[test]
fn large_recipes() -> Result<(), Error> {
	// With y and z from 2^125 on, `2y + 2z + 1` and `8y` are past i128.
	let mut lia = Lia::new();
	let [sum, y, z, a, b] = ["sum", "y", "z", "a", "b"].map(|name| lia.int(name));
	let low_y = lia.compare(y, Cmp::Ge, 1_i128 << 125)?;
	let low_z = lia.compare(z, Cmp::Ge, 1_i128 << 125)?;
	let unit = lia.compare(sum, Cmp::Eq, 2 * y + 2 * z + 1)?;
	let divisible = lia.compare(3 * a + 2 * b, Cmp::Eq, 8 * y)?;
	let all = lia.and([low_y, low_z, unit, divisible])?;
	let found = model(lia.check(all, &Options::new())?);
	let [sum, y, z, a, b] = [sum, y, z, a, b].map(|var| found.get(var).expect("a free variable"));
	let least = BigInt::from(1) << 125;
	assert!(*y >= least && *z >= least, "{found}");
	assert_eq!(*sum, y * 2 + z * 2 + 1, "{found}");
	assert_eq!(a * 3 + b * 2, y * 8, "{found}");

	Ok(())
}

#[test]
fn far_limit() -> Result<(), Error> {
	// Either disjunct needs x >= 2^127, past i128.
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let low_y = lia.compare(y, Cmp::Ge, 1_i128 << 125)?;
	let low_z = lia.compare(z, Cmp::Ge, 1_i128 << 125)?;
	let sum = lia.compare(x, Cmp::Ge, 2 * y + 2 * z)?;
	let quadruple = lia.compare(x, Cmp::Gt, 4 * y)?;
	let either = lia.or([sum, quadruple])?;
	let all = lia.and([low_y, low_z, either])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get(var).expect("a free variable"));
	let least = BigInt::from(1) << 125;
	assert!(*y >= least && *z >= least, "{found}");
	assert!(*x >= y * 2 + z * 2 || *x > y * 4, "{found}");

	Ok(())
}

#[test]
fn large_sums() -> Result<(), Error> {
	// At x and y in [2^125, 2^125 + 1], 4x and 5y are past i128 and
	// `4x - 5y <= 1` holds. So `x - y + 8` is a sum of threes and fives, 8 or 9,
	// not 7.
	let mut lia = Lia::new();
	let [x, y, a, b] = ["x", "y", "a", "b"].map(|name| lia.int(name));
	let atom = lia.compare(4 * x - 5 * y, Cmp::Le, 1)?;
	let negative_a = lia.compare(a, Cmp::Lt, 0)?;
	let negative_b = lia.compare(b, Cmp::Lt, 0)?;
	let other = lia.compare(3 * a + 5 * b, Cmp::Ne, x - y + 8)?;
	let body = lia.or([negative_a, negative_b, other])?;
	let gap = lia.forall([a, b], body)?;
	let both = lia.and([atom, gap])?;
	let mut conjuncts = vec![lia.not(both)?];
	let low = 1_i128 << 125;

	for var in [x, y] {
		conjuncts.push(lia.compare(var, Cmp::Ge, low)?);
		conjuncts.push(lia.compare(var, Cmp::Le, low + 1)?);
	}

	let all = lia.and(conjuncts)?;
	let found = model(lia.check(all, &Options::new())?);
	let [x, y] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(matches!(x - y, 0 | 1), "{found}");

	// With x and y from 2^126 - 1 on, `2x + y` is past i128 and b is false.
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let b = lia.bool("b");
	let low_x = lia.compare(x, Cmp::Ge, (1_i128 << 126) - 1)?;
	let low_y = lia.compare(y, Cmp::Ge, (1_i128 << 126) - 1)?;
	let atom = lia.compare(2 * x + y, Cmp::Le, 0)?;
	let holds = lia.holds(b);
	let defined = lia.iff(holds, atom)?;
	let all = lia.and([low_x, low_y, defined])?;
	let found = model(lia.check(all, &Options::new())?);
	assert_eq!(found.get_bool(b), Some(false), "{found}");

	Ok(())
}

/// `4x` is `-2^127`, which is 2 modulo 5, and `4x - 2` overflows 128 bits.
#[test]
fn congruence_bounds() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let low = lia.compare(x, Cmp::Eq, -(1_i128 << 125))?;
	let congruent = lia.congruent(4 * x, 2, 5)?;

	let defined_value = |lia: &mut Lia, var: BoolVar| -> Result<Option<bool>, Error> {
		let holds = lia.holds(var);
		let defined = lia.iff(holds, congruent)?;
		let both = lia.and([low, defined])?;

		Ok(model(lia.check(both, &Options::new())?).get_bool(var))
	};

	assert_eq!(defined_value(&mut lia, b)?, Some(true));
	// A Bool made after the congruence gets the same value.
	let c = lia.bool("c");
	assert_eq!(defined_value(&mut lia, c)?, Some(true));

	let direct = lia.and([low, congruent])?;
	let value = model(lia.check(direct, &Options::new())?).get_i128(x);
	assert_eq!(value, Some(-(1 << 125)));

	let incongruent = lia.not(congruent)?;
	let negated = lia.and([low, incongruent])?;
	assert_eq!(lia.check(negated, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn minimum_difference() -> Result<(), Error> {
	// The least i128 has no negation, but each difference here fits.
	let mut lia = Lia::new();
	let x = lia.int("x");
	let truth = lia.constant(true);
	assert_eq!(lia.compare(i128::MIN, Cmp::Eq, i128::MIN)?, truth);
	assert_eq!(lia.compare(x * i128::MIN, Cmp::Le, x * i128::MIN)?, truth);
	assert_eq!(lia.congruent(i128::MIN, i128::MIN, 1)?, truth);

	let even = lia.congruent(x, 0, 2)?;
	assert_eq!(lia.congruent(x + i128::MIN, i128::MIN, 2)?, even);

	Ok(())
}

/// `2x = 2^60 (mod 2^100 + 1)`, solved by x = 2^59, and random congruences over
/// 1 to 3 variables.
#[test]
fn congruence_witnesses() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let modulus = (1_i128 << 100) + 1;
	let large = lia.congruent(2 * x, 1_i128 << 60, modulus.unsigned_abs())?;
	let value = model(lia.check(large, &Options::new())?).get_i128(x);
	assert_eq!(value.map(|value| value.rem_euclid(modulus)), Some(1 << 59));

	let mut rng = StdRng::seed_from_u64(12);

	for _ in 0..300 {
		let mut lia = Lia::new();
		let factor = rng.random_range(1..=6);
		let modulus: i128 = factor * rng.random_range(2..1 << 59);
		let vars = ints(&mut lia, "x", rng.random_range(1..=3));

		let coefficients: Vec<i128> = vars
			.iter()
			.map(|_| {
				let a = factor * rng.random_range(1..modulus / factor);
				if rng.random_bool(0.5) { a } else { -a }
			})
			.collect();

		let constant = rng.random_range(-modulus..modulus);

		let term = coefficients
			.iter()
			.zip(&vars)
			.map(|(&a, &var)| a * var)
			.sum::<IntTerm>();

		let congruence = lia.congruent(term, constant, modulus.unsigned_abs())?;
		let answer = lia.check(congruence, &Options::new())?;

		let common = coefficients.iter().fold(modulus, |g, &a| gcd(g, a));
		if constant % common != 0 {
			assert_eq!(answer, Answer::Unsat);
			continue;
		}

		// Below 2^62 each, so the products of residues fit.
		let model = model(answer);
		let sum = coefficients.iter().zip(&vars).fold(0, |sum, (&a, &var)| {
			let value = model.get_i128(var).expect("a value");
			(sum + a.rem_euclid(modulus) * value.rem_euclid(modulus)) % modulus
		});
		assert_eq!(sum, constant.rem_euclid(modulus));
	}

	Ok(())
}

#[test]
fn equation_witnesses() -> Result<(), Error> {
	// Both equations have models that fit i128.
	let mut lia = Lia::new();
	let [a, b, c] = ["a", "b", "c"].map(|name| lia.int(name));
	let target = 1_i128 << 125;
	let two = lia.compare(7 * a + 9 * b, Cmp::Eq, target)?;
	let found = model(lia.check(two, &Options::new())?);
	let [a_value, b_value] = [a, b].map(|var| found.get_i128(var).expect("a free variable"));
	assert_eq!(7 * a_value + 9 * b_value, target, "{found}");

	let three = lia.compare(6 * a + 10 * b + 15 * c, Cmp::Eq, target + 1)?;
	let found = model(lia.check(three, &Options::new())?);
	let [a, b, c] = [a, b, c].map(|var| found.get_i128(var).expect("a free variable"));
	assert_eq!(6 * a + 10 * b + 15 * c, target + 1, "{found}");

	Ok(())
}

#[test]
fn errors() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	assert_eq!(
		lia.compare(x * i128::MAX * 2, Cmp::Le, 0),
		Err(Error::NumberTooLarge)
	);
	assert_eq!(
		lia.compare(x, Cmp::Le, 1_i128 << 126),
		Err(Error::NumberTooLarge)
	);
	assert_eq!(lia.congruent(x, 0, u128::MAX), Err(Error::NumberTooLarge));
	assert_eq!(
		lia.congruent(x * i128::MAX * 2, 0, 1),
		Err(Error::NumberTooLarge)
	);
	assert_eq!(lia.rem_euclid(x, 0), Err(Error::DivisionByZero));
	assert_eq!(lia.div_euclid(x, i128::MIN), Err(Error::NumberTooLarge));
	assert_eq!(
		lia.div_euclid((1_i128 << 126) * x + 1, 3),
		Err(Error::NumberTooLarge)
	);

	let mut other = Lia::new();
	let foreign = other.constant(true);
	assert_eq!(lia.not(foreign), Err(Error::ForeignExpr));
	assert_eq!(lia.check(foreign, &Options::new()), Err(Error::ForeignExpr));

	// 1100 nested equivalences are too deep, a conjunction of 1100 comparisons is
	// not.
	let atoms: Vec<Expr> = (0..1100)
		.map(|bound| lia.compare(x, Cmp::Le, bound))
		.collect::<Result<_, _>>()?;

	let chain = atoms[1..]
		.iter()
		.try_fold(atoms[0], |chain, &atom| lia.iff(atom, chain));

	assert_eq!(chain, Err(Error::NestingTooDeep { max: 1000 }));
	assert!(lia.and(atoms).is_ok());

	Ok(())
}

#[test]
fn closed_extremes() -> Result<(), Error> {
	let mut lia = Lia::new();
	let truth = lia.constant(true);
	let falsity = lia.constant(false);
	assert_eq!(lia.compare(i128::MIN, Cmp::Le, 0)?, truth);
	assert_eq!(lia.compare(0, Cmp::Ge, i128::MIN)?, truth);
	assert_eq!(lia.compare(i128::MIN, Cmp::Eq, 0)?, falsity);
	assert_eq!(lia.congruent(i128::MIN, 0, 2)?, truth);
	assert_eq!(lia.congruent(i128::MIN, 0, 3)?, falsity);

	Ok(())
}

#[test]
fn compare_extremes() -> Result<(), Error> {
	// The sides of each comparison differ by at least 2^127 - 1.
	let mut lia = Lia::new();
	let x = lia.int("x");
	let truth = lia.constant(true);
	let falsity = lia.constant(false);
	assert_eq!(lia.compare(i128::MAX, Cmp::Lt, 0)?, falsity);
	assert_eq!(lia.compare(0, Cmp::Gt, i128::MAX)?, falsity);
	assert_eq!(lia.compare(i128::MIN, Cmp::Ge, 0)?, falsity);
	assert_eq!(lia.compare(0, Cmp::Le, i128::MIN)?, falsity);
	assert_eq!(lia.compare(i128::MIN, Cmp::Lt, i128::MAX)?, truth);
	assert_eq!(lia.compare(i128::MAX, Cmp::Gt, i128::MIN)?, truth);
	assert_eq!(lia.compare(i128::MAX, Cmp::Eq, i128::MIN)?, falsity);
	assert_eq!(lia.compare(x + i128::MAX, Cmp::Lt, x)?, falsity);
	assert_eq!(lia.compare(x, Cmp::Le, x + i128::MIN)?, falsity);

	// `2^128 - 1` is a multiple of 3 and odd.
	assert_eq!(lia.congruent(i128::MAX, i128::MIN, 3)?, truth);
	assert_eq!(lia.congruent(i128::MAX, i128::MIN, 2)?, falsity);
	assert_eq!(lia.congruent(i128::MAX, i128::MIN, 1)?, truth);
	assert_eq!(lia.congruent(i128::MAX, i128::MIN, u128::MAX)?, truth);
	assert_eq!(lia.congruent(x + i128::MAX, x + i128::MIN, 0)?, falsity);

	Ok(())
}

#[test]
fn unknown() -> Result<(), Error> {
	let mut lia = Lia::new();
	let every = every_payable(&mut lia, 8)?;
	let options = Options::new().max_states(1);
	assert_eq!(
		lia.counterexample(every, &options)?,
		Answer::Unknown(Reason::StateLimit)
	);

	// An equation over 17 variables is too wide.
	let vars = ints(&mut lia, "x", 17);
	let sum = vars
		.iter()
		.zip([2, 3].into_iter().cycle())
		.map(|(&var, coefficient)| coefficient * var)
		.sum::<IntTerm>();

	let mut conjuncts = vars
		.iter()
		.map(|&var| lia.compare(var, Cmp::Ge, 0))
		.collect::<Result<Vec<Expr>, Error>>()?;

	conjuncts.push(lia.compare(sum, Cmp::Eq, 31)?);
	let wide = lia.and(conjuncts)?;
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
	// x >= 2^20, x = 1 (mod 3) and x even need 22 bits.
	let low = lia.compare(x, Cmp::Ge, 1_048_576)?;
	let residue = lia.congruent(x, 1, 3)?;
	let even = lia.congruent(x, 0, 2)?;
	let large = lia.and([low, residue, even])?;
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
	let found = model(lia.check(large, &long)?);
	let value = found.get_i128(x).expect("x is free");
	assert!(value >= 1_048_576 && value % 6 == 4, "{found}");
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
		model(lia.check(free_and_bound, &Options::new())?).get_i128(x),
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

#[test]
fn divisions() -> Result<(), Error> {
	for (remainder, quotient) in [(true, false), (false, true), (true, true)] {
		for divisor in [-3_i128, 2, 5] {
			let mut lia = Lia::new();
			let x = lia.int("x");

			for value in -7_i128..=7 {
				let dividend = 2 * value + 1;
				let pinned = lia.compare(x, Cmp::Eq, value)?;
				let mut right = vec![pinned];
				let mut wrong = Vec::new();

				if remainder {
					let term = lia.rem_euclid(2 * x + 1, divisor)?;
					let expected = dividend.rem_euclid(divisor);
					right.push(lia.compare(term.clone(), Cmp::Eq, expected)?);
					wrong.push(lia.compare(term, Cmp::Ne, expected)?);
				}

				if quotient {
					let term = lia.div_euclid(2 * x + 1, divisor)?;
					let expected = dividend.div_euclid(divisor);
					right.push(lia.compare(term.clone(), Cmp::Eq, expected)?);
					wrong.push(lia.compare(term, Cmp::Ne, expected)?);
				}

				let right = lia.and(right)?;
				let some_wrong = lia.or(wrong)?;
				let wrong = lia.and([pinned, some_wrong])?;
				assert!(matches!(lia.check(right, &Options::new())?, Answer::Sat(_)));
				assert_eq!(
					lia.check(wrong, &Options::new())?,
					Answer::Unsat,
					"{dividend} by {divisor}"
				);
			}
		}
	}

	let mut lia = Lia::new();
	let x = lia.int("x");
	let cases = [
		(lia.rem_euclid(-7, 3)?, IntTerm::from(2)),
		(lia.div_euclid(7, -3)?, IntTerm::from(-2)),
		(lia.rem_euclid(x, -1)?, IntTerm::from(0)),
		(lia.div_euclid(x, -1)?, -x),
	];

	for (division, expected) in cases {
		let equal = lia.compare(division, Cmp::Eq, expected)?;
		assert_eq!(lia.counterexample(equal, &Options::new())?, Answer::Unsat);
	}

	Ok(())
}

#[test]
fn divisor_multiples() -> Result<(), Error> {
	for divisor in [-4_i128, 2, 8] {
		for factor in [1_i128, -3] {
			let mut lia = Lia::new();
			let x = lia.int("x");
			let multiple = factor * divisor.abs();

			for value in -9_i128..=9 {
				let dividend = 2 * value + 1;
				let expected = multiple * dividend.div_euclid(divisor);
				let pinned = lia.compare(x, Cmp::Eq, value)?;
				let quotient = lia.div_euclid(2 * x + 1, divisor)?;
				let term = multiple * quotient.clone();
				let equal = lia.compare(term.clone(), Cmp::Eq, expected)?;
				let below = lia.compare(term.clone(), Cmp::Le, expected)?;
				let right = lia.and([pinned, equal, below])?;
				let differs = lia.compare(term, Cmp::Ne, expected)?;
				let wrong = lia.and([pinned, differs])?;
				assert!(matches!(lia.check(right, &Options::new())?, Answer::Sat(_)));
				assert_eq!(
					lia.check(wrong, &Options::new())?,
					Answer::Unsat,
					"{multiple} * ({dividend} div {divisor})"
				);

				let plain = lia.compare(quotient, Cmp::Ne, dividend.div_euclid(divisor))?;
				let plain = lia.and([pinned, plain])?;
				assert_eq!(lia.check(plain, &Options::new())?, Answer::Unsat);
			}
		}
	}

	let mut lia = Lia::new();
	let x = lia.int("x");
	let quotient = lia.div_euclid(x, 8)?;
	let remainder = lia.rem_euclid(x, 8)?;
	let multiple = lia.compare(8 * quotient, Cmp::Eq, 16)?;
	let rest = lia.compare(remainder, Cmp::Eq, 3)?;
	let both = lia.and([multiple, rest])?;
	assert_eq!(
		model(lia.check(both, &Options::new())?).get_i128(x),
		Some(19)
	);

	let word = 1_i128 << 32;
	let quotient = lia.div_euclid(x, word)?;
	let remainder = lia.rem_euclid(x, word)?;
	let split = lia.compare(word * quotient, Cmp::Eq, x - remainder)?;
	assert_eq!(lia.counterexample(split, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn multiples_overflow() -> Result<(), Error> {
	// `2 * ((2^126 - 3)x div 2) <= y`, whose coefficient 2^126 - 3 is just below
	// the limit 2^126.
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let factor = (1_i128 << 126) - 3;
	let quotient = lia.div_euclid(x * factor, 2)?;
	let below = lia.compare(2 * quotient, Cmp::Le, y)?;
	let found = model(lia.check(below, &Options::new())?);
	let [x, y] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(2 * (x * factor).div_euclid(2) <= y, "{found}");

	Ok(())
}

#[test]
fn divisions_under_quantifiers() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let quotient = lia.div_euclid(x, 3)?;
	let remainder = lia.rem_euclid(x, 3)?;
	let split = lia.compare(x, Cmp::Eq, 3 * quotient.clone() + remainder.clone())?;
	let every = lia.forall([x], split)?;
	assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);

	let sum = lia.rem_euclid(x + y, 5)?;
	let zero = lia.compare(sum, Cmp::Eq, 0)?;
	let some_y = lia.exists([y], zero)?;
	let every_x = lia.forall([x], some_y)?;
	assert_eq!(lia.counterexample(every_x, &Options::new())?, Answer::Unsat);

	let every_y = lia.forall([y], zero)?;
	let some_x = lia.exists([x], every_y)?;
	assert_eq!(lia.check(some_x, &Options::new())?, Answer::Unsat);

	let one = lia.compare(remainder.clone(), Cmp::Eq, 1)?;
	let two = lia.compare(remainder, Cmp::Eq, 2)?;
	let some_two = lia.exists([x], two)?;
	let free_and_bound = lia.and([one, some_two])?;
	let found = model(lia.check(free_and_bound, &Options::new())?);
	assert_eq!(found.get_i128(x).map(|x| x.rem_euclid(3)), Some(1));
	assert!(found.iter().all(|(var, _, _)| var == Variable::Int(x)));

	let every_one = lia.forall([x], one)?;
	let contradiction = lia.and([one, every_one])?;
	assert_eq!(lia.check(contradiction, &Options::new())?, Answer::Unsat);

	let half = lia.rem_euclid(quotient, 2)?;
	let odd = lia.compare(half, Cmp::Eq, 1)?;
	let low = lia.compare(x, Cmp::Ge, 0)?;
	let high = lia.compare(x, Cmp::Lt, 6)?;
	let window = lia.and([odd, low, high])?;
	let found = model(lia.check(window, &Options::new())?);
	assert!(found.get_i128(x).is_some_and(|x| (3..6).contains(&x)));

	let inner = lia.rem_euclid(y, 3)?;
	let outer = lia.rem_euclid(x + inner, 5)?;
	let four = lia.compare(outer, Cmp::Eq, 4)?;
	let some_x = lia.exists([x], four)?;
	let every_y = lia.forall([y], some_x)?;
	assert_eq!(lia.counterexample(every_y, &Options::new())?, Answer::Unsat);

	let every_y = lia.forall([y], four)?;
	let some_x = lia.exists([x], every_y)?;
	assert_eq!(lia.check(some_x, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn remainder_alone() -> Result<(), Error> {
	// `-x mod (2^125 + 1) <= 5`, with the quotient of the same division made
	// first.
	let mut lia = Lia::new();
	let x = lia.int("x");
	let n = (1_i128 << 125) + 1;
	lia.div_euclid(-x, n)?;
	let remainder = lia.rem_euclid(-x, n)?;
	let small = lia.compare(remainder, Cmp::Le, 5)?;
	let found = model(lia.check(small, &Options::new())?);
	let value = found.get_i128(x).expect("x is free");
	assert!((-value).rem_euclid(n) <= 5, "{found}");

	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let n = 1_i128 << 125;
	let quotient = lia.div_euclid(-x - y, n)?;
	let below = lia.compare(quotient * n, Cmp::Le, z)?;
	let found = model(lia.check(below, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!((-x - y).div_euclid(n) * n <= z, "{found}");

	Ok(())
}

/// `not (b mod 968 <= b mod 53 and a mod 533 = a - b) and not (b div 432 <= a div
/// 492 and 0 < b mod 554)`.
fn hidden_parts(lia: &mut Lia, a: IntVar, b: IntVar) -> Result<Expr, Error> {
	let low = lia.rem_euclid(b, -968)?;
	let high = lia.rem_euclid(b, 53)?;
	let ordered = lia.compare(low, Cmp::Le, high)?;
	let rest = lia.rem_euclid(a, 533)?;
	let difference = lia.compare(rest, Cmp::Eq, a - b)?;
	let first = lia.and([ordered, difference])?;
	let first = lia.not(first)?;

	let left = lia.div_euclid(b, 432)?;
	let right = lia.div_euclid(a, 492)?;
	let below = lia.compare(left, Cmp::Le, right)?;
	let positive = lia.rem_euclid(b, -554)?;
	let positive = lia.compare(positive, Cmp::Gt, 0)?;
	let second = lia.and([below, positive])?;
	let second = lia.not(second)?;

	lia.and([first, second])
}

#[test]
fn one_column_models() -> Result<(), Error> {
	let mut lia = Lia::new();
	let a = lia.int("a");
	let b = lia.int("b");
	let formula = hidden_parts(&mut lia, a, b)?;
	let short = Options::new().max_states(1000).max_length(1);
	assert!(matches!(lia.check(formula, &short)?, Answer::Sat(_)));

	let options = Options::new().max_states(1000);
	let found = model(lia.check(formula, &options)?);
	let a = found.get_i128(a).expect("a is free");
	let b = found.get_i128(b).expect("b is free");
	let first = b.rem_euclid(968) <= b.rem_euclid(53) && a.rem_euclid(533) == a - b;
	let second = b.div_euclid(432) <= a.div_euclid(492) && b.rem_euclid(554) > 0;
	assert!(!(first || second), "{found}");

	let x = lia.int("x");
	let y = lia.int("y");
	let flag = lia.bool("flag");
	let remainder = lia.rem_euclid(x + 2 * y, 7)?;
	let three = lia.compare(remainder, Cmp::Eq, 3)?;
	let quotient = lia.div_euclid(y, 5)?;
	let two = lia.compare(quotient, Cmp::Eq, 2)?;
	let set = lia.holds(flag);
	let all = lia.and([three, two, set])?;
	let found = model(lia.check(all, &Options::new())?);
	let x = found.get_i128(x).expect("x is free");
	let y = found.get_i128(y).expect("y is free");
	assert_eq!(
		((x + 2 * y).rem_euclid(7), y.div_euclid(5)),
		(3, 2),
		"{found}"
	);
	assert_eq!(found.get_bool(flag), Some(true));

	let parity = lia.rem_euclid(x + 2 * y, 2)?;
	let even = lia.compare(parity, Cmp::Eq, 0)?;
	let odd = lia.rem_euclid(x + 2 * y, 14)?;
	let odd = lia.compare(odd, Cmp::Eq, 3)?;
	let both = lia.and([even, odd])?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	Ok(())
}

/// `forall x1..x5. exists y.` five comparisons of the `x_i`, y and their
/// quotients by 2, 3 and 4.
fn mix_ex4(lia: &mut Lia) -> Result<Expr, Error> {
	let [x1, x2, x3, x4, x5] = ["x1", "x2", "x3", "x4", "x5"].map(|name| lia.int(name));
	let y = lia.int("y");
	let x1_2 = lia.div_euclid(x1, 2)?;
	let x2_2 = lia.div_euclid(x2, 2)?;
	let y_2 = lia.div_euclid(y, 2)?;
	let x2_3 = lia.div_euclid(x2, 3)?;
	let x3_4 = lia.div_euclid(x3, 4)?;
	let y_3 = lia.div_euclid(y, 3)?;
	let y_4 = lia.div_euclid(y, 4)?;

	let first = x1_2.clone() - 4 * x4 - 5 * x3 + x2_2.clone() + 2;
	let first = lia.compare(first, Cmp::Lt, y_4.clone())?;
	let second = lia.compare(-5 * y, Cmp::Ge, x2_2 + 3 * x1)?;
	let third = lia.compare(y_3, Cmp::Ge, x1_2 + 3 * x3 + 4 * x4 - 3 * x2 + 2)?;
	let fourth = lia.compare(x3_4 - 5 * x1 + 4 * x2, Cmp::Gt, y_4)?;
	let fifth = lia.compare(x2_3 - 3 * x1 + 1, Cmp::Eq, y_2)?;
	let body = lia.and([first, second, third, fourth, fifth])?;
	let some_y = lia.exists([y], body)?;

	lia.forall([x1, x2, x3, x4, x5], some_y)
}

#[test]
fn zero_instances() -> Result<(), Error> {
	// At x = 0 the quotient y div 4 is at least 3 and at most -1.
	let mut lia = Lia::new();
	let claim = mix_ex4(&mut lia)?;
	let options = Options::new().max_states(1000);
	assert_eq!(lia.check(claim, &options)?, Answer::Unsat);

	let x = lia.int("x");
	let y = lia.int("y");
	let flag = lia.bool("flag");
	let quotient = lia.div_euclid(y, 3)?;
	let next = lia.compare(quotient, Cmp::Eq, x + 1)?;
	let small = lia.compare(y, Cmp::Lt, 3)?;
	let both = lia.and([next, small])?;
	let same = lia.compare(y, Cmp::Eq, x)?;
	let set = lia.holds(flag);
	let side = lia.ite(set, both, same)?;
	let some_y = lia.exists([y], side)?;
	let every = lia.forall([x], some_y)?;
	let found = model(lia.check(every, &Options::new())?);
	assert_eq!(found.get_bool(flag), Some(false));

	let forced = lia.and([set, every])?;
	assert_eq!(lia.check(forced, &options)?, Answer::Unsat);

	// The flag is free in the forall, and x = 0 refutes both of its values.
	let other = lia.bool("other");
	let other_set = lia.holds(other);
	let one = lia.or([set, other_set])?;
	let side = lia.ite(set, small, same)?;
	let body = lia.and([side, next])?;
	let some_y = lia.exists([y], body)?;
	let every = lia.forall([x], some_y)?;
	let either = lia.and([one, every])?;
	assert_eq!(lia.check(either, &Options::new())?, Answer::Unsat);

	// `forall x. exists y. y div 4 = x div 2 and y = 0 (mod 3)` holds, as every
	// four consecutive integers contain a multiple of 3.
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let quarter = lia.div_euclid(y, 4)?;
	let half = lia.div_euclid(x, 2)?;
	let equal = lia.compare(quarter, Cmp::Eq, half)?;
	let third = lia.rem_euclid(y, 3)?;
	let multiple = lia.compare(third, Cmp::Eq, 0)?;
	let body = lia.and([equal, multiple])?;
	let some_y = lia.exists([y], body)?;
	let every = lia.forall([x], some_y)?;
	assert!(matches!(lia.check(every, &Options::new())?, Answer::Sat(_)));

	Ok(())
}

#[test]
fn exact_divisions() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let cases = [
		(lia.div_euclid(6 * x + 7, 3)?, 2 * x + 2),
		(lia.div_euclid(6 * x + 7, -3)?, -2 * x - 2),
		(lia.div_euclid(6 * x - 7, 3)?, 2 * x - 3),
		(lia.rem_euclid(6 * x - 7, 3)?, IntTerm::from(2)),
	];

	for (division, expected) in cases {
		let equal = lia.compare(division, Cmp::Eq, expected)?;
		assert_eq!(lia.counterexample(equal, &Options::new())?, Answer::Unsat);
	}

	Ok(())
}

#[test]
fn exact_division_bounds() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	assert_eq!(
		lia.div_euclid(x * i128::MIN, -1).err(),
		Some(Error::NumberTooLarge)
	);

	let division = lia.div_euclid(3 * x + (i128::MIN + 1), 3)?;
	let expected = x + (i128::MIN + 1).div_euclid(3);
	let equal = lia.compare(division, Cmp::Eq, expected)?;
	assert_eq!(lia.counterexample(equal, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn exact_division_extremes() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	assert_eq!(lia.rem_euclid(i128::MIN, -1)?, IntTerm::from(0));
	assert_eq!(lia.rem_euclid(x + i128::MIN, -1)?, IntTerm::from(0));
	assert_eq!(lia.rem_euclid(-5, i128::MIN)?, IntTerm::from(i128::MAX - 4));
	assert_eq!(lia.div_euclid(-5, i128::MIN)?, IntTerm::from(1));
	assert_eq!(
		lia.div_euclid(x * i128::MIN + 5, i128::MIN)?,
		IntTerm::from(x)
	);
	assert_eq!(lia.div_euclid(i128::MIN, -1), Err(Error::NumberTooLarge));

	Ok(())
}

#[test]
fn defined_variables() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let next = lia.compare(y, Cmp::Eq, x + 1)?;
	let after = lia.compare(z, Cmp::Eq, y + 1)?;
	let large = lia.compare(z, Cmp::Ge, 10)?;
	let aligned = lia.congruent(x, 0, 4)?;
	let chain = lia.and([next, after, large, aligned])?;
	let found = model(lia.check(chain, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(y == x + 1 && z == y + 1 && z >= 10 && x % 4 == 0, "{found}");

	Ok(())
}

#[test]
fn rebound_variable() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let three = lia.compare(x, Cmp::Eq, 3)?;
	let inner = lia.exists([x], three)?;
	let outer = lia.exists([x], inner)?;
	let found = model(lia.check(outer, &Options::new())?);
	assert_eq!(found.to_string(), "x = 3");

	Ok(())
}

#[test]
fn capture() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let next = lia.compare(x, Cmp::Eq, y + 1)?;
	let negative = lia.compare(y, Cmp::Le, -1)?;
	// x is no multiple of 3 or at least 15.
	let tripled = lia.compare(x, Cmp::Eq, 3 * y)?;
	let large = lia.compare(y, Cmp::Ge, 5)?;
	let claim = lia.implies(tripled, large)?;
	let every = lia.forall([y], claim)?;
	let both = lia.and([next, negative, every])?;
	let found = model(lia.check(both, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		x_value == y_value + 1 && y_value <= -1 && x_value % 3 != 0,
		"{found}"
	);

	let multiple = lia.congruent(x, 0, 3)?;
	let pinned = lia.and([both, multiple])?;
	assert_eq!(lia.check(pinned, &Options::new())?, Answer::Unsat);

	let flag = lia.bool("flag");
	let set = lia.holds(flag);
	let five = lia.compare(y, Cmp::Ge, 5)?;
	let named = lia.iff(set, five)?;
	let fifteen = lia.compare(x, Cmp::Eq, 15)?;
	let seven = lia.compare(y, Cmp::Ge, 7)?;
	let inner = lia.iff(set, seven)?;
	let body = lia.and([tripled, inner])?;
	let third = lia.exists([y], body)?;
	let defined = lia.and([named, fifteen, third])?;
	let found = model(lia.check(defined, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		x_value == 15 && y_value <= 4 && found.get_bool(flag) == Some(false),
		"{found}"
	);

	Ok(())
}

#[test]
fn captured_term() -> Result<(), Error> {
	for x_first in [true, false] {
		let mut lia = Lia::new();

		let [x, y] = if x_first {
			["x", "y"].map(|name| lia.int(name))
		} else {
			let [y, x] = ["y", "x"].map(|name| lia.int(name));
			[x, y]
		};

		let next = lia.compare(x, Cmp::Eq, y + 1)?;
		// x is 2y for a bound y = 1 (mod 3), so x = 2 (mod 6).
		let doubled = lia.compare(x, Cmp::Eq, 2 * y)?;
		let residue = lia.congruent(y, 1, 3)?;
		let half = lia.and([doubled, residue])?;
		let even = lia.exists([y], half)?;
		let both = lia.and([next, even])?;
		let found = model(lia.check(both, &Options::new())?);
		let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
		assert!(
			x_value == y_value + 1 && x_value.rem_euclid(6) == 2,
			"{found}"
		);

		let odd = lia.congruent(x, 1, 2)?;
		let pinned = lia.and([both, odd])?;
		assert_eq!(lia.check(pinned, &Options::new())?, Answer::Unsat);

		let b = lia.int("b");
		let paid = lia.compare(3 * y + 5 * b, Cmp::Eq, x)?;
		let y_natural = lia.compare(y, Cmp::Ge, 0)?;
		let b_natural = lia.compare(b, Cmp::Ge, 0)?;
		let sum = lia.and([paid, y_natural, b_natural])?;
		let payable = lia.exists([y, b], sum)?;
		let three = lia.compare(x, Cmp::Ge, 3)?;
		let paid_next = lia.and([next, three, payable])?;
		let found = model(lia.check(paid_next, &Options::new())?);
		let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
		let is_payable = (0..=x_value / 3).any(|a| (x_value - 3 * a) % 5 == 0);
		assert!(
			x_value == y_value + 1 && x_value >= 3 && is_payable,
			"{found}"
		);
	}

	Ok(())
}

#[test]
fn divisibility() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [f, b, c] = ["f", "b", "c"].map(|name| lia.int(name));
	let sum = lia.compare(f, Cmp::Eq, 8 * b + 8 * c)?;
	let multiple = lia.exists([b, c], sum)?;
	let none = lia.not(multiple)?;

	for (value, holds) in [(12, false), (16, true), (-24, true)] {
		let pinned = lia.compare(f, Cmp::Eq, value)?;
		let both = lia.and([pinned, multiple])?;
		assert_eq!(
			matches!(lia.check(both, &Options::new())?, Answer::Sat(_)),
			holds
		);

		let neither = lia.and([pinned, none])?;
		assert_eq!(
			matches!(lia.check(neither, &Options::new())?, Answer::Sat(_)),
			!holds
		);
	}

	let four = lia.compare(f, Cmp::Eq, 4 * b)?;
	let by_four = lia.exists([b], four)?;
	let two = lia.compare(f, Cmp::Eq, 2 * c)?;
	let by_two = lia.exists([c], two)?;
	let implied = lia.implies(by_four, by_two)?;
	let every = lia.forall([f], implied)?;
	assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);

	let odd = lia.compare(f, Cmp::Eq, 6 * b + 10 * c + 1)?;
	let positive = lia.compare(f, Cmp::Gt, 0)?;
	let body = lia.and([odd, positive])?;
	let witness = lia.exists([b, c], body)?;
	let found = model(lia.check(witness, &Options::new())?);
	let [f, b, c] = [f, b, c].map(|var| found.get_i128(var).expect("an opened variable"));
	assert!(f == 6 * b + 10 * c + 1 && f > 0, "{found}");

	Ok(())
}

#[test]
fn implied_congruences() -> Result<(), Error> {
	// `forall u in 0..=3. exists y in -40..=40. a*u + b*y + z = 0 (mod m)`, with
	// m = 0 for `=`, against enumeration.
	for (a, b, m) in [
		(4, 6, 0),
		(6, 3, 0),
		(12, -4, 0),
		(6, 4, 0),
		(9, -6, 0),
		(2, 6, 4),
		(4, 6, 8),
	] {
		let mut lia = Lia::new();
		let [u, y, z] = ["u", "y", "z"].map(|name| lia.int(name));
		let equation = lia.congruent(a * u + b * y + z, 0, m)?;
		let low = lia.compare(y, Cmp::Ge, -40)?;
		let high = lia.compare(y, Cmp::Le, 40)?;
		let body = lia.and([equation, low, high])?;
		let solved = lia.exists([y], body)?;
		let from = lia.compare(u, Cmp::Ge, 0)?;
		let to = lia.compare(u, Cmp::Le, 3)?;
		let range = lia.and([from, to])?;
		let claim = lia.implies(range, solved)?;
		let every = lia.forall([u], claim)?;

		let holds = |sum: i128| sum.unsigned_abs().is_multiple_of(m);

		for value in -12..=12 {
			let expected = (0..=3).all(|u: i128| (-40..=40).any(|y| holds(a * u + b * y + value)));
			let pinned = lia.compare(z, Cmp::Eq, value)?;
			let both = lia.and([pinned, every])?;
			let answer = lia.check(both, &Options::new())?;
			assert_eq!(
				matches!(answer, Answer::Sat(_)),
				expected,
				"{a} {b} {m} {value}"
			);
		}
	}

	// `exists x3. forall x2. exists x1, x0.` over 3 equations and 8 disequations,
	// false as `38x1 - 16x2 + .. = 0` has no x1 at some x2, since 38 does not
	// divide 16.
	let mut lia = Lia::new();
	let [x0, x1, x2, x3] = ["x0", "x1", "x2", "x3"].map(|name| lia.int(name));
	let c = ints(&mut lia, "c", 10);
	let rows = [
		(
			5 * x0 + 19 * x1 - 15 * x2 - 6 * x3 + 6 * c[7] + 3 * c[5] + 9 * c[3]
				- 4 * c[2]
				- 36 * c[1],
			Cmp::Eq,
		),
		(
			38 * x1 - 16 * x2 - 9 * x3 + 9 * c[7] - 4 * c[5] + 11 * c[3] - 8 * c[2] - 54 * c[1],
			Cmp::Eq,
		),
		(10 * c[5] + 9 * c[3], Cmp::Eq),
		(
			37 * x0 + 5 * x2 + x3 + 9 * c[7] - 2 * c[3] - 3 * c[2],
			Cmp::Ne,
		),
		(
			9 * x0 + 7 * c[8] - 17 * c[7] - 14 * c[5] + 9 * c[3] + 19 * c[2],
			Cmp::Ne,
		),
		(8 * x0 - 6 * x3 + 14 * c[5] + 15 * c[1] - 9, Cmp::Ne),
		(7 * x0 + 7 * x3 - 3 * c[2] + 13 * c[1], Cmp::Ne),
		(
			6 * x0 - 14 * x1 + 6 * x2 + 11 * x3 + 12 * c[8] + 32 * c[7] - 14 * c[2] + 19 * c[1],
			Cmp::Ne,
		),
		(
			16 * x1 - 2 * c[8] + 17 * c[7] + 10 * c[5] - 23 * c[2] + 19 * c[1],
			Cmp::Ne,
		),
		(12 * x3 + 20 * c[7] + 12 * c[3] - c[2] + 15, Cmp::Ne),
		(IntTerm::from(c[3]), Cmp::Ne),
	];
	let conjuncts = rows
		.into_iter()
		.map(|(row, cmp)| lia.compare(row, cmp, 0))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let body = lia.and(conjuncts)?;
	let inner = lia.exists([x0], body)?;
	let inner = lia.exists([x1], inner)?;
	let every = lia.forall([x2], inner)?;
	let claim = lia.exists([x3], every)?;
	let options = Options::new().max_states(10_000);
	assert_eq!(lia.check(claim, &options)?, Answer::Unsat);

	Ok(())
}

#[test]
fn fourier_motzkin() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let cases = [
		// `exists y. x <= y and 2y <= z` is `2x <= z`.
		(x - y, 2 * y - z, lia.compare(2 * x - z, Cmp::Le, 0)?),
		// `exists y. x <= 2y and 2y <= x` is x even.
		(x - 2 * y, 2 * y - x, lia.congruent(x, 0, 2)?),
	];

	for (low, high, expected) in cases {
		let low = lia.compare(low, Cmp::Le, 0)?;
		let high = lia.compare(high, Cmp::Le, 0)?;
		let between = lia.and([low, high])?;
		let some = lia.exists([y], between)?;
		let equivalence = lia.iff(some, expected)?;
		assert_eq!(
			lia.counterexample(equivalence, &Options::new())?,
			Answer::Unsat
		);
	}

	// Every x has a y with x - 4 <= 5y <= x.
	let low = lia.compare(x - 4, Cmp::Le, 5 * y)?;
	let high = lia.compare(5 * y, Cmp::Le, x)?;
	let window = lia.and([low, high])?;
	let some = lia.exists([y], window)?;
	assert_eq!(lia.counterexample(some, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn bound_models() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let low = lia.compare(x, Cmp::Le, y)?;
	let high = lia.compare(2 * y, Cmp::Le, z)?;
	let start = lia.compare(x, Cmp::Ge, 7)?;
	let chain = lia.and([low, high, start])?;
	let found = model(lia.check(chain, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(x <= y && 2 * y <= z && x >= 7, "{found}");

	let [rising, falling] = ["rising", "falling"].map(|name| lia.int(name));
	let above = lia.compare(rising, Cmp::Ge, 5)?;
	let residue = lia.congruent(rising, 2, 7)?;
	let below = lia.compare(falling, Cmp::Le, -3)?;
	let even = lia.congruent(falling, 0, 2)?;
	let odd = lia.not(even)?;
	let both = lia.and([above, residue, below, odd])?;
	let found = model(lia.check(both, &Options::new())?);
	let [rising, falling] =
		[rising, falling].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		rising >= 5 && rising.rem_euclid(7) == 2 && falling <= -3 && falling.rem_euclid(2) == 1,
		"{found}"
	);

	Ok(())
}

#[test]
fn bound_extremes() -> Result<(), Error> {
	// y, z <= 1 - 2^126 put `y + z - 2` at or below the least i128.
	let bound = 1 - (1_i128 << 126);
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let low_y = lia.compare(y, Cmp::Le, bound)?;
	let low_z = lia.compare(z, Cmp::Le, bound)?;
	let above = lia.compare(x, Cmp::Ge, y + z - 2)?;
	let third = lia.congruent(x, 1, 3)?;

	for conjuncts in [vec![low_y, low_z, above], vec![low_y, low_z, above, third]] {
		let all = lia.and(conjuncts)?;
		let found = model(lia.check(all, &Options::new())?);
		let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
		let least = y.checked_add(z).and_then(|sum| sum.checked_sub(2));
		assert!(
			y <= bound && z <= bound && least.is_none_or(|least| x >= least),
			"{found}"
		);
	}

	// `g*x + y <= -g` with y in [1, 2] and x = 5 (mod 14) needs x <= -9, where
	// the bound `-g - g*x >= 8g` of y is past i128.
	let g = (1_i128 << 126) - 2;
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let low = lia.compare(y, Cmp::Ge, 1)?;
	let high = lia.compare(y, Cmp::Le, 2)?;
	let heavy = lia.compare(g * x + y, Cmp::Le, -g)?;
	let odd = lia.congruent(x, 1, 2)?;
	let seven = lia.congruent(x, 5, 7)?;
	let all = lia.and([low, high, heavy, odd, seven])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x, y] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		(1..=2).contains(&y) && x <= -2 && x.rem_euclid(14) == 5,
		"{found}"
	);

	Ok(())
}

#[test]
fn crossing_bounds() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	// x is even.
	let doubled = lia.compare(x + y, Cmp::Eq, 3 * y)?;

	for (lower, upper, holds) in [(5, 3, false), (4, 4, true), (3, 3, false), (3, 4, true)] {
		let low = lia.compare(x, Cmp::Ge, lower)?;
		let high = lia.compare(x, Cmp::Le, upper)?;
		let body = lia.and([low, high, doubled])?;
		let some = lia.exists([y], body)?;

		match lia.check(some, &Options::new())? {
			Answer::Sat(found) => {
				let x = found.get_i128(x).expect("a free variable");
				assert!(holds && x == 4, "{found}");
			}
			answer => assert!(!holds && answer == Answer::Unsat, "{answer}"),
		}

		let none = lia.not(some)?;
		let valid = lia.counterexample(none, &Options::new())? == Answer::Unsat;
		assert_eq!(valid, !holds);
	}

	Ok(())
}

#[test]
fn infinite_test_point() -> Result<(), Error> {
	// Each formula below is decided within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let [x, y, z, k] = ["x", "y", "z", "k"].map(|name| lia.int(name));
	let large = 65_536;

	// `forall k. k >= 0 => k <= x and (2^16*k <= y or k = 0 (mod 3))` fails at
	// every k >= 0 above x.
	let natural = lia.compare(k, Cmp::Ge, 0)?;
	let below = lia.compare(k, Cmp::Le, x)?;
	let scaled = lia.compare(large * k, Cmp::Le, y)?;
	let multiple = lia.congruent(k, 0, 3)?;
	let either = lia.or([scaled, multiple])?;
	let both = lia.and([below, either])?;
	let claim = lia.implies(natural, both)?;
	let every = lia.forall([k], claim)?;
	assert_eq!(lia.check(every, &options)?, Answer::Unsat);

	// `exists k. ite(y > 0, 2^16*k > x and z > 0, 2^16*k > z and x > 0)` is
	// `ite(y > 0, z > 0, x > 0)`.
	let condition = lia.compare(y, Cmp::Gt, 0)?;
	let past_x = lia.compare(large * k, Cmp::Gt, x)?;
	let z_positive = lia.compare(z, Cmp::Gt, 0)?;
	let past_z = lia.compare(large * k, Cmp::Gt, z)?;
	let x_positive = lia.compare(x, Cmp::Gt, 0)?;
	let then = lia.and([past_x, z_positive])?;
	let otherwise = lia.and([past_z, x_positive])?;
	let choice = lia.ite(condition, then, otherwise)?;
	let some = lia.exists([k], choice)?;
	let expected = lia.ite(condition, z_positive, x_positive)?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(lia.counterexample(equivalence, &options)?, Answer::Unsat);

	// `(2^16*x > y or y + z = 3) and (x - z > 7 or 2y < z)` holds at every large
	// enough x.
	let over_y = lia.compare(large * x, Cmp::Gt, y)?;
	let sum = lia.compare(y + z, Cmp::Eq, 3)?;
	let left = lia.or([over_y, sum])?;
	let over_z = lia.compare(x - z, Cmp::Gt, 7)?;
	let twice = lia.compare(2 * y, Cmp::Lt, z)?;
	let right = lia.or([over_z, twice])?;
	let open = lia.and([left, right])?;
	let found = model(lia.check(open, &options)?);
	let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(large * x > y || y + z == 3, "{found}");
	assert!(x - z > 7 || 2 * y < z, "{found}");

	Ok(())
}

/// `forall k. k <= 2y or k >= 3y or k = 0 (mod m)`, each k between 2y and 3y a
/// multiple of m, which is `y <= 2` for m = 5 and `y <= 1` for m = 7 or 9.
fn multiples_between(lia: &mut Lia, k: IntVar, y: IntVar, m: u128) -> Result<Expr, Error> {
	let low = lia.compare(k, Cmp::Le, 2 * y)?;
	let high = lia.compare(k, Cmp::Ge, 3 * y)?;
	let multiple = lia.congruent(k, 0, m)?;
	let outside = lia.or([low, high, multiple])?;

	lia.forall([k], outside)
}

#[test]
fn limit_blocks() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z, k] = ["x", "y", "z", "k"].map(|name| lia.int(name));
	let every = multiples_between(&mut lia, k, y, 5)?;

	// `exists k. (k > x and forall k. psi) or (k > z and y < -5)` is
	// `(forall k. psi) or y < -5`, where the inner k is another variable.
	let past_x = lia.compare(k, Cmp::Gt, x)?;
	let first = lia.and([past_x, every])?;
	let past_z = lia.compare(k, Cmp::Gt, z)?;
	let negative = lia.compare(y, Cmp::Lt, -5)?;
	let second = lia.and([past_z, negative])?;
	let either = lia.or([first, second])?;
	let some = lia.exists([k], either)?;
	let expected = lia.or([every, negative])?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `ite(forall k. psi, x > y, x > z)`, with the forall `y <= 2`, holds at
	// every large enough x.
	let over_y = lia.compare(x, Cmp::Gt, y)?;
	let over_z = lia.compare(x, Cmp::Gt, z)?;
	let choice = lia.ite(every, over_y, over_z)?;
	let found = model(lia.check(choice, &Options::new())?);
	let [x, y, z] = [x, y, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(if y <= 2 { x > y } else { x > z }, "{found}");

	Ok(())
}

#[test]
fn limit_inner_binders() -> Result<(), Error> {
	// `exists k. k > x and k <= 2`, with `k <= 2` written as a forall over j, is
	// `x < 2`.
	let mut lia = Lia::new();
	let [x, k, j] = ["x", "k", "j"].map(|name| lia.int(name));
	let nested = multiples_between(&mut lia, j, k, 5)?;
	let past_x = lia.compare(k, Cmp::Gt, x)?;
	let both = lia.and([past_x, nested])?;
	let some = lia.exists([k], both)?;
	let small = lia.compare(x, Cmp::Lt, 2)?;
	let equivalence = lia.iff(some, small)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	Ok(())
}

#[test]
fn limit_extremes() -> Result<(), Error> {
	// `x <= 1 - 2^126 or x - z <= 1 - 2^126`, with constants just below the limit
	// 2^126.
	let mut lia = Lia::new();
	let [x, z] = ["x", "z"].map(|name| lia.int(name));
	let bound = 1 - (1_i128 << 126);
	let low = lia.compare(x, Cmp::Le, bound)?;
	let shifted = lia.compare(x - z, Cmp::Le, bound)?;
	let either = lia.or([low, shifted])?;
	let found = model(lia.check(either, &Options::new())?);
	let [x, z] = [x, z].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		x <= bound
			|| x.checked_sub(z)
				.is_some_and(|difference| difference <= bound),
		"{found}"
	);

	Ok(())
}

#[test]
fn test_points() -> Result<(), Error> {
	// Each formula below is decided within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| lia.int(name));
	let large = 65_536;

	// `exists x. 2^16*y + z <= x <= 2^16*y + 2 and x != 2^16*y + 1, 2^16*y + 2`
	// is `z <= 0`.
	let low = lia.compare(x, Cmp::Ge, large * y + z)?;
	let high = lia.compare(x, Cmp::Le, large * y + 2)?;
	let first = lia.compare(x, Cmp::Ne, large * y + 1)?;
	let second = lia.compare(x, Cmp::Ne, large * y + 2)?;
	let body = lia.and([low, high, first, second])?;
	let some = lia.exists([x], body)?;
	let expected = lia.compare(z, Cmp::Le, 0)?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(lia.counterexample(equivalence, &options)?, Answer::Unsat);

	// `exists x. 3x = 2^16*y`, written as two bounds, is `y = 0 (mod 3)`.
	let below = lia.compare(3 * x, Cmp::Le, large * y)?;
	let above = lia.compare(3 * x, Cmp::Ge, large * y)?;
	let both = lia.and([below, above])?;
	let some = lia.exists([x], both)?;
	let multiple = lia.congruent(y, 0, 3)?;
	let equivalence = lia.iff(some, multiple)?;
	assert_eq!(lia.counterexample(equivalence, &options)?, Answer::Unsat);

	// `forall x. x < 2^16*y or x = z` fails at large x.
	let under = lia.compare(x, Cmp::Lt, large * y)?;
	let equal = lia.compare(x, Cmp::Eq, z)?;
	let either = lia.or([under, equal])?;
	let every = lia.forall([x], either)?;
	assert_eq!(lia.check(every, &options)?, Answer::Unsat);

	// With x and w shifted by 2^16*y, `exists x, w. x >= 0 and x != 1 and
	// x + 2 <= w <= z and w != 3` is `z >= 2`.
	let x_low = lia.compare(x, Cmp::Ge, large * y)?;
	let x_skip = lia.compare(x, Cmp::Ne, large * y + 1)?;
	let w_low = lia.compare(w, Cmp::Ge, x + 2)?;
	let w_high = lia.compare(w, Cmp::Le, large * y + z)?;
	let w_skip = lia.compare(w, Cmp::Ne, large * y + 3)?;
	let body = lia.and([x_low, x_skip, w_low, w_high, w_skip])?;
	let some = lia.exists([x, w], body)?;
	let expected = lia.compare(z, Cmp::Ge, 2)?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(lia.counterexample(equivalence, &options)?, Answer::Unsat);

	Ok(())
}

#[test]
fn lp_decide() -> Result<(), Error> {
	// `x - y - 5z <= 0` and `y + 5z <= -13` give `x <= -13`, though they bound
	// no variable alone, so the branches with x >= -12 and x >= -5 are false.
	// Each formula is decided within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| lia.int(name));
	let large = 65_537;

	let first = lia.compare(x - y - 5 * z, Cmp::Le, 0)?;
	let second = lia.compare(y + 5 * z, Cmp::Le, -13)?;
	let heavy = lia.compare(large * w + 3 * y - z, Cmp::Eq, 1)?;
	let other = lia.compare(large * w - 3 * x + z, Cmp::Le, 1)?;
	let low = lia.compare(x, Cmp::Ge, -12)?;
	let high = lia.compare(x, Cmp::Ge, -5)?;
	let left = lia.and([low, heavy])?;
	let right = lia.and([high, other])?;
	let either = lia.or([left, right])?;
	let all = lia.and([first, second, either])?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	let exact = lia.compare(x, Cmp::Eq, -12)?;
	let pinned = lia.and([exact, heavy])?;
	let either = lia.or([pinned, right])?;
	let all = lia.and([first, second, either])?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	let below = lia.compare(x, Cmp::Le, -13)?;
	let either = lia.or([below, heavy])?;
	let all = lia.and([first, second, either])?;
	let found = model(lia.check(all, &options)?);
	let [x, y, z, w] = [x, y, z, w].map(|var| int(&found, var));
	assert!(x - y - 5 * z <= 0 && y + 5 * z <= -13, "{found}");
	assert!(x <= -13 || large * w + 3 * y - z == 1, "{found}");

	Ok(())
}

#[test]
fn lp_refute() -> Result<(), Error> {
	// `3x - 2y <= -1`, `3y - 2z <= -1` and `3z - 2x <= -1` sum to
	// `x + y + z <= -3`, against `x + y + z >= 0`.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| lia.int(name));

	let first = lia.compare(3 * x - 2 * y, Cmp::Le, -1)?;
	let second = lia.compare(3 * y - 2 * z, Cmp::Le, -1)?;
	let third = lia.compare(3 * z - 2 * x, Cmp::Le, -1)?;
	let sum = lia.compare(x + y + z, Cmp::Ge, 0)?;
	let heavy = lia.compare(65_537 * w + x - 3 * y, Cmp::Eq, 7)?;
	let all = lia.and([first, second, third, sum, heavy])?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	Ok(())
}

#[test]
fn lp_fix() -> Result<(), Error> {
	// `2a + 3b = 9` and `3a - 2b = 7` fix `a = 3` and `b = 1`, though neither
	// has a coefficient 1. The disequation is over all 17 variables, 10 of them
	// fixed.
	let mut lia = Lia::new();
	let fixed = ints(&mut lia, "x", 10);
	let bits = ints(&mut lia, "w", 7);
	let mut conjuncts = Vec::new();

	for pair in fixed.chunks(2) {
		conjuncts.push(lia.compare(2 * pair[0] + 3 * pair[1], Cmp::Eq, 9)?);
		conjuncts.push(lia.compare(3 * pair[0] - 2 * pair[1], Cmp::Eq, 7)?);
	}

	for &bit in &bits {
		conjuncts.push(lia.compare(bit, Cmp::Ge, 0)?);
		conjuncts.push(lia.compare(bit, Cmp::Le, 1)?);
	}

	let sum = fixed.iter().chain(&bits).copied().sum::<IntTerm>();

	conjuncts.push(lia.compare(sum, Cmp::Ne, 20)?);
	let all = lia.and(conjuncts)?;
	let found = model(lia.check(all, &Options::new())?);

	for pair in fixed.chunks(2) {
		let values = pair.iter().map(|&var| found.get_i128(var));
		assert!(values.eq([Some(3), Some(1)]), "{found}");
	}

	let values: Vec<i128> = bits.iter().map(|&bit| int(&found, bit)).collect();

	assert!(
		values.iter().all(|value| (0..=1).contains(value)),
		"{found}"
	);
	assert_ne!(values.iter().sum::<i128>(), 0, "{found}");

	Ok(())
}

#[test]
fn lp_linearize() -> Result<(), Error> {
	// `x <= z`, `z + 2y <= 10` and `x + 2y >= 0` put `x + 2y` in [0, 10],
	// though they bound no variable alone. So `x + 2y = 299990 (mod 299993)` is
	// false and `x + 2y = 5 (mod 299993)` is `x + 2y = 5`.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));

	let below = lia.compare(x, Cmp::Le, z)?;
	let above = lia.compare(z + 2 * y, Cmp::Le, 10)?;
	let low = lia.compare(x + 2 * y, Cmp::Ge, 0)?;
	let missed = lia.congruent(x + 2 * y, 299_990, 299_993)?;
	let all = lia.and([below, above, low, missed])?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	let hit = lia.congruent(x + 2 * y, 5, 299_993)?;
	let all = lia.and([below, above, low, hit])?;
	let found = model(lia.check(all, &options)?);
	let [x, y, z] = [x, y, z].map(|var| int(&found, var));
	assert!(x <= z && z + 2 * y <= 10 && x + 2 * y == 5, "{found}");

	Ok(())
}

#[test]
fn dense_system() -> Result<(), Error> {
	// A dense system of 20 inequalities over 10 variables, sat within the state
	// limit 1.
	let rows: [([i128; 10], i128); 20] = [
		([0, 0, 25, 0, 36, 3, 2, -13, 34, 0], -4),
		([8, 10, 27, 0, 18, 0, 36, 37, 0, -28], -39),
		([-38, 22, -1, 6, 10, 0, 0, 7, 25, -29], -25),
		([0, 3, 7, 0, -32, 2, 0, 3, -18, -24], -39),
		([-13, 1, 0, -14, -27, -8, 16, 0, 0, 0], 6),
		([23, -16, 0, -6, -36, -6, -31, 37, -37, 0], -15),
		([-38, 37, 20, 13, 0, 0, -7, -23, -36, 37], -14),
		([0, -26, 0, 0, 0, 31, 5, -42, 0, -38], 35),
		([0, 24, 11, 6, -3, 29, 0, 0, 15, -39], -13),
		([0, 16, 14, 0, -8, 28, 28, 0, -26, 30], -39),
		([-28, -4, 60, -22, 8, 10, 0, 0, 0, -11], -24),
		([-2, 0, 50, 23, 36, 26, 29, -37, 0, -10], 16),
		([-26, 37, -31, 0, -13, 39, 0, 0, 0, -19], -12),
		([29, -36, -8, 0, 0, 0, 5, 22, -38, 14], 10),
		([-6, 1, 0, 14, -18, -3, 0, 6, 0, 0], -29),
		([0, 49, 0, 11, 3, 0, 37, 0, 0, -17], -37),
		([-66, 0, 36, -25, 7, 43, -12, -37, 0, -11], -33),
		([-38, 19, 32, 0, -23, -32, 33, 0, 34, 0], -9),
		([0, 0, 0, -46, 16, 62, 30, 0, 0, -21], -9),
		([0, -35, 0, -14, 0, -28, -25, 0, 29, -11], 35),
	];

	let mut lia = Lia::new();
	let vars = ints(&mut lia, "x", 10);
	let mut atoms = Vec::new();

	for (coefficients, constant) in rows {
		let sum = izip!(&coefficients, &vars)
			.map(|(&a, &x)| a * x)
			.sum::<IntTerm>();

		atoms.push(lia.compare(sum, Cmp::Le, constant)?);
	}

	let all = lia.and(atoms)?;
	let found = model(lia.check(all, &Options::new().max_states(1))?);
	let values: Vec<i128> = vars
		.iter()
		.map(|&x| found.get_i128(x).expect("a free variable"))
		.collect();

	for (coefficients, constant) in rows {
		let sum: i128 = izip!(&coefficients, &values).map(|(a, x)| a * x).sum();
		assert!(sum <= constant, "{found}");
	}

	Ok(())
}

#[test]
fn distinct_digits() -> Result<(), Error> {
	// Five distinct digits below 5 with `d0 + 2 d1 = d2 + 7`, sat within the
	// state limit 1.
	let mut lia = Lia::new();
	let digits = ints(&mut lia, "d", 5);
	let mut atoms = Vec::new();

	for &d in &digits {
		atoms.push(lia.compare(d, Cmp::Ge, 0)?);
		atoms.push(lia.compare(d, Cmp::Le, 4)?);
	}

	for [&d, &e] in digits.iter().array_combinations() {
		atoms.push(lia.compare(d - e, Cmp::Ne, 0)?);
	}

	atoms.push(lia.compare(digits[0] + 2 * digits[1] - digits[2], Cmp::Eq, 7)?);

	let all = lia.and(atoms)?;
	let found = model(lia.check(all, &Options::new().max_states(1))?);
	let values: Vec<i128> = digits
		.iter()
		.map(|&d| found.get_i128(d).expect("a free variable"))
		.collect();

	assert!(values.iter().all(|value| (0..5).contains(value)), "{found}");
	assert!(values.iter().all_unique(), "{found}");
	assert_eq!(values[0] + 2 * values[1] - values[2], 7, "{found}");

	Ok(())
}

/// The letters of `wash + your = hands`.
const LETTERS: &str = "washyournd";

/// `text` read as a decimal number whose digits are the `digits` of its letters.
fn number<T>(text: &str, digits: &[T]) -> T
where
	T: Clone + From<i128> + Mul<i128, Output = T> + Add<Output = T>,
{
	text.chars().fold(T::from(0), |sum, letter| {
		let index = LETTERS.find(letter).expect("a letter of the puzzle");
		sum * 10 + digits[index].clone()
	})
}

/// `wash + your = hands` in distinct decimal digits, each letter at most its
/// entry of `high`, with the letters in the order of [`LETTERS`].
fn hands(lia: &mut Lia, high: [i128; 10]) -> Result<(Vec<IntVar>, Expr), Error> {
	let letters: Vec<IntVar> = LETTERS
		.chars()
		.map(|letter| lia.int(letter.to_string()))
		.collect();

	let terms: Vec<IntTerm> = letters.iter().map(|&x| IntTerm::from(x)).collect();
	let mut atoms = Vec::new();

	for (&x, &top) in letters.iter().zip(&high) {
		atoms.push(lia.compare(x, Cmp::Ge, 0)?);
		atoms.push(lia.compare(x, Cmp::Le, top)?);
	}

	for [&x, &y] in letters.iter().array_combinations() {
		atoms.push(lia.compare(x - y, Cmp::Ne, 0)?);
	}

	let sum = number("wash", &terms) + number("your", &terms);
	atoms.push(lia.compare(sum, Cmp::Eq, number("hands", &terms))?);

	let all = lia.and(atoms)?;

	Ok((letters, all))
}

#[test]
fn hands_sum() -> Result<(), Error> {
	// `wash + your = hands` has 12 solutions in distinct digits. Sat within the
	// state limit 1.
	let mut lia = Lia::new();
	let (letters, all) = hands(&mut lia, [9; 10])?;
	let found = model(lia.check(all, &Options::new().max_states(1))?);
	let digits: Vec<i128> = letters.iter().map(|&x| int(&found, x)).collect();

	assert!(
		digits.iter().all(|digit| (0..=9).contains(digit)),
		"{found}"
	);
	assert!(digits.iter().all_unique(), "{found}");
	assert_eq!(
		number("wash", &digits) + number("your", &digits),
		number("hands", &digits),
		"{found}"
	);

	Ok(())
}

#[test]
fn hands_small_digits() -> Result<(), Error> {
	// With w, o and u at most 2, `wash + your = hands` has no solution in
	// distinct digits. Unsat within this state limit.
	let mut lia = Lia::new();
	let (_, all) = hands(&mut lia, [2, 9, 9, 9, 9, 2, 2, 9, 9, 9])?;
	let answer = lia.check(all, &Options::new().max_states(1_000_000))?;

	assert_eq!(answer, Answer::Unsat);

	Ok(())
}

#[test]
fn windowed_atoms() -> Result<(), Error> {
	// `65535x + 65536y + 65537z` is `65536(x + y + z) + z - x`, which misses
	// `65536*10 + 32768` with x, y and z in [0, 7]. Unsat within this state
	// limit.
	let options = Options::new().max_states(100);
	let mut lia = Lia::new();
	let vars = ["x", "y", "z"].map(|name| lia.int(name));
	let mut bounds = Vec::new();

	for var in vars {
		bounds.push(lia.compare(var, Cmp::Ge, 0)?);
		bounds.push(lia.compare(var, Cmp::Le, 7)?);
	}

	let [x, y, z] = vars;
	let sum = 65_535 * x + 65_536 * y + 65_537 * z;
	let missed = lia.compare(sum.clone(), Cmp::Eq, 65_536 * 10 + 32_768)?;
	let all = lia.and(bounds.iter().copied().chain([missed]))?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	let hit = lia.compare(sum, Cmp::Eq, 65_536 * 10 + 3)?;
	let all = lia.and(bounds.into_iter().chain([hit]))?;
	let found = model(lia.check(all, &Options::new().max_states(10_000))?);
	let [x, y, z] = vars.map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		[x, y, z].iter().all(|value| (0..=7).contains(value))
			&& 65_535 * x + 65_536 * y + 65_537 * z == 65_536 * 10 + 3,
		"{found}"
	);

	Ok(())
}

#[test]
fn window_branches() -> Result<(), Error> {
	// `1000x + 1001y` is `1000(x + y) + y`, at `x + y = 1` 1003 only at
	// `(-2, 3)` and 1002 only at `(-1, 2)`, so only the first branch holds.
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let mut bounds = Vec::new();

	for var in [x, y] {
		bounds.push(lia.compare(var, Cmp::Ge, -3)?);
		bounds.push(lia.compare(var, Cmp::Le, 3)?);
	}

	let sum = 1000 * x + 1001 * y;
	let first = lia.compare(sum.clone(), Cmp::Eq, 1003)?;
	let second = lia.compare(sum, Cmp::Eq, 1002)?;
	let condition = lia.compare(x, Cmp::Le, 0)?;
	let choice = lia.ite(condition, first, second)?;
	let all = lia.and(bounds.into_iter().chain([choice]))?;
	let found = model(lia.check(all, &Options::new())?);
	assert_eq!([x, y].map(|var| found.get_i128(var)), [Some(-2), Some(3)]);

	Ok(())
}

#[test]
fn disjunction_split() -> Result<(), Error> {
	// `x <= 2 or y <= 1 or z <= 1`, each disjunct written as a forall, is false
	// for x, y and z from 3 on, within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let ints = ["x", "y", "z"].map(|name| lia.int(name));
	let bound = ["k", "j", "i"].map(|name| lia.int(name));
	let blocks = izip!([5, 7, 9], ints, bound)
		.map(|(m, y, k)| multiples_between(&mut lia, k, y, m))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let any = lia.or(blocks)?;
	let large = ints
		.iter()
		.map(|&var| lia.compare(var, Cmp::Ge, 3))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let all = lia.and(large.iter().copied().chain([any]))?;
	assert_eq!(lia.check(all, &options)?, Answer::Unsat);

	// Without the lower bound of one variable, its own disjunct holds.
	for (free, largest) in [2, 1, 1].into_iter().enumerate() {
		let others = large
			.iter()
			.enumerate()
			.filter(|&(index, _)| index != free)
			.map(|(_, &expr)| expr);

		let query = lia.and(others.chain([any]))?;
		let found = model(lia.check(query, &options)?);
		let value = found.get_i128(ints[free]).expect("a free variable");
		assert!(value <= largest, "{found}");
	}

	Ok(())
}

#[test]
fn assumed_literals() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let small = lia.compare(x, Cmp::Le, 3)?;
	let large = lia.not(small)?;
	let one = lia.compare(y, Cmp::Eq, 1)?;
	let two = lia.compare(y, Cmp::Eq, 2)?;
	let first = lia.implies(small, one)?;
	let second = lia.implies(large, two)?;
	let all = lia.and([small, first, second])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(x_value <= 3 && y_value == 1, "{found}");

	let both = lia.and([small, large])?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	// The inner x is another variable, and no x in [-1, 3] is 5 modulo 7.
	let floor = lia.compare(x, Cmp::Ge, -20)?;
	let odd = lia.congruent(x, 1, 2)?;
	let low = lia.compare(x, Cmp::Ge, -1)?;
	let residue = lia.congruent(x, 5, 7)?;
	let body = lia.and([small, low, residue])?;
	let none = lia.exists([x], body)?;
	let shadowed = lia.and([small, floor, odd, none])?;
	assert_eq!(lia.check(shadowed, &Options::new())?, Answer::Unsat);

	let above_y = lia.compare(x, Cmp::Ge, y)?;
	let near = lia.congruent(x - y, 0, 7)?;
	let body = lia.and([small, above_y, near])?;
	let reaches = lia.exists([x], body)?;
	let four = lia.compare(y, Cmp::Ge, 4)?;
	let hidden = lia.and([small, floor, odd, four, reaches])?;
	assert_eq!(lia.check(hidden, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn miniscoping() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));

	// `exists y. (y = 2x and y >= 4) or 3y = x` is `x >= 2 or x = 0 (mod 3)`.
	let double = lia.compare(y, Cmp::Eq, 2 * x)?;
	let large = lia.compare(y, Cmp::Ge, 4)?;
	let left = lia.and([double, large])?;
	let third = lia.compare(3 * y, Cmp::Eq, x)?;
	let either = lia.or([left, third])?;
	let some = lia.exists([y], either)?;
	let at_least = lia.compare(x, Cmp::Ge, 2)?;
	let multiple = lia.congruent(x, 0, 3)?;
	let expected = lia.or([at_least, multiple])?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `forall y. (y >= 0 => x + y >= 1) and (y <= 0 => z - y >= 1)` is
	// `x >= 1 and z >= 1`.
	let natural = lia.compare(y, Cmp::Ge, 0)?;
	let reaches = lia.compare(x + y, Cmp::Ge, 1)?;
	let right = lia.implies(natural, reaches)?;
	let negative = lia.compare(y, Cmp::Le, 0)?;
	let stays = lia.compare(z - y, Cmp::Ge, 1)?;
	let left = lia.implies(negative, stays)?;
	let both = lia.and([right, left])?;
	let every = lia.forall([y], both)?;
	let x_positive = lia.compare(x, Cmp::Ge, 1)?;
	let z_positive = lia.compare(z, Cmp::Ge, 1)?;
	let expected = lia.and([x_positive, z_positive])?;
	let equivalence = lia.iff(every, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	Ok(())
}

/// `forall i. OR_j (x_1 < ... < x_n and k in gap j and i != j)` over the n + 1
/// gaps between the sorted x, open or closed at both ends.
fn sorted_search(lia: &mut Lia, xs: &[IntVar], k: IntVar, closed: bool) -> Result<Expr, Error> {
	let i = lia.int("i");

	let [below, above] = if closed {
		[Cmp::Ge, Cmp::Le]
	} else {
		[Cmp::Gt, Cmp::Lt]
	};

	let sorted = xs
		.array_windows()
		.map(|&[low, high]| lia.compare(low, Cmp::Lt, high))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let mut branches = Vec::new();

	for gap in 0..=xs.len() {
		let mut parts = sorted.clone();
		if let Some(&low) = gap.checked_sub(1).and_then(|index| xs.get(index)) {
			parts.push(lia.compare(k, below, low)?);
		}

		if let Some(&high) = xs.get(gap) {
			parts.push(lia.compare(k, above, high)?);
		}

		let index = i128::try_from(gap).expect("a small gap");
		parts.push(lia.compare(i, Cmp::Ne, index)?);
		branches.push(lia.and(parts)?);
	}

	let any = lia.or(branches)?;

	lia.forall([i], any)
}

#[test]
fn common_disjuncts() -> Result<(), Error> {
	// The open gaps are decided within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let xs = ints(&mut lia, "x", 10);
	let k = lia.int("k");

	// Open gaps exclude each other, so some i is the gap of k.
	let open = sorted_search(&mut lia, &xs, k, false)?;
	assert_eq!(lia.check(open, &options)?, Answer::Unsat);

	// Closed gaps meet at each x, where k lies in two of them.
	let closed = sorted_search(&mut lia, &xs, k, true)?;
	let found = model(lia.check(closed, &Options::new())?);
	let values: Vec<i128> = xs
		.iter()
		.map(|&var| found.get_i128(var).expect("a free variable"))
		.collect();

	let k_value = found.get_i128(k).expect("a free variable");
	assert!(values.is_sorted() && values.contains(&k_value), "{found}");

	// `exists y. (x >= 5 or y = 2x) and (x >= 5 or y = 2x + 1)` is `x >= 5`.
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let large = lia.compare(x, Cmp::Ge, 5)?;
	let even = lia.compare(y, Cmp::Eq, 2 * x)?;
	let odd = lia.compare(y, Cmp::Eq, 2 * x + 1)?;
	let first = lia.or([large, even])?;
	let second = lia.or([large, odd])?;
	let both = lia.and([first, second])?;
	let some = lia.exists([y], both)?;
	let equivalence = lia.iff(some, large)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	Ok(())
}

#[test]
fn large_moduli() -> Result<(), Error> {
	// Congruences modulo about 300000, decided within this state limit.
	let options = Options::new().max_states(100_000);
	let mut lia = Lia::new();
	let [x, rest, q, m, f] = ["x", "rest", "q", "m", "f"].map(|name| lia.int(name));

	let residue = lia.congruent(x, rest, 299_993)?;
	let r_low = lia.compare(rest, Cmp::Ge, 0)?;
	let r_high = lia.compare(rest, Cmp::Le, 299_992)?;
	let large = lia.compare(5 * x, Cmp::Ge, 1_947_903)?;
	let remainder = lia.and([residue, r_low, r_high, large])?;
	let found = model(lia.check(remainder, &options)?);
	let x_value = found.get_i128(x).expect("x is free");
	let r_value = found.get_i128(rest).expect("rest is free");
	assert_eq!((x_value - r_value) % 299_993, 0);
	assert!((0..299_993).contains(&r_value) && 5 * x_value >= 1_947_903);

	let first = lia.congruent(4 * q, m, 299_978)?;
	let second = lia.congruent(4 * q + 4, 0, 299_978)?;
	let m_low = lia.compare(m, Cmp::Ge, 0)?;
	let m_high = lia.compare(m, Cmp::Le, 299_977)?;
	let other = lia.compare(m, Cmp::Ne, 299_974)?;
	let both = lia.and([first, second, m_low, m_high, other])?;
	assert_eq!(lia.check(both, &options)?, Answer::Unsat);

	let condition = lia.compare(rest, Cmp::Le, 7)?;
	let then = lia.compare(f, Cmp::Eq, q - 10)?;
	let otherwise = lia.compare(f, Cmp::Eq, q - 11)?;
	let defined = lia.ite(condition, then, otherwise)?;
	let natural = lia.compare(q, Cmp::Ge, 0)?;
	let periodic = lia.congruent(q, rest, 299_993)?;
	let low = lia.compare(f, Cmp::Lt, -20)?;
	let hull = lia.and([defined, natural, periodic, low])?;
	assert_eq!(lia.check(hull, &options)?, Answer::Unsat);

	let high = lia.compare(f, Cmp::Lt, 20)?;
	let kept = lia.and([defined, natural, periodic, high])?;
	let found = model(lia.check(kept, &options)?);
	let f_value = found.get_i128(f).expect("f is free");
	assert!(f_value < 20);

	Ok(())
}

#[test]
fn branch_intervals() -> Result<(), Error> {
	// The then branch fixes x at 5, where x = 2 (mod 3) holds. The else branch
	// needs x = 0 (mod 1000), which no odd x up to 10 meets.
	let mut lia = Lia::new();
	let x = lia.int("x");
	let low = lia.compare(x, Cmp::Ge, 0)?;
	let high = lia.compare(x, Cmp::Le, 10)?;
	let odd = lia.congruent(x, 1, 2)?;
	let five = lia.compare(x, Cmp::Eq, 5)?;
	let holds = lia.congruent(x, 2, 3)?;
	let round = lia.congruent(x, 0, 1000)?;
	let choice = lia.ite(five, holds, round)?;
	let all = lia.and([low, high, odd, choice])?;
	let found = model(lia.check(all, &Options::new())?);
	assert_eq!(found.get_i128(x), Some(5), "{found}");

	Ok(())
}

#[test]
fn branch_context() -> Result<(), Error> {
	// x = 1 (mod 3) is false where x is 5, but not outside the branch, where it
	// leaves x = 7.
	for branch_first in [true, false] {
		let mut lia = Lia::new();
		let x = lia.int("x");
		let low = lia.compare(x, Cmp::Ge, 0)?;
		let high = lia.compare(x, Cmp::Le, 10)?;
		let odd = lia.congruent(x, 1, 2)?;
		let five = lia.compare(x, Cmp::Eq, 5)?;
		let one = lia.congruent(x, 1, 3)?;
		let seven = lia.compare(x, Cmp::Eq, 7)?;
		let far = lia.compare(x, Cmp::Eq, 99)?;

		let [branch, open] = if branch_first {
			let branch = lia.ite(five, one, seven)?;
			[branch, lia.or([one, far])?]
		} else {
			let open = lia.or([one, far])?;
			[lia.ite(five, one, seven)?, open]
		};

		let all = lia.and([low, high, odd, branch, open])?;
		let found = model(lia.check(all, &Options::new())?);
		assert_eq!(found.get_i128(x), Some(7), "{found}");
	}

	Ok(())
}

#[test]
fn joined_contexts() -> Result<(), Error> {
	// `x <= 2 or x >= 7 or y = 5` is `x <= 2 or y = 5` in the then branch and
	// `x >= 7 or y = 5` in the else branch.
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let p = lia.bool("p");
	let low = lia.compare(x, Cmp::Ge, 0)?;
	let high = lia.compare(x, Cmp::Le, 10)?;
	let small = lia.compare(x, Cmp::Le, 2)?;
	let large = lia.compare(x, Cmp::Ge, 7)?;
	let five = lia.compare(y, Cmp::Eq, 5)?;
	let apart = lia.or([small, large, five])?;
	let holds = lia.holds(p);
	let fails = lia.not(holds)?;
	let then = lia.and([apart, holds])?;
	let otherwise = lia.and([apart, fails])?;
	let four = lia.compare(x, Cmp::Le, 4)?;
	let choice = lia.ite(four, then, otherwise)?;
	let formula = lia.and([low, high, choice])?;

	// The simplified branches, written with other comparisons.
	let one = lia.compare(x, Cmp::Le, 1)?;
	let two = lia.compare(x, Cmp::Eq, 2)?;
	let low_part = lia.or([one, two, five])?;
	let seven = lia.compare(x, Cmp::Eq, 7)?;
	let eight = lia.compare(x, Cmp::Ge, 8)?;
	let high_part = lia.or([seven, eight, five])?;
	let then = lia.and([low_part, holds])?;
	let otherwise = lia.and([high_part, fails])?;
	let five_or_less = lia.compare(x, Cmp::Lt, 5)?;
	let choice = lia.ite(five_or_less, then, otherwise)?;
	let expected = lia.and([low, high, choice])?;

	let equivalence = lia.iff(formula, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	Ok(())
}

#[test]
fn series_chain() -> Result<(), Error> {
	// Each diamond gives `x_{i+1} <= a_i <= x_i` or `x_{i+1} <= b_i <= x_i`, so
	// the chain falls. Decided within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let xs = ints(&mut lia, "x", 9);
	let mut diamonds = Vec::new();

	for (index, &[top, bottom]) in xs.array_windows().enumerate() {
		let a = lia.int(format!("a{index}"));
		let b = lia.int(format!("b{index}"));
		let into_a = lia.compare(a, Cmp::Le, top)?;
		let through_a = lia.compare(bottom, Cmp::Le, a)?;
		let into_b = lia.compare(b, Cmp::Le, top)?;
		let either = lia.or([through_a, into_b])?;
		let through_b = lia.compare(bottom, Cmp::Le, b)?;
		diamonds.extend([into_a, either, through_b]);
	}

	let chain = lia.and(diamonds)?;
	let last = xs[xs.len() - 1];
	let rising = lia.compare(last, Cmp::Gt, xs[0])?;
	let both = lia.and([chain, rising])?;
	assert_eq!(lia.check(both, &options)?, Answer::Unsat);

	let level = lia.compare(last, Cmp::Eq, xs[0])?;
	let both = lia.and([chain, level])?;
	let found = model(lia.check(both, &options)?);
	assert_eq!(found.get_i128(last), found.get_i128(xs[0]), "{found}");

	Ok(())
}

#[test]
fn series_directions() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| lia.int(name));

	// `exists x. x <= y and (x >= z or x > w)` is `y >= z or y > w`.
	let bound = lia.compare(x, Cmp::Le, y)?;
	let over_z = lia.compare(x, Cmp::Ge, z)?;
	let over_w = lia.compare(x, Cmp::Gt, w)?;
	let either = lia.or([over_z, over_w])?;
	let body = lia.and([bound, either])?;
	let raised = lia.exists([x], body)?;
	let y_over_z = lia.compare(y, Cmp::Ge, z)?;
	let y_over_w = lia.compare(y, Cmp::Gt, w)?;
	let expected = lia.or([y_over_z, y_over_w])?;
	let equivalence = lia.iff(raised, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `exists x. x >= y and (x <= z or 2x < w)` is `y <= z or 2y < w`.
	let bound = lia.compare(x, Cmp::Ge, y)?;
	let under_z = lia.compare(x, Cmp::Le, z)?;
	let under_w = lia.compare(2 * x, Cmp::Lt, w)?;
	let either = lia.or([under_z, under_w])?;
	let body = lia.and([bound, either])?;
	let lowered = lia.exists([x], body)?;
	let y_under_z = lia.compare(y, Cmp::Le, z)?;
	let y_under_w = lia.compare(2 * y, Cmp::Lt, w)?;
	let expected = lia.or([y_under_z, y_under_w])?;
	let equivalence = lia.iff(lowered, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `exists x. 2x <= y and (x >= z or x >= w)` is `2z <= y or 2w <= y`.
	let bound = lia.compare(2 * x, Cmp::Le, y)?;
	let over_z = lia.compare(x, Cmp::Ge, z)?;
	let over_w = lia.compare(x, Cmp::Ge, w)?;
	let either = lia.or([over_z, over_w])?;
	let body = lia.and([bound, either])?;
	let halved = lia.exists([x], body)?;
	let z_half = lia.compare(2 * z, Cmp::Le, y)?;
	let w_half = lia.compare(2 * w, Cmp::Le, y)?;
	let expected = lia.or([z_half, w_half])?;
	let equivalence = lia.iff(halved, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `exists x. x <= y and not (x >= w and z >= 0)` holds at any low x.
	let bound = lia.compare(x, Cmp::Le, y)?;
	let over_w = lia.compare(x, Cmp::Ge, w)?;
	let natural = lia.compare(z, Cmp::Ge, 0)?;
	let both = lia.and([over_w, natural])?;
	let neither = lia.not(both)?;
	let body = lia.and([bound, neither])?;
	let low = lia.exists([x], body)?;
	assert_eq!(lia.counterexample(low, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn series_polarities() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let bound = lia.compare(x, Cmp::Le, y)?;
	let three = lia.compare(x, Cmp::Ge, 3)?;
	let one = lia.compare(z, Cmp::Eq, 1)?;
	let two = lia.compare(z, Cmp::Eq, 2)?;
	let y_three = lia.compare(y, Cmp::Ge, 3)?;

	// `exists x. x <= y and (x >= 3 <=> z = 1)` is `z != 1 or y >= 3`, as a low
	// x takes the other side.
	let sides = lia.iff(three, one)?;
	let body = lia.and([bound, sides])?;
	let some = lia.exists([x], body)?;
	let expected = lia.implies(one, y_three)?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	// `exists x. x <= y and ite(x >= 3, z = 1, z = 2)` is
	// `z = 2 or (z = 1 and y >= 3)`.
	let choice = lia.ite(three, one, two)?;
	let body = lia.and([bound, choice])?;
	let some = lia.exists([x], body)?;
	let high = lia.and([one, y_three])?;
	let expected = lia.or([two, high])?;
	let equivalence = lia.iff(some, expected)?;
	assert_eq!(
		lia.counterexample(equivalence, &Options::new())?,
		Answer::Unsat
	);

	Ok(())
}

#[test]
fn equation_split() -> Result<(), Error> {
	// `exists y. (y = x or y = x + 1) and y >= 10` is `x >= 9`, also under a
	// negation.
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let equal = lia.compare(y, Cmp::Eq, x)?;
	let next = lia.compare(y, Cmp::Eq, x + 1)?;
	let either = lia.or([equal, next])?;
	let large = lia.compare(y, Cmp::Ge, 10)?;
	let body = lia.and([either, large])?;
	let shifted = lia.exists([y], body)?;

	let small = lia.compare(x, Cmp::Le, 8)?;
	let too_small = lia.and([small, shifted])?;
	assert_eq!(lia.check(too_small, &Options::new())?, Answer::Unsat);

	let nine = lia.compare(x, Cmp::Eq, 9)?;
	let fits = lia.and([nine, shifted])?;
	assert!(matches!(lia.check(fits, &Options::new())?, Answer::Sat(_)));

	let unshifted = lia.not(shifted)?;
	let below = lia.and([small, unshifted])?;
	assert!(matches!(lia.check(below, &Options::new())?, Answer::Sat(_)));

	let at_nine = lia.and([nine, unshifted])?;
	assert_eq!(lia.check(at_nine, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn window_bounds() -> Result<(), Error> {
	// The models with the fewest bits have |x| = 599991 = 5 + 2 * 299993, the
	// least odd |x| >= 6 with |x| = 5 (mod 299993).
	let options = Options::new().max_states(100_000);
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let odd = lia.congruent(x, 1, 2)?;

	let above = lia.compare(x, Cmp::Ge, 6)?;
	let residue = lia.congruent(x, 5, 299_993)?;
	let below_y = lia.compare(x, Cmp::Le, y)?;
	let y_low = lia.compare(y, Cmp::Ge, 0)?;
	let y_high = lia.compare(y, Cmp::Le, 10_000_000)?;
	let y_triple = lia.congruent(y, 0, 3)?;
	let up = lia.and([above, residue, odd, below_y, y_low, y_high, y_triple])?;
	let found = model(lia.check(up, &options)?);
	assert_eq!(found.get_i128(x), Some(599_991), "{found}");

	let below = lia.compare(x, Cmp::Le, -6)?;
	let negative = lia.congruent(x, -5, 299_993)?;
	let down = lia.and([below, negative, odd])?;
	let found = model(lia.check(down, &options)?);
	assert_eq!(found.get_i128(x), Some(-599_991), "{found}");

	let z = lia.int("z");

	for sign in [1_i128, -1] {
		let beyond = lia.compare(sign * x, Cmp::Ge, 6)?;
		let residue = lia.congruent(sign * x, 5, 299_993)?;
		let within = lia.compare(sign * x, Cmp::Le, sign * z)?;
		let body = lia.and([beyond, residue, odd, within])?;
		let some = lia.exists([x], body)?;

		let far = lia.compare(sign * z, Cmp::Ge, 599_991)?;
		let claim = lia.implies(far, some)?;
		let every = lia.forall([z], claim)?;
		assert!(matches!(lia.check(every, &options)?, Answer::Sat(_)));

		let near = lia.compare(sign * z, Cmp::Ge, 599_990)?;
		let claim = lia.implies(near, some)?;
		let every = lia.forall([z], claim)?;
		assert_eq!(lia.check(every, &options)?, Answer::Unsat);
	}

	Ok(())
}

#[test]
fn nested_window_bounds() -> Result<(), Error> {
	// The congruences lie in a disjunction, and then the incongruences under a
	// negation. The models with the fewest bits are 299998 and 300003.
	let options = Options::new().max_states(100_000);
	let mut lia = Lia::new();
	let x = lia.int("x");
	let above = lia.compare(x, Cmp::Ge, 11)?;
	let five = lia.congruent(x, 5, 299_993)?;
	let ten = lia.congruent(x, 10, 299_993)?;
	let either = lia.or([five, ten])?;
	let both = lia.and([above, either])?;
	let found = model(lia.check(both, &options)?);
	assert!(
		matches!(found.get_i128(x), Some(299_998 | 300_003)),
		"{found}"
	);

	let not_five = lia.not(five)?;
	let not_ten = lia.not(ten)?;
	let neither = lia.and([not_five, not_ten])?;
	let some = lia.not(neither)?;
	let negated = lia.and([above, some])?;
	let found = model(lia.check(negated, &options)?);
	assert!(
		matches!(found.get_i128(x), Some(299_998 | 300_003)),
		"{found}"
	);

	Ok(())
}

#[test]
fn lazy_blocks() -> Result<(), Error> {
	// Above 2, only 4 and 7 are no sum of threes and fives.
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let negative_y = lia.compare(y, Cmp::Lt, 0)?;
	let negative_z = lia.compare(z, Cmp::Lt, 0)?;
	let other = lia.compare(3 * y + 5 * z, Cmp::Ne, x)?;
	let body = lia.or([negative_y, negative_z, other])?;
	let gap = lia.forall([y, z], body)?;

	let three = lia.compare(x, Cmp::Ge, 3)?;
	let above = lia.and([three, gap])?;
	let found = model(lia.check(above, &Options::new())?);
	assert!(matches!(found.get_i128(x), Some(4 | 7)), "{found}");

	let eight = lia.compare(x, Cmp::Ge, 8)?;
	let beyond = lia.and([eight, gap])?;
	assert_eq!(lia.check(beyond, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn lazy_blocks_overflow() -> Result<(), Error> {
	// At x >= 2^125, 8x >= 2^128 is past i128. Every multiple of 8 from 8 on is a
	// sum of threes and fives.
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let negative_y = lia.compare(y, Cmp::Lt, 0)?;
	let negative_z = lia.compare(z, Cmp::Lt, 0)?;
	let other = lia.compare(3 * y + 5 * z, Cmp::Ne, 8 * x)?;
	let body = lia.or([negative_y, negative_z, other])?;
	let gap = lia.forall([y, z], body)?;

	let large = lia.compare(x, Cmp::Ge, 1_i128 << 125)?;
	let both = lia.and([large, gap])?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn wide_instances() -> Result<(), Error> {
	// `3a + 5b != x0 + .. + x15` has 18 variables, the 16 free ones in [0, 3].
	// Only 1, 2, 4 and 7 are positive and no sum of threes and fives.
	let mut lia = Lia::new();
	let xs = ints(&mut lia, "x", 16);
	let [a, b] = ["a", "b"].map(|name| lia.int(name));
	let sum = xs.iter().copied().sum::<IntTerm>();
	let negative_a = lia.compare(a, Cmp::Lt, 0)?;
	let negative_b = lia.compare(b, Cmp::Lt, 0)?;
	let other = lia.compare(3 * a + 5 * b, Cmp::Ne, sum.clone())?;
	let body = lia.or([negative_a, negative_b, other])?;
	let mut conjuncts = vec![lia.forall([a, b], body)?, lia.compare(sum, Cmp::Ge, 1)?];

	for &x in &xs {
		conjuncts.push(lia.compare(x, Cmp::Ge, 0)?);
		conjuncts.push(lia.compare(x, Cmp::Le, 3)?);
	}

	let all = lia.and(conjuncts)?;
	let found = model(lia.check(all, &Options::new())?);
	let total: i128 = xs
		.iter()
		.map(|&x| found.get_i128(x).expect("a free variable"))
		.sum();

	assert!(matches!(total, 1 | 2 | 4 | 7), "{found}");

	Ok(())
}

#[test]
fn lazy_blocks_rebinding() -> Result<(), Error> {
	// The inner x is bound, so it does not take the value of the outer x. One of
	// y + 1 and y + 2 is even, so the inner forall is false and the outer one
	// says x is no sum of threes and fives.
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let below = lia.compare(x, Cmp::Le, y)?;
	let beyond = lia.compare(x, Cmp::Gt, y + 2)?;
	let odd = lia.congruent(x, 1, 2)?;
	let window = lia.or([below, beyond, odd])?;
	let no_even = lia.forall([x], window)?;

	let negative_y = lia.compare(y, Cmp::Lt, 0)?;
	let negative_z = lia.compare(z, Cmp::Lt, 0)?;
	let other = lia.compare(3 * y + 5 * z, Cmp::Ne, x)?;
	let body = lia.or([negative_y, negative_z, other, no_even])?;
	let gap = lia.forall([y, z], body)?;

	let three = lia.compare(x, Cmp::Ge, 3)?;
	let above = lia.and([three, gap])?;
	let found = model(lia.check(above, &Options::new())?);
	assert!(matches!(found.get_i128(x), Some(4 | 7)), "{found}");

	Ok(())
}

#[test]
fn separate_groups() -> Result<(), Error> {
	// The free variables share no conjunct. Only 4 and 7 are above 2 and no sum
	// of threes and fives, and none is above 7.
	let mut lia = Lia::new();
	let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| lia.int(name));
	let negative_y = lia.compare(y, Cmp::Lt, 0)?;
	let negative_z = lia.compare(z, Cmp::Lt, 0)?;
	let other = lia.compare(3 * y + 5 * z, Cmp::Ne, x)?;
	let body = lia.or([negative_y, negative_z, other])?;
	let gap = lia.forall([y, z], body)?;
	let five = lia.compare(w, Cmp::Eq, 5)?;

	let three = lia.compare(x, Cmp::Ge, 3)?;
	let both = lia.and([three, gap, five])?;
	let found = model(lia.check(both, &Options::new())?);
	assert!(matches!(found.get_i128(x), Some(4 | 7)), "{found}");
	assert_eq!(found.get_i128(w), Some(5), "{found}");

	let eight = lia.compare(x, Cmp::Ge, 8)?;
	let beyond = lia.and([eight, gap, five])?;
	assert_eq!(lia.check(beyond, &Options::new())?, Answer::Unsat);

	let others = ["u", "v", "s", "t"].map(|name| lia.int(name));
	let mut parts = vec![eight];

	for var in [x].into_iter().chain(others) {
		let other = lia.compare(3 * y + 5 * z, Cmp::Ne, var)?;
		let body = lia.or([negative_y, negative_z, other])?;
		let gap = lia.forall([y, z], body)?;
		let three = lia.compare(var, Cmp::Ge, 3)?;
		parts.extend([three, gap]);
	}

	let all = lia.and(parts)?;
	assert_eq!(
		lia.check(all, &Options::new().max_states(1000))?,
		Answer::Unsat
	);

	Ok(())
}

#[test]
fn mutual_bounds() -> Result<(), Error> {
	// Every branch of both disjunctions has x <= 2, but
	// `exists above. 100 <= above <= x` needs x >= 100.
	let mut lia = Lia::new();
	let [x, y, tag, mark, above] = ["x", "y", "tag", "mark", "above"].map(|name| lia.int(name));
	let branches = |lia: &mut Lia, var: IntVar| -> Result<Expr, Error> {
		let x_small = lia.compare(x, Cmp::Le, 2)?;
		let y_small = lia.compare(y, Cmp::Le, 1)?;
		let zero = lia.compare(var, Cmp::Eq, 0)?;
		let one = lia.compare(var, Cmp::Eq, 1)?;
		let first = lia.and([x_small, y_small, zero])?;
		let second = lia.and([x_small, y_small, one])?;

		lia.or([first, second])
	};

	let first = branches(&mut lia, tag)?;
	let second = branches(&mut lia, mark)?;
	let large = lia.compare(above, Cmp::Ge, 100)?;
	let below = lia.compare(above, Cmp::Le, x)?;
	let body = lia.and([large, below])?;
	let beyond = lia.exists([above], body)?;
	let all = lia.and([first, second, beyond])?;
	assert_eq!(lia.check(all, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn narrowing_cycle() -> Result<(), Error> {
	// Each branch orders the variables in a cycle, such as x < y < x or
	// x < y < z < x, within [0, 2^40].
	let mut lia = Lia::new();
	let [x, y, tag] = ["x", "y", "tag"].map(|name| lia.int(name));
	let mut conjuncts = Vec::new();

	for var in [x, y] {
		conjuncts.push(lia.compare(var, Cmp::Ge, 0)?);
		conjuncts.push(lia.compare(var, Cmp::Le, 1_i64 << 40)?);
	}

	let below = lia.compare(x, Cmp::Lt, y)?;
	let above = lia.compare(y, Cmp::Lt, x)?;
	let far_above = lia.compare(y + 1, Cmp::Lt, x)?;
	let zero = lia.compare(tag, Cmp::Eq, 0)?;
	let one = lia.compare(tag, Cmp::Eq, 1)?;
	let first = lia.and([below, above, zero])?;
	let second = lia.and([below, far_above, one])?;
	conjuncts.push(lia.or([first, second])?);

	let all = lia.and(conjuncts)?;
	assert_eq!(lia.check(all, &Options::new())?, Answer::Unsat);

	let z = lia.int("z");
	let mut conjuncts = Vec::new();

	for var in [x, y, z] {
		conjuncts.push(lia.compare(var, Cmp::Ge, 0)?);
		conjuncts.push(lia.compare(var, Cmp::Le, 1_i64 << 40)?);
	}

	let next = lia.compare(y, Cmp::Lt, z)?;
	let back = lia.compare(z, Cmp::Lt, x)?;
	let far_back = lia.compare(z + 1, Cmp::Lt, x)?;
	let first = lia.and([below, next, back, zero])?;
	let second = lia.and([below, next, far_back, one])?;
	conjuncts.push(lia.or([first, second])?);

	let all = lia.and(conjuncts)?;
	assert_eq!(lia.check(all, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn forall_remainder() -> Result<(), Error> {
	// `forall y. x = y (mod 299993) and 0 <= y <= 299992` fails at every y < 0.
	let options = Options::new().max_states(100_000);
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let residue = lia.congruent(x, y, 299_993)?;
	let low = lia.compare(y, Cmp::Ge, 0)?;
	let high = lia.compare(y, Cmp::Le, 299_992)?;
	let body = lia.and([residue, low, high])?;
	let every = lia.forall([y], body)?;
	assert_eq!(lia.check(every, &options)?, Answer::Unsat);

	Ok(())
}

#[test]
fn wide_window() -> Result<(), Error> {
	let options = Options::new().max_states(100_000);
	let mut lia = Lia::new();
	let [x, y, z] = ["x", "y", "z"].map(|name| lia.int(name));
	let residue = lia.congruent(x, y, 299_993)?;
	let low = lia.compare(y, Cmp::Ge, 0)?;
	let high = lia.compare(y, Cmp::Le, 299_992)?;
	let apart = lia.compare(x, Cmp::Ne, 183_796)?;
	let small = lia.congruent(2 * x, z, 5)?;
	let all = lia.and([residue, low, high, apart, small])?;
	let found = model(lia.check(all, &options)?);
	let x_value = found.get_i128(x).expect("x is free");
	let y_value = found.get_i128(y).expect("y is free");
	assert_eq!((x_value - y_value).rem_euclid(299_993), 0);

	Ok(())
}

#[test]
fn window_extremes() -> Result<(), Error> {
	// With y in [1, 3], `(2^126 - 2)w + y > -(2^126 - 2)` fails just at w <= -2,
	// so the forall is `x >= -5`.
	let mut lia = Lia::new();
	let [x, y, w] = ["x", "y", "w"].map(|name| lia.int(name));
	let g = (1_i128 << 126) - 2;
	let low = lia.compare(y, Cmp::Ge, 1)?;
	let high = lia.compare(y, Cmp::Le, 3)?;
	let heavy = lia.compare(g * w + y, Cmp::Gt, -g)?;
	let below = lia.compare(3 * w, Cmp::Lt, x)?;
	let body = lia.or([heavy, below])?;
	let block = lia.forall([w], body)?;
	let x_low = lia.compare(x, Cmp::Le, -6)?;
	let all = lia.and([low, high, block, x_low])?;
	assert_eq!(lia.check(all, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn bool_variables() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let holds = lia.holds(b);
	let three = lia.compare(x, Cmp::Eq, 3)?;
	let both = lia.and([holds, three])?;
	let found = model(lia.check(both, &Options::new())?);
	assert_eq!(
		(found.get_i128(x), found.get_bool(b)),
		(Some(3), Some(true))
	);
	assert_eq!(found.to_string(), "x = 3, b = true");
	assert_eq!(
		found
			.iter()
			.map(|(_, _, value)| value)
			.collect::<Vec<&Value>>(),
		[&Value::Int(BigInt::from(3)), &Value::Bool(true)]
	);

	let not = lia.not(holds)?;
	let neither = lia.and([not, three])?;
	let found = model(lia.check(neither, &Options::new())?);
	assert_eq!(found.get_bool(b), Some(false));

	let contradiction = lia.and([holds, not])?;
	assert_eq!(lia.check(contradiction, &Options::new())?, Answer::Unsat);

	Ok(())
}

#[test]
fn bool_quantifiers() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let c = lia.bool("c");
	let holds = lia.holds(b);
	let one = lia.compare(x, Cmp::Eq, 1)?;
	let two = lia.compare(x, Cmp::Eq, 2)?;
	let chosen = lia.ite(holds, one, two)?;
	let some_x = lia.exists([x], chosen)?;
	let every_b = lia.forall([b], some_x)?;
	assert_eq!(lia.counterexample(every_b, &Options::new())?, Answer::Unsat);

	let every_x = lia.forall([x], chosen)?;
	let some_b = lia.exists([b], every_x)?;
	assert_eq!(lia.check(some_b, &Options::new())?, Answer::Unsat);

	let both = lia.forall([Variable::from(x), Variable::from(b)], chosen)?;
	assert_eq!(lia.check(both, &Options::new())?, Answer::Unsat);

	// `forall c. (c <=> b) => x = 1 or c` pins neither b nor x but needs one of
	// them.
	let c_holds = lia.holds(c);
	let same = lia.iff(c_holds, holds)?;
	let either = lia.or([one, c_holds])?;
	let implied = lia.implies(same, either)?;
	let every_c = lia.forall([c], implied)?;
	let not_one = lia.compare(x, Cmp::Ne, 1)?;
	let not_b = lia.not(holds)?;
	let falsified = lia.and([every_c, not_one, not_b])?;
	assert_eq!(lia.check(falsified, &Options::new())?, Answer::Unsat);

	let kept = lia.and([every_c, not_one])?;
	let found = model(lia.check(kept, &Options::new())?);
	assert_eq!(found.get_bool(b), Some(true));
	assert_ne!(found.get_i128(x), Some(1));

	Ok(())
}

#[test]
fn bool_definitions() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let c = lia.bool("c");
	let holds = lia.holds(b);
	let c_holds = lia.holds(c);
	let large = lia.compare(x, Cmp::Gt, 2)?;
	let defined = lia.iff(holds, large)?;
	let small = lia.compare(x, Cmp::Lt, 5)?;
	let not_c = lia.not(c_holds)?;
	let negation = lia.iff(c_holds, holds)?;
	let not_negation = lia.not(negation)?;
	let all = lia.and([defined, holds, small, not_negation])?;
	let found = model(lia.check(all, &Options::new())?);
	assert_eq!(
		(found.get_bool(b), found.get_bool(c)),
		(Some(true), Some(false))
	);
	assert!(matches!(found.get_i128(x), Some(3 | 4)));

	let bound = lia.exists([b], all)?;
	let with_c = lia.and([bound, not_c])?;
	let found = model(lia.check(with_c, &Options::new())?);
	assert!(matches!(found.get_i128(x), Some(3 | 4)));

	let falsified = lia.and([bound, c_holds])?;
	assert_eq!(lia.check(falsified, &Options::new())?, Answer::Unsat);

	let [threes, fives] = ["y", "z"].map(|name| lia.int(name));
	let paid = lia.compare(3 * threes + 5 * fives, Cmp::Eq, x)?;
	let threes_natural = lia.compare(threes, Cmp::Ge, 0)?;
	let fives_natural = lia.compare(fives, Cmp::Ge, 0)?;
	let two_threes = lia.compare(threes, Cmp::Ge, 2)?;
	let three_fives = lia.compare(fives, Cmp::Ge, 3)?;
	let named = lia.iff(holds, two_threes)?;
	let first = lia.or([named, three_fives])?;
	let second = lia.or([holds, three_fives])?;
	let body = lia.and([paid, threes_natural, fives_natural, first, second])?;
	let rebound = lia.exists([Variable::from(b), threes.into(), fives.into()], body)?;
	let either = lia.or([holds, rebound])?;
	let not_b = lia.not(holds)?;
	let six = lia.compare(x, Cmp::Eq, 6)?;
	let shadowed = lia.and([not_b, six, either])?;
	let found = model(lia.check(shadowed, &Options::new())?);
	assert_eq!(
		(found.get_i128(x), found.get_bool(b)),
		(Some(6), Some(false))
	);

	Ok(())
}

#[test]
fn bool_polarity() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let holds = lia.holds(b);
	let one = lia.compare(x, Cmp::Eq, 1)?;
	let two = lia.compare(x, Cmp::Eq, 2)?;
	let either = lia.or([holds, one])?;
	let all = lia.and([either, two])?;
	let found = model(lia.check(all, &Options::new())?);
	assert_eq!(
		(found.get_i128(x), found.get_bool(b)),
		(Some(2), Some(true))
	);

	let not_b = lia.not(holds)?;
	let positive = lia.compare(x, Cmp::Gt, 0)?;
	let guarded = lia.or([not_b, positive])?;
	let every_b = lia.forall([b], guarded)?;
	let negative = lia.compare(x, Cmp::Lt, 0)?;
	let falsified = lia.and([every_b, negative])?;
	assert_eq!(lia.check(falsified, &Options::new())?, Answer::Unsat);

	let some_b = lia.exists([b], guarded)?;
	let kept = lia.and([some_b, negative])?;
	assert!(matches!(lia.check(kept, &Options::new())?, Answer::Sat(_)));

	Ok(())
}

#[test]
fn bool_ites() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let b = lia.bool("b");
	let holds = lia.holds(b);
	let not_b = lia.not(holds)?;
	let one = lia.compare(x, Cmp::Eq, 1)?;
	let two = lia.compare(x, Cmp::Eq, 2)?;
	let three = lia.compare(x, Cmp::Eq, 3)?;

	let inner = lia.ite(holds, one, two)?;
	let first = lia.ite(holds, inner, three)?;
	let inner = lia.ite(holds, two, three)?;
	let second = lia.ite(holds, one, inner)?;

	for nested in [first, second] {
		let taken = lia.and([nested, holds])?;
		assert_eq!(
			model(lia.check(taken, &Options::new())?).get_i128(x),
			Some(1)
		);

		let skipped = lia.and([nested, not_b])?;
		assert_eq!(
			model(lia.check(skipped, &Options::new())?).get_i128(x),
			Some(3)
		);

		let middle = lia.and([nested, two])?;
		assert_eq!(lia.check(middle, &Options::new())?, Answer::Unsat);
	}

	Ok(())
}

#[test]
fn bool_tapes() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let z = lia.int("z");
	let b = lia.bool("b");
	let holds = lia.holds(b);
	let not_b = lia.not(holds)?;
	let paid = lia.compare(3 * y + 5 * z, Cmp::Eq, x)?;
	let y_natural = lia.compare(y, Cmp::Ge, 0)?;
	let z_natural = lia.compare(z, Cmp::Ge, 0)?;
	let body = lia.and([paid, y_natural, z_natural])?;
	let payable = lia.exists([y, z], body)?;
	let unpayable = lia.not(payable)?;
	let positive = lia.compare(x, Cmp::Gt, 0)?;

	let if_not_b = lia.or([holds, payable])?;
	let if_b = lia.or([not_b, unpayable])?;
	let all = lia.and([if_not_b, if_b, positive])?;
	let found = model(lia.check(all, &Options::new())?);
	let expected = found
		.get_i128(x)
		.map(|value| (0..=value / 3).all(|y| (value - 3 * y) % 5 != 0));

	assert_eq!(found.get_bool(b), expected);

	Ok(())
}

#[test]
fn bool_instances() -> Result<(), Error> {
	let mut lia = Lia::new();
	let all_payable = every_payable(&mut lia, 7)?;
	let p = lia.bool("p");
	let q = lia.bool("q");
	let p_holds = lia.holds(p);
	let q_holds = lia.holds(q);
	let not_p = lia.not(p_holds)?;
	let not_q = lia.not(q_holds)?;

	// 7 is not payable, so the claim is `p or q`.
	let either = lia.or([not_q, all_payable])?;
	let neither = lia.not(either)?;
	let claim = lia.or([p_holds, neither])?;
	let one = lia.or([not_p, not_q])?;
	let all = lia.and([claim, one])?;
	let found = model(lia.check(all, &Options::new())?);
	assert_ne!(found.get_bool(p), found.get_bool(q));

	Ok(())
}

/// The bounds `0 <= b_i <= 1` of `n` parameters and `forall y, z. (b_i = 0 =>
/// y_i = z_i for each i) => y_0 + .. + y_{n-2} = z_0 + .. + z_{n-2}`, which holds
/// unless a `b_i` other than the last is 1, with the parameters.
fn selector(lia: &mut Lia, n: usize) -> Result<(Vec<IntVar>, Expr), Error> {
	let bs = ints(lia, "b", n);
	let ys = ints(lia, "y", n);
	let zs = ints(lia, "z", n);
	let mut conjuncts = Vec::new();

	for &b in &bs {
		conjuncts.push(lia.compare(b, Cmp::Ge, 0)?);
		conjuncts.push(lia.compare(b, Cmp::Le, 1)?);
	}

	let agree = izip!(&bs, &ys, &zs)
		.map(|(&b, &y, &z)| {
			let unselected = lia.compare(b, Cmp::Eq, 0)?;
			let same = lia.compare(y, Cmp::Eq, z)?;

			lia.implies(unselected, same)
		})
		.collect::<Result<Vec<Expr>, Error>>()?;

	let agree = lia.and(agree)?;
	let sum = |vars: &[IntVar]| vars[..n - 1].iter().copied().sum::<IntTerm>();

	let equal = lia.compare(sum(&ys), Cmp::Eq, sum(&zs))?;
	let claim = lia.implies(agree, equal)?;
	conjuncts.push(lia.forall(ys.into_iter().chain(zs), claim)?);

	lia.and(conjuncts).map(|block| (bs, block))
}

#[test]
fn two_valued_instances() -> Result<(), Error> {
	// Only the last `b_i` can be 1. Both answers come within this state limit.
	let options = Options::new().max_states(1000);
	let mut lia = Lia::new();
	let (bs, block) = selector(&mut lia, 6)?;
	let selected = bs.iter().copied().sum::<IntTerm>();
	let some = lia.compare(selected, Cmp::Ge, 1)?;
	let claim = lia.and([block, some])?;
	let found = model(lia.check(claim, &options)?);
	let values: Vec<Option<i128>> = bs.iter().map(|&b| found.get_i128(b)).collect();
	assert_eq!(values, [0, 0, 0, 0, 0, 1].map(Some), "{found}");

	let last = lia.compare(bs[5], Cmp::Eq, 0)?;
	let none = lia.and([claim, last])?;
	assert_eq!(lia.check(none, &options)?, Answer::Unsat);

	Ok(())
}

#[test]
fn splits() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let z = lia.int("z");
	let b = lia.bool("b");
	let large = lia.compare(x, Cmp::Ge, 3)?;
	let below = lia.compare(2 * x, Cmp::Le, 1)?;
	let above = lia.compare(3 * x, Cmp::Ge, 2)?;

	let holds = lia.holds(b);
	let zero = lia.compare(z, Cmp::Eq, 0)?;

	for condition in [holds, zero] {
		let not_condition = lia.not(condition)?;
		let first = lia.or([condition, large])?;
		let second = lia.or([not_condition, below])?;
		let third = lia.or([not_condition, above])?;
		let all = lia.and([first, second, third])?;
		let found = model(lia.check(all, &Options::new())?);
		assert!(found.get_i128(x).is_some_and(|value| value >= 3));
	}

	Ok(())
}

#[test]
fn implied_window() -> Result<(), Error> {
	let mut lia = Lia::new();
	let [x, y] = ["x", "y"].map(|name| lia.int(name));
	let even = lia.congruent(x + y, 0, 2)?;
	let x_low = lia.compare(x, Cmp::Le, 0)?;
	let y_low = lia.compare(y, Cmp::Eq, 0)?;
	let low = lia.and([x_low, y_low])?;
	let x_high = lia.compare(x, Cmp::Le, 1)?;
	let y_high = lia.compare(y, Cmp::Eq, 1)?;
	let high = lia.and([x_high, y_high])?;
	let either = lia.or([low, high])?;
	let both = lia.and([even, either])?;
	let some_x = lia.exists([x], both)?;
	let found = model(lia.check(some_x, &Options::new())?);
	assert!(matches!(found.get_i128(y), Some(0 | 1)), "{found}");

	Ok(())
}

#[test]
fn loose_bounds() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let loose = lia.compare(x, Cmp::Le, 5)?;
	let tight = lia.compare(x, Cmp::Le, 3)?;
	let above = lia.compare(x, Cmp::Ge, 4)?;
	let none = lia.and([loose, tight, above])?;
	assert_eq!(lia.check(none, &Options::new())?, Answer::Unsat);

	// Every bound also comes in a looser copy. Sat within this state limit.
	let options = Options::new().max_states(100);
	let y = lia.int("y");
	let mut conjuncts = Vec::new();

	for copy in 0..2 {
		conjuncts.push(lia.compare(x, Cmp::Le, (1_i64 << 40) + copy)?);
		conjuncts.push(lia.compare(y, Cmp::Le, (1_i64 << 40) + copy)?);
		conjuncts.push(lia.compare(x, Cmp::Ge, -(1_i64 << 40) - copy)?);
		conjuncts.push(lia.compare(y, Cmp::Ge, -(1_i64 << 40) - copy)?);
		conjuncts.push(lia.compare(10 * y - x, Cmp::Le, 9 + 7 * copy)?);
	}

	conjuncts.push(lia.compare(10 * y, Cmp::Ge, x)?);
	conjuncts.push(lia.compare(x, Cmp::Ge, 1_i64 << 30)?);
	let all = lia.and(conjuncts)?;
	let found = model(lia.check(all, &options)?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(
		x_value >= 1 << 30 && x_value <= 10 * y_value && 10 * y_value - x_value <= 9,
		"{found}"
	);

	Ok(())
}

#[test]
fn renamed_blocks() -> Result<(), Error> {
	let mut lia = Lia::new();
	let first = every_payable(&mut lia, 8)?;
	let second = every_payable(&mut lia, 8)?;
	let not_second = lia.not(second)?;
	let both = lia.and([first, not_second])?;
	assert_eq!(
		lia.check(both, &Options::new().max_states(1))?,
		Answer::Unsat
	);

	let same = lia.iff(first, second)?;
	let differ = lia.not(same)?;
	assert_eq!(
		lia.check(differ, &Options::new().max_states(1))?,
		Answer::Unsat
	);

	let seven = every_payable(&mut lia, 7)?;
	let not_seven = lia.not(seven)?;
	let apart = lia.and([first, not_seven])?;
	assert!(matches!(lia.check(apart, &Options::new())?, Answer::Sat(_)));

	Ok(())
}

/// `exists s. t = 2s and forall t. t <= s or payable(t)`, so `t` is even and at
/// least 14, with `t` both free and bound.
fn even_large(lia: &mut Lia, t: IntVar) -> Result<Expr, Error> {
	let s = lia.int("s");
	let double = lia.compare(t, Cmp::Eq, 2 * s)?;
	let small = lia.compare(t, Cmp::Le, s)?;
	let payable = payable(lia, t)?;
	let claim = lia.or([small, payable])?;
	let every = lia.forall([t], claim)?;
	let body = lia.and([double, every])?;

	lia.exists([s], body)
}

#[test]
fn renamed_free_variable() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let z = lia.int("z");
	let on_z = even_large(&mut lia, z)?;
	let on_x = even_large(&mut lia, x)?;

	for (z_at, x_at) in [(1, 14), (14, 1)] {
		let z_value = lia.compare(z, Cmp::Eq, z_at)?;
		let x_value = lia.compare(x, Cmp::Eq, x_at)?;
		let left = lia.and([on_z, on_x, z_value, x_value])?;
		let two = lia.compare(x, Cmp::Eq, 2)?;
		let three = lia.compare(x, Cmp::Eq, 3)?;
		let right = lia.and([two, three])?;
		let either = lia.or([left, right])?;
		assert_eq!(lia.check(either, &Options::new())?, Answer::Unsat);
	}

	Ok(())
}

#[test]
fn implied_blocks() -> Result<(), Error> {
	for seven_first in [true, false] {
		let mut lia = Lia::new();

		let [seven, eight] = if seven_first {
			let seven = every_payable(&mut lia, 7)?;
			[seven, every_payable(&mut lia, 8)?]
		} else {
			let eight = every_payable(&mut lia, 8)?;
			[every_payable(&mut lia, 7)?, eight]
		};

		let not_eight = lia.not(eight)?;
		let both = lia.and([seven, not_eight])?;
		assert_eq!(
			lia.check(both, &Options::new().max_states(1))?,
			Answer::Unsat
		);

		let not_seven = lia.not(seven)?;
		let apart = lia.and([eight, not_seven])?;
		assert!(matches!(lia.check(apart, &Options::new())?, Answer::Sat(_)));

		let (n, claim) = coins(&mut lia, 8)?;
		let residue = lia.congruent(n, 5, 299_993)?;

		let [narrow, wide] = if seven_first {
			let narrow = lia.forall([n], claim)?;
			let either = lia.or([claim, residue])?;

			[narrow, lia.forall([n], either)?]
		} else {
			let either = lia.or([claim, residue])?;
			let wide = lia.forall([n], either)?;

			[lia.forall([n], claim)?, wide]
		};

		let both = lia.and([narrow, wide])?;
		assert!(matches!(
			lia.check(both, &Options::new().max_states(10_000))?,
			Answer::Sat(_)
		));
	}

	Ok(())
}

/// `exists x_1 .. x_n. forall f. x_1 > f or .. or x_n > f or (x_1 != f and ..
/// and x_n != f)`, false at the largest `x_i`.
fn above_or_apart(lia: &mut Lia, n: usize) -> Result<Expr, Error> {
	let xs = ints(lia, "x", n);
	let f = lia.int("f");

	let mut parts = xs
		.iter()
		.map(|&x| lia.compare(x, Cmp::Gt, f))
		.collect::<Result<Vec<Expr>, Error>>()?;

	let apart = xs
		.iter()
		.map(|&x| lia.compare(x, Cmp::Ne, f))
		.collect::<Result<Vec<Expr>, Error>>()?;

	parts.push(lia.and(apart)?);
	let claim = lia.or(parts)?;
	let every = lia.forall([f], claim)?;

	lia.exists(xs, every)
}

#[test]
fn interchangeable() -> Result<(), Error> {
	let mut lia = Lia::new();
	let none = above_or_apart(&mut lia, 8)?;
	assert_eq!(
		lia.check(none, &Options::new().max_states(1000))?,
		Answer::Unsat
	);

	let xs = ints(&mut lia, "y", 4);
	let sum = xs.iter().copied().sum::<IntTerm>();

	let mut conjuncts = vec![lia.compare(sum, Cmp::Eq, 10)?];

	for (index, &x) in xs.iter().enumerate() {
		conjuncts.push(lia.compare(x, Cmp::Ge, 1)?);
		for &other in &xs[index + 1..] {
			conjuncts.push(lia.compare(x, Cmp::Ne, other)?);
		}
	}

	let distinct = lia.and(conjuncts)?;
	let found = model(lia.check(distinct, &Options::new())?);
	let mut values: Vec<i128> = xs
		.iter()
		.map(|&x| found.get_i128(x).expect("a free variable"))
		.collect();

	values.sort_unstable();
	assert_eq!(values, [1, 2, 3, 4], "{found}");

	Ok(())
}

#[test]
fn same_shapes() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let x_low = lia.compare(x, Cmp::Ge, 1)?;
	let y_high = lia.compare(y, Cmp::Le, 1)?;
	let x_apart = lia.compare(x, Cmp::Ne, 1)?;
	let y_apart = lia.compare(y, Cmp::Ne, 1)?;
	let all = lia.and([x_low, y_high, x_apart, y_apart])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(x_value >= 2 && y_value <= 0, "{found}");

	let above = lia.compare(x, Cmp::Gt, y)?;
	let below = lia.compare(y, Cmp::Gt, x)?;
	for side in [above, below] {
		assert!(matches!(lia.check(side, &Options::new())?, Answer::Sat(_)));
	}

	Ok(())
}

/// `z <= 0 and x + y = 0 and (x >= 1 or y >= 1) and (x >= 1 or z >= 5)`, so
/// `x >= 1 > y`.
#[test]
fn early_parent() -> Result<(), Error> {
	let mut lia = Lia::new();
	let x = lia.int("x");
	let y = lia.int("y");
	let z = lia.int("z");
	let x_low = lia.compare(x, Cmp::Ge, 1)?;
	let y_low = lia.compare(y, Cmp::Ge, 1)?;
	let z_low = lia.compare(z, Cmp::Ge, 5)?;
	let z_high = lia.compare(z, Cmp::Le, 0)?;
	let opposite = lia.compare(x + y, Cmp::Eq, 0)?;
	let either = lia.or([x_low, y_low])?;
	let other = lia.or([x_low, z_low])?;
	let all = lia.and([z_high, opposite, either, other])?;
	let found = model(lia.check(all, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(x_value >= 1 && y_value == -x_value, "{found}");

	Ok(())
}

/// `x + y = 0 and forall x. x != y or x + y >= 2`, so `y >= 1`, with `x` both
/// free and bound.
#[test]
fn swapped_binders() -> Result<(), Error> {
	let mut lia = Lia::new();
	let y = lia.int("y");
	let x = lia.int("x");
	let opposite = lia.compare(x + y, Cmp::Eq, 0)?;
	let apart = lia.compare(x, Cmp::Ne, y)?;
	let large = lia.compare(x + y, Cmp::Ge, 2)?;
	let either = lia.or([apart, large])?;
	let every = lia.forall([x], either)?;
	let both = lia.and([opposite, every])?;
	let found = model(lia.check(both, &Options::new())?);
	let [x_value, y_value] = [x, y].map(|var| found.get_i128(var).expect("a free variable"));
	assert!(y_value >= 1 && x_value == -y_value, "{found}");

	Ok(())
}

// Random formulas over the free x0, x1, x2 and up to two bound variables, and
// the free Bools p0, p1 and up to two bound ones.

const FREE: usize = 3;
const VARS: usize = 5;
const FREE_BOOLS: usize = 2;
const BOOLS: usize = 4;
/// Bound variables range over -BOUND..=BOUND in the enumerated formulas.
const BOUND: i128 = 3;

/// Which of quantifiers, divisions and Bools random formulas may contain.
#[derive(Clone, Copy)]
struct Kinds {
	quantifiers: bool,
	divisions: bool,
	bools: bool,
}

/// The variables in scope, the integers and the Bools before these counts.
#[derive(Clone, Copy)]
struct Scope {
	ints: usize,
	bools: usize,
}

/// The free variables, which every formula starts with.
const START: Scope = Scope {
	ints: FREE,
	bools: FREE_BOOLS,
};

/// Values of the integer and the Bool variables.
#[derive(Clone, Copy, Debug, Default)]
struct Point {
	ints: [i128; VARS],
	bools: [bool; BOOLS],
}

/// The variables of a solver that a tree reads.
struct Vars {
	ints: Vec<IntVar>,
	bools: Vec<BoolVar>,
}

impl Vars {
	fn new(lia: &mut Lia) -> Vars {
		Vars {
			ints: ints(lia, "x", VARS),
			bools: (0..BOOLS)
				.map(|index| lia.bool(format!("p{index}")))
				.collect(),
		}
	}
}

#[derive(Clone, Debug)]
enum Tree {
	Compare(Vec<i128>, Cmp, i128),
	/// `sum mod divisor` or `sum div divisor`, compared with `constant`.
	Divided {
		coefficients: Vec<i128>,
		divisor: i128,
		remainder: bool,
		cmp: Cmp,
		constant: i128,
	},
	Congruent(Vec<i128>, i128, u128),
	Not(Box<Tree>),
	And(Vec<Tree>),
	Or(Vec<Tree>),
	Implies(Box<Tree>, Box<Tree>),
	Iff(Box<Tree>, Box<Tree>),
	Ite(Box<Tree>, Box<Tree>, Box<Tree>),
	Exists(usize, Box<Tree>),
	Forall(usize, Box<Tree>),
	Bool(usize),
	BoolExists(usize, Box<Tree>),
	BoolForall(usize, Box<Tree>),
}

const CMPS: [Cmp; 6] = [Cmp::Eq, Cmp::Ne, Cmp::Le, Cmp::Lt, Cmp::Ge, Cmp::Gt];
const DIVISORS: [i128; 8] = [-4, -3, -2, -1, 1, 2, 3, 5];

fn random_cmp(rng: &mut StdRng) -> Cmp {
	*CMPS.choose(rng).expect("comparisons")
}

impl Tree {
	/// A random formula over `scope`, a quantifier binding the next variable.
	fn random(rng: &mut StdRng, depth: u32, scope: Scope, kinds: Kinds) -> Tree {
		let count = if depth == 0 {
			2
		} else if kinds.quantifiers && scope.ints < VARS {
			10
		} else {
			8
		};

		// The Bool kinds come last, so formulas without Bools draw as if they did
		// not exist.
		let bool_count = if !kinds.bools {
			0
		} else if depth == 0 || scope.bools == BOOLS {
			1
		} else {
			3
		};

		let kind = rng.random_range(0..count + bool_count);

		if kind >= count {
			if kind == count {
				return Tree::Bool(rng.random_range(0..scope.bools));
			}

			let inner = Scope {
				bools: scope.bools + 1,
				..scope
			};

			let body = Box::new(Tree::random(rng, depth - 1, inner, kinds));

			return if kind == count + 1 {
				Tree::BoolExists(scope.bools, body)
			} else {
				Tree::BoolForall(scope.bools, body)
			};
		}

		let sub = |rng: &mut StdRng| Box::new(Tree::random(rng, depth - 1, scope, kinds));

		match kind {
			0 if kinds.divisions => Tree::Divided {
				coefficients: (0..scope.ints).map(|_| rng.random_range(-3..=3)).collect(),
				divisor: *DIVISORS.choose(rng).expect("divisors"),
				remainder: rng.random_bool(0.5),
				cmp: random_cmp(rng),
				constant: rng.random_range(-4..=4),
			},
			0 => {
				let coefficients = (0..scope.ints).map(|_| rng.random_range(-3..=3)).collect();
				Tree::Compare(coefficients, random_cmp(rng), rng.random_range(-4..=4))
			}
			1 => {
				let coefficients = (0..scope.ints).map(|_| rng.random_range(-3..=3)).collect();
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
				let inner = Scope {
					ints: scope.ints + 1,
					..scope
				};

				let body = Box::new(Tree::random(rng, depth - 1, inner, kinds));

				if kind == 8 {
					Tree::Exists(scope.ints, body)
				} else {
					Tree::Forall(scope.ints, body)
				}
			}
		}
	}

	/// A formula this one implies by its structure, new disjuncts over `scope`.
	fn weakened(&self, rng: &mut StdRng, scope: Scope, kinds: Kinds) -> Tree {
		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				let slack = rng.random_range(0..=2);

				match cmp {
					Cmp::Le | Cmp::Lt => {
						Tree::Compare(coefficients.clone(), *cmp, constant + slack)
					}
					Cmp::Ge | Cmp::Gt => {
						Tree::Compare(coefficients.clone(), *cmp, constant - slack)
					}
					Cmp::Eq if rng.random_bool(0.5) => {
						Tree::Compare(coefficients.clone(), Cmp::Le, constant + slack)
					}
					Cmp::Eq | Cmp::Ne => self.clone(),
				}
			}
			Tree::And(operands) if operands.len() > 1 && rng.random_bool(0.5) => {
				let mut operands = operands.clone();
				operands.remove(rng.random_range(0..operands.len()));

				Tree::And(operands)
			}
			Tree::And(operands) => Tree::And(
				operands
					.iter()
					.map(|operand| operand.weakened(rng, scope, kinds))
					.collect(),
			),
			Tree::Or(operands) => {
				let mut operands: Vec<Tree> = operands
					.iter()
					.map(|operand| operand.weakened(rng, scope, kinds))
					.collect();

				if rng.random_bool(0.5) {
					operands.push(Tree::random(rng, 1, scope, kinds));
				}

				Tree::Or(operands)
			}
			Tree::Exists(var, body) | Tree::Forall(var, body) => {
				let inner = Scope {
					ints: var + 1,
					..scope
				};

				let body = Box::new(body.weakened(rng, inner, kinds));

				if matches!(self, Tree::Exists(..)) {
					Tree::Exists(*var, body)
				} else {
					Tree::Forall(*var, body)
				}
			}
			_ => self.clone(),
		}
	}

	/// Renamed by `rename`, binders too, with merged coefficients added up.
	fn renamed(&self, rename: &impl Fn(usize) -> usize) -> Tree {
		let moved = |coefficients: &[i128]| {
			let mut moved = vec![0; coefficients.len()];

			for (var, &a) in coefficients.iter().enumerate() {
				let target = rename(var);
				if target >= moved.len() {
					moved.resize(target + 1, 0);
				}

				moved[target] += a;
			}

			moved
		};

		let child = |tree: &Tree| Box::new(tree.renamed(rename));
		let operands = |trees: &[Tree]| trees.iter().map(|tree| tree.renamed(rename)).collect();

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				Tree::Compare(moved(coefficients), *cmp, *constant)
			}
			Tree::Divided {
				coefficients,
				divisor,
				remainder,
				cmp,
				constant,
			} => Tree::Divided {
				coefficients: moved(coefficients),
				divisor: *divisor,
				remainder: *remainder,
				cmp: *cmp,
				constant: *constant,
			},
			Tree::Congruent(coefficients, constant, modulus) => {
				Tree::Congruent(moved(coefficients), *constant, *modulus)
			}
			Tree::Exists(var, body) => Tree::Exists(rename(*var), child(body)),
			Tree::Forall(var, body) => Tree::Forall(rename(*var), child(body)),
			Tree::BoolExists(var, body) => Tree::BoolExists(*var, child(body)),
			Tree::BoolForall(var, body) => Tree::BoolForall(*var, child(body)),
			Tree::Not(inner) => Tree::Not(child(inner)),
			Tree::And(trees) => Tree::And(operands(trees)),
			Tree::Or(trees) => Tree::Or(operands(trees)),
			Tree::Implies(lhs, rhs) => Tree::Implies(child(lhs), child(rhs)),
			Tree::Iff(lhs, rhs) => Tree::Iff(child(lhs), child(rhs)),
			Tree::Ite(condition, then, otherwise) => {
				Tree::Ite(child(condition), child(then), child(otherwise))
			}
			Tree::Bool(_) => self.clone(),
		}
	}

	/// The formula, with quantifiers bounded to -BOUND..=BOUND if `bounded`.
	fn build(&self, lia: &mut Lia, vars: &Vars, bounded: bool) -> Result<Expr, Error> {
		let term = |coefficients: &[i128]| {
			coefficients
				.iter()
				.zip(&vars.ints)
				.map(|(&a, &var)| a * var)
				.sum::<IntTerm>()
		};

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				lia.compare(term(coefficients), *cmp, *constant)
			}
			Tree::Divided {
				coefficients,
				divisor,
				remainder,
				cmp,
				constant,
			} => {
				let part = if *remainder {
					lia.rem_euclid(term(coefficients), *divisor)?
				} else {
					lia.div_euclid(term(coefficients), *divisor)?
				};

				lia.compare(part, *cmp, *constant)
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
					let low = lia.compare(vars.ints[*var], Cmp::Ge, -BOUND)?;
					let high = lia.compare(vars.ints[*var], Cmp::Le, BOUND)?;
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
					lia.forall([vars.ints[*var]], body)
				} else {
					lia.exists([vars.ints[*var]], body)
				}
			}
			Tree::Bool(var) => Ok(lia.holds(vars.bools[*var])),
			Tree::BoolExists(var, body) => {
				let body = body.build(lia, vars, bounded)?;
				lia.exists([vars.bools[*var]], body)
			}
			Tree::BoolForall(var, body) => {
				let body = body.build(lia, vars, bounded)?;
				lia.forall([vars.bools[*var]], body)
			}
		}
	}

	/// Whether the formula holds, with the quantifiers bounded to -BOUND..=BOUND.
	fn is_true(&self, values: &Point) -> bool {
		let sum = |coefficients: &[i128]| -> i128 {
			coefficients
				.iter()
				.zip(&values.ints)
				.map(|(a, x)| a * x)
				.sum()
		};

		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				is_related(sum(coefficients), *cmp, *constant)
			}
			Tree::Divided {
				coefficients,
				divisor,
				remainder,
				cmp,
				constant,
			} => {
				let sum = sum(coefficients);

				let part = if *remainder {
					sum.rem_euclid(*divisor)
				} else {
					sum.div_euclid(*divisor)
				};

				is_related(part, *cmp, *constant)
			}
			Tree::Congruent(coefficients, constant, modulus) => {
				let difference = sum(coefficients) - constant;
				match *modulus {
					0 => difference == 0,
					modulus => difference.rem_euclid(i128::try_from(modulus).expect("small")) == 0,
				}
			}
			Tree::Not(inner) => !inner.is_true(values),
			Tree::And(operands) => operands.iter().all(|operand| operand.is_true(values)),
			Tree::Or(operands) => operands.iter().any(|operand| operand.is_true(values)),
			Tree::Implies(lhs, rhs) => !lhs.is_true(values) || rhs.is_true(values),
			Tree::Iff(lhs, rhs) => lhs.is_true(values) == rhs.is_true(values),
			Tree::Ite(condition, then, otherwise) => {
				if condition.is_true(values) {
					then.is_true(values)
				} else {
					otherwise.is_true(values)
				}
			}
			Tree::Exists(var, body) | Tree::Forall(var, body) => {
				let at = |value| {
					let mut values = *values;
					values.ints[*var] = value;

					body.is_true(&values)
				};

				if matches!(self, Tree::Exists(..)) {
					(-BOUND..=BOUND).any(at)
				} else {
					(-BOUND..=BOUND).all(at)
				}
			}
			Tree::Bool(var) => values.bools[*var],
			Tree::BoolExists(var, body) | Tree::BoolForall(var, body) => {
				let at = |value| {
					let mut values = *values;
					values.bools[*var] = value;

					body.is_true(&values)
				};

				if matches!(self, Tree::BoolExists(..)) {
					[false, true].into_iter().any(at)
				} else {
					[false, true].into_iter().all(at)
				}
			}
		}
	}
}

/// The formula in SMT-LIB, the variables named `x0` and up.
impl fmt::Display for Tree {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Tree::Compare(coefficients, cmp, constant) => {
				write!(f, "{}", Compare(&Sum(coefficients), *cmp, *constant))
			}
			Tree::Divided {
				coefficients,
				divisor,
				remainder,
				cmp,
				constant,
			} => {
				let op = if *remainder { "mod" } else { "div" };
				let part = format!("({op} {} {})", Sum(coefficients), Numeral(*divisor));

				write!(f, "{}", Compare(&part, *cmp, *constant))
			}
			Tree::Congruent(coefficients, constant, modulus) => {
				let difference = format!("(- {} {})", Sum(coefficients), Numeral(*constant));
				match modulus {
					0 => write!(f, "(= {difference} 0)"),
					modulus => write!(f, "(= (mod {difference} {modulus}) 0)"),
				}
			}
			Tree::Not(inner) => write!(f, "(not {inner})"),
			Tree::And(operands) | Tree::Or(operands) => {
				let op = if matches!(self, Tree::And(_)) {
					"and"
				} else {
					"or"
				};

				write!(f, "({op} {})", operands.iter().format(" "))
			}
			Tree::Implies(lhs, rhs) => write!(f, "(=> {lhs} {rhs})"),
			Tree::Iff(lhs, rhs) => write!(f, "(= {lhs} {rhs})"),
			Tree::Ite(condition, then, otherwise) => {
				write!(f, "(ite {condition} {then} {otherwise})")
			}
			Tree::Exists(var, body) => write!(f, "(exists ((x{var} Int)) {body})"),
			Tree::Forall(var, body) => write!(f, "(forall ((x{var} Int)) {body})"),
			Tree::Bool(var) => write!(f, "p{var}"),
			Tree::BoolExists(var, body) => write!(f, "(exists ((p{var} Bool)) {body})"),
			Tree::BoolForall(var, body) => write!(f, "(forall ((p{var} Bool)) {body})"),
		}
	}
}

/// `(+ 0 a_0*x0 ...)` in SMT-LIB.
struct Sum<'a>(&'a [i128]);

impl fmt::Display for Sum<'_> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		let products = self
			.0
			.iter()
			.enumerate()
			.format_with(" ", |(index, &a), write| {
				write(&format_args!("(* {} x{index})", Numeral(a)))
			});

		write!(f, "(+ 0 {products})")
	}
}

/// `lhs cmp constant` in SMT-LIB.
struct Compare<'a, T>(&'a T, Cmp, i128);

impl<T: fmt::Display> fmt::Display for Compare<'_, T> {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		let Compare(lhs, cmp, constant) = self;
		let constant = Numeral(*constant);

		let op = match cmp {
			Cmp::Eq | Cmp::Ne => "=",
			Cmp::Le => "<=",
			Cmp::Lt => "<",
			Cmp::Ge => ">=",
			Cmp::Gt => ">",
		};

		if *cmp == Cmp::Ne {
			write!(f, "(not ({op} {lhs} {constant}))")
		} else {
			write!(f, "({op} {lhs} {constant})")
		}
	}
}

/// An integer in SMT-LIB, which has no negative literals.
struct Numeral(i128);

impl fmt::Display for Numeral {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		if self.0 < 0 {
			write!(f, "(- {})", self.0.unsigned_abs())
		} else {
			write!(f, "{}", self.0)
		}
	}
}

fn is_related(lhs: i128, cmp: Cmp, rhs: i128) -> bool {
	match cmp {
		Cmp::Eq => lhs == rhs,
		Cmp::Ne => lhs != rhs,
		Cmp::Le => lhs <= rhs,
		Cmp::Lt => lhs < rhs,
		Cmp::Ge => lhs >= rhs,
		Cmp::Gt => lhs > rhs,
	}
}

/// The free values of `model`, 0 and false for those it leaves out.
fn free_values(model: &Assignment, vars: &Vars) -> Point {
	let mut point = Point::default();

	point
		.ints
		.iter_mut()
		.zip(&vars.ints[..FREE])
		.for_each(|(value, &var)| *value = int(model, var));

	point
		.bools
		.iter_mut()
		.zip(&vars.bools[..FREE_BOOLS])
		.for_each(|(value, &var)| *value = model.get_bool(var).unwrap_or(false));

	point
}

/// Every assignment of the free variables, the integers in -BOUND..=BOUND.
fn grid() -> impl Iterator<Item = Point> {
	let range = -BOUND..=BOUND;

	iproduct!(
		range.clone(),
		range.clone(),
		range,
		[false, true],
		[false, true]
	)
	.map(|(a, b, c, p0, p1)| Point {
		ints: [a, b, c, 0, 0],
		bools: [p0, p1, false, false],
	})
}

/// Checks the answer for `tree` and four pinned grid points against enumeration.
fn agrees(rng: &mut StdRng, tree: &Tree) -> Result<(), Error> {
	let mut lia = Lia::new();
	let vars = Vars::new(&mut lia);
	let expr = tree.build(&mut lia, &vars, true)?;

	match lia.check(expr, &Options::new())? {
		Answer::Sat(model) => assert!(
			tree.is_true(&free_values(&model, &vars)),
			"{tree:?} {model}"
		),
		Answer::Unsat => assert!(grid().all(|values| !tree.is_true(&values)), "{tree:?}"),
		other => panic!("{other} for {tree:?}"),
	}

	for _ in 0..4 {
		let mut point = Point::default();
		point.ints[..FREE].fill_with(|| rng.random_range(-BOUND..=BOUND));
		point.bools[..FREE_BOOLS].fill_with(|| rng.random_bool(0.5));

		let mut pins = vars
			.ints
			.iter()
			.zip(&point.ints[..FREE])
			.map(|(&var, &value)| lia.compare(var, Cmp::Eq, value))
			.collect::<Result<Vec<Expr>, Error>>()?;

		for (&var, &value) in vars.bools.iter().zip(&point.bools[..FREE_BOOLS]) {
			let holds = lia.holds(var);
			let pin = if value { holds } else { lia.not(holds)? };
			pins.push(pin);
		}

		let pinned = lia.and(pins.into_iter().chain([expr]))?;
		let holds = matches!(lia.check(pinned, &Options::new())?, Answer::Sat(_));
		assert_eq!(holds, tree.is_true(&point), "{tree:?} at {point:?}");
	}

	Ok(())
}

/// Checks `count` formulas of `random` against enumeration.
fn against_enumeration(
	seed: u64,
	count: usize,
	mut random: impl FnMut(&mut StdRng) -> Tree,
) -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(seed);
	for _ in 0..count {
		let tree = random(&mut rng);
		agrees(&mut rng, &tree)?;
	}

	Ok(())
}

#[test]
fn random_quantifier_free() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};

	against_enumeration(1, 60, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_bounded_quantifiers() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: false,
	};

	against_enumeration(2, 40, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_divisions() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: false,
		divisions: true,
		bools: false,
	};

	against_enumeration(4, 60, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_bounded_divisions() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: true,
		bools: false,
	};

	against_enumeration(5, 40, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_bools() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: true,
	};

	against_enumeration(7, 80, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_bounded_bools() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: true,
	};

	against_enumeration(8, 60, |rng| Tree::random(rng, 3, START, kinds))
}

#[test]
fn random_implied_conjuncts() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: true,
	};
	let mut rng = StdRng::seed_from_u64(6);

	for _ in 0..30 {
		let strong = Tree::random(&mut rng, 3, START, kinds);
		let weak = strong.weakened(&mut rng, START, kinds);
		agrees(&mut rng, &Tree::And(vec![strong.clone(), weak.clone()]))?;
		agrees(&mut rng, &Tree::And(vec![weak.clone(), strong.clone()]))?;
		agrees(
			&mut rng,
			&Tree::And(vec![strong, Tree::Not(Box::new(weak))]),
		)?;
	}

	Ok(())
}

/// Random blocks `Q x3. (x0 R c and phi and Q x0. (a*x0 <= x3 <= b*x0 and psi))`
/// that read x0 both free and bound, against their copy over x1 and x4.
#[test]
fn random_shadowing_blocks() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: false,
		divisions: true,
		bools: true,
	};
	let scope = Scope {
		ints: FREE + 1,
		bools: FREE_BOOLS,
	};
	let without_x1 = |var| if var == 1 { 2 } else { var };
	let copied = |var| match var {
		0 => 1,
		3 => 4,
		var => var,
	};
	let quantified = |universal, var, body| {
		if universal {
			Tree::Forall(var, Box::new(body))
		} else {
			Tree::Exists(var, Box::new(body))
		}
	};

	let mut rng = StdRng::seed_from_u64(11);

	for _ in 0..100 {
		let a = rng.random_range(2..=3);
		let b = a + rng.random_range(0..=2);
		let low = Tree::Compare(vec![a, 0, 0, -1], Cmp::Le, 0);
		let high = Tree::Compare(vec![-b, 0, 0, 1], Cmp::Le, 0);
		let rest = Tree::random(&mut rng, 1, scope, kinds).renamed(&without_x1);
		let inner = quantified(rng.random_bool(0.5), 0, Tree::And(vec![low, high, rest]));

		let pin = Tree::Compare(vec![1], random_cmp(&mut rng), rng.random_range(-2..=2));
		let other = Tree::random(&mut rng, 1, scope, kinds).renamed(&without_x1);
		let free = Tree::And(vec![pin, other]);
		let block = quantified(rng.random_bool(0.5), FREE, Tree::And(vec![free, inner]));
		let copy = block.renamed(&copied);

		let pair = match rng.random_range(0..3) {
			0 => Tree::Iff(Box::new(block), Box::new(copy)),
			1 => Tree::Not(Box::new(Tree::Iff(Box::new(block), Box::new(copy)))),
			_ => Tree::And(vec![block, copy]),
		};

		agrees(&mut rng, &pair)?;
	}

	Ok(())
}

/// Random formulas shaped like a synthesis problem, a constraint on the free
/// Bools and universal blocks that read no free Int.
#[test]
fn random_bool_games() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: true,
	};
	let free = Scope {
		ints: 0,
		bools: FREE_BOOLS,
	};

	let mut rng = StdRng::seed_from_u64(10);

	for _ in 0..80 {
		let constraint = Tree::random(&mut rng, 2, free, kinds);
		let blocks = game(&mut rng, 3, kinds);
		agrees(&mut rng, &Tree::And(vec![constraint, blocks]))?;
	}

	Ok(())
}

/// Universal blocks reading no free Int, joined `depth` deep with Bool literals.
fn game(rng: &mut StdRng, depth: usize, kinds: Kinds) -> Tree {
	if depth == 0 {
		let bound = Scope {
			ints: 1,
			bools: FREE_BOOLS + 1,
		};
		let body = Tree::random(rng, 3, bound, kinds);

		return Tree::Forall(0, Box::new(Tree::BoolForall(FREE_BOOLS, Box::new(body))));
	}

	let var = Tree::Bool(rng.random_range(0..FREE_BOOLS));

	let literal = if rng.random_bool(0.5) {
		Tree::Not(Box::new(var))
	} else {
		var
	};

	let inner = game(rng, depth - 1, kinds);

	match rng.random_range(0..5) {
		0 => Tree::Not(Box::new(inner)),
		1 => Tree::And(vec![literal, inner]),
		2 => Tree::Or(vec![literal, inner]),
		3 => Tree::And(vec![inner, game(rng, depth - 1, kinds)]),
		_ => Tree::Or(vec![inner, game(rng, depth - 1, kinds)]),
	}
}

/// A random formula over the Bools and the connectives only.
fn propositional(rng: &mut StdRng, depth: usize) -> Tree {
	if depth == 0 || rng.random_bool(0.2) {
		return Tree::Bool(rng.random_range(0..BOOLS));
	}

	let kind = rng.random_range(0..5);
	let mut operand = || Box::new(propositional(rng, depth - 1));

	match kind {
		0 => Tree::Not(operand()),
		1 => Tree::And(vec![*operand(), *operand()]),
		2 => Tree::Or(vec![*operand(), *operand()]),
		3 => Tree::Iff(operand(), operand()),
		_ => Tree::Ite(operand(), operand(), operand()),
	}
}

/// Random formulas over all the Bools and no Int, against their truth tables.
#[test]
fn random_propositional() -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(11);

	for _ in 0..300 {
		let count = rng.random_range(1..=3);
		let tree = Tree::And((0..count).map(|_| propositional(&mut rng, 3)).collect());

		let mut lia = Lia::new();
		let vars = Vars::new(&mut lia);
		let expr = tree.build(&mut lia, &vars, true)?;

		match lia.check(expr, &Options::new())? {
			Answer::Sat(model) => {
				let point = Point {
					bools: std::array::from_fn(|index| {
						model.get_bool(vars.bools[index]).unwrap_or(false)
					}),
					..Point::default()
				};

				assert!(tree.is_true(&point), "{tree:?} {model}");
			}
			Answer::Unsat => {
				let mut points = (0..1 << BOOLS).map(|bits| Point {
					bools: std::array::from_fn(|index| bits >> index & 1 == 1),
					..Point::default()
				});

				assert!(points.all(|point| !tree.is_true(&point)), "{tree:?}");
			}
			other => panic!("{other} for {tree:?}"),
		}
	}

	Ok(())
}

/// Coefficients in -2..=2 of the free variables.
fn free_coefficients(rng: &mut StdRng) -> Vec<i128> {
	(0..FREE).map(|_| rng.random_range(-2..=2)).collect()
}

/// A block over x3 on 2 or 3 parts, each a comparison of x3 and a formula.
fn limit_block(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: false,
	};
	let inner = Scope {
		ints: FREE + 1,
		..START
	};

	let conjunction = rng.random_bool(0.5);
	let parts = (0..rng.random_range(2..=3))
		.map(|_| {
			let mut coefficients = free_coefficients(rng);
			coefficients.push(*[-3, -1, 1, 3].choose(rng).expect("coefficients"));

			let comparison = Tree::Compare(coefficients, random_cmp(rng), rng.random_range(-4..=4));
			let scope = if rng.random_bool(0.7) { START } else { inner };
			let part = vec![comparison, Tree::random(rng, 1, scope, kinds)];

			if conjunction {
				Tree::Or(part)
			} else {
				Tree::And(part)
			}
		})
		.collect();

	let body = Box::new(if conjunction {
		Tree::And(parts)
	} else {
		Tree::Or(parts)
	});

	if rng.random_bool(0.5) {
		Tree::Exists(FREE, body)
	} else {
		Tree::Forall(FREE, body)
	}
}

#[test]
fn random_limit_blocks() -> Result<(), Error> {
	against_enumeration(12, 40, limit_block)
}

/// Random blocks on comparisons of their variable against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_limit_blocks_against_z3() -> Result<(), Error> {
	against_z3(13, limit_block)
}

/// A universal or negated existential block over x3 on 2 to 4 comparisons of x3.
fn point_block(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};

	let mut parts: Vec<Tree> = (0..rng.random_range(2..=4))
		.map(|_| {
			let mut coefficients = free_coefficients(rng);
			coefficients.push(*[-3, -2, -1, 1, 2, 3].choose(rng).expect("coefficients"));

			Tree::Compare(coefficients, random_cmp(rng), rng.random_range(-4..=4))
		})
		.collect();

	parts.push(Tree::random(rng, 1, START, kinds));

	let body = if rng.random_bool(0.5) {
		Tree::And(parts)
	} else {
		let rest = parts.split_off(rng.random_range(1..parts.len()));
		Tree::Or(vec![Tree::And(parts), Tree::And(rest)])
	};

	if rng.random_bool(0.5) {
		Tree::Forall(FREE, Box::new(body))
	} else {
		Tree::Not(Box::new(Tree::Exists(FREE, Box::new(body))))
	}
}

#[test]
fn random_point_blocks() -> Result<(), Error> {
	against_enumeration(16, 40, point_block)
}

/// Random universal or negated existential blocks against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_point_blocks_against_z3() -> Result<(), Error> {
	against_z3(17, point_block)
}

/// A block over x3 whose 2 to 4 operands share 1 or 2 comparisons.
fn factor_block(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};

	let compare = |rng: &mut StdRng, bound: i128| {
		let mut coefficients = free_coefficients(rng);
		coefficients.push(bound);

		Tree::Compare(coefficients, random_cmp(rng), rng.random_range(-4..=4))
	};

	let bound = |rng: &mut StdRng| *[-2, -1, 1, 2].choose(rng).expect("coefficients");

	let shared: Vec<Tree> = (0..rng.random_range(1..=2))
		.map(|_| {
			let coefficient = if rng.random_bool(1.0 / 3.0) {
				bound(rng)
			} else {
				0
			};

			compare(rng, coefficient)
		})
		.collect();

	let operands: Vec<Vec<Tree>> = (0..rng.random_range(2..=4))
		.map(|_| {
			let mut parts = shared.clone();
			parts.push(compare(rng, 0));
			let coefficient = bound(rng);
			parts.push(compare(rng, coefficient));

			parts
		})
		.collect();

	let block = if rng.random_bool(0.5) {
		let body = Tree::Or(operands.into_iter().map(Tree::And).collect());
		Tree::Forall(FREE, Box::new(body))
	} else {
		let body = Tree::And(operands.into_iter().map(Tree::Or).collect());
		Tree::Exists(FREE, Box::new(body))
	};

	let block = if rng.random_bool(0.5) {
		Tree::Not(Box::new(block))
	} else {
		block
	};

	Tree::And(vec![Tree::random(rng, 1, START, kinds), block])
}

/// Random blocks with disjuncts shared by all their conjuncts against z3 on
/// `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_factor_blocks_against_z3() -> Result<(), Error> {
	against_z3(25, factor_block)
}

/// A random formula and a disjunction of 2 or 3 blocks over x3.
fn disjunction_query(rng: &mut StdRng) -> Tree {
	let free = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};
	let quantified = Kinds {
		quantifiers: true,
		..free
	};

	let inner = Scope {
		ints: FREE + 1,
		..START
	};

	let blocks = (0..rng.random_range(2..=3))
		.map(|_| {
			let body = Box::new(Tree::random(rng, 2, inner, quantified));

			if rng.random_bool(0.5) {
				Tree::Exists(FREE, body)
			} else {
				Tree::Forall(FREE, body)
			}
		})
		.collect();

	Tree::And(vec![Tree::random(rng, 2, START, free), Tree::Or(blocks)])
}

#[test]
fn random_disjunction_queries() -> Result<(), Error> {
	against_enumeration(18, 40, disjunction_query)
}

/// Random formulas with a disjunction of blocks against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_disjunction_queries_against_z3() -> Result<(), Error> {
	against_z3(19, disjunction_query)
}

/// Comparisons of 2 or 3 variables and terms between bounds, maybe in a block.
fn lp_block(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};

	let quantified = rng.random_bool(0.5);
	let scope = Scope {
		ints: if quantified { FREE + 1 } else { FREE },
		..START
	};

	let term = |rng: &mut StdRng| {
		let mut coefficients = vec![0; scope.ints];
		let count = rng.random_range(2..=3);

		for var in sample(rng, scope.ints, count) {
			coefficients[var] = *[-5, -3, -2, -1, 1, 2, 3, 5]
				.choose(rng)
				.expect("coefficients");
		}

		coefficients
	};

	let mut conjuncts: Vec<Tree> = (0..rng.random_range(2..=5))
		.map(|_| {
			let cmp = *[Cmp::Le, Cmp::Ge, Cmp::Eq, Cmp::Ne]
				.choose(rng)
				.expect("comparisons");

			Tree::Compare(term(rng), cmp, rng.random_range(-12..=12))
		})
		.collect();

	for _ in 0..rng.random_range(1..=3) {
		conjuncts.push(Tree::random(rng, 2, scope, kinds));
	}

	if rng.random_bool(0.5) {
		for _ in 0..rng.random_range(1..=3) {
			let coefficients = term(rng);
			let low = rng.random_range(-15..=10);
			let high = low + rng.random_range(0..=12);
			conjuncts.push(Tree::Compare(coefficients.clone(), Cmp::Ge, low));
			conjuncts.push(Tree::Compare(coefficients.clone(), Cmp::Le, high));

			let end = *[low - 1, low, high, high + 1].choose(rng).expect("ends");
			let near = Box::new(Tree::Compare(coefficients, random_cmp(rng), end));
			let other = Box::new(Tree::random(rng, 1, scope, kinds));
			conjuncts.push(Tree::Iff(near, other));
		}
	}

	let body = Tree::And(conjuncts);

	if !quantified {
		body
	} else if rng.random_bool(0.5) {
		Tree::Exists(FREE, Box::new(body))
	} else {
		Tree::Not(Box::new(Tree::Exists(FREE, Box::new(body))))
	}
}

#[test]
fn random_lp_blocks() -> Result<(), Error> {
	against_enumeration(20, 100, lp_block)
}

/// Random conjunctions of comparisons, some inside iffs, against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_lp_blocks_against_z3() -> Result<(), Error> {
	against_z3(21, lp_block)
}

/// A comparison with coefficients near 1000 or 0, heavy once two are nonzero.
fn heavy(rng: &mut StdRng, ints: usize) -> Tree {
	let coefficients: Vec<i128> = (0..ints)
		.map(|_| {
			let sign = if rng.random_bool(0.5) { 1 } else { -1 };

			if rng.random_bool(0.7) {
				sign * rng.random_range(990..=1010)
			} else {
				0
			}
		})
		.collect();

	let sum: i128 = coefficients
		.iter()
		.map(|a| a * rng.random_range(-BOUND..=BOUND))
		.sum();

	Tree::Compare(
		coefficients,
		random_cmp(rng),
		sum + rng.random_range(-1..=1),
	)
}

/// The light bound `x_index cmp constant`.
fn bound(index: usize, cmp: Cmp, constant: i128) -> Tree {
	let mut coefficients = vec![0; index + 1];
	coefficients[index] = 1;

	Tree::Compare(coefficients, cmp, constant)
}

/// Free variables within the grid and two heavy comparisons, maybe in a block.
fn heavy_formula(rng: &mut StdRng) -> Tree {
	let mut conjuncts = Vec::new();

	for index in 0..FREE {
		conjuncts.push(bound(index, Cmp::Ge, rng.random_range(-BOUND..=0)));
		conjuncts.push(bound(index, Cmp::Le, rng.random_range(0..=BOUND)));
	}

	let universal = rng.random_bool(0.5);
	let block = |var, body| {
		if universal {
			Tree::Forall(var, Box::new(body))
		} else {
			Tree::Exists(var, Box::new(body))
		}
	};

	let formula = match rng.random_range(0..4) {
		0 => Tree::And(vec![heavy(rng, FREE), heavy(rng, FREE)]),
		1 => {
			let var = rng.random_range(0..FREE);

			let cmp = if rng.random_bool(0.5) {
				Cmp::Le
			} else {
				Cmp::Ge
			};

			let condition = bound(var, cmp, rng.random_range(-BOUND..=BOUND));
			let then = heavy(rng, FREE);
			let otherwise = heavy(rng, FREE);

			Tree::Ite(Box::new(condition), Box::new(then), Box::new(otherwise))
		}
		2 => {
			let parts = vec![heavy(rng, FREE + 1), heavy(rng, FREE + 1)];

			let body = if rng.random_bool(0.5) {
				Tree::And(parts)
			} else {
				Tree::Or(parts)
			};

			block(FREE, body)
		}
		_ => {
			let var = rng.random_range(0..FREE);
			let parts = vec![heavy(rng, FREE), heavy(rng, FREE)];

			block(var, Tree::Or(parts))
		}
	};

	conjuncts.push(formula);

	Tree::And(conjuncts)
}

#[test]
fn random_windows() -> Result<(), Error> {
	against_enumeration(14, 60, heavy_formula)
}

/// Random heavy comparisons with light bounds against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_windows_against_z3() -> Result<(), Error> {
	against_z3(15, heavy_formula)
}

/// A block over x3 with a bound and parts that mostly get truer one way, where
/// enumeration adds the bounds -BOUND and BOUND.
fn series_block(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: false,
		divisions: false,
		bools: false,
	};

	let mut bound = free_coefficients(rng);
	bound.push(1);

	let cmp = if rng.random_bool(0.5) {
		Cmp::Le
	} else {
		Cmp::Ge
	};

	let up = rng.random_bool(0.5);
	let mut conjuncts = vec![Tree::Compare(bound, cmp, rng.random_range(-3..=3))];

	for _ in 0..rng.random_range(1..=3) {
		let a = *[-3, -2, -1, 1, 2, 3].choose(rng).expect("coefficients");
		let mut coefficients = free_coefficients(rng);
		coefficients.push(a);

		// `a*x3 >= c` with `a > 0` gets truer as x3 rises.
		let truer = if (a > 0) == up {
			[Cmp::Ge, Cmp::Gt]
		} else {
			[Cmp::Le, Cmp::Lt]
		};

		let cmp = if rng.random_bool(0.8) {
			*truer.choose(rng).expect("comparisons")
		} else {
			random_cmp(rng)
		};

		let comparison = Tree::Compare(coefficients, cmp, rng.random_range(-4..=4));
		let other = Box::new(Tree::random(rng, 1, START, kinds));

		conjuncts.push(match rng.random_range(0..5) {
			0 => comparison,
			1 => Tree::Not(Box::new(Tree::And(vec![
				Tree::Not(Box::new(comparison)),
				*other,
			]))),
			2 => Tree::Or(vec![comparison, *other]),
			3 => Tree::Iff(Box::new(comparison), other),
			_ => Tree::Ite(
				Box::new(comparison),
				other,
				Box::new(Tree::random(rng, 1, START, kinds)),
			),
		});
	}

	let body = Tree::And(conjuncts);

	if rng.random_bool(0.5) {
		Tree::Exists(FREE, Box::new(body))
	} else {
		Tree::Forall(FREE, Box::new(Tree::Not(Box::new(body))))
	}
}

#[test]
fn random_series_blocks() -> Result<(), Error> {
	against_enumeration(22, 60, series_block)
}

/// Random blocks with a bound on their variable and parts that mostly get truer
/// one way against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_series_blocks_against_z3() -> Result<(), Error> {
	against_z3(23, series_block)
}

/// A random formula joined with its copies under permutations of the free Ints.
fn symmetric(rng: &mut StdRng) -> Tree {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: true,
	};
	let tree = Tree::random(rng, 2, START, kinds);

	let permutations: &[[usize; FREE]] = if rng.random_bool(0.5) {
		&[[0, 1, 2], [1, 0, 2]]
	} else {
		&[
			[0, 1, 2],
			[1, 0, 2],
			[0, 2, 1],
			[2, 1, 0],
			[1, 2, 0],
			[2, 0, 1],
		]
	};

	let copies = permutations
		.iter()
		.map(|permutation| tree.renamed(&|var| permutation.get(var).copied().unwrap_or(var)))
		.collect();

	if rng.random_bool(0.5) {
		Tree::And(copies)
	} else {
		Tree::Or(copies)
	}
}

#[test]
fn random_symmetric() -> Result<(), Error> {
	against_enumeration(24, 60, symmetric)
}

/// Random formulas whose free Ints are interchangeable against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_symmetric_against_z3() -> Result<(), Error> {
	against_z3(25, symmetric)
}

/// Random formulas with Bool variables and unbounded quantifiers against z3 on
/// `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_bools_against_z3() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: true,
	};

	against_z3(9, |rng| Tree::random(rng, 3, START, kinds))
}

/// Random formulas with unbounded quantifiers against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_against_z3() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: false,
		bools: false,
	};

	against_z3(3, |rng| Tree::random(rng, 3, START, kinds))
}

/// Random formulas with divisions and unbounded quantifiers against z3 on `PATH`.
#[test]
#[ignore = "needs z3 on PATH"]
fn random_divisions_against_z3() -> Result<(), Error> {
	let kinds = Kinds {
		quantifiers: true,
		divisions: true,
		bools: false,
	};

	against_z3(6, |rng| Tree::random(rng, 3, START, kinds))
}

/// Checks 200 formulas of `random` against z3.
fn against_z3(seed: u64, mut random: impl FnMut(&mut StdRng) -> Tree) -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(seed);

	for _ in 0..200 {
		let tree = random(&mut rng);

		let mut lia = Lia::new();
		let vars = Vars::new(&mut lia);
		let expr = tree.build(&mut lia, &vars, false)?;
		let ours = lia.check(expr, &Options::new())?;

		let declarations = (0..FREE)
			.map(|index| format!("(declare-const x{index} Int)"))
			.chain((0..FREE_BOOLS).map(|index| format!("(declare-const p{index} Bool)")))
			.join(" ");

		let script = format!("{declarations}(assert {tree})(check-sat)");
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
		let stdout = String::from_utf8_lossy(&output.stdout);

		match stdout.trim() {
			"unknown" | "timeout" => {}
			theirs @ ("sat" | "unsat") => assert_eq!(ours.to_string(), theirs, "{script}"),
			other => panic!("z3 answered {other} to {script}"),
		}
	}

	Ok(())
}
