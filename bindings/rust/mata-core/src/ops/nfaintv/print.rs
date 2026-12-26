//! Regular-expression output with character classes mapped back to intervals.

use crate::nfaintv::{AlphabetPartition, Interval, NfaIntv};
use crate::ops::regex::{RegexError, RegexPrintMode};
use crate::{EPSILON, Nfa, Symbol, SymbolPost};

const MAX_CHAR: Symbol = 0x0010_ffff;
const MIN_SURROGATE: Symbol = 0xd800;
const MAX_SURROGATE: Symbol = 0xdfff;
const SURROGATES: Symbol = MAX_SURROGATE - MIN_SURROGATE + 1;
const FIRST_PLACEHOLDER: Symbol = 0x100;
const NUM_OF_PLACEHOLDERS: usize = (MAX_CHAR + 1 - FIRST_PLACEHOLDER - SURROGATES) as usize;

fn placeholder(number: Symbol) -> Symbol {
	let character = FIRST_PLACEHOLDER + number;
	if character < MIN_SURROGATE {
		character
	} else {
		character + SURROGATES
	}
}

fn number_of_placeholder(character: Symbol) -> Symbol {
	(if character > MAX_SURROGATE {
		character - SURROGATES
	} else {
		character
	}) - FIRST_PLACEHOLDER
}

fn check_unicode(range: Interval) -> Result<(), RegexError> {
	if range.lo <= MAX_SURROGATE && range.hi >= MIN_SURROGATE {
		return Err(RegexError::NotUnicodeScalarValue(
			range.lo.max(MIN_SURROGATE),
		));
	}
	if range.hi > MAX_CHAR {
		return Err(RegexError::NotUnicodeScalarValue(
			range.lo.max(MAX_CHAR + 1),
		));
	}
	Ok(())
}

fn append_char(out: &mut String, character: Symbol, in_class: bool) {
	const HEX: &[u8; 16] = b"0123456789ABCDEF";
	match character {
		0x09 => out.push_str("\\t"),
		0x0a => out.push_str("\\n"),
		0x0b => out.push_str("\\v"),
		0x0c => out.push_str("\\f"),
		0x0d => out.push_str("\\r"),
		_ if character > 0xff => {
			out.push_str("\\x{");
			let mut leading = true;
			for shift in (0..=20).rev().step_by(4) {
				let digit = ((character >> shift) & 0xf) as usize;
				leading &= digit == 0;
				if !leading {
					out.push(char::from(HEX[digit]));
				}
			}
			out.push('}');
		}
		_ if !(0x20..0x7f).contains(&character) => {
			out.push_str("\\x");
			out.push(char::from(HEX[(character >> 4) as usize]));
			out.push(char::from(HEX[(character & 0xf) as usize]));
		}
		_ => {
			let ascii = char::from(character as u8);
			let reserved = if in_class {
				"\\]^-["
			} else {
				"\\.[](){}*+?|^$"
			};
			if reserved.contains(ascii) {
				out.push('\\');
			}
			out.push(ascii);
		}
	}
}

fn append_class(out: &mut String, ranges: &[Interval]) -> Result<(), RegexError> {
	for &range in ranges {
		check_unicode(range)?;
	}
	if let [range] = ranges
		&& range.lo == range.hi
	{
		append_char(out, range.lo, false);
		return Ok(());
	}
	out.push('[');
	for &range in ranges {
		append_char(out, range.lo, true);
		if range.hi == range.lo {
			continue;
		}
		if range.hi > range.lo + 1 {
			out.push('-');
		}
		append_char(out, range.hi, true);
	}
	out.push(']');
	Ok(())
}

fn replace_placeholders(regex: &str, partition: &AlphabetPartition) -> Result<String, RegexError> {
	let mut result = String::with_capacity(regex.len());
	let mut pos = 0;
	let read_interval = |pos: &mut usize| {
		assert!(
			regex[*pos..].starts_with("\\x{"),
			"regex writer placeholder"
		);
		*pos += 3;
		let mut character = 0;
		while regex.as_bytes()[*pos] != b'}' {
			let digit = regex.as_bytes()[*pos];
			character = character * 16
				+ if digit <= b'9' {
					Symbol::from(digit - b'0')
				} else {
					Symbol::from(digit - b'A' + 10)
				};
			*pos += 1;
		}
		*pos += 1;
		partition.interval(number_of_placeholder(character))
	};
	let mut ranges: Vec<Interval> = Vec::new();
	while pos < regex.len() {
		if regex.as_bytes()[pos] == b'\\' {
			let interval = read_interval(&mut pos);
			append_class(&mut result, &[interval])?;
		} else if regex.as_bytes()[pos] == b'[' {
			pos += 1;
			ranges.clear();
			while regex.as_bytes()[pos] != b']' {
				let mut range = read_interval(&mut pos);
				if regex.as_bytes()[pos] == b'-' {
					pos += 1;
					range.hi = read_interval(&mut pos).hi;
				}
				if let Some(last) = ranges.last_mut()
					&& u64::from(last.hi) + 1 == u64::from(range.lo)
				{
					last.hi = range.hi;
				} else {
					ranges.push(range);
				}
			}
			pos += 1;
			append_class(&mut result, &ranges)?;
		} else {
			result.push(char::from(regex.as_bytes()[pos]));
			pos += 1;
		}
	}
	Ok(result)
}

/// Prints the language as a regular expression whose character classes contain intervals.
///
/// # Errors
/// When an interval contains a non-Unicode scalar, there are too many distinct intervals, or the explicit regex
/// writer exhausts one of its budgets.
///
/// # Panics
/// If the explicit regex writer emits syntax other than its documented placeholder escapes; valid inputs cannot
/// trigger this internal invariant violation.
pub fn print_to_regex(aut: &NfaIntv, mode: RegexPrintMode) -> Result<String, RegexError> {
	if aut.is_lang_empty() {
		return Nfa::new().print_to_regex(mode);
	}
	let partition = AlphabetPartition::new(&[aut], &[]);
	if partition.size() - 1 > NUM_OF_PLACEHOLDERS {
		return Err(RegexError::TooLarge);
	}
	let mut placeholders = Nfa::with_states(aut.num_states());
	for (source, post) in aut.delta.posts().iter().enumerate() {
		let output = placeholders
			.delta
			.mutable_state_post(source as crate::State);
		for entry in post {
			let (first, last) = partition.numbers(entry.interval);
			for number in first..=last {
				output.push(SymbolPost {
					symbol: if number == EPSILON {
						EPSILON
					} else {
						placeholder(number)
					},
					targets: entry.targets.clone(),
				});
			}
		}
	}
	placeholders.initial = aut.initial.iter().collect();
	placeholders.final_ = aut.final_.iter().collect();
	let regex = placeholders.print_to_regex(mode)?;
	replace_placeholders(&regex, &partition)
}

impl NfaIntv {
	/// Prints the language as a regular expression with interval character classes.
	///
	/// # Errors
	/// As [`print_to_regex`].
	///
	/// # Panics
	/// As [`print_to_regex`].
	pub fn print_to_regex(&self, mode: RegexPrintMode) -> Result<String, RegexError> {
		print_to_regex(self, mode)
	}
}
