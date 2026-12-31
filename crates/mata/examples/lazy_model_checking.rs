//! Regular model checking with an inductive invariant.
//!
//! The inputs are initial and unsafe configurations over Sigma, an abstract transition relation `delta` over Gamma, and
//! an interpretation `v` that relates words over Gamma to words over Sigma. In the proof rule, `!` is the complement,
//! `&` the intersection and `;` the composition.
//!
//! - `ind = !project_0(id(Gamma*) & (delta ; !v ; v^-1))`, the abstract states whose successors stay interpretable
//! - `preach = !(v^-1 ; id(ind) ; !v)`, the concrete states that all interpretations keep in `ind`
//! - the system is safe if `post(initial, preach) & unsafe` is empty, and otherwise the answer is unknown

use std::error::Error;
use std::time::Instant;

use mata::lazy::{Formula, Options, Term};
use mata::nft::InsertError;
use mata::{Alphabet, Nfa, Nft, Symbol};

/// The relation `{(x_1..x_n, y_1..y_n) | every (x_i, y_i) is in pairs}`.
fn letterwise(pairs: &[(Symbol, Symbol)]) -> Result<Nft, InsertError> {
    let mut nft = Nft::empty_word(2)?;
    for &(input, output) in pairs {
        nft.insert_transition(0, [input, output], 0)?;
    }

    Ok(nft)
}

/// The formula and its root, the unsafe configurations that may be reachable.
///
/// Sigma = {0, 1} and Gamma = {A, B} share `names`, so A and B get the symbols after 0 and 1. The symbols 0 and 1
/// have no names and print as numbers.
fn build(names: &mut Alphabet) -> Result<(Formula, Term), Box<dyn Error>> {
    let [zero, one] = [0, 1].map(Symbol::new);
    names.insert(zero)?;
    names.insert(one)?;
    let [a, b] = [names.insert_name("A")?, names.insert_name("B")?];

    // The relation delta takes A to B and B to B, and v reads A as 0 and B as 1.
    let delta = letterwise(&[(a, b), (b, b)])?;
    let v = letterwise(&[(a, zero), (b, one)])?;

    let mut formula = Formula::new();
    let initial = formula.leaf(&Nfa::from_word([one]))?;
    let unsafe_configurations = formula.leaf(&Nfa::from_word([zero]))?;
    let gamma_star = formula.leaf(&Nfa::sigma_star([a, b]))?;
    let delta = formula.leaf(&delta)?;
    let v = formula.leaf(&v)?;

    let not_v = formula.complement(v)?;
    let delta_not_v = formula.compose(delta, not_v)?;
    let conflicts = formula.compose_on(delta_not_v, v, &[(1, 1)])?;
    let id_gamma = formula.identity(gamma_star)?;
    let bad_pairs = formula.intersection(id_gamma, conflicts)?;
    let bad_sources = formula.project(bad_pairs, &[0])?;

    // Built explicitly, as it is small and saves work later. Without this line, the query is fully lazy.
    let bad_sources = formula.explicit(bad_sources)?;
    let ind = formula.complement(bad_sources)?;

    let id_ind = formula.identity(ind)?;
    let v_inverse_ind = formula.compose_on(v, id_ind, &[(0, 0)])?;
    let preach_bad = formula.compose(v_inverse_ind, not_v)?;
    let preach = formula.complement(preach_bad)?;

    let reachable = formula.post_image(initial, preach)?;
    let unsafe_reachable = formula.intersection(reachable, unsafe_configurations)?;

    Ok((formula, unsafe_reachable))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut names = Alphabet::new();
    let (formula, unsafe_reachable) = build(&mut names)?;

    // Up to here no automata work was done; the query explores what it needs.
    let start = Instant::now();
    let outcome = formula.check(unsafe_reachable, &Options::new())?;
    println!(
        "safe = {}, {} macrostates, {} explored, {} pruned, {:?}",
        outcome.is_empty(),
        outcome.stats.macrostates,
        outcome.stats.explored,
        outcome.stats.pruned,
        start.elapsed()
    );

    for node in &outcome.stats.explicit {
        println!(
            "  explicit node: {} states, {} transitions",
            node.states, node.transitions
        );
    }

    if let Some(witness) = outcome.witness {
        println!(
            "  reachable unsafe configuration: {}",
            witness.display_with(|symbol| names.name(symbol))
        );
    }

    Ok(())
}
