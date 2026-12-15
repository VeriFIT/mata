# mata-logic

Decision procedures for logics whose models are encoded as words, on top of [`mata-lazy`](../mata-lazy), the lazy emptiness checker of [Mata](https://github.com/VeriFIT/mata).

A `Logic` builds formulas out of atoms, which are automata over the bits `ZERO` and `ONE`, one tape per variable, with `and`, `or`, `not`, `implies`, `iff`, `exists` and `forall`, and decides them. `model` returns a satisfying assignment and `counterexample` a falsifying one. The atoms and the `Padding` choose the logic:

- The padding `Zero` gives natural numbers or finite sets of positions, least significant bit first, padded with zeros (WS1S).
- The padding `Sign` gives integers in two's complement, least significant bit first, padded by repeating the sign (Presburger arithmetic, LIA, the module `lia`).

An atom must accept exactly the encodings of the assignments that satisfy it, with every padding; the connectives keep that invariant.

## WS1S

The module `ws1s` parses and decides formulas of WS1S, the weak monadic second-order logic of one successor, in a subset of MONA's syntax:

```rust
use mata_logic::Options;
use mata_logic::ws1s::Ws1s;

fn main() -> Result<(), mata_logic::Error> {
	let mut ws1s = Ws1s::new();
	let phi = ws1s.parse("(x = y + 1 & y = z + 1) => x = z + 2")?;
	assert!(ws1s.valid(&phi, &Options::new())?);
	let psi = ws1s.parse("x in X & 3 < x & all1 y: y in X => y <= x")?;
	let model = ws1s.model(&psi, &Options::new())?.expect("satisfiable");
	println!("{model}"); // for example `x = 4, X = {4}`
	Ok(())
}
```

- **Variables.** A name that starts with a lowercase letter is first-order (a position, a natural number), one that starts with an uppercase letter is second-order (a finite set of positions). Quantifiers range over all of them, so `all1 x: ex1 y: x < y` is valid.
- **Syntax.** `ex1`, `all1`, `ex2`, `all2` (with lists `ex1 x, y:`), `~`, `&`, `|`, `=>`, `<=>` (from the tightest to the loosest), parentheses, `true`, `false`; atoms `t = u`, `t < u`, `t <= u` over positions `x`, `3` and `x + 3`, `t in X`, `X sub Y`, `X = Y`, and `empty`. A quantifier reaches as far right as possible. Free names are shared by all formulas of one `Ws1s`. The parser does not recurse, and the nesting depth is limited to 1000.
- **Encoding.** One tape per variable, bit `i` telling whether position `i` is in the set, padded with zero columns (the padding `Zero`). A position is a singleton set. The atoms accept only singletons on their first-order tapes, and the first-order quantifiers and the queries conjoin `sing(x)` for their variables.
- **Answers.** `valid` and `satisfiable`; `model` and `counterexample` decode the witness into an assignment such as `x = 3, X = {1, 4}`.

## LIA

The module `lia` builds and decides formulas of linear integer arithmetic (Presburger arithmetic):

```rust
use mata_logic::Options;
use mata_logic::lia::{Answer, Cmp, Lia};

fn main() -> Result<(), mata_logic::Error> {
	let mut lia = Lia::new();
	let [n, a, b] = ["n", "a", "b"].map(|name| lia.int(name));
	// forall n. n >= 8 => exists a, b >= 0. 3a + 5b = n
	let paid = lia.compare(3 * a + 5 * b, Cmp::Eq, n)?;
	let a_natural = lia.compare(a, Cmp::Ge, 0)?;
	let b_natural = lia.compare(b, Cmp::Ge, 0)?;
	let body = lia.and([paid, a_natural, b_natural])?;
	let payable = lia.exists([a, b], body)?;
	let large = lia.compare(n, Cmp::Ge, 8)?;
	let claim = lia.implies(large, payable)?;
	let every = lia.forall([n], claim)?;
	assert_eq!(lia.counterexample(every, &Options::new())?, Answer::Unsat);
	Ok(())
}
```

- **Terms.** `IntTerm` is linear over `IntVar`s with `+`, `-` and `*` by a constant and exact coefficients; a term past 128 bits is a `NumberTooLarge` error in an atom or a division, as is an atom or a division whose numbers reach 2^126. `rem_euclid` and `div_euclid` by a constant are the `mod` and `div` of SMT-LIB.
- **Formulas.** Atoms `compare` (`=`, `!=`, `<=`, `<`, `>=`, `>`), `congruent`, and `holds` of a `BoolVar` (from `bool`); `constant`; connectives `not`, `and`, `or`, `implies`, `iff`, `ite`; `exists` and `forall` over `IntVar`s and `BoolVar`s together (as `Variable`s). Integers range over all integers. The nesting depth is at most 1000, where `iff`, `ite` and a quantifier count two levels and a chain of `and` or `or` counts as a balanced tree.
- **Answers.** `check` gives `Sat` with a model, `Unsat`, or `Unknown` (a limit of the options, or an atom over more than 16 variables), and `counterexample` checks the negation. A model holds the free variables and those of the existentials at the top, read by `get` (integers, as `BigInt`s of num-bigint, which `lia` re-exports), `get_i128` (integers that fit an `i128`) and `get_bool` (Booleans). A model may need integers of any size, even where every number of the formula is small.

## Limits

- `exists` (and so `forall`) decides a formula without free variables right away; otherwise it stays lazy, closing the projection under padding with `pad_closure` of the engine's `Formula`.
- A complement reads all 2^k columns of its k tapes at each step.

## License

MIT, like Mata.
