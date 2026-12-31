//! Mintermization of automata over vectors of bits.

use std::collections::{BTreeMap, BTreeSet};

use mata_core::bdd::{Bdd, BddError, BddManager};
use mata_core::mintermization::{MintermPartition, Mintermization, MintermizationError};
use mata_core::parser::{AlphabetKind, IntermediateAutomaton, Operand, OperandKind, Quotes};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use crate::random;

fn automata(text: &str) -> Vec<IntermediateAutomaton<'_>> {
    IntermediateAutomaton::parse_all(text, Quotes::Drop).unwrap()
}

/// The parts of transitions as `source symbol target`.
fn transitions(automaton: &IntermediateAutomaton<'_>) -> Vec<String> {
    automaton
        .transitions
        .iter()
        .map(|transition| {
            let (symbol, target) = transition.symbols_and_target().unwrap();
            format!("{} {symbol} {}", transition.source.token(), target.token())
        })
        .collect()
}

/// The functions of `formulas`, in this order.
fn functions(mintermization: &mut Mintermization, formulas: &[&str]) -> Result<Vec<Bdd>, BddError> {
    formulas
        .iter()
        .map(|formula| {
            let text = format!("@NFA-bits\nq0 {formula} & q1\n");
            let automata = automata(&text);
            let (symbols, _) = automata[0].transitions[0].symbols_and_target().unwrap();

            mintermization.formula(symbols)
        })
        .collect()
}

fn partition(formulas: &[&str]) -> Result<MintermPartition, BddError> {
    let mut mintermization = Mintermization::new();
    let sources = functions(&mut mintermization, formulas)?;

    mintermization.partition(&sources)
}

/// Checks that the minterms are disjoint, cover everything, and that each one lies in the sources that list it and
/// outside of the others.
fn check_partition(
    mintermization: &mut Mintermization,
    sources: &[Bdd],
    partition: &MintermPartition,
) -> Result<(), BddError> {
    let bdds = mintermization.bdds_mut();
    let mut union = Bdd::ZERO;
    for &minterm in &partition.minterms {
        assert!(!minterm.is_zero() && bdds.is_disjoint(union, minterm));
        union = bdds.or(union, minterm)?;
    }

    assert!(union.is_one());

    assert_eq!(partition.minterms_of_source.len(), sources.len());

    for (&source, listed) in sources.iter().zip(&partition.minterms_of_source) {
        assert!(listed.is_sorted());

        for (index, &minterm) in partition.minterms.iter().enumerate() {
            if listed.contains(&index) {
                assert!(bdds.is_subset(minterm, source));
            } else {
                assert!(bdds.is_disjoint(minterm, source));
            }
        }
    }

    Ok(())
}

#[test]
fn formulas() -> Result<(), BddError> {
    let mut mintermization = Mintermization::new();
    let bdds = functions(
        &mut mintermization,
        &[
            "a",
            "(a1 | !a2)",
            "((a1 | !a2) | (!a1 & a3 | (a4 & !a2)))",
            "!(!a1 & a2)",
            "\\true",
            "\\false",
        ],
    )?;
    assert_eq!(bdds[1], bdds[3]);
    assert_eq!((bdds[4], bdds[5]), (Bdd::ONE, Bdd::ZERO));

    let bdds_of = mintermization.bdds_mut();
    assert_eq!(bdds_of.num_nodes(bdds[0]), 2);
    assert_eq!(bdds_of.num_nodes(bdds[1]), 3);
    assert_eq!(bdds_of.num_nodes(bdds[2]), 4);

    // The variables are a, a1, a2, a3 and a4.
    assert!(bdds_of.is_satisfied(bdds[2], &[false; 5]));
    assert!(!bdds_of.is_satisfied(bdds[2], &[false, false, true, false, false]));

    Ok(())
}

#[test]
fn minterms_of_values() -> Result<(), BddError> {
    let mut bdds = BddManager::new();
    let [a, b, c] = [bdds.new_var()?, bdds.new_var()?, bdds.new_var()?];
    let sources = [bdds.or(a, b)?, bdds.and(!b, c)?, c];
    let partition = MintermPartition::new(&mut bdds, &sources)?;

    for bits in 0..8 {
        let values = [0, 1, 2].map(|bit| bits >> bit & 1 == 1);
        let minterm = partition.minterm_of(&bdds, &values).unwrap();

        for (&source, minterms) in sources.iter().zip(&partition.minterms_of_source) {
            assert_eq!(
                minterms.contains(&minterm),
                bdds.is_satisfied(source, &values)
            );
        }
    }

    // The values that are missing are false.
    assert_eq!(
        partition.minterm_of(&bdds, &[true]),
        partition.minterm_of(&bdds, &[true, false, false])
    );
    assert_eq!(MintermPartition::default().minterm_of(&bdds, &[]), None);

    Ok(())
}

#[test]
fn partitions() -> Result<(), BddError> {
    for (formulas, num_minterms, minterms_of_source) in [
        (vec![], 1, vec![]),
        (vec!["a1", "a2"], 4, vec![vec![0, 1], vec![0, 2]]),
        (vec!["a1", "a1"], 2, vec![vec![0], vec![0]]),
        (vec!["(a1 & a2)", "a1"], 3, vec![vec![0], vec![0, 1]]),
        (vec!["a1", "!a1"], 2, vec![vec![0], vec![1]]),
        (vec!["(a1 | a2)", "(a1 & a4)"], 3, vec![vec![0, 1], vec![0]]),
        (
            vec!["\\true", "\\false", "a1"],
            2,
            vec![vec![0, 1], vec![], vec![0]],
        ),
        (
            vec!["(a1 | a2)", "(a1 | a3)", "(a2 | a3)", "(a1 & a2)"],
            6,
            vec![
                vec![0, 1, 2, 3],
                vec![0, 1, 2, 4],
                vec![0, 1, 3, 4],
                vec![0],
            ],
        ),
    ] {
        let partition = partition(&formulas)?;
        assert_eq!(partition.minterms.len(), num_minterms, "{formulas:?}");
        assert_eq!(
            partition.minterms_of_source, minterms_of_source,
            "{formulas:?}"
        );
    }

    Ok(())
}

/// Every set of the symbols is a minterm.
#[test]
fn too_many_minterms() -> Result<(), BddError> {
    for (num_symbols, max_nodes, num_minterms) in
        [(8, 2000, Some(256)), (8, 200, None), (40, 2000, None)]
    {
        let mut mintermization = Mintermization::new().with_max_nodes(max_nodes);
        let sources = (0..num_symbols)
            .map(|symbol| mintermization.symbol(symbol.to_string()))
            .collect::<Result<Vec<_>, _>>()?;

        let partition = mintermization.partition(&sources);
        let expected = num_minterms.ok_or(BddError::TooManyNodes { max_nodes });
        assert_eq!(
            partition.map(|partition| partition.minterms.len()),
            expected
        );
    }

    Ok(())
}

/// The functions have ten minterms in total, but no diagram has more than two nodes.
#[test]
fn too_many_minterms_of_equal_functions() -> Result<(), BddError> {
    let partition = |max_nodes| {
        let mut mintermization = Mintermization::new().with_max_nodes(max_nodes);
        let symbol = mintermization.symbol("1")?;

        mintermization.partition(&[symbol; 10])
    };

    assert_eq!(partition(10)?.minterms.len(), 2);

    let error = partition(9).unwrap_err();
    assert_eq!(error, BddError::TooManyMinterms { max_minterms: 9 });
    assert_eq!(
        error.to_string(),
        "the Boolean functions have more than 9 minterms in total"
    );

    Ok(())
}

/// The diagram has a node for every set of the symbols that come first in the order of the variables.
#[test]
fn formula_with_many_nodes() {
    let first = (0..80).map(|symbol| format!("a{symbol}"));
    let pairs = (0..40).map(|symbol| format!("(a{symbol} & a{})", symbol + 40));
    let [first, pairs] = [first.collect::<Vec<_>>(), pairs.collect()];
    let formulas = [first.join(" & "), pairs.join(" | ")].map(|formula| format!("({formula})"));

    let max_nodes = 10_000;
    let mut mintermization = Mintermization::new().with_max_nodes(max_nodes);
    assert!(functions(&mut mintermization, &[&formulas[0]]).is_ok());
    assert_eq!(
        functions(&mut mintermization, &[&formulas[1]]),
        Err(BddError::TooManyNodes { max_nodes })
    );
}

/// Source `i` is the union of the vectors with the values `i` and `i + 1`. The minterms are then these vectors and
/// the rest, and each source has two of them.
#[test]
fn many_sources() -> Result<(), BddError> {
    const NUM_BITS: usize = 7;

    for num_sources in [2, 63, 64, 65, 127] {
        let mut mintermization = Mintermization::new();
        let variables = (0..NUM_BITS)
            .map(|bit| mintermization.symbol(bit.to_string()))
            .collect::<Result<Vec<_>, _>>()?;

        let bdds = mintermization.bdds_mut();
        let vectors = (0..=num_sources)
            .map(|value| {
                let mut bits = variables.iter().enumerate();
                bits.try_fold(Bdd::ONE, |vector, (bit, &variable)| {
                    let is_set = value >> bit & 1 == 1;
                    bdds.and(vector, if is_set { variable } else { !variable })
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let sources = vectors
            .array_windows()
            .map(|&[lhs, rhs]| bdds.or(lhs, rhs))
            .collect::<Result<Vec<_>, _>>()?;

        let partition = mintermization.partition(&sources)?;
        let has_rest = num_sources + 1 < 1 << NUM_BITS;
        assert_eq!(
            partition.minterms.len(),
            num_sources + 1 + usize::from(has_rest)
        );
        assert!(
            partition
                .minterms_of_source
                .iter()
                .all(|minterms| minterms.len() == 2)
        );
        check_partition(&mut mintermization, &sources, &partition)?;
    }

    Ok(())
}

#[test]
fn order_of_transitions() -> Result<(), MintermizationError> {
    let text = "@NFA-bits\n%States-enum q r s t\n%Alphabet-auto\n%Initial q\n%Final q | r\n\
        q (a1 | a2) r\ns (a3 & a4) t\nr a1 & !a1 q\n@NFA-bits\n%States-enum q r\n%Alphabet-auto\n\
        %Initial q\n%Final q | r\nq (a1 & a4) r\n";
    let automata = automata(text);
    let mintermized = Mintermization::new().mintermize_all(&automata)?;
    assert_eq!(
        transitions(&mintermized[0]),
        [
            "q 0 r", "q 1 r", "q 2 r", "q 3 r", "s 0 t", "s 1 t", "s 4 t"
        ]
    );
    assert_eq!(transitions(&mintermized[1]), ["q 0 r", "q 2 r"]);

    let mintermized = Mintermization::new().mintermize(&automata[0])?;
    assert_eq!(
        transitions(&mintermized),
        ["q 0 r", "q 1 r", "s 0 t", "s 2 t"]
    );

    let none: [IntermediateAutomaton<'_>; 0] = [];
    assert_eq!(Mintermization::new().mintermize_all(&none)?.len(), 0);

    Ok(())
}

#[test]
fn constants() -> Result<(), MintermizationError> {
    let text = "@NFA-bits\n%States-enum q r s\n%Alphabet-auto\n%Initial q\n%Final r\n\
        q \\true r\nr a1 & a2 s\ns \\false s\n";
    let mintermized = Mintermization::new().mintermize(&automata(text)[0])?;
    assert_eq!(transitions(&mintermized), ["q 0 r", "q 1 r", "r 0 s"]);

    Ok(())
}

/// The marked symbol `a\true` has the name of a constant.
#[test]
fn symbols_named_as_constants() -> Result<(), MintermizationError> {
    let marked = "@NFA-bits\n%Alphabet-marked\nq0 a\\true q1\nq0 !a\\true q2\n";
    let mut reused = Mintermization::new();
    let constant = automata("@NFA-bits\n%Alphabet-auto\nq0 \\true q1\n");
    assert_eq!(transitions(&reused.mintermize(&constant[0])?), ["q0 0 q1"]);
    assert_eq!(
        transitions(&reused.mintermize(&automata(marked)[0])?),
        ["q0 0 q1", "q0 1 q2"]
    );

    // No vector satisfies the last formula.
    let both = format!("{marked}q0 \\true q1\nq0 !\\true q3\n");
    assert_eq!(
        transitions(&Mintermization::new().mintermize(&automata(&both)[0])?),
        ["q0 0 q1", "q0 1 q2", "q0 0 q1", "q0 1 q1"]
    );

    Ok(())
}

#[test]
fn other_fields() -> Result<(), MintermizationError> {
    let text = "@NFA-bits\n%States-enum q r\n%Alphabet-enum a1 a2\n%Nodes-enum n1 n2\n%Initial q r\n\
        %Final r q\nq (a1 | a2) r\n";
    let automaton = automata(text).remove(0);
    let mintermized = Mintermization::new().mintermize(&automaton)?;
    assert_eq!(mintermized.kind, automaton.kind);
    assert_eq!(mintermized.alphabet, AlphabetKind::Explicit);
    assert_eq!(mintermized.namings, automaton.namings);
    assert_eq!(mintermized.initial_formula, automaton.initial_formula);
    assert_eq!(mintermized.final_formula, automaton.final_formula);

    let (symbol, target) = mintermized.transitions[0].symbols_and_target().unwrap();
    assert_eq!(
        symbol.as_operand().map(Operand::kind),
        Some(OperandKind::Symbol)
    );
    assert_eq!(
        target,
        automaton.transitions[0].symbols_and_target().unwrap().1
    );

    Ok(())
}

#[test]
fn reused_value() -> Result<(), MintermizationError> {
    let first = "@NFA-bits\n%Alphabet-auto\nq0 a1 & a2 q1\nq0 !a1 & a3 q1\nq1 a4 q1\n";
    let second = "@NFA-bits\n%Alphabet-auto\nq0 a5 q1\nq0 a1 & !a1 q1\n";
    let mut reused = Mintermization::new();

    for _ in 0..3 {
        assert_eq!(reused.mintermize(&automata(first)[0])?.transitions.len(), 7);
        assert_eq!(
            transitions(&reused.mintermize(&automata(second)[0])?),
            ["q0 0 q1"]
        );
    }

    Ok(())
}

#[test]
fn rollback() -> Result<(), BddError> {
    let mut mintermization = Mintermization::new();
    let kept = mintermization.symbol("1")?;
    let checkpoint = mintermization.checkpoint();
    let forgotten = mintermization.symbol("2")?;
    let formula = functions(&mut mintermization, &["(a1 | a2)"])?;

    mintermization.rollback(checkpoint);
    assert_eq!(mintermization.symbol("1")?, kept);
    assert_ne!(mintermization.symbol("2")?, forgotten);
    assert_ne!(functions(&mut mintermization, &["(a1 | a2)"])?, formula);

    Ok(())
}

#[test]
fn deep_formulas() -> Result<(), MintermizationError> {
    const DEPTH: usize = 100_000;

    let negations = "!".repeat(DEPTH);
    let conjunctions = "(a1 & ".repeat(DEPTH);
    let closing = ")".repeat(DEPTH);
    let text = format!(
        "@NFA-bits\n%Alphabet-auto\nq0 {negations}a1 q1\nq0 {conjunctions}a1{closing} q1\nq0 !a1 q2\n"
    );
    let mintermized = Mintermization::new().mintermize(&automata(&text)[0])?;
    assert_eq!(transitions(&mintermized), ["q0 0 q1", "q0 0 q1", "q0 1 q2"]);

    Ok(())
}

#[test]
fn unsupported() {
    let error = |text: &str| {
        Mintermization::new()
            .mintermize(&automata(text)[0])
            .unwrap_err()
            .to_string()
    };
    let message = "We currently support mintermization only for NFA with bitvectors";
    assert_eq!(error("@NFA\nq0 a q1\n"), message);
    assert_eq!(error("@NFT-bits\nq0 a1 q1\n"), message);
    assert_eq!(
        error("@NFA-bits\nq0 a1 q1\nq7 a1 | a2 & q1\n"),
        "Malformed transition from 'q7': expected a symbol formula and a target state"
    );
}

/// Every vector takes the same transitions before and after, where the minterms are the classes of vectors that take
/// the same ones.
#[test]
fn random_automata() -> Result<(), MintermizationError> {
    const SYMBOLS: [(&str, u16); 6] = [
        ("a1", 0xAAAA),
        ("a2", 0xCCCC),
        ("a3", 0xF0F0),
        ("a4", 0xFF00),
        ("\\true", 0xFFFF),
        ("\\false", 0),
    ];

    for seed in 0..300 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let formulas = (0..rng.random_range(1..8))
            .map(|_| random::formula(&mut rng, &SYMBOLS, 3))
            .collect::<Vec<_>>();

        let text = formulas
            .iter()
            .enumerate()
            .fold("@NFA-bits\n".to_owned(), |text, (index, (formula, _))| {
                text + &format!("q0 ({formula}) q{index}\n")
            });

        let mut targets_of_symbol = BTreeMap::<String, BTreeSet<usize>>::new();
        let mintermized = Mintermization::new().mintermize(&automata(&text)[0])?;

        for transition in &mintermized.transitions {
            let (symbol, target) = transition.symbols_and_target().unwrap();
            let targets = targets_of_symbol.entry(symbol.to_string()).or_default();
            assert!(targets.insert(target.name().parse().unwrap()), "{text}");
        }

        let expected = (0..16)
            .map(|vector| {
                formulas
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, values))| values >> vector & 1 == 1)
                    .map(|(index, _)| index)
                    .collect::<BTreeSet<_>>()
            })
            .filter(|targets| !targets.is_empty())
            .collect::<BTreeSet<_>>();

        assert_eq!(targets_of_symbol.len(), expected.len(), "{text}");
        assert_eq!(
            targets_of_symbol.into_values().collect::<BTreeSet<_>>(),
            expected,
            "{text}"
        );
    }

    Ok(())
}
