//! Printing automata in the `.mata` format and as graphs.

use std::borrow::Cow;
use std::fmt;

use mata_core::alphabet::{Ascii, Numbers, SymbolToName};
use mata_core::nfa::{DotOptions, NfaBuilder, NfaReader, PrintError};
use mata_core::parser::{ParseError, StateNames};
use mata_core::{
    Alphabet, AlphabetError, Automaton, Interval, IntervalNft, Level, Levels, Nfa, Nft, State,
    Symbol, Transition,
};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use crate::interval;

fn mata(nfa: &Nfa, names: &impl SymbolToName) -> Result<String, PrintError> {
    let mut text = String::new();
    nfa.write_mata(names, &mut text)?;

    Ok(text)
}

fn dot(nfa: &Nfa, names: &impl SymbolToName, options: DotOptions) -> Result<String, PrintError> {
    let mut text = String::new();
    nfa.write_dot(names, options, &mut text)?;

    Ok(text)
}

/// The label of the only edge.
fn label(symbols: &[u32], names: &impl SymbolToName, options: DotOptions) -> String {
    let mut nfa = Nfa::new();
    let [source, target] = [0, 1].map(State::from);
    nfa.delta.extend(
        symbols
            .iter()
            .map(|&symbol| Transition::new(source, Symbol::new(symbol), target)),
    );

    let text = dot(&nfa, names, options).unwrap();
    let line = text
        .lines()
        .find(|line| line.starts_with("0 -> 1"))
        .unwrap();

    line["0 -> 1".len()..].to_owned()
}

#[test]
fn mata_text() -> Result<(), Box<dyn std::error::Error>> {
    let mut alphabet = Alphabet::new();
    let mut builder = NfaBuilder::new(StateNames::default(), &mut alphabet);
    for [source, symbol, target] in [
        ["x", "a", "y"],
        ["x", "a b", "x"],
        ["y", "\"\\\n", "x"],
        ["y", "<eps>", "y"],
        ["y", "<dntcr>", "x"],
    ] {
        builder.add_transition(source, symbol, target)?;
    }
    builder.add_initial("y")?;
    builder.add_initial("x")?;

    let nfa = builder.build().automaton;
    assert_eq!(
        mata(&nfa, &alphabet)?,
        "@NFA-explicit\n%Alphabet-auto\n%Initial q1 q0\nq0 a q1\nq0 \"a b\" q0\nq1 \"\\\"\\\\\\n\" q0\n\
        q1 <dntcr> q0\nq1 <eps> q1\n"
    );
    assert_eq!(
        mata(&Nfa::new(), &Numbers)?,
        "@NFA-explicit\n%Alphabet-auto\n"
    );

    Ok(())
}

/// The reader gives back the printed automaton if the states keep the numbers in their names.
#[test]
fn random_mata_texts() -> Result<(), Box<dyn std::error::Error>> {
    const NAMES: [&str; 8] = ["a", "b c", "&", "\"", "\\", "\n", "%", "1"];
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);

    for _ in 0..300 {
        let mut alphabet = Alphabet::new();
        let mut builder = NfaBuilder::new(StateNames::default(), &mut alphabet);
        for _ in 0..rng.random_range(0..12) {
            let [source, target] = [0; 2].map(|_| rng.random_range(0..5).to_string());
            builder.add_transition(&source, NAMES.choose(&mut rng).unwrap(), &target)?;
        }

        builder.add_initial("3")?;

        let nfa = builder.build().automaton;
        let states = nfa
            .states()
            .map(|state| (state.index().to_string(), state))
            .collect::<Vec<_>>();

        let given = states
            .iter()
            .map(|(name, state)| (name.as_str(), *state))
            .collect::<Vec<_>>();

        let read = NfaReader::new()
            .with_names(&given)
            .read(&mata(&nfa, &alphabet)?, &mut alphabet)?;

        assert!(read.automaton.is_identical(&nfa));
    }

    Ok(())
}

#[test]
fn letters() -> Result<(), Box<dyn std::error::Error>> {
    // Every byte is a letter, also those whose names need quotes.
    let nfa = Nfa::from_word(0..=u8::MAX);
    assert!(Nfa::parse(&mata(&nfa, &Ascii)?, &mut Ascii)?.is_identical(&nfa));

    Ok(())
}

#[test]
fn dot_text() -> Result<(), ParseError> {
    let text =
        "@NFA\n%Initial q0 q3\n%Final q2 q1\nq0 5 q2\nq0 7 q0\nq0 6 q2\nq3 <eps> q3\nq4 5 q2\n";
    let nfa = Nfa::parse(text, &mut Numbers)?;
    let end = "node [shape=none, label=\"\"];\ni0 -> 0;\ni1 -> 1;\n}\n";

    let expected = "digraph finiteAutomaton {\nnode [shape=circle];\n2 [shape=doublecircle];\n\
        4 [shape=doublecircle];\n0 -> 0 [label=\"7\"];\n0 -> 2 [label=\"5,6\"];\n1 -> 1 [label=\"<eps>\"];\n\
        3 -> 2 [label=\"5\"];\n";
    let printed = dot(&nfa, &Numbers, DotOptions::default());
    assert_eq!(printed, Ok(format!("{expected}{end}")));

    let without_labels = DotOptions {
        max_label_len: Some(0),
        ..DotOptions::default()
    };

    let expected = "digraph finiteAutomaton {\nnode [shape=circle];\n2 [shape=doublecircle];\n\
        4 [shape=doublecircle];\n0 -> 0;\n0 -> 2;\n1 -> 1;\n3 -> 2;\n";
    let printed = dot(&nfa, &Numbers, without_labels);
    assert_eq!(printed, Ok(format!("{expected}{end}")));

    assert_eq!(
        dot(&Nfa::with_states(1), &Numbers, DotOptions::default()),
        Ok(
            "digraph finiteAutomaton {\nnode [shape=circle];\n0 [shape=circle];\n\
            node [shape=none, label=\"\"];\n}\n"
                .to_owned()
        )
    );

    Ok(())
}

#[test]
fn intervals() {
    let options = DotOptions {
        uses_intervals: true,
        ..DotOptions::default()
    };

    let label = |symbols: &[u32]| label(symbols, &Numbers, options);

    assert_eq!(label(&[1, 2, 3, 5, 6, 8]), " [label=\"[1-3],5,6,8\"];");
    assert_eq!(label(&[7]), " [label=\"7\"];");
    assert_eq!(
        label(&[u32::MAX - 3, u32::MAX - 2, u32::MAX - 1, u32::MAX]),
        " [label=\"[4294967292-<eps>]\"];"
    );
}

#[test]
fn escaped_names() {
    let symbols = ["a", "\"", "\\", " "].map(|name| u32::from(name.as_bytes()[0]));
    assert_eq!(
        label(&symbols, &Ascii, DotOptions::default()),
        " [label=\"<32>,\\\",\\\\,a\"];"
    );

    let alphabet = Alphabet::from_names(["\\\"x"]).unwrap();
    assert_eq!(
        label(&[0], &alphabet, DotOptions::default()),
        " [label=\"\\\\\\\"x\"];"
    );
}

#[test]
fn cut_labels() {
    let alphabet = Alphabet::from_names(["é<>", "\\", "\""]).unwrap();

    for (max_len, expected) in [
        (1, "..."),
        (2, "é..."),
        (4, "é<>..."),
        (5, "é<>,..."),
        (6, "é<>,..."),
        (7, "é<>,\\\\..."),
        (9, "é<>,\\\\,..."),
    ] {
        let options = DotOptions {
            max_label_len: Some(max_len),
            ..DotOptions::default()
        };

        assert_eq!(
            label(&[0, 1, 2], &alphabet, options),
            format!(" [label=\"{expected}\", tooltip=\"é&lt;&gt;,\\\\,\\\"\"];"),
            "{max_len}"
        );
    }

    let options = DotOptions {
        max_label_len: Some(10),
        ..DotOptions::default()
    };

    assert_eq!(
        label(&[0, 1, 2], &alphabet, options),
        " [label=\"é<>,\\\\,\\\"\"];"
    );
}

/// Names the symbol 1 only.
struct OnlyOne;

impl SymbolToName for OnlyOne {
    fn name_of(&self, symbol: Symbol) -> Result<Cow<'_, str>, AlphabetError> {
        if symbol == Symbol::new(1) {
            Ok("one".into())
        } else {
            Err(AlphabetError::Other {
                message: format!("no name for {symbol}"),
            })
        }
    }
}

/// An output that is always full.
struct Full;

impl fmt::Write for Full {
    fn write_str(&mut self, _: &str) -> fmt::Result {
        Err(fmt::Error)
    }
}

#[test]
fn errors() {
    let nfa = Nfa::from_word([1_u32, 2_u32]);
    let error = AlphabetError::Other {
        message: "no name for 2".to_owned(),
    };
    assert_eq!(mata(&nfa, &OnlyOne), Err(error.clone().into()));
    assert_eq!(
        dot(&nfa, &OnlyOne, DotOptions::default()),
        Err(error.into())
    );

    let error = Err(PrintError::Output(fmt::Error));
    assert_eq!(nfa.write_mata(&Numbers, &mut Full), error);
    let options = DotOptions::default();
    assert_eq!(nfa.write_dot(&Numbers, options, &mut Full), error);
}

/// A transducer with three levels, a jump and a state without transitions.
fn nft() -> Nft {
    let text = "@NFT\n%Initial p r\n%Final p\n%Levels q:1 s:2\n%LevelsNum 3\np 0 q\np 1 r\nq 1 p\nq <eps> s\n";
    let mut nft = Nft::parse(text, &mut Numbers).unwrap();
    nft.add_state(2).unwrap();

    nft
}

/// A different name for each symbol on each level.
fn alphabets(num_levels: usize) -> Vec<Alphabet> {
    (0..num_levels)
        .map(|level| {
            let names = [0, 1].map(|symbol| format!("{level} {symbol}"));
            Alphabet::from_names(names).unwrap()
        })
        .collect()
}

#[test]
fn mata_text_with_levels() -> Result<(), PrintError> {
    let start = "@NFT-explicit\n%Alphabet-auto\n%Initial q0 q1\n%Final q0\n%Levels q0:0 q1:0 q2:1 q3:2\n%LevelsNum 3\n";
    let mut text = String::new();
    nft().write_mata(&Numbers, &mut text)?;

    assert_eq!(
        text,
        format!("{start}q0 0 q2\nq0 1 q1\nq2 1 q0\nq2 <eps> q3\n")
    );

    text.clear();
    nft().write_mata(&alphabets(2)[..], &mut text)?;

    assert_eq!(
        text,
        format!("{start}q0 \"0 0\" q2\nq0 \"0 1\" q1\nq2 \"1 1\" q0\nq2 <eps> q3\n")
    );

    text.clear();
    let empty = Nft::new(Nfa::new(), Levels::empty(2)).unwrap();
    empty.write_mata(&Numbers, &mut text)?;
    assert_eq!(text, "@NFT-explicit\n%Alphabet-auto\n%LevelsNum 2\n");

    let error = AlphabetError::MissingLevel {
        level: Level::new(1),
    };
    let options = DotOptions::default();
    let names = &alphabets(1)[..];
    let mut output = String::new();
    assert_eq!(
        nft().write_mata(names, &mut output),
        Err(error.clone().into())
    );
    assert_eq!(
        nft().write_dot(names, options, &mut output),
        Err(error.into())
    );

    Ok(())
}

#[test]
fn dot_text_with_levels() -> Result<(), PrintError> {
    let mut text = String::new();
    nft().write_dot(&alphabets(2)[..], DotOptions::default(), &mut text)?;

    assert_eq!(
        text,
        "digraph finiteAutomaton {\nnode [shape=circle];\n0 [shape=doublecircle];\n0 -> 1 [label=\"0 1\"];\n\
        0 -> 2 [label=\"0 0\"];\n2 -> 0 [label=\"1 1\"];\n2 -> 3 [label=\"<eps>\"];\n4 [shape=circle];\n\
        node [shape=none, label=\"\"];\nforcelabels=true;\n0 [label=\"0:0\"];\n1 [label=\"1:0\"];\n\
        2 [label=\"2:1\"];\n3 [label=\"3:2\"];\n4 [label=\"4:2\"];\ni0 -> 0;\ni1 -> 1;\n}\n"
    );

    Ok(())
}

#[test]
fn dot_text_with_intervals() -> Result<(), PrintError> {
    let [p, q] = [0, 1].map(State::from);
    let intervals = [
        (1, 1),
        (2, 3),
        (9, 9),
        (u32::MAX - 2, u32::MAX - 2),
        (u32::MAX - 1, u32::MAX - 1),
    ]
    .map(|(start, end)| interval(start, end));

    let mut automaton = Automaton::new();
    automaton.initial.insert(p);
    automaton.finals.insert(p);

    for interval in intervals {
        automaton.delta.insert(p, interval, q);
    }

    automaton.delta.insert(q, Interval::EPSILON, p);
    let levels = Levels::new(2, [0, 1]);
    let nft = IntervalNft::new(automaton, levels).unwrap();

    let mut text = String::new();
    nft.write_dot(&Numbers, DotOptions::default(), &mut text)?;

    assert_eq!(
        text,
        "digraph finiteAutomaton {\nnode [shape=circle];\n0 [shape=doublecircle];\n\
        0 -> 1 [label=\"[1-3],9,4294967293,<dntcr>\"];\n1 -> 0 [label=\"<eps>\"];\n\
        node [shape=none, label=\"\"];\nforcelabels=true;\n0 [label=\"0:0\"];\n1 [label=\"1:1\"];\ni0 -> 0;\n}\n"
    );

    Ok(())
}
