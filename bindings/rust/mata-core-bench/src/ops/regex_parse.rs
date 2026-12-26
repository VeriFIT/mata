//! Compares `mata::parser::create_nfa` (RE2 regexes) against `mata_core::ops::regex::re2::create_nfa` on
//! pattern text, the way `parser.rs` compares the `.mata` readers.
//!
//! The corpus is a text file with one tab-separated case per line:
//! `name <TAB> flags <TAB> max_mem <TAB> pattern`. `flags` is a decimal bit mask: 1 keeps epsilon
//! transitions, 2 selects UTF-8 instead of Latin-1, 4 trims, 8 reduces. The pattern may contain any byte
//! except newline and tab (hex escapes cover the rest).

use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use mata_core::Nfa;
use mata_core::flat::encode as encode_nfa;
use mata_core::ops::regex::re2::{self, Encoding, Re2Options};
use serde_json::{Value, json};

use super::super::cpp::{CppNfa, CppText, RawNfa, RawText};
use super::super::{RunOptions, Variant, median};

unsafe extern "C" {
	fn mcb_re2_create_nfa(
		pattern: *const u8,
		len: usize,
		flags: u32,
		max_mem: i64,
		error: *mut *mut RawText,
	) -> *mut RawNfa;
}

/// The automaton, or the exception libmata threw as `kind: message`.
#[derive(Debug)]
enum Parsed {
	Nfa(Nfa),
	Error(String),
}

fn options_of(flags: u32, max_mem: i64) -> Re2Options {
	Re2Options {
		keep_epsilon: flags & 1 != 0,
		encoding: if flags & 2 != 0 {
			Encoding::Utf8
		} else {
			Encoding::Latin1
		},
		trim: flags & 4 != 0,
		reduce: flags & 8 != 0,
		max_mem,
		..Re2Options::default()
	}
}

fn cpp(pattern: &[u8], flags: u32, max_mem: i64) -> (f64, Result<CppNfa, String>) {
	let mut error = std::ptr::null_mut();
	let start = Instant::now();
	// SAFETY: the pattern is alive for the call; the glue owns the returned values.
	let raw = unsafe {
		mcb_re2_create_nfa(
			pattern.as_ptr(),
			pattern.len(),
			flags,
			max_mem,
			&raw mut error,
		)
	};
	let elapsed = start.elapsed().as_secs_f64();
	if raw.is_null() {
		let error = CppText::from_raw(error).map(|text| {
			std::str::from_utf8(text.bytes())
				.unwrap_or("non-utf8 error")
				.to_owned()
		});
		return (
			elapsed,
			Err(error.unwrap_or_else(|| "unknown error".to_owned())),
		);
	}
	(elapsed, Ok(CppNfa::from_raw(raw)))
}

fn rust(pattern: &[u8], flags: u32, max_mem: i64) -> (f64, Parsed) {
	let start = Instant::now();
	let result = black_box(re2::create_nfa(pattern, &options_of(flags, max_mem)));
	let elapsed = start.elapsed().as_secs_f64();
	let parsed = match result {
		Ok(nfa) => Parsed::Nfa(nfa),
		Err(error) => Parsed::Error(format!(
			"{}: {}",
			error.kind(),
			String::from_utf8_lossy(&error.message_bytes(pattern))
		)),
	};
	(elapsed, parsed)
}

fn canonical_cpp(aut: &CppNfa) -> Vec<u32> {
	let mut words = aut.to_flat();
	super::super::sort_initial_final(&mut words);
	words
}

fn canonical_rust(aut: &Nfa) -> Vec<u32> {
	let mut words = encode_nfa(aut);
	super::super::sort_initial_final(&mut words);
	words
}

/// The cases of a corpus file.
pub(crate) struct Case {
	pub(crate) name: String,
	pub(crate) flags: u32,
	pub(crate) max_mem: i64,
	pub(crate) pattern: Vec<u8>,
}

impl Case {
	pub(crate) fn parse(line: &str) -> Option<Self> {
		let mut fields = line.splitn(4, '\t');
		let name = fields.next()?.to_owned();
		let flags = fields.next()?.parse().ok()?;
		let max_mem = fields.next()?.parse().ok()?;
		Some(Case {
			name,
			flags,
			max_mem,
			pattern: fields.next()?.as_bytes().to_vec(),
		})
	}
}

/// One comparison; also the unit-test entry point for a single case.
pub(crate) fn check(case: &Case) -> Value {
	let (_, cpp) = cpp(&case.pattern, case.flags, case.max_mem);
	let (_, rust) = rust(&case.pattern, case.flags, case.max_mem);
	match (cpp, rust) {
		(Ok(cpp), Parsed::Nfa(rust)) => {
			let cpp_words = canonical_cpp(&cpp);
			let rust_words = canonical_rust(&rust);
			json!({"name": case.name, "ok": cpp_words == rust_words,
				"cpp": cpp_words, "rust": rust_words})
		}
		(Err(cpp), Parsed::Error(rust)) => {
			json!({"name": case.name, "ok": cpp == rust, "cpp_error": cpp, "rust_error": rust})
		}
		(Ok(cpp), Parsed::Error(rust)) => {
			json!({"name": case.name, "ok": false, "cpp": canonical_cpp(&cpp), "rust_error": rust})
		}
		(Err(cpp), Parsed::Nfa(rust)) => {
			json!({"name": case.name, "ok": false, "cpp_error": cpp, "rust": canonical_rust(&rust)})
		}
	}
}

fn sample(
	mut run: impl FnMut(Variant) -> f64,
	_offset: usize,
	options: &RunOptions,
	report: &mut Value,
) {
	let variants = [Variant::Rust, Variant::Cpp, Variant::Control];
	let variants = &variants[..if options.control { 3 } else { 2 }];
	let mut times: Vec<Vec<f64>> = (0..variants.len()).map(|_| Vec::new()).collect();
	let mut begin = Instant::now();
	for round in 0..options.max_reps.max(1) {
		for slot in 0..variants.len() {
			let index = (slot + round) % variants.len();
			times[index].push(run(variants[index]));
		}
		if begin.elapsed().as_secs_f64() >= options.budget * f64::from(variants.len() as u32) {
			break;
		}
		begin = Instant::now();
	}
	report["reps"] = json!(times[0].len());
	for (&variant, times) in variants.iter().zip(&mut times) {
		report[variant.name()] = json!(median(times));
	}
}

pub(crate) fn run(path: &Path, options: &RunOptions) -> Value {
	let text = std::fs::read_to_string(path).expect("readable regex corpus");
	let mut results = Vec::new();
	for line in text
		.lines()
		.filter(|line| !line.is_empty() && !line.starts_with('#'))
	{
		let case = Case::parse(line).expect("a valid corpus line");
		results.push(check(&case));
	}
	let ok = results.iter().all(|result| result["ok"] == true);
	let mut report = json!({"op": "regex_parse", "instance": path, "cases": results.len(), "ok": ok,
		"results": results});
	if ok && !options.check_only {
		let text = text.clone();
		sample(
			|variant| {
				text.lines()
					.filter(|line| !line.is_empty() && !line.starts_with('#'))
					.map(|line| {
						let case = Case::parse(line).expect("a valid corpus line");
						match variant {
							Variant::Rust => rust(&case.pattern, case.flags, case.max_mem).0,
							_ => cpp(&case.pattern, case.flags, case.max_mem).0,
						}
					})
					.sum()
			},
			0,
			options,
			&mut report,
		);
	}
	report
}

#[cfg(test)]
mod tests {
	use super::{Case, check};

	fn check_one(name: &str, flags: u32, max_mem: i64, pattern: &str) {
		let case = Case {
			name: name.to_owned(),
			flags,
			max_mem,
			pattern: pattern.as_bytes().to_vec(),
		};
		let result = check(&case);
		assert_eq!(result["ok"], true, "{name}: {result}");
	}

	#[test]
	fn re2_differential_fixtures() {
		const EPS: u32 = 1;
		const UTF8: u32 = 2;
		const TRIM: u32 = 4;
		const REDUCE: u32 = 8;
		for (name, pattern) in [
			("empty", ""),
			("empty_alternative", "|"),
			("empty_alternatives", "a||b"),
			("literal", "abc"),
			("escaped", r"a\.b\x41\101\n\r\t\a\f\v"),
			("hex_braces", r"\x{41}\x{ff}\x{7f}"),
			("classes", r"[a-z][^a-z][[:alpha:]][\d\D]"),
			("repetitions", "a{2,4}b{3}c{0,2}d*e+f?"),
			("nested", "((a|b)*c)+"),
			("fold", "(?i)abc[a-z]k"),
			("anchored", "^abc$"),
			("anchors", r"\Aabc\z"),
			("word_boundary", r"a\bB"),
			("any_byte", r"a\Cb"),
			("quoted", r"\Q(a|b)*\E"),
			("unicode_group", r"\p{Greek}\pL\p{Any}"),
			("perl_flags", "(?s:.)((?m)^a$)(?U)a+?"),
			("non_greedy", "a*?b+?c??d{2,3}?"),
			("dot_star", "a.*b"),
			("utf8_literals", "Āμ𝄞"),
			("named_capture", "(?P<name>a)"),
			("latin1_bytes", "\u{e9}\u{ff}\u{80}"),
			("empty_class", "[^\\x00-\\xff]"),
			("alternation_factoring", "abc|abd|aef|bcx|bcy"),
			("alternation_chars", "a|b|c"),
			("repeated_nullable", "(a*)*"),
			("nested_repeats", "(a{2}){3}(b{2,3}){2}"),
			("backslashes", r"\\\_\!\@"),
		] {
			for flags in [0, TRIM, TRIM | REDUCE, EPS | TRIM, TRIM | UTF8] {
				check_one(name, flags, 0, pattern);
			}
		}
		for (name, pattern) in [
			("bad_escape", r"\q"),
			("bad_range", "[z-a]"),
			("missing_bracket", "[abc"),
			("missing_paren", "(abc"),
			("unexpected_paren", "abc)"),
			("trailing_backslash", "abc\\"),
			("repeat_argument", "*abc"),
			("repeat_size", "a{1001}"),
			("repeat_op", "a**"),
			("bad_perl_op", "(?x:a)"),
			("bad_named_capture", "(?P<1>a)"),
			("bad_unicode_group", r"\p{Nope}"),
			("bad_utf8", "\u{fffd}"),
		] {
			for flags in [0, TRIM | REDUCE, EPS] {
				check_one(name, flags, 0, pattern);
			}
		}
	}
}
