//! Characters and character classes, and how the two syntaxes write them.

/// A character of the regex: a Unicode code point.
pub(super) type Char = u32;

const MAX_CHAR: Char = 0x10_FFFF;
const MIN_SURROGATE: Char = 0xD800;
const MAX_SURROGATE: Char = 0xDFFF;
/// The largest character of SMT-LIB 2.7 strings.
pub(super) const MAX_SMT_CHAR: Char = 0x2_FFFF;

const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";

pub(super) fn is_unicode_scalar_value(character: Char) -> bool {
	character <= MAX_CHAR && !(MIN_SURROGATE..=MAX_SURROGATE).contains(&character)
}

/// The characters from `low` to `high`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CharRange {
	pub(super) low: Char,
	pub(super) high: Char,
}

/// Sorts `ranges` and joins the ones that overlap or follow each other.
pub(super) fn normalize(ranges: &mut Vec<CharRange>) {
	// Ranges of the same start are joined, in whichever order they come.
	ranges.sort_unstable_by_key(|range| range.low);
	let mut last = 0;
	for i in 1..ranges.len() {
		if ranges[i].low <= ranges[last].high + 1 {
			ranges[last].high = ranges[last].high.max(ranges[i].high);
		} else {
			last += 1;
			ranges[last] = ranges[i];
		}
	}
	if !ranges.is_empty() {
		ranges.truncate(last + 1);
	}
}

/// Is every character of the normalized `ranges` in the normalized `superset`?
pub(super) fn is_subset(ranges: &[CharRange], superset: &[CharRange]) -> bool {
	let mut sup = 0;
	for range in ranges {
		while sup < superset.len() && superset[sup].high < range.low {
			sup += 1;
		}
		if sup == superset.len() || superset[sup].low > range.low || superset[sup].high < range.high
		{
			return false;
		}
	}
	true
}

/// Appends the uppercase hexadecimal digits of `value` without leading zeros.
fn append_hex(text: &mut String, value: Char) {
	let digits = (Char::BITS - value.leading_zeros()).div_ceil(4).max(1);
	for shift in (0..digits).rev() {
		text.push(char::from(
			HEX_DIGITS[(value >> (shift * 4)) as usize & 0xF],
		));
	}
}

/// Appends `character` as it is written inside (`in_class`) or outside of a character class.
pub(super) fn append_char(text: &mut String, character: Char, in_class: bool) {
	let escape = match character {
		0x09 => "\\t",
		0x0A => "\\n",
		0x0B => "\\v",
		0x0C => "\\f",
		0x0D => "\\r",
		_ => "",
	};
	if !escape.is_empty() {
		text.push_str(escape);
		return;
	}
	if character > 0xFF {
		text.push_str("\\x{");
		append_hex(text, character);
		text.push('}');
	} else if !(0x20..0x7F).contains(&character) {
		text.push_str("\\x");
		text.push(char::from(HEX_DIGITS[(character >> 4) as usize]));
		text.push(char::from(HEX_DIGITS[(character & 0xF) as usize]));
	} else {
		// Only what the syntax reserves is escaped: an escaped ordinary character has a meaning of its own in
		// some regex dialects ('\<' is a word boundary in GNU ones).
		let reserved: &[u8] = if in_class {
			br"\]^-["
		} else {
			br"\.[](){}*+?|^$"
		};
		let ascii = character as u8;
		if reserved.contains(&ascii) {
			text.push('\\');
		}
		text.push(char::from(ascii));
	}
}

/// Appends the character class of the normalized `ranges`; a single character is written without brackets.
pub(super) fn append_class(text: &mut String, ranges: &[CharRange]) {
	if let [range] = ranges
		&& range.low == range.high
	{
		append_char(text, range.low, false);
		return;
	}
	text.push('[');
	for range in ranges {
		append_char(text, range.low, true);
		if range.high == range.low {
			continue;
		}
		if range.high > range.low + 1 {
			text.push('-');
		}
		append_char(text, range.high, true);
	}
	text.push(']');
}

/// The number of bytes `append_class` writes.
pub(super) fn class_length(ranges: &[CharRange]) -> u64 {
	let mut text = String::new();
	append_class(&mut text, ranges);
	text.len() as u64
}

/// Appends the SMT-LIB string literal of `character`.
pub(super) fn append_smt_string(text: &mut String, character: Char) {
	text.push('"');
	if character == Char::from(b'"') {
		text.push_str("\"\"");
	} else if (0x20..=0x7E).contains(&character) && character != Char::from(b'\\') {
		text.push(char::from(character as u8));
	} else {
		text.push_str("\\u{");
		append_hex(text, character);
		text.push('}');
	}
	text.push('"');
}

#[cfg(test)]
mod tests {
	use super::{CharRange, append_class, append_smt_string};

	fn class(ranges: &[(u32, u32)]) -> String {
		let ranges: Vec<CharRange> = ranges
			.iter()
			.map(|&(low, high)| CharRange { low, high })
			.collect();
		let mut text = String::new();
		append_class(&mut text, &ranges);
		text
	}

	#[test]
	fn escapes_characters() {
		assert_eq!(class(&[(0x2E, 0x2E)]), r"\.");
		assert_eq!(class(&[(0x0A, 0x0A)]), r"\n");
		assert_eq!(class(&[(0x01, 0x01)]), r"\x01");
		assert_eq!(class(&[(0x17F, 0x17F)]), r"\x{17F}");
		assert_eq!(class(&[(0x10_FFFF, 0x10_FFFF)]), r"\x{10FFFF}");
		assert_eq!(class(&[(0x5D, 0x5E), (0x61, 0x63)]), r"[\]\^a-c]");
	}

	#[test]
	fn writes_smtlib_strings() {
		let mut text = String::new();
		for character in [0x22, 0x5C, 0x41, 0, 0x2_FFFF] {
			append_smt_string(&mut text, character);
		}
		assert_eq!(text, r#""""""\u{5C}""A""\u{0}""\u{2FFFF}""#);
	}
}
