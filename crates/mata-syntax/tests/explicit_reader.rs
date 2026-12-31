//! The reader of plain lists of transitions, compared with the reader of the whole format.

use std::collections::{BTreeSet, HashMap};

use mata_syntax::parser::{
    AutomatonKind, ExplicitAutomaton, ExplicitReader, IntermediateAutomaton, ParseError, Quotes,
    StateNames,
};
use mata_types::alphabet::{LevelNameToSymbol, NameToSymbol, Numbers};
use mata_types::{Alphabet, AlphabetError, Level, Levels, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

/// What the reader gives for a text.
#[derive(Debug)]
struct Read {
    transitions: Vec<(State, Symbol, State)>,
    automaton: ExplicitAutomaton,
    /// The name of each state.
    names: Vec<String>,
}

impl Read {
    fn names_of(&self, states: &[State]) -> Vec<&str> {
        states
            .iter()
            .map(|&state| self.names[state].as_str())
            .collect()
    }

    fn initial(&self) -> Vec<&str> {
        self.names_of(&self.automaton.initial)
    }

    fn finals(&self) -> Vec<&str> {
        self.names_of(&self.automaton.finals)
    }

    fn transitions(&self) -> Vec<(&str, Symbol, &str)> {
        self.transitions
            .iter()
            .map(|&(source, symbol, target)| {
                (
                    self.names[source].as_str(),
                    symbol,
                    self.names[target].as_str(),
                )
            })
            .collect()
    }

    fn level(&self, name: &str) -> Level {
        let index = self.names.iter().position(|other| other == name).unwrap();
        self.automaton.levels.level(State::new(index).unwrap())
    }
}

/// Reads `text`, where no name has a state beforehand. `None` if the reader does not cover the text.
fn read_with(
    kind: AutomatonKind,
    text: &str,
    alphabet: &mut (impl LevelNameToSymbol + ?Sized),
) -> Result<Option<Read>, ParseError> {
    let mut reader = ExplicitReader::new(kind, text, alphabet);
    let transitions = reader.by_ref().collect();

    Ok(reader.finish()?.map(|automaton| {
        // Every state has a name, and only one.
        let mut names = vec![None; automaton.names.num_states()];
        for (name, state) in automaton.names.iter() {
            assert_eq!(names[state].replace(name.into_owned()), None);
        }

        Read {
            transitions,
            automaton,
            names: names.into_iter().map(Option::unwrap).collect(),
        }
    }))
}

/// Reads `text` with the symbols numbered as they appear. `None` if the reader does not cover the text.
fn read(kind: AutomatonKind, text: &str) -> Result<Option<Read>, ParseError> {
    read_with(kind, text, &mut Alphabet::new())
}

#[test]
fn nfa() -> Result<(), ParseError> {
    let text = "# comment\n@NFA-explicit # comment\n%Alphabet-auto\n%Final q3 x\n%Initial q7 s \\\n q7\n%States-marked\n\
        q1 a q7\nx \"b c\" q1 # comment\ns <eps> \"q 0\"\n%Final q9\nq1 <dntcr> x\n";
    let read = read(AutomatonKind::Nfa, text)?.unwrap();

    assert_eq!(read.initial(), ["7", "s", "7"]);
    assert_eq!(
        read.transitions(),
        [
            ("1", Symbol::new(0), "7"),
            ("x", Symbol::new(1), "1"),
            ("s", Symbol::EPSILON, " 0"),
            ("1", Symbol::DONT_CARE, "x"),
        ]
    );
    assert_eq!(read.finals(), ["3", "x", "9"]);
    assert_eq!(read.names.len(), 7);
    assert_eq!(read.automaton.levels, Levels::empty(1));

    Ok(())
}

#[test]
fn nft() -> Result<(), ParseError> {
    let text = "@NFT\n%LevelsNum 3\n%Levels q0:0 q1:1 q5:2\n%Final q2\n%Initial q0\n%States-enum x\n\
        q0 a q1\nq1 <dntcr> q2\nq2 <eps> \"q 3\"\nq2 & \\true\n";
    let read = read(AutomatonKind::Nft, text)?.unwrap();

    assert_eq!(read.initial(), ["q0"]);
    assert_eq!(read.finals(), ["q2"]);
    assert_eq!(
        read.transitions(),
        [
            ("q0", Symbol::new(0), "q1"),
            ("q1", Symbol::DONT_CARE, "q2"),
            ("q2", Symbol::EPSILON, "q 3"),
            ("q2", Symbol::new(1), "\\true"),
        ]
    );
    assert_eq!(read.names.len(), 6);

    assert_eq!(read.automaton.levels.num_levels(), 3);
    let levels = ["q0", "q1", "q2", "q5", "q 3", "\\true"].map(|name| read.level(name));
    assert_eq!(levels, [0, 1, 0, 2, 0, 0].map(Level::new));

    Ok(())
}

#[test]
fn alphabets_of_levels() -> Result<(), ParseError> {
    let mut alphabets = [["a", "b"], ["b", "a"]].map(|names| Alphabet::from_names(names).unwrap());
    let text = "@NFT\n%Levels q:1\np a q\nq a p\nq b p\n";
    let read = read_with(AutomatonKind::Nft, text, &mut alphabets[..])?.unwrap();
    assert_eq!(
        read.transitions(),
        [
            ("p", Symbol::new(0), "q"),
            ("q", Symbol::new(1), "p"),
            ("q", Symbol::new(0), "p"),
        ]
    );

    let mut reader = ExplicitReader::new(AutomatonKind::Nft, text, &mut alphabets[..1]);
    assert_eq!(reader.by_ref().count(), 1);

    assert_eq!(
        reader.finish().unwrap_err(),
        AlphabetError::MissingLevel {
            level: Level::new(1)
        }
        .into()
    );

    Ok(())
}

#[test]
fn ignored_keys() -> Result<(), ParseError> {
    let ignored = "%Epsilon a | b\n%Attribute q0 red\n%Tracks-auto\n%Foo\n%AllStates-enum q1\n";
    let level_keys = "%Levels q0\n%LevelsNumber\n";
    let namings = "%Alphabet-utf-8\n%Alphabet-numbers\n%Alphabet-bits\n%Alphabet-auto\n%States-auto\n\
        %States-enum x\n%Nodes-chars\n";

    for (kind, name, ignored, state_names, num_levels) in [
        (
            AutomatonKind::Nfa,
            "NFA",
            format!("{ignored}{level_keys}"),
            ["0", "1"],
            1,
        ),
        (
            AutomatonKind::Nft,
            "NFT",
            format!("{ignored}{namings}"),
            ["q0", "q1"],
            2,
        ),
    ] {
        let text = format!("@{name}\n{ignored}%Initial q0\n{ignored}q0 a q1\n{ignored}");
        let read = read(kind, &text)?.unwrap();
        let [source, target] = state_names;
        assert_eq!(read.transitions(), [(source, Symbol::new(0), target)]);
        assert_eq!(read.initial(), [source]);
        assert_eq!(read.names.len(), 2);
        assert_eq!(read.automaton.levels, Levels::empty(num_levels));
    }

    Ok(())
}

#[test]
fn empty_automata() -> Result<(), ParseError> {
    for (kind, text) in [
        (AutomatonKind::Nfa, "@NFA"),
        (AutomatonKind::Nft, "@NFT\n# end"),
    ] {
        let read = read(kind, text)?.unwrap();
        assert!(read.transitions.is_empty() && read.automaton.initial.is_empty());
        assert_eq!(read.names.len(), 0);
    }

    let read = read(AutomatonKind::Nfa, "@NFA\n%Initial q1\n%Final q0 q1")?.unwrap();
    assert_eq!(read.initial(), ["1"]);
    assert_eq!(read.finals(), ["0", "1"]);

    Ok(())
}

/// Sections of other types or several ones, keys after the body, formulas of states and lists of names.
#[test]
fn uncovered_texts() -> Result<(), ParseError> {
    for text in [
        "",
        "@NFT\n",
        "@NFA-bits\nq0 a1 q1\n",
        "@NFA\n@NFA\n",
        "@NFA\n%Initial q0 | q1\n",
        "@NFA\n%Final !q0\n",
        "@NFA\n%Final \\true\n",
        "@NFA\nq0 a q1\n%Initial q0\n",
        "@NFA\nq0 a q1\n%Alphabet-auto\n",
        "@NFA\n%States-enum q0 q1\nq0 a q1\n",
    ] {
        assert!(read(AutomatonKind::Nfa, text)?.is_none(), "{text:?}");
    }

    for text in [
        "@NFA\n",
        "@NFT-bits\n",
        "@NFT\nq0 a q1\n%Final q0\n",
        "@NFT\nq0 a q1\n%LevelsNum 2\n",
    ] {
        assert!(read(AutomatonKind::Nft, text)?.is_none(), "{text:?}");
    }

    // Whether the reader covers these is up to it.
    for (kind, text) in [
        (AutomatonKind::Nfa, "@NFA\nq0 a & q1\n"),
        (AutomatonKind::Nfa, "@NFA\nq0 a \\false\n"),
        (
            AutomatonKind::Nfa,
            "@NFA\n%Alphabet-auto\n%Alphabet-marked\nq0 a q1\n",
        ),
        (AutomatonKind::Nft, "@NFT\n%Levels q0:01\n"),
        (AutomatonKind::Nft, "@NFT\n%Levels q0:1 q0:1\n"),
    ] {
        check(kind, text);
    }

    Ok(())
}

#[test]
fn malformed_texts() {
    let error = |text| read(AutomatonKind::Nfa, text).unwrap_err().to_string();
    assert_eq!(
        error("NFA\n"),
        "expecting automaton type (@TYPE), got \"NFA\" instead"
    );
    assert_eq!(
        error("@NFA\nq0 a q1\nq0 a\" q1\n"),
        "misplaced quotes: a_\"_\" q1"
    );
    assert_eq!(
        error("@NFA\nq0 a q1 \\\n"),
        "missing the line that continues \"q0 a q1 \""
    );

    // The reader may leave the error to the reader of the whole format.
    for text in [
        "@NFA\n%InitialStates q0\n",
        "@NFA\n%FinalStates q0\n",
        "@NFA\n%Finalists q0\n",
        "@NFA\n%Initial-x q0\n",
        "@NFA\n%Alphabet-numbers\n",
        "@NFA\n%Alphabet-utf-8\n",
        "@NFA\n%Alphabet-auto\n%States-auto\n",
        "@NFA\n%States-enum q0\nq0 a q1\n",
        "@NFA\nq0 a\n",
        "@NFA\nq0 | q1\n",
        "@NFA\n( a q1\n",
        "@NFA\nq0 a )\n",
        "@NFT\nq0 a\n",
        "@NFT\n%Levels q0\n",
        "@NFT\n%Levels q0:-1\n",
        "@NFT\n%Levels q0:1:0\n",
        "@NFT\n%Levels q0:4294967296\n",
        "@NFT\n%LevelsNum\n",
        "@NFT\n%LevelsNum 1 2\n",
        "@NFT\n%LevelsNum two\n",
        "@NFT\n%Finals q0\n",
        "@NFT\n%LevelsNumber 2\n",
        "@NFT\n%Alphabet-foo\n",
        "@NFT\n%States-numbers\n",
    ] {
        let kind = if text.starts_with("@NFA") {
            AutomatonKind::Nfa
        } else {
            AutomatonKind::Nft
        };

        assert!(!matches!(read(kind, text), Ok(Some(_))), "{text:?}");
    }

    let mut numbers = Numbers;
    let text = "@NFA\nq0 7 q1\nq0 a q1\nq0 8 q1\n";
    let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, &mut numbers);
    assert_eq!(reader.by_ref().count(), 1);
    assert_eq!(reader.next(), None);
    let error = reader.finish().unwrap_err();
    assert_eq!(
        error,
        ParseError::Alphabet(AlphabetError::NotANumber { name: "a".into() })
    );
}

#[test]
fn unmarked_names() -> Result<(), ParseError> {
    let text = "@NFA\n%Initial idle\n%Final idle\nidle open busy\nbusy close idle\n1 open q1\n";
    let read = read(AutomatonKind::Nfa, text)?.unwrap();

    assert_eq!(read.initial(), ["idle"]);
    assert_eq!(read.finals(), ["idle"]);
    assert_eq!(
        read.transitions(),
        [
            ("idle", Symbol::new(0), "busy"),
            ("busy", Symbol::new(1), "idle"),
            ("1", Symbol::new(0), "1"),
        ]
    );

    Ok(())
}

#[test]
fn unread_transitions() -> Result<(), ParseError> {
    let text = "@NFA\nq0 a q1\nq1 b q2\nq2 c q3\n";
    let mut alphabet = Alphabet::new();
    let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, &mut alphabet);
    assert!(reader.next().is_some());
    assert_eq!(reader.finish()?.unwrap().names.num_states(), 4);
    assert_eq!(alphabet.len(), 3);

    Ok(())
}

#[test]
fn given_names() -> Result<(), ParseError> {
    let text = "@NFA\n%Initial x\n%Final last\n\"q1\" \"a\" q1\nq1 b y\n";
    let given = [("1", 1), ("unused", 2), ("last", 9), ("other", 9)];
    let given = given.map(|(name, state)| (name, State::from(state)));

    let mut alphabet: Box<dyn NameToSymbol> = Box::new(Alphabet::new());
    let mut reader = ExplicitReader::new(AutomatonKind::Nfa, text, &mut *alphabet)
        .with_quotes(Quotes::Keep)
        .with_names(StateNames::new(given));

    let transitions = reader.by_ref().collect::<Vec<_>>();
    let automaton = reader.finish()?.unwrap();

    let names = automaton
        .names
        .iter()
        .map(|(name, state)| (name.into_owned(), state))
        .collect::<HashMap<_, _>>();

    assert_eq!(names.len(), 7);
    assert!(given.iter().all(|(name, state)| names[*name] == *state));

    let new = ["x", "\"q1\"", "y"].map(|name| names[name]);
    let [x, quoted, y] = new;
    let states = given.map(|(_, state)| state).into_iter().chain(new);
    assert_eq!(states.collect::<BTreeSet<_>>().len(), 6);

    let [marked, last] = [1, 9].map(State::from);
    assert_eq!(automaton.initial, [x]);
    assert_eq!(automaton.finals, [last]);
    assert_eq!(automaton.names.num_states(), 10);
    assert_eq!(
        transitions,
        [
            (quoted, Symbol::new(0), marked),
            (marked, Symbol::new(1), y)
        ]
    );
    assert_eq!(alphabet.symbol_of("\"a\""), Ok(Symbol::new(0)));

    Ok(())
}

/// Every new name gets the lowest free number above all states in use.
#[test]
fn random_state_names() -> Result<(), ParseError> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);

    for _ in 0..200 {
        let random_name = |rng: &mut Xoshiro256PlusPlus| {
            let prefix = ["", "q", "r7", "x"].choose(rng).unwrap();
            let number = [
                "",
                "0",
                "00",
                "7",
                "12",
                "99",
                "18446744073709551616",
                "9000000000000000000",
                "+1",
            ];

            format!("{prefix}{}", number.choose(rng).unwrap())
        };
        let given = (0..rng.random_range(0..4))
            .map(|_| (random_name(&mut rng), State::from(rng.random_range(0..12))))
            .collect::<HashMap<_, _>>();

        let mut names = StateNames::with_max_number(given.clone(), rng.random_range(0..50));
        let mut expected = given.clone();
        let mut num_states = 0;

        for _ in 0..40 {
            let name = random_name(&mut rng);
            let is_reserved = |state: &State| given.values().any(|reserved| reserved == state);
            let free = (num_states..)
                .map_while(|index| State::new(index).ok())
                .find(|state| !is_reserved(state));

            let state = *expected.entry(name.clone()).or_insert(free.unwrap());
            num_states = num_states.max(state.index() + 1);

            assert_eq!(names.state(&name)?, state, "{name}");
            assert_eq!(names.num_states(), num_states);
        }

        let listed = names.iter().map(|(name, state)| (name.into_owned(), state));
        assert_eq!(listed.collect::<HashMap<_, _>>(), expected);
    }

    Ok(())
}

/// The states and transitions by names, as the reader of the whole format gives them.
#[derive(Debug, PartialEq, Eq)]
struct Named {
    initial: BTreeSet<String>,
    final_states: BTreeSet<String>,
    transitions: Vec<[String; 3]>,
}

impl Named {
    fn of_intermediate(automaton: &IntermediateAutomaton<'_>) -> Named {
        let [initial, final_states] =
            [&automaton.initial_formula, &automaton.final_formula].map(|formula| {
                formula
                    .iter()
                    .flat_map(|formula| formula.view().operands())
                    .map(|state| state.name().to_owned())
                    .collect()
            });
        let transitions = automaton.transitions.iter().map(|transition| {
            let (symbol, target) = transition.symbols_and_target().unwrap();
            let symbol = symbol.as_operand().unwrap();

            [&transition.source, symbol, target].map(|operand| operand.name().to_owned())
        });

        Named {
            initial,
            final_states,
            transitions: transitions.collect(),
        }
    }

    fn of_explicit(read: &Read, symbols: &[String]) -> Named {
        let owned = |names: Vec<&str>| names.into_iter().map(str::to_owned).collect();

        Named {
            initial: owned(read.initial()),
            final_states: owned(read.finals()),
            transitions: read
                .transitions()
                .into_iter()
                .map(|(source, symbol, target)| {
                    [source, &symbols[symbol.value() as usize], target].map(str::to_owned)
                })
                .collect(),
        }
    }
}

/// Gives every name a new symbol, even if it had one.
#[derive(Default)]
struct Log(Vec<String>);

impl NameToSymbol for Log {
    fn symbol_of(&mut self, name: &str) -> Result<Symbol, AlphabetError> {
        self.0.push(name.to_owned());
        Ok(Symbol::new(u32::try_from(self.0.len() - 1).unwrap()))
    }
}

/// The outcome of the reader, compared with the reader of the whole format.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Read,
    Uncovered,
    Malformed,
}

fn check(kind: AutomatonKind, text: &str) -> Outcome {
    let mut log = Log::default();
    let read = read_with(kind, text, &mut log);
    let intermediate = IntermediateAutomaton::parse_all(text, Quotes::Drop);

    match read {
        Ok(None) => Outcome::Uncovered,
        Ok(Some(read)) => {
            let expected = Named::of_intermediate(&intermediate.unwrap()[0]);
            assert_eq!(Named::of_explicit(&read, &log.0), expected, "{text}");

            Outcome::Read
        }
        Err(error) => {
            assert_eq!(intermediate, Err(error), "{text}");
            Outcome::Malformed
        }
    }
}

/// A text of tokens that often is an automaton.
fn random_text(rng: &mut Xoshiro256PlusPlus) -> String {
    const TOKENS: [&str; 18] = [
        "q0", "q1", "q2", "q10", "a", "b", "q", "\"q 1\"", "\"&\"", "&", "!", "(", ")", "\\true",
        "#", "\"", "\\\n", "%x",
    ];

    let token = |rng: &mut Xoshiro256PlusPlus, num_rare: usize| {
        if rng.random_ratio(1, 30) {
            TOKENS[TOKENS.len() - 1 - rng.random_range(0..num_rare)]
        } else {
            TOKENS[rng.random_range(0..7)]
        }
    };

    let mut text = [
        "@NFA\n",
        "@NFA-explicit\n",
        "@NFA\n%States-marked\n%Nodes-marked\n",
    ]
    .choose(rng)
    .unwrap()
    .to_string();

    for key in ["%Alphabet-auto", "%Final", "%Initial"] {
        if rng.random() {
            text.push_str(key);
            if key != "%Alphabet-auto" {
                let num_states = rng.random_range(0..4);
                (0..num_states).for_each(|_| text.extend([" ", token(rng, 7)]));
            }

            text.push('\n');
        }
    }

    for _ in 0..rng.random_range(0..6) {
        let num_tokens = if rng.random_ratio(1, 30) {
            rng.random_range(0..6)
        } else {
            3
        };

        (0..num_tokens).for_each(|_| text.extend([token(rng, 11), " "]));
        text.push('\n');
    }

    text
}

#[test]
fn random_texts() {
    let mut num_read = 0;
    let mut num_malformed = 0;

    for seed in 0..5000 {
        let text = random_text(&mut Xoshiro256PlusPlus::seed_from_u64(seed));

        match check(AutomatonKind::Nfa, &text) {
            Outcome::Read => num_read += 1,
            Outcome::Uncovered => {}
            Outcome::Malformed => num_malformed += 1,
        }
    }

    assert!(
        num_read > 1000 && num_malformed > 100,
        "{num_read} {num_malformed}"
    );
}
