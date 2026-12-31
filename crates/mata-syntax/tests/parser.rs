//! Sections of the `.mata` format and the automata in them.

use std::assert_matches;
use std::io::{self, BufReader, Read};

use mata_syntax::parser::{
    AlphabetKind, AutomatonKind, FinalStates, Formula, FormulaRef, IntermediateAutomaton, Lines,
    NamedToken, NamingScheme, Node, Operand, OperandKind, Operator, ParseError, Quotes, Root,
    Section, Sections, quote_name, read_section, read_symbol, symbol_text,
};
use mata_types::alphabet::Numbers;
use mata_types::{Alphabet, AlphabetError, Symbol};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

/// The only section of `text`.
fn section(text: &str) -> Section<'_> {
    let sections = Sections::new(text).collect::<Result<Vec<_>, _>>().unwrap();
    let [section] = <[_; 1]>::try_from(sections).unwrap();

    section
}

fn body(text: &str) -> Vec<Vec<String>> {
    section(text)
        .lines()
        .map(|line| line.iter().map(ToString::to_string).collect())
        .collect()
}

/// The only automaton in `text`.
fn automaton(text: &str) -> IntermediateAutomaton<'_> {
    let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop).unwrap();
    let [automaton] = <[_; 1]>::try_from(automata).unwrap();

    automaton
}

fn error(text: &str) -> String {
    IntermediateAutomaton::parse_all(text, Quotes::Drop)
        .unwrap_err()
        .to_string()
}

fn names<'a>(formula: Option<&'a Formula<'_>>) -> Vec<&'a str> {
    formula
        .iter()
        .flat_map(|formula| formula.view().operands())
        .map(Operand::name)
        .collect()
}

#[test]
fn keys() {
    let text =
        "@Type\r\n%b     v1  v2\t\tv3 # v4\n%a\n%b v1#v5\n%c (x \"y@%\")\r\n%d \"\" \"a b \"\n";
    let section = section(text);
    assert_eq!(section.kind, "Type");
    assert_eq!(
        section.keys.keys().copied().collect::<Vec<_>>(),
        ["a", "b", "c", "d"]
    );
    assert_eq!(section.keys["a"].len(), 0);
    assert_eq!(section.keys["b"], ["v1", "v2", "v3", "v1"]);
    assert_eq!(section.keys["c"], ["(", "x", "y@%", ")"]);
    assert_eq!(section.keys["d"], ["", "a b "]);
    assert_eq!(section.lines().len(), 0);
}

#[test]
fn body_tokens() {
    let text =
        " \n\n\t\n# comment\n   #another\n  @Ty#pe\n#\n%key\na\n   b0 b1\x0Bb2 #b3\n(b  c d)(e";
    assert_eq!(section(text).kind, "Ty");
    assert_eq!(
        body(text),
        [
            vec!["a"],
            vec!["b0", "b1", "b2"],
            vec!["(", "b", "c", "d", ")", "(", "e"]
        ]
    );
    assert_eq!(
        body("@T\na x & !b&c|(a& !b)"),
        [[
            "a", "x", "&", "!", "b", "&", "c", "|", "(", "a", "&", "!", "b", ")"
        ]]
    );
}

#[test]
fn continued_lines() {
    assert_eq!(
        body("@T\na \\\nb\\\n\n  # c\\\n c\nd"),
        [vec!["a", "b", "c"], vec!["d"]]
    );
    assert_eq!(body("@T\n\\\n# \\\na\n"), [["a"]]);
    assert_eq!(body("@T\na # b \\\nc\n"), [["a", "c"]]);
    assert_eq!(
        section("@T\n%k a \\\n%b \\\nc\n").keys["k"],
        ["a", "%b", "c"]
    );

    // A lone backslash has no line to continue.
    assert_eq!(body("@T\na\n\\\n# b\\"), [["a"]]);
}

#[test]
fn quoted_tokens() {
    let text = r#"@T
"" "a b" "%k" "&" & "\"he's \/\" \\" ("x")
'"#;
    assert_eq!(
        body(text),
        [
            vec!["", "a b", "%k", "&", "&", r#""he's \/" \"#, "(", "x", ")"],
            vec!["'"]
        ]
    );

    let section = section(text);
    let line = section.lines().next().unwrap();
    assert!(line[3].is_quoted() && !line[4].is_quoted());
    assert_eq!(line[5].source(), r#""\"he's \/\" \\""#);
    assert_eq!(line[1].name(Quotes::Keep), r#""a b""#);
    assert_eq!(line[4].name(Quotes::Keep), "&");
    assert_eq!(line[5].name(Quotes::Keep), r#"""he's \/" \""#);
}

#[test]
fn several_sections() -> Result<(), ParseError> {
    let text = "@A\n%k\n@Regex\n%@ \" anything\n b \\\n@B\nb\n# end\n";
    let sections = Sections::new(text).collect::<Result<Vec<_>, _>>()?;
    let kinds = sections.iter().map(|section| section.kind);
    assert!(kinds.eq(["A", "Regex", "B"]));
    assert!(sections[1].keys.is_empty() && sections[1].lines().len() == 0);

    assert_eq!(Sections::new("").next(), None);
    assert_eq!(Sections::new(" \n# comment").next(), None);

    let mut failing = Sections::new("@A\n@B %\n@C\n");
    assert!(failing.next().unwrap().is_ok());
    assert!(failing.next().unwrap().is_err());
    assert_eq!(failing.next(), None);

    Ok(())
}

#[test]
fn malformed_sections() {
    for (text, message) in [
        (
            "@\nType\n",
            "expecting automaton type (@TYPE), got \"@\" instead",
        ),
        (
            "%k\n",
            "expecting automaton type (@TYPE), got \"%k\" instead",
        ),
        ("\\", "expecting automaton type (@TYPE), got \"\\\" instead"),
        (
            "\u{e9}@T\n",
            "expecting automaton type (@TYPE), got \"\u{e9}@T\" instead",
        ),
        (
            "\"@T\"\n",
            "expecting automaton type (@TYPE), got \"\"@T\"\" instead",
        ),
        (
            "@T  a #b\n",
            "invalid trailing characters \"a #b\" on the line \"@T  a #b\"",
        ),
        (
            "@T\\\n%k\n",
            "invalid trailing characters \"\\\" on the line \"@T\\\"",
        ),
        ("@T\n%k \"a\\\"b\n\"\n", "missing ending quotes: a\"b"),
        ("@T\n\"\\\n\"", "missing ending quotes: "),
        ("@T\n\"a\\\\", "missing ending quotes: a\\"),
        ("@T\na\"b\" c\n", "misplaced quotes: a_\"_\"b\" c"),
        ("@T\n!\"b\" c\n", "misplaced quotes: !_\"_\"b\" c"),
        ("@T\nx \"a\\\"\"b c\n", "misplaced quotes: \"a\"_\"_b c"),
        (
            "@T\nx a|b@c %d\n",
            "misplaced character '@' in string \"a|b@c %d\"",
        ),
        ("@T\nx %b%c\n", "misplaced character '%' in string \"%b%c\""),
        ("@T\nx @b c\n", "invalid position of @TYPE: x @b c"),
        ("@T\n%k %b\n", "invalid position of %KEY: %k %b"),
        ("@T\nx \\\n  a %b \\\n", "invalid position of %KEY: a %b "),
        ("@T\n% a \\\n b\n", "%KEY name missing: b"),
        ("@T\n%&\n", "%KEY name missing: %&"),
        ("@T\na\nb c \\", "missing the line that continues \"b c \""),
        (
            "@T\n%k a \\\n\n# b\n",
            "missing the line that continues \"%k a \"",
        ),
        (
            "@T\na \\\nb\\\n@U\nc\n",
            "missing the line that continues \"b\"",
        ),
    ] {
        let error = Sections::new(text).find_map(Result::err);
        assert_eq!(
            error.map(|error| error.to_string()).as_deref(),
            Some(message),
            "{text:?}"
        );
    }
}

#[test]
fn printed_section() {
    let text = "@NFA # x\n%b  1 2\nq0  \"a\" & q1\n%a\nq1 (b) q2\n";
    let printed = section(text).to_string();
    let read = section(&printed);
    assert_eq!(read.kind, "NFA");
    assert_eq!(read.keys, section(text).keys);
    assert_eq!(body(&printed), body(text));

    let keys = printed
        .lines()
        .filter_map(|line| line.strip_prefix('%')?.split_whitespace().next());

    assert!(keys.eq(["a", "b"]));
    assert!(!printed.contains('"'));
}

#[test]
fn sections_of_a_stream() -> io::Result<()> {
    let parts = [
        "# start\n  @A\n%k v\n# @B\n a \\\n\n b\n",
        "@Regex\n \n",
        "@B\nb",
    ];
    let text = parts.concat();

    for capacity in [1, 3, 1000] {
        let mut input = BufReader::with_capacity(capacity, text.as_bytes());
        let mut kinds = Vec::new();
        while let Some(text) = read_section(&mut input)? {
            let sections = Sections::new(&text).collect::<Result<Vec<_>, _>>().unwrap();
            kinds.extend(sections.iter().map(|section| section.kind.to_owned()));
        }

        assert_eq!(kinds, ["A", "Regex", "B"], "{capacity}");
    }

    let mut input = text.as_bytes();
    read_section(&mut input)?;
    assert_eq!(input, "@Regex\n \n@B\nb".as_bytes());

    assert_eq!(read_section(&mut " \n# no section\n".as_bytes())?, None);

    let text = read_section(&mut "x\n@A\n".as_bytes())?.unwrap();
    let mut sections = Sections::new(&text);
    assert!(sections.next().unwrap().is_err());
    assert_eq!(sections.next(), None);

    let error = read_section(&mut b"@A\n\xff\n".as_slice()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);

    Ok(())
}

/// The same sections as in a stream.
#[test]
fn texts_of_sections() -> io::Result<()> {
    for text in [
        "# start\n  @A\n%k v\n# @B\n a \\\n\n b\n@Regex\n \n@B\nb",
        " \n# no section\n",
        "x\n@A\n",
        "",
    ] {
        let mut lines = Lines::new(text);
        let mut input = text.as_bytes();

        while let Some(expected) = read_section(&mut input)? {
            let section = lines.next_section().unwrap();
            assert_eq!(
                Sections::new(section).next(),
                Sections::new(&expected).next()
            );
        }

        assert_eq!(lines.next_section(), None);
    }

    Ok(())
}

/// An input that a signal interrupts before every read.
struct Interrupted<'a> {
    input: &'a [u8],
    is_interrupted: bool,
}

impl Read for Interrupted<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.is_interrupted = !self.is_interrupted;

        if self.is_interrupted {
            Err(io::ErrorKind::Interrupted.into())
        } else {
            self.input.read(buffer)
        }
    }
}

#[test]
fn interrupted_stream() -> io::Result<()> {
    let interrupted = Interrupted {
        input: b"  @A\n  x\n\n@B\n",
        is_interrupted: false,
    };
    let mut input = BufReader::with_capacity(2, interrupted);

    for expected in ["@A\nx\n", "@B\n"] {
        let text = read_section(&mut input)?.unwrap();
        assert_eq!(section(&text), section(expected));
    }

    assert_eq!(read_section(&mut input)?, None);

    Ok(())
}

#[test]
fn quoted_names() -> Result<(), AlphabetError> {
    assert_eq!(quote_name("a-b\u{20ac}'"), "a-b\u{20ac}'");
    assert_eq!(quote_name(""), r#""""#);

    assert_eq!(quote_name("a \"b\""), r#""a \"b\"""#);
    assert_eq!(quote_name("a\r\u{a0}"), "\"a\r\u{a0}\"");
    assert_eq!(quote_name("\\n\n"), r#""\\n\n""#);

    let characters = [
        'a', 'n', '"', '\\', '\n', '\r', ' ', '\x0B', '#', '(', '!', '&', '|', '@', '%', '\u{e9}',
    ];
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(0);
    let mut alphabet = Alphabet::new();

    for _ in 0..5000 {
        let len = rng.random_range(0..6);
        let name = (0..len)
            .map(|_| *characters.choose(&mut rng).unwrap())
            .collect::<String>();

        let text = format!("@T\nx {} y\n", quote_name(&name));
        assert_eq!(body(&text), [["x", name.as_str(), "y"]]);

        let symbol = read_symbol(&name, &mut alphabet)?;
        let token = symbol_text(symbol, &alphabet)?;
        assert_eq!(token, quote_name(&name));
    }

    Ok(())
}

#[test]
fn explicit_automaton() {
    let text = "@NFA-explicit\n%States-enum q r s t \"(r,s)\"\n%Alphabet-auto\n\
        %Initial q & r\n%Final q t r\nq symbol & r\nr \"&\" \"(r,s)\"\n";
    let automaton = automaton(text);
    assert_eq!(automaton.kind, AutomatonKind::Nfa);
    assert_eq!(automaton.alphabet, AlphabetKind::Explicit);
    assert_eq!(automaton.namings.states.scheme, NamingScheme::Enumerated);
    assert!(automaton.namings.states.names.contains("(r,s)"));
    assert_eq!(automaton.namings.symbols.scheme, NamingScheme::Auto);
    assert_eq!(automaton.namings.nodes.scheme, NamingScheme::Marked);

    assert_eq!(
        automaton.initial_formula.as_ref().unwrap().to_string(),
        "q & r"
    );
    assert_eq!(
        automaton.final_states(),
        Ok(FinalStates::Named(vec!["q", "t", "r"]))
    );

    let [first, second] = &*automaton.transitions else {
        panic!("two transitions");
    };

    let (symbol, target) = first.symbols_and_target().unwrap();
    assert_eq!(first.source.kind(), OperandKind::State);
    assert_eq!(first.source.name(), "q");
    assert_eq!(symbol.as_operand().unwrap().kind(), OperandKind::Symbol);
    assert_eq!(symbol.to_string(), "symbol");
    assert_eq!((target.kind(), target.name()), (OperandKind::State, "r"));
    assert_eq!(second.formula.to_string(), "& & (r,s)");
}

#[test]
fn markers() {
    let text = "@NFA-bits\n%Initial q0 s\nq0 (n1 | a2) & qq & q1\nx a3 x\n";
    let automaton = automaton(text);
    assert_eq!(automaton.alphabet, AlphabetKind::Bitvector);
    assert_eq!(names(automaton.initial_formula.as_ref()), ["0", "s"]);
    assert_eq!(automaton.final_formula, None);

    let operands = automaton
        .transitions
        .iter()
        .flat_map(|transition| transition.formula.view().operands())
        .map(|operand| (operand.kind(), operand.token(), operand.name()));

    assert!(operands.eq([
        (OperandKind::Node, "n1", "1"),
        (OperandKind::Symbol, "a2", "2"),
        (OperandKind::State, "qq", "q"),
        (OperandKind::State, "q1", "1"),
        (OperandKind::Symbol, "a3", "3"),
        (OperandKind::State, "x", "x"),
    ]));
}

#[test]
fn unmarked_names() {
    let text = "@NFA\n%Initial idle\n%Final idle busy\nidle open busy\nq1 a0 busy\n";
    let automaton = automaton(text);
    assert_eq!(names(automaton.initial_formula.as_ref()), ["idle"]);
    assert_eq!(names(automaton.final_formula.as_ref()), ["idle", "busy"]);

    let transitions = automaton.transitions.iter().map(|transition| {
        let (symbol, target) = transition.symbols_and_target().unwrap();

        [
            transition.source.name(),
            symbol.as_operand().unwrap().name(),
            target.name(),
        ]
    });

    assert!(transitions.eq([["idle", "open", "busy"], ["1", "a0", "busy"]]));
}

#[test]
fn enumerated_names_before_markers() {
    let text = "@NFA-bits\n%Alphabet-enum q1 b\n%Nodes-enum c q2\n%States-marked\n\
        q0 q1 & b & c & q2 & q1\n";
    let automaton = automaton(text);
    let kinds = automaton.transitions[0]
        .formula
        .view()
        .operands()
        .map(Operand::kind);

    assert!(kinds.eq([
        OperandKind::Symbol,
        OperandKind::Symbol,
        OperandKind::Node,
        OperandKind::Node,
        OperandKind::State
    ]));
}

#[test]
fn other_names_after_markers() {
    let text = "@NFA-bits\n%Alphabet-auto\n%Nodes-auto\n%States-marked\nq0 x & q1 & q2\n";
    let automaton = automaton(text);
    let kinds = automaton.transitions[0]
        .formula
        .view()
        .operands()
        .map(Operand::kind);

    assert!(kinds.eq([OperandKind::Node, OperandKind::State, OperandKind::State]));
}

#[test]
fn several_naming_keys() {
    let text = "@NFA\n%States-marked\n%States-enum a b\n%States-auto\n";
    let namings = automaton(text).namings;
    assert_eq!(namings.states.scheme, NamingScheme::Marked);
    assert_eq!(namings.states.names.len(), 2);

    let namings = automaton("@NFA\n%States\n%Alphabet\n%Nodes\n").namings;
    assert_eq!(namings.states.scheme, NamingScheme::Auto);
}

#[test]
fn names_of_schemes() -> Result<(), ParseError> {
    for name in ["auto", "enum", "marked", "chars", "utf"] {
        assert_eq!(name.parse::<NamingScheme>()?.to_string(), name);
    }

    Ok(())
}

#[test]
fn constants() {
    let text = "@NFA-bits\n%Alphabet-auto\n%Final \\true\nq0 \\true q1\nq1 \"\\false\" q2\n";
    let automaton = automaton(text);
    let root = automaton.final_formula.as_ref().unwrap().view().root();
    assert_matches!(root, Root::Operand(operand) if operand.kind() == OperandKind::True);

    let kinds = automaton
        .transitions
        .iter()
        .filter_map(|transition| transition.symbols_and_target()?.0.as_operand())
        .map(Operand::kind);

    assert!(kinds.eq([OperandKind::True, OperandKind::False]));
}

#[test]
fn final_states() {
    let final_states = |formula: &str| {
        let text = format!("@NFA-bits\n%Final {formula}\n");

        match automaton(&text).final_states() {
            Ok(FinalStates::Named(names)) => format!("named {}", names.join(" ")),
            Ok(FinalStates::AllBut(names)) => format!("all but {}", names.join(" ")),
            Err(error) => error.to_string(),
        }
    };

    for (formula, expected) in [
        ("", "named "),
        ("\\false", "named "),
        ("\\true", "all but "),
        ("q2 q1", "named 2 1"),
        ("q2 | (q1 | q3)", "named 2 1 3"),
        ("!q0", "all but 0"),
        ("!q0 & (!q2 & !q1) & !(q4 | q5)", "all but 0 2 1 4 5"),
    ] {
        assert_eq!(final_states(formula), expected, "{formula}");
    }

    for (formula, printed) in [
        ("!q1 | q2", "!q1 | q2"),
        ("!q1 | !q2", "!q1 | !q2"),
        ("q1 & q2", "q1 & q2"),
        ("!q1 & q2", "!q1 & q2"),
        ("!(q1 & q2)", "!(q1 & q2)"),
        ("!!q1", "!(!q1)"),
        ("q1 \\true", "q1 | \\true"),
        ("!\\false", "!\\false"),
    ] {
        let expected = format!(
            "Unsupported formula of the final states '{printed}'; expected a list of states, a conjunction of negated states, or a constant"
        );
        assert_eq!(final_states(formula), expected);
    }
}

#[test]
fn reserved_symbols() -> Result<(), AlphabetError> {
    let mut alphabet = Alphabet::from_names(["a b"])?;
    for (symbol, token) in [
        (Symbol::EPSILON, "<eps>"),
        (Symbol::DONT_CARE, "<dntcr>"),
        (Symbol::new(0), "\"a b\""),
        (Symbol::new(7), "7"),
    ] {
        assert_eq!(symbol_text(symbol, &alphabet)?, token);
        let name = &body(&format!("@T\n{token}\n"))[0][0];
        assert_eq!(read_symbol(name, &mut alphabet)?, symbol);
    }

    assert_eq!(symbol_text(Symbol::DONT_CARE, &Numbers)?, "<dntcr>");
    assert_eq!(read_symbol("<eps>", &mut Numbers)?, Symbol::EPSILON);

    Ok(())
}

#[test]
fn kept_quotes() -> Result<(), ParseError> {
    let text = "@NFA\n%Initial \"q0\"\n\"q0\" \"a\\\"\" q1\n";
    let automata = IntermediateAutomaton::parse_all(text, Quotes::Keep)?;
    let transition = &automata[0].transitions[0];
    assert_eq!(names(automata[0].initial_formula.as_ref()), ["0"]);
    assert_eq!(transition.source.name(), "\"q0\"");
    assert_eq!(transition.formula.to_string(), "\"a\"\" & q1");

    Ok(())
}

#[test]
fn transitions_from_names() -> Result<(), ParseError> {
    let text = "@NFA-bits\n%Alphabet-auto\n%Initial q0\nq0 \"&\" | \"A 1\" q1\n\"q 1\" a1 & q0\n";
    let section = section(text);
    let mut read = IntermediateAutomaton::from_keys(
        AutomatonKind::Nfa,
        AlphabetKind::Bitvector,
        &section.keys,
    )?;

    let lines = section
        .lines()
        .map(|tokens| tokens.iter().copied().map(NamedToken::from).collect())
        .collect::<Vec<Vec<_>>>();

    for line in &lines {
        read.transitions.push(read.read_transition(line)?);
    }

    assert_eq!(read, automaton(text));

    let formulas = read
        .transitions
        .iter()
        .map(|transition| transition.formula.to_string());

    assert!(formulas.eq(["(& | A 1) & q1", "a1 & q0"]));

    assert_eq!(
        read.read_transition(&[NamedToken::Plain("q0")]),
        Err(ParseError::ShortTransition {
            line: "[q0]".to_owned(),
            num_tokens: 1
        })
    );

    Ok(())
}

#[test]
fn levels_without_markers() -> Result<(), ParseError> {
    let marked = automaton("@NFT\n").namings;
    for (value, unmarked) in [("q1:0", "1:0"), ("q1", "1"), ("s:2", "s:2"), ("&:1", "&:1")] {
        assert_eq!(marked.unmarked_level(value)?, unmarked);
    }

    let listed = automaton("@NFT\n%States-enum q1 q2\n").namings;
    assert_eq!(listed.unmarked_level("q2:1")?, "q2:1");
    assert_eq!(
        listed.unmarked_level("q3:1"),
        Err(ParseError::UnknownToken {
            token: "q3".to_owned()
        })
    );

    Ok(())
}

#[test]
fn skipped_sections() -> Result<(), ParseError> {
    let text = "@Regex\n(\n@Word\na\n@NFT-intervals\n%Initial q0\n@NFA\n";
    let automata = IntermediateAutomaton::parse_all(text, Quotes::Drop)?;
    let kinds = automata
        .iter()
        .map(|automaton| (automaton.kind, automaton.alphabet));

    assert!(kinds.eq([
        (AutomatonKind::Nft, AlphabetKind::Intervals),
        (AutomatonKind::Nfa, AlphabetKind::Explicit)
    ]));

    Ok(())
}

#[test]
fn owned_names() {
    let text = "@NFA-bits\n%States-enum p q\n%Initial p\n%Final !q\np (a0 | !a1) q\nq \\true p\n"
        .to_owned();

    let expected = format!("{:?}", automaton(&text));

    let owned = automaton(&text).into_owned();
    assert_eq!(owned, automaton(&text));

    drop(text);
    assert_eq!(format!("{owned:?}"), expected);
}

#[test]
fn printed_automaton() {
    let text = "@NFA-bits\n%Alphabet-auto\n%Initial qfirst qnext\n%Final qlast\n\
        q0 !!(a & b)|(!c) q1\nq1 a q2\n";
    let automaton = automaton(text);
    let printed = automaton.to_string();
    assert!(
        ["first", "next", "last"]
            .iter()
            .all(|name| printed.contains(name))
    );

    for transition in &automaton.transitions {
        assert!(printed.contains(&transition.formula.to_string()));
    }
}

#[test]
fn ignored_keys() {
    let ignored = "%Epsilon a | b\n%Attribute q0 red\n%Alias x y\n%Tracks-auto\n%Foo\n%initial q1\n\
        %AllStates-enum q1\n";
    let known = "%Alphabet-auto\n%Initial q0\n%Final q1\nq0 a q1\n";

    for kind in ["NFA", "NFT"] {
        assert_eq!(
            automaton(&format!("@{kind}\n{ignored}{known}{ignored}")),
            automaton(&format!("@{kind}\n{known}"))
        );
    }

    // An NFA has no levels.
    assert_eq!(
        automaton(&format!("@NFA\n%Levels q0\n%LevelsNumber\n{known}")),
        automaton(&format!("@NFA\n{known}"))
    );
}

#[test]
fn namings_of_transducers() {
    let known = "%Initial q0\n%Final x\nq0 5 x\nx a q0\n";
    let text = format!("@NFT\n{known}");
    let without_namings = automaton(&text);

    // The readers do not support these schemes, and a transducer does not need them.
    for scheme in ["utf-8", "numbers", "bits"] {
        assert_eq!(
            automaton(&format!("@NFT\n%Alphabet-{scheme}\n{known}")),
            without_namings
        );
        assert_eq!(
            error(&format!("@NFA\n%Alphabet-{scheme}\n{known}")),
            format!(
                "Unknown naming type '{scheme}'; expected one of: auto, enum, marked, chars, utf"
            )
        );
    }

    // The states are told by position, so no naming has to cover them.
    for namings in [
        "%States-auto",
        "%States-auto\n%Alphabet-auto",
        "%States-enum y",
        "%States-chars",
        "%States-utf\n%Alphabet-utf",
        "%States-enum y\n%Alphabet-enum q0 x\n%Nodes-auto",
    ] {
        let text = format!("@NFT\n{namings}\n{known}");
        let automaton = automaton(&text);
        assert_eq!(automaton.final_states(), Ok(FinalStates::Named(vec!["x"])));

        let transitions = automaton.transitions.iter().map(|transition| {
            let (symbols, target) = transition.symbols_and_target().unwrap();
            assert_eq!(transition.source.kind(), OperandKind::State);
            assert_eq!(target.kind(), OperandKind::State);

            [
                transition.source.token(),
                symbols.as_operand().unwrap().token(),
                target.token(),
            ]
        });

        assert!(
            transitions.eq([["q0", "5", "x"], ["x", "a", "q0"]]),
            "{namings}"
        );
    }
}

#[test]
fn malformed_automata() {
    for (kind, keys_and_body, message) in [
        (
            "DFA",
            "",
            "Unknown automaton type 'DFA'; expected type to contain one of: NFA, NFT",
        ),
        (
            "AFA-explicit",
            "",
            "Unknown automaton type 'AFA-explicit'; expected type to contain one of: NFA, NFT",
        ),
        (
            "NFA-bitz",
            "",
            "Unknown alphabet type 'bitz'; expected one of: bits, explicit, intervals",
        ),
        (
            "NFA",
            "%Initial q0\n%Initial-x q1",
            "Unknown key '%Initial-x'; expected '%Initial'",
        ),
        (
            "NFA",
            "%FinalStates q0",
            "Unknown key '%FinalStates'; expected '%Final'",
        ),
        (
            "NFA",
            "%StatesAuto",
            "Unknown key '%StatesAuto'; expected '%States'",
        ),
        (
            "NFT",
            "%Levels-x q0:0",
            "Unknown key '%Levels-x'; expected '%Levels'",
        ),
        (
            "NFT",
            "%Levels q0:0\n%LevelsNumber 2",
            "Unknown key '%LevelsNumber'; expected '%LevelsNum'",
        ),
        (
            "NFA",
            "%States-numbers",
            "Unknown naming type 'numbers'; expected one of: auto, enum, marked, chars, utf",
        ),
        (
            "NFT",
            "%Alphabet-foo",
            "Unknown naming type 'foo'; expected one of: auto, enum, marked, chars, utf",
        ),
        (
            "NFT",
            "%States-numbers",
            "Unknown naming type 'numbers'; expected one of: auto, enum, marked, chars, utf",
        ),
        (
            "NFA",
            "%States-auto\n%Alphabet-auto",
            "Only one of nodes, symbols and states could be specified automatically",
        ),
        ("NFA", "%States-enum q\n%Initial r", "Unknown token r"),
        ("NFA-bits", "q0 b & a1 q0", "Unknown token b"),
        (
            "NFA",
            "& a q1",
            "Malformed explicit NFA transition [&, a, q1]: '&' is an operator, not a state or a symbol",
        ),
    ] {
        assert_eq!(error(&format!("@{kind}\n{keys_and_body}\n")), message);
    }

    // Malformed tokens anywhere come before malformed automata.
    assert_eq!(
        error("@NFA\nq0\n@Regex\n@X\nq1\" q2"),
        "misplaced quotes: q1_\"_\" q2"
    );
}

#[test]
fn malformed_transitions_and_formulas() {
    for (kind, keys_and_body, message) in [
        (
            "NFA",
            "q0",
            "Malformed transition [q0]: expected at least 2 tokens, got 1",
        ),
        (
            "NFA",
            "q0 1",
            "Malformed explicit NFA transition [q0, 1]: expected exactly 3 tokens (state, symbol, state), got 2",
        ),
        (
            "NFT",
            "q0 1 \"q 1\" q2",
            "Malformed explicit NFT transition [q0, 1, q 1, q2]: expected exactly 3 tokens (state, symbol, state), got 4",
        ),
        (
            "NFA",
            "q0 ) q1",
            "Malformed explicit NFA transition [q0, ), q1]: ')' is an operator, not a state or a symbol",
        ),
        (
            "NFT",
            "! a q1",
            "Malformed explicit NFT transition [!, a, q1]: '!' is an operator, not a state or a symbol",
        ),
        (
            "NFA",
            "%Initial (q0",
            "Unbalanced parentheses: '(' without a matching ')'",
        ),
        (
            "NFA",
            "%Final q0 )",
            "Unbalanced parentheses: ')' without a matching '('",
        ),
        (
            "NFA",
            "%Initial !",
            "Malformed formula: '!' without an operand",
        ),
        (
            "NFA",
            "%Initial \"&x\" q0",
            "Malformed formula: '&x' needs two operands",
        ),
        (
            "NFA",
            "q0 & & q1",
            "Malformed formula: '&' needs two operands",
        ),
        ("NFA", "q0 a (", "Malformed formula: unexpected '('"),
        ("NFA-bits", "q0 a1 )", "Malformed formula: unexpected ')'"),
        (
            "NFA",
            "%Initial q0 & q1 q2",
            "Malformed formula: operands without an operator between them",
        ),
        (
            "NFA-bits",
            "q0 a0 a1 q1",
            "Malformed formula: operands without an operator between them",
        ),
    ] {
        assert_eq!(error(&format!("@{kind}\n{keys_and_body}\n")), message);
    }
}

#[test]
fn misplaced_source() {
    let automaton = automaton("@NFA-bits\n( a1 & q1\nq0 a1 & q2\n& q0\nq0 a1 | a2 & q1");
    let is_transition = automaton
        .transitions
        .iter()
        .map(|transition| transition.symbols_and_target().is_some());

    assert!(is_transition.eq([false, true, false, false]));
    assert_eq!(automaton.transitions[0].source.kind(), OperandKind::Syntax);
    assert_eq!(automaton.transitions[0].source.name(), "(");
}

/// A formula made at random, to compare the read one with.
enum Tree {
    Symbol(usize),
    Not(Box<Tree>),
    And(Box<Tree>, Box<Tree>),
    Or(Box<Tree>, Box<Tree>),
}

const NUM_SYMBOLS: usize = 4;

impl Tree {
    fn random(rng: &mut Xoshiro256PlusPlus, depth: usize) -> Tree {
        let operand = |rng: &mut Xoshiro256PlusPlus| Box::new(Tree::random(rng, depth - 1));

        match rng.random_range(0..4) {
            1 if depth > 0 => Tree::Not(operand(rng)),
            2 if depth > 0 => Tree::And(operand(rng), operand(rng)),
            3 if depth > 0 => Tree::Or(operand(rng), operand(rng)),
            _ => Tree::Symbol(rng.random_range(0..NUM_SYMBOLS)),
        }
    }

    const fn precedence(&self) -> usize {
        match self {
            Tree::Or(..) => 0,
            Tree::And(..) => 1,
            Tree::Not(_) | Tree::Symbol(_) => 2,
        }
    }

    /// Writes the formula with the parentheses it needs under an operator of precedence `outer`, and some more.
    fn write(&self, rng: &mut Xoshiro256PlusPlus, outer: usize) -> String {
        let space = if rng.random() { " " } else { "" };

        let text = match self {
            Tree::Symbol(symbol) => format!("a{symbol}{space}"),
            Tree::Not(operand) => format!("!{space}{}", operand.write(rng, 2)),
            Tree::And(lhs, rhs) => format!("{}&{space}{}", lhs.write(rng, 1), rhs.write(rng, 1)),
            Tree::Or(lhs, rhs) => format!("{}|{space}{}", lhs.write(rng, 0), rhs.write(rng, 0)),
        };

        if self.precedence() < outer || rng.random_ratio(1, 5) {
            format!("({text}){space}")
        } else {
            text
        }
    }

    fn is_satisfied(&self, bits: usize) -> bool {
        match self {
            Tree::Symbol(symbol) => bits >> symbol & 1 == 1,
            Tree::Not(operand) => !operand.is_satisfied(bits),
            Tree::And(lhs, rhs) => lhs.is_satisfied(bits) && rhs.is_satisfied(bits),
            Tree::Or(lhs, rhs) => lhs.is_satisfied(bits) || rhs.is_satisfied(bits),
        }
    }
}

fn is_satisfied(formula: FormulaRef<'_, '_>, bits: usize) -> bool {
    match formula.root() {
        Root::Operand(operand) => {
            let symbol = operand.name().parse::<usize>().unwrap();
            bits >> symbol & 1 == 1
        }
        Root::Not(operand) => !is_satisfied(operand, bits),
        Root::And(lhs, rhs) => is_satisfied(lhs, bits) && is_satisfied(rhs, bits),
        Root::Or(lhs, rhs) => is_satisfied(lhs, bits) || is_satisfied(rhs, bits),
    }
}

#[test]
fn random_formulas() {
    for seed in 0..500 {
        let mut rng = Xoshiro256PlusPlus::seed_from_u64(seed);
        let tree = Tree::random(&mut rng, 5);
        let text = format!("@NFA-bits\nq0 ({}) & q1\n", tree.write(&mut rng, 0));
        let read = automaton(&text);
        let (formula, target) = read.transitions[0].symbols_and_target().unwrap_or_else(|| {
            panic!("{text}");
        });
        assert_eq!(target.name(), "1");

        let printed = format!("@NFA-bits\nq0 ({formula}) q1\n");
        let read_back = automaton(&printed);
        let (reread, _) = read_back.transitions[0].symbols_and_target().unwrap();
        assert_eq!(reread, formula, "{text}");

        let copy = Formula::from_postfix(formula.postfix().cloned()).unwrap();
        assert_eq!(copy.unwrap().view(), formula, "{text}");

        for bits in 0..1 << NUM_SYMBOLS {
            assert_eq!(
                is_satisfied(formula, bits),
                tree.is_satisfied(bits),
                "{text}"
            );
        }
    }
}

#[test]
fn formulas_of_nodes() {
    let read = automaton("@NFA-bits\nq0 a1 q1\n");
    let formula = read.transitions[0].formula.view();
    let [symbol, target, and] = formula.postfix().collect::<Vec<_>>()[..] else {
        panic!("{formula}");
    };

    let error = |nodes: &[&Node<'_>]| {
        Formula::from_postfix(nodes.iter().copied().cloned())
            .unwrap_err()
            .to_string()
    };

    assert_eq!(Formula::from_postfix([]), Ok(None));
    assert_eq!(
        error(&[symbol, and]),
        "Malformed formula: '&' needs two operands"
    );
    assert_eq!(
        error(&[symbol, target]),
        ParseError::MissingOperator.to_string()
    );
    assert_eq!(
        error(&[&Node::Operator(Operator::Not)]),
        ParseError::MissingOperand.to_string()
    );
}

#[test]
fn deep_formulas() {
    const DEPTH: usize = 100_000;

    let negations = "!".repeat(DEPTH);
    let parentheses = "(".repeat(DEPTH);
    let closing = ")".repeat(DEPTH);
    let conjunction = "a1 & ".repeat(DEPTH);
    let text =
        format!("@NFA-bits\nq0 {negations}{parentheses}a1{closing} q1\nq0 {conjunction}a1 q1\n");

    let automaton = automaton(&text);
    let sizes = automaton
        .transitions
        .iter()
        .map(|transition| transition.formula.view().postfix().len());

    assert!(sizes.eq([DEPTH + 3, 2 * DEPTH + 3]));
    assert!(automaton.to_string().len() > 3 * DEPTH);
    assert_eq!(automaton.clone(), automaton);
}
