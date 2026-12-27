//! Tests of the regex printing against strings libmata `0f13cd0daf8f` printed for the same automata
//! (`libmata-expected.tsv`: case, mode, syntax, regex or `!` and the exception).

use super::{RegexError, RegexPrintMode};
use crate::{EPSILON, Nfa, State, Symbol};

/// libmata's test generator: a 64-bit LCG.
struct Lcg(u64);

impl Lcg {
	fn next(&mut self, bound: u32) -> u32 {
		self.0 = self
			.0
			.wrapping_mul(6_364_136_223_846_793_005)
			.wrapping_add(1_442_695_040_888_963_407);
		((self.0 >> 33) % u64::from(bound)) as u32
	}
}

fn automaton(
	num_states: usize,
	initial: &[State],
	final_: &[State],
	transitions: &[(State, Symbol, State)],
) -> Nfa {
	let mut aut = Nfa::with_states(num_states);
	for &state in initial {
		aut.initial.insert(state);
	}
	for &state in final_ {
		aut.final_.insert(state);
	}
	for &(source, symbol, target) in transitions {
		aut.add_transition(source, symbol, target);
	}
	aut
}

fn random(seed: u64) -> Nfa {
	let mut lcg = Lcg(seed);
	let n = 3 + lcg.next(5);
	let mut aut = Nfa::with_states(n as usize);
	aut.initial.insert(0);
	for state in 0..n {
		if lcg.next(3) == 0 {
			aut.final_.insert(state);
		}
	}
	aut.final_.insert(n - 1);
	let m = n * 2 + lcg.next(n * 2);
	for _ in 0..m {
		let source = lcg.next(n);
		let symbol = if lcg.next(5) == 0 {
			EPSILON
		} else {
			Symbol::from(b'a') + lcg.next(3)
		};
		let target = lcg.next(n);
		aut.add_transition(source, symbol, target);
	}
	aut
}

/// Words of a first letter of three, then one of 24, then possibly a digit: many alternatives of each start.
fn wide() -> Nfa {
	let mut aut = Nfa::with_states(1);
	aut.initial.insert(0);
	let fin = aut.add_state();
	aut.final_.insert(fin);
	for i in 0..24 {
		let mid = aut.add_state();
		aut.add_transition(0, Symbol::from(b'A') + i % 3, mid);
		for j in 0..3 {
			if (i + j) % 2 == 0 {
				aut.add_transition(mid, Symbol::from(b'a') + i, fin);
			} else {
				let next = aut.add_state();
				aut.add_transition(mid, Symbol::from(b'a') + i, next);
				aut.add_transition(next, Symbol::from(b'0') + j, fin);
			}
		}
	}
	aut
}

fn case(name: &str) -> Nfa {
	let (a, b, c, d) = (
		Symbol::from(b'a'),
		Symbol::from(b'b'),
		Symbol::from(b'c'),
		Symbol::from(b'd'),
	);
	match name {
		"no_states" => Nfa::new(),
		"no_final" => automaton(2, &[0], &[], &[(0, a, 1)]),
		"epsilon" => automaton(1, &[0], &[0], &[]),
		"epsilon_or_a" => automaton(2, &[0], &[1], &[(0, EPSILON, 1), (0, a, 1)]),
		"loop_union" => automaton(2, &[0], &[1], &[(0, a, 0), (0, b, 0), (0, c, 1)]),
		"union_plus" => automaton(
			5,
			&[0],
			&[2, 4],
			&[(0, a, 1), (1, b, 2), (1, c, 2), (0, d, 4), (4, d, 4)],
		),
		"repeat5" => automaton(
			6,
			&[0],
			&[5],
			&(0..5).map(|q| (q, a, q + 1)).collect::<Vec<_>>(),
		),
		"specials" => automaton(
			2,
			&[0],
			&[1],
			&[
				(0, Symbol::from(b'.'), 1),
				(0, Symbol::from(b'\n'), 1),
				(0, 0x17F, 1),
				(0, Symbol::from(b'"'), 1),
				(0, Symbol::from(b'\\'), 1),
				(0, 0x2_FFFF, 1),
				(0, 1, 1),
			],
		),
		"surrogate" => automaton(2, &[0], &[1], &[(0, 0xD800, 1)]),
		"above_smt" => automaton(2, &[0], &[1], &[(0, 0x3_0000, 1)]),
		"wide" => wide(),
		_ => random(
			name.strip_prefix("random")
				.and_then(|seed| seed.parse().ok())
				.expect("a known case"),
		),
	}
}

fn printed(result: Result<String, RegexError>) -> String {
	match result {
		Ok(regex) => regex,
		Err(error) if error.is_invalid_argument() => "!invalid_argument".to_owned(),
		Err(_) => "!length_error".to_owned(),
	}
}

#[test]
fn prints_as_libmata() {
	let expected = include_str!("libmata-expected.tsv");
	let mut checked = 0;
	for line in expected.lines() {
		let fields: Vec<&str> = line.splitn(4, '\t').collect();
		let [name, mode, syntax, regex] = fields[..] else {
			panic!("malformed line {line}");
		};
		let aut = case(name);
		let mode = if mode == "fast" {
			RegexPrintMode::Fast
		} else {
			RegexPrintMode::Readable
		};
		let result = if syntax == "smt" {
			aut.print_to_smtlib_regex(mode)
		} else {
			aut.print_to_regex(mode)
		};
		assert_eq!(printed(result), regex, "{name} {mode:?} {syntax}");
		checked += 1;
	}
	assert_eq!(checked, 92);
}

#[test]
fn prints_the_empty_language_and_the_empty_word() {
	for mode in [RegexPrintMode::Fast, RegexPrintMode::Readable] {
		assert_eq!(case("no_final").print_to_regex(mode).unwrap(), r"[^\s\S]");
		assert_eq!(
			case("no_states").print_to_smtlib_regex(mode).unwrap(),
			"re.none"
		);
		assert_eq!(case("epsilon").print_to_regex(mode).unwrap(), "()");
		assert_eq!(
			case("epsilon").print_to_smtlib_regex(mode).unwrap(),
			r#"(str.to_re "")"#
		);
		assert_eq!(case("epsilon_or_a").print_to_regex(mode).unwrap(), "a?");
	}
}

#[test]
fn prints_loops_unions_and_repetitions() {
	for mode in [RegexPrintMode::Fast, RegexPrintMode::Readable] {
		assert_eq!(case("loop_union").print_to_regex(mode).unwrap(), "[ab]*c");
		assert_eq!(case("union_plus").print_to_regex(mode).unwrap(), "a[bc]|d+");
		assert_eq!(
			case("loop_union").print_to_smtlib_regex(mode).unwrap(),
			r#"(re.++ (re.* (re.range "a" "b")) (str.to_re "c"))"#
		);
	}
	assert_eq!(
		case("repeat5")
			.print_to_regex(RegexPrintMode::Fast)
			.unwrap(),
		"aaaaa"
	);
	assert_eq!(
		case("repeat5")
			.print_to_regex(RegexPrintMode::Readable)
			.unwrap(),
		"a{5}"
	);
	assert_eq!(
		case("repeat5")
			.print_to_smtlib_regex(RegexPrintMode::Readable)
			.unwrap(),
		r#"((_ re.^ 5) (str.to_re "a"))"#
	);
}

#[test]
fn rejects_unrepresentable_symbols() {
	assert_eq!(
		case("surrogate").print_to_regex(RegexPrintMode::Fast),
		Err(RegexError::NotUnicodeScalarValue(0xD800))
	);
	assert_eq!(
		case("above_smt")
			.print_to_regex(RegexPrintMode::Fast)
			.unwrap(),
		r"\x{30000}"
	);
	assert_eq!(
		case("above_smt").print_to_smtlib_regex(RegexPrintMode::Readable),
		Err(RegexError::OutsideSmtlibRange(0x3_0000))
	);
}
