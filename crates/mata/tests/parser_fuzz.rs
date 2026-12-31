//! The `.mata` parser must turn any input into an automaton or an error, never a crash.

use mata::nfa::NfaReader;
use mata::nft::NftReader;
use mata::{Alphabet, Nfa, Nft, regex};
use proptest::prelude::*;

/// Lines of an automaton, and some built from any tokens of the format, so that most inputs get deep into the parser.
fn line() -> impl Strategy<Value = String> {
    let token = prop_oneof![
        Just("@NFA-explicit".to_owned()),
        Just("@NFA-bits".to_owned()),
        Just("@NFT-explicit".to_owned()),
        Just("%Alphabet-auto".to_owned()),
        Just("%Alphabet-enum".to_owned()),
        Just("%Initial".to_owned()),
        Just("%Final".to_owned()),
        Just("%States-enum".to_owned()),
        Just("%Levels".to_owned()),
        Just("q0".to_owned()),
        Just("q1".to_owned()),
        Just("q".to_owned()),
        Just("a".to_owned()),
        Just("0".to_owned()),
        Just("<eps>".to_owned()),
        Just("&".to_owned()),
        Just("|".to_owned()),
        Just("!".to_owned()),
        Just("(".to_owned()),
        Just(")".to_owned()),
        Just("\"".to_owned()),
        Just("\\".to_owned()),
        Just("#".to_owned()),
        Just("true".to_owned()),
        Just("false".to_owned()),
        "[ -~]{0,3}",
    ];

    let tokens = proptest::collection::vec(token, 0..6).prop_map(|tokens| tokens.join(" "));
    prop_oneof![
        3 => "q[01] [a0] q[01]",
        1 => "%(Initial|Final)( q[01]){0,2}",
        1 => tokens,
    ]
}

fn text() -> impl Strategy<Value = String> {
    let header = prop_oneof![
        Just("@NFA-explicit\n%Alphabet-auto\n"),
        Just("@NFA-bits\n%Alphabet-auto\n"),
        Just("@NFA-explicit\n"),
        Just(""),
    ];

    (header, proptest::collection::vec(line(), 0..8))
        .prop_map(|(header, lines)| format!("{header}{}\n", lines.join("\n")))
}

/// Texts without a transition are read too, but they are not among the `num_cases` cases.
fn config(num_cases: u32) -> ProptestConfig {
    ProptestConfig {
        max_global_rejects: 20 * num_cases,
        ..ProptestConfig::with_cases(num_cases)
    }
}

proptest! {
    #![proptest_config(config(2000))]

    #[test]
    fn automata(text in text()) {
        if let Ok(nfa) = text.parse::<Nfa>() {
            prop_assert!(nfa.to_string().parse::<Nfa>()?.is_equivalent_to(&nfa));
        }

        let mut sigma = Alphabet::new();
        let automata = NfaReader::new().read_all(&text, &mut sigma).unwrap_or_default();
        let mut num_transitions = 0;

        // Whatever was accepted is a usable automaton.
        for named in automata {
            let nfa = named.automaton;
            num_transitions += nfa.delta.num_transitions();
            prop_assert_eq!(nfa.is_lang_empty(), nfa.find_accepted_word().is_none());

            let mut printed = String::new();
            prop_assert!(nfa.write_mata(&sigma, &mut printed).is_ok());
            let read = NfaReader::new().read(&printed, &mut sigma)?.automaton;
            prop_assert!(read.is_equivalent_to(&nfa), "{}", printed);
        }

        prop_assume!(num_transitions > 0);
    }

    #[test]
    fn regexes(pattern in "[ab()|*+?{}\\[\\]^$\\\\.,0-9-]{0,12}") {
        if let Ok(nfa) = regex::parse(&pattern) {
            prop_assert!(nfa.minimize().is_equivalent_to(&nfa));
        }
    }
}

/// Lines of transducer text.
fn nft_line() -> impl Strategy<Value = String> {
    let token = prop_oneof![
        Just("%Initial".to_owned()),
        Just("%Final".to_owned()),
        Just("%Levels".to_owned()),
        Just("%LevelsNum".to_owned()),
        Just("%Alphabet-auto".to_owned()),
        "q[0-3]",
        "q[0-3]:[0-3]",
        "q[0-3]:[0-9:x-]{0,3}",
        "-?[0-4]",
        Just("<eps>".to_owned()),
        Just("<dntcr>".to_owned()),
        Just("a".to_owned()),
        "[ -~]{0,3}",
    ];

    let tokens = proptest::collection::vec(token, 0..6).prop_map(|tokens| tokens.join(" "));
    prop_oneof![
        3 => "q0 [a0] q[01]|q1 [a0] q0",
        1 => "%Levels q1:1|%(Initial|Final) q0",
        1 => tokens,
    ]
}

proptest! {
    #![proptest_config(config(4000))]

    #[test]
    fn transducers(
        header in prop_oneof![Just("@NFT-explicit\n"), Just("@NFT\n"), Just("@NFT-bits\n"), Just("")],
        lines in proptest::collection::vec(nft_line(), 0..8),
    ) {
        let text = format!("{header}{}\n", lines.join("\n"));

        if let Ok(nft) = text.parse::<Nft>() {
            prop_assert!(nft.to_string().parse::<Nft>()?.is_equivalent_to(&nft)?);
        }

        let mut sigma = Alphabet::new();
        let transducers = NftReader::new().read_all(&text, &mut sigma).unwrap_or_default();
        let mut num_transitions = 0;

        // Whatever was accepted is a usable transducer.
        for named in transducers {
            let nft = named.automaton;
            num_transitions += nft.automaton().delta.num_transitions();
            prop_assert_eq!(nft.check_levels(), Ok(()));
            prop_assert_eq!(nft.inverted().is_lang_empty(), nft.is_lang_empty());

            let mut printed = String::new();
            prop_assert!(nft.write_mata(&sigma, &mut printed).is_ok());
            let read = NftReader::new().read(&printed, &mut sigma)?.automaton;
            prop_assert!(read.is_equivalent_to(&nft)?, "{}", printed);
        }

        prop_assume!(num_transitions > 0);
    }
}
