//! Regular expressions made of automata, read back and compared, and those of automata over intervals.

use std::cell::Cell;
use std::fmt::Write as _;
use std::{assert_matches, iter};

use mata_core::alphabet::{AlphabetError, Numbers, SymbolToName};
use mata_core::{Interval, IntervalNfa, Nfa, State, Symbol};
use mata_regex::writer::{Regex, ToRegexError, code_point, named_char};
use mata_regex::{Encoding, RegexOptions, RegexProgram};
use rand::rngs::Xoshiro256PlusPlus;
use rand::{RngExt, SeedableRng};
use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, Hir};

use crate::{accepts, epsilon_options, utf8_options};

/// An automaton that accepts what `pattern` matches.
fn nfa_with(pattern: &str, options: RegexOptions) -> Nfa {
    RegexProgram::new(pattern, options).unwrap().into()
}

fn nfa(pattern: &str) -> Nfa {
    nfa_with(pattern, RegexOptions::default())
}

/// An automaton with state 0 as the only initial state.
fn nfa_of(num_states: usize, finals: &[u16], transitions: &[(u16, u32, u16)]) -> Nfa {
    let mut nfa = Nfa::with_states(num_states);
    nfa.initial.insert(0);
    nfa.finals.extend(finals.iter().copied().map(State::from));

    for &(source, symbol, target) in transitions {
        nfa.delta.insert(source, symbol, target);
    }

    nfa
}

fn fast(nfa: &Nfa) -> String {
    Regex::try_from(nfa).unwrap().to_string()
}

fn short(nfa: &Nfa) -> String {
    Regex::short_from_nfa(nfa, code_point).unwrap().to_string()
}

fn is_accepted(nfa: &Nfa, word: &[char]) -> bool {
    nfa.accepts(word.iter().copied())
}

/// Checks that `pattern` matches the words of up to `max_len` letters that `nfa` accepts, and no others.
fn assert_pattern(pattern: &str, nfa: &Nfa, letters: &[char], max_len: usize) {
    let program = RegexProgram::new(pattern, utf8_options()).unwrap();
    let mut words = vec![Vec::new()];

    for len in 0..=max_len {
        for word in &words {
            let bytes = word.iter().collect::<String>();

            assert_eq!(
                accepts(&program, bytes.as_bytes()),
                is_accepted(nfa, word),
                "{pattern} on {word:?}"
            );
        }

        if len < max_len {
            words = words
                .iter()
                .flat_map(|word| {
                    letters
                        .iter()
                        .map(move |&char| [&word[..], &[char]].concat())
                })
                .collect();
        }
    }
}

/// Checks that the text of `regex` matches the words of up to `max_len` letters that `nfa` accepts, and no others.
fn assert_language(regex: &Regex, nfa: &Nfa, letters: &[char], max_len: usize) {
    let text = regex.to_string();
    assert_eq!(text.len() as u64, regex.text_len(), "{text}");
    assert_pattern(&text, nfa, letters, max_len);
}

#[test]
fn languages_of_patterns() {
    let patterns = [
        "a",
        "abc",
        "a*",
        "(ab)+",
        "a|b|c",
        "(a|b)*abb",
        "abc|abb|acc",
        "a?b+c*",
        "(a|b(ca*c)*b)*",
        "aabb|aab|cabb",
        "a{3,5}",
        "(a{2,3}){2}b{1,}",
        "(a|b)*a(a|b)(a|b)",
        "c(ab|bb)*a|c(ab|bb)*b",
        "(a*b*)*c|(a|bc)+",
        "(a|ab)(c|bca)(b*|c)",
        "",
    ];

    for pattern in patterns {
        for options in [RegexOptions::default(), epsilon_options(Encoding::Latin1)] {
            let nfa = nfa_with(pattern, options);

            for regex in [
                Regex::try_from(&nfa).unwrap(),
                Regex::short_from_nfa(&nfa, code_point).unwrap(),
            ] {
                assert_language(&regex, &nfa, &['a', 'b', 'c'], 6);
            }
        }
    }
}

fn random_state(rng: &mut Xoshiro256PlusPlus, num_states: usize) -> State {
    State::new(rng.random_range(0..num_states)).unwrap()
}

/// A random automaton over the first letters of the alphabet, sometimes with epsilon transitions.
fn random_nfa(rng: &mut Xoshiro256PlusPlus) -> Nfa {
    let num_states = rng.random_range(1..=6);
    let num_letters = rng.random_range(1..=3);
    let has_epsilon = rng.random_ratio(1, 3);

    let mut nfa = Nfa::with_states(num_states);
    for states in [&mut nfa.initial, &mut nfa.finals] {
        states.extend([(); 2].map(|()| random_state(rng, num_states)));
    }

    for _ in 0..rng.random_range(1..=2 * num_states + 1) {
        let symbol = if has_epsilon && rng.random_ratio(1, 4) {
            Symbol::EPSILON
        } else {
            Symbol::from(b'a' + rng.random_range(0..num_letters))
        };

        let [source, target] = [(); 2].map(|()| random_state(rng, num_states));
        nfa.delta.insert(source, symbol, target);
    }

    nfa
}

#[test]
fn languages_of_random_automata() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(1);

    for _ in 0..300 {
        let nfa = random_nfa(&mut rng);
        let regex = Regex::try_from(&nfa).unwrap();
        let short = Regex::short_from_nfa(&nfa, code_point).unwrap();
        assert!(short.text_len() <= regex.text_len());

        for regex in [regex, short] {
            assert_language(&regex, &nfa, &['a', 'b', 'c'], 5);
        }
    }
}

#[test]
fn empty_language() {
    let transitions = [(0, 97, 1), (2, 97, 2)];

    for nfa in [
        Nfa::default(),
        nfa_of(3, &[], &transitions),
        nfa_of(3, &[2], &transitions),
    ] {
        for regex in [
            Regex::try_from(&nfa).unwrap(),
            Regex::short_from_nfa(&nfa, code_point).unwrap(),
        ] {
            assert_eq!(regex.to_string(), r"[^\s\S]");
            assert_eq!(regex.text_len(), 7);
            assert_eq!(regex.smtlib().unwrap().to_string(), "re.none");
        }
    }
}

/// An automaton with state 0 as the only initial state and transitions such as `0a1`, where `_` stands for epsilon.
fn nfa_from(finals: &[u16], transitions: &str) -> Nfa {
    let transitions = transitions
        .split(' ')
        .map(|transition| {
            let chars = transition.chars().collect::<Vec<_>>();
            let state = |index: usize| u16::try_from(chars[index].to_digit(10).unwrap()).unwrap();
            let symbol = match chars[1] {
                '_' => Symbol::EPSILON.value(),
                char => u32::from(char),
            };

            (state(0), symbol, state(2))
        })
        .collect::<Vec<_>>();

    let num_states = transitions
        .iter()
        .map(|&(source, _, target)| usize::from(source.max(target)) + 1)
        .max()
        .unwrap();

    nfa_of(num_states, finals, &transitions)
}

#[test]
fn short_texts() {
    for (finals, transitions, letters, text) in [
        // The binary numbers that three divides.
        (
            &[0][..],
            "000 011 102 110 201 212",
            ['0', '1', '2'],
            "(0|1(01*0)*1)*",
        ),
        (&[3], "0a0 0b0 0a1 1b2 2b3", ['a', 'b', 'c'], "[ab]*abb"),
        (&[1], "0a0 0_1 1b1", ['a', 'b', 'c'], "a*b*"),
        (
            &[3],
            "0a1 1b0 0b2 2a0 0c3 1c3",
            ['a', 'b', 'c'],
            "(ba|ab)*a?c",
        ),
        (&[1, 3], "0a1 1a2 2a3 3a1", ['a', 'b', 'c'], "a(aaa)*(aa)?"),
        (
            &[1, 2],
            "0a1 0b1 1_2 2c2 2a0",
            ['a', 'b', 'c'],
            "[ab](c|a[ab])*",
        ),
        // All words over one letter, by a loop through three states.
        (&[0, 1, 2], "0a1 1a2 2a0", ['a', 'b', 'c'], "a*"),
    ] {
        let nfa = nfa_from(finals, transitions);
        let short = Regex::short_from_nfa(&nfa, code_point).unwrap();
        assert!(short.text_len() <= text.len() as u64, "{short}");

        for regex in [Regex::try_from(&nfa).unwrap(), short] {
            assert_language(&regex, &nfa, &letters, 7);
        }
    }
}

/// The set of characters with the given ranges of code points.
fn class_of(ranges: &[(u32, u32)]) -> Hir {
    let char_of = |code| char::from_u32(code).unwrap();
    let ranges = ranges
        .iter()
        .map(|&(start, end)| ClassUnicodeRange::new(char_of(start), char_of(end)));

    Hir::class(Class::Unicode(ClassUnicode::new(ranges)))
}

#[test]
fn characters() {
    let assert_class = |ranges: &[(u32, u32)], max_len: usize| {
        let transitions = ranges
            .iter()
            .flat_map(|&(start, end)| (start..=end).map(|symbol| (0, symbol, 1)))
            .collect::<Vec<_>>();

        let nfa = nfa_of(2, &[1], &transitions);

        for text in [fast(&nfa), short(&nfa)] {
            assert_eq!(regex_syntax::parse(&text).unwrap(), class_of(ranges));
            assert!(text.is_ascii());
            assert!(text.len() <= max_len, "{text}");
        }
    };

    let max_code = u32::from(char::MAX);

    for code in (0..=0x100).chain([0xD7FF, 0xE000, max_code]) {
        let is_printed = (0x20..0x7F).contains(&code);
        let max_len = if is_printed { 2 } else { r"\x{10FFFF}".len() };
        assert_class(&[(code, code)], max_len);

        // Between two characters and before one, where a class can have other reserved characters.
        if code > 0 && code < max_code {
            let [first, single, last] = [0, code, max_code].map(|code| (code, code));
            let max_len = r"[\x00\x{10FFFF}\x{10FFFF}]".len();
            assert_class(&[first, single, last], max_len);
            assert_class(&[single, last], max_len);
        }
    }

    let a = u32::from('a');
    assert_class(&[(a, a + 1)], "[ab]".len());
    assert_class(&[(a, a + 2)], "[a-c]".len());
    assert_class(&[(a, a), (a + 2, a + 3), (a + 5, a + 8)], "[acdf-i]".len());
    assert_class(&[(0, 0xFF)], r"[\x00-\xFF]".len());
    // The surrogates between the two characters are not characters.
    assert_class(
        &[(0xD7FF, 0xD7FF), (0xE000, 0xE000)],
        r"[\x{D7FF}-\x{E000}]".len(),
    );
}

#[test]
fn symbols_without_characters() {
    for symbol in [0xD800, 0xDFFF, 0x11_0000, Symbol::DONT_CARE.value()] {
        let error = ToRegexError::NotAChar {
            symbol: symbol.into(),
        };
        assert_eq!(
            error.to_string(),
            format!("symbol {symbol} is not a Unicode scalar value")
        );

        let nfa = nfa_of(2, &[1], &[(0, symbol, 1)]);
        assert_eq!(Regex::try_from(&nfa).unwrap_err(), error);
        assert_eq!(Regex::short_from_nfa(&nfa, code_point).unwrap_err(), error);

        // Nor do they have to be if they are in no word.
        assert_eq!(fast(&nfa_of(2, &[0], &[(0, symbol, 1)])), "()");
    }
}

#[test]
fn names_of_symbols() {
    // The words of `(x|z)y*z` over three symbols.
    let nfa_over = |x, y, z| nfa_of(3, &[2], &[(0, x, 1), (1, y, 1), (1, z, 2), (0, z, 1)]);
    let nfa = nfa_over(0, 1, 2);

    let regex_with = |names: [&str; 3]| {
        let num_calls = Cell::new(0);
        let char_of = |symbol: Symbol| {
            num_calls.update(|calls| calls + 1);
            named_char(symbol, names[symbol.value() as usize])
        };

        let regex = Regex::short_from_nfa(&nfa, char_of)?;
        assert_eq!(num_calls.get(), 3);

        Ok::<_, ToRegexError>(regex)
    };

    for chars in [
        ['a', 'b', '*'],
        ['\u{17F}', 'b', '\u{20AC}'],
        ['2', '1', '0'],
    ] {
        let names = chars.map(String::from);
        let regex = regex_with(names.each_ref().map(String::as_str)).unwrap();
        let [x, y, z] = chars.map(u32::from);
        assert_language(&regex, &nfa_over(x, y, z), &chars, 5);
    }

    for name in ["", "ab", "10", "e\u{301}"] {
        assert_eq!(
            regex_with(["a", name, "c"]).unwrap_err().to_string(),
            format!("the name '{name}' of symbol 1 is not a single character")
        );
    }

    // An error of an alphabet is passed on.
    let missing = AlphabetError::Other {
        message: "no name".to_owned(),
    };
    let error = Regex::from_nfa(&nfa, |_| Err(missing.clone().into())).unwrap_err();
    assert_eq!(error, ToRegexError::Alphabet(missing));

    let digits = Regex::from_nfa(&nfa, |symbol| named_char(symbol, &Numbers.name_of(symbol)?));
    let [x, y, z] = ['0', '1', '2'].map(u32::from);
    assert_language(&digits.unwrap(), &nfa_over(x, y, z), &['0', '1', '2'], 5);
}

/// The next token of a term. A string literal keeps its first quotation mark, and each of its characters is written by
/// its code point.
fn next_token(term: &mut &str) -> Option<String> {
    let rest = term.trim_start();
    let first = rest.chars().next()?;

    if first != '"' {
        let is_bracket = "()".contains(first);
        let end = rest.find([' ', '(', ')']).unwrap_or(rest.len());
        let (token, after) = rest.split_at(if is_bracket { 1 } else { end });
        *term = after;

        return Some(token.to_owned());
    }

    let mut token = String::from(first);
    let mut rest = &rest[1..];

    loop {
        let code = if let Some(after) = rest.strip_prefix(r"\u{") {
            let (digits, after) = after.split_once('}').unwrap();
            rest = after;
            u32::from_str_radix(digits, 16).unwrap()
        } else if let Some(after) = rest.strip_prefix("\"\"") {
            rest = after;
            u32::from('"')
        } else if let Some(after) = rest.strip_prefix('"') {
            *term = after;
            return Some(token);
        } else {
            let char = rest.chars().next().unwrap();
            assert!((' '..='~').contains(&char), "{char:?}");
            rest = &rest[1..];

            u32::from(char)
        };

        write!(token, r"\x{{{code:X}}}").unwrap();
    }
}

/// The pattern for the next term, or `None` at the end of the term around it.
fn read_term(term: &mut &str) -> Option<String> {
    let token = next_token(term)?;

    if let Some(string) = token.strip_prefix('"') {
        return Some(string.to_owned());
    }

    match token.as_str() {
        ")" => return None,
        "re.none" => return Some(r"[^\s\S]".to_owned()),
        token => assert_eq!(token, "("),
    }

    let mut operator = next_token(term)?;

    // The operator `(_ re.loop 2 3)` has the numbers of repetitions.
    let mut counts = Vec::new();

    if operator == "(" {
        assert_eq!(next_token(term)?, "_");
        operator = next_token(term)?;
        counts.extend(iter::from_fn(|| {
            next_token(term).filter(|token| token != ")")
        }));
    }

    let operands = iter::from_fn(|| read_term(term)).collect::<Vec<_>>();

    let pattern = match (operator.as_str(), &counts[..], &operands[..]) {
        ("str.to_re", [], [string]) => string.clone(),
        ("re.++", [], [_, _, ..]) => operands.concat(),
        ("re.union", [], [_, _, ..]) => operands.join("|"),
        ("re.range", [], [start, end]) => format!("[{start}-{end}]"),
        ("re.*", [], [operand]) => format!("{operand}*"),
        ("re.+", [], [operand]) => format!("{operand}+"),
        ("re.opt", [], [operand]) => format!("{operand}?"),
        ("re.^", [count], [operand]) => format!("{operand}{{{count}}}"),
        ("re.loop", [min, max], [operand]) => format!("{operand}{{{min},{max}}}"),
        _ => panic!("{operator} {counts:?} {operands:?}"),
    };

    Some(format!("(?:{pattern})"))
}

/// The pattern for the SMT-LIB term of `regex`.
fn pattern_of_term(regex: &Regex) -> String {
    let term = regex.smtlib().unwrap().to_string();
    let mut rest = term.as_str();
    let pattern = read_term(&mut rest).unwrap();
    assert_eq!(rest, "", "{term}");

    pattern
}

#[test]
fn smtlib_terms() {
    for char in ['"', '\\', '\n', ' ', '~', '\x7F', '\u{20AC}', '\u{2FFFF}'] {
        let nfa = nfa_of(2, &[1], &[(0, char.into(), 1)]);
        let regex = Regex::short_from_nfa(&nfa, code_point).unwrap();
        assert_pattern(&pattern_of_term(&regex), &nfa, &[char, 'u'], 2);
    }

    for (pattern, letters, max_len) in [
        ("", &['a'][..], 2),
        ("[a-z]", &['a', 'm', 'z', '`', '{', '-'], 2),
        ("[a-c0]", &['a', 'b', 'c', 'd', '0', '1'], 2),
        ("a*", &['a', 'b'], 4),
        ("a+", &['a', 'b'], 4),
        ("ab?", &['a', 'b'], 4),
        ("a{40}", &['a'], 100),
        ("a{40,50}", &['a'], 100),
        ("a{40,}", &['a'], 100),
    ] {
        let nfa = nfa(pattern);
        let regex = Regex::short_from_nfa(&nfa, code_point).unwrap();
        assert_pattern(&pattern_of_term(&regex), &nfa, letters, max_len);
        assert!(regex.smtlib().unwrap().to_string().len() < 100);
    }

    let nfa = nfa_of(2, &[1], &[(0, 97, 1), (0, 0x3_0000, 1)]);
    let regex = Regex::try_from(&nfa).unwrap();
    assert_eq!(regex.smtlib().unwrap_err(), ToRegexError::NotInSmtLib);
}

#[test]
fn languages_of_smtlib_terms() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(2);

    for _ in 0..300 {
        let random = random_nfa(&mut rng);

        for regex in [
            Regex::try_from(&random).unwrap(),
            Regex::short_from_nfa(&random, code_point).unwrap(),
        ] {
            let pattern = pattern_of_term(&regex);
            assert!(nfa(&pattern).is_equivalent_to(&random), "{pattern}");
        }
    }
}

/// An automaton for the word `ababab...`.
fn chain(len: u16) -> Nfa {
    let transitions = (0..len)
        .map(|state| (state, 97 + u32::from(state % 2), state + 1))
        .collect::<Vec<_>>();

    nfa_of(usize::from(len) + 1, &[len], &transitions)
}

#[test]
fn long_words() {
    let len = 20_001;
    let nfa = chain(len);
    let word = b"ab".repeat(usize::from(len));
    let word = &word[..usize::from(len)];

    let fast = fast(&nfa);
    let short = short(&nfa);
    assert!(fast.len() <= word.len());
    assert!(short.len() <= fast.len());

    for text in [fast, short] {
        let program = RegexProgram::new(&text, utf8_options()).unwrap();
        assert!(accepts(&program, word));
        assert!(!accepts(&program, &word[..word.len() - 1]));
        assert!(!accepts(&program, &word[2..]));
    }
}

/// An automaton with a letter of its own for each pair of states.
fn complete(num_states: u16) -> Nfa {
    let states = 0..num_states;
    let transitions = states
        .clone()
        .flat_map(|source| states.clone().map(move |target| (source, target)))
        .zip(0x100..)
        .map(|((source, target), symbol)| (source, symbol, target))
        .collect::<Vec<_>>();

    nfa_of(num_states.into(), &[0], &transitions)
}

#[test]
fn work_budget() {
    let nfa = complete(220);

    for result in [
        Regex::try_from(&nfa),
        Regex::short_from_nfa(&nfa, code_point),
    ] {
        assert_eq!(result.unwrap_err(), ToRegexError::WorkBudget);
    }
}

#[test]
fn texts_above_the_limit() {
    let small = complete(3);
    let text = mata_regex::to_string(&small).unwrap();
    assert_eq!(text, fast(&small));
    assert_language(
        &Regex::try_from(&small).unwrap(),
        &small,
        &['\u{100}', '\u{104}'],
        4,
    );

    // The expression has equal parts in many places, so it takes little memory but would fill it as a text.
    let nfa = complete(18);
    let len = Regex::try_from(&nfa).unwrap().text_len();
    let max_len = 64 << 20;
    assert!(len > max_len, "{len}");

    let error = mata_regex::to_string(&nfa).unwrap_err();
    assert_eq!(error, ToRegexError::TooLong { len, max_len });
    assert_eq!(
        error.to_string(),
        format!("the regular expression has {len} bytes, more than {max_len}")
    );

    let intervals = IntervalNfa::from(&nfa);
    assert_matches!(
        mata_regex::to_string(&intervals),
        Err(ToRegexError::TooLong { .. })
    );
}

/// The characters of the random automata, in three groups of neighbours.
const CHARS: [char; 8] = ['a', 'b', 'c', 'd', 'e', '\u{E000}', '\u{E001}', char::MAX];

fn interval(start: u32, end: u32) -> Interval {
    Interval::new(start, end).unwrap()
}

fn random_interval(rng: &mut Xoshiro256PlusPlus) -> Interval {
    let ranges = [(0, 4), (5, 6), (7, 7)];
    let (first, last) = ranges[rng.random_range(0..ranges.len())];
    let start = rng.random_range(first..=last);
    let end = rng.random_range(start..=last);

    interval(CHARS[start].into(), CHARS[end].into())
}

/// An automaton whose intervals have few symbols.
fn random_interval_nfa(rng: &mut Xoshiro256PlusPlus) -> IntervalNfa {
    let num_states = rng.random_range(1..8);

    let mut nfa = if rng.random_bool(0.5) {
        IntervalNfa::with_states(num_states)
    } else {
        IntervalNfa::new()
    };

    for _ in 0..rng.random_range(0..3 * num_states) {
        let [source, target] = [(); 2].map(|()| random_state(rng, num_states));
        nfa.delta.insert(source, random_interval(rng), target);
    }

    for states in [&mut nfa.initial, &mut nfa.finals] {
        for _ in 0..rng.random_range(0..3) {
            states.insert(random_state(rng, num_states));
        }
    }

    nfa
}

#[test]
fn automata_over_intervals() {
    let mut rng = Xoshiro256PlusPlus::seed_from_u64(9);
    let letters = ['a', 'c', 'e', CHARS[6], char::MAX];
    let mut num_checked = 0;

    for _ in 0..500 {
        let nfa = random_interval_nfa(&mut rng);
        let expanded = nfa.to_nfa();
        num_checked += usize::from(!expanded.is_lang_empty());

        let regex = Regex::try_from(&nfa).unwrap();
        let short = Regex::short_from_interval_nfa(&nfa).unwrap();
        assert!(short.text_len() <= regex.text_len());

        for regex in [regex, short] {
            assert_language(&regex, &expanded, &letters, 3);
        }
    }

    assert!(num_checked > 100);

    let error = |start, end| {
        let mut nfa = IntervalNfa::from_word([Symbol::new(start)]);
        nfa.delta.insert(0, interval(start, end), 1);

        Regex::try_from(&nfa).unwrap_err().to_string()
    };

    assert_eq!(
        error(0x61, 0x10_FFFF),
        "symbol 55296 is not a Unicode scalar value"
    );
    assert_eq!(
        error(0xE000, 0x11_0001),
        "symbol 1114112 is not a Unicode scalar value"
    );
    assert_eq!(
        error(0xDF00, 0xF000),
        "symbol 57088 is not a Unicode scalar value"
    );

    let mut nfa = IntervalNfa::from_word([Symbol::new(0xE000)]);
    nfa.delta.insert(0, interval(0xE000, 0x10_FFFF), 1);

    let text = Regex::try_from(&nfa).unwrap().to_string();
    assert_eq!(
        regex_syntax::parse(&text).unwrap(),
        class_of(&[(0xE000, 0x10_FFFF)])
    );
}
