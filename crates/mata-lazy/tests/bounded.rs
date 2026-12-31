//! Length-bounded and fewest-steps searches and prefix closures, against an eager evaluator of random formulas
//! over {a, b}.

use std::collections::VecDeque;

use mata_lazy::{Automaton, Error, Formula, Options, Symbol, Term};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

const LETTERS: [u8; 2] = *b"ab";

/// An NFA over {a, b}, with letters as indices into [`LETTERS`].
#[derive(Clone, Debug)]
struct Nfa {
	initial: Vec<usize>,
	finals: Vec<bool>,
	/// The targets of every state, per letter.
	moves: Vec<[Vec<usize>; 2]>,
}

impl Automaton for Nfa {
	type State = usize;

	fn arity(&self) -> usize {
		1
	}

	fn initial_states(&self) -> impl IntoIterator<Item = usize> {
		self.initial.clone()
	}

	fn is_final(&self, state: usize) -> bool {
		self.finals[state]
	}

	fn for_each_move(&self, state: usize, mut visit: impl FnMut(&[Symbol], usize)) {
		for (letter, targets) in LETTERS.iter().zip(&self.moves[state]) {
			for &target in targets {
				visit(&[Symbol::from(*letter)], target);
			}
		}
	}
}

impl Nfa {
	fn random(rng: &mut StdRng) -> Nfa {
		let states = rng.random_range(1..=4);
		let mut initial = vec![0];
		if states > 1 && rng.random_bool(0.2) {
			initial.push(rng.random_range(1..states));
		}

		Nfa {
			initial,
			finals: (0..states).map(|_| rng.random_bool(0.35)).collect(),
			moves: (0..states)
				.map(|_| {
					[(); 2].map(|()| {
						(0..rng.random_range(0..=2))
							.map(|_| rng.random_range(0..states))
							.collect()
					})
				})
				.collect(),
		}
	}

	/// Mostly forward moves towards few final states, so that the shortest words are longer and their states lie
	/// at different distances.
	fn chain(rng: &mut StdRng) -> Nfa {
		let states = rng.random_range(2..=6);
		let mut finals: Vec<bool> = (0..states).map(|_| rng.random_bool(0.1)).collect();
		finals[states - 1] = true;

		Nfa {
			initial: vec![0],
			finals,
			moves: (0..states)
				.map(|state| {
					[(); 2].map(|()| {
						(0..rng.random_range(0..=2))
							.map(|_| {
								if rng.random_bool(0.15) {
									rng.random_range(0..states)
								} else {
									rng.random_range(state..states.min(state + 2))
								}
							})
							.collect()
					})
				})
				.collect(),
		}
	}

	/// The single word `word`.
	fn word(word: &[usize]) -> Nfa {
		let mut moves = vec![[Vec::new(), Vec::new()]; word.len() + 1];
		for (state, &letter) in word.iter().enumerate() {
			moves[state][letter].push(state + 1);
		}

		let mut finals = vec![false; word.len() + 1];
		finals[word.len()] = true;

		Nfa {
			initial: vec![0],
			finals,
			moves,
		}
	}

	fn union(&self, other: &Nfa) -> Nfa {
		let offset = self.finals.len();
		let shift = |states: &[usize]| states.iter().map(|&state| state + offset).collect();

		Nfa {
			initial: self
				.initial
				.iter()
				.copied()
				.chain(shift(&other.initial))
				.collect(),
			finals: self.finals.iter().chain(&other.finals).copied().collect(),
			moves: self
				.moves
				.iter()
				.cloned()
				.chain(
					other
						.moves
						.iter()
						.map(|moves| moves.clone().map(|targets| shift(&targets))),
				)
				.collect(),
		}
	}

	fn intersection(&self, other: &Nfa) -> Nfa {
		let width = other.finals.len();
		let pairs = |lhs: &[usize], rhs: &[usize]| -> Vec<usize> {
			lhs.iter()
				.flat_map(|&left| rhs.iter().map(move |&right| left * width + right))
				.collect()
		};

		Nfa {
			initial: pairs(&self.initial, &other.initial),
			finals: (0..self.finals.len() * width)
				.map(|pair| self.finals[pair / width] && other.finals[pair % width])
				.collect(),
			moves: (0..self.finals.len() * width)
				.map(|pair| {
					let (left, right) = (&self.moves[pair / width], &other.moves[pair % width]);

					[0, 1].map(|letter| pairs(&left[letter], &right[letter]))
				})
				.collect(),
		}
	}

	/// The complement over {a, b}, by the subset construction.
	fn complement(&self) -> Nfa {
		let start = normalized(self.initial.clone());
		let mut subsets = vec![start];
		let mut complement = Nfa {
			initial: vec![0],
			finals: Vec::new(),
			moves: Vec::new(),
		};
		let mut next = 0;
		while next < subsets.len() {
			let subset = subsets[next].clone();
			complement
				.finals
				.push(!subset.iter().any(|&state| self.finals[state]));
			let moves = [0, 1].map(|letter| {
				let successor = normalized(
					subset
						.iter()
						.flat_map(|&state| self.moves[state][letter].iter().copied())
						.collect(),
				);
				let index = subsets
					.iter()
					.position(|known| *known == successor)
					.unwrap_or_else(|| {
						subsets.push(successor);
						subsets.len() - 1
					});

				vec![index]
			});
			complement.moves.push(moves);
			next += 1;
		}

		complement
	}

	/// Every state that reaches a final state becomes final.
	fn prefixes(&self) -> Nfa {
		let mut live = self.finals.clone();
		let mut changed = true;
		while changed {
			changed = false;
			for state in 0..live.len() {
				if !live[state]
					&& self.moves[state]
						.iter()
						.flatten()
						.any(|&target| live[target])
				{
					live[state] = true;
					changed = true;
				}
			}
		}

		Nfa {
			finals: live,
			..self.clone()
		}
	}

	fn accepts(&self, word: &[usize]) -> bool {
		let mut states = normalized(self.initial.clone());
		for &letter in word {
			states = normalized(
				states
					.iter()
					.flat_map(|&state| self.moves[state][letter].iter().copied())
					.collect(),
			);
		}

		states.iter().any(|&state| self.finals[state])
	}

	/// The length of the shortest accepted word, by breadth-first search.
	fn shortest(&self) -> Option<usize> {
		let mut distances = vec![None; self.finals.len()];
		let mut queue = VecDeque::new();
		for &state in &self.initial {
			if distances[state].is_none() {
				distances[state] = Some(0);
				queue.push_back(state);
			}
		}

		while let Some(state) = queue.pop_front() {
			let distance = distances[state]?;
			if self.finals[state] {
				return Some(distance);
			}

			for &target in self.moves[state].iter().flatten() {
				if distances[target].is_none() {
					distances[target] = Some(distance + 1);
					queue.push_back(target);
				}
			}
		}

		None
	}

	/// The shortlex-least accepted word under `order`.
	fn shortlex(&self, order: [usize; 2]) -> Option<Vec<usize>> {
		let start = normalized(self.initial.clone());
		let mut seen = vec![start.clone()];
		let mut queue = VecDeque::from([(start, Vec::new())]);
		while let Some((states, word)) = queue.pop_front() {
			if states.iter().any(|&state| self.finals[state]) {
				return Some(word);
			}

			for letter in order {
				let successor = normalized(
					states
						.iter()
						.flat_map(|&state| self.moves[state][letter].iter().copied())
						.collect(),
				);

				if !seen.contains(&successor) {
					seen.push(successor.clone());
					let mut longer = word.clone();
					longer.push(letter);
					queue.push_back((successor, longer));
				}
			}
		}

		None
	}
}

fn normalized(mut states: Vec<usize>) -> Vec<usize> {
	states.sort_unstable();
	states.dedup();

	states
}

fn leaf(formula: &mut Formula, nfa: &Nfa) -> Result<Term, Error> {
	formula.leaf_over(nfa, [LETTERS])
}

/// Makes a random leaf.
type Leaves = fn(&mut StdRng) -> Nfa;

/// A random formula of the given depth over leaves from `leaves`, and its language computed eagerly.
fn generate(
	formula: &mut Formula,
	rng: &mut StdRng,
	depth: usize,
	leaves: Leaves,
) -> Result<(Term, Nfa), Error> {
	if depth == 0 || rng.random_bool(0.2) {
		let nfa = leaves(rng);

		return Ok((leaf(formula, &nfa)?, nfa));
	}

	Ok(match rng.random_range(0..6) {
		0 => {
			let ((a, ea), (b, eb)) = (
				generate(formula, rng, depth - 1, leaves)?,
				generate(formula, rng, depth - 1, leaves)?,
			);
			(formula.union(a, b)?, ea.union(&eb))
		}
		1 => {
			let ((a, ea), (b, eb)) = (
				generate(formula, rng, depth - 1, leaves)?,
				generate(formula, rng, depth - 1, leaves)?,
			);
			(formula.intersection(a, b)?, ea.intersection(&eb))
		}
		2 | 3 => {
			let (a, ea) = generate(formula, rng, depth - 1, leaves)?;
			(formula.complement(a)?, ea.complement())
		}
		4 => {
			let (a, ea) = generate(formula, rng, depth - 1, leaves)?;
			(formula.prefixes(a)?, ea.prefixes())
		}
		_ => {
			let (a, ea) = generate(formula, rng, depth - 1, leaves)?;
			(formula.explicit(a)?, ea)
		}
	})
}

/// The search configurations that must all give the same answers.
fn configurations() -> [Options; 3] {
	[
		Options::new(),
		Options::new().antichain(false),
		Options::new().subsumption(false),
	]
}

/// The letters of the only tape of a witness.
fn letters(word: &[Symbol]) -> Vec<usize> {
	word.iter()
		.map(|&symbol| {
			LETTERS
				.iter()
				.position(|&letter| Symbol::from(letter) == symbol)
				.expect("a letter of {a, b}")
		})
		.collect()
}

/// Every word over {a, b} of at most `length` letters.
fn words(length: usize) -> Vec<Vec<usize>> {
	let mut words = vec![Vec::new()];
	let mut start = 0;
	for _ in 0..length {
		let end = words.len();
		for index in start..end {
			for letter in 0..2 {
				let mut word = words[index].clone();
				word.push(letter);
				words.push(word);
			}
		}

		start = end;
	}

	words
}

/// An NFA with initial state 0 and the given final states and moves.
fn nfa(states: usize, finals: &[usize], moves: &[(usize, u8, usize)]) -> Nfa {
	let mut nfa = Nfa {
		initial: vec![0],
		finals: (0..states).map(|state| finals.contains(&state)).collect(),
		moves: vec![[Vec::new(), Vec::new()]; states],
	};
	for &(source, letter, target) in moves {
		nfa.moves[source][usize::from(letter - b'a')].push(target);
	}

	nfa
}

/// The length of the witness of every configuration, searched as `order` says within `max_length` steps.
fn witness_lengths(
	nfa: &Nfa,
	max_length: usize,
	fewest_steps: bool,
) -> Result<Vec<Option<usize>>, Error> {
	let mut formula = Formula::new();
	let term = leaf(&mut formula, nfa)?;

	configurations()
		.into_iter()
		.map(|options| {
			let options = options.max_length(max_length).shortest(fewest_steps);

			Ok(formula
				.check(term, &options)?
				.witness
				.map(|witness| witness.len()))
		})
		.collect()
}

#[test]
fn a_bounded_search_keeps_a_macrostate_below_one_reached_in_more_steps() -> Result<(), Error> {
	// `aa` reaches 1 then 5; depth first, the search first goes `bb` to 3, which simulates 1, at the bound.
	let nfa = nfa(
		6,
		&[5],
		&[
			(0, b'a', 1),
			(0, b'b', 2),
			(1, b'a', 5),
			(2, b'b', 3),
			(3, b'a', 5),
			(3, b'b', 5),
		],
	);
	assert_eq!(nfa.shortest(), Some(2));
	assert_eq!(witness_lengths(&nfa, 2, false)?, [Some(2); 3]);

	Ok(())
}

#[test]
fn a_fewest_steps_search_keeps_a_macrostate_below_one_reached_in_more_steps() -> Result<(), Error> {
	// In the product, `b` reaches (1, 1) and `ab` reaches (5, 1), which simulates it. (4, 4) seems one step from
	// accepting, so the search expands it first and finds (5, 1) before it expands (1, 1).
	let left = nfa(
		6,
		&[3],
		&[
			(0, b'b', 1),
			(1, b'a', 2),
			(2, b'a', 3),
			(0, b'a', 4),
			(4, b'a', 3),
			(4, b'b', 5),
			(5, b'a', 2),
			(5, b'b', 2),
		],
	);
	let right = nfa(
		5,
		&[3],
		&[
			(0, b'b', 1),
			(1, b'a', 2),
			(2, b'a', 3),
			(0, b'a', 4),
			(4, b'b', 3),
			(4, b'b', 1),
		],
	);
	assert_eq!(left.intersection(&right).shortest(), Some(3));

	let mut formula = Formula::new();
	let left = leaf(&mut formula, &left)?;
	let right = leaf(&mut formula, &right)?;
	let product = formula.intersection(left, right)?;

	for options in configurations() {
		for options in [options.clone(), options.max_length(5)] {
			let options = options.shortest(true);
			let witness = formula.check(product, &options)?.witness;
			assert_eq!(witness.map(|witness| witness.len()), Some(3), "{options:?}");
		}
	}

	Ok(())
}

#[test]
fn a_bounded_search_expands_a_macrostate_again_when_reached_in_fewer_steps() -> Result<(), Error> {
	// Depth first, `bbb` reaches 3 before `aa` does; only from `aa` is the final state within 4 steps.
	let nfa = nfa(
		7,
		&[5],
		&[
			(0, b'a', 1),
			(0, b'b', 2),
			(2, b'b', 4),
			(4, b'b', 3),
			(1, b'a', 3),
			(3, b'a', 6),
			(6, b'a', 5),
		],
	);
	assert_eq!(nfa.shortest(), Some(4));
	assert_eq!(witness_lengths(&nfa, 4, false)?, [Some(4); 3]);

	Ok(())
}

#[test]
fn fewest_steps() -> Result<(), Error> {
	for seed in 0..400 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let (term, eager) = generate(&mut formula, &mut rng, 3, Nfa::random)?;
		let shortest = eager.shortest();
		for options in configurations() {
			let options = options.shortest(true);
			let outcome = formula.check(term, &options)?;
			let witness = outcome
				.witness
				.as_ref()
				.map(|witness| letters(&witness.tape(0).unwrap()));
			assert_eq!(
				witness.as_ref().map(Vec::len),
				shortest,
				"seed {seed}, {options:?}"
			);
			assert!(
				witness.is_none_or(|word| eager.accepts(&word)),
				"seed {seed}, {options:?}"
			);
			assert!(!outcome.bounded, "seed {seed}");
		}
	}

	Ok(())
}

#[test]
fn fewest_steps_sweep() -> Result<(), Error> {
	let sweeps: [(Leaves, usize); 3] = [(Nfa::random, 2), (Nfa::chain, 2), (Nfa::chain, 3)];

	for (leaves, depth) in sweeps {
		for seed in 0..3000 {
			let mut rng = StdRng::seed_from_u64(seed);
			let mut formula = Formula::new();
			let (term, eager) = generate(&mut formula, &mut rng, depth, leaves)?;
			let shortest = eager.shortest();

			for options in configurations() {
				let options = options.shortest(true);
				let witness = formula
					.check(term, &options)?
					.witness
					.map(|witness| letters(&witness.tape(0).unwrap()));

				let context = format!("seed {seed}, depth {depth}, {options:?}");
				assert_eq!(witness.as_ref().map(Vec::len), shortest, "{context}");
				assert!(witness.is_none_or(|word| eager.accepts(&word)), "{context}");
			}
		}
	}

	Ok(())
}

#[test]
fn union_bounds() -> Result<(), Error> {
	// A union's macrostate is a state of one branch, so it takes that branch's distance and not the other's.
	let short = nfa(2, &[1], &[(0, b'b', 1)]);
	let long = nfa(
		6,
		&[5],
		&[
			(0, b'a', 1),
			(1, b'a', 2),
			(2, b'a', 3),
			(3, b'a', 4),
			(4, b'a', 5),
		],
	);
	let words = nfa(1, &[0], &[(0, b'a', 0), (0, b'b', 0)]);
	let mut formula = Formula::new();
	let short = leaf(&mut formula, &short)?;
	let long = leaf(&mut formula, &long)?;
	let words = leaf(&mut formula, &words)?;
	let either = formula.union(long, short)?;
	let product = formula.intersection(words, either)?;

	for term in [either, product] {
		let outcome = formula.check(term, &Options::new().shortest(true))?;
		assert_eq!(outcome.witness.map(|witness| witness.len()), Some(1));
		assert_eq!(outcome.stats.explored, 1);
	}

	Ok(())
}

#[test]
fn fewest_steps_on_empty_relations() -> Result<(), Error> {
	// Without a witness both searches expand every reachable macrostate once.
	for seed in 0..400 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let (term, eager) = generate(&mut formula, &mut rng, 3, Nfa::random)?;
		if eager.shortest().is_some() {
			continue;
		}

		for options in [
			Options::new().antichain(false),
			Options::new().subsumption(false),
		] {
			let depth_first = formula.check(term, &options)?;
			let fewest = formula.check(term, &options.clone().shortest(true))?;
			assert!(fewest.witness.is_none(), "seed {seed}");
			assert_eq!(
				fewest.stats.explored, depth_first.stats.explored,
				"seed {seed}, {options:?}"
			);
		}
	}

	Ok(())
}

#[test]
fn bounded_searches_answer_for_the_words_within_the_bound() -> Result<(), Error> {
	for leaves in [Nfa::random as Leaves, Nfa::chain] {
		for seed in 0..250 {
			let mut rng = StdRng::seed_from_u64(seed);
			let mut formula = Formula::new();
			let (term, eager) = generate(&mut formula, &mut rng, 3, leaves)?;
			let shortest = eager.shortest();
			for max_length in (0..=5).chain([usize::MAX]) {
				for fewest_steps in [false, true] {
					for options in configurations() {
						let options = options.max_length(max_length).shortest(fewest_steps);
						let outcome = formula.check(term, &options)?;
						let context =
							format!("seed {seed}, {options:?}, shortest word {shortest:?}");
						if let Some(witness) = &outcome.witness {
							let word = letters(&witness.tape(0).unwrap());
							assert!(eager.accepts(&word), "{context}");
							assert!(word.len() <= max_length, "{context}");
							if fewest_steps {
								assert_eq!(Some(word.len()), shortest, "{context}");
							}
						} else {
							// No word within the bound, and emptiness claimed only for an empty relation.
							assert!(
								shortest.is_none_or(|length| length > max_length),
								"{context}"
							);
							assert!(!outcome.is_empty() || shortest.is_none(), "{context}");
						}
					}
				}
			}
		}
	}

	Ok(())
}

#[test]
fn prefix_closures_hold_exactly_the_prefixes() -> Result<(), Error> {
	let words = words(4);
	for seed in 0..150 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let (term, eager) = generate(&mut formula, &mut rng, 2, Nfa::random)?;
		let prefixes = formula.prefixes(term)?;
		let others = formula.complement(prefixes)?;
		let eager = eager.prefixes();
		let eager_others = eager.complement();

		for (closure, expected) in [(prefixes, &eager), (others, &eager_others)] {
			let outcome = formula.check(closure, &Options::new().shortest(true))?;
			let found = outcome.witness.map(|witness| witness.len());
			assert_eq!(found, expected.shortest(), "seed {seed}");
		}

		for word in &words {
			let single = leaf(&mut formula, &Nfa::word(word))?;
			for (closure, expected) in [(prefixes, &eager), (others, &eager_others)] {
				let both = formula.intersection(closure, single)?;
				for options in configurations() {
					let holds = formula.check(both, &options)?.witness.is_some();
					assert_eq!(
						holds,
						expected.accepts(word),
						"seed {seed}, word {word:?}, {options:?}"
					);
				}
			}
		}
	}

	Ok(())
}

/// Two tapes in lock step; a 0 pads.
struct Steps<'s>(&'s [[u8; 2]]);

impl Automaton for Steps<'_> {
	type State = usize;

	fn arity(&self) -> usize {
		2
	}

	fn initial_states(&self) -> impl IntoIterator<Item = usize> {
		[0]
	}

	fn is_final(&self, state: usize) -> bool {
		state == self.0.len()
	}

	fn for_each_move(&self, state: usize, mut visit: impl FnMut(&[Symbol], usize)) {
		if let Some(step) = self.0.get(state) {
			let symbol = |letter: u8| {
				if letter == 0 {
					Symbol::EPSILON
				} else {
					Symbol::from(letter)
				}
			};

			visit(&[symbol(step[0]), symbol(step[1])], state + 1);
		}
	}
}

#[test]
fn prefixes_keep_the_steps_of_all_tapes_together() -> Result<(), Error> {
	let mut formula = Formula::new();
	// (ab, c), padded as (a, c)(b, ε).
	let pair = formula.leaf(&Steps(&[*b"ac", [b'b', 0]]))?;
	let prefixes = formula.prefixes(pair)?;
	let in_prefixes = |formula: &mut Formula, steps: &[[u8; 2]]| -> Result<bool, Error> {
		let steps = formula.leaf(&Steps(steps))?;
		let both = formula.intersection(prefixes, steps)?;

		Ok(!formula.is_empty(both)?)
	};

	assert!(in_prefixes(&mut formula, &[])?);
	assert!(in_prefixes(&mut formula, &[*b"ac"])?);
	assert!(in_prefixes(&mut formula, &[*b"ac", [b'b', 0]])?);
	// (a, ε) pads the second tape where the relation reads `c`.
	assert!(!in_prefixes(&mut formula, &[[b'a', 0]])?);

	Ok(())
}

/// One move on the wildcard.
struct AnyOnce;

impl Automaton for AnyOnce {
	type State = bool;

	fn arity(&self) -> usize {
		1
	}

	fn initial_states(&self) -> impl IntoIterator<Item = bool> {
		[false]
	}

	fn is_final(&self, read: bool) -> bool {
		read
	}

	fn for_each_move(&self, read: bool, mut visit: impl FnMut(&[Symbol], bool)) {
		if !read {
			visit(&[Symbol::ANY], true);
		}
	}
}

#[test]
fn prefixes_of_a_wildcard_over_no_symbols_are_empty() -> Result<(), Error> {
	let mut formula = Formula::new();
	let any = formula.leaf(&AnyOnce)?;
	let prefixes = formula.prefixes(any)?;

	// With no symbol to read, the leaf's state does not reach its final state.
	assert!(formula.is_empty(any)? && formula.is_empty(prefixes)?);
	let over_a = Options::new().alphabet(*b"a");
	assert_eq!(
		formula
			.check(prefixes, &over_a)?
			.witness
			.map(|witness| witness.len()),
		Some(0)
	);

	Ok(())
}

#[test]
fn shortlex_witnesses() -> Result<(), Error> {
	for seed in 0..400 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let (term, eager) = generate(&mut formula, &mut rng, 3, Nfa::random)?;

		for order in [[0, 1], [1, 0]] {
			let least = eager.shortlex(order);

			for options in configurations() {
				let options = options.shortlex(order.map(|letter| LETTERS[letter]));
				let outcome = formula.check(term, &options)?;
				let witness = outcome
					.witness
					.map(|witness| letters(&witness.tape(0).unwrap()));
				assert_eq!(witness, least, "seed {seed}, {options:?}");
				assert!(!outcome.bounded, "seed {seed}");
			}
		}
	}

	Ok(())
}

#[test]
fn shortlex_across_branches() -> Result<(), Error> {
	let mut formula = Formula::new();
	let b = leaf(&mut formula, &nfa(2, &[1], &[(0, b'b', 1)]))?;
	let a = leaf(&mut formula, &nfa(2, &[1], &[(0, b'a', 1)]))?;
	let either = formula.union(b, a)?;

	for (order, least) in [(*b"ab", vec![0]), (*b"ba", vec![1])] {
		let outcome = formula.check(either, &Options::new().shortlex(order))?;
		let witness = outcome.witness.and_then(|witness| witness.tape(0));
		assert_eq!(witness.map(|word| letters(&word)), Some(least));
	}

	Ok(())
}

#[test]
fn shortlex_among_ties() -> Result<(), Error> {
	let forks = [
		nfa(
			4,
			&[3],
			&[(0, b'a', 1), (0, b'a', 2), (1, b'b', 3), (2, b'a', 3)],
		),
		nfa(
			4,
			&[3],
			&[(0, b'a', 2), (0, b'a', 1), (1, b'b', 3), (2, b'a', 3)],
		),
	];
	for (order, least) in [(*b"ab", vec![0, 0]), (*b"ba", vec![0, 1])] {
		let mut formula = Formula::new();
		let mut terms = Vec::new();
		for fork in &forks {
			terms.push(leaf(&mut formula, fork)?);
		}

		let ends_b = leaf(&mut formula, &Nfa::word(&[0, 1]))?;
		let ends_a = leaf(&mut formula, &Nfa::word(&[0, 0]))?;
		terms.push(formula.union(ends_b, ends_a)?);
		terms.push(formula.union(ends_a, ends_b)?);

		for term in terms {
			let outcome = formula.check(term, &Options::new().shortlex(order))?;
			let witness = outcome.witness.and_then(|witness| witness.tape(0));
			assert_eq!(witness.map(|word| letters(&word)), Some(least.clone()));
		}
	}

	Ok(())
}

#[test]
fn shortlex_under_a_bound() -> Result<(), Error> {
	let mut formula = Formula::new();
	let long = leaf(&mut formula, &Nfa::word(&[1, 0, 1]))?;
	let outcome = formula.check(long, &Options::new().shortlex(*b"ab").max_length(2))?;
	assert!(outcome.witness.is_none() && outcome.bounded);
	let outcome = formula.check(long, &Options::new().shortlex(*b"ab").max_length(3))?;
	let witness = outcome.witness.and_then(|witness| witness.tape(0));
	assert_eq!(witness.map(|word| letters(&word)), Some(vec![1, 0, 1]));

	Ok(())
}

#[test]
fn shortlex_without_initial_states() -> Result<(), Error> {
	let mut formula = Formula::new();
	let none = Nfa {
		initial: Vec::new(),
		..nfa(1, &[0], &[(0, b'a', 0)])
	};
	let none = leaf(&mut formula, &none)?;

	for max_length in [0, 1] {
		let options = Options::new().shortlex(*b"ab").max_length(max_length);
		assert!(
			formula.check(none, &options)?.is_empty(),
			"max_length {max_length}"
		);
	}

	Ok(())
}

// Remove this test if padding or the wildcard get a meaning in an order.
#[test]
fn shortlex_rejects_reserved_symbols() -> Result<(), Error> {
	let mut formula = Formula::new();
	let a = leaf(&mut formula, &Nfa::word(&[0]))?;

	for symbol in [Symbol::EPSILON, Symbol::ANY] {
		assert_eq!(
			formula.check(a, &Options::new().shortlex([symbol])),
			Err(Error::ReservedSymbol { symbol })
		);
	}

	Ok(())
}
