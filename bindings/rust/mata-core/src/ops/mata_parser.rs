//! The general `.mata` reader for explicit NFAs and NFTs and bit-vector NFAs.

mod bitvector;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault};

use super::nft_alphabet::NameHasher;
use crate::{DONT_CARE, EPSILON, Nfa, Nft, State, Symbol, delta::Transition};
use bitvector::state_selection;

/// Invalid `.mata` syntax, automaton data, or symbol assignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(String);

impl ParseError {
	fn new(message: impl Into<String>) -> Self {
		Self(message.into())
	}

	fn section(self, index: usize) -> Self {
		Self(format!("section {}: {}", index + 1, self))
	}
}

impl fmt::Display for ParseError {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		out.write_str(&self.0)
	}
}

impl std::error::Error for ParseError {}

/// The symbol names shared by a series of `.mata` reads. Numeric names keep their number where free.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Alphabet {
	names: HashMap<String, Symbol>,
	used: HashSet<Symbol>,
	next: Symbol,
}

impl Alphabet {
	/// The number assigned to a name, including the reserved labels.
	#[must_use]
	pub fn symbol(&self, name: &str) -> Option<Symbol> {
		reserved(name).or_else(|| self.names.get(name).copied())
	}

	/// The assigned ordinary names and numbers, in no particular order.
	pub fn names(&self) -> impl Iterator<Item = (&str, Symbol)> {
		self.names
			.iter()
			.map(|(name, &symbol)| (name.as_str(), symbol))
	}

	/// Preassign a name before reading a file. Repeating the same binding is allowed.
	///
	/// # Errors
	/// If the name or number is reserved or bound differently.
	pub fn bind(&mut self, name: &str, symbol: Symbol) -> Result<(), ParseError> {
		if symbol >= DONT_CARE || reserved(name).is_some() {
			return Err(ParseError::new("reserved alphabet name or symbol"));
		}
		if self.names.get(name) == Some(&symbol) {
			return Ok(());
		}
		if self.names.contains_key(name) || self.used.contains(&symbol) {
			return Err(ParseError::new("conflicting alphabet binding"));
		}
		self.insert(name, symbol);
		Ok(())
	}

	fn insert(&mut self, name: &str, symbol: Symbol) {
		self.names.insert(name.to_owned(), symbol);
		self.used.insert(symbol);
		self.next = self.next.max(symbol + 1);
	}
}

fn reserved(name: &str) -> Option<Symbol> {
	match name {
		"<eps>" => Some(EPSILON),
		"<dntcr>" => Some(DONT_CARE),
		_ => None,
	}
}

fn decimal(name: &str) -> Option<Symbol> {
	(!name.starts_with('+'))
		.then(|| name.parse().ok())
		.flatten()
}

/// Stage allocations until all sections succeed, without copying an existing alphabet.
struct Symbols<'a> {
	known: Option<&'a Alphabet>,
	new: Alphabet,
}

impl Symbols<'_> {
	fn translate(&mut self, name: &str, nft: bool) -> Result<Symbol, ParseError> {
		let Some(known) = self.known else {
			return reserved(name)
				.filter(|&symbol| nft || symbol == EPSILON)
				.or_else(|| decimal(name))
				.ok_or_else(|| {
					ParseError::new(format!("expected a numeric symbol, got {name:?}"))
				});
		};
		if let Some(symbol) = known
			.symbol(name)
			.or_else(|| self.new.names.get(name).copied())
		{
			return Ok(symbol);
		}
		let numeric = decimal(name).filter(|&symbol| {
			(name == "0" || !name.starts_with('0'))
				&& symbol < DONT_CARE
				&& !known.used.contains(&symbol)
				&& !self.new.used.contains(&symbol)
		});
		let symbol = numeric.unwrap_or(self.new.next.max(known.next));
		if symbol >= DONT_CARE {
			return Err(ParseError::new(format!("no symbol left for {name:?}")));
		}
		self.new.insert(name, symbol);
		Ok(symbol)
	}
}

fn with_symbols<T>(
	alphabet: Option<&mut Alphabet>,
	parse: impl FnOnce(&mut Symbols<'_>) -> Result<T, ParseError>,
) -> Result<T, ParseError> {
	let mut symbols = Symbols {
		known: alphabet.as_deref(),
		new: Alphabet::default(),
	};
	let automata = parse(&mut symbols)?;
	let additions = symbols.new;
	if let Some(alphabet) = alphabet {
		if alphabet.names.is_empty() {
			*alphabet = additions;
		} else {
			alphabet.names.extend(additions.names);
			alphabet.used.extend(additions.used);
			alphabet.next = alphabet.next.max(additions.next);
		}
	}
	Ok(automata)
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum Token<'a> {
	Name(Cow<'a, str>, bool),
	Predicate(&'a str),
	Not,
	And,
	Or,
	Open,
	Close,
}

impl Token<'_> {
	fn text(&self) -> &str {
		match self {
			Self::Name(value, _) => value,
			Self::Predicate(text) => text,
			Self::Not => "!",
			Self::And => "&",
			Self::Or => "|",
			Self::Open => "(",
			Self::Close => ")",
		}
	}

	fn name(&self) -> Result<&str, ParseError> {
		if let Self::Name(value, _) = self {
			Ok(value)
		} else {
			Err(ParseError::new(format!(
				"expected a name, got {:?}",
				self.text()
			)))
		}
	}
}

#[derive(Default)]
struct Section<'a> {
	kind: &'a str,
	keys: HashMap<&'a str, Vec<Token<'a>>>,
	body: Vec<Token<'a>>,
	body_ends: Vec<usize>,
}

impl<'a> Section<'a> {
	fn values(&self, key: &str) -> &[Token<'a>] {
		self.keys.get(key).map_or(&[], Vec::as_slice)
	}

	fn selection(&self, prefix: &str) -> &[Token<'a>] {
		self.keys
			.iter()
			.filter(|(key, _)| key.starts_with(prefix))
			.max_by_key(|(key, _)| *key)
			.map_or(&[], |(_, tokens)| tokens)
	}

	fn transitions(&self) -> impl Iterator<Item = &[Token<'a>]> {
		self.body_ends.iter().scan(0, |start, &end| {
			Some(&self.body[std::mem::replace(start, end)..end])
		})
	}
}

fn space(byte: u8) -> bool {
	byte == b' ' || (b'\t'..=b'\r').contains(&byte)
}

const TOKEN_END: [bool; 256] = {
	let mut table = [false; 256];
	let bytes = b" \t\n\x0b\x0c\r#!&|()\"%@";
	let mut index = 0;
	while index < bytes.len() {
		table[bytes[index] as usize] = true;
		index += 1;
	}
	table
};

fn operator(byte: u8) -> Option<Token<'static>> {
	Some(match byte {
		b'!' => Token::Not,
		b'&' => Token::And,
		b'|' => Token::Or,
		b'(' => Token::Open,
		b')' => Token::Close,
		_ => return None,
	})
}

fn quoted(line: &str, quote: usize) -> Result<(Cow<'_, str>, usize), ParseError> {
	let bytes = line.as_bytes();
	let mut pos = quote + 1;
	let mut start = pos;
	let mut decoded = None::<String>;
	while let Some(&byte) = bytes.get(pos) {
		if byte == b'"' {
			let end = pos + 1;
			if bytes
				.get(end)
				.is_some_and(|&ch| !space(ch) && !matches!(ch, b'#' | b')'))
			{
				return Err(ParseError::new("misplaced quotes"));
			}
			if let Some(mut name) = decoded {
				name.push_str(&line[start..pos]);
				return Ok((Cow::Owned(name), end));
			}
			return Ok((Cow::Borrowed(&line[start..pos]), end));
		}
		if byte == b'\\'
			&& let Some(&escaped) = bytes.get(pos + 1)
		{
			if escaped == b'"' {
				let name = decoded.get_or_insert_with(String::new);
				name.push_str(&line[start..pos]);
				name.push('"');
				start = pos + 2;
			}
			pos += 1;
		}
		pos += 1;
	}
	Err(ParseError::new("missing ending quotes"))
}

fn tokenize<'a>(line: &'a str, tokens: &mut Vec<Token<'a>>) -> Result<(), ParseError> {
	let bytes = line.as_bytes();
	let mut pos = 0;
	while let Some(&byte) = bytes.get(pos) {
		match byte {
			b'#' => break,
			byte if space(byte) => pos += 1,
			b'"' => {
				if pos > 0 && matches!(bytes[pos - 1], b'!' | b'&' | b'|') {
					return Err(ParseError::new("misplaced quotes"));
				}
				let (name, end) = quoted(line, pos)?;
				tokens.push(Token::Name(name, true));
				pos = end;
			}
			b'!' | b'&' | b'|' | b'(' | b')' => {
				tokens.push(operator(byte).expect("operator"));
				pos += 1;
			}
			_ => {
				let start = pos;
				if byte == b'%' && pos == 0 && tokens.is_empty() {
					pos += 1;
				}
				while pos < bytes.len() && !TOKEN_END[bytes[pos] as usize] {
					pos += 1;
				}
				if let Some(ch @ (b'"' | b'%' | b'@')) = bytes.get(pos) {
					return Err(ParseError::new(format!(
						"misplaced character {:?}",
						char::from(*ch)
					)));
				}
				tokens.push(Token::Name(Cow::Borrowed(&line[start..pos]), false));
			}
		}
	}
	Ok(())
}

/// Keep common predicates as text until their first use. Quoting, continuation and a written-out
/// target conjunction still use the general tokenizer.
fn plain_bit_transition(line: &str) -> Option<[Token<'_>; 3]> {
	let line = match line.find(['"', '%', '@', '#']) {
		Some(end) if line.as_bytes()[end] == b'#' => &line[..end],
		Some(_) => return None,
		None => line,
	}
	.trim_ascii_end();
	let source_end = line.as_bytes().iter().position(|&ch| space(ch))?;
	let target_start = line.as_bytes().iter().rposition(|&ch| space(ch))? + 1;
	let source = &line[..source_end];
	let target = &line[target_start..];
	let predicate = line[source_end..target_start].trim_ascii();
	if predicate.is_empty()
		|| predicate.ends_with('&')
		|| source
			.bytes()
			.chain(target.bytes())
			.any(|byte| TOKEN_END[byte as usize])
	{
		return None;
	}
	Some([
		Token::Name(Cow::Borrowed(source), false),
		Token::Predicate(predicate),
		Token::Name(Cow::Borrowed(target), false),
	])
}

fn sections_impl<const COLLECT: bool>(text: &str) -> Result<Vec<Section<'_>>, ParseError> {
	let mut result = Vec::<Section<'_>>::new();
	let mut tokens = Vec::new();
	let mut in_section = false;
	for (number, line) in text.lines().enumerate() {
		let line = line.trim_start_matches(|ch: char| ch.is_ascii() && space(ch as u8));
		if line.is_empty() || line.starts_with('#') {
			continue;
		}
		if let Some(header) = line.strip_prefix('@') {
			if !tokens.is_empty() {
				return Err(ParseError::new(
					"unfinished continuation before the next section",
				));
			}
			let end = header
				.find(|ch: char| "\"()#%@\\".contains(ch) || ch.is_ascii_whitespace())
				.unwrap_or(header.len());
			let kind = &header[..end];
			let tail = header[end..].trim_start();
			if kind.is_empty() || !(tail.is_empty() || tail.starts_with('#')) {
				return Err(ParseError::new(format!(
					"invalid section declaration on line {}",
					number + 1
				)));
			}
			if COLLECT {
				result.push(Section {
					kind,
					..Section::default()
				});
			} else {
				in_section = true;
			}
			continue;
		}
		if !COLLECT {
			if !in_section {
				return Err(ParseError::new("expected an @TYPE section"));
			}
			let continued = line.strip_suffix('\\');
			tokenize(continued.unwrap_or(line), &mut tokens)
				.map_err(|error| ParseError::new(format!("line {}: {error}", number + 1)))?;
			if continued.is_some() || tokens.is_empty() {
				continue;
			}
			if let Some(Token::Name(Cow::Borrowed(key), false)) = tokens.first()
				&& key.strip_prefix('%') == Some("")
			{
				return Err(ParseError::new("missing %KEY name"));
			}
			tokens.clear();
			continue;
		}
		let Some(section) = result.last_mut() else {
			return Err(ParseError::new("expected an @TYPE section"));
		};
		let continued = line.strip_suffix('\\');
		if section.kind == "NFA-bits"
			&& continued.is_none()
			&& tokens.is_empty()
			&& let Some(line) = plain_bit_transition(line)
		{
			section.body.extend(line);
			section.body_ends.push(section.body.len());
			continue;
		}
		tokenize(continued.unwrap_or(line), &mut tokens)
			.map_err(|error| ParseError::new(format!("line {}: {error}", number + 1)))?;
		if continued.is_some() || tokens.is_empty() {
			continue;
		}
		if let Some(Token::Name(Cow::Borrowed(key), false)) = tokens.first()
			&& let Some(key) = key.strip_prefix('%')
		{
			if key.is_empty() {
				return Err(ParseError::new("missing %KEY name"));
			}
			section
				.keys
				.entry(key)
				.or_default()
				.extend(tokens.drain(1..));
			tokens.clear();
		} else {
			section.body.append(&mut tokens);
			section.body_ends.push(section.body.len());
		}
	}
	if !tokens.is_empty() {
		return Err(ParseError::new("unfinished continuation"));
	}
	Ok(result)
}

fn sections(text: &str) -> Result<Vec<Section<'_>>, ParseError> {
	sections_impl::<true>(text)
}

fn validate_sections(text: &str) -> Result<(), ParseError> {
	sections_impl::<false>(text).map(|_| ())
}

#[derive(Debug)]
enum Naming<'a> {
	Marked,
	Auto,
	Enum(HashSet<&'a str>),
	Chars,
	Utf,
}

struct Namings<'a> {
	state: Naming<'a>,
	symbol: Naming<'a>,
	node: Naming<'a>,
}

impl<'a> Namings<'a> {
	fn from_section(section: &'a Section<'_>) -> Result<Self, ParseError> {
		let mut namings = Self {
			state: Naming::Marked,
			symbol: Naming::Marked,
			node: Naming::Marked,
		};
		let mut keys: Vec<_> = section
			.keys
			.keys()
			.copied()
			.filter(|key| {
				["Alphabet", "States", "Nodes"]
					.iter()
					.any(|kind| key.contains(kind))
			})
			.collect();
		keys.sort_unstable();
		for key in keys {
			let field = if key.contains("Alphabet") {
				&mut namings.symbol
			} else if key.contains("States") {
				&mut namings.state
			} else {
				&mut namings.node
			};
			*field = match key.split_once('-').map_or("auto", |(_, suffix)| suffix) {
				"auto" => Naming::Auto,
				"marked" => Naming::Marked,
				"enum" => Naming::Enum(section.values(key).iter().map(Token::text).collect()),
				"chars" => Naming::Chars,
				"utf" => Naming::Utf,
				value => return Err(ParseError::new(format!("unknown naming type {value:?}"))),
			};
		}
		if matches!(namings.state, Naming::Auto)
			&& !(matches!(namings.symbol, Naming::Auto) && matches!(namings.node, Naming::Auto))
		{
			return Err(ParseError::new("incompatible automatic namings"));
		}
		Ok(namings)
	}

	/// Position first, then enumerations, markers and automatic naming.
	fn operand_name<'s>(&self, name: &'s str, state_position: bool) -> Result<&'s str, ParseError> {
		if matches!(name, "\\true" | "\\false") {
			return Ok(name);
		}
		if state_position {
			match self.state {
				Naming::Marked => return Ok(name.strip_prefix('q').unwrap_or(name)),
				Naming::Auto => return Ok(name),
				_ => {}
			}
		}
		let kinds = [(&self.state, 'q'), (&self.node, 'n'), (&self.symbol, 'a')];
		if kinds
			.iter()
			.any(|(naming, _)| matches!(naming, Naming::Enum(names) if names.contains(name)))
		{
			return Ok(name);
		}
		for (naming, marker) in kinds {
			if let Naming::Marked = naming
				&& let Some(stripped) = name.strip_prefix(marker)
			{
				return Ok(stripped);
			}
		}
		if kinds
			.iter()
			.any(|(naming, _)| matches!(naming, Naming::Auto))
		{
			return Ok(name);
		}
		Err(ParseError::new(format!("unknown token {name:?}")))
	}
}

/// Gives dense decimal names a bounded table without letting an isolated large number allocate it.
struct StateNames<'a> {
	numeric: Vec<State>,
	other: HashMap<&'a str, State, BuildHasherDefault<NameHasher>>,
	limit: usize,
	len: State,
}

impl<'a> StateNames<'a> {
	fn new(transitions: usize) -> Self {
		Self {
			numeric: Vec::new(),
			other: HashMap::default(),
			limit: transitions.saturating_mul(4).max(64),
			len: 0,
		}
	}

	fn index(&self, name: &str) -> Option<usize> {
		let (number, marked) = name
			.strip_prefix('q')
			.map_or((name, false), |rest| (rest, true));
		if number.len() > 1 && number.starts_with('0') {
			return None;
		}
		let index = (decimal(number)? as usize).checked_mul(2)? + usize::from(marked);
		(index < self.limit).then_some(index)
	}

	fn get(&self, name: &str) -> Option<State> {
		if let Some(index) = self.index(name) {
			self.numeric
				.get(index)
				.copied()
				.filter(|&state| state != State::MAX)
		} else {
			self.other.get(name).copied()
		}
	}

	fn id(&mut self, name: &'a str) -> State {
		let slot = if let Some(index) = self.index(name) {
			if self.numeric.len() <= index {
				self.numeric.resize(index + 1, State::MAX);
			}
			&mut self.numeric[index]
		} else {
			self.other.entry(name).or_insert(State::MAX)
		};
		if *slot == State::MAX {
			*slot = self.len;
			self.len += 1;
		}
		*slot
	}
}

/// The local state names of an intermediate automaton, by local state: the names the reader allocated.
fn local_names(names: &StateNames<'_>) -> Vec<(State, String)> {
	let mut result: Vec<(State, String)> = Vec::new();
	for (number, &state) in names.numeric.iter().enumerate() {
		if state == State::MAX {
			continue;
		}
		let mut name = (number / 2).to_string();
		if number % 2 == 1 {
			name.insert(0, 'q');
		}
		result.push((state, name));
	}
	for (&name, &state) in &names.other {
		result.push((state, name.to_owned()));
	}
	result.sort_unstable_by_key(|&(state, _)| state);
	result
}

/// libmata's `NewStates`: the states prebound names occupy, so new names skip them.
pub(super) struct NewStates {
	mapped: Vec<State>,
	passed: usize,
}

impl NewStates {
	pub(super) fn new<S: BuildHasher>(map: &HashMap<String, State, S>) -> Self {
		let mut mapped: Vec<State> = map.values().copied().collect();
		mapped.sort_unstable();
		NewStates { mapped, passed: 0 }
	}

	pub(super) fn next(&mut self, mut num_states: State) -> State {
		while self.passed < self.mapped.len() && self.mapped[self.passed] <= num_states {
			if self.mapped[self.passed] == num_states {
				num_states += 1;
			}
			self.passed += 1;
		}
		num_states
	}

	/// Whether a prebound name occupies `state`; a new name never gets such a state.
	pub(super) fn is_mapped(&self, state: State) -> bool {
		self.mapped.binary_search(&state).is_ok()
	}
}

/// Renames a locally numbered automaton through the caller's map, as `builder::construct` does.
fn rename_states<S: BuildHasher>(
	aut: &Nfa,
	local_names: &[(State, String)],
	map: &mut HashMap<String, State, S>,
) -> Nfa {
	let mut new_states = NewStates::new(map);
	let mut mapped_states = vec![State::MAX; aut.num_states()];
	let mut num_states = 0;
	for &(local, ref name) in local_names {
		let mapped = if let Some(&state) = map.get(name.as_str()) {
			state
		} else {
			let state = new_states.next(num_states);
			map.insert(name.clone(), state);
			state
		};
		mapped_states[local as usize] = mapped;
		num_states = num_states.max(mapped + 1);
	}
	let mut renamed = Nfa::with_states(num_states as usize);
	for initial in &aut.initial {
		renamed.initial.insert(mapped_states[initial as usize]);
	}
	for final_ in &aut.final_ {
		renamed.final_.insert(mapped_states[final_ as usize]);
	}
	for Transition {
		source,
		symbol,
		target,
	} in aut.delta.transitions()
	{
		renamed.add_transition(
			mapped_states[source as usize],
			symbol,
			mapped_states[target as usize],
		);
	}
	renamed
}

/// Renames an NFT and replays level assignments in input order, including assignments through prebound aliases.
/// Records the names it adds to `map`, so that a failed construction can remove them.
fn rename_nft_states<S: BuildHasher>(
	aut: &Nft,
	local_names: &[(State, String)],
	level_entries: &[(State, crate::Level)],
	map: &mut HashMap<String, State, S>,
	inserted: &mut Vec<String>,
) -> Nft {
	inserted.extend(
		local_names
			.iter()
			.filter(|(_, name)| !map.contains_key(name.as_str()))
			.map(|(_, name)| name.clone()),
	);
	let num_levels = aut.levels.num_levels;
	let mut renamed = Nft::from_nfa(rename_states(&aut.aut, local_names, map), num_levels, 0);
	for &(local, level) in level_entries {
		let mapped = map[local_names[local as usize].1.as_str()];
		renamed.levels.levels[mapped as usize] = level;
	}
	renamed
}

fn set_finals<'s>(
	aut: &mut Nfa,
	names: &mut StateNames<'s>,
	namings: &Namings<'_>,
	selection: bitvector::StateSelection<'s>,
) -> Result<(), ParseError> {
	if selection.complement {
		let mut excluded = vec![false; names.len as usize];
		for name in selection.names {
			if let Some(state) = names.get(namings.operand_name(name, true)?) {
				excluded[state as usize] = true;
			}
		}
		for (state, excluded) in excluded.into_iter().enumerate() {
			if !excluded {
				aut.final_.insert(state as State);
			}
		}
	} else {
		for name in selection.names {
			aut.final_
				.insert(names.id(namings.operand_name(name, true)?));
		}
	}
	Ok(())
}

fn import(aut: &mut Nfa, mut transitions: Vec<Transition>) {
	if !transitions.is_sorted() {
		transitions.sort_unstable();
	}
	for Transition {
		source,
		symbol,
		target,
	} in transitions
	{
		aut.delta.add(source, symbol, target);
	}
}

/// Skip the token arena on ordinary explicit numeric input. Leave naming directives other than
/// the defaults, formulas, quoting and continuations to the general reader.
fn plain_numeric_nfa(text: &str) -> Option<Nfa> {
	fn state_name(name: &str) -> Option<&str> {
		(!name.bytes().any(|byte| TOKEN_END[byte as usize]) && !name.starts_with('\\'))
			.then(|| name.strip_prefix('q').unwrap_or(name))
	}

	let mut lines = text.lines().filter_map(|line| {
		let content = line
			.split_once('#')
			.map_or(line, |(before, _)| before)
			.trim_ascii();
		(!content.is_empty()).then_some((content, line.ends_with('\\')))
	});
	match lines.next()? {
		("@NFA" | "@NFA-explicit", false) => {}
		_ => return None,
	}

	let mut names = StateNames::new(text.len() / 8);
	let mut aut = Nfa::new();
	let mut finals = Vec::new();
	let mut transitions = Vec::new();
	for (line, continued) in lines {
		if continued {
			return None;
		}
		let mut words = line.split_ascii_whitespace();
		match words.next()? {
			"%Initial" if transitions.is_empty() => {
				for name in words {
					aut.initial.insert(names.id(state_name(name)?));
				}
			}
			"%Final" => {
				for name in words {
					finals.push(state_name(name)?);
				}
			}
			"%Alphabet-auto" | "%Alphabet-marked" | "%States-marked" if words.next().is_none() => {}
			source => {
				let label = words.next()?;
				let target = words.next()?;
				if words.next().is_some() {
					return None;
				}
				let symbol = if label == "<eps>" {
					EPSILON
				} else {
					decimal(label)?
				};
				transitions.push(Transition {
					source: names.id(state_name(source)?),
					symbol,
					target: names.id(state_name(target)?),
				});
			}
		}
	}
	for name in finals {
		aut.final_.insert(names.id(name));
	}
	import(&mut aut, transitions);
	Some(aut)
}

fn explicit_nfa(section: &Section<'_>, symbols: &mut Symbols<'_>) -> Result<Nfa, ParseError> {
	explicit_nfa_mapped(section, symbols, None::<&mut HashMap<String, State>>).map(|(aut, _)| aut)
}

/// The explicit reader with libmata's external state-map renaming, sharing the code of [`explicit_nfa`].
fn explicit_nfa_mapped<S: BuildHasher>(
	section: &Section<'_>,
	symbols: &mut Symbols<'_>,
	state_map: Option<&mut HashMap<String, State, S>>,
) -> Result<(Nfa, Vec<(State, String)>), ParseError> {
	let namings = Namings::from_section(section)?;
	let initial = state_selection(section.selection("Initial"), false)?;
	let final_ = state_selection(section.selection("Final"), true)?;
	let mut names = StateNames::new(section.body_ends.len());
	let mut aut = Nfa::new();
	for name in initial.names {
		aut.initial
			.insert(names.id(namings.operand_name(name, true)?));
	}
	let mut transitions = Vec::with_capacity(section.body_ends.len());
	for line in section.transitions() {
		let (source, label, target) = match line {
			[source, label, target] => (source.name()?, label.name()?, target.name()?),
			[source, label, Token::And, target] => (
				source.name()?,
				namings.operand_name(label.name()?, false)?,
				target.name()?,
			),
			_ => {
				return Err(ParseError::new(
					"expected an explicit transition: source symbol target",
				));
			}
		};
		transitions.push(Transition {
			source: names.id(namings.operand_name(source, true)?),
			symbol: symbols.translate(label, false)?,
			target: names.id(namings.operand_name(target, true)?),
		});
	}
	set_finals(&mut aut, &mut names, &namings, final_)?;
	import(&mut aut, transitions);
	let local = local_names(&names);
	if let Some(map) = state_map {
		let renamed = rename_states(&aut, &local, map);
		return Ok((renamed, local));
	}
	Ok((aut, local))
}

fn explicit_nft(section: &Section<'_>, symbols: &mut Symbols<'_>) -> Result<Nft, ParseError> {
	explicit_nft_impl(section, symbols, None::<&mut HashMap<String, State>>, false)
		.map(|(aut, _)| aut)
}

/// The raw-section NFT constructor with libmata's external state-map renaming.
fn explicit_nft_mapped<S: BuildHasher>(
	section: &Section<'_>,
	symbols: &mut Symbols<'_>,
	state_map: Option<&mut HashMap<String, State, S>>,
) -> Result<(Nft, Vec<(State, String)>), ParseError> {
	explicit_nft_impl(section, symbols, state_map, true)
}

fn explicit_nft_impl<S: BuildHasher>(
	section: &Section<'_>,
	symbols: &mut Symbols<'_>,
	mut state_map: Option<&mut HashMap<String, State, S>>,
	return_names: bool,
) -> Result<(Nft, Vec<(State, String)>), ParseError> {
	// The safe C++ binding bounds the level vector before any expansion of jumps.
	const MAX_LEVELS: usize = 1024;
	let num_levels = match section.keys.get("LevelsNum").map(Vec::as_slice) {
		None => 2,
		Some([token]) => decimal(token.text())
			.filter(|&n| n != 0 && n as usize <= MAX_LEVELS)
			.ok_or_else(|| ParseError::new("invalid %LevelsNum"))?
			as usize,
		_ => return Err(ParseError::new("expected a single %LevelsNum")),
	};
	let mut names = StateNames::new(section.body_ends.len());
	let mut aut = Nft::new(num_levels);
	for token in section.values("Initial") {
		aut.aut.initial.insert(names.id(token.text()));
	}
	for token in section.values("Final") {
		aut.aut.final_.insert(names.id(token.text()));
	}
	let mut level_entries = Vec::with_capacity(section.values("Levels").len());
	for token in section.values("Levels") {
		let (name, level) = token
			.text()
			.split_once(':')
			.ok_or_else(|| ParseError::new("expected state:level"))?;
		let level = decimal(level)
			.filter(|&level| (level as usize) < MAX_LEVELS)
			.ok_or_else(|| ParseError::new("invalid state level"))?;
		let state = names.id(name) as usize;
		aut.levels.levels.resize(aut.levels.len().max(state + 1), 0);
		aut.levels.levels[state] = level;
		level_entries.push((state as State, level));
	}
	let mut transitions = Vec::with_capacity(section.body_ends.len());
	for line in section.transitions() {
		let [source, label, target] = line else {
			return Err(ParseError::new(
				"expected an explicit transition: source symbol target",
			));
		};
		transitions.push(Transition {
			source: names.id(source.text()),
			symbol: symbols.translate(label.text(), true)?,
			target: names.id(target.text()),
		});
	}
	aut.levels.levels.resize(names.len as usize, 0);
	aut.aut.delta.grow_to(names.len as usize);
	import(&mut aut.aut, transitions);
	let local = if return_names || state_map.is_some() {
		local_names(&names)
	} else {
		Vec::new()
	};
	let mut inserted = Vec::new();
	let aut = if let Some(map) = state_map.as_deref_mut() {
		rename_nft_states(&aut, &local, &level_entries, map, &mut inserted)
	} else {
		aut
	};
	if let Err(error) = aut.validate_levels("parse .mata") {
		if let Some(map) = state_map {
			for name in inserted {
				map.remove(&name);
			}
		}
		return Err(ParseError::new(error.to_string()));
	}
	Ok((aut, if return_names { local } else { Vec::new() }))
}

fn rename_minterms(aut: &mut Nfa, symbols: &mut Symbols<'_>) -> Result<(), ParseError> {
	if symbols.known.is_none() {
		return Ok(());
	}
	let used = super::inclusion::used_symbols(&aut.delta);
	let translated = used
		.iter()
		.map(|symbol| symbols.translate(&symbol.to_string(), false))
		.collect::<Result<Vec<_>, _>>()?;
	if used == translated {
		return Ok(());
	}
	for post in aut.delta.posts_mut() {
		for symbols in &mut post.0 {
			symbols.symbol = translated[used.binary_search(&symbols.symbol).expect("used minterm")];
		}
		post.0.sort_unstable_by_key(|symbols| symbols.symbol);
	}
	Ok(())
}

/// Reads the NFA sections of a `.mata` document. All `@NFA-bits` sections share one minterm partition.
/// Pass `None` for numeric symbols, or a shared alphabet to resolve names and record new ones.
///
/// # Errors
/// On invalid syntax, symbols, or an unsupported section. The alphabet is unchanged on failure.
pub fn parse_nfas(text: &str, alphabet: Option<&mut Alphabet>) -> Result<Vec<Nfa>, ParseError> {
	if alphabet.is_none()
		&& let Some(aut) = plain_numeric_nfa(text)
	{
		return Ok(vec![aut]);
	}
	parse_nfa_sections(&sections(text)?, alphabet)
}

/// Parses `.mata` text for the staged reader, keeping the alphabet numeric when none was given.
pub(super) fn parse_staged(
	text: &str,
	alphabet: Option<&Alphabet>,
) -> Result<super::mata_parser_stages::ParsedInput, ParseError> {
	// Validate with the existing reader before the staged construction, so both accept the same inputs.
	let mut owned = alphabet.cloned();
	let mut scratch = owned.as_mut();
	if alphabet.is_none() {
		scratch = None;
	}
	let _ = parse_nfas(text, scratch)?;
	Ok(super::mata_parser_stages::ParsedInput {
		text: text.to_owned(),
	})
}

/// Constructs the automata of a staged input, with libmata's external state-map renaming.
pub(super) fn construct_staged<S: BuildHasher>(
	parsed: &super::mata_parser_stages::ParsedInput,
	alphabet: Option<&mut Alphabet>,
	mut state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<super::mata_parser_stages::Mintermized, ParseError> {
	let sections = sections(&parsed.text)?;
	let mut maps = state_maps
		.as_deref_mut()
		.map(|maps| maps.iter_mut().collect::<Vec<_>>());
	let bit_sections: Vec<_> = sections
		.iter()
		.filter(|section| section.kind == "NFA-bits")
		.collect();
	let mut bit_automata = bitvector::build_with_names(&bit_sections)?.into_iter();
	let mut owned = alphabet.as_deref().cloned();
	let result = with_symbols(owned.as_mut().or(alphabet), |symbols| {
		sections
			.iter()
			.enumerate()
			.map(|(index, section)| {
				let map = maps
					.as_mut()
					.and_then(|maps| maps.get_mut(index))
					.map(|m| &mut **m);
				match section.kind {
					"NFA" | "NFA-explicit" => explicit_nfa_mapped(section, symbols, map),
					"NFA-bits" => {
						let (mut aut, local) = bit_automata
							.next()
							.expect("one automaton per bit-vector section");
						rename_minterms(&mut aut, symbols)?;
						Ok(if let Some(map) = map {
							(rename_states(&aut, &local, map), local)
						} else {
							(aut, local)
						})
					}
					kind => Err(ParseError::new(format!("unsupported NFA section @{kind}"))),
				}
				.map_err(|error| error.section(index))
			})
			.collect::<Result<Vec<_>, _>>()
	})?;
	let (nfas, names): (Vec<Nfa>, Vec<Vec<(State, String)>>) = result.into_iter().unzip();
	let state_maps = if let Some(maps) = state_maps.as_deref() {
		maps.iter()
			.map(|map| {
				map.iter()
					.map(|(name, &state)| (name.clone(), state))
					.collect()
			})
			.collect()
	} else {
		names
			.into_iter()
			.map(|local| {
				local
					.into_iter()
					.map(|(state, name)| (name, state))
					.collect()
			})
			.collect()
	};
	Ok(super::mata_parser_stages::Mintermized { nfas, state_maps })
}

fn parse_nfa_sections(
	sections: &[Section<'_>],
	alphabet: Option<&mut Alphabet>,
) -> Result<Vec<Nfa>, ParseError> {
	let bit_sections: Vec<_> = sections
		.iter()
		.filter(|section| section.kind == "NFA-bits")
		.collect();
	let mut bit_automata = bitvector::build(&bit_sections)?.into_iter();
	with_symbols(alphabet, |symbols| {
		sections
			.iter()
			.enumerate()
			.map(|(index, section)| {
				match section.kind {
					"NFA" | "NFA-explicit" => explicit_nfa(section, symbols),
					"NFA-bits" => {
						let mut aut = bit_automata
							.next()
							.expect("one automaton per bit-vector section");
						rename_minterms(&mut aut, symbols).map(|()| aut)
					}
					kind => Err(ParseError::new(format!("unsupported NFA section @{kind}"))),
				}
				.map_err(|error| error.section(index))
			})
			.collect()
	})
}

/// Checks the syntax of `.mata` text for the staged NFT reader, as libmata's `parse_mf`. Construction checks the
/// sections, as libmata's `construct` does, so the stages together accept what [`parse_nfts`] accepts.
pub(super) fn parse_nft_staged(
	text: &str,
) -> Result<super::nft_parser_stages::ParsedInput, ParseError> {
	validate_sections(text)?;
	Ok(super::nft_parser_stages::ParsedInput {
		text: text.to_owned(),
	})
}

/// Constructs raw NFT sections with libmata's external state-map renaming.
pub(super) fn construct_nft_staged<S: BuildHasher>(
	parsed: &super::nft_parser_stages::ParsedInput,
	alphabet: Option<&mut Alphabet>,
	mut state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<super::nft_parser_stages::Constructed, ParseError> {
	let sections = sections(&parsed.text)?;
	let mut maps = state_maps
		.as_deref_mut()
		.map(|maps| maps.iter_mut().collect::<Vec<_>>());
	let result = with_symbols(alphabet, |symbols| {
		sections
			.iter()
			.enumerate()
			.map(|(index, section)| {
				let map = maps
					.as_mut()
					.and_then(|maps| maps.get_mut(index))
					.map(|map| &mut **map);
				match section.kind {
					"NFT" | "NFT-explicit" => explicit_nft_mapped(section, symbols, map),
					kind => Err(ParseError::new(format!("unsupported NFT section @{kind}"))),
				}
				.map_err(|error| error.section(index))
			})
			.collect::<Result<Vec<_>, _>>()
	})?;
	let (nfts, names): (Vec<Nft>, Vec<Vec<(State, String)>>) = result.into_iter().unzip();
	let state_maps = if let Some(maps) = state_maps.as_deref() {
		maps.iter()
			.map(|map| {
				map.iter()
					.map(|(name, &state)| (name.clone(), state))
					.collect()
			})
			.collect()
	} else {
		names
			.into_iter()
			.map(|local| {
				local
					.into_iter()
					.map(|(state, name)| (name, state))
					.collect()
			})
			.collect()
	};
	Ok(super::nft_parser_stages::Constructed { nfts, state_maps })
}

/// Reads the explicit NFT sections of a `.mata` document, retaining jumps and using one alphabet for every level.
/// Pass `None` for numeric symbols, or a shared alphabet to resolve names and record new ones.
///
/// # Errors
/// On invalid syntax, symbols, level assignments, or an unsupported section. The alphabet is unchanged on failure.
pub fn parse_nfts(text: &str, alphabet: Option<&mut Alphabet>) -> Result<Vec<Nft>, ParseError> {
	with_symbols(alphabet, |symbols| {
		sections(text)?
			.iter()
			.enumerate()
			.map(|(index, section)| {
				match section.kind {
					"NFT" | "NFT-explicit" => explicit_nft(section, symbols),
					kind => Err(ParseError::new(format!("unsupported NFT section @{kind}"))),
				}
				.map_err(|error| error.section(index))
			})
			.collect()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn general_explicit_nfa_uses_naming_and_boundary_formulas() {
		let mut alphabet = Alphabet::default();
		let [aut]: [Nfa; 1] = parse_nfas("@NFA-explicit # explicit\n%States-enum start waiting end\n%Alphabet-marked\n%Initial start | waiting\n%Final !start & !waiting\nstart aGO & end\nwaiting \"a # b\" end # comment\n", Some(&mut alphabet)).unwrap().try_into().unwrap();
		assert_eq!(aut.final_.len(), 1);
		assert!(aut.is_in_lang(&[alphabet.symbol("GO").unwrap()], true));
		assert!(aut.is_in_lang(&[alphabet.symbol("a # b").unwrap()], true));
		assert!(!aut.is_in_lang(&[], true));
	}

	#[test]
	fn fresh_names_respect_prebound_symbols_and_rollback_on_failure() {
		let mut alphabet = Alphabet::default();
		alphabet.bind("5", 1).unwrap();
		let text = "@NFA\r\n%Initial q0\r\n%Final q1\r\nq0 5 q1\r\nq0 \\\r\n 4 q1\r\nq0 00 q1\r\n";
		let parsed = parse_nfas(text, Some(&mut alphabet)).unwrap();
		assert_eq!(alphabet.symbol("4"), Some(4));
		assert_eq!(alphabet.symbol("00"), Some(5));
		assert_eq!(
			super::super::inclusion::used_symbols(&parsed[0].delta),
			[1, 4, 5]
		);
		assert!(parse_nfas("@NFA\nq0 new q1\n@NFT\n", Some(&mut alphabet)).is_err());
		assert_eq!(alphabet.symbol("new"), None);
		assert!(parse_nfas("@NFA\nq0 +2 q1\n", None).is_err());
		assert!(parse_nfas("@NFA\nq0 -2 q1\n", None).is_err());
	}

	#[test]
	fn numeric_fast_names_do_not_alias_other_spellings() {
		let aut = &parse_nfas(
			"@NFA\n%Initial q1\n%Final q4294967295\nq1 0 q01\nq01 1 q4294967295\n",
			None,
		)
		.unwrap()[0];
		assert!(aut.is_in_lang(&[0, 1], false));
		assert!(!aut.is_in_lang(&[1], false));
		assert_eq!(aut.num_states(), 3);
	}

	#[test]
	fn numeric_reader_preserves_late_finals_comments_and_duplicate_edges() {
		let aut = &parse_nfas(
			"# comment\r\n@NFA-explicit # header\r\n%Alphabet-auto\r\n%Initial q0\r\n\
			q0 0007 q1 # edge\r\nq0 7 q1\r\nq1 <eps> q2\r\n%Final q2\r\n",
			None,
		)
		.unwrap()[0];
		assert_eq!(aut.delta.num_transitions(), 2);
		assert!(aut.is_in_lang(&[7], true));
		assert!(!aut.is_in_lang(&[7], false));
		assert!(!aut.is_in_lang(&[], true));
	}

	#[test]
	fn nft_reader_retains_jump_and_rejects_bad_level_entries() {
		let mut alphabet = Alphabet::default();
		let parsed = parse_nfts("@NFT-explicit\n%Initial \"q 0\"\n%Levels \"q 0:0\" q1:1\n%LevelsNum 2\n\"q 0\" some q1\nq1 <dntcr> \"q 0\"\n%Final \"q 0\"\n", Some(&mut alphabet)).unwrap();
		let aut = &parsed[0];
		assert!(
			super::super::nft_word::is_in_lang(
				aut,
				&[vec![alphabet.symbol("some").unwrap()], vec![3]],
				crate::JumpMode::RepeatSymbol
			)
			.unwrap()
		);
		assert!(parse_nfts("@NFT\n%LevelsNum 4294967296\n", None).is_err());
		assert!(parse_nfts("@NFT\n%Levels s:2000 s:0\n", None).is_err());
		assert!(parse_nfts("@NFT\n%Initial s\n%Levels s:1\n", None).is_err());
	}
}
