//! Automata and transducers of `mata-core` as leaves, and explicit automata as transducers.

use mata_core::nft::DontCare;
use mata_core::{Level, LevelError, Levels, Nfa, Nft, State};
use mata_lazy::{Automaton, Formula, Options, Symbol};

/// The moves from `state`, sorted.
fn moves<A: Automaton<State = State>>(automaton: &A, state: u16) -> Vec<(Vec<u32>, usize)> {
	let mut moves = Vec::new();
	automaton.for_each_move(State::from(state), |tuple, target| {
		let symbols = tuple.iter().map(|symbol| symbol.value()).collect();
		moves.push((symbols, target.index()));
	});

	moves.sort_unstable();

	moves
}

fn nft(nfa: Nfa, num_levels: usize, levels: &[u32]) -> Nft {
	let levels = Levels::new(num_levels, levels.iter().copied().map(Level::new));
	Nft::new(nfa, levels).expect("the levels keep the rules")
}

#[test]
fn symbol_numbers() {
	for (symbol, expected) in [
		(mata_core::Symbol::from(b'a'), Symbol::from(b'a')),
		(mata_core::Symbol::EPSILON, Symbol::EPSILON),
		(mata_core::Symbol::DONT_CARE, Symbol::ANY),
	] {
		assert_eq!(Symbol::from(symbol), expected);
		assert_eq!(mata_core::Symbol::from(expected), symbol);
	}
}

#[test]
fn nfa_leaf() {
	let nfa = Nfa {
		delta: [(0, 7u32, 2), (0, 3, 2), (0, 3, 1)].into(),
		initial: [2, 0].into(),
		finals: [1].into(),
	};

	assert_eq!(nfa.arity(), 1);
	assert_eq!(moves(&nfa, 0), [(vec![3], 1), (vec![3], 2), (vec![7], 2)]);
	assert_eq!(moves(&nfa, 1), []);
	assert!(nfa.is_final(State::from(1)) && !nfa.is_final(State::from(0)));

	let mut initial = Automaton::initial_states(&nfa)
		.into_iter()
		.collect::<Vec<_>>();

	initial.sort_unstable();
	assert_eq!(initial, [0, 2].map(State::from));
}

#[test]
fn nft_leaf_with_jumps() {
	// Two paths meet in state 2 with the same prefix, and one jumps over level 1.
	let nfa = Nfa {
		delta: [(0, 5u32, 1), (0, 5, 2), (1, 5, 2), (2, 9, 0), (0, 4, 0)].into(),
		initial: [0].into(),
		finals: [0].into(),
	};

	let nft = nft(nfa, 3, &[0, 1, 2]);
	assert_eq!(nft.arity(), 3);
	assert_eq!(moves(&nft, 0), [(vec![4, 4, 4], 0), (vec![5, 5, 9], 0)]);
}

#[test]
fn explicit_to_nft() -> Result<(), Box<dyn std::error::Error>> {
	let [epsilon, any] = [Symbol::EPSILON, Symbol::ANY].map(Symbol::value);
	let nfa = Nfa {
		delta: [
			(0, 5, 1),
			(1, epsilon, 2),
			(1, 8, 0),
			(2, 6, 3),
			(3, any, 0),
		]
		.into(),
		initial: [0].into(),
		finals: [2, 0].into(),
	};

	let mut expected = nft(nfa, 2, &[0, 1, 0, 1]);

	let mut formula = Formula::new();
	let leaf = formula.leaf(&expected)?;
	let explicit = formula.materialize(leaf, &Options::new())?;
	let read = Nft::try_from(&explicit)?;

	// The alphabet of the second tape has only the 8, which the wildcard reads.
	expected.unwind_jumps(DontCare::Replace(&[mata_core::Symbol::new(8)]));

	assert_eq!(read.levels().num_levels(), 2);
	assert!(!read.has_jumps());
	assert_eq!(read.is_equivalent_to(&expected), Ok(true));

	Ok(())
}

#[test]
fn explicit_without_tapes() -> Result<(), Box<dyn std::error::Error>> {
	let mut formula = Formula::new();
	let leaf = formula.leaf(&Nfa::from_word(b"a"))?;
	let no_tapes = formula.project(leaf, &[])?;
	let explicit = formula.materialize(no_tapes, &Options::new())?;

	let error = Nft::try_from(&explicit).unwrap_err();
	assert_eq!(error, LevelError::NoLevels.into());

	Ok(())
}
