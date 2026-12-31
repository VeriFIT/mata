//! Explicit nodes give the same answers, and their budgets, cache across queries and statistics work.

use mata::Nfa;
use mata::lazy::{
    Automaton, Error, ExplicitOptions, Formula, Options, Symbol, Tape, Term, Witness,
};

use crate::common::nfa;

/// Words over {a, b} whose `n`-th letter from the end is `a`.
fn nth_from_end(n: u32) -> Nfa {
    let [a, b] = b"ab".map(mata::Symbol::from);
    let mut moves = vec![(0, a, 0), (0, b, 0), (0, a, 1)];
    moves.extend((1..n).flat_map(|state| [a, b].map(|symbol| (state, symbol, state + 1))));

    nfa(n + 1, &[0], &[n], &moves)
}

struct Setup {
    formula: Formula,
    /// The words whose 2nd letter from the end is a.
    second: Term,
    /// The words whose 2nd and 3rd letters from the end are a.
    both: Term,
    /// The words whose 2nd letter from the end is a, and the 3rd is not (or is missing).
    root: Term,
}

fn setup() -> Result<Setup, Error> {
    let mut formula = Formula::new();
    let third = formula.leaf(&nth_from_end(3))?;
    let second = formula.leaf(&nth_from_end(2))?;
    let both = formula.intersection(third, second)?;
    let not_both = formula.complement(both)?;
    let root = formula.intersection(not_both, second)?;

    Ok(Setup {
        formula,
        second,
        both,
        root,
    })
}

fn in_root(witness: &Witness) -> bool {
    let word = witness.tape(0).expect("one tape");
    let from_end = |n: usize| word.len().checked_sub(n).map(|index| word[index]);
    let a = Symbol::from(b'a');

    from_end(2) == Some(a) && from_end(3) != Some(a)
}

#[test]
fn explicit_wrapper_keeps_the_answer() -> Result<(), Error> {
    let Setup {
        mut formula,
        second,
        both,
        root,
    } = setup()?;
    let witness = formula.find_word(root)?.expect("root is not empty");
    assert!(in_root(&witness));

    let explicit = formula.explicit(both)?;
    let not_explicit = formula.complement(explicit)?;
    let root = formula.intersection(not_explicit, second)?;
    let outcome = formula.check(root, &Options::new())?;
    let witness = outcome.witness.as_ref().expect("root is not empty");
    assert!(in_root(witness));

    let [materialized] = outcome.stats.explicit.as_slice() else {
        panic!("one explicit node: {:?}", outcome.stats.explicit)
    };

    assert_eq!(materialized.term, explicit);
    assert!(!materialized.cached);
    assert!(!materialized.lazy);
    assert!(materialized.states > 0);

    Ok(())
}

#[test]
fn explicit_nodes_are_reused_by_later_queries() -> Result<(), Error> {
    let Setup {
        formula,
        both,
        root,
        ..
    } = setup()?;

    let options = Options::new().explicit(both);

    let first = formula.check(root, &options)?;
    let second = formula.check(root, &options)?;
    assert!(!first.stats.explicit[0].cached);
    assert!(second.stats.explicit[0].cached);
    assert_eq!(first.is_empty(), second.is_empty());

    // Another alphabet gives another complement, so the cache does not apply.
    let wider = formula.check(root, &options.clone().alphabet(*b"c"))?;
    assert!(!wider.stats.explicit[0].cached);

    formula.clear_cache();
    assert!(!formula.check(root, &options)?.stats.explicit[0].cached);

    Ok(())
}

#[test]
fn explicit_nodes_over_budget_stay_lazy() -> Result<(), Error> {
    let Setup {
        mut formula,
        second,
        both,
        ..
    } = setup()?;

    let small = formula.explicit_with(both, ExplicitOptions::new().max_states(2))?;
    let not_small = formula.complement(small)?;
    let root = formula.intersection(not_small, second)?;

    let outcome = formula.check(root, &Options::new())?;
    assert!(outcome.stats.explicit[0].lazy);
    assert!(in_root(&outcome.witness.expect("root is not empty")));

    Ok(())
}

#[test]
fn an_outer_explicit_node_materializes_an_inner_one_over_budget() -> Result<(), Error> {
    let Setup {
        mut formula,
        second,
        both,
        ..
    } = setup()?;

    let inner = formula.explicit_with(both, ExplicitOptions::new().max_states(0))?;
    let outer = formula.explicit(inner)?;
    let not_outer = formula.complement(outer)?;
    let root = formula.intersection(not_outer, second)?;

    let outcome = formula.check(root, &Options::new())?;
    assert!(in_root(
        outcome.witness.as_ref().expect("root is not empty")
    ));
    let [lazy, materialized] = outcome.stats.explicit.as_slice() else {
        panic!("two explicit nodes: {:?}", outcome.stats.explicit)
    };

    assert_eq!((lazy.term, lazy.lazy), (inner, true));
    assert_eq!((materialized.term, materialized.lazy), (outer, false));

    Ok(())
}

#[test]
fn explicit_complement_and_nested_explicit_nodes() -> Result<(), Error> {
    let Setup {
        mut formula,
        second,
        both,
        root,
    } = setup()?;
    let expected = formula.is_empty(root)?;

    let inner = formula.explicit(both)?;
    let not_inner = formula.complement(inner)?;
    let outer = formula.explicit(not_inner)?;
    let nested = formula.intersection(outer, second)?;

    let outcome = formula.check(nested, &Options::new())?;
    assert_eq!(outcome.is_empty(), expected);
    assert_eq!(outcome.stats.explicit.len(), 2);

    Ok(())
}

/// The relation (a, a)*.
struct SameA;

impl Automaton for SameA {
    type State = ();

    fn arity(&self) -> usize {
        2
    }

    fn initial_states(&self) -> impl IntoIterator<Item = ()> {
        [()]
    }

    fn is_final(&self, (): ()) -> bool {
        true
    }

    fn for_each_move(&self, (): (), mut visit: impl FnMut(&[Symbol], ())) {
        let a = Symbol::from(b'a');

        visit(&[a, a], ());
    }
}

#[test]
fn the_cache_keeps_the_alphabet_of_each_tape() -> Result<(), Error> {
    let mut formula = Formula::new();
    let same = formula.leaf(&SameA)?;
    let complement = formula.complement(same)?;
    let root = formula.explicit(complement)?;

    // The second query swaps the alphabets of the first, so it cannot reuse its automaton.
    for (first, second) in [(*b"ab", *b"ac"), (*b"ac", *b"ab")] {
        let options = Options::new()
            .tape_alphabet(0, first)
            .tape_alphabet(1, second);

        let witness = formula
            .check(root, &options)?
            .witness
            .expect("the complement of (a, a)* is not empty");

        for (tape, alphabet) in [(0, first), (1, second)] {
            let alphabet = alphabet.map(Symbol::from);
            let word = witness.tape(tape).expect("two tapes");
            assert!(
                word.iter().all(|symbol| alphabet.contains(symbol)),
                "{word:?} on tape {tape}"
            );
        }
    }

    Ok(())
}

/// The relation (a, b)*.
struct ABStar;

impl Automaton for ABStar {
    type State = ();

    fn arity(&self) -> usize {
        2
    }

    fn initial_states(&self) -> impl IntoIterator<Item = ()> {
        [()]
    }

    fn is_final(&self, (): ()) -> bool {
        true
    }

    fn for_each_move(&self, (): (), mut visit: impl FnMut(&[Symbol], ())) {
        visit(&[Symbol::from(b'a'), Symbol::from(b'b')], ());
    }
}

/// The language {a}.
struct JustA;

impl Automaton for JustA {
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
            visit(&[Symbol::from(b'a')], true);
        }
    }
}

#[test]
fn the_cache_sees_the_tapes_hidden_in_a_nested_explicit_node() -> Result<(), Error> {
    let mut formula = Formula::new();
    let ab_star = formula.leaf(&ABStar)?;
    let not_ab_star = formula.complement(ab_star)?;
    let projected = formula.project(not_ab_star, &[0])?;
    let inner = formula.explicit(projected)?;
    let not_inner = formula.complement(inner)?;
    let outer = formula.explicit(not_inner)?;
    let just_a = formula.leaf(&JustA)?;
    let left = formula.intersection(outer, just_a)?;
    let right = formula.project(ab_star, &[1])?;
    let product = formula.sync_product(left, right, &[], &[Tape::Lhs(0), Tape::Rhs(0)])?;

    // Without c the inner node is empty, so the outer one holds a.
    assert!(!formula.is_empty(product)?);

    // With c on the tape of b, the inner node holds a+, so the outer one is {ε} and the product is empty.
    let with_c = Options::new().tape_alphabet(1, *b"c");
    assert!(formula.check(product, &with_c)?.is_empty());

    Ok(())
}

/// The language a*.
struct AStar;

impl Automaton for AStar {
    type State = ();

    fn arity(&self) -> usize {
        1
    }

    fn initial_states(&self) -> impl IntoIterator<Item = ()> {
        [()]
    }

    fn is_final(&self, (): ()) -> bool {
        true
    }

    fn for_each_move(&self, (): (), mut visit: impl FnMut(&[Symbol], ())) {
        visit(&[Symbol::from(b'a')], ());
    }
}

#[test]
fn deeply_nested_explicit_nodes_are_built_and_reused() -> Result<(), Error> {
    const DEPTH: usize = 10_000;

    let mut formula = Formula::new();
    let mut term = formula.leaf(&AStar)?;
    for _ in 0..DEPTH {
        let complement = formula.complement(term)?;
        term = formula.explicit(complement)?;
    }

    // An even number of complements over {a} gives a* back.
    let first = formula.check(term, &Options::new())?;
    assert!(!first.is_empty());
    assert_eq!(first.stats.explicit.len(), DEPTH);

    let second = formula.check(term, &Options::new())?;
    assert!(second.stats.explicit.iter().all(|explicit| explicit.cached));

    Ok(())
}

#[test]
fn limits_stop_the_query() -> Result<(), Error> {
    let Setup { formula, root, .. } = setup()?;

    let stopped = formula.check(root, &Options::new().max_states(3));
    assert!(
        matches!(&stopped, Err(Error::StateLimit { max_states: 3, stats, .. }) if stats.macrostates > 3),
        "{stopped:?}"
    );
    formula.check(root, &Options::new().max_states(10_000))?;

    Ok(())
}

#[test]
#[cfg_attr(
    target_os = "emscripten",
    ignore = "Rust's standard library for Emscripten cannot spawn threads"
)]
fn queries_run_in_parallel_on_one_formula() -> Result<(), Error> {
    const THREADS: usize = 4;

    fn assert_send_sync<T: Send + Sync>(_: &T) {}

    let Setup {
        formula,
        both,
        root,
        ..
    } = setup()?;

    assert_send_sync(&formula);
    let expected = formula.is_empty(root)?;

    std::thread::scope(|scope| {
        let formula = &formula;
        let handles: Vec<_> = (0..THREADS)
            .map(|index| {
                scope.spawn(move || {
                    let options = if index % 2 == 0 {
                        Options::new().explicit(both)
                    } else {
                        Options::new()
                    };

                    formula
                        .check(root, &options)
                        .map(|outcome| outcome.is_empty())
                })
            })
            .collect();

        for handle in handles {
            let answer = handle.join().expect("a query does not panic");
            assert_eq!(answer, Ok(expected));
        }
    });

    Ok(())
}
