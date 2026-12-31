//! Languages, errors and limits of patterns, and random ones against a direct reading of their syntax trees.

use std::collections::BTreeSet;

use mata_core::{Interval, IntervalNfa, Nfa, State, Symbol};
use mata_regex::{Encoding, RegexError, RegexOptions, RegexProgram, SyntaxError};
use rand::rngs::Xoshiro256PlusPlus;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};

use crate::{accepts, epsilon_options, utf8_options};

fn latin1(pattern: &str) -> RegexProgram {
    RegexProgram::new(pattern, RegexOptions::default()).unwrap()
}

fn utf8(pattern: &str) -> RegexProgram {
    RegexProgram::new(pattern, utf8_options()).unwrap()
}

fn error(pattern: impl AsRef<[u8]>, options: RegexOptions) -> String {
    RegexProgram::new(pattern, options).unwrap_err().to_string()
}

/// All words of up to `max_len` letters.
fn words(letters: &[u8], max_len: usize) -> Vec<Vec<u8>> {
    let mut words = vec![Vec::new()];
    let mut shorter = 0;

    for _ in 0..max_len {
        let end = words.len();

        for index in shorter..end {
            for &letter in letters {
                let mut word = words[index].clone();
                word.push(letter);
                words.push(word);
            }
        }

        shorter = end;
    }

    words
}

/// Checks that both patterns match the same words of up to six letters.
fn assert_same_language(lhs: &str, rhs: &str) {
    let lhs_program = latin1(lhs);
    let rhs_program = latin1(rhs);

    for word in words(b"abc", 6) {
        assert_eq!(
            accepts(&lhs_program, &word),
            accepts(&rhs_program, &word),
            "{lhs} and {rhs} on {}",
            word.escape_ascii()
        );
    }
}

/// Checks a pattern over single characters against `is_member` around all lengths and ends of encodings.
fn assert_chars(pattern: &str, is_member: impl Fn(char) -> bool) {
    let program = utf8(pattern);
    let mut buffer = [0; char::MAX_LEN_UTF8];
    let chars = ('\0'..='\u{900}')
        .chain('\u{FF0}'..='\u{1010}')
        .chain('\u{2120}'..='\u{2130}')
        .chain('\u{D7F0}'..='\u{E010}')
        .chain('\u{FF80}'..='\u{100A0}')
        .chain('\u{10FFF0}'..=char::MAX);

    for char in chars {
        assert_eq!(
            accepts(&program, char.encode_utf8(&mut buffer).as_bytes()),
            is_member(char),
            "{pattern} on {char:?}"
        );
    }
}

/// Checks that `pattern` matches every word of `accepted` and none of `rejected`.
fn assert_words(pattern: &str, accepted: &[&[u8]], rejected: &[&[u8]]) {
    let program = latin1(pattern);

    for word in accepted {
        assert!(
            accepts(&program, word),
            "{pattern} on {}",
            word.escape_ascii()
        );
    }

    for word in rejected {
        assert!(
            !accepts(&program, word),
            "{pattern} on {}",
            word.escape_ascii()
        );
    }
}

#[test]
fn matched_words() {
    assert_words("", &[b""], &[b"a"]);
    assert_words("abcd", &[b"abcd"], &[b"", b"abc", b"abcde"]);
    assert_words("a*?", &[b"", b"a", b"aaa"], &[b"b", b"ab"]);
    assert_words("a+?", &[b"a", b"aa"], &[b"", b"b"]);
    assert_words("a??b", &[b"b", b"ab"], &[b"", b"a", b"aab"]);
    assert_words("(ab)*?c", &[b"c", b"abc", b"ababc"], &[b"", b"ab", b"ac"]);
    assert_words(
        "(?s)a.*",
        &[b"a", b"ab", b"a\n", b"a\xFF\x00"],
        &[b"", b"b", b"ba"],
    );
    assert_words("a.", &[b"ab", b"a\0", b"a\xFF"], &[b"a", b"a\n"]);
    assert_words(
        r"a[\x00-\xff]*",
        &[b"a", b"a\0", b"a\xFF\n"],
        &[b"", b"b", b"\xFFa"],
    );
    assert_words("(?s).*?b", &[b"b", b"ab", b"\xFFb"], &[b"", b"a", b"ba"]);
    assert_words(r"b\w{2,3}", &[b"baa", b"bZ_9"], &[b"ba", b"baaaa", b"b-a"]);
    assert_words("a{0}", &[b""], &[b"a"]);
    assert_words("a{2,}", &[b"aa", b"aaaaa"], &[b"", b"a"]);
    assert_words("a{,2}", &[b"a{,2}"], &[b"", b"a", b"aa"]);
    assert_words("a{x}{01}", &[b"a{x}{01}"], &[b"a"]);
    assert_words("^a$|^b$", &[b"a", b"b"], &[b"", b"^a$", b"ab"]);
    assert_words(r"\Aa\b\Bb\z", &[b"ab"], &[b"a", b"b"]);
    assert_words(r"\Q.*\E.", &[b".*x"], &[b"", b"x", b".."]);
    assert_words(r"\x41\x{42}\103\0", &[b"ABC\0"], &[b"ABC"]);
    assert_words(r"[\]a-]", &[b"]", b"a", b"-"], &[b"b", b"\\"]);
    assert_words("[]a]", &[b"]", b"a"], &[b""]);
    assert_words("[[:alpha:][:^ascii:]]", &[b"x", b"\x80"], &[b"1", b"_"]);
    assert_words(r"\s", &[b" ", b"\t", b"\x0C"], &[b"\x0B", b"a"]);
    assert_words(r"\\\=", &[b"\\="], &[b"=", b"\\"]);
    assert_words(r"\a\t\n\v\f\r", &[b"\x07\t\n\x0B\x0C\r"], &[b"atnvfr"]);
    assert_words(
        r"[\a\f-\r]",
        &[b"\x07", b"\x0C", b"\r"],
        &[b"a", b"-", b"\n"],
    );
}

#[test]
fn same_language() {
    let cases = [
        ("a*b", "(((((a))*))((b)))"),
        ("a+a+", "aa+"),
        ("(a+)a*", "a+"),
        ("a*a*", "a*"),
        ("a{2,3}a?", "a{2,4}"),
        ("(?:a+)?", "a*"),
        ("(?:a?)+", "a*"),
        ("(?:a{2}){0,2}", "(?:aaaa|aa)?"),
        ("ab|ac|b", "a[bc]|b"),
        ("abc|ab|ac|b", "a(?:bc?|c)|b"),
        ("ab|b|ab", "a?b"),
        ("a|", "a?"),
        ("|a|b", "[ab]?"),
        ("(a|b)*", "(a*b*)*"),
        ("(?:a|ab)(?:c|bcb)", "ac|abcb|abc|abbcb"),
        ("(a*)+", "a*"),
        ("(?:|a)+", "a*"),
        ("(?:a+|b)+", "[ab]+"),
        ("(?P<x>a)(?P<x>b)", "ab"),
        ("a(?U)b*(?-U)c", "ab*?c"),
    ];

    for (lhs, rhs) in cases {
        assert_same_language(lhs, rhs);
    }
}

#[test]
fn empty_language() {
    for pattern in [
        r"[^\x00-\xff]",
        r"a[^\x00-\xff]",
        r"[^\x00-\xff]+b",
        r"\P{Any}",
        r"\p{Greek}",
    ] {
        let program = latin1(pattern);

        assert_eq!(program.num_states(), 1, "{pattern}");
        assert!(program.finals().is_empty(), "{pattern}");
        assert!(program.edges().is_empty(), "{pattern}");
    }

    assert_same_language(r"a|[^\x00-\xff]", "a");
    assert_same_language(r"a[^\x00-\xff]*", "a");
}

#[test]
fn flags() {
    assert_words("(?i)ab", &[b"ab", b"AB", b"aB"], &[b"a"]);
    assert_words("a(?i)b", &[b"ab", b"aB"], &[b"Ab"]);
    assert_words("(?i:a)b", &[b"ab", b"Ab"], &[b"aB"]);
    assert_words("(a(?i)b)c", &[b"abc", b"aBc"], &[b"abC"]);
    assert_words("(?i)a(?-i)b", &[b"Ab"], &[b"aB"]);
    assert_words("(?i)a|b", &[b"A", b"B"], &[b"c"]);
    assert_words("(?i)[^a]", &[b"b", b"B"], &[b"a", b"A"]);
    assert_words("(?i)[k-m]", &[b"K", b"l"], &[b"n"]);
    assert_words("(?s:.)(?m).", &[b"\na"], &[b"a\n"]);
    assert_words("a|(?i:a)", &[b"a", b"A"], &[b"b"]);
}

#[test]
fn latin1_bytes() {
    for byte in 0..=u8::MAX {
        let program = latin1(&format!(r"\x{byte:02x}"));
        for other in 0..=u8::MAX {
            assert_eq!(accepts(&program, &[other]), byte == other);
        }
    }

    let program = RegexProgram::new(b"\xE9+", RegexOptions::default()).unwrap();
    assert!(accepts(&program, b"\xE9\xE9"));
    assert!(!accepts(&program, "\u{E9}".as_bytes()));
}

#[test]
fn utf8_chars() {
    assert_chars(r"[\x{70}-\x{90}]", |char| {
        ('\x70'..='\u{90}').contains(&char)
    });
    assert_chars(r"[\x{790}-\x{890}]", |char| {
        ('\u{790}'..='\u{890}').contains(&char)
    });
    assert_chars(r"[\x{ff90}-\x{10090}]", |char| {
        ('\u{FF90}'..='\u{10090}').contains(&char)
    });
    assert_chars(r"[\x{0}-\x{10ffff}]", |_| true);
    assert_chars(".", |char| char != '\n');
    assert_chars(r"[^\x{d7ff}\x{e000}]", |char| {
        !matches!(char, '\u{D7FF}' | '\u{E000}')
    });
    assert_chars(r"[^\x{1000}-\x{d7ff}\x{e000}-\x{ffff}]", |char| {
        !('\u{1000}'..='\u{FFFF}').contains(&char)
    });
    assert_chars(r"\W", |char| !char.is_ascii_alphanumeric() && char != '_');
    assert_chars(r"[^\x00-\x7F]", |char| !char.is_ascii());
    assert_chars("(?i)k", |char| matches!(char, 'k' | 'K' | '\u{212A}'));
    assert_chars("(?i)[\u{3C3}]", |char| {
        matches!(char, '\u{3A3}' | '\u{3C2}' | '\u{3C3}')
    });
    assert_chars("(?i)[^s]", |char| !matches!(char, 's' | 'S' | '\u{17F}'));
}

#[test]
fn utf8_words() {
    let program = utf8(r"(\x{60}*\x{80})|(\x{900}*\x{600})");
    for word in ["\u{80}", "``\u{80}", "\u{600}", "\u{900}\u{900}\u{600}"] {
        assert!(accepts(&program, word.as_bytes()));
    }

    for word in ["", "`", "`\u{600}", "\u{900}\u{80}"] {
        assert!(!accepts(&program, word.as_bytes()));
    }

    let program = utf8(r"(\x{200}|\x{201})*\x{201}");
    assert!(accepts(&program, "\u{200}\u{201}\u{201}".as_bytes()));
    assert!(!accepts(&program, "\u{201}\u{200}".as_bytes()));
}

#[test]
fn invalid_utf8() {
    let complement = utf8("[^a]");
    for word in [
        b"\xED\xA0\x80".as_slice(),
        b"\xE0\x80\x80",
        b"\xF4\xBF\xBF\xBF",
    ] {
        assert!(accepts(&complement, word));
    }

    for word in [
        b"\xC1\x80".as_slice(),
        b"\x80",
        b"\xFF",
        b"\xF5\x80\x80\x80",
    ] {
        assert!(!accepts(&complement, word));
    }

    assert!(!accepts(&utf8(r"[\x{800}-\x{ffff}]"), b"\xE0\x80\x80"));
    let all_by_parts = utf8(r"[\x{0}-\x{d7ff}\p{Cs}\x{e000}-\x{10ffff}]");
    assert!(accepts(&all_by_parts, b"\xE0\x80\x80"));
    assert!(accepts(&utf8(r"\C"), b"\xFF"));
}

#[test]
fn unicode_classes() {
    let cases = [
        (r"\pL", "a\u{E9}\u{3B1}", "1 "),
        (r"\p{^L}", "1 ", "a\u{3B1}"),
        (r"\PL", "1 ", "a\u{3B1}"),
        (r"\P{^L}", "a\u{3B1}", "1 "),
        (r"\p{Greek}", "\u{3B1}\u{3A9}", "a"),
        (r"\p{Nd}", "0\u{660}", "a"),
        (r"\p{Zl}", "\u{2028}", "\u{2029} "),
        (r"[\p{Greek}\d]", "\u{3B1}7", "a"),
        (r"[^\p{Greek}]", "a7", "\u{3B1}"),
        (r"\p{C}", "\0\u{AD}\u{E000}", "a"),
    ];

    for (pattern, members, others) in cases {
        let program = utf8(pattern);

        for char in members.chars() {
            assert!(
                accepts(&program, char.to_string().as_bytes()),
                "{pattern} on {char:?}"
            );
        }

        for char in others.chars() {
            assert!(
                !accepts(&program, char.to_string().as_bytes()),
                "{pattern} on {char:?}"
            );
        }
    }

    assert!(accepts(&utf8(r"\p{Cs}"), b"\xED\xBF\xBF"));
}

#[test]
fn syntax_errors() {
    let cases = [
        ("(ab", "missing ): (ab"),
        ("ab)", "unexpected ): ab)"),
        ("[a-b", "missing ]: [a-b"),
        ("x[z-a]", "invalid character class range: z-a"),
        ("[[:letter:]]", "invalid character class range: [:letter:]"),
        (r"\p{Nope}", r"invalid character class range: \p{Nope}"),
        (r"a\p{L", r"invalid character class range: \p{L"),
        (r"a\", r"trailing \"),
        (r"\8", r"invalid escape sequence: \8"),
        (r"\1", r"invalid escape sequence: \1"),
        (r"\Z", r"invalid escape sequence: \Z"),
        (r"[a-\d]", r"invalid escape sequence: \d"),
        (r"\x{100}", r"invalid escape sequence: \x{100"),
        ("*a", "no argument for repetition operator: *"),
        ("a|+", "no argument for repetition operator: +"),
        ("a**", "bad repetition operator: **"),
        ("a{2}*?", "bad repetition operator: {2}*?"),
        ("a{1001}", "invalid repetition size: {1001}"),
        ("a{3,2}", "invalid repetition size: {3,2}"),
        ("(a{1000}){2}", "invalid repetition size: {2}"),
        ("(?=a)", "invalid perl operator: (?="),
        ("(?i-)", "invalid perl operator: (?i-)"),
        ("(?P<a b>c)", "invalid named capture group: (?P<a b>"),
        ("(?P<a", "invalid named capture group: (?P<a"),
    ];

    for (pattern, reason) in cases {
        assert_eq!(
            error(pattern, RegexOptions::default()),
            format!("Error parsing '{pattern}': {reason}")
        );
    }

    assert_eq!(
        RegexProgram::new(b"a\xFF", utf8_options()),
        Err(RegexError::Syntax {
            pattern: String::from("a\u{FFFD}"),
            error: SyntaxError::Utf8,
        })
    );
}

#[test]
fn memory_budget() {
    let limited = |max_mem| RegexOptions {
        max_mem,
        ..RegexOptions::default()
    };

    for max_mem in [0, 1, 1024] {
        assert!(error("a{1000}", limited(max_mem)).contains("memory budget"));
    }

    let program = RegexProgram::new("a{1000}", limited(1 << 20)).unwrap();
    assert!(accepts(&program, &[b'a'; 1000]));
    assert!(!accepts(&program, &[b'a'; 999]));

    let pairs = "(?:ab|cd){1000}".repeat(200);
    assert!(error(&pairs, RegexOptions::default()).contains("memory budget"));

    let program = RegexProgram::new(&pairs, limited(usize::MAX)).unwrap();
    assert!(accepts(&program, &b"ab".repeat(200_000)));
}

#[test]
fn transition_limit() {
    let limited = |max_transitions, keeps_epsilon| RegexOptions {
        max_transitions,
        keeps_epsilon,
        ..RegexOptions::default()
    };

    let pattern = "(?:.?){10}";

    for keeps_epsilon in [false, true] {
        let program = RegexProgram::new(pattern, limited(usize::MAX, keeps_epsilon)).unwrap();
        let ranges = program.edges().iter().map(|edge| edge.bytes.iter().len());
        let num_transitions = ranges.sum::<usize>() + program.epsilon_edges().len();

        assert_eq!(
            RegexProgram::new(pattern, limited(num_transitions, keeps_epsilon)),
            Ok(program)
        );
        assert_eq!(
            RegexProgram::new(pattern, limited(num_transitions - 1, keeps_epsilon)),
            Err(RegexError::TransitionLimit)
        );
    }

    let pattern = "(?:.?){1000}";
    let program = RegexProgram::new(pattern, epsilon_options(Encoding::Latin1)).unwrap();
    assert!(accepts(&program, b"aaa"));
    assert!(error(pattern, RegexOptions::default()).contains("limit on transitions"));
}

#[test]
fn deep_nesting() {
    let depth = 20_000;
    let nested = |open: &str, close: &str| {
        latin1(&[&open.repeat(depth), "a", &close.repeat(depth)].concat())
    };

    let groups = nested("(", ")");
    let stars = nested("(?:", ")*");

    for word in words(b"ab", 3) {
        assert_eq!(accepts(&groups, &word), word == b"a");
        assert_eq!(accepts(&stars, &word), !word.contains(&b'b'));
    }

    let options = nested("(?:b", ")?");
    assert!(accepts(&options, b""));
    assert!(accepts(&options, b"bbb"));
    assert!(!accepts(&options, b"ba"));

    let branches = nested("(?:b|c", ")");
    assert!(accepts(&branches, b"cb"));
    assert!(!accepts(&branches, b"ca"));
}

#[test]
fn nested_prefixes() {
    let words = (1..=1000).map(|len| "a".repeat(len));
    let pattern = words.chain(["b".to_owned()]).collect::<Vec<_>>().join("|");
    let program = latin1(&pattern);

    for len in [1, 2, 999, 1000] {
        assert!(accepts(&program, &vec![b'a'; len]));
    }

    assert!(accepts(&program, b"b"));
    assert!(!accepts(&program, b""));
    assert!(!accepts(&program, b"ab"));
    assert!(!accepts(&program, &[b'a'; 1001]));
}

#[test]
fn kept_epsilon_edges() {
    let program = RegexProgram::new("a|b*", epsilon_options(Encoding::Latin1)).unwrap();
    assert_ne!(program.epsilon_edges(), []);
    for word in words(b"abc", 4) {
        assert_eq!(accepts(&program, &word), accepts(&latin1("a|b*"), &word));
    }

    assert_eq!(latin1("a|b*").epsilon_edges(), []);
}

#[test]
fn conversions() {
    let program = "[a-c]d|b".parse::<RegexProgram>().unwrap();
    assert_eq!(program, latin1("[a-c]d|b"));
    assert_eq!(
        "(".parse::<RegexProgram>(),
        RegexProgram::new("(", RegexOptions::default())
    );

    // The text of a character outside of ASCII has several bytes, and each of them is a character by default.
    assert!(accepts(&"\u{E9}".parse().unwrap(), b"\xC3\xA9"));
    assert!(!accepts(&"[\u{E9}]".parse().unwrap(), b"\xC3\xA9"));

    let program = RegexProgram::new("a|b*", epsilon_options(Encoding::Latin1)).unwrap();
    let expected = program.to_nfa(Symbol::EPSILON);
    assert!(
        expected
            .delta
            .transitions()
            .any(|transition| transition.symbol == Symbol::EPSILON)
    );
    assert!(Nfa::from(&program).is_identical(&expected));
    assert!(Nfa::from(program.clone()).is_identical(&expected));

    let intervals = IntervalNfa::from(&program);
    assert!(intervals.delta.used_keys().contains(&Interval::EPSILON));
    assert!(intervals.is_identical(&IntervalNfa::from(&expected)));
    assert!(IntervalNfa::from(program).is_identical(&intervals));

    let nfa = mata_regex::parse("[a-c]d|b").unwrap();
    assert!(nfa.is_identical(&latin1("[a-c]d|b").into()));
    assert_eq!(
        mata_regex::parse("(").unwrap_err(),
        "(".parse::<RegexProgram>().unwrap_err()
    );
}

const LETTERS: [char; 6] = ['a', 'b', 'D', 'd', '\n', '\u{E9}'];

/// A regular expression over characters.
enum Regex {
    OneOf(Vec<char>),
    Concat(Vec<Regex>),
    Alternation(Vec<Regex>),
    Repeat(Box<Regex>, usize, Option<usize>),
}

impl Regex {
    /// The positions in `word` where a match that starts at one of `starts` can end.
    fn ends(&self, word: &[char], starts: &BTreeSet<usize>) -> BTreeSet<usize> {
        match self {
            Regex::OneOf(chars) => starts
                .iter()
                .filter(|&&start| word.get(start).is_some_and(|char| chars.contains(char)))
                .map(|start| start + 1)
                .collect(),
            Regex::Concat(items) => items
                .iter()
                .fold(starts.clone(), |starts, item| item.ends(word, &starts)),
            Regex::Alternation(branches) => branches
                .iter()
                .flat_map(|branch| branch.ends(word, starts))
                .collect(),
            Regex::Repeat(inner, min, max) => {
                let mut current = starts.clone();
                for _ in 0..*min {
                    current = inner.ends(word, &current);
                }

                let mut all = current.clone();
                for _ in 0..max.map_or(word.len() + 1, |max| max - min) {
                    current = inner.ends(word, &current);
                    all.extend(&current);
                }

                all
            }
        }
    }

    fn is_match(&self, word: &[char]) -> bool {
        self.ends(word, &BTreeSet::from([0])).contains(&word.len())
    }
}

fn random_leaf(rng: &mut Xoshiro256PlusPlus) -> (String, Regex) {
    let all_but = |excluded: &[char]| {
        LETTERS
            .into_iter()
            .filter(|char| !excluded.contains(char))
            .collect()
    };

    let (text, chars) = match rng.random_range(0..12) {
        0 | 1 => ("a", vec!['a']),
        2 => ("b", vec!['b']),
        3 => ("d", vec!['d']),
        4 => ("(?i:d)", vec!['d', 'D']),
        5 => ("[ab]", vec!['a', 'b']),
        6 => ("[^a]", all_but(&['a'])),
        7 => (".", all_but(&['\n'])),
        8 => ("(?s:.)", all_but(&[])),
        9 => (r"\x{e9}", vec!['\u{E9}']),
        10 => (r"\W", vec!['\n', '\u{E9}']),
        _ => {
            let text = ["", "(?:)", "^", "$", r"\b", r"\Q\E"].choose(rng).unwrap();
            return ((*text).to_owned(), Regex::Concat(Vec::new()));
        }
    };

    (text.to_owned(), Regex::OneOf(chars))
}

fn random_regex(rng: &mut Xoshiro256PlusPlus, depth: usize) -> (String, Regex) {
    if depth == 0 || rng.random_ratio(1, 5) {
        return random_leaf(rng);
    }

    match rng.random_range(0..3) {
        0 => {
            let len = rng.random_range(1..4);
            let (texts, items) = (0..len)
                .map(|_| random_regex(rng, depth - 1))
                .map(|(text, item)| (format!("(?:{text})"), item))
                .unzip::<_, _, String, Vec<_>>();

            (texts, Regex::Concat(items))
        }
        1 => {
            let len = rng.random_range(1..5);
            let (texts, branches) = (0..len)
                .map(|_| random_regex(rng, depth - 1))
                .unzip::<_, _, Vec<_>, Vec<_>>();

            (
                format!("({})", texts.join("|")),
                Regex::Alternation(branches),
            )
        }
        _ => {
            let (operator, min, max) = [
                ("*", 0, None),
                ("+", 1, None),
                ("?", 0, Some(1)),
                ("*?", 0, None),
                ("{2}", 2, Some(2)),
                ("{0}", 0, Some(0)),
                ("{0,2}", 0, Some(2)),
                ("{1,3}", 1, Some(3)),
                ("{2,}", 2, None),
            ]
            .choose(rng)
            .copied()
            .unwrap();
            let (text, inner) = random_regex(rng, depth - 1);

            (
                format!("(?:{text}){operator}"),
                Regex::Repeat(Box::new(inner), min, max),
            )
        }
    }
}

fn random_word(rng: &mut Xoshiro256PlusPlus) -> Vec<char> {
    let len = rng.random_range(0..7);
    (0..len).map(|_| *LETTERS.choose(rng).unwrap()).collect()
}

fn encoded(word: &[char], encoding: Encoding) -> Vec<u8> {
    match encoding {
        Encoding::Latin1 => word
            .iter()
            .map(|&char| u8::try_from(char).unwrap())
            .collect(),
        Encoding::Utf8 => word.iter().collect::<String>().into_bytes(),
    }
}

/// The states that lie on a path from the initial to a final state.
fn useful_states(program: &RegexProgram) -> usize {
    let reached = |mut states: BTreeSet<State>, next: &dyn Fn(State) -> Vec<State>| {
        let mut open = states.iter().copied().collect::<Vec<_>>();

        while let Some(state) = open.pop() {
            for other in next(state) {
                if states.insert(other) {
                    open.push(other);
                }
            }
        }

        states
    };
    let forward = reached(BTreeSet::from([program.initial()]), &|state| {
        let edges = program.edges().iter().filter(|edge| edge.source == state);
        edges.map(|edge| edge.target).collect()
    });
    let backward = reached(program.finals().iter().copied().collect(), &|state| {
        let edges = program.edges().iter().filter(|edge| edge.target == state);
        edges.map(|edge| edge.source).collect()
    });

    forward.intersection(&backward).count()
}

#[test]
fn random_languages() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(20);
    let mut num_matches = 0;

    for _ in 0..1000 {
        let (text, regex) = random_regex(&mut rng, 4);
        let words = (0..40).map(|_| random_word(&mut rng)).collect::<Vec<_>>();

        for encoding in [Encoding::Latin1, Encoding::Utf8] {
            let options = RegexOptions {
                encoding,
                ..RegexOptions::default()
            };

            let program = RegexProgram::new(&text, options).unwrap();
            let with_epsilon = RegexProgram::new(&text, epsilon_options(encoding)).unwrap();

            for word in &words {
                let bytes = encoded(word, encoding);
                let expected = regex.is_match(word);
                num_matches += usize::from(expected);
                assert_eq!(accepts(&program, &bytes), expected, "{text} on {word:?}");
                assert_eq!(
                    accepts(&with_epsilon, &bytes),
                    expected,
                    "{text} on {word:?}"
                );
            }
        }
    }

    assert!(num_matches > 100);
}

#[test]
fn random_interval_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(22);

    for _ in 0..500 {
        let (text, _) = random_regex(&mut rng, 4);

        for encoding in [Encoding::Latin1, Encoding::Utf8] {
            let options = RegexOptions {
                encoding,
                ..RegexOptions::default()
            };

            for options in [options, epsilon_options(encoding)] {
                let program = RegexProgram::new(&text, options).unwrap();
                let nfa = IntervalNfa::from(&program);
                assert_eq!(nfa.num_states(), program.num_states(), "{text}");
                assert!(nfa.to_nfa().is_identical(&Nfa::from(&program)), "{text}");
            }
        }
    }
}

#[test]
fn random_shapes() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(21);

    for _ in 0..500 {
        let (text, _) = random_regex(&mut rng, 4);
        let program = RegexProgram::new(&text, utf8_options()).unwrap();
        if !program.finals().is_empty() {
            assert_eq!(useful_states(&program), program.num_states(), "{text}");
        }

        assert_eq!(program.epsilon_edges(), []);
        assert!(program.finals().is_sorted());

        for [lhs, rhs] in program.edges().array_windows() {
            let is_apart = (lhs.source, lhs.target) != (rhs.source, rhs.target)
                || lhs.bytes.last.saturating_add(1) < rhs.bytes.start;
            assert!(
                (lhs.source, lhs.target) <= (rhs.source, rhs.target),
                "{text}"
            );
            assert!(is_apart, "{text}");
        }
    }
}
