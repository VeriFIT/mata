//! Reading NFAs with numbered states and symbols, and building them from names.

mod bitvectors;
mod intervals;
mod printing;

use std::array;
use std::collections::{BTreeSet, HashMap};

use mata_core::alphabet::{NameToSymbol, Numbers};
use mata_core::mintermization::Mintermization;
use mata_core::nfa::{IntervalNfaReader, NfaBuilder, NfaReader};
use mata_core::nft::{IntervalNftReader, NftReader};
use mata_core::parser::{
    FinalStates, IntermediateAutomaton, Named, ParseError, Quotes, StateNames, read_symbol,
};
use mata_core::{Alphabet, AlphabetError, Nfa, State, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use crate::nth_state;

fn read(text: &str) -> Result<Named<Nfa>, ParseError> {
    NfaReader::new().read(text, &mut Alphabet::new())
}

/// The names of the states in printed automata with up to ten states, for readers that are to keep the numbers.
pub(crate) fn printed_names() -> [(&'static str, State); 10] {
    let names = ["q0", "q1", "q2", "q3", "q4", "q5", "q6", "q7", "q8", "q9"];
    array::from_fn(|index| (names[index], nth_state(index)))
}

fn message(text: &str) -> String {
    read(text).unwrap_err().to_string()
}

fn names(automaton: &Named<Nfa>) -> HashMap<String, State> {
    automaton
        .names
        .iter()
        .map(|(name, state)| (name.into_owned(), state))
        .collect()
}

/// Reads `text` token by token, so that every new name gets the lowest number that is neither in use nor in `given`.
fn read_simply(
    text: &str,
    quotes: Quotes,
    given: &HashMap<String, State>,
    alphabet: &mut Alphabet,
) -> Result<(Nfa, HashMap<String, State>), ParseError> {
    let automaton = &IntermediateAutomaton::parse_all(text, quotes)?[0];
    let mut names = given.clone();
    let mut nfa = Nfa::new();
    let mut state = |nfa: &mut Nfa, name: &str| {
        let free = (nfa.num_states()..State::MAX_STATES)
            .map(nth_state)
            .find(|free| !given.values().any(|reserved| reserved == free));

        let state = *names.entry(name.to_owned()).or_insert(free.unwrap());
        nfa.delta.allocate(state.index() + 1);

        state
    };

    let initial = automaton.initial_formula.iter();
    for operand in initial.flat_map(|formula| formula.view().operands()) {
        let initial = state(&mut nfa, operand.name());
        nfa.initial.insert(initial);
    }

    for transition in &automaton.transitions {
        let (symbol, target) = transition.symbols_and_target().unwrap();
        let source = state(&mut nfa, transition.source.name());
        let symbol = read_symbol(symbol.as_operand().unwrap().name(), alphabet)?;
        let target = state(&mut nfa, target.name());
        nfa.delta.insert(source, symbol, target);
    }

    match automaton.final_states()? {
        FinalStates::Named(finals) => {
            for name in finals {
                let state = state(&mut nfa, name);
                nfa.finals.insert(state);
            }
        }
        FinalStates::AllBut(others) => {
            nfa.finals.extend(
                names
                    .iter()
                    .filter(|(name, _)| !others.contains(&name.as_str()))
                    .map(|(_, &state)| state),
            );
        }
    }

    Ok((nfa, names))
}

/// A text with an automaton whose namings and final states take all forms.
fn random_text(rng: &mut Xoshiro256PlusPlus) -> String {
    const STATES: [&str; 6] = ["q0", "q1", "q2", "q30", "\"q 4\"", "q"];
    const SYMBOLS: [&str; 6] = ["a", "b", "7", "<eps>", "<dntcr>", "\"a b\""];
    let state = |rng: &mut Xoshiro256PlusPlus| *STATES.choose(rng).unwrap();

    let mut text = [
        "@NFA\n",
        "@NFA-explicit\n%Alphabet-auto\n",
        "@NFA\n%States-enum q0 q1 q2 q30 \"q 4\" q\n",
    ]
    .choose(rng)
    .unwrap()
    .to_string();

    if rng.random() {
        text.push_str("%Initial");
        (0..rng.random_range(0..3)).for_each(|_| text.extend([" ", state(rng)]));
        text.push('\n');
    }

    let (separator, prefix) = [(" ", ""), (" | ", ""), (" & ", "! ")].choose(rng).unwrap();
    let finals = (0..rng.random_range(0..4))
        .map(|_| format!("{prefix}{}", state(rng)))
        .collect::<Vec<_>>();

    let finals = match rng.random_range(0..8) {
        0 => "\\true".to_owned(),
        1 => "\\false".to_owned(),
        _ => finals.join(separator),
    };

    text.extend(["%Final ", &finals, "\n"]);

    for _ in 0..rng.random_range(0..6) {
        let symbol = SYMBOLS.choose(rng).unwrap();
        text.extend([state(rng), " ", symbol, " ", state(rng), "\n"]);
    }

    text
}

#[test]
fn random_automata() -> Result<(), ParseError> {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut num_explicit = 0;

    for _ in 0..3000 {
        let text = random_text(&mut rng);
        let given = ["0", "1", "q2", "unused", " 4"]
            .map(|name| (name.to_owned(), State::from(rng.random_range(0..9))));

        let given = given[..rng.random_range(0..=given.len())]
            .iter()
            .cloned()
            .collect::<HashMap<_, _>>();

        let given_names = given
            .iter()
            .map(|(name, &state)| (name.as_str(), state))
            .collect::<Vec<_>>();

        // Listed names never have quotes, so names that keep them would not be found.
        let quotes = if rng.random() && !text.contains("enum") {
            Quotes::Keep
        } else {
            Quotes::Drop
        };

        let mut alphabet = Alphabet::new();
        let reader = NfaReader::new()
            .with_names(&given_names)
            .with_quotes(quotes);

        let read = reader.read(&text, &mut alphabet)?;

        let mut expected_alphabet = Alphabet::new();
        let (expected, expected_names) =
            read_simply(&text, quotes, &given, &mut expected_alphabet)?;

        assert!(read.automaton.is_identical(&expected), "{text}{given:?}");
        assert_eq!(names(&read), expected_names, "{text}{given:?}");
        assert_eq!(alphabet, expected_alphabet, "{text}");

        if let Some(explicit) = reader.read_explicit(&text, &mut Alphabet::new())? {
            num_explicit += 1;
            assert!(
                explicit.automaton.is_identical(&expected),
                "{text}{given:?}"
            );
            assert_eq!(names(&explicit), expected_names, "{text}{given:?}");
        }
    }

    assert!((500..2500).contains(&num_explicit), "{num_explicit}");

    Ok(())
}

/// The states get their numbers in the order that the docs of each reader give, whatever the order of the keys is.
#[test]
fn numbers_of_states() -> Result<(), ParseError> {
    let numbers = |names: &StateNames, order: &str| {
        let mut names = names.iter().collect::<Vec<_>>();
        names.sort_by_key(|&(_, state)| state);
        assert!(names.iter().map(|(name, _)| &**name).eq(order.split(' ')));
    };

    for keys in ["%Final f\n%Initial i\n", "%Initial i\n%Final f\n"] {
        for (kind, label) in [("NFA-explicit", "a"), ("NFA-bits", "a0")] {
            let text = format!("@{kind}\n{keys}t {label} e\n");
            numbers(&read(&text)?.names, "i t e f");
        }

        let text = format!("@NFA-intervals\n{keys}t [1-2] e\n");
        numbers(&IntervalNfaReader::new().read(text)?.names, "i f t e");

        for keys in [
            format!("%Levels l:0\n{keys}"),
            format!("{keys}%Levels l:0\n"),
        ] {
            let text = format!("@NFT-explicit\n%LevelsNum 1\n{keys}t 1 e\n");
            numbers(
                &NftReader::new().read(text, &mut Numbers)?.names,
                "i f l t e",
            );

            let text = format!("@NFT-intervals\n%LevelsNum 1\n{keys}t [1-2] e\n");
            numbers(&IntervalNftReader::new().read(text)?.names, "i f l t e");
        }
    }

    Ok(())
}

#[test]
fn bitvectors() -> Result<(), ParseError> {
    let given = [("0", State::from(4))];
    let reader = NfaReader::new().with_names(&given);

    for finals in ["!q1", "(!q1)"] {
        let text = format!("@NFA-bits\n%Initial q0\n%Final {finals}\nq0 a0 | a1 q1\nq1 a0 q2\n");
        let named = reader.read(&text, &mut Numbers)?;
        let [initial, middle, last] = [4, 5, 6].map(State::from);

        assert_eq!(*named.automaton.initial, [initial]);
        assert_eq!(named.automaton.finals.to_sorted(), [initial, last]);
        assert_eq!(named.automaton.delta[initial].num_transitions(), 2);
        assert_eq!(named.automaton.delta[middle].num_transitions(), 1);
    }

    Ok(())
}

/// Every set of the symbols is a minterm.
#[test]
fn many_minterms() -> Result<(), ParseError> {
    let text = |num_symbols: usize| {
        let transitions = (0..num_symbols).map(|symbol| format!("q0 a{symbol} q1\n"));
        format!("@NFA-bits\n{}", transitions.collect::<String>())
    };

    let nfa = read(&text(8))?.automaton;
    assert_eq!(nfa.delta.num_transitions(), 255);

    let max_nodes = 10_000;
    let reader = NfaReader::new().with_max_nodes(max_nodes);
    assert!(reader.read(text(8), &mut Numbers).is_ok());

    let error = reader.read(text(40), &mut Numbers).unwrap_err();
    assert_eq!(error, ParseError::TooManyNodes { max_nodes });

    Ok(())
}

#[test]
fn several_sections() -> Result<(), ParseError> {
    let bits = |formula| format!("@NFA-bits\n%Initial q0\n%Final q1\nq0 {formula} q1\n");
    let explicit = "@NFA\n%Initial q0\n%Final q1\nq0 a q1\n";

    let texts = [explicit, &bits("a0 & !a1"), &bits("(!a0 & a1)"), explicit].map(str::to_owned);
    let text = texts.concat();

    let mut alphabet = Alphabet::new();
    let automata = NfaReader::new().read_all(&text, &mut alphabet)?;
    let [first, left, right, last] = [0, 1, 2, 3].map(|index| &automata[index].automaton);

    assert_eq!(automata.len(), 4);
    assert!(first.is_identical(last));
    assert!(left.is_disjoint_from(right));
    assert_eq!(first.delta.used_keys(), alphabet.symbol("a").as_slice());

    // On its own, every text over bits has the first minterm.
    let [left, right] = [1, 2].map(|index| Nfa::parse(&texts[index], &mut Numbers));
    assert!(left?.is_identical(&right?));

    assert!(
        NfaReader::new()
            .read_all("# nothing\n", &mut alphabet)?
            .is_empty()
    );

    for (other, message) in [
        (
            "@NFT\n",
            "The type of input automaton is 'NFT'. Required is 'NFA'",
        ),
        (
            "@Regex\na\n",
            "The type of input automaton is 'Regex'. Required is 'NFA'",
        ),
        (&bits("(a0"), &message(&bits("(a0"))),
    ] {
        let text = format!("{text}{other}");
        let error = NfaReader::new().read_all(&text, &mut alphabet).unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    Ok(())
}

#[test]
fn divided_automata() -> Result<(), Box<dyn std::error::Error>> {
    let text = concat!(
        "@NFA-bits\n%Initial q1\n%Final q0\nq1 a0 q0\nq0 a1 q0\n",
        "@NFA-bits\n%Initial q0\n%Final !q0\nq0 (a0 | a1) q1\n",
    );

    let given = [("1", State::from(3))];
    let reader = NfaReader::new().with_names(&given);
    let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop)?;
    let mintermized = Mintermization::new().mintermize_all(&automata)?;
    let expected = reader.read_all(text, &mut Numbers)?;

    for (automaton, expected) in mintermized.iter().zip(&expected) {
        let nfa = reader.read_automaton(automaton, &mut Numbers)?.automaton;
        assert!(nfa.is_identical(&expected.automaton));
    }

    let nfa = reader.read_automaton(&automata[0], &mut Numbers)?.automaton;
    assert_eq!(*nfa.initial, [State::from(3)]);
    assert_eq!(nfa.delta.num_transitions(), 4);

    for (kind, text) in [("NFT", "@NFT\n"), ("NFA-intervals", "@NFA-intervals\n")] {
        let automaton = &IntermediateAutomaton::parse_all(text, Quotes::Drop)?[0];
        let error = reader.read_automaton(automaton, &mut Numbers).unwrap_err();
        let expected = ParseError::WrongKind {
            kind: kind.to_owned(),
            required: "NFA",
        };

        assert_eq!(error, expected);
    }

    Ok(())
}

#[test]
fn unmarked_states() -> Result<(), ParseError> {
    let automaton = read("@NFA\n%States-auto\n%Nodes-auto\n%Alphabet-auto\n%Initial q0\nq0 a p\n")?;
    let expected = [("q0", 0), ("p", 1)].map(|(name, state)| (name.to_owned(), State::from(state)));
    assert_eq!(names(&automaton), HashMap::from(expected));

    Ok(())
}

#[test]
fn operators_as_names() -> Result<(), ParseError> {
    let text = "@NFA\nq0 (a1 & a2) & q0\nq0 !a1 & q0\nq0 (a1 | a2) & q0\nq0 (a1) & q0\n";
    let mut alphabet = Alphabet::new();
    let nfa = Nfa::parse(text, &mut alphabet)?;

    let expected = ["&", "!", "|", "1"].map(|name| alphabet.symbol_of(name));
    let expected = expected.into_iter().collect::<Result<BTreeSet<_>, _>>()?;
    assert_eq!(alphabet.len(), 4);
    assert_eq!(expected.len(), 4);
    assert!(nfa.delta.used_keys().iter().eq(&expected));

    for text in ["@NFA\nq0 (a1) & a2 & q1\n", "@NFA\nq0 a1 | a2 & q1\n"] {
        let read = NfaReader::new().read(text, &mut alphabet)?;
        let expected =
            [("0", 0), ("&", 1)].map(|(name, state)| (name.to_owned(), State::from(state)));

        assert_eq!(names(&read), HashMap::from(expected));
    }

    Ok(())
}

#[test]
fn rejected_texts() {
    assert_eq!(
        message(""),
        "The number of sections in the input file is '0'. Required is '1'."
    );
    assert_eq!(
        message("@NFA\nq0 a q1\n@NFA\n"),
        "The number of sections in the input file is '2'. Required is '1'."
    );
    assert_eq!(
        message("@NFT\n"),
        "The type of input automaton is 'NFT'. Required is 'NFA'"
    );
    assert_eq!(
        message("@NFA-intervals\nq0 [a-c] q1\n"),
        "The type of input automaton is 'NFA-intervals'. Required is 'NFA'"
    );
    assert_eq!(
        message("@NFA\nq0 a\n"),
        "Malformed explicit NFA transition [q0, a]: expected exactly 3 tokens (state, symbol, state), got 2"
    );
    assert_eq!(
        message("@NFA\nq0 ! ( a1 a2 & )\n"),
        "Malformed transition from 'q0': expected a symbol formula and a target state"
    );

    let error = Nfa::parse("@NFA\nq0 a q1\n", &mut Numbers).unwrap_err();
    assert_eq!(
        error,
        ParseError::Alphabet(AlphabetError::NotANumber { name: "a".into() })
    );
}

#[test]
fn malformed_texts() {
    for body in [
        "%Initial q0\nq0\n",
        "%Initial q0 q1\n%Final\nq0 a b q1\n",
        "%Initial (q0\n",
        "%Initial q0\n%Final q0\nq0 \"a q0\n",
    ] {
        let text = format!("@NFA-explicit\n%Alphabet-auto\n{body}");
        assert!(Nfa::parse(&text, &mut Alphabet::new()).is_err(), "{text}");
    }

    for text in ["%Initial q0\n", "@\n"] {
        assert!(Nfa::parse(text, &mut Alphabet::new()).is_err(), "{text}");
    }
}

#[test]
fn line_ends_of_windows() -> Result<(), ParseError> {
    for text in [
        "@NFA-explicit\n%Initial q0\n%Final q1\nq0 a q1\nq1 b q1\n",
        "@NFA-bits\n%Initial q0\n%Final q1\nq0 (a0 & !a1) q1\nq1 (a0 | a1) q1\n",
    ] {
        let nfa = Nfa::parse(text, &mut Alphabet::new())?;
        let same = Nfa::parse(text.replace('\n', "\r\n"), &mut Alphabet::new())?;
        assert!(same.is_identical(&nfa), "{same}");
    }

    Ok(())
}

#[test]
fn built_from_names() -> Result<(), ParseError> {
    let mut alphabet = Alphabet::new();
    let mut builder = NfaBuilder::new(StateNames::new([("&", State::from(1))]), &mut alphabet);
    builder.add_initial("!")?;
    builder.add_transition("!", "<eps>", "&")?;
    builder.add_transition("&", "a|b", "\\true")?;
    builder.add_finals(&FinalStates::AllBut(vec!["&"]))?;

    let named = builder.build();
    let [first, second, third] = [0, 1, 2].map(State::from);

    assert_eq!(*named.automaton.initial, [first]);
    assert_eq!(named.automaton.finals.to_sorted(), [first, third]);
    assert!(
        named
            .automaton
            .delta
            .contains(first, Symbol::EPSILON, second)
    );
    assert!(
        named
            .automaton
            .delta
            .contains(second, alphabet.symbol_of("a|b")?, third)
    );
    assert_eq!(names(&named).len(), 3);

    Ok(())
}
