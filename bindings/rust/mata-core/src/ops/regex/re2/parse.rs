//! RE2's parser (`re2/parse.cc`): `Regexp::Parse` and the factoring of alternations.

use super::charclass::CharClass;
use super::regexp::flags::{
	CLASS_NL, DOT_NL, FOLD_CASE, LATIN1, LITERAL, NEVER_CAPTURE, NEVER_NL, NO_PARSE_FLAGS,
	NON_GREEDY, ONE_LINE, PERL_B, PERL_CLASSES, PERL_X, UNICODE_GROUPS, WAS_DOLLAR,
};
use super::regexp::{Arena, Id, Node, Op, Walker, walk};
use super::tables::{
	CASEFOLD, Group, PERL_GROUPS, POSIX_GROUPS, UNICODE_GROUPS as UNICODE_GROUP_TABLE,
};
use super::{RUNE_MAX, Re2ErrorCode as ParseErrorCode, Rune};

const RUNE_SELF: Rune = 0x80;
const RUNE_ERROR: Rune = 0xFFFD;
const MAXIMUM_REPEAT_COUNT: i32 = 1000;

/// Why RE2 rejected a pattern: the code and the part of the pattern it blames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ParseFail {
	pub(super) code: ParseErrorCode,
	pub(super) arg: Vec<u8>,
}

type Parsed<T> = Result<T, ParseFail>;

fn fail<T>(code: ParseErrorCode, arg: &[u8]) -> Parsed<T> {
	Err(ParseFail {
		code,
		arg: arg.to_vec(),
	})
}

/// Plan 9's `chartorune` behind `fullrune`, as RE2's `StringPieceToRune` uses them: the rune at the start of
/// `text` and its length, or `None` on invalid or truncated UTF-8.
pub(super) fn decode_rune(text: &[u8]) -> Option<(Rune, usize)> {
	let &c = text.first()?;
	let c = Rune::from(c);
	if c < 0x80 {
		return Some((c, 1));
	}
	// `fullrune`: enough bytes for the length the leading byte announces.
	let needed = if c < 0xE0 {
		2
	} else if c < 0xF0 {
		3
	} else {
		4
	};
	if text.len() < needed {
		return None;
	}
	let continuation = |index: usize| {
		let byte = Rune::from(text[index]) ^ 0x80;
		(byte & 0xC0 == 0).then_some(byte)
	};
	let c1 = continuation(1)?;
	if c < 0xE0 {
		if c < 0xC0 {
			return None;
		}
		let rune = ((c << 6) | c1) & 0x7FF;
		return (rune > 0x7F).then_some((rune, 2));
	}
	let c2 = continuation(2)?;
	if c < 0xF0 {
		let rune = ((((c << 6) | c1) << 6) | c2) & 0xFFFF;
		return (rune > 0x7FF).then_some((rune, 3));
	}
	let c3 = continuation(3)?;
	if c < 0xF8 {
		let rune = ((((((c << 6) | c1) << 6) | c2) << 6) | c3) & 0x1F_FFFF;
		// Values over Runemax decode to Runeerror, which RE2 rejects as a one-byte error.
		return (rune > 0xFFFF && rune <= RUNE_MAX).then_some((rune, 4));
	}
	None
}

/// `runetochar`: appends the UTF-8 encoding of `rune` to `out`.
pub(super) fn encode_rune(rune: Rune, out: &mut Vec<u8>) {
	let c = rune.cast_unsigned();
	if c <= 0x7F {
		out.push(u8::try_from(c).expect("an ASCII rune"));
	} else if c <= 0x7FF {
		out.extend([0xC0 | (c >> 6) as u8, 0x80 | (c & 0x3F) as u8]);
	} else {
		let c = if c > RUNE_MAX as u32 {
			RUNE_ERROR as u32
		} else {
			c
		};
		if c <= 0xFFFF {
			out.extend([
				0xE0 | (c >> 12) as u8,
				0x80 | ((c >> 6) & 0x3F) as u8,
				0x80 | (c & 0x3F) as u8,
			]);
		} else {
			out.extend([
				0xF0 | (c >> 18) as u8,
				0x80 | ((c >> 12) & 0x3F) as u8,
				0x80 | ((c >> 6) & 0x3F) as u8,
				0x80 | (c & 0x3F) as u8,
			]);
		}
	}
}

/// `StringPieceToRune`: the next rune of `text[*pos..]`, advancing `pos`.
fn next_rune(text: &[u8], pos: &mut usize) -> Parsed<Rune> {
	match decode_rune(&text[*pos..]) {
		Some((rune, len)) if !(len == 1 && rune == RUNE_ERROR) => {
			*pos += len;
			Ok(rune)
		}
		_ => fail(ParseErrorCode::BadUtf8, &[]),
	}
}

fn is_valid_utf8(text: &[u8]) -> Parsed<()> {
	let mut pos = 0;
	while pos < text.len() {
		next_rune(text, &mut pos)?;
	}
	Ok(())
}

/// `LookupCaseFold`: the entry containing `r`, or else the next one above it.
fn lookup_case_fold(r: Rune) -> Option<(Rune, Rune, i32)> {
	let index = CASEFOLD.partition_point(|&(_, hi, _)| (hi.cast_signed()) < r);
	CASEFOLD
		.get(index)
		.map(|&(lo, hi, delta)| (lo.cast_signed(), hi.cast_signed(), delta))
}

const EVEN_ODD: i32 = 1;
const ODD_EVEN: i32 = -1;
const EVEN_ODD_SKIP: i32 = 1 << 30;
const ODD_EVEN_SKIP: i32 = (1 << 30) + 1;

fn apply_fold((lo, _, delta): (Rune, Rune, i32), r: Rune) -> Rune {
	let even_odd = |r: Rune| if r % 2 == 0 { r + 1 } else { r - 1 };
	let odd_even = |r: Rune| if r % 2 == 1 { r + 1 } else { r - 1 };
	match delta {
		EVEN_ODD_SKIP | ODD_EVEN_SKIP if (r - lo) % 2 != 0 => r,
		EVEN_ODD_SKIP | EVEN_ODD => even_odd(r),
		ODD_EVEN_SKIP | ODD_EVEN => odd_even(r),
		_ => r + delta,
	}
}

/// `CycleFoldRune`: the next rune in the folding orbit of `r`.
pub(super) fn cycle_fold_rune(r: Rune) -> Rune {
	match lookup_case_fold(r) {
		Some(fold) if r >= fold.0 => apply_fold(fold, r),
		_ => r,
	}
}

/// `AddFoldedRange`: adds `lo-hi` and, unless the class already had them, their fold equivalents.
fn add_folded_range(cc: &mut CharClass, mut lo: Rune, hi: Rune, depth: u32) {
	if depth > 10 || !cc.add_range(lo, hi) {
		return;
	}
	while lo <= hi {
		let Some((fold_lo, fold_hi, delta)) = lookup_case_fold(lo) else {
			break;
		};
		if lo < fold_lo {
			lo = fold_lo;
			continue;
		}
		let mut lo1 = lo;
		let mut hi1 = hi.min(fold_hi);
		match delta {
			EVEN_ODD => {
				if lo1 % 2 == 1 {
					lo1 -= 1;
				}
				if hi1 % 2 == 0 {
					hi1 += 1;
				}
			}
			ODD_EVEN => {
				if lo1 % 2 == 0 {
					lo1 -= 1;
				}
				if hi1 % 2 == 1 {
					hi1 += 1;
				}
			}
			_ => {
				lo1 += delta;
				hi1 += delta;
			}
		}
		add_folded_range(cc, lo1, hi1, depth + 1);
		lo = fold_hi + 1;
	}
}

/// `CharClassBuilder::AddRangeFlags`.
fn add_range_flags(cc: &mut CharClass, lo: Rune, hi: Rune, flags: u16) {
	let newline = Rune::from(b'\n');
	let cut_newline = flags & CLASS_NL == 0 || flags & NEVER_NL != 0;
	if cut_newline && lo <= newline && newline <= hi {
		if lo < newline {
			add_range_flags(cc, lo, newline - 1, flags);
		}
		if hi > newline {
			add_range_flags(cc, newline + 1, hi, flags);
		}
		return;
	}
	if flags & FOLD_CASE != 0 {
		add_folded_range(cc, lo, hi, 0);
	} else {
		cc.add_range(lo, hi);
	}
}

/// RE2's `UGroup`, its ranges borrowed from the tables or the fake group `Any`.
struct UGroup {
	sign: i32,
	ranges: &'static [(u32, u32)],
}

impl From<&'static Group> for UGroup {
	fn from(group: &'static Group) -> Self {
		UGroup {
			sign: group.sign,
			ranges: group.ranges,
		}
	}
}

fn lookup_group(name: &[u8], groups: &'static [Group]) -> Option<UGroup> {
	groups
		.iter()
		.find(|group| group.name.as_bytes() == name)
		.map(UGroup::from)
}

fn lookup_unicode_group(name: &[u8]) -> Option<UGroup> {
	if name == b"Any" {
		return Some(UGroup {
			sign: 1,
			ranges: &[(0, 65535), (65536, RUNE_MAX as u32)],
		});
	}
	lookup_group(name, &UNICODE_GROUP_TABLE)
}

/// `AddUGroup`.
fn add_ugroup(cc: &mut CharClass, group: &UGroup, sign: i32, flags: u16) {
	if sign == 1 {
		for &(lo, hi) in group.ranges {
			add_range_flags(cc, lo.cast_signed(), hi.cast_signed(), flags);
		}
		return;
	}
	if flags & FOLD_CASE != 0 {
		// Excluding the fold equivalents of what is missing takes the complement of the folded group.
		let mut folded = CharClass::default();
		add_ugroup(&mut folded, group, 1, flags);
		if flags & CLASS_NL == 0 || flags & NEVER_NL != 0 {
			folded.add_range(Rune::from(b'\n'), Rune::from(b'\n'));
		}
		folded.negate();
		cc.add_char_class(&folded);
		return;
	}
	let mut next = 0;
	for &(lo, hi) in group.ranges {
		let (lo, hi) = (lo.cast_signed(), hi.cast_signed());
		if next < lo {
			add_range_flags(cc, next, lo - 1, flags);
		}
		next = hi + 1;
	}
	if next <= RUNE_MAX {
		add_range_flags(cc, next, RUNE_MAX, flags);
	}
}

/// `MaybeParsePerlCCEscape`: `\d`, `\s`, `\w` and their negations.
fn maybe_parse_perl_cc_escape(text: &[u8], pos: &mut usize, flags: u16) -> Option<UGroup> {
	if flags & PERL_CLASSES == 0 || text.len() - *pos < 2 || text[*pos] != b'\\' {
		return None;
	}
	let group = lookup_group(&text[*pos..*pos + 2], &PERL_GROUPS)?;
	*pos += 2;
	Some(group)
}

/// `ParseUnicodeGroup`: `\p{Han}`, `\pL` and their negations; `Ok(false)` when there is none to parse.
fn parse_unicode_group(
	text: &[u8],
	pos: &mut usize,
	flags: u16,
	cc: &mut CharClass,
) -> Parsed<bool> {
	if flags & UNICODE_GROUPS == 0 || text.len() - *pos < 2 || text[*pos] != b'\\' {
		return Ok(false);
	}
	let mut c = Rune::from(text[*pos + 1]);
	if c != Rune::from(b'p') && c != Rune::from(b'P') {
		return Ok(false);
	}
	let mut sign = if c == Rune::from(b'P') { -1 } else { 1 };
	let seq_start = *pos;
	*pos += 2;
	// RE2 ignores a decoding error here (`!StringPieceToRune` is never true) and keeps the old character.
	if let Ok(rune) = next_rune(text, pos) {
		c = rune;
	}
	let mut name = if c == Rune::from(b'{') {
		let Some(end) = text[*pos..].iter().position(|&byte| byte == b'}') else {
			is_valid_utf8(&text[seq_start..])?;
			return fail(ParseErrorCode::BadCharRange, &text[seq_start..]);
		};
		let name = &text[*pos..*pos + end];
		*pos += end + 1;
		is_valid_utf8(name)?;
		name
	} else {
		&text[seq_start + 2..*pos]
	};
	let seq = &text[seq_start..*pos];
	if let [b'^', rest @ ..] = name {
		sign = -sign;
		name = rest;
	}
	let Some(group) = lookup_unicode_group(name) else {
		return fail(ParseErrorCode::BadCharRange, seq);
	};
	add_ugroup(cc, &group, sign, flags);
	Ok(true)
}

/// `ParseCCName`: `[:alnum:]` and the like; `Ok(false)` when there is none to parse.
fn parse_cc_name(text: &[u8], pos: &mut usize, flags: u16, cc: &mut CharClass) -> Parsed<bool> {
	let rest = &text[*pos..];
	if rest.len() < 2 || rest[0] != b'[' || rest[1] != b':' {
		return Ok(false);
	}
	let Some(colon) = rest[2..].windows(2).position(|pair| pair == b":]") else {
		return Ok(false);
	};
	let name = &rest[..colon + 4];
	let Some(group) = lookup_group(name, &POSIX_GROUPS) else {
		return fail(ParseErrorCode::BadCharRange, name);
	};
	*pos += name.len();
	add_ugroup(cc, &group, group.sign, flags);
	Ok(true)
}

fn is_hex(c: Rune) -> bool {
	u8::try_from(c).is_ok_and(|c| c.is_ascii_hexdigit())
}

fn unhex(c: Rune) -> Rune {
	(u8::try_from(c).expect("an ASCII rune") as char)
		.to_digit(16)
		.expect("a hex digit")
		.cast_signed()
}

/// `ParseEscape`: the character an escape sequence at `text[*pos]` stands for.
fn parse_escape(text: &[u8], pos: &mut usize, rune_max: Rune) -> Parsed<Rune> {
	let begin = *pos;
	if *pos + 1 == text.len() {
		return fail(ParseErrorCode::TrailingBackslash, &[]);
	}
	*pos += 1;
	let bad_escape = |pos: &usize| fail(ParseErrorCode::BadEscape, &text[begin..*pos]);
	let mut c = next_rune(text, pos)?;
	match u8::try_from(c).map(char::from) {
		Ok('1'..='7')
			if text
				.get(*pos)
				.is_none_or(|&next| !(b'0'..=b'7').contains(&next)) =>
		{
			// A single non-zero octal digit is a backreference.
			bad_escape(pos)
		}
		Ok('0'..='7') => {
			let mut code = c - Rune::from(b'0');
			for _ in 0..2 {
				match text.get(*pos) {
					Some(&digit @ b'0'..=b'7') => {
						code = code * 8 + Rune::from(digit - b'0');
						*pos += 1;
					}
					_ => break,
				}
			}
			if code > rune_max {
				return bad_escape(pos);
			}
			Ok(code)
		}
		Ok('x') => {
			if *pos == text.len() {
				return bad_escape(pos);
			}
			c = next_rune(text, pos)?;
			if c == Rune::from(b'{') {
				c = next_rune(text, pos)?;
				let mut nhex = 0;
				let mut code: Rune = 0;
				while is_hex(c) {
					nhex += 1;
					code = code * 16 + unhex(c);
					if code > rune_max || *pos == text.len() {
						return bad_escape(pos);
					}
					c = next_rune(text, pos)?;
				}
				if c != Rune::from(b'}') || nhex == 0 {
					return bad_escape(pos);
				}
				return Ok(code);
			}
			if *pos == text.len() {
				return bad_escape(pos);
			}
			let c1 = next_rune(text, pos)?;
			if !is_hex(c) || !is_hex(c1) {
				return bad_escape(pos);
			}
			Ok(unhex(c) * 16 + unhex(c1))
		}
		Ok('n') => Ok(Rune::from(b'\n')),
		Ok('r') => Ok(Rune::from(b'\r')),
		Ok('t') => Ok(Rune::from(b'\t')),
		Ok('a') => Ok(0x07),
		Ok('f') => Ok(0x0C),
		Ok('v') => Ok(0x0B),
		_ if c < RUNE_SELF
			&& !(u8::try_from(c).expect("an ASCII rune")).is_ascii_alphanumeric() =>
		{
			Ok(c)
		}
		_ => bad_escape(pos),
	}
}

/// `ParseInteger`: a decimal number without leading zeros and below 10^9.
fn parse_integer(text: &[u8], pos: &mut usize) -> Option<i32> {
	let rest = &text[*pos..];
	if !rest.first()?.is_ascii_digit() {
		return None;
	}
	if rest.len() >= 2 && rest[0] == b'0' && rest[1].is_ascii_digit() {
		return None;
	}
	let mut n: i32 = 0;
	while let Some(&digit) = text.get(*pos).filter(|digit| digit.is_ascii_digit()) {
		if n >= 100_000_000 {
			return None;
		}
		n = n * 10 + i32::from(digit - b'0');
		*pos += 1;
	}
	Some(n)
}

/// `MaybeParseRepetition`: `{n}`, `{n,}` or `{n,m}`, with -1 for no upper bound. Leaves `pos` unless it parses.
fn maybe_parse_repetition(text: &[u8], pos: &mut usize) -> Option<(i32, i32)> {
	let mut at = *pos;
	if text.get(at) != Some(&b'{') {
		return None;
	}
	at += 1;
	let lo = parse_integer(text, &mut at)?;
	let hi = match text.get(at)? {
		b',' => {
			at += 1;
			if *text.get(at)? == b'}' {
				-1
			} else {
				parse_integer(text, &mut at)?
			}
		}
		_ => lo,
	};
	if text.get(at) != Some(&b'}') {
		return None;
	}
	*pos = at + 1;
	Some((lo, hi))
}

/// Whether `name` is a valid capture name: letters, marks, digits and connector punctuation.
fn is_valid_capture_name(name: &[u8]) -> bool {
	const GROUPS: [&str; 10] = ["Lu", "Ll", "Lt", "Lm", "Lo", "Nl", "Mn", "Mc", "Nd", "Pc"];

	if name.is_empty() {
		return false;
	}
	let mut pos = 0;
	while pos < name.len() {
		let Ok(rune) = next_rune(name, &mut pos) else {
			return false;
		};
		let contained = GROUPS.iter().any(|group| {
			lookup_group(group.as_bytes(), &UNICODE_GROUP_TABLE).is_some_and(|g| {
				let index = g
					.ranges
					.partition_point(|&(_, hi)| (hi.cast_signed()) < rune);
				g.ranges
					.get(index)
					.is_some_and(|&(lo, _)| lo.cast_signed() <= rune)
			})
		});
		if !contained {
			return false;
		}
	}
	true
}

/// RE2's `RepetitionWalker`: the remaining repetition budget, 0 when nested repetitions exceed it.
struct RepetitionWalker<'a> {
	arena: &'a Arena,
}

impl Walker for RepetitionWalker<'_> {
	type Arg = i32;

	fn arena(&self) -> &Arena {
		self.arena
	}

	fn pre_visit(&mut self, re: Id, parent: &i32) -> (i32, bool) {
		let mut arg = *parent;
		let node = &self.arena[re];
		if node.op == Op::Repeat {
			let m = if node.max < 0 { node.min } else { node.max };
			if m > 0 {
				arg /= m;
			}
		}
		(arg, false)
	}

	fn post_visit(&mut self, _re: Id, _parent: &i32, pre: i32, children: Vec<i32>) -> i32 {
		children.into_iter().fold(pre, i32::min)
	}

	fn short_visit(&mut self, _re: Id, _parent: &i32) -> i32 {
		0
	}
}

/// RE2's `Regexp::ParseState`, with its linked stack as a vector whose last element is the top.
struct ParseState<'a> {
	arena: &'a mut Arena,
	flags: u16,
	whole: &'a [u8],
	stack: Vec<Id>,
	ncap: i32,
	rune_max: Rune,
}

impl ParseState<'_> {
	fn top(&self) -> Option<Id> {
		self.stack.last().copied()
	}

	/// `FinishRegexp`: turns a class builder into a class.
	fn finish(&mut self, re: Id) -> Id {
		self.arena[re].building = false;
		re
	}

	fn new_class(&mut self, flags: u16) -> Id {
		let id = self.arena.char_class(CharClass::default(), flags);
		self.arena[id].building = true;
		id
	}

	fn push_regexp(&mut self, mut re: Id) {
		self.maybe_concat_string(-1, NO_PARSE_FLAGS);
		let node = &mut self.arena[re];
		if node.op == Op::CharClass && node.building {
			let cc = node.cc.as_deref_mut().expect("a class");
			cc.remove_above(self.rune_max);
			let first = cc.ranges().first().map(|range| range.0);
			if cc.size() == 1 {
				re = self.arena.literal(first.expect("a rune"), self.flags);
			} else if cc.size() == 2 {
				let r = first.expect("a rune");
				if (Rune::from(b'A')..=Rune::from(b'Z')).contains(&r) && cc.contains(r + 32) {
					re = self.arena.literal(r + 32, self.flags | FOLD_CASE);
				}
			}
		}
		if !self.arena.op(re).is_marker() {
			self.arena[re].simple = self.arena.compute_simple(re);
		}
		self.stack.push(re);
	}

	fn push_literal(&mut self, mut r: Rune) {
		if self.flags & FOLD_CASE != 0 && cycle_fold_rune(r) != r {
			let re = self.new_class(self.flags & !FOLD_CASE);
			let cc = self.arena[re].cc.as_deref_mut().expect("a class");
			let r1 = r;
			loop {
				if self.flags & NEVER_NL == 0 || r != Rune::from(b'\n') {
					cc.add_range(r, r);
				}
				r = cycle_fold_rune(r);
				if r == r1 {
					break;
				}
			}
			return self.push_regexp(re);
		}
		if self.flags & NEVER_NL != 0 && r == Rune::from(b'\n') {
			let re = self.arena.new_node(Op::NoMatch, self.flags);
			return self.push_regexp(re);
		}
		if self.maybe_concat_string(r, self.flags) {
			return;
		}
		let re = self.arena.literal(r, self.flags);
		self.push_regexp(re);
	}

	fn push_simple_op(&mut self, op: Op) {
		let re = self.arena.new_node(op, self.flags);
		self.push_regexp(re);
	}

	fn push_dollar(&mut self) {
		if self.flags & ONE_LINE != 0 {
			let flags = self.flags;
			self.flags |= WAS_DOLLAR;
			self.push_simple_op(Op::EndText);
			self.flags = flags;
		} else {
			self.push_simple_op(Op::EndLine);
		}
	}

	fn push_dot(&mut self) {
		if self.flags & DOT_NL != 0 && self.flags & NEVER_NL == 0 {
			return self.push_simple_op(Op::AnyChar);
		}
		let re = self.new_class(self.flags & !FOLD_CASE);
		let cc = self.arena[re].cc.as_deref_mut().expect("a class");
		cc.add_range(0, Rune::from(b'\n') - 1);
		cc.add_range(Rune::from(b'\n') + 1, self.rune_max);
		self.push_regexp(re);
	}

	fn replace_top(&mut self, op: Op, flags: u16) -> Id {
		let top = self.stack.pop().expect("an operand");
		let sub = self.finish(top);
		let mut node = Node::new(op, flags);
		node.subs = vec![sub];
		let re = self.arena.push(node);
		self.arena[re].simple = self.arena.compute_simple(re);
		self.stack.push(re);
		re
	}

	fn push_repeat_op(&mut self, op: Op, opstr: &[u8], nongreedy: bool) -> Parsed<()> {
		let Some(top) = self.top().filter(|&top| !self.arena.op(top).is_marker()) else {
			return fail(ParseErrorCode::RepeatArgument, opstr);
		};
		let flags = if nongreedy {
			self.flags ^ NON_GREEDY
		} else {
			self.flags
		};
		let top_op = self.arena.op(top);
		if op == top_op && flags == self.arena[top].flags {
			return Ok(());
		}
		if matches!(top_op, Op::Star | Op::Plus | Op::Quest) && flags == self.arena[top].flags {
			self.arena[top].op = Op::Star;
			return Ok(());
		}
		self.replace_top(op, flags);
		Ok(())
	}

	fn push_repetition(&mut self, min: i32, max: i32, opstr: &[u8], nongreedy: bool) -> Parsed<()> {
		if (max != -1 && max < min) || min > MAXIMUM_REPEAT_COUNT || max > MAXIMUM_REPEAT_COUNT {
			return fail(ParseErrorCode::RepeatSize, opstr);
		}
		if self.top().is_none_or(|top| self.arena.op(top).is_marker()) {
			return fail(ParseErrorCode::RepeatArgument, opstr);
		}
		let flags = if nongreedy {
			self.flags ^ NON_GREEDY
		} else {
			self.flags
		};
		let re = self.replace_top(Op::Repeat, flags);
		self.arena[re].min = min;
		self.arena[re].max = max;
		if min >= 2 || max >= 2 {
			let mut walker = RepetitionWalker { arena: self.arena };
			if walk(&mut walker, re, MAXIMUM_REPEAT_COUNT, 1_000_000, true).0 == 0 {
				return fail(ParseErrorCode::RepeatSize, opstr);
			}
		}
		Ok(())
	}

	fn do_left_paren(&mut self, name: Option<&[u8]>) {
		let re = self.arena.new_node(Op::LeftParen, self.flags);
		self.ncap += 1;
		self.arena[re].cap = self.ncap;
		self.arena[re].name = name.map(<[u8]>::to_vec);
		self.push_regexp(re);
	}

	fn do_left_paren_no_capture(&mut self) {
		let re = self.arena.new_node(Op::LeftParen, self.flags);
		self.arena[re].cap = -1;
		self.push_regexp(re);
	}

	fn do_vertical_bar(&mut self) {
		self.maybe_concat_string(-1, NO_PARSE_FLAGS);
		self.do_concatenation();
		let len = self.stack.len();
		if len >= 2 && self.arena.op(self.stack[len - 2]) == Op::VerticalBar {
			let r1 = self.stack[len - 1];
			if len >= 3 {
				let r3 = self.stack[len - 3];
				let (op1, op3) = (self.arena.op(r1), self.arena.op(r3));
				let subsumable = |op: Op| matches!(op, Op::Literal | Op::CharClass | Op::AnyChar);
				if op3 == Op::AnyChar && subsumable(op1) {
					self.stack.pop();
					return;
				}
				if op1 == Op::AnyChar && subsumable(op3) {
					// r1 replaces r3 below the vertical bar, which stays on top.
					self.stack[len - 3] = r1;
					self.stack.pop();
					return;
				}
			}
			self.stack.swap(len - 2, len - 1);
			return;
		}
		self.push_simple_op(Op::VerticalBar);
	}

	fn do_right_paren(&mut self) -> Parsed<()> {
		self.do_alternation();
		let len = self.stack.len();
		if len < 2 || self.arena.op(self.stack[len - 2]) != Op::LeftParen {
			return fail(ParseErrorCode::UnexpectedParen, self.whole);
		}
		let r1 = self.stack.pop().expect("a regexp");
		let r2 = self.stack.pop().expect("a parenthesis");
		self.flags = self.arena[r2].flags;
		let re = if self.arena[r2].cap > 0 {
			let sub = self.finish(r1);
			let node = &mut self.arena[r2];
			node.op = Op::Capture;
			node.subs = vec![sub];
			self.arena[r2].simple = self.arena.compute_simple(r2);
			r2
		} else {
			r1
		};
		self.push_regexp(re);
		Ok(())
	}

	fn do_finish(&mut self) -> Parsed<Id> {
		self.do_alternation();
		if self.stack.len() > 1 {
			return fail(ParseErrorCode::MissingParen, self.whole);
		}
		let re = self.stack.pop().expect("a regexp");
		Ok(self.finish(re))
	}

	/// Collapses the regexps above the topmost marker into one `op` node, flattening nodes of `op`.
	fn do_collapse(&mut self, op: Op) {
		let mut bottom = self.stack.len();
		while bottom > 0 && !self.arena.op(self.stack[bottom - 1]).is_marker() {
			bottom -= 1;
		}
		if bottom + 1 == self.stack.len() {
			return;
		}
		let mut subs = Vec::new();
		for index in bottom..self.stack.len() {
			let sub = self.stack[index];
			if self.arena.op(sub) == op {
				subs.extend_from_slice(&self.arena[sub].subs);
			} else {
				subs.push(self.finish(sub));
			}
		}
		let re = self.arena.concat_or_alternate(op, subs, self.flags, true);
		self.arena[re].simple = self.arena.compute_simple(re);
		self.stack.truncate(bottom);
		self.stack.push(re);
	}

	fn do_concatenation(&mut self) {
		if self.top().is_none_or(|top| self.arena.op(top).is_marker()) {
			self.push_simple_op(Op::EmptyMatch);
		}
		self.do_collapse(Op::Concat);
	}

	fn do_alternation(&mut self) {
		self.do_vertical_bar();
		self.stack.pop();
		self.do_collapse(Op::Alternate);
	}

	/// Merges the top two literals or strings into one string; with `r >= 0`, reuses the top node for the
	/// literal `r` and returns true.
	fn maybe_concat_string(&mut self, r: Rune, flags: u16) -> bool {
		let len = self.stack.len();
		if len < 2 {
			return false;
		}
		let (re1, re2) = (self.stack[len - 1], self.stack[len - 2]);
		let is_text = |op: Op| matches!(op, Op::Literal | Op::LiteralString);
		if !is_text(self.arena.op(re1)) || !is_text(self.arena.op(re2)) {
			return false;
		}
		if (self.arena[re1].flags & FOLD_CASE) != (self.arena[re2].flags & FOLD_CASE) {
			return false;
		}
		let moved = if self.arena.op(re1) == Op::Literal {
			vec![self.arena[re1].rune]
		} else {
			std::mem::take(&mut self.arena[re1].runes)
		};
		let node2 = &mut self.arena[re2];
		if node2.op == Op::Literal {
			node2.op = Op::LiteralString;
			node2.runes = vec![node2.rune];
		}
		node2.runes.extend(moved);
		if r >= 0 {
			let node1 = &mut self.arena[re1];
			node1.op = Op::Literal;
			node1.rune = r;
			node1.flags = flags;
			return true;
		}
		self.stack.pop();
		false
	}

	fn parse_cc_character(&self, text: &[u8], pos: &mut usize, whole_class: &[u8]) -> Parsed<Rune> {
		if *pos == text.len() {
			return fail(ParseErrorCode::MissingBracket, whole_class);
		}
		if text[*pos] == b'\\' {
			return parse_escape(text, pos, self.rune_max);
		}
		next_rune(text, pos)
	}

	fn parse_cc_range(
		&self,
		text: &[u8],
		pos: &mut usize,
		whole_class: &[u8],
	) -> Parsed<(Rune, Rune)> {
		let start = *pos;
		let lo = self.parse_cc_character(text, pos, whole_class)?;
		if text.len() - *pos >= 2 && text[*pos] == b'-' && text[*pos + 1] != b']' {
			*pos += 1;
			let hi = self.parse_cc_character(text, pos, whole_class)?;
			if hi < lo {
				return fail(ParseErrorCode::BadCharRange, &text[start..*pos]);
			}
			return Ok((lo, hi));
		}
		Ok((lo, lo))
	}

	fn parse_char_class(&mut self, text: &[u8], pos: &mut usize) -> Parsed<Id> {
		let whole_class = &text[*pos..];
		*pos += 1;
		let re = self.new_class(self.flags & !FOLD_CASE);
		let mut cc = CharClass::default();
		let mut negated = false;
		if text.get(*pos) == Some(&b'^') {
			*pos += 1;
			negated = true;
			if self.flags & CLASS_NL == 0 || self.flags & NEVER_NL != 0 {
				cc.add_range(Rune::from(b'\n'), Rune::from(b'\n'));
			}
		}
		let mut first = true;
		while *pos < text.len() && (text[*pos] != b']' || first) {
			if text[*pos] == b'-'
				&& !first
				&& self.flags & PERL_X == 0
				&& (text.len() - *pos == 1 || text[*pos + 1] != b']')
			{
				let mut after = *pos + 1;
				next_rune(text, &mut after)?;
				return fail(ParseErrorCode::BadCharRange, &text[*pos..after]);
			}
			first = false;
			if text.len() - *pos > 2
				&& text[*pos] == b'['
				&& text[*pos + 1] == b':'
				&& parse_cc_name(text, pos, self.flags, &mut cc)?
			{
				continue;
			}
			if text.len() - *pos > 2
				&& text[*pos] == b'\\'
				&& matches!(text[*pos + 1], b'p' | b'P')
				&& parse_unicode_group(text, pos, self.flags, &mut cc)?
			{
				continue;
			}
			if let Some(group) = maybe_parse_perl_cc_escape(text, pos, self.flags) {
				add_ugroup(&mut cc, &group, group.sign, self.flags);
				continue;
			}
			let (lo, hi) = self.parse_cc_range(text, pos, whole_class)?;
			add_range_flags(&mut cc, lo, hi, self.flags | CLASS_NL);
		}
		if *pos == text.len() {
			return fail(ParseErrorCode::MissingBracket, whole_class);
		}
		*pos += 1;
		if negated {
			cc.negate();
		}
		self.arena[re].cc = Some(Box::new(cc));
		Ok(re)
	}

	fn parse_perl_flags(&mut self, text: &[u8], pos: &mut usize) -> Parsed<()> {
		let s = *pos;
		let mut t = s + 2;
		let rest = &text[t..];
		if rest.len() > 2 && rest[0] == b'P' && rest[1] == b'<' {
			let Some(end) = rest[2..]
				.iter()
				.position(|&byte| byte == b'>')
				.map(|end| end + 2)
			else {
				is_valid_utf8(&text[s..])?;
				return fail(ParseErrorCode::BadNamedCapture, &text[s..]);
			};
			let capture = &text[s..=(t + end)];
			let name = &rest[2..end];
			is_valid_utf8(name)?;
			if !is_valid_capture_name(name) {
				return fail(ParseErrorCode::BadNamedCapture, capture);
			}
			self.do_left_paren(Some(name));
			*pos = t + end + 1;
			return Ok(());
		}
		let mut negated = false;
		let mut saw_flags = false;
		let mut flags = self.flags;
		loop {
			if t == text.len() {
				return fail(ParseErrorCode::BadPerlOp, &text[s..t]);
			}
			let c = next_rune(text, &mut t)?;
			match u8::try_from(c).map(char::from) {
				Ok('i') => {
					saw_flags = true;
					flags = if negated {
						flags & !FOLD_CASE
					} else {
						flags | FOLD_CASE
					};
				}
				Ok('m') => {
					saw_flags = true;
					flags = if negated {
						flags | ONE_LINE
					} else {
						flags & !ONE_LINE
					};
				}
				Ok('s') => {
					saw_flags = true;
					flags = if negated {
						flags & !DOT_NL
					} else {
						flags | DOT_NL
					};
				}
				Ok('U') => {
					saw_flags = true;
					flags = if negated {
						flags & !NON_GREEDY
					} else {
						flags | NON_GREEDY
					};
				}
				Ok('-') if !negated => {
					negated = true;
					saw_flags = false;
				}
				Ok(':') => {
					self.do_left_paren_no_capture();
					break;
				}
				Ok(')') => break,
				_ => return fail(ParseErrorCode::BadPerlOp, &text[s..t]),
			}
		}
		if negated && !saw_flags {
			return fail(ParseErrorCode::BadPerlOp, &text[s..t]);
		}
		self.flags = flags;
		*pos = t;
		Ok(())
	}
}

/// `Regexp::Parse`: the tree of `pattern` under `global_flags`.
pub(super) fn parse(arena: &mut Arena, pattern: &[u8], global_flags: u16) -> Parsed<Id> {
	let converted;
	let text: &[u8] = if global_flags & LATIN1 != 0 {
		let mut utf8 = Vec::with_capacity(pattern.len() * 2);
		for &byte in pattern {
			encode_rune(Rune::from(byte), &mut utf8);
		}
		converted = utf8;
		&converted
	} else {
		pattern
	};
	let mut ps = ParseState {
		arena,
		flags: global_flags,
		whole: pattern,
		stack: Vec::new(),
		ncap: 0,
		rune_max: if global_flags & LATIN1 != 0 {
			0xFF
		} else {
			RUNE_MAX
		},
	};
	let mut t = 0;
	if global_flags & LITERAL != 0 {
		while t < text.len() {
			let r = next_rune(text, &mut t)?;
			ps.push_literal(r);
		}
		return ps.do_finish();
	}
	parse_tokens(&mut ps, text)
}

/// Parses the tokens of `text` into `ps`.
fn parse_tokens(ps: &mut ParseState<'_>, text: &[u8]) -> Parsed<Id> {
	let mut last_unary: Option<usize> = None;
	let mut t = 0;
	while t < text.len() {
		let mut is_unary = None;
		match text[t] {
			b'(' => {
				if ps.flags & PERL_X != 0 && text.get(t + 1) == Some(&b'?') {
					ps.parse_perl_flags(text, &mut t)?;
				} else {
					if ps.flags & NEVER_CAPTURE != 0 {
						ps.do_left_paren_no_capture();
					} else {
						ps.do_left_paren(None);
					}
					t += 1;
				}
			}
			b'|' => {
				ps.do_vertical_bar();
				t += 1;
			}
			b')' => {
				ps.do_right_paren()?;
				t += 1;
			}
			b'^' => {
				ps.push_simple_op(if ps.flags & ONE_LINE != 0 {
					Op::BeginText
				} else {
					Op::BeginLine
				});
				t += 1;
			}
			b'$' => {
				ps.push_dollar();
				t += 1;
			}
			b'.' => {
				ps.push_dot();
				t += 1;
			}
			b'[' => {
				let re = ps.parse_char_class(text, &mut t)?;
				ps.push_regexp(re);
			}
			op @ (b'*' | b'+' | b'?') => {
				let op = match op {
					b'*' => Op::Star,
					b'+' => Op::Plus,
					_ => Op::Quest,
				};
				let start = t;
				let mut nongreedy = false;
				t += 1;
				if ps.flags & PERL_X != 0 {
					if text.get(t) == Some(&b'?') {
						nongreedy = true;
						t += 1;
					}
					if let Some(last) = last_unary {
						return fail(ParseErrorCode::RepeatOp, &text[last..t]);
					}
				}
				ps.push_repeat_op(op, &text[start..t], nongreedy)?;
				is_unary = Some(start);
			}
			b'{' => {
				let start = t;
				let Some((lo, hi)) = maybe_parse_repetition(text, &mut t) else {
					ps.push_literal(Rune::from(b'{'));
					t += 1;
					last_unary = is_unary;
					continue;
				};
				let mut nongreedy = false;
				if ps.flags & PERL_X != 0 {
					if text.get(t) == Some(&b'?') {
						nongreedy = true;
						t += 1;
					}
					if let Some(last) = last_unary {
						return fail(ParseErrorCode::RepeatOp, &text[last..t]);
					}
				}
				ps.push_repetition(lo, hi, &text[start..t], nongreedy)?;
				is_unary = Some(start);
			}
			b'\\' => parse_backslash(&mut *ps, text, &mut t)?,
			_ => {
				let r = next_rune(text, &mut t)?;
				ps.push_literal(r);
			}
		}
		last_unary = is_unary;
	}
	ps.do_finish()
}

/// The `\` case of the main parse loop.
fn parse_backslash(ps: &mut ParseState<'_>, text: &[u8], t: &mut usize) -> Parsed<()> {
	let next = text.get(*t + 1).copied();
	if ps.flags & PERL_B != 0 && matches!(next, Some(b'b' | b'B')) {
		ps.push_simple_op(if next == Some(b'b') {
			Op::WordBoundary
		} else {
			Op::NoWordBoundary
		});
		*t += 2;
		return Ok(());
	}
	if ps.flags & PERL_X != 0 && next.is_some() {
		match next {
			Some(b'A') => {
				ps.push_simple_op(Op::BeginText);
				*t += 2;
				return Ok(());
			}
			Some(b'z') => {
				ps.push_simple_op(Op::EndText);
				*t += 2;
				return Ok(());
			}
			Some(b'C') => {
				ps.push_simple_op(Op::AnyByte);
				*t += 2;
				return Ok(());
			}
			Some(b'Q') => {
				*t += 2;
				while *t < text.len() {
					if text.len() - *t >= 2 && text[*t] == b'\\' && text[*t + 1] == b'E' {
						*t += 2;
						break;
					}
					let r = next_rune(text, t)?;
					ps.push_literal(r);
				}
				return Ok(());
			}
			_ => {}
		}
	}
	if matches!(next, Some(b'p' | b'P')) {
		let re = ps.new_class(ps.flags & !FOLD_CASE);
		let mut cc = CharClass::default();
		if parse_unicode_group(text, t, ps.flags, &mut cc)? {
			ps.arena[re].cc = Some(Box::new(cc));
			ps.push_regexp(re);
			return Ok(());
		}
	}
	if let Some(group) = maybe_parse_perl_cc_escape(text, t, ps.flags) {
		let re = ps.new_class(ps.flags & !FOLD_CASE);
		let mut cc = CharClass::default();
		add_ugroup(&mut cc, &group, group.sign, ps.flags);
		ps.arena[re].cc = Some(Box::new(cc));
		ps.push_regexp(re);
		return Ok(());
	}
	let r = parse_escape(text, t, ps.rune_max)?;
	ps.push_literal(r);
	Ok(())
}

// Factoring alternations (`Regexp::FactorAlternation` and its helpers).

/// `Regexp::LeadingRegexp`.
fn leading_regexp(arena: &Arena, re: Id) -> Option<Id> {
	let node = &arena[re];
	match node.op {
		Op::EmptyMatch => None,
		Op::Concat if node.subs.len() >= 2 => {
			(arena.op(node.subs[0]) != Op::EmptyMatch).then_some(node.subs[0])
		}
		_ => Some(re),
	}
}

/// `Regexp::RemoveLeadingRegexp`.
fn remove_leading_regexp(arena: &mut Arena, re: Id) -> Id {
	let node = &arena[re];
	match node.op {
		Op::EmptyMatch => re,
		Op::Concat if node.subs.len() >= 2 => {
			if arena.op(node.subs[0]) == Op::EmptyMatch {
				return re;
			}
			if node.subs.len() == 2 {
				return node.subs[1];
			}
			arena[re].subs.remove(0);
			re
		}
		_ => {
			let flags = node.flags;
			arena.new_node(Op::EmptyMatch, flags)
		}
	}
}

/// `Regexp::LeadingString`: the runes `re` starts with and whether they fold case.
fn leading_string(arena: &Arena, mut re: Id) -> (Vec<super::Rune>, u16) {
	while arena.op(re) == Op::Concat && arena.nsub(re) > 0 {
		re = arena.sub(re, 0);
	}
	let node = &arena[re];
	let flags = node.flags & FOLD_CASE;
	match node.op {
		Op::Literal => (vec![node.rune], flags),
		Op::LiteralString => (node.runes.clone(), flags),
		_ => (Vec::new(), flags),
	}
}

/// `Regexp::RemoveLeadingString`: removes `n` leading runes from `re` in place.
fn remove_leading_string(arena: &mut Arena, mut re: Id, n: usize) {
	let mut stack = Vec::with_capacity(4);
	while arena.op(re) == Op::Concat {
		if stack.len() < 4 {
			stack.push(re);
		}
		re = arena.sub(re, 0);
	}
	let node = &mut arena[re];
	match node.op {
		Op::Literal => {
			node.rune = 0;
			node.op = Op::EmptyMatch;
		}
		Op::LiteralString => {
			if n >= node.runes.len() {
				node.runes = Vec::new();
				node.op = Op::EmptyMatch;
			} else if n == node.runes.len() - 1 {
				node.rune = *node.runes.last().expect("a rune");
				node.runes = Vec::new();
				node.op = Op::Literal;
			} else {
				node.runes.drain(..n);
			}
		}
		_ => {}
	}
	while let Some(re) = stack.pop() {
		if arena.op(arena.sub(re, 0)) != Op::EmptyMatch {
			continue;
		}
		match arena.nsub(re) {
			0 | 1 => {
				let node = &mut arena[re];
				node.subs = Vec::new();
				node.op = Op::EmptyMatch;
			}
			2 => {
				let old = arena.sub(re, 1);
				arena[re] = arena[old].clone();
			}
			_ => {
				arena[re].subs.remove(0);
			}
		}
	}
}

struct Splice {
	prefix: Id,
	/// The first subexpression to replace, as an index into the shared array.
	start: usize,
	nsub: usize,
	nsuffix: usize,
}

struct Frame {
	start: usize,
	nsub: usize,
	round: u32,
	splices: Vec<Splice>,
	splice_index: usize,
}

/// `Regexp::FactorAlternation`: factors common prefixes out of `subs` in place and returns their new number.
pub(super) fn factor_alternation(arena: &mut Arena, subs: &mut [Id], flags: u16) -> usize {
	let mut stack = vec![Frame {
		start: 0,
		nsub: subs.len(),
		round: 0,
		splices: Vec::new(),
		splice_index: 0,
	}];
	loop {
		let frame = stack.last_mut().expect("a frame");
		if frame.splices.is_empty() {
			frame.round += 1;
		} else if frame.splice_index < frame.splices.len() {
			let splice = &frame.splices[frame.splice_index];
			let (start, nsub) = (splice.start, splice.nsub);
			stack.push(Frame {
				start,
				nsub,
				round: 0,
				splices: Vec::new(),
				splice_index: 0,
			});
			continue;
		} else {
			// Apply the splices.
			let base = frame.start;
			let mut out = 0;
			let mut i = 0;
			let mut splices = frame.splices.iter().peekable();
			while i < frame.nsub {
				let splice = splices.next().expect("a splice");
				while base + i < splice.start {
					subs[base + out] = subs[base + i];
					out += 1;
					i += 1;
				}
				subs[base + out] = match frame.round {
					1 | 2 => {
						let suffixes = subs[splice.start..splice.start + splice.nsuffix].to_vec();
						let suffix = arena.alternate_no_factor(suffixes, flags);
						arena.concat(vec![splice.prefix, suffix], flags)
					}
					_ => splice.prefix,
				};
				out += 1;
				i += splice.nsub;
				if splices.peek().is_none() {
					while i < frame.nsub {
						subs[base + out] = subs[base + i];
						out += 1;
						i += 1;
					}
				}
			}
			frame.splices.clear();
			frame.nsub = out;
			frame.round += 1;
		}
		let range = frame.start..frame.start + frame.nsub;
		match frame.round {
			1 => round1(arena, subs, range, &mut frame.splices),
			2 => round2(arena, subs, range, &mut frame.splices),
			3 => round3(arena, subs, range, flags, &mut frame.splices),
			_ => {
				let nsub = frame.nsub;
				if stack.len() == 1 {
					return nsub;
				}
				let nsuffix = nsub;
				stack.pop();
				let parent = stack.last_mut().expect("a frame");
				parent.splices[parent.splice_index].nsuffix = nsuffix;
				parent.splice_index += 1;
				continue;
			}
		}
		frame.splice_index = if frame.splices.is_empty() || frame.round == 3 {
			frame.splices.len()
		} else {
			0
		};
	}
}

/// Round 1: factors out common literal prefixes.
fn round1(
	arena: &mut Arena,
	subs: &mut [Id],
	range: std::ops::Range<usize>,
	splices: &mut Vec<Splice>,
) {
	let mut start = range.start;
	let mut runes: Vec<super::Rune> = Vec::new();
	let mut nrune = 0;
	let mut rune_flags = NO_PARSE_FLAGS;
	for i in range.start..=range.end {
		let mut next = None;
		if i < range.end {
			let (runes_i, flags_i) = leading_string(arena, subs[i]);
			if flags_i == rune_flags {
				let same = runes[..nrune]
					.iter()
					.zip(&runes_i)
					.take_while(|(a, b)| a == b)
					.count();
				if same > 0 {
					nrune = same;
					continue;
				}
			}
			next = Some((runes_i, flags_i));
		}
		if i > start + 1 {
			let prefix = arena.literal_string(&runes[..nrune], rune_flags);
			for &sub in &subs[start..i] {
				remove_leading_string(arena, sub, nrune);
			}
			splices.push(Splice {
				prefix,
				start,
				nsub: i - start,
				nsuffix: 0,
			});
		}
		if let Some((runes_i, flags_i)) = next {
			start = i;
			nrune = runes_i.len();
			runes = runes_i;
			rune_flags = flags_i;
		}
	}
}

/// Round 2: factors out common simple leading regexps.
fn round2(
	arena: &mut Arena,
	subs: &mut [Id],
	range: std::ops::Range<usize>,
	splices: &mut Vec<Splice>,
) {
	let mut start = range.start;
	let mut first: Option<Id> = None;
	for i in range.start..=range.end {
		let mut first_i = None;
		if i < range.end {
			first_i = leading_regexp(arena, subs[i]);
			if let (Some(first), Some(first_i)) = (first, first_i)
				&& factorable(arena, first)
				&& arena.equal(first, first_i)
			{
				continue;
			}
		}
		if i > start + 1 {
			let prefix = first.expect("a leading regexp");
			for sub in subs.iter_mut().take(i).skip(start) {
				*sub = remove_leading_regexp(arena, *sub);
			}
			splices.push(Splice {
				prefix,
				start,
				nsub: i - start,
				nsuffix: 0,
			});
		}
		if i < range.end {
			start = i;
			first = first_i;
		}
	}
}

/// Whether round 2 may factor out the leading regexp `first`.
fn factorable(arena: &Arena, first: Id) -> bool {
	let node = &arena[first];
	match node.op {
		Op::BeginLine
		| Op::EndLine
		| Op::WordBoundary
		| Op::NoWordBoundary
		| Op::BeginText
		| Op::EndText
		| Op::CharClass
		| Op::AnyChar
		| Op::AnyByte => true,
		Op::Repeat => {
			node.min == node.max
				&& matches!(
					arena.op(node.subs[0]),
					Op::Literal | Op::CharClass | Op::AnyChar | Op::AnyByte
				)
		}
		_ => false,
	}
}

/// Round 3: merges runs of literals and character classes.
fn round3(
	arena: &mut Arena,
	subs: &mut [Id],
	range: std::ops::Range<usize>,
	flags: u16,
	splices: &mut Vec<Splice>,
) {
	let is_char = |op: Op| matches!(op, Op::Literal | Op::CharClass);
	let mut start = range.start;
	let mut first: Option<Id> = None;
	for i in range.start..=range.end {
		let mut first_i = None;
		if i < range.end {
			first_i = Some(subs[i]);
			if first.is_some_and(|first| is_char(arena.op(first))) && is_char(arena.op(subs[i])) {
				continue;
			}
		}
		if i > start + 1 {
			let mut cc = CharClass::default();
			for &re in &subs[start..i] {
				let node = &arena[re];
				if node.op == Op::CharClass {
					for &(lo, hi) in node.cc().ranges() {
						cc.add_range(lo, hi);
					}
				} else {
					add_range_flags(&mut cc, node.rune, node.rune, node.flags);
				}
			}
			let prefix = arena.char_class(cc, flags);
			splices.push(Splice {
				prefix,
				start,
				nsub: i - start,
				nsuffix: 0,
			});
		}
		if i < range.end {
			start = i;
			first = first_i;
		}
	}
}
