//! Tree automata and tree transducers as texts.

use mata_core::{Alphabet, State, Symbol};
use mata_tree::{
    Label, RankedAlphabet, SymbolPair, Ta, TreeAutomaton, TreeParseError, TreeReader,
    TreeTransducer,
};

/// The automaton in a text with the symbols numbered in the order of their names.
fn read<L: Label>(text: &str) -> Result<TreeAutomaton<L>, TreeParseError> {
    TreeAutomaton::parse(text, &mut Alphabet::new())
}

/// The message of the error in a section of the right type with the given lines.
fn message<L: Label>(lines: &str) -> String {
    let text = format!("@{}-explicit\n{lines}\n", L::FORMAT);
    read::<L>(&text).unwrap_err().to_string()
}

/// The names of the states by their numbers.
fn names<L: Label>(text: &str, given: &[(&str, State)]) -> Vec<(usize, String)> {
    let reader = TreeReader::new().with_names(given);
    let read = reader.read::<L>(text, &mut Alphabet::new()).unwrap();
    let mut names = read
        .names
        .iter()
        .map(|(name, state)| (state.index(), name.into_owned()))
        .collect::<Vec<_>>();

    names.sort();

    names
}

#[test]
fn automata() {
    let text = "\
@TA-explicit
%Alphabet-auto
%Final r p
a->p # a comment
f ( p , q ) -> r
g(p,p,q)->q
\"f\" (\"p\" , q)->r
b-1:2->not-used
:->p
a->p
";
    let automaton: Ta = read(text).unwrap();

    // The names r, p, q and not-used in this order, and the symbols a, f, g, b-1:2 and the colon.
    assert_eq!(
        automaton.to_string(),
        "@TA-explicit\n%Final q0 q1\n1 (q1,q2) -> q0\n0 -> q1\n4 -> q1\n2 (q1,q1,q2) -> q2\n3 -> q3\n"
    );
    assert_eq!(automaton.num_states(), 4);
    assert_eq!(automaton.alphabet().rank(2_u32), Some(3));
}

#[test]
fn transducers() {
    let text = "\
@TT-explicit
%Initial start
%Final end
a->b:start
f(start, end) -> \"a:b\" : end
f(start,end)->g:end
";
    let transducer: TreeTransducer = read(text).unwrap();
    assert_eq!(
        transducer.to_string(),
        "@TT-explicit\n%Final q1\n0 -> 1 : q0\n2 (q0,q1) -> 3 : q1\n2 (q0,q1) -> 4 : q1\n"
    );

    let ranks = |alphabet: &RankedAlphabet| {
        alphabet
            .iter()
            .map(|symbol| (symbol.symbol.value(), symbol.rank))
            .collect::<Vec<_>>()
    };
    assert_eq!(ranks(&transducer.alphabet().input), [(0, 0), (2, 2)]);
    assert_eq!(
        ranks(&transducer.alphabet().output),
        [(1, 0), (3, 2), (4, 2)]
    );
}

#[test]
fn sections_without_rules() {
    for text in [
        "@TA-explicit",
        "@TA-explicit\n%Final\n",
        "\n# nothing\n@TA-explicit\n%Alphabet-auto\n",
    ] {
        let automaton: Ta = read(text).unwrap();
        assert_eq!((automaton.num_states(), automaton.num_rules()), (0, 0));
    }

    let transducer: TreeTransducer = read("@TT-explicit\n%Initial p q\n").unwrap();
    assert_eq!((transducer.num_states(), transducer.num_rules()), (2, 0));

    // The final states come first although the key is at the end.
    let automaton: Ta = read("@TA-explicit\na->p\n%Final q\n").unwrap();
    assert_eq!(automaton.to_string(), "@TA-explicit\n%Final q0\n0 -> q1\n");
}

#[test]
fn numbers_of_states() {
    let text = "@TA-explicit\n%Final p q\na->r\nf(s,t)->q\n";
    let named = |names: &[(usize, &str)]| {
        names
            .iter()
            .map(|&(state, name)| (state, name.to_owned()))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        names::<Symbol>(text, &[]),
        named(&[(0, "p"), (1, "q"), (2, "r"), (3, "s"), (4, "t")])
    );

    // New states also get the numbers below those of the given ones, and names that do not occur keep theirs.
    let given = [
        ("q", State::from(4)),
        ("s", State::from(1)),
        ("z", State::from(2)),
    ];
    assert_eq!(
        names::<Symbol>(text, &given),
        named(&[(0, "p"), (1, "s"), (2, "z"), (3, "r"), (4, "q"), (5, "t")])
    );

    let automaton: TreeAutomaton = TreeReader::new()
        .with_names(&[("p", State::from(6)), ("z", State::from(9))])
        .read("@TA-explicit\na->p\n", &mut Alphabet::new())
        .unwrap()
        .automaton;

    assert_eq!(automaton.num_states(), 7);
}

#[test]
fn wrong_sections() {
    for text in ["", "@TA-explicit\n@TA-explicit\n"] {
        assert_eq!(
            read::<Symbol>(text).unwrap_err().to_string(),
            "TA parser expects exactly one @TA-explicit section"
        );
    }

    let error = read::<SymbolPair>("@TA-explicit\n").unwrap_err();
    assert_eq!(
        error.to_string(),
        "TT parser expects @TT-explicit, got @TA-explicit"
    );
    let error = read::<Symbol>("@TA\n").unwrap_err();
    assert_eq!(error.to_string(), "TA parser expects @TA-explicit, got @TA");

    assert_eq!(
        message::<Symbol>("%Initial q"),
        "unsupported TA directive %Initial"
    );
    assert_eq!(
        message::<SymbolPair>("%Levels q"),
        "unsupported TT directive %Levels"
    );
    assert_eq!(
        message::<Symbol>("%Alphabet-auto a"),
        "%Alphabet-auto does not take values in @TA-explicit"
    );
}

#[test]
fn malformed_automata() {
    const SHAPE: &str = "expected symbol(child,...) -> target";
    const CHILDREN: &str = "expected one child state between commas";
    const SIGN: &str = "a sign needs quotes to be a name";

    for (line, problem) in [
        ("a->", SHAPE),
        ("a b q", SHAPE),
        ("a \"->\" q", SHAPE),
        ("a->b->q", SHAPE),
        ("a->q r", SHAPE),
        ("->q", SHAPE),
        ("f q->r", SHAPE),
        ("f p q r->s", SHAPE),
        ("f(p,q->r", SHAPE),
        ("f ( p,q \")\" ->s", SHAPE),
        ("f()->q", CHILDREN),
        ("f(p q)->r", CHILDREN),
        ("f(p \"q\" )->r", CHILDREN),
        ("f(,q)->r", CHILDREN),
        ("f(p,,q)->r", CHILDREN),
        ("f(p,q,)->r", CHILDREN),
        ("f(p)q)->r", CHILDREN),
        ("a->(", SIGN),
        ("(->q", SIGN),
        ("f(p,&)->r", SIGN),
        ("a-> \"\"", "empty name"),
        ("\"\" ->q", "empty name"),
        ("f( \"\" ,q)->r", "empty name"),
    ] {
        let message = message::<Symbol>(&format!("a->q\n{line}"));
        assert_eq!(message, format!("TA transition 1: {problem}"), "{line}");
    }
}

#[test]
fn malformed_transducers() {
    const SHAPE: &str = "expected input(child,...) -> output : target";
    const SIGN: &str = "a sign needs quotes to be a name";

    for (line, problem) in [
        ("a->b", SHAPE),
        ("a b : q", SHAPE),
        ("a->b:q->", SHAPE),
        ("->b:q", SHAPE),
        ("f p->b:q", SHAPE),
        ("a->b:", SHAPE),
        ("a->b q r", SHAPE),
        ("a->b \":\" q", SHAPE),
        ("a->b:q r", SHAPE),
        ("f p q r->b:s", SHAPE),
        ("f(p q)->b:s", "expected one child state between commas"),
        ("f(p,)->b:s", "expected one child state between commas"),
        (":->b:q", SIGN),
        ("a->!:q", SIGN),
        ("a->b::", SIGN),
        ("f(p,:)->b:s", SIGN),
    ] {
        let message = message::<SymbolPair>(line);
        assert_eq!(message, format!("TT transition 0: {problem}"), "{line}");
    }
}

/// Signs are names where they have no meaning.
#[test]
fn commas_and_colons_in_names() {
    let automaton: Ta = read("@TA-explicit\na,b -> p,q\nf(p,q) -> p,q\n: -> x:y\n").unwrap();
    assert_eq!(
        automaton.to_string(),
        "@TA-explicit\n%Final\n0 -> q0\n1 (q1,q2) -> q0\n2 -> q3\n"
    );
}

#[test]
fn different_ranks() {
    assert_eq!(
        message::<Symbol>("a->q\na(q)->q"),
        "ranked alphabet: symbol 0 has arity 0, not 1"
    );
    assert_eq!(
        message::<SymbolPair>("a->b:q\nf(q)->b:q"),
        "tree transducer rule rank disagrees with its ranked alphabet"
    );
}

#[test]
fn printed_names() {
    let mut alphabet = Alphabet::new();
    let text = "@TA-explicit
%Alphabet-auto
%Final q0
x -> q0
\"a b\" -> q0
\"->\" -> q0
\"a,b\" -> q0
\"a:b\" (q0) -> q0
\"\\\"\" (q0,q1) -> q0
\"(\" -> q1
";
    let automaton = Ta::parse(text, &mut alphabet).unwrap();
    let mut printed = String::new();
    automaton.write_mata(&alphabet, &mut printed).unwrap();
    assert_eq!(printed, text);

    let text =
        "@TT-explicit\n%Alphabet-auto\n%Final q0\na -> \"x:y\" : q0\n\"x:y\" (q0) -> b : q0\n";
    let transducer = TreeTransducer::parse(text, &mut alphabet).unwrap();
    let mut printed = String::new();
    transducer.write_mata(&alphabet, &mut printed).unwrap();
    assert_eq!(printed, text);
}
