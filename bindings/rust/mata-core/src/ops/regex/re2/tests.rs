//! Boundary tests of the RE2-compatible construction: supported syntax, explicit rejections, encodings and
//! the memory budget, without depending on libmata (the differential comparison lives in mata-core-bench).

use super::{
	Encoding, Re2Error, Re2ErrorCode, Re2Options, create_from_regex, create_nfa, parse_re2,
};
use crate::Nfa;

fn latin1(pattern: &str) -> Nfa {
	create_from_regex(pattern.as_bytes(), false).expect("the pattern compiles")
}

fn epsilon_free(pattern: &str) -> Nfa {
	create_nfa(
		pattern.as_bytes(),
		&Re2Options {
			trim: false,
			reduce: false,
			..Re2Options::default()
		},
	)
	.expect("the pattern compiles")
}

#[test]
fn literals_and_escapes() {
	let nfa = latin1(r"a\.b\x41\101\n\r\t\a\f\v");
	assert!(nfa.num_states() > 1);
	assert!(nfa.delta.num_transitions() >= 10);
	assert_eq!(latin1(r"\x{41}").delta.num_transitions(), 1);
	assert_eq!(latin1("").num_states(), 1);
	assert!(latin1("").final_.contains(0));
	assert_eq!(latin1("|").num_states(), 1);
	assert!(latin1("|").final_.contains(0));
}

#[test]
fn classes_and_repetitions() {
	let class = epsilon_free("[a-z]");
	assert_eq!(class.delta.num_transitions(), 26);
	let negated = epsilon_free("[^a-z]");
	assert_eq!(negated.delta.num_transitions(), 230);
	let repeated = latin1("a{2,4}");
	assert_eq!(repeated.num_states(), 5);
	assert!(latin1("a{0}").final_.contains(0));
	assert_eq!(latin1("a{1}").num_states(), 2);
	let empty_alt = epsilon_free("a||b");
	assert_eq!(empty_alt.initial.len(), 1);
	assert!(!empty_alt.final_.is_empty());
}

#[test]
fn latin1_bytes_and_utf8() {
	// Latin-1 maps every pattern byte to one symbol, including bytes above ASCII.
	let latin = create_nfa(
		&[0xE9],
		&Re2Options {
			trim: false,
			reduce: false,
			..Re2Options::default()
		},
	)
	.expect("the pattern compiles");
	assert_eq!(latin.delta.state_post(0)[0].symbol, 0xE9);
	// UTF-8 compiles a multi-byte rune into a byte path.
	let utf8 = create_nfa(
		"Ā".as_bytes(),
		&Re2Options {
			encoding: Encoding::Utf8,
			trim: false,
			reduce: false,
			..Re2Options::default()
		},
	)
	.expect("the pattern compiles");
	assert_eq!(utf8.delta.state_post(0)[0].symbol, 0xC4);
	assert_eq!(utf8.delta.state_post(1)[0].symbol, 0x80);
}

#[test]
fn epsilon_option_keeps_instruction_states() {
	let with_epsilon = create_nfa(
		b"abc",
		&Re2Options {
			keep_epsilon: true,
			trim: false,
			reduce: false,
			..Re2Options::default()
		},
	)
	.expect("the pattern compiles");
	assert!(with_epsilon.num_states() >= 7);
	let without = epsilon_free("abc");
	assert!(!without.delta.transitions().any(|t| t.symbol == 306));
}

#[test]
fn reduce_option_changes_nothing_semantically() {
	let pattern = "(a|b)*abb";
	let reduced = create_from_regex(pattern.as_bytes(), true).expect("the pattern compiles");
	let unreduced = create_from_regex(pattern.as_bytes(), false).expect("the pattern compiles");
	assert!(reduced.num_states() <= unreduced.num_states());
	assert!(!reduced.final_.is_empty());
}

#[test]
fn rejected_patterns_have_re2_error_codes() {
	for (pattern, code) in [
		(r"\q", Re2ErrorCode::BadEscape),
		("[z-a]", Re2ErrorCode::BadCharRange),
		("[abc", Re2ErrorCode::MissingBracket),
		("(abc", Re2ErrorCode::MissingParen),
		("abc)", Re2ErrorCode::UnexpectedParen),
		("abc\\", Re2ErrorCode::TrailingBackslash),
		("*abc", Re2ErrorCode::RepeatArgument),
		("a{1001}", Re2ErrorCode::RepeatSize),
		("a**", Re2ErrorCode::RepeatOp),
		("(?x:a)", Re2ErrorCode::BadPerlOp),
		("(?P<a-b>x)", Re2ErrorCode::BadNamedCapture),
		(r"\p{Nope}", Re2ErrorCode::BadCharRange),
	] {
		let error = create_from_regex(pattern.as_bytes(), false)
			.expect_err(&format!("the pattern is rejected: {pattern}"));
		assert!(
			matches!(error, Re2Error::Parse { code: actual, .. } if actual == code),
			"{pattern}: {error}"
		);
		assert_eq!(error.kind(), "invalid_argument");
		assert!(
			error
				.message_bytes(pattern.as_bytes())
				.starts_with(b"Error parsing '")
		);
	}
}

#[test]
fn memory_budget_boundaries() {
	// A tiny budget leaves no room for the program, a generous one compiles the same pattern.
	assert!(matches!(
		create_nfa(
			b"abc",
			&Re2Options {
				max_mem: 1,
				..Re2Options::default()
			},
		),
		Err(Re2Error::CompileBudget)
	));
	assert!(
		create_nfa(
			b"abc",
			&Re2Options {
				max_mem: 100_000,
				..Re2Options::default()
			},
		)
		.is_ok()
	);
}

#[test]
fn staged_parse_and_compile_are_separate() {
	let mut parsed = parse_re2(b"abc", Encoding::Latin1).expect("the pattern parses");
	let program = parsed.compile(0).expect("the pattern compiles");
	assert!(program.size() >= 4);
	let nfa = program.to_nfa();
	assert_eq!(nfa.num_states(), 4);
	assert_eq!(nfa.delta.num_transitions(), 3);
	let with_epsilon = program.to_nfa_with_epsilon(306);
	assert!(with_epsilon.num_states() >= 7);
}

#[test]
fn anchors_and_boundaries_are_empty_width() {
	let nfa = epsilon_free("^abc$");
	assert_eq!(nfa.delta.num_transitions(), 3);
	let boundary = epsilon_free(r"a\bb");
	assert_eq!(boundary.delta.num_transitions(), 2);
	let any_byte = epsilon_free(r"a\Cb");
	assert_eq!(any_byte.delta.num_transitions(), 258);
}
