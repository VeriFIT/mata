//! Reading transducers with numbered states and symbols, building them from names, and printing them.

use std::assert_matches;

use mata_core::nft::{IntervalNftBuilder, NftBuilder, NftReader};
use mata_core::parser::{FinalStates, LabelError, LabelProblem, Named, ParseError, StateNames};
use mata_core::{Alphabet, AlphabetError, Interval, Level, LevelError, Nft, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::{IndexedRandom, index};
use rand::{RngExt, SeedableRng};

use super::{A, B, levels};
use crate::text::printed_names;
use crate::{interval, nth_state, random};

fn read(text: &str) -> Result<Named<Nft>, ParseError> {
    NftReader::new().read(text, &mut Alphabet::new())
}

fn message(text: &str) -> String {
    read(text).unwrap_err().to_string()
}

fn names(names: &StateNames) -> Vec<(String, usize)> {
    let mut names = names
        .iter()
        .map(|(name, state)| (name.into_owned(), state.index()))
        .collect::<Vec<_>>();

    names.sort_unstable();

    names
}

/// A text with a transducer, some of whose states are on levels that they cannot have.
fn random_text(rng: &mut Xoshiro256PlusPlus) -> String {
    const STATES: [&str; 6] = ["q0", "q1", "q2", "q30", "\"q 4\"", "q"];
    const SYMBOLS: [&str; 6] = ["a", "b", "7", "<eps>", "<dntcr>", "\"a b\""];
    let state = |rng: &mut Xoshiro256PlusPlus| *STATES.choose(rng).unwrap();
    let mut text = ["@NFT\n", "@NFT-explicit\n%Alphabet-auto\n"]
        .choose(rng)
        .unwrap()
        .to_string();

    for key in ["%Initial", "%Final"] {
        text.push_str(key);
        (0..rng.random_range(0..3)).for_each(|_| text.extend([" ", state(rng)]));
        text.push('\n');
    }

    text.push_str("%Levels");

    for state in STATES {
        // A name in quotes would end before its level.
        if !state.starts_with('"') && rng.random_bool(0.7) {
            let level = rng.random_range(0..3).to_string();
            text.extend([" ", state, ":", &level]);
        }
    }

    text.push('\n');

    if rng.random_bool(0.8) {
        let num_levels = rng.random_range(1..4).to_string();
        text.extend(["%LevelsNum ", &num_levels, "\n"]);
    }

    for _ in 0..rng.random_range(0..6) {
        let symbol = SYMBOLS.choose(rng).unwrap();
        text.extend([state(rng), " ", symbol, " ", state(rng), "\n"]);
    }

    text
}

/// A list of levels that comes twice says the same, but a reader that only takes plain texts refuses it.
#[test]
fn both_readers() -> Result<(), ParseError> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut num_valid = 0;

    for _ in 0..2000 {
        let text = random_text(&mut rng);
        let states = index::sample_array(&mut rng, 9).unwrap();
        let [q, q2, unused] = states.map(nth_state);
        let given = [("q", q), ("q2", q2), ("unused", unused)];
        let reader = NftReader::new().with_names(&given[..rng.random_range(0..=given.len())]);

        let repeated = text.lines().find(|line| line.starts_with("%Levels "));

        let mut alphabet = Alphabet::new();
        let (named, levels) = reader
            .read_explicit_parts(&text, &mut alphabet)?
            .expect("the text is plain");

        assert_eq!(levels.len(), named.automaton.num_states());

        if let Some(repeated) = repeated {
            let (kind, rest) = text.split_once('\n').unwrap();
            let text = format!("{kind}\n{repeated}\n{rest}");
            let mut other_alphabet = Alphabet::new();
            assert!(
                reader
                    .read_explicit_parts(&text, &mut other_alphabet)?
                    .is_none()
            );

            let (other, other_levels) = reader.read_parts(&text, &mut Alphabet::new())?;
            assert!(other.automaton.is_identical(&named.automaton));
            assert_eq!(names(&other.names), names(&named.names));
            assert_eq!(other_levels, levels);
        }

        let checked = Nft::new(named.automaton.clone(), levels);

        match reader.read(&text, &mut Alphabet::new()) {
            Ok(transducer) => {
                assert!(transducer.automaton.is_identical(&checked.unwrap()));
                assert_eq!(names(&transducer.names), names(&named.names));
                num_valid += 1;
            }
            Err(error) => assert_eq!(error, checked.unwrap_err().into()),
        }
    }

    assert!((200..1800).contains(&num_valid));

    Ok(())
}

#[test]
fn keys() -> Result<(), ParseError> {
    // The keys count wherever they are, and the levels are read as numbers.
    let text = "@NFT\nr a q\n%LevelsNum +3\n%Levels q:1 q:01\n%Other x\nq a r\n%Final r\n%Initial r s\n%Levels t:-0\n";
    let named = read(text)?;
    let [r, s, q] = [0, 1, 2].map(State::from);
    let delta = &named.automaton.automaton().delta;
    assert_eq!(*named.automaton.automaton().initial, [r, s]);
    assert_eq!(*named.automaton.automaton().finals, [r]);
    assert!(delta.contains(r, A, q) && delta.contains(q, A, r));
    assert_eq!(named.automaton.levels(), &levels(3, &[0, 0, 1, 0]));
    assert!(names(&named.names).contains(&("t".to_owned(), 3)));

    Ok(())
}

#[test]
fn errors() {
    for (text, expected) in [
        (
            "",
            "The number of sections in the input file is '0'. Required is '1'.",
        ),
        (
            "@NFT\n@NFT\n",
            "The number of sections in the input file is '2'. Required is '1'.",
        ),
        (
            "@NFA\nq a q\n",
            "The type of input automaton is 'NFA'. Required is 'NFT'",
        ),
        (
            "@NFT-intervals\nq [a-c] q\n",
            "The type of input automaton is 'NFT-intervals'. Required is 'NFT'",
        ),
        ("@NFT-bits\n", "construct: expecting type \"NFT\""),
        ("@NFT\nq a\n", "Epsilon transitions not supported: [q, a]"),
        ("@NFT\nq\n", "Invalid transition: [q]"),
        (
            "@NFT\nq a \"b c\" r\n",
            "Invalid transition: [q, a, b c, r]",
        ),
        (
            "@NFT\n%Levels q:1:0\n",
            "Bad format of levels: too many colons in q:1:0",
        ),
        (
            "@NFT\n%Levels q\n",
            "Bad format of levels: unsupported level ",
        ),
        (
            "@NFT\n%Levels q:x\n",
            "Bad format of levels: unsupported level x",
        ),
        (
            "@NFT\n%Levels q:1x\n",
            "Bad format of levels: unsupported level 1x",
        ),
        (
            "@NFT\n%Levels q:-1\n",
            "Bad format of levels: level -1 is out of range.",
        ),
        (
            "@NFT\n%Levels q:4294967296\n",
            "Bad format of levels: level 4294967296 is out of range.",
        ),
        (
            "@NFT\n%Levels q:99999999999999999999\n",
            "Bad format of levels: level 99999999999999999999 is out of range.",
        ),
        (
            "@NFT\n%Levels p:1 q:0\n%Levels q:1\n",
            "Bad format of levels: state q has the levels 0 and 1",
        ),
        ("@NFT\n%LevelsNum\n", "LevelsNum has to be specified."),
        (
            "@NFT\n%LevelsNum 2 2\n",
            "Only one LevelsNum can be specified.",
        ),
        (
            "@NFT\n%LevelsNum -1\n",
            "LevelsNum has to be a number from 1 to 4294967295, not -1.",
        ),
        (
            "@NFT\n%LevelsNum two\n",
            "LevelsNum has to be a number from 1 to 4294967295, not two.",
        ),
    ] {
        assert_eq!(message(text), expected, "{text:?}");
    }

    let error = read("@NFT\n%Initial-x q\n").unwrap_err();
    assert_matches!(error, ParseError::MisspelledKey { .. });
    let error = read("@NFT\n%Alphabet-foo\n").unwrap_err();
    assert_matches!(error, ParseError::UnknownNaming { .. });
}

/// Two names given beforehand can belong to one state.
#[test]
fn levels_of_two_names() -> Result<(), ParseError> {
    let given = ["p", "q"].map(|name| (name, State::from(0)));
    let reader = NftReader::new().with_names(&given);
    let read = |keys| reader.read(format!("@NFT\n{keys}\n"), &mut Alphabet::new());

    assert_eq!(
        read("%Levels p:1 q:1")?.automaton.levels(),
        &levels(2, &[1])
    );
    assert_eq!(
        read("%Levels p:1 q:0").unwrap_err(),
        ParseError::SeveralLevels {
            state: "p".to_owned(),
            levels: [Level::new(1), Level::ZERO],
        }
    );

    Ok(())
}

#[test]
fn rules_of_the_levels() -> Result<(), ParseError> {
    for (text, expected) in [
        (
            "@NFT\n%LevelsNum 0\n",
            "a transducer needs at least one level",
        ),
        ("@NFT\n%Levels q:2\n", "state 0 has level 2 outside [0, 2)"),
        (
            "@NFT\n%Levels q:2 q:2\n",
            "state 0 has level 2 outside [0, 2)",
        ),
        (
            "@NFT\n%Initial q\n%Levels q:1\n",
            "initial state 0 has level 1, expected 0",
        ),
        (
            "@NFT\n%Final q\n%Levels q:1\n",
            "final state 0 has level 1, expected 0",
        ),
    ] {
        assert_eq!(message(text), expected);
        let error = Nft::parse(text, &mut Alphabet::new()).unwrap_err();
        assert_matches!(error, ParseError::Level(_));
    }

    // The second text is not plain.
    for num_levels in ["4294967295", "+4294967295"] {
        let text = format!("@NFT\n%LevelsNum {num_levels}\nq a q\n");
        let nft = Nft::parse(&text, &mut Alphabet::new())?;
        assert_eq!(nft.levels(), &levels(Level::MAX_LEVELS, &[0]));
    }

    let text = "@NFT\n%Levels q:7\n%LevelsNum 0\nq a q\n";
    let (named, read_levels) = NftReader::new().read_parts(text, &mut Alphabet::new())?;

    assert_eq!(named.automaton.delta.num_transitions(), 1);
    assert_eq!(read_levels, levels(0, &[7]));

    // The second text is not plain.
    for num_levels in ["4294967296", "+4294967296"] {
        let text = format!("@NFT\n%LevelsNum {num_levels}\nq a q\n");
        let parts = NftReader::new().read_parts(&text, &mut Alphabet::new());

        assert_eq!(
            parts.unwrap_err().to_string(),
            format!("LevelsNum has to be a number from 1 to 4294967295, not {num_levels}.")
        );
    }

    Ok(())
}

#[test]
fn malformed_texts() {
    for (body, message) in [
        (
            "%Initial q0\n%Levels q0:0 q1:5\n%LevelsNum 2\nq0 0 q1\nq1 0 q0\n",
            "state 1 has level 5 outside [0, 2)",
        ),
        (
            "%Initial q0\n%Levels q0:0 q1:1 q2:1\n%LevelsNum 2\nq0 0 q1\nq1 0 q2\n",
            "the transition 1 -> 2 leads from level 1 to level 1; a transition out of an inner state must reach a \
             strictly higher level or level 0",
        ),
        (
            "%Initial q1\n%Levels q0:0 q1:1\n%LevelsNum 2\nq0 0 q1\n",
            "initial state 0 has level 1, expected 0",
        ),
        (
            "%Initial q0\n%Levels q0:0\n%LevelsNum 0\n",
            "a transducer needs at least one level",
        ),
        (
            "%LevelsNum -3\n",
            "LevelsNum has to be a number from 1 to 4294967295, not -3.",
        ),
        (
            "%LevelsNum two\n",
            "LevelsNum has to be a number from 1 to 4294967295, not two.",
        ),
        (
            "%LevelsNum 4294967297\n%Initial q0\n",
            "LevelsNum has to be a number from 1 to 4294967295, not 4294967297.",
        ),
        (
            "%LevelsNum 2\n%Levels q0:0 q1:4294967296\n%Initial q0\nq0 1 q1\nq1 1 q0\n",
            "Bad format of levels: level 4294967296 is out of range.",
        ),
    ] {
        let text = format!("@NFT-explicit\n%Alphabet-auto\n{body}");
        let error = read(&text).map(|_| ()).unwrap_err();
        assert_eq!(error.to_string(), message, "{text}");
    }
}

#[test]
fn several_sections() -> Result<(), ParseError> {
    let texts = [
        "@NFT\n%Initial p\n%Final p\n%Levels q:1\np a q\nq b p\n",
        "@NFT\n%Initial p\n%Final p\n%LevelsNum 3\np b p\n",
    ];

    let mut alphabet = Alphabet::new();
    let transducers = NftReader::new().read_all(texts.concat(), &mut alphabet)?;
    assert_eq!(transducers.len(), 2);

    for (named, text) in transducers.iter().zip(texts) {
        let expected = Nft::parse(text, &mut alphabet)?;
        assert!(named.automaton.is_identical(&expected));

        let printed = expected.to_string().parse::<Nft>()?;
        assert!(printed.is_identical(&expected));
    }

    let text = format!("{}@NFA\n", texts[0]);
    let error = NftReader::new().read_all(&text, &mut alphabet).unwrap_err();
    assert_eq!(error.to_string(), message("@NFA\n"));

    Ok(())
}

#[test]
fn alphabets_of_levels() -> Result<(), ParseError> {
    let mut alphabets = [["a", "b"], ["b", "a"]].map(|names| Alphabet::from_names(names).unwrap());

    // The second text is not plain.
    for key in ["%Levels q:1\n", "%Levels q:1\n%Levels q:1\n"] {
        let text = format!("@NFT\n%Initial p\n{key}p a q\nq a p\n");
        let nft = Nft::parse(&text, &mut alphabets[..])?;
        let symbols = nft.automaton().delta.transitions().map(|t| t.symbol);
        assert!(symbols.eq([A, B]));

        assert_eq!(
            Nft::parse(&text, &mut alphabets[..1]).unwrap_err(),
            AlphabetError::MissingLevel {
                level: Level::new(1)
            }
            .into()
        );
    }

    Ok(())
}

#[test]
fn built_from_names() -> Result<(), ParseError> {
    let mut alphabet = Alphabet::new();
    let given = StateNames::new([("r", State::from(4))]);
    let mut builder = NftBuilder::new(3, given, &mut alphabet);
    builder.add_initial("p")?;
    builder.add_level("q", 2)?;
    builder.add_level("q", 1)?;
    builder.add_transition("p", "a", "q")?;
    builder.add_transition("q", "<eps>", "p")?;
    builder.add_finals(&FinalStates::AllBut(vec!["q"]))?;

    let named = builder.build()?;
    let [p, q, r] = [0, 1, 4].map(State::from);
    let automaton = named.automaton.automaton();
    assert_eq!(*automaton.initial, [p]);
    assert_eq!(*automaton.finals.to_sorted(), [p, r]);
    assert!(automaton.delta.contains(p, A, q));
    assert!(automaton.delta.contains(q, Symbol::EPSILON, p));
    assert_eq!(named.automaton.levels(), &levels(3, &[0, 1, 0, 0, 0]));

    let mut builder = NftBuilder::new(1, StateNames::default(), &mut alphabet);
    builder.add_level("p", 1)?;

    assert_eq!(
        builder.build().unwrap_err(),
        LevelError::OutOfRange {
            state: State::from(0),
            level: Level::new(1),
            num_levels: 1
        }
    );

    Ok(())
}

#[test]
fn built_from_names_over_intervals() -> Result<(), ParseError> {
    let given = StateNames::new([("r", State::from(4))]);
    let mut builder = IntervalNftBuilder::new(3, given);
    builder.add_initial("p")?;
    builder.add_level("q", 2)?;
    builder.add_level("q", 1)?;
    builder.add_transition("p", "[a-ce]", "q")?;
    builder.add_transition("q", "<eps>", "p")?;
    builder.add_transition("q", "<dntcr>", "p")?;
    builder.add_finals(&FinalStates::AllBut(vec!["q"]))?;

    assert_eq!(
        builder.add_transition("p", "ab", "q").unwrap_err(),
        ParseError::Label(LabelError {
            label: "ab".into(),
            problem: LabelProblem::SeveralLetters
        })
    );

    let named = builder.build()?;
    let [p, q, r] = [0, 1, 4].map(State::from);
    let automaton = named.automaton.automaton();
    assert_eq!(*automaton.initial, [p]);
    assert_eq!(*automaton.finals.to_sorted(), [p, r]);
    assert_eq!(
        automaton.delta[p].moves().collect::<Vec<_>>(),
        [(interval(97, 99), q), (interval(101, 101), q)]
    );
    assert_eq!(
        automaton.delta[q].moves().collect::<Vec<_>>(),
        [(Symbol::DONT_CARE.into(), p), (Interval::EPSILON, p)]
    );
    assert_eq!(named.automaton.levels(), &levels(3, &[0, 1, 0, 0, 0]));
    assert!(
        named
            .names
            .iter()
            .any(|(name, state)| (&*name, state) == ("q", q))
    );

    let mut builder = IntervalNftBuilder::new(1, StateNames::default());
    builder.add_level("p", 1)?;

    assert_eq!(
        builder.build().unwrap_err(),
        LevelError::OutOfRange {
            state: State::from(0),
            level: Level::new(1),
            num_levels: 1
        }
    );

    Ok(())
}

/// The reader gives back a printed transducer if the states have the numbers in their names.
#[test]
fn printed_transducers() {
    // A symbol has a different name on each level, some of them in quotes.
    let mut alphabets =
        [["a", "b"], ["b", "a c"], ["\"", "a"]].map(|names| Alphabet::from_names(names).unwrap());

    for num_levels in 1..4 {
        for nft in random::nfts(300, num_levels) {
            let mut text = String::new();
            nft.write_mata(&alphabets[..], &mut text).unwrap();

            let read = NftReader::new()
                .with_names(&printed_names())
                .read(&text, &mut alphabets[..])
                .unwrap()
                .automaton;

            let [automaton, expected] = [&read, &nft].map(Nft::automaton);
            assert!(
                automaton
                    .delta
                    .transitions()
                    .eq(expected.delta.transitions())
            );
            assert_eq!(automaton.initial, expected.initial);
            assert_eq!(automaton.finals, expected.finals);

            // Only the states that are used elsewhere are listed.
            if read.num_states() > 0 {
                let mut printed = String::new();
                read.write_mata(&alphabets[..], &mut printed).unwrap();
                assert_eq!(printed, text);
            }
        }
    }
}
