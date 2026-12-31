//! Random automata and transducers against Mata's eager operations.

use mata::lazy::{Error, Formula, Options, Term, Witness};
use mata::nft::{Composition, CompositionError, DontCare, TapeWords};
use mata::{Level, Levels, Nfa, Nft, State, Symbol};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use crate::automata::tuple;
use crate::common::state;

const LETTERS: [u8; 2] = *b"ab";
const SEEDS: u64 = 1000;
const DEPTH: usize = 4;

fn random_letter(rng: &mut StdRng) -> Symbol {
    Symbol::from(LETTERS[rng.random_range(0..LETTERS.len())])
}

fn random_nfa(rng: &mut StdRng, with_epsilon: bool) -> Nfa {
    let num_states = rng.random_range(1..=4u32);
    let mut nfa = Nfa::with_states(num_states as usize);
    nfa.initial.insert(0);
    nfa.finals = nfa.states().filter(|_| rng.random_bool(0.35)).collect();

    for _ in 0..rng.random_range(0..=7) {
        let symbol = if with_epsilon && rng.random_bool(0.15) {
            Symbol::EPSILON
        } else {
            random_letter(rng)
        };

        let source = rng.random_range(0..num_states);
        let target = rng.random_range(0..num_states);
        nfa.delta.insert(state(source), symbol, state(target));
    }

    nfa
}

fn random_nft(rng: &mut StdRng) -> Nft {
    let mut nfa = Nfa::with_states(rng.random_range(1..=3));
    let states: Vec<State> = nfa.states().collect();
    nfa.initial.insert(states[0]);
    nfa.finals = nfa.states().filter(|_| rng.random_bool(0.4)).collect();
    let levels = Levels::new(2, states.iter().map(|_| Level::ZERO));
    let mut nft = Nft::new(nfa, levels).expect("2 levels");

    for _ in 0..rng.random_range(0..=5) {
        let symbols = [random_letter(rng), random_letter(rng)];
        let source = states[rng.random_range(0..states.len())];
        let target = states[rng.random_range(0..states.len())];
        nft.insert_transition(source, symbols, target)
            .expect("a transition of the NFT");
    }

    nft
}

fn sigma() -> [Symbol; 2] {
    LETTERS.map(Symbol::from)
}

/// The words that `nft` relates on its other tape to those of `language` on the tape of `level`.
fn image(nft: &Nft, language: &Nfa, level: Level) -> Result<Nft, CompositionError> {
    let words = Nft::from_nfa(language, 1, None).expect("1 level");
    words.compose_with(nft, Composition::new(&[Level::ZERO], &[level]))
}

fn options() -> Options {
    Options::new().alphabet(LETTERS)
}

fn mata_word(witness: &Witness, tape: usize) -> Vec<Symbol> {
    let word = witness.tape(tape).expect("the tape exists");
    word.into_iter().map(Symbol::from).collect()
}

/// A random Boolean formula, and the same built eagerly by Mata (over epsilon-free copies).
fn boolean(rng: &mut StdRng, formula: &mut Formula, depth: usize) -> Result<(Term, Nfa), Error> {
    if depth == 0 || rng.random_bool(0.25) {
        let nfa = random_nfa(rng, true);
        let mut eager = nfa.clone();
        eager.remove_epsilon(Symbol::EPSILON);

        return Ok((formula.leaf(&nfa)?, eager));
    }

    match rng.random_range(0..4) {
        0 => {
            let (lhs, lhs_eager) = boolean(rng, formula, depth - 1)?;
            let (rhs, rhs_eager) = boolean(rng, formula, depth - 1)?;

            Ok((formula.union(lhs, rhs)?, lhs_eager.union(&rhs_eager)))
        }
        1 => {
            let (lhs, lhs_eager) = boolean(rng, formula, depth - 1)?;
            let (rhs, rhs_eager) = boolean(rng, formula, depth - 1)?;

            Ok((
                formula.intersection(lhs, rhs)?,
                lhs_eager.intersection(&rhs_eager).automaton,
            ))
        }
        2 => {
            let (operand, operand_eager) = boolean(rng, formula, depth - 1)?;

            Ok((
                formula.complement(operand)?,
                operand_eager.complement(sigma()),
            ))
        }
        _ => {
            let (operand, operand_eager) = boolean(rng, formula, depth - 1)?;
            Ok((formula.explicit(operand)?, operand_eager))
        }
    }
}

#[test]
fn boolean_combinations_agree_with_mata() -> Result<(), Error> {
    let mut empty = 0;

    for seed in 0..SEEDS {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut formula = Formula::new();
        let (root, eager) = boolean(&mut rng, &mut formula, DEPTH)?;

        let outcome = formula.check(root, &options())?;
        assert_eq!(outcome.is_empty(), eager.is_lang_empty(), "seed {seed}");
        if outcome.is_empty() {
            empty += 1;
        }

        if let Some(witness) = &outcome.witness {
            assert!(
                eager.accepts(mata_word(witness, 0)),
                "seed {seed}: {witness}"
            );
        }

        let mut materialized = Nft::try_from(&formula.materialize(root, &options())?)
            .expect("Mata holds every arity here");

        materialized.unwind_jumps(DontCare::Replace(&sigma()));
        assert!(
            materialized.automaton().is_equivalent_to(&eager),
            "seed {seed}: materialized"
        );
    }

    assert!(
        (SEEDS * 15 / 100..SEEDS * 85 / 100).contains(&empty),
        "{empty} of {SEEDS} empty"
    );

    Ok(())
}

#[test]
fn transducer_operations_agree_with_mata() -> Result<(), Box<dyn std::error::Error>> {
    let mut queries: u64 = 0;
    let mut empty = 0;

    for seed in 0..SEEDS {
        let mut rng = StdRng::seed_from_u64(seed);
        let lhs = random_nft(&mut rng);
        let rhs = random_nft(&mut rng);
        let language = random_nfa(&mut rng, false);
        let mut formula = Formula::new();
        let lhs_leaf = formula.leaf(&lhs)?;
        let rhs_leaf = formula.leaf(&rhs)?;
        let language_leaf = formula.leaf(&language)?;

        let cases = [
            (
                "intersection",
                formula.intersection(lhs_leaf, rhs_leaf)?,
                lhs.intersection(&rhs)?.automaton,
            ),
            (
                "union",
                formula.union(lhs_leaf, rhs_leaf)?,
                lhs.union(&rhs)?,
            ),
            (
                "compose",
                formula.compose(lhs_leaf, rhs_leaf)?,
                lhs.compose(&rhs)?,
            ),
            (
                "post_image",
                formula.post_image(language_leaf, lhs_leaf)?,
                image(&lhs, &language, Level::ZERO)?,
            ),
            (
                "pre_image",
                formula.pre_image(language_leaf, lhs_leaf)?,
                image(&lhs, &language, Level::new(1))?,
            ),
        ];

        for (operation, term, eager) in cases {
            queries += 1;
            let witness = formula.find_word(term)?;
            assert_eq!(
                witness.is_none(),
                eager.is_lang_empty(),
                "seed {seed}: {operation}"
            );
            if witness.is_none() {
                empty += 1;
            }

            if let Some(witness) = witness {
                let words: Vec<Vec<Symbol>> = (0..witness.arity())
                    .map(|tape| mata_word(&witness, tape))
                    .collect();

                let tapes = (0..).map(Level::new).zip(&words);
                let tapes = tapes.fold(TapeWords::new(), |tapes, (level, word)| {
                    tapes.with_word(level, word)
                });
                assert!(
                    eager.accepts_with(&tapes),
                    "seed {seed}: {operation} {witness}"
                );
            }
        }
    }

    assert!(
        (queries * 15 / 100..queries * 85 / 100).contains(&empty),
        "{empty} of {queries} empty"
    );

    Ok(())
}

#[test]
fn transducer_epsilon_is_padding() -> Result<(), Box<dyn std::error::Error>> {
    // For {(a, ε)}, Mata pads the shorter word, and lock step reads (a, ε) in one step.
    let relation = tuple(&[Symbol::from(b'a'), Symbol::EPSILON]);

    let mut formula = Formula::new();
    let leaf = formula.leaf(&relation)?;
    let witness = formula.find_word(leaf)?.expect("the relation is not empty");

    let steps: Vec<&[mata::lazy::Symbol]> = witness.steps().collect();
    assert_eq!(
        steps,
        [[mata::lazy::Symbol::from(b'a'), mata::lazy::Symbol::EPSILON]]
    );

    Ok(())
}
