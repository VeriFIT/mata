//! Acceptance combinations of Boolean terms over random automata, against the product of the leaves' subset
//! constructions.

use std::collections::VecDeque;
use std::time::Duration;

use mata_lazy::{Automaton, Error, Formula, Options, Symbol, Term};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

const LETTERS: [u8; 2] = *b"ab";

/// An automaton with its moves listed; a move that reads padding on every tape is silent.
#[derive(Clone, Debug)]
struct Moves {
	arity: usize,
	initial: Vec<usize>,
	finals: Vec<bool>,
	edges: Vec<(usize, Vec<Symbol>, usize)>,
}

impl Automaton for Moves {
	type State = usize;

	fn arity(&self) -> usize {
		self.arity
	}

	fn initial_states(&self) -> impl IntoIterator<Item = usize> {
		self.initial.clone()
	}

	fn is_final(&self, state: usize) -> bool {
		self.finals[state]
	}

	fn for_each_move(&self, state: usize, mut visit: impl FnMut(&[Symbol], usize)) {
		for (source, tuple, target) in &self.edges {
			if *source == state {
				visit(tuple, *target);
			}
		}
	}
}

impl Moves {
	/// A random automaton over {a, b}, with some silent moves.
	fn random(rng: &mut StdRng) -> Moves {
		let states = rng.random_range(1..=4);
		let edges = (0..rng.random_range(0..=7))
			.map(|_| {
				let symbol = match rng.random_range(0..6) {
					0 => Symbol::EPSILON,
					letter => Symbol::from(LETTERS[letter % 2]),
				};

				(
					rng.random_range(0..states),
					vec![symbol],
					rng.random_range(0..states),
				)
			})
			.collect();

		Moves {
			arity: 1,
			initial: vec![0],
			finals: (0..states).map(|_| rng.random_bool(0.4)).collect(),
			edges,
		}
	}

	/// A random relation over {a, b, c}, padding some tapes.
	fn relation(rng: &mut StdRng) -> Moves {
		let states = rng.random_range(1..=4);
		let edges = (0..rng.random_range(0..=7))
			.map(|_| {
				let tuple = (0..2)
					.map(|_| match rng.random_range(0..8) {
						0 => Symbol::EPSILON,
						1 => Symbol::ANY,
						letter => Symbol::from(b"abc"[letter % 3]),
					})
					.collect();

				(
					rng.random_range(0..states),
					tuple,
					rng.random_range(0..states),
				)
			})
			.collect();

		Moves {
			arity: 2,
			initial: vec![0],
			finals: (0..states).map(|_| rng.random_bool(0.4)).collect(),
			edges,
		}
	}

	/// `states` and the states they reach by silent moves, sorted.
	fn closure(&self, mut states: Vec<usize>) -> Vec<usize> {
		let mut next = 0;

		while next < states.len() {
			for (source, tuple, target) in &self.edges {
				if *source == states[next]
					&& tuple.iter().all(|&symbol| symbol == Symbol::EPSILON)
					&& !states.contains(target)
				{
					states.push(*target);
				}
			}

			next += 1;
		}

		states.sort_unstable();

		states
	}

	fn post(&self, states: &[usize], symbol: Symbol) -> Vec<usize> {
		let targets = self
			.edges
			.iter()
			.filter(|(source, tuple, _)| states.contains(source) && tuple == &[symbol])
			.map(|&(_, _, target)| target)
			.collect();

		self.closure(targets)
	}

	fn accepts(&self, states: &[usize]) -> bool {
		states.iter().any(|&state| self.finals[state])
	}

	/// Whether a final state is reachable from `states`.
	fn alive(&self, states: &[usize]) -> bool {
		let mut seen = states.to_vec();
		let mut next = 0;
		while next < seen.len() {
			if self.finals[seen[next]] {
				return true;
			}

			for (source, _, target) in &self.edges {
				if *source == seen[next] && !seen.contains(target) {
					seen.push(*target);
				}
			}

			next += 1;
		}

		false
	}
}

/// A Boolean term over leaves, evaluated on which leaves accept.
#[derive(Clone, Debug)]
enum Eager {
	Leaf(usize),
	Union(Box<Eager>, Box<Eager>),
	Intersection(Box<Eager>, Box<Eager>),
	Complement(Box<Eager>),
}

impl Eager {
	fn holds(&self, leaves: &[bool]) -> bool {
		match self {
			Eager::Leaf(leaf) => leaves[*leaf],
			Eager::Union(a, b) => a.holds(leaves) || b.holds(leaves),
			Eager::Intersection(a, b) => a.holds(leaves) && b.holds(leaves),
			Eager::Complement(a) => !a.holds(leaves),
		}
	}
}

fn generate(
	formula: &mut Formula,
	rng: &mut StdRng,
	leaves: &[Term],
	depth: usize,
) -> Result<(Term, Eager), Error> {
	if depth == 0 || rng.random_bool(0.3) {
		let leaf = rng.random_range(0..leaves.len());

		return Ok((leaves[leaf], Eager::Leaf(leaf)));
	}

	let (a, eager_a) = generate(formula, rng, leaves, depth - 1)?;
	Ok(match rng.random_range(0..4) {
		0 => {
			let (b, eager_b) = generate(formula, rng, leaves, depth - 1)?;

			(
				formula.union(a, b)?,
				Eager::Union(Box::new(eager_a), Box::new(eager_b)),
			)
		}
		1 => {
			let (b, eager_b) = generate(formula, rng, leaves, depth - 1)?;
			let eager = Eager::Intersection(Box::new(eager_a), Box::new(eager_b));

			(formula.intersection(a, b)?, eager)
		}
		2 => (formula.complement(a)?, Eager::Complement(Box::new(eager_a))),
		_ => (formula.explicit(a)?, eager_a),
	})
}

/// The acceptance combinations of `terms` with their shortlex-least words under `order`, by breadth-first search
/// over the leaves' sets of states.
fn reference(leaves: &[Moves], terms: &[Eager], domain: Option<usize>, order: [u8; 2]) -> Listed {
	let start: Vec<Vec<usize>> = leaves
		.iter()
		.map(|leaf| leaf.closure(leaf.initial.clone()))
		.collect();
	let mut known = vec![start.clone()];
	let mut queue = VecDeque::from([(start, Vec::new())]);
	let mut combinations: Listed = Vec::new();
	while let Some((sets, word)) = queue.pop_front() {
		if domain.is_some_and(|domain| !leaves[domain].alive(&sets[domain])) {
			continue;
		}

		let accepting: Vec<bool> = leaves
			.iter()
			.zip(&sets)
			.map(|(leaf, set)| leaf.accepts(set))
			.collect();
		let accepted: Vec<usize> = (0..terms.len())
			.filter(|&term| terms[term].holds(&accepting))
			.collect();

		if domain.is_none_or(|domain| accepting[domain])
			&& !combinations.iter().any(|(known, _)| *known == accepted)
		{
			combinations.push((accepted, word.clone()));
		}

		for letter in order.map(Symbol::from) {
			let next: Vec<Vec<usize>> = leaves
				.iter()
				.zip(&sets)
				.map(|(leaf, set)| leaf.post(set, letter))
				.collect();

			if !known.contains(&next) {
				known.push(next.clone());
				let mut longer = word.clone();
				longer.push(letter);
				queue.push_back((next, longer));
			}
		}
	}

	combinations
}

fn relation_term(
	formula: &mut Formula,
	rng: &mut StdRng,
	leaves: &[Term],
	depth: usize,
) -> Result<Term, Error> {
	if depth == 0 || rng.random_bool(0.3) {
		return Ok(leaves[rng.random_range(0..leaves.len())]);
	}

	let a = relation_term(formula, rng, leaves, depth - 1)?;

	match rng.random_range(0..7) {
		0 => {
			let b = relation_term(formula, rng, leaves, depth - 1)?;
			formula.union(a, b)
		}
		1 => {
			let b = relation_term(formula, rng, leaves, depth - 1)?;
			formula.intersection(a, b)
		}
		2 => formula.complement(a),
		3 => formula.prefixes(a),
		4 => formula.project(a, &[1, 0]),
		// Its steps that pad tape 0 pad both tapes.
		5 => {
			let first = formula.project(a, &[0])?;
			formula.identity(first)
		}
		_ => formula.explicit(a),
	}
}

/// The places of the terms that accept `word`, a list of steps of two tapes over {a, b, c}. The path reads a third
/// tape that it then drops, as a leaf would drop a step that pads both.
fn accepted_by(
	formula: &mut Formula,
	terms: &[Term],
	word: &[Vec<Symbol>],
) -> Result<Vec<usize>, Error> {
	let path = Moves {
		arity: 3,
		initial: vec![0],
		finals: (0..=word.len()).map(|state| state == word.len()).collect(),
		edges: (0..word.len())
			.map(|state| {
				let mut step = word[state].clone();
				step.push(Symbol::from(b'a'));

				(state, step, state + 1)
			})
			.collect(),
	};
	let path = formula.leaf_over(&path, [*b"abc"; 3])?;
	let path = formula.project(path, &[0, 1])?;
	let mut accepted = Vec::new();

	for (place, &term) in terms.iter().enumerate() {
		let both = formula.intersection(term, path)?;
		if !formula.is_empty(both)? {
			accepted.push(place);
		}
	}

	Ok(accepted)
}

/// Per combination, the places of the terms that accept and the steps of the witness.
type ListedSteps = Vec<(Vec<usize>, Vec<Vec<Symbol>>)>;

fn listed_steps(
	combinations: mata_lazy::AcceptanceCombinationIter<'_>,
) -> Result<ListedSteps, Error> {
	combinations
		.map(|combination| {
			let combination = combination?;

			Ok((
				combination.accepted.iter().collect(),
				combination
					.witness
					.steps()
					.map(<[Symbol]>::to_vec)
					.collect(),
			))
		})
		.collect()
}

/// Per combination, the places of the terms that accept and the witness.
type Listed = Vec<(Vec<usize>, Vec<Symbol>)>;

fn listed(combinations: mata_lazy::AcceptanceCombinationIter<'_>) -> Result<Listed, Error> {
	combinations
		.map(|combination| {
			let combination = combination?;

			Ok((
				combination.accepted.iter().collect(),
				combination.witness.tape(0).unwrap_or_default(),
			))
		})
		.collect()
}

#[test]
fn random_combinations() -> Result<(), Error> {
	for seed in 0..300 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let leaves: Vec<Moves> = (0..3).map(|_| Moves::random(&mut rng)).collect();
		let mut leaf_terms = Vec::new();
		for leaf in &leaves {
			leaf_terms.push(formula.leaf_over(leaf, [LETTERS])?);
		}

		let mut terms = Vec::new();
		let mut eager = Vec::new();

		for _ in 0..rng.random_range(1..=4) {
			let (term, expression) = generate(&mut formula, &mut rng, &leaf_terms, 2)?;
			terms.push(term);
			eager.push(expression);
		}

		if rng.random_bool(0.2) {
			terms.push(terms[0]);
			eager.push(eager[0].clone());
		}

		let domain = rng
			.random_bool(0.3)
			.then(|| rng.random_range(0..leaves.len()));

		for order in [*b"ab", *b"ba"] {
			let options = Options::new().shortlex(order);
			let combinations = formula.acceptance_combinations(
				&terms,
				domain.map(|leaf| leaf_terms[leaf]),
				&options,
			)?;
			let expected = reference(&leaves, &eager, domain, order);
			assert_eq!(
				listed(combinations)?,
				expected,
				"seed {seed}, order {order:?}"
			);
		}
	}

	Ok(())
}

#[test]
fn first_combination() -> Result<(), Error> {
	let mut rng = StdRng::seed_from_u64(3);
	let leaf = Moves::random(&mut rng);
	let mut formula = Formula::new();
	let term = formula.leaf_over(&leaf, [LETTERS])?;
	let mut combinations = formula.acceptance_combinations(&[term], None, &Options::new())?;
	let first = combinations
		.next()
		.expect("the empty word is in some combination")?;
	assert!(first.witness.is_empty());

	Ok(())
}

#[test]
fn state_limit() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let count = Moves {
		arity: 1,
		initial: vec![0],
		finals: vec![false, false, true],
		edges: vec![(0, vec![a], 1), (1, vec![a], 2)],
	};
	let mut formula = Formula::new();
	let term = formula.leaf(&count)?;
	let mut combinations =
		formula.acceptance_combinations(&[term], None, &Options::new().max_states(1))?;
	assert!(
		combinations
			.next()
			.is_some_and(|combination| combination.is_ok())
	);
	assert!(matches!(
		combinations.next(),
		Some(Err(Error::StateLimit { max_states: 1, .. }))
	));
	assert!(combinations.next().is_none());

	Ok(())
}

#[test]
fn padded_tuples() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let step = |tuple: [Symbol; 2]| Moves {
		arity: 2,
		initial: vec![0],
		finals: vec![false, true],
		edges: vec![(0, tuple.to_vec(), 1)],
	};
	let mut formula = Formula::new();
	let padded = formula.leaf(&step([a, Symbol::EPSILON]))?;
	let plain = formula.leaf(&step([a, a]))?;
	let mut found =
		listed_steps(formula.acceptance_combinations(&[padded, plain], None, &Options::new())?)?;
	found.sort_unstable();
	assert_eq!(
		found,
		[
			(vec![], vec![]),
			(vec![0], vec![vec![a, Symbol::EPSILON]]),
			(vec![1], vec![vec![a, a]]),
		]
	);

	Ok(())
}

#[test]
fn shared_alphabets() -> Result<(), Error> {
	let [a, b] = LETTERS.map(Symbol::from);
	let only_a = Moves {
		arity: 1,
		initial: vec![0],
		finals: vec![true],
		edges: vec![(0, vec![a], 0)],
	};
	let one_b = Moves {
		arity: 1,
		initial: vec![0],
		finals: vec![false, true],
		edges: vec![(0, vec![b], 1)],
	};
	let mut formula = Formula::new();
	let a_star = formula.leaf(&only_a)?;
	let not_a_star = formula.complement(a_star)?;
	let b_once = formula.leaf(&one_b)?;
	let options = Options::new().shortlex([a, b]);
	let found = listed(formula.acceptance_combinations(&[not_a_star, b_once], None, &options)?)?;
	assert_eq!(
		found,
		[
			(vec![], vec![]),
			(vec![0, 1], vec![b]),
			(vec![0], vec![a, b])
		]
	);

	Ok(())
}

#[test]
fn padding_steps() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let pad_then_a = Moves {
		arity: 2,
		initial: vec![0],
		finals: vec![false, true],
		edges: vec![(0, vec![Symbol::EPSILON, a], 1)],
	};
	let mut formula = Formula::new();
	let relation = formula.leaf_over(&pad_then_a, [[a]])?;
	// One step of padding, which the complement does not hold.
	let padding = formula.project(relation, &[0])?;
	let rest = formula.complement(padding)?;
	let found =
		listed_steps(formula.acceptance_combinations(&[padding, rest], None, &Options::new())?)?;
	assert_eq!(
		found,
		[(vec![1], vec![]), (vec![0], vec![vec![Symbol::EPSILON]])]
	);

	Ok(())
}

#[test]
fn max_length() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let word = |length: usize| Moves {
		arity: 1,
		initial: vec![0],
		finals: (0..=length).map(|state| state == length).collect(),
		edges: (0..length)
			.map(|state| (state, vec![a], state + 1))
			.collect(),
	};
	let mut formula = Formula::new();
	let terms = [formula.leaf(&word(1))?, formula.leaf(&word(2))?];
	let listing = |options: &Options| -> Result<ListedSteps, Error> {
		listed_steps(formula.acceptance_combinations(&terms, None, options)?)
	};

	assert_eq!(listing(&Options::new().max_length(0))?, [(vec![], vec![])]);
	assert_eq!(
		listing(&Options::new().max_length(1))?,
		[(vec![], vec![]), (vec![0], vec![vec![a]])]
	);
	assert_eq!(
		listing(&Options::new())?,
		[
			(vec![], vec![]),
			(vec![0], vec![vec![a]]),
			(vec![1], vec![vec![a], vec![a]])
		]
	);

	Ok(())
}

#[test]
fn many_tapes() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let mut tuple = vec![a; 40];
	tuple[0] = Symbol::EPSILON;
	let padded = Moves {
		arity: 40,
		initial: vec![0],
		finals: vec![false, true],
		edges: vec![(0, tuple.clone(), 1)],
	};
	let mut formula = Formula::new();
	let term = formula.leaf_over(&padded, [[a]])?;
	let options = Options::new().time_limit(Duration::from_secs(2));
	let found = listed_steps(formula.acceptance_combinations(&[term], None, &options)?)?;
	assert_eq!(found, [(vec![], vec![]), (vec![0], vec![tuple])]);

	Ok(())
}

#[test]
fn zero_tapes() -> Result<(), Error> {
	let a = Symbol::from(b'a');
	let one_a = Moves {
		arity: 1,
		initial: vec![0],
		finals: vec![false, true],
		edges: vec![(0, vec![a], 1)],
	};
	let mut formula = Formula::new();
	let leaf = formula.leaf(&one_a)?;
	let one_step = formula.project(leaf, &[])?;
	let found =
		listed_steps(formula.acceptance_combinations(&[one_step], None, &Options::new())?)?;
	let accepted: Vec<Vec<usize>> = found.into_iter().map(|(accepted, _)| accepted).collect();
	assert_eq!(accepted, [vec![], vec![0]]);

	Ok(())
}

// Where padding sorts is left open, so a witness is checked by its combination and its number of steps. A word
// with padding counts only when a term accepts it.
#[test]
fn random_tuples() -> Result<(), Error> {
	let symbols: Vec<Symbol> = b"abc"
		.iter()
		.copied()
		.map(Symbol::from)
		.chain([Symbol::EPSILON])
		.collect();
	let steps: Vec<Vec<Symbol>> = symbols
		.iter()
		.flat_map(|&first| symbols.iter().map(move |&second| vec![first, second]))
		.collect();
	let mut words: Vec<Vec<Vec<Symbol>>> = vec![Vec::new()];
	words.extend(steps.iter().map(|step| vec![step.clone()]));
	words.extend(steps.iter().flat_map(|first| {
		steps
			.iter()
			.map(move |second| vec![first.clone(), second.clone()])
	}));

	for seed in 0..40 {
		let mut rng = StdRng::seed_from_u64(seed);
		let mut formula = Formula::new();
		let leaves = (0..rng.random_range(1..=3))
			.map(|_| formula.leaf_over(&Moves::relation(&mut rng), [*b"abc"; 2]))
			.collect::<Result<Vec<_>, Error>>()?;
		let terms = (0..rng.random_range(1..=3))
			.map(|_| relation_term(&mut formula, &mut rng, &leaves, 3))
			.collect::<Result<Vec<_>, Error>>()?;
		let found =
			listed_steps(formula.acceptance_combinations(&terms, None, &Options::new())?)?;

		// The fewest steps of each combination of the words of at most two steps.
		let mut fewest: Vec<(Vec<usize>, usize)> = Vec::new();

		for word in &words {
			let accepted = accepted_by(&mut formula, &terms, word)?;
			let padded = word.iter().any(|step| step.contains(&Symbol::EPSILON));

			if (!padded || !accepted.is_empty())
				&& !fewest.iter().any(|(known, _)| *known == accepted)
			{
				fewest.push((accepted, word.len()));
			}
		}

		for (accepted, witness) in &found {
			assert_eq!(
				&accepted_by(&mut formula, &terms, witness)?,
				accepted,
				"seed {seed}"
			);

			let steps = fewest
				.iter()
				.find(|(known, _)| known == accepted)
				.map(|&(_, steps)| steps);
			assert!(
				steps.map_or(witness.len() > 2, |steps| steps == witness.len()),
				"seed {seed}"
			);
		}

		for (accepted, _) in &fewest {
			assert!(
				found.iter().any(|(known, _)| known == accepted),
				"seed {seed}"
			);
		}
	}

	Ok(())
}
