//! Reading and printing automata over intervals in the `.mata` format.

use std::assert_matches;

use mata_core::delta::Entry;
use mata_core::nfa::{IntervalNfaBuilder, IntervalNfaReader};
use mata_core::nft::IntervalNftReader;
use mata_core::parser::{
    FinalStates, LabelProblem, ParseError, Quotes, StateNames, read_label, write_label,
};
use mata_core::{Interval, IntervalNfa, IntervalNft, Level, Levels, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};

use super::printed_names;
use crate::interval;

#[track_caller]
fn check_label(label: &str, expected: &[(u32, u32)]) {
    let expected = expected
        .iter()
        .map(|&(start, end)| interval(start, end))
        .collect::<Vec<_>>();

    assert_eq!(read_label(label).unwrap(), expected, "{label}");
    assert_eq!(read_label(format!("\"{label}\"")).unwrap(), expected);
}

#[test]
fn labels() {
    let last = u32::MAX - 1;

    check_label("<eps>", &[(u32::MAX, u32::MAX)]);
    check_label("a", &[(97, 97)]);
    check_label("-", &[(45, 45)]);
    check_label("]", &[(93, 93)]);
    check_label("^", &[(94, 94)]);
    check_label("\u{20AC}", &[(0x20AC, 0x20AC)]);
    check_label(r"\[", &[(91, 91)]);
    check_label(r"\u", &[(117, 117)]);
    check_label(r"\min", &[(0, 0)]);
    check_label(r"\max", &[(last, last)]);
    check_label(r"\u{fFfFfFfE}", &[(last, last)]);
    check_label(r"\u{0000000000061}", &[(97, 97)]);
    check_label("[]", &[]);
    check_label("[a]", &[(97, 97)]);
    check_label("[b-cab]", &[(98, 99), (97, 97), (98, 98)]);
    check_label(r"[\min-\max]", &[(0, last)]);
    check_label(r"[a^\--\]\^]", &[(97, 97), (94, 94), (45, 93), (94, 94)]);
    check_label("[^]", &[(0, last)]);
    check_label("[^b-da]", &[(0, 96), (101, last)]);
    check_label(r"[^\min\max]", &[(1, last - 1)]);
    check_label(r"[^\min-\max]", &[]);
}

#[test]
fn malformed_labels() {
    for (label, problem) in [
        ("", LabelProblem::Empty),
        ("\"\"", LabelProblem::Empty),
        ("ab", LabelProblem::SeveralLetters),
        ("<eps>a", LabelProblem::SeveralLetters),
        ("[", LabelProblem::UnclosedClass),
        ("[^a", LabelProblem::UnclosedClass),
        (r"[a\]", LabelProblem::UnclosedClass),
        ("[a]b", LabelProblem::AfterClass),
        ("[]]", LabelProblem::AfterClass),
        ("[a-", LabelProblem::OpenRange),
        ("[a-]", LabelProblem::OpenRange),
        ("[b-a]", LabelProblem::ReversedRange),
        ("[-a]", LabelProblem::Dash),
        ("[a--]", LabelProblem::Dash),
        ("[a-b-c]", LabelProblem::Dash),
        ("\"", LabelProblem::Quote),
        ("[\"]", LabelProblem::Quote),
        ("\\", LabelProblem::Backslash),
        ("[a\\", LabelProblem::Backslash),
        (r"\u{61", LabelProblem::UnclosedNumber),
        (r"\u{}", LabelProblem::NotANumber),
        (r"\u{+61}", LabelProblem::NotANumber),
        (r"\u{g}", LabelProblem::NotANumber),
        (r"\u{100000000}", LabelProblem::NotANumber),
        (r"\u{ffffffff}", LabelProblem::Epsilon),
        (r"[\min-\u{ffffffff}]", LabelProblem::Epsilon),
    ] {
        assert_eq!(read_label(label).unwrap_err().problem, problem, "{label}");
    }

    assert_eq!(
        read_label("\"[a\"").unwrap_err().to_string(),
        "Invalid interval label '[a': missing ']'"
    );
    assert_eq!(
        LabelProblem::Quote.to_string(),
        r#"'"' is written as \u{22}"#
    );
    assert_eq!(
        LabelProblem::Epsilon.to_string(),
        r"\u{ffffffff} is EPSILON, written <eps>"
    );
}

#[test]
fn written_labels() {
    for (interval, expected) in [
        (Interval::EPSILON, "<eps>"),
        (interval(97, 97), "[a]"),
        (interval(48, 90), "[0-Z]"),
        (interval(0, u32::MAX - 1), r"[\u{0}-\u{fffffffe}]"),
        (interval(0x20AC, 0x20AC), r"[\u{20ac}]"),
    ] {
        let mut label = String::new();
        write_label(interval, &mut label).unwrap();
        assert_eq!(label, expected);
        assert_eq!(read_label(&label).unwrap(), [interval]);
    }
}

#[test]
fn printed_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..500 {
        let mut nfa = IntervalNfa::new();
        let state = |rng: &mut Xoshiro256PlusPlus| State::from(rng.random_range(0..6));

        for _ in 0..rng.random_range(0..12) {
            let start = [0, 97, u32::MAX - 2][rng.random_range(0..3)] + rng.random_range(0..2);
            let end = rng.random_range(start..u32::MAX);
            nfa.delta
                .insert(state(&mut rng), interval(start, end), state(&mut rng));

            if rng.random_bool(0.2) {
                nfa.delta
                    .insert(state(&mut rng), Interval::EPSILON, state(&mut rng));
            }
        }

        for _ in 0..rng.random_range(0..3) {
            nfa.initial.insert(state(&mut rng));
            nfa.finals.insert(state(&mut rng));
        }

        let text = nfa.to_string();

        let read = IntervalNfaReader::new()
            .with_names(&printed_names())
            .read(&text)
            .unwrap();

        assert!(read.automaton.is_identical(&nfa), "{text}");
        assert_eq!(read.automaton.delta, nfa.delta);
    }
}

#[test]
fn state_numbers() {
    let text =
        "@NFA-intervals\n%Initial b a\n%Final f\n\"x y\" [a] \"z\"\nw \"[a-b]\" | \"|\" | c c\n";
    let read = IntervalNfaReader::new().read(text).unwrap();
    let names = read.names.iter();
    let mut names = names
        .map(|(name, state)| (name.into_owned(), state.index()))
        .collect::<Vec<_>>();

    names.sort_unstable_by_key(|&(_, state)| state);
    let expected = ["b", "a", "f", "x y", "z", "w", "c"];
    assert_eq!(
        names,
        expected
            .map(str::to_owned)
            .into_iter()
            .zip(0..)
            .collect::<Vec<_>>()
    );

    let post = &read.automaton.delta[5];
    let keys = post.iter().map(Entry::key).collect::<Vec<_>>();
    assert_eq!(keys, [interval(97, 99), interval(124, 124)]);

    let kept = IntervalNfaReader::new()
        .with_quotes(Quotes::Keep)
        .read(text)
        .unwrap();

    assert!(kept.automaton.is_identical(&read.automaton));
    assert!(kept.names.iter().any(|(name, _)| name == "\"x y\""));
}

#[test]
fn formulas_of_final_states() {
    let finals = |formula: &str| {
        let text = format!("@NFA-intervals\n%Initial q0\n%Final {formula}\nq0 [a] q1\nq1 [b] q2\n");
        let read = IntervalNfaReader::new().read(&text)?;

        let mut names = read
            .names
            .iter()
            .filter(|(_, state)| read.automaton.finals.contains(*state))
            .map(|(name, _)| name.into_owned())
            .collect::<Vec<_>>();

        names.sort_unstable();

        Ok::<_, ParseError>(names.join(" "))
    };

    for (formula, expected) in [
        ("", ""),
        ("q2 q1", "q1 q2"),
        ("q1 | q3", "q1 q3"),
        ("(q1|q2)", "q1 q2"),
        ("!q1", "q0 q2"),
        ("!q1 & !q2", "q0"),
        ("!(q9)", "q0 q1 q2"),
        (r"\true", "q0 q1 q2"),
        (r"\false", ""),
    ] {
        assert_eq!(finals(formula).unwrap(), expected, "{formula}");
    }

    for formula in ["!q1 | q2", "q1 & q2", "!(q1 & q2)", r"\true | q1"] {
        let error = finals(formula).unwrap_err();
        assert_matches!(error, ParseError::UnsupportedFinal { .. }, "{formula}");
    }

    assert_eq!(
        finals("q1 |").unwrap_err().to_string(),
        "Malformed formula: '|' needs two operands"
    );
}

/// An automaton has no levels, so keys with some are not even read.
#[test]
fn keys_of_transducers() {
    let text = "@NFA-intervals\n%Levels q:x\n%LevelsNum 0\nq a r\n";
    assert_eq!(text.parse::<IntervalNfa>().unwrap().num_states(), 2);
}

#[test]
fn errors() {
    for (text, message) in [
        (
            "",
            "The number of sections in the input file is '0'. Required is '1'.",
        ),
        (
            "@NFA-intervals\n@NFA-intervals\n",
            "The number of sections in the input file is '2'. Required is '1'.",
        ),
        (
            "@NFA-explicit\n",
            "The type of input automaton is 'NFA-explicit'. Required is 'NFA-intervals'",
        ),
        ("@NFA-intervals\nq\n", "Invalid transition: [q]"),
        ("@NFA-intervals\nq a\n", "Invalid transition: [q, a]"),
        (
            "@NFA-intervals\nq a | r\n",
            "Invalid transition: [q, a, |, r]",
        ),
        (
            "@NFA-intervals\nq a , b r\n",
            "Invalid transition, labels are joined by '|': [q, a, ,, b, r]",
        ),
        (
            "@NFA-intervals\nq a \"|\" b r\n",
            "Invalid transition, labels are joined by '|': [q, a, |, b, r]",
        ),
        (
            "@NFA-intervals\nq & r\n",
            "Invalid transition, an operator is no label: [q, &, r]",
        ),
        (
            "@NFA-intervals\nq [ab r\n",
            "Invalid interval label '[ab': missing ']'",
        ),
        (
            "@NFA-intervals\nq <dntcr> r\n",
            "Invalid interval label '<dntcr>': a label outside a class is a single letter",
        ),
    ] {
        let error = text.parse::<IntervalNfa>().unwrap_err();
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn transducers() {
    let text = "@NFT-intervals\n%Initial p\n%Final \"q r\"\n%Levels s:2 p:0 s:2\n%LevelsNum 3\n\
        p [a-b] | \"<dntcr>\" | <eps> s\ns <dntcr> \"q r\"\n";

    let read = IntervalNftReader::new().read(text).unwrap();
    let [p, qr, s, unnamed] = [0, 1, 2, 3].map(State::from);
    let automaton = read.automaton.automaton();

    assert_eq!(automaton.num_states(), 3);
    assert_eq!(automaton.initial.iter().copied().collect::<Vec<_>>(), [p]);
    assert_eq!(automaton.finals.iter().copied().collect::<Vec<_>>(), [qr]);
    assert_eq!(read.automaton.levels().num_levels(), 3);
    assert_eq!(read.automaton.levels().level(s), Level::new(2));

    let keys = automaton.delta[p].iter().map(Entry::key);
    let dont_care = Interval::from(Symbol::DONT_CARE);
    assert_eq!(
        keys.collect::<Vec<_>>(),
        [interval(97, 98), dont_care, Interval::EPSILON]
    );
    assert_eq!(automaton.delta[s].targets(Symbol::DONT_CARE), [qr]);

    // Without the keys, there are two levels and all states are on the first one.
    let nft: IntervalNft = "@NFT-intervals\n%Initial p\np a q\n".parse().unwrap();
    assert_eq!(nft.levels(), &Levels::new(2, [Level::ZERO; 2]));

    // A name given beforehand keeps its state.
    let read = IntervalNftReader::new()
        .with_names(&[("s", unnamed)])
        .with_quotes(Quotes::Keep)
        .read(text)
        .unwrap();

    assert_eq!(read.automaton.levels().level(unnamed), Level::new(2));
    assert!(read.names.iter().any(|(name, _)| name == "\"q r\""));
}

#[test]
fn errors_in_transducers() {
    for (text, message) in [
        (
            "@NFA-intervals\n",
            "The type of input automaton is 'NFA-intervals'. Required is 'NFT-intervals'",
        ),
        ("@NFT-intervals\nq a\n", "Invalid transition: [q, a]"),
        (
            "@NFT-intervals\nq <dntcr>a r\n",
            "Invalid interval label '<dntcr>a': a label outside a class is a single letter",
        ),
        (
            "@NFT-intervals\n%Levels q:x\nq a r\n",
            "Bad format of levels: unsupported level x",
        ),
        (
            "@NFT-intervals\n%Levels q:0 r:1 q:1\nq a r\n",
            "Bad format of levels: state q has the levels 0 and 1",
        ),
    ] {
        let error = text.parse::<IntervalNft>().unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    for keys in [
        "%LevelsNum 0",
        "%LevelsNum 4294967296",
        "%LevelsNum 2 3",
        "%Levels q:2",
    ] {
        let text = format!("@NFT-intervals\n{keys}\nq a r\n");
        assert!(text.parse::<IntervalNft>().is_err(), "{keys}");
    }
}

#[test]
fn excluded_finals() -> Result<(), ParseError> {
    let mut builder = IntervalNfaBuilder::new(StateNames::default());
    builder.add_transition("p", "[^a]", "q")?;
    builder.add_finals(&FinalStates::AllBut(vec!["p"]))?;
    let nfa = builder.build().automaton;

    assert_eq!(*nfa.finals, [State::from(1)]);
    assert_eq!(nfa.delta.num_transitions(), 2);

    Ok(())
}
