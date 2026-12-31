//! Reading NFAs over vectors of bits that share their minterms.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use mata_core::alphabet::Numbers;
use mata_core::nfa::{BitvectorReader, Route};
use mata_core::parser::{IntermediateAutomaton, Named, ParseError, Quotes};
use mata_core::{Nfa, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use crate::random;

/// The bits with their values in the eight vectors of three bits, twice, which are the bits of a number.
const BITS: [(&str, u16); 3] = [("a0", 0xAAAA), ("a1", 0xCCCC), ("ax", 0xF0F0)];

/// The number of the automaton, the source and the target of a transition.
type Edge = (usize, String, String);

fn read(texts: &[&str]) -> Result<(Vec<Route>, Vec<Named<Nfa>>), ParseError> {
    let mut reader = BitvectorReader::new();
    let routes = texts
        .iter()
        .map(|text| reader.add(text, Quotes::Drop))
        .collect::<Result<_, _>>()?;

    Ok((routes, reader.build(&mut Numbers)?))
}

fn names(automaton: &Named<Nfa>) -> BTreeMap<State, String> {
    automaton
        .names
        .iter()
        .map(|(name, state)| (state, name.into_owned()))
        .collect()
}

/// The names of `states` in ascending order.
fn listed(automaton: &Named<Nfa>, states: &[State]) -> Vec<String> {
    let names = names(automaton);
    let mut listed = states
        .iter()
        .map(|state| names[state].clone())
        .collect::<Vec<_>>();

    listed.sort_unstable();

    listed
}

/// The sets of edges that the symbols take.
fn edges(automata: &[Named<Nfa>]) -> BTreeSet<BTreeSet<Edge>> {
    let mut edges = BTreeMap::<Symbol, BTreeSet<Edge>>::new();

    for (index, named) in automata.iter().enumerate() {
        let names = names(named);

        for transition in named.automaton.delta.transitions() {
            let [source, target] =
                [transition.source, transition.target].map(|state| names[&state].clone());
            edges
                .entry(transition.symbol)
                .or_default()
                .insert((index, source, target));
        }
    }

    edges.into_values().collect()
}

#[test]
fn random_automata() -> Result<(), ParseError> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut routes = BTreeMap::new();

    for _ in 0..500 {
        let mut taken = vec![BTreeSet::<Edge>::new(); 8];
        let mut texts = Vec::new();

        for index in 0..rng.random_range(1..4) {
            let mut text = "@NFA-bits\n%Initial q0\n%Final q1\n".to_owned();

            for _ in 0..rng.random_range(0..6) {
                let [source, target] = [0; 2].map(|_| rng.random_range(0..4).to_string());
                let (formula, values) = random::formula(&mut rng, &BITS, 3);
                let separator = ["", "& "].choose(&mut rng).unwrap();
                writeln!(text, "q{source} ({formula}) {separator}q{target}").unwrap();

                for (vector, taken) in taken.iter_mut().enumerate() {
                    if values >> vector & 1 == 1 {
                        taken.insert((index, source.clone(), target.clone()));
                    }
                }
            }

            texts.push(text);
        }

        let texts = texts.iter().map(String::as_str).collect::<Vec<_>>();
        let (read_routes, automata) = read(&texts)?;
        let expected = taken
            .into_iter()
            .filter(|edges| !edges.is_empty())
            .collect::<BTreeSet<_>>();

        assert_eq!(edges(&automata), expected, "{texts:#?}");

        for route in read_routes {
            *routes.entry(route == Route::Fast).or_insert(0) += 1;
        }
    }

    assert!(routes[&true] > 200 && routes[&false] > 200, "{routes:?}");

    Ok(())
}

/// Reads the only automaton in `text` without the fast reader.
fn read_general(text: &str) -> Result<Vec<Named<Nfa>>, ParseError> {
    let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop)?;
    let mut reader = BitvectorReader::new();
    reader.add_automaton(&automata[0])?;

    reader.build(&mut Numbers)
}

/// Checks that `automata` are what the general reader makes of `text`.
#[track_caller]
fn assert_same_as_general(automata: &[Named<Nfa>], text: &str) {
    let expected = read_general(text).unwrap_or_else(|error| panic!("{error}: {text}"));
    assert_eq!(edges(automata), edges(&expected), "{text}");

    let [found, expected] = [&automata[0], &expected[0]];
    assert_eq!(names(found), names(expected), "{text}");
    assert_eq!(found.automaton.initial, expected.automaton.initial);
    assert_eq!(found.automaton.finals, expected.automaton.finals);
}

/// The route depends on the form of the text, and what is read does not.
#[test]
fn routes() -> Result<(), ParseError> {
    let bodies = [
        "%Initial q0\n%Final q1\nq0 a0 q1\n",
        "%Final !q0 & !q1\nq0 a0 q1\n",
        "%Final \\true\nq0 a0 q1\n",
        "%Final \\false\nq0 a0 q1\n",
        "%States-marked\n%Initial q0\nq0 a0 & (a1) q1\n",
        "%Foo x | y\n%Initial q0\nq0 a0 q1\n",
        "%Initial q0 | q1\nq0 a0 q1\n",
        "%Initial q0\n%Initial q1\nq0 a0 q1\n",
        "%Final q0 | q1\nq0 a0 q1\n",
        "%Final !q0 & (!q1)\nq0 a0 q1\n",
        "%States-enum q0 q1\nq0 a0 q1\n",
        "q0 a0 & q1\n",
        "q0 \"a0\" q1\n",
        "q0 a0 \"q1\"\n",
        "q0 a0 q1\n%Final q1\n",
    ];

    let mut routes = Vec::new();

    for body in bodies {
        let text = format!("@NFA-bits\n{body}");
        let (route, automata) = read(&[&text])?;
        assert_same_as_general(&automata, &text);
        routes.extend(route);
    }

    // The first text is of the most common form.
    assert_eq!(routes[0], Route::Fast);
    assert!(routes.contains(&Route::General));

    Ok(())
}

/// Lines with any names, where the same formulas come again and again. The general reader reads whatever the fast one
/// takes, and in the same way.
#[test]
fn unusual_lines() -> Result<(), ParseError> {
    const NAMINGS: [&str; 5] = [
        "",
        "%States-auto\n%Alphabet-auto\n%Nodes-auto\n",
        "%States-auto\n%Alphabet-auto\n%Nodes-auto\n%States-marked\n",
        "%Alphabet-marked\n%Nodes-marked\n",
        "%States-marked\n%Alphabet-auto\n",
    ];
    const FORMULAS: [&str; 6] = [
        "a0",
        "\\true",
        "\\false",
        "\\false &",
        "a0 & !a0",
        "(a0 | a1)",
    ];
    const NAMES: [&str; 9] = ["q0", "q1", "q", "a0", "n1", "0", "\\true", "(", "\"q1\""];

    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut num_fast = 0;

    for _ in 0..5000 {
        let mut text = format!("@NFA-bits\n{}", NAMINGS.choose(&mut rng).unwrap());

        for _ in 0..rng.random_range(1..4) {
            let formula = FORMULAS.choose(&mut rng).unwrap();
            let [source, target] = [(); 2].map(|()| NAMES.choose(&mut rng).unwrap());
            writeln!(text, "{source} {formula} {target}").unwrap();
        }

        let mut reader = BitvectorReader::new();

        if reader.add(&text, Quotes::Drop) == Ok(Route::Fast) {
            assert_same_as_general(&reader.build(&mut Numbers)?, &text);
            num_fast += 1;
        }
    }

    assert!(num_fast > 300, "{num_fast}");

    Ok(())
}

#[test]
fn final_states() -> Result<(), ParseError> {
    for (formula, expected) in [
        ("q0 q7", &["0", "7"][..]),
        ("q0 | q7", &["0", "7"]),
        ("!q0 & !q7", &["1", "2"]),
        ("!q0 & (!q7)", &["1", "2"]),
        ("!q0", &["1", "2"]),
        ("\\true", &["0", "1", "2"]),
        ("(\\true)", &["0", "1", "2"]),
        ("\\false", &[]),
    ] {
        let text = format!("@NFA-bits\n%Initial q0 q2\n%Final {formula}\nq0 a0 q1\n");
        let (_, automata) = read(&[&text])?;
        assert_eq!(
            listed(&automata[0], &automata[0].automaton.finals),
            expected
        );
        assert_eq!(
            listed(&automata[0], &automata[0].automaton.initial),
            ["0", "2"]
        );
    }

    Ok(())
}

#[test]
fn formulas_with_the_same_start() -> Result<(), ParseError> {
    let (_, automata) = read(&["@NFA-bits\nq0 a0 | a1 q1\nq0 a0 | a2 q2\n"])?;
    let expected = [&["1", "2"][..], &["1"], &["2"]].map(|targets| {
        targets
            .iter()
            .map(|&target| (0, "0".to_owned(), target.to_owned()))
            .collect()
    });
    assert_eq!(edges(&automata), expected.into());

    Ok(())
}

#[test]
fn transitions_that_no_vector_takes() -> Result<(), ParseError> {
    for separator in ["", "& "] {
        let text = format!("@NFA-bits\nq0 (a0 & !a0) {separator}q1\nq2 a0 {separator}q2\n");
        let (_, automata) = read(&[&text])?;
        assert_eq!(automata[0].automaton.delta.num_transitions(), 1);
        assert_eq!(automata[0].names.num_states(), 1);
    }

    Ok(())
}

/// A rejected text neither splits the minterms of the others nor leaves an automaton behind.
#[test]
fn rejected_texts() -> Result<(), ParseError> {
    let text = "@NFA-bits\nq0 a0 q1\n";
    let mut reader = BitvectorReader::new();
    reader.add(text, Quotes::Drop)?;

    for (rejected, message) in [
        (
            "@NFA-bits\nq0 a0 & a1 q1\nq0 a1 | a2 & q1\n",
            "Malformed transition from 'q0': expected a symbol formula and a target state",
        ),
        (
            "@NFA-bits\nq0 !a1 q1\nq0 a1 q1\n%Final !q0 | q1\n",
            "Unsupported formula of the final states '!q0 | q1'; expected a list of states, a conjunction of negated states, or a constant",
        ),
        (
            "@NFA-bits\nq0 a1 & !a1 &\n",
            "Malformed formula: '&' needs two operands",
        ),
        (
            "@NFA-bits\nq0 a1 q1\nq0\n",
            "Malformed transition [q0]: expected at least 2 tokens, got 1",
        ),
        (
            "@NFA-bits\nq0 a1 q1\nq0 \"a1 q1\n",
            "missing ending quotes: a1 q1",
        ),
        (
            "@NFA-bits\nq0 a1 q1\n@NFA-bits\nq0 a1 q1\n",
            "The number of sections in the input file is '2'. Required is '1'.",
        ),
        (
            "@NFA\nq0 a1 q1\n",
            "The type of input automaton is 'NFA-explicit'. Required is 'NFA-bits'",
        ),
        (
            "@NFT-bits\nq0 a1 q1\n",
            "The type of input automaton is 'NFT-bits'. Required is 'NFA'",
        ),
    ] {
        let error = reader.add(rejected, Quotes::Drop).unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    let automata = reader.build(&mut Numbers)?;
    assert_eq!(automata.len(), 1);
    assert_eq!(automata[0].automaton.delta.num_transitions(), 1);
    assert!(reader.build(&mut Numbers)?.is_empty());

    Ok(())
}

/// The nodes of the formulas count, and so do those that only the minterms need.
#[test]
fn too_many_nodes() {
    for body in ["q0 a0 & a1 q1\nq0 a0 q1\n", "q0 a0 & \"a1\" q1\nq0 a0 q1\n"] {
        let text = format!("@NFA-bits\n{body}");
        let mut num_only_formulas = 0;

        let is_enough = |max_nodes: usize| {
            let mut reader = BitvectorReader::new().with_max_nodes(max_nodes);
            let added = reader.add(&text, Quotes::Drop);
            let has_formulas = added.is_ok();

            match added.and_then(|_| reader.build(&mut Numbers)) {
                Ok(automata) => {
                    assert_eq!(automata.len(), 1);
                    true
                }
                Err(error) => {
                    let expected =
                        format!("the Boolean functions need more than {max_nodes} BDD nodes");
                    assert_eq!(error.to_string(), expected);
                    num_only_formulas += usize::from(has_formulas);

                    false
                }
            }
        };

        let are_enough = (1..20).map(is_enough).collect::<Vec<_>>();
        assert!(are_enough.is_sorted());
        assert!(!are_enough[0] && are_enough.ends_with(&[true]));
        assert!(num_only_formulas > 0);
    }
}

/// The formulas over two bits need seven nodes and have 14 minterms in total.
#[test]
fn too_many_minterms() -> Result<(), ParseError> {
    let formulas = [
        "a0", "a1", "!a0", "!a1", "a0 & a1", "a0 | a1", "a0 & !a1", "!a0 & a1",
    ];
    let transitions = formulas.map(|formula| format!("q0 {formula} q1\n"));
    let text = format!("@NFA-bits\n{}", transitions.concat());

    let mut reader = BitvectorReader::new().with_max_nodes(10);
    reader.add(&text, Quotes::Drop)?;
    let error = reader.build(&mut Numbers).unwrap_err();
    assert_eq!(error, ParseError::TooManyMinterms { max_minterms: 10 });
    assert_eq!(
        error.to_string(),
        "the Boolean functions have more than 10 minterms in total"
    );

    let mut reader = BitvectorReader::new().with_max_nodes(14);
    reader.add(&text, Quotes::Drop)?;
    assert_eq!(reader.build(&mut Numbers)?.len(), 1);

    Ok(())
}

#[test]
fn given_names() -> Result<(), ParseError> {
    let mut reader = BitvectorReader::new();
    let texts = [
        "@NFA-bits\n%Initial q0\n%Final !q1\nq0 a0 q1\nq1 a0 q2\n",
        "@NFA-bits\n%Initial q0\n%Final q2\nq0 a0 q1\n",
    ];
    for text in texts {
        reader.add_automaton(&IntermediateAutomaton::parse_all(text, Quotes::Drop)?[0])?;
    }

    let mut automata = reader.finish()?;
    assert_eq!(automata.len(), 2);

    let given =
        [("1", 0), ("unused", 2), ("last", 2)].map(|(name, state)| (name, State::from(state)));
    let first = automata.next_with(&given, &mut Numbers)?.unwrap();
    assert_eq!(*first.automaton.initial, [State::from(1)]);
    // The name given beforehand is not excluded, so its state is final although no transition has it.
    assert_eq!(listed(&first, &first.automaton.finals).len(), 3);
    assert!(first.automaton.delta.contains(1, 0_u32, 0));
    assert!(first.automaton.delta.contains(0, 0_u32, 3));

    let second = automata.next_with(&[], &mut Numbers)?.unwrap();
    assert_eq!(*second.automaton.finals, [State::from(2)]);
    assert!(automata.is_empty() && automata.next_with(&[], &mut Numbers)?.is_none());

    Ok(())
}

#[test]
fn given_name_of_another_state() -> Result<(), ParseError> {
    let mut reader = BitvectorReader::new();
    reader.add(
        "@NFA-bits\n%Initial q5\n%Final q9 q1\nq5 a0 q1\nq1 a0 q9\n",
        Quotes::Drop,
    )?;

    // The states keep their order after the one with the given name.
    let [first, second, third] = [1, 2, 3].map(State::from);
    let named = reader
        .finish()?
        .next_with(&[("other", State::from(0))], &mut Numbers)?
        .unwrap();

    let expected = [(0, "other"), (1, "5"), (2, "1"), (3, "9")]
        .map(|(state, name)| (State::from(state), name.to_owned()));

    assert_eq!(names(&named), expected.into());
    assert_eq!(*named.automaton.initial, [first]);
    assert_eq!(named.automaton.finals.to_sorted(), [second, third]);

    for (source, target) in [(first, second), (second, third)] {
        assert!(named.automaton.delta.contains(source, 0_u32, target));
    }

    Ok(())
}
