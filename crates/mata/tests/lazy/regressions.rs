//! Semantic corner cases and inputs that once went wrong or did not scale.

use crate::automata::{nft, single, star, tuple};
use crate::common::nfa;
use mata::Nft;
use mata::Symbol;
use mata::lazy::{Error, ExplicitOptions, Formula, Options};

const A: Symbol = Symbol::new(b'a' as u32);
const B: Symbol = Symbol::new(b'b' as u32);

/// Epsilon transitions of an NFA are silent.
#[test]
fn epsilon_transitions_are_silent() -> Result<(), Error> {
    let mut formula = Formula::new();
    let eps_a = formula.leaf(&nfa(3, &[0], &[2], &[(0, Symbol::EPSILON, 1), (1, A, 2)]))?;
    let just_a = formula.leaf(&single(A))?;
    let both = formula.intersection(eps_a, just_a)?;
    let not_eps_a = formula.complement(eps_a)?;
    let rest = formula.intersection(not_eps_a, just_a)?;

    assert!(!formula.is_empty(both)?);
    assert!(formula.is_empty(rest)?);

    Ok(())
}

/// A complement matches wildcards against every symbol and never contains wildcards itself.
#[test]
fn complement_reads_dont_care_as_any_symbol() -> Result<(), Error> {
    let mut formula = Formula::new();
    let wild = formula.leaf(&tuple(&[Symbol::DONT_CARE, B]))?;
    let concrete = formula.leaf(&tuple(&[A, B]))?;
    let not_wild = formula.complement(wild)?;
    let inside = formula.intersection(not_wild, concrete)?;
    assert!(formula.is_empty(inside)?);

    let any = formula.leaf(&single(Symbol::DONT_CARE))?;
    let not_any = formula.complement(any)?;
    let contradiction = formula.intersection(any, not_any)?;
    let options = Options::new().alphabet([A, B]);
    assert!(formula.check(contradiction, &options)?.is_empty());

    Ok(())
}

/// The identity of a wildcard reads the same symbol on both tapes.
#[test]
fn identity_of_a_wildcard_is_diagonal() -> Result<(), Error> {
    let mut formula = Formula::new();
    let any = formula.leaf(&single(Symbol::DONT_CARE))?;
    let diagonal = formula.identity(any)?;
    let a_to_b = formula.leaf(&tuple(&[A, B]))?;
    let a_to_a = formula.leaf(&tuple(&[A, A]))?;
    let off = formula.intersection(diagonal, a_to_b)?;
    let on = formula.intersection(diagonal, a_to_a)?;

    assert!(formula.is_empty(off)?);
    assert!(!formula.is_empty(on)?);

    Ok(())
}

/// An identity or projection above a pruned product.
#[test]
fn projected_root_over_a_complemented_composition() -> Result<(), Error> {
    let mut formula = Formula::new();
    let language = formula.leaf(&single(A))?;
    let first = formula.leaf(&tuple(&[A, A]))?;
    let second = formula.leaf(&tuple(&[A, A]))?;
    let composed = formula.compose(first, second)?;
    let not_composed = formula.complement(composed)?;
    let id = formula.identity(language)?;
    let both = formula.intersection(id, not_composed)?;
    let projected = formula.project(both, &[0])?;

    assert!(formula.is_empty(projected)?);

    let wider = Options::new().alphabet(*b"ab");
    assert!(formula.check(projected, &wider)?.is_empty());

    Ok(())
}

/// Arities above 255.
#[test]
fn wide_transducers() -> Result<(), Error> {
    const ARITY: usize = 300;

    let mut formula = Formula::new();
    let leaf = formula.leaf(&tuple(&[A; ARITY]))?;
    let not_leaf = formula.complement(leaf)?;
    let none = formula.intersection(leaf, not_leaf)?;

    assert_eq!(formula.arity(leaf)?, ARITY);
    let witness = formula.find_word(leaf)?.expect("the relation is not empty");
    assert_eq!(witness.len(), 1);
    assert!(formula.is_empty(none)?);

    Ok(())
}

/// Deep formulas, and union chains (one union node, so linearly many macrostates).
#[test]
fn long_chains() -> Result<(), Error> {
    const LONG_CHAIN: u32 = 2000;
    const SHORT_CHAIN: u32 = 150;

    let mut formula = Formula::new();
    let mut unions = formula.leaf(&single(Symbol::new(0)))?;
    let mut short_unions = unions;
    let mut intersections = formula.leaf(&star(A))?;

    for index in 1..LONG_CHAIN {
        let leaf = formula.leaf(&single(Symbol::new(index)))?;
        unions = formula.union(unions, leaf)?;
        if index < SHORT_CHAIN {
            short_unions = formula.union(short_unions, leaf)?;
        }

        let a_star = formula.leaf(&star(A))?;
        intersections = formula.intersection(intersections, a_star)?;
    }

    let outcome = formula.check(unions, &Options::new())?;
    assert!(!outcome.is_empty());
    assert!(outcome.stats.macrostates < 2 * LONG_CHAIN as usize);

    let witness = formula
        .find_word(intersections)?
        .expect("every a* holds the empty word");

    assert!(witness.is_empty());

    let not_short = formula.complement(short_unions)?;
    let none = formula.intersection(short_unions, not_short)?;
    assert!(formula.is_empty(none)?);

    Ok(())
}

/// Chains of unions, built left-deep and right-deep, become one union without copying every prefix.
#[test]
fn union_chains_of_either_shape() -> Result<(), Error> {
    const CHAIN: u32 = 20_000;

    let mut formula = Formula::new();
    let leaves = (0..CHAIN)
        .map(|index| formula.leaf(&single(Symbol::new(index))))
        .collect::<Result<Vec<_>, _>>()?;

    let mut left_deep = leaves[0];
    let mut right_deep = leaves[0];
    for &leaf in &leaves[1..] {
        left_deep = formula.union(left_deep, leaf)?;
        right_deep = formula.union(leaf, right_deep)?;
    }

    for chain in [left_deep, right_deep] {
        let outcome = formula.check(chain, &Options::new())?;
        assert!(!outcome.is_empty());
        assert!(outcome.stats.macrostates < 2 * CHAIN as usize);
    }

    Ok(())
}

/// A complement ranks the members of its sets through the whole product below it. The lazy explicit node keeps the
/// complement above the product.
#[test]
#[cfg_attr(
    target_os = "emscripten",
    ignore = "wasm frames also use the JS engine's stack, which stacker cannot grow, so 20 000 nested nodes overflow it"
)]
fn complement_over_a_deep_product() -> Result<(), Error> {
    const DEPTH: usize = 20_000;
    const LENGTH: u32 = 300;

    // Two lines of states, each stepping to the next state of both lines, with the second line final.
    let moves: Vec<(u32, Symbol, u32)> = (0..LENGTH - 1)
        .flat_map(|step| {
            [step, LENGTH + step]
                .into_iter()
                .flat_map(move |source| [(source, A, step + 1), (source, A, LENGTH + step + 1)])
        })
        .collect();

    let finals: Vec<u32> = (LENGTH..2 * LENGTH).collect();
    let lines = nfa(2 * LENGTH, &[0], &finals, &moves);

    let mut formula = Formula::new();
    let mut product = formula.leaf(&star(A))?;
    for _ in 1..DEPTH {
        let a_star = formula.leaf(&star(A))?;
        product = formula.intersection(a_star, product)?;
    }

    let top = formula.leaf(&lines)?;
    let product = formula.intersection(top, product)?;
    let lazy = formula.explicit_with(product, ExplicitOptions::new().max_states(1))?;
    let complement = formula.complement(lazy)?;
    let lines = formula.leaf(&lines)?;
    let none = formula.intersection(complement, lines)?;
    let outcome = formula.check(none, &Options::new())?;
    assert!(outcome.is_empty());
    assert!(outcome.stats.explicit[0].lazy);

    Ok(())
}

/// Double complement drops padded words, as a complement has none.
#[test]
fn double_complement_of_padded_relation() -> Result<(), Error> {
    let mut formula = Formula::new();
    let leaf = formula.leaf(&tuple(&[A, Symbol::EPSILON]))?;
    let not_leaf = formula.complement(leaf)?;
    let twice = formula.complement(not_leaf)?;

    assert!(!formula.is_empty(leaf)?);
    assert!(formula.is_empty(twice)?);

    Ok(())
}

/// Mata's all-epsilon transitions are silent in a transducer too.
#[test]
fn all_epsilon_transducer_moves_are_silent() -> Result<(), Error> {
    let silent = [Symbol::EPSILON, Symbol::EPSILON];
    let mut formula = Formula::new();
    let leaf = formula.leaf(&nft(2, 3, &[0], &[2], &[(0, &[A, B], 1), (1, &silent, 2)]))?;
    let exact = formula.leaf(&tuple(&[A, B]))?;
    let both = formula.intersection(leaf, exact)?;

    assert!(!formula.is_empty(both)?);

    Ok(())
}

/// A transducer of 24 levels whose inner levels have two states each, every one joined to both of the next level
/// on `a`: 2^23 paths, but one move. Walking every path would visit the target 2^23 times.
#[test]
fn paths_through_the_levels_that_meet_again_are_walked_once()
-> Result<(), Box<dyn std::error::Error>> {
    const LEVELS: u32 = 24;
    let last = 2 * LEVELS - 1;
    // The pair of level `level`, as NFA states.
    let pair = |level: u32| [2 * level - 1, 2 * level];
    let mut moves = vec![(0, A, 1), (0, A, 2)];

    for level in 1..LEVELS - 1 {
        for source in pair(level) {
            moves.extend(pair(level + 1).map(|target| (source, A, target)));
        }
    }

    moves.extend(pair(LEVELS - 1).map(|source| (source, A, last)));
    let nft = Nft::from_interleaved(nfa(last + 1, &[0], &[last], &moves), LEVELS as usize)?;

    let start = nft.automaton().initial[0];
    let mut visits = 0;
    mata::lazy::Automaton::for_each_move(&nft, start, |tuple, _| {
        assert_eq!(tuple, [mata::lazy::Symbol::from(b'a'); LEVELS as usize]);
        visits += 1;
    });
    assert_eq!(
        visits, 2,
        "one visit from each state of the last inner level"
    );

    Ok(())
}
