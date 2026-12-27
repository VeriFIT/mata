//! The explicit `@TA-explicit` reader and the shared ranked transition syntax.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use crate::State;
pub use crate::ops::nft_alphabet::Alphabet;
use crate::ops::nft_alphabet::OnTheFlyAlphabet;
use crate::ta::{Error, TYPE_TA, TYPE_TT, Ta, Transition};

/// The map from explicit state names to state IDs.
pub type NameStateMap = HashMap<String, State>;

#[derive(Debug)]
struct Token<'a> {
	text: Cow<'a, str>,
	quoted: bool,
}

/// One section of a `.mata` input, before constructing ranked states or symbols.
#[derive(Debug)]
pub struct ParsedSection<'a> {
	/// The declared type, without the `@` prefix.
	pub kind: &'a str,
	keys: BTreeMap<&'a str, Vec<Cow<'a, str>>>,
	body: Vec<Vec<Token<'a>>>,
}

/// Reads the section headers, directives, and tokenized body lines, without allocating state IDs.
///
/// # Errors
///
/// If a section header or quoted token is malformed.
pub fn parse_sections(input: &str) -> Result<Vec<ParsedSection<'_>>, Error> {
	let mut sections: Vec<ParsedSection<'_>> = Vec::new();
	let mut tokens = Vec::new();
	for line in input.split('\n').map(str::trim_ascii_start) {
		if line.is_empty() || line.starts_with('#') {
			continue;
		}
		if let Some(header) = line.strip_prefix('@') {
			let stop = header
				.find(|ch: char| {
					matches!(
						ch,
						'"' | '(' | ')' | '#' | '%' | '@' | '\\' | ' ' | '\t' | '\r'
					)
				})
				.unwrap_or(header.len());
			if stop == 0 {
				return Err(expected_type(line));
			}
			let trailing = &header[stop..];
			if !trailing.trim_ascii_start().is_empty()
				&& !trailing.trim_ascii_start().starts_with('#')
			{
				return Err(Error::Parse(format!(
					"invalid trailing characters \"{trailing}\" on the line \"{line}\""
				)));
			}
			sections.push(ParsedSection {
				kind: &header[..stop],
				keys: BTreeMap::new(),
				body: Vec::new(),
			});
			tokens.clear();
			continue;
		}
		let section = sections.last_mut().ok_or_else(|| expected_type(line))?;
		if section.kind == "Regex" {
			continue;
		}
		let continued = line.ends_with('\\');
		let body_line = line.strip_suffix('\\').unwrap_or(line);
		let before = tokens.len();
		tokenize(body_line, &mut tokens)?;
		if continued || tokens.len() == before {
			continue;
		}
		let key = match &tokens[0] {
			Token {
				text: Cow::Borrowed(value),
				quoted: false,
			} => value.strip_prefix('%'),
			_ => None,
		};
		if let Some(key) = key {
			if key.is_empty() {
				return Err(Error::Parse(format!("%KEY name missing: {line}")));
			}
			section
				.keys
				.entry(key)
				.or_default()
				.extend(tokens.drain(..).skip(1).map(|token| token.text));
		} else {
			section.body.push(std::mem::take(&mut tokens));
		}
	}
	Ok(sections)
}

/// Reads exactly one explicit ranked tree automaton from text.
///
/// # Errors
///
/// On malformed syntax, an invalid name or state, or an inconsistent symbol rank.
pub fn parse_from_mata(
	input: &str,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<Ta, Error> {
	construct(&parse_single(input, Format::Ta)?, alphabet, state_map)
}

/// Reads exactly one explicit ranked tree automaton from a reader.
///
/// # Errors
///
/// If reading or parsing fails.
pub fn parse_reader(
	mut input: impl Read,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<Ta, Error> {
	let mut text = String::new();
	input
		.read_to_string(&mut text)
		.map_err(|error| Error::Parse(error.to_string()))?;
	parse_from_mata(&text, alphabet, state_map)
}

/// Reads exactly one explicit ranked tree automaton from a file.
///
/// # Errors
///
/// If opening, reading, or parsing the file fails.
pub fn parse_path(
	input: impl AsRef<Path>,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<Ta, Error> {
	let input = input.as_ref();
	let file = std::fs::File::open(input)
		.map_err(|_| Error::Parse(format!("cannot open TA input file: {}", input.display())))?;
	parse_reader(file, alphabet, state_map)
}

/// Constructs a tree automaton from one parsed section. Final names are bound first, then each rule's
/// children and target, with the smallest available IDs. Prebound names retain their IDs.
/// Without a symbol alphabet names are assigned on the fly, including decimal-looking names.
///
/// # Errors
///
/// On an unsupported section or directive, an invalid rule, or a symbol rank conflict.
pub fn construct(
	section: &ParsedSection<'_>,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<Ta, Error> {
	let format = Format::Ta;
	section.validate(format)?;
	let mut local_alphabet = Alphabet::OnTheFly(OnTheFlyAlphabet::default());
	let alphabet = alphabet.unwrap_or(&mut local_alphabet);
	let mut local_states = NameStateMap::new();
	let mut states = Names::new(state_map.unwrap_or(&mut local_states));
	let mut aut = Ta::default();
	for name in section.values("Final") {
		let state = states.get(name, |id| aut.add_state_with_id(id))?;
		aut.final_.insert(state);
	}
	for rule in section.rules(format) {
		let rule = rule?;
		let children = rule
			.children
			.into_iter()
			.map(|name| states.get(name, |id| aut.add_state_with_id(id)))
			.collect::<Result<_, _>>()?;
		let symbol = translate(alphabet, rule.input)?;
		let target = states.get(rule.target, |id| aut.add_state_with_id(id))?;
		aut.add_transition(Transition::new(symbol, children, target))?;
	}
	Ok(aut)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
	Ta,
	Tt,
}

impl Format {
	fn kind(self) -> &'static str {
		match self {
			Self::Ta => TYPE_TA,
			Self::Tt => TYPE_TT,
		}
	}
	fn short(self) -> &'static str {
		match self {
			Self::Ta => "TA",
			Self::Tt => "TT",
		}
	}
	fn error(self, line: usize, reason: &str) -> Error {
		Error::Parse(format!("{} transition {line}: {reason}", self.short()))
	}
}

pub(super) fn parse_single(input: &str, format: Format) -> Result<ParsedSection<'_>, Error> {
	let mut sections = parse_sections(input)?;
	if sections.len() != 1 {
		return Err(Error::Parse(format!(
			"{} parser expects exactly one @{} section",
			format.short(),
			format.kind()
		)));
	}
	Ok(sections.remove(0))
}

impl<'a> ParsedSection<'a> {
	pub(super) fn validate(&self, format: Format) -> Result<(), Error> {
		if self.kind != format.kind() {
			return Err(Error::Parse(format!(
				"{} parser expects @{}, got @{}",
				format.short(),
				format.kind(),
				self.kind
			)));
		}
		for (&key, values) in &self.keys {
			if key != "Final"
				&& key != "Alphabet-auto"
				&& !(format == Format::Tt && key == "Initial")
			{
				return Err(Error::Parse(format!(
					"unsupported {} directive %{key}",
					format.short()
				)));
			}
			if key == "Alphabet-auto" && !values.is_empty() {
				return Err(Error::Parse(format!(
					"%Alphabet-auto does not take values in @{}",
					format.kind()
				)));
			}
		}
		Ok(())
	}

	pub(super) fn values(&self, key: &str) -> &[Cow<'a, str>] {
		self.keys.get(key).map_or(&[], Vec::as_slice)
	}

	pub(super) fn rules(
		&self,
		format: Format,
	) -> impl Iterator<Item = Result<ParsedRule<'_>, Error>> {
		self.body
			.iter()
			.enumerate()
			.map(move |(line, tokens)| parse_rule(&split_syntax(tokens, format), line, format))
	}
}

pub(super) struct Names<'a> {
	map: &'a mut NameStateMap,
	used: HashSet<State>,
	next: State,
}

impl<'a> Names<'a> {
	pub(super) fn new(map: &'a mut NameStateMap) -> Self {
		Self {
			used: map.values().copied().collect(),
			map,
			next: 0,
		}
	}

	pub(super) fn get(
		&mut self,
		name: &str,
		add: impl FnOnce(State) -> Result<State, Error>,
	) -> Result<State, Error> {
		if let Some(&known) = self.map.get(name) {
			return add(known);
		}
		while self.used.contains(&self.next) {
			self.next = self.next.checked_add(1).ok_or(Error::StateOverflow)?;
		}
		let state = add(self.next)?;
		self.next += 1;
		self.used.insert(state);
		self.map.insert(name.to_owned(), state);
		Ok(state)
	}
}

pub(super) fn translate(alphabet: &mut Alphabet, name: &str) -> Result<crate::Symbol, Error> {
	alphabet
		.translate_symb(name)
		.map_err(|error| Error::Parse(error.0))
}

fn expected_type(line: &str) -> Error {
	Error::Parse(format!(
		"expecting automaton type (@TYPE), got \"{line}\" instead"
	))
}

fn space(byte: u8) -> bool {
	byte == b' ' || (b'\t'..=b'\r').contains(&byte)
}

fn tokenize<'a>(line: &'a str, tokens: &mut Vec<Token<'a>>) -> Result<(), Error> {
	let bytes = line.as_bytes();
	let mut pos = 0;
	while let Some(&byte) = bytes.get(pos) {
		let start = pos;
		match byte {
			b'#' => break,
			byte if space(byte) => pos += 1,
			b'(' | b')' | b'&' | b'|' | b'!' => {
				pos += 1;
				tokens.push(Token {
					text: Cow::Borrowed(&line[start..pos]),
					quoted: false,
				});
			}
			b'"' => {
				let (text, end) = quoted(line, pos)?;
				tokens.push(Token { text, quoted: true });
				pos = end;
			}
			_ => {
				if matches!(byte, b'@' | b'%') {
					if pos != 0 {
						let key = if byte == b'@' { "@TYPE" } else { "%KEY" };
						return Err(Error::Parse(format!("invalid position of {key}: {line}")));
					}
					pos += 1;
				}
				while let Some(&byte) = bytes.get(pos) {
					if space(byte) || matches!(byte, b'#' | b'(' | b')' | b'&' | b'|' | b'!') {
						break;
					}
					if byte == b'"' {
						return Err(Error::Parse(format!(
							"misplaced quotes: {}_\"_{}",
							&line[start..pos],
							&line[pos..]
						)));
					}
					if matches!(byte, b'@' | b'%') {
						return Err(Error::Parse(format!(
							"misplaced character '{}' in string \"{}\"",
							char::from(byte),
							&line[start..]
						)));
					}
					pos += 1;
				}
				tokens.push(Token {
					text: Cow::Borrowed(&line[start..pos]),
					quoted: false,
				});
			}
		}
	}
	Ok(())
}

fn quoted(line: &str, quote: usize) -> Result<(Cow<'_, str>, usize), Error> {
	let bytes = line.as_bytes();
	let mut pos = quote + 1;
	let mut start = pos;
	let mut decoded: Option<String> = None;
	while let Some(&byte) = bytes.get(pos) {
		if byte == b'"' {
			let end = pos + 1;
			let text = if let Some(mut out) = decoded {
				out.push_str(&line[start..pos]);
				Cow::Owned(out)
			} else {
				Cow::Borrowed(&line[start..pos])
			};
			if bytes
				.get(end)
				.is_some_and(|&ch| !space(ch) && !matches!(ch, b'#' | b')'))
			{
				return Err(Error::Parse(format!(
					"misplaced quotes: \"{text}_\"_{}",
					&line[end..]
				)));
			}
			return Ok((text, end));
		}
		if byte == b'\\'
			&& let Some(&escaped) = bytes.get(pos + 1)
		{
			if escaped == b'"' {
				let out = decoded.get_or_insert_with(String::new);
				out.push_str(&line[start..pos]);
				out.push('"');
				start = pos + 2;
			}
			pos += 1;
		}
		pos += 1;
	}
	if let Some(mut text) = decoded {
		text.push_str(&line[start..]);
		Err(Error::Parse(format!("missing ending quotes: {text}")))
	} else {
		Err(Error::Parse(format!(
			"missing ending quotes: {}",
			&line[start..]
		)))
	}
}

#[derive(Clone, Copy)]
struct Piece<'a> {
	text: &'a str,
	quoted: bool,
}

impl Piece<'_> {
	fn is(self, syntax: &str) -> bool {
		!self.quoted && self.text == syntax
	}
	fn valid(self, format: Format) -> bool {
		!self.text.is_empty()
			&& (self.quoted
				|| !(matches!(self.text, "(" | ")" | "&" | "|" | "!" | "->")
					|| format == Format::Tt && self.text == ":"))
	}
}

fn split_syntax<'a>(tokens: &'a [Token<'_>], format: Format) -> Vec<Piece<'a>> {
	let mut split = Vec::with_capacity(tokens.len());
	for token in tokens {
		if token.quoted {
			split.push(Piece {
				text: &token.text,
				quoted: true,
			});
			continue;
		}
		let mut text = token.text.as_ref();
		while let Some(pos) = text
			.find("->")
			.into_iter()
			.chain(if format == Format::Tt {
				text.find(':')
			} else {
				None
			})
			.min()
		{
			if pos != 0 {
				split.push(Piece {
					text: &text[..pos],
					quoted: false,
				});
			}
			let len = if text.as_bytes()[pos] == b':' { 1 } else { 2 };
			split.push(Piece {
				text: &text[pos..pos + len],
				quoted: false,
			});
			text = &text[pos + len..];
		}
		if !text.is_empty() {
			split.push(Piece {
				text,
				quoted: false,
			});
		}
	}
	split
}

pub(super) struct ParsedRule<'a> {
	pub(super) input: &'a str,
	pub(super) children: Vec<&'a str>,
	pub(super) output: &'a str,
	pub(super) target: &'a str,
}

fn parse_rule<'a>(
	tokens: &[Piece<'a>],
	index: usize,
	format: Format,
) -> Result<ParsedRule<'a>, Error> {
	let err = |reason| format.error(index, reason);
	if tokens.len() < if format == Format::Ta { 3 } else { 4 } {
		return Err(err("too few tokens"));
	}
	let arrow = tokens
		.iter()
		.position(|token| token.is("->"))
		.ok_or_else(|| err("missing ->"))?;
	let lhs = &tokens[..arrow];
	let rhs = &tokens[arrow + 1..];
	if rhs.iter().any(|token| token.is("->")) {
		return Err(err("multiple -> tokens"));
	}
	let (input, output, target) = match format {
		Format::Ta => {
			let [target] = rhs else {
				return Err(err("expected exactly one target state"));
			};
			if !target.valid(format) {
				return Err(err("invalid or empty target state"));
			}
			let Some(input) = lhs.first() else {
				return Err(err("missing symbol"));
			};
			if arrow != 1 && arrow < 4 {
				return Err(err("invalid left-hand side"));
			}
			if !input.valid(format) {
				return Err(err("invalid or empty symbol"));
			}
			(input.text, "", target.text)
		}
		Format::Tt => {
			let Some(input) = lhs.first() else {
				return Err(err("missing input symbol"));
			};
			if arrow != 1 && arrow < 4 {
				return Err(err("invalid left-hand side"));
			}
			let [output, colon, target] = rhs else {
				return Err(err("expected output -> symbol : target"));
			};
			if !colon.is(":") {
				return Err(err("expected output -> symbol : target"));
			}
			if !input.valid(format) {
				return Err(err("invalid input symbol"));
			}
			if !output.valid(format) {
				return Err(err("invalid output symbol"));
			}
			if !target.valid(format) {
				return Err(err("invalid target state"));
			}
			(input.text, output.text, target.text)
		}
	};
	let children = if lhs.len() == 1 {
		Vec::new()
	} else {
		parse_children(lhs, index, format)?
	};
	Ok(ParsedRule {
		input,
		children,
		output,
		target,
	})
}

fn parse_children<'a>(
	lhs: &[Piece<'a>],
	index: usize,
	format: Format,
) -> Result<Vec<&'a str>, Error> {
	let err = |reason| format.error(index, reason);
	if !lhs[1].is("(") || !lhs[lhs.len() - 1].is(")") {
		return Err(err(if format == Format::Ta {
			"expected symbol(child,...) -> target"
		} else {
			"expected input(child,...) -> output : target"
		}));
	}
	let mut children = Vec::new();
	let mut expecting_child = true;
	for &token in &lhs[2..lhs.len() - 1] {
		if token.quoted {
			if !expecting_child {
				return Err(err("missing comma between child states"));
			}
			if token.text.is_empty() {
				return Err(err("empty child state name"));
			}
			children.push(token.text);
			expecting_child = false;
			continue;
		}
		let mut parts = token.text.split(',').peekable();
		while let Some(part) = parts.next() {
			if !part.is_empty() {
				if !expecting_child {
					return Err(err("missing comma between child states"));
				}
				if !(Piece {
					text: part,
					quoted: false,
				})
				.valid(format)
				{
					return Err(err("invalid child state name"));
				}
				children.push(part);
				expecting_child = false;
			}
			if parts.peek().is_some() {
				if expecting_child {
					return Err(err("empty child state before comma"));
				}
				expecting_child = true;
			}
		}
	}
	if expecting_child {
		return Err(err("empty or trailing child state"));
	}
	Ok(children)
}
