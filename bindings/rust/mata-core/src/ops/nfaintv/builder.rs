//! Interval-NFA builders and the native `@NFA-intervals` reader/writer.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::nfaintv::{DONT_CARE, Interval, NfaIntv};
use crate::ops::builder::{self, InvalidRandomParameters};
use crate::ops::regex::re2::{self, Re2Error, Re2Options};
use crate::ops::{push_hex, push_u32};
use crate::{EPSILON, State, Symbol};

/// The section type of interval NFAs in `.mata`.
pub const TYPE_NFA_INTERVALS: &str = "NFA-intervals";
/// Optional caller-owned mapping of state names to IDs.
pub type NameStateMap = HashMap<String, State>;

/// Creates an automaton accepting only `word`.
#[must_use]
pub fn create_single_word_nfa(word: &[Symbol]) -> NfaIntv {
	let mut aut = NfaIntv::with_states(word.len() + 1);
	aut.initial.insert(0);
	aut.final_.insert(word.len() as State);
	for (state, &symbol) in word.iter().enumerate() {
		aut.add_symbol_transition(state as State, symbol, state as State + 1);
	}
	aut
}

/// Creates an automaton accepting only the empty word.
#[must_use]
pub fn create_empty_string_nfa() -> NfaIntv {
	let mut aut = NfaIntv::with_states(1);
	aut.initial.insert(0);
	aut.final_.insert(0);
	aut
}

/// Creates an automaton accepting every word over `alphabet`.
#[must_use]
pub fn create_sigma_star_nfa(alphabet: &[Interval]) -> NfaIntv {
	let mut aut = create_empty_string_nfa();
	for &interval in alphabet {
		aut.add_transition(0, interval, 0);
	}
	aut
}

/// Creates the same random automaton as the explicit builder, then merges equal-target symbol runs.
///
/// # Errors
/// When the random-generator parameters are invalid.
pub fn create_random_nfa_tabakov_vardi(
	num_states: usize,
	alphabet_size: usize,
	states_transitions_ratio_per_symbol: f64,
	final_state_density: f64,
	seed: u32,
) -> Result<NfaIntv, InvalidRandomParameters> {
	builder::create_random_nfa_tabakov_vardi(
		num_states,
		alphabet_size,
		states_transitions_ratio_per_symbol,
		final_state_density,
		seed,
	)
	.map(|aut| NfaIntv::from_nfa(&aut))
}

/// Creates an interval NFA from a regular expression.
///
/// # Errors
/// When RE2 rejects the expression or its program exceeds the memory budget.
pub fn create_from_regex(regex: &str, reduce: bool) -> Result<NfaIntv, Re2Error> {
	re2::create_from_regex(regex.as_bytes(), reduce).map(|aut| NfaIntv::from_nfa(&aut))
}

/// Creates an interval NFA with explicit RE2 options; its only epsilon label is [`EPSILON`].
///
/// # Errors
/// When RE2 rejects the expression or its program exceeds the memory budget.
pub fn create_from_regex_with_options(
	regex: &str,
	options: &Re2Options,
) -> Result<NfaIntv, Re2Error> {
	re2::create_nfa(
		regex.as_bytes(),
		&Re2Options {
			epsilon: EPSILON,
			..*options
		},
	)
	.map(|aut| NfaIntv::from_nfa(&aut))
}

fn write_letter(out: &mut String, symbol: Symbol) {
	if symbol < 128 && (symbol as u8).is_ascii_alphanumeric() {
		out.push(char::from(symbol as u8));
	} else {
		out.push_str("\\u{");
		push_hex(out, symbol);
		out.push('}');
	}
}

/// The canonical native interval section.
#[must_use]
pub fn print_to_mata(aut: &NfaIntv) -> String {
	let mut out = String::with_capacity(
		16usize
			.saturating_mul(aut.delta.num_transitions())
			.saturating_add(64),
	);
	out.push_str("@NFA-intervals\n%Alphabet-utf\n");
	if !aut.initial.is_empty() {
		out.push_str("%Initial");
		for state in &aut.initial {
			out.push_str(" q");
			push_u32(&mut out, state);
		}
		out.push('\n');
	}
	if !aut.final_.is_empty() {
		out.push_str("%Final");
		for state in &aut.final_ {
			out.push_str(" q");
			push_u32(&mut out, state);
		}
		out.push('\n');
	}
	for (source, post) in aut.delta.posts().iter().enumerate() {
		for entry in post {
			for &target in &entry.targets {
				out.push('q');
				push_u32(&mut out, source as u32);
				out.push(' ');
				if entry.interval == Interval::singleton(EPSILON) {
					out.push_str("<eps>");
				} else {
					out.push('[');
					write_letter(&mut out, entry.interval.lo);
					if entry.interval.lo != entry.interval.hi {
						out.push('-');
						write_letter(&mut out, entry.interval.hi);
					}
					out.push(']');
				}
				out.push_str(" q");
				push_u32(&mut out, target);
				out.push('\n');
			}
		}
	}
	out
}

/// Parses one `@NFA-intervals` section, including character classes and `|`-joined labels.
#[must_use]
pub fn parse_from_mata(input: &str) -> Option<NfaIntv> {
	parse_from_mata_with_state_map(input, None)
}

/// Parses a native section while retaining or supplying caller state IDs.
#[must_use]
pub fn parse_from_mata_with_state_map(
	input: &str,
	state_map: Option<&mut NameStateMap>,
) -> Option<NfaIntv> {
	let joined = crate::ops::nft_parser::join_continued_lines(input);
	let mut lines = joined.lines().filter_map(|line| {
		let line = line.trim();
		(!line.is_empty() && !line.starts_with('#')).then_some(line)
	});
	if lines.next()? != "@NFA-intervals" {
		return None;
	}
	let mut initial = Vec::new();
	let mut final_ = Vec::new();
	let mut transitions = Vec::new();
	for line in lines {
		let tokens = tokenize(line)?;
		let Some((first, _)) = tokens.first() else {
			continue;
		};
		if let Some(key) = first.strip_prefix('%') {
			match key {
				"Initial" => initial.extend(tokens.into_iter().skip(1).map(|(name, _)| name)),
				"Final" => final_.extend(tokens.into_iter().skip(1).map(|(name, _)| name)),
				_ => {}
			}
		} else {
			if tokens.len() < 3 || tokens.len() % 2 == 0 {
				return None;
			}
			transitions.push(tokens);
		}
	}
	let mut aut = NfaIntv::new();
	let mut local = NameStateMap::new();
	let names = match state_map {
		Some(names) => names,
		None => &mut local,
	};
	for name in initial {
		let state = get_state(&mut aut, names, &name);
		aut.initial.insert(state);
	}
	for name in final_ {
		let state = get_state(&mut aut, names, &name);
		aut.final_.insert(state);
	}
	for line in transitions {
		let source = get_state(&mut aut, names, &line[0].0);
		let mut intervals = Vec::new();
		let mut index = 1;
		while index + 1 < line.len() {
			if index > 1 && (line[index - 1].1 || line[index - 1].0 != "|") {
				return None;
			}
			if !line[index].1 && line[index].0.len() == 1 && "&|!()".contains(&line[index].0) {
				return None;
			}
			LabelReader::new(&line[index].0).read(&mut intervals)?;
			index += 2;
		}
		let (target_name, _) = line.last()?;
		let target = get_state(&mut aut, names, target_name);
		for interval in intervals {
			aut.add_transition(source, interval, target);
		}
	}
	Some(aut)
}

/// Preloaded names keep their states; new names take the first free state at the current end.
fn get_state(aut: &mut NfaIntv, names: &mut NameStateMap, name: &str) -> State {
	if let Some(&state) = names.get(name) {
		return aut.add_state_at(state);
	}
	let mut state = aut.num_states() as State;
	while names.values().any(|&used| used == state) {
		state += 1;
	}
	names.insert(name.to_owned(), state);
	aut.add_state_at(state)
}

/// Tokens retain whether they were quoted, since a quoted `|` is a label and an unquoted one a separator.
fn tokenize(line: &str) -> Option<Vec<(String, bool)>> {
	let mut tokens = Vec::new();
	let mut chars = line.char_indices().peekable();
	while chars.peek().is_some() {
		while chars.peek().is_some_and(|(_, ch)| ch.is_whitespace()) {
			chars.next();
		}
		if chars.peek().is_none() {
			break;
		}
		let mut token = String::new();
		let mut quoted = false;
		let mut was_quoted = false;
		while let Some((_, ch)) = chars.next() {
			if quoted {
				match ch {
					'"' => quoted = false,
					'\\' => {
						let (_, escaped) = chars.next()?;
						if escaped == '"' {
							token.push('"');
						} else {
							token.push('\\');
							token.push(escaped);
						}
					}
					_ => token.push(ch),
				}
			} else if ch.is_whitespace() {
				break;
			} else if ch == '#' {
				if !token.is_empty() {
					tokens.push((token, was_quoted));
				}
				return Some(tokens);
			} else if ch == '"' {
				quoted = true;
				was_quoted = true;
			} else {
				token.push(ch);
			}
		}
		if quoted {
			return None;
		}
		tokens.push((token, was_quoted));
	}
	Some(tokens)
}

struct LabelReader<'a> {
	label: &'a str,
	pos: usize,
}

impl<'a> LabelReader<'a> {
	fn new(label: &'a str) -> Self {
		let label = label
			.strip_prefix('"')
			.and_then(|label| label.strip_suffix('"'))
			.unwrap_or(label);
		Self { label, pos: 0 }
	}

	fn read(mut self, intervals: &mut Vec<Interval>) -> Option<()> {
		if self.label == "<eps>" {
			intervals.push(Interval::singleton(EPSILON));
			return Some(());
		}
		if self.label.is_empty() {
			return None;
		}
		if !self.label.starts_with('[') {
			let symbol = self.letter(false)?;
			if self.pos != self.label.len() {
				return None;
			}
			intervals.push(Interval::singleton(symbol));
			return Some(());
		}
		self.pos += 1;
		let negated = self.label[self.pos..].starts_with('^');
		if negated {
			self.pos += 1;
		}
		let mut items = Vec::new();
		loop {
			let rest = &self.label[self.pos..];
			if rest.is_empty() {
				return None;
			}
			if rest.starts_with(']') {
				break;
			}
			let lo = self.letter(true)?;
			let mut hi = lo;
			if self.label[self.pos..].starts_with('-') {
				self.pos += 1;
				if self.pos == self.label.len() || self.label[self.pos..].starts_with(']') {
					return None;
				}
				hi = self.letter(true)?;
				if hi < lo {
					return None;
				}
			}
			items.push(Interval::new(lo, hi));
		}
		self.pos += 1;
		if self.pos != self.label.len() {
			return None;
		}
		if !negated {
			intervals.extend(items);
			return Some(());
		}
		items.sort_unstable();
		let mut next = 0u64;
		for item in items {
			if u64::from(item.lo) > next {
				intervals.push(Interval::new(next as Symbol, item.lo - 1));
			}
			next = next.max(u64::from(item.hi) + 1);
		}
		if next <= u64::from(DONT_CARE) {
			intervals.push(Interval::new(next as Symbol, DONT_CARE));
		}
		Some(())
	}

	fn letter(&mut self, in_class: bool) -> Option<Symbol> {
		let rest = &self.label[self.pos..];
		if rest.starts_with("\\u{") {
			self.pos += 3;
			let end = self.label[self.pos..].find('}')? + self.pos;
			let value = Symbol::from_str_radix(&self.label[self.pos..end], 16).ok()?;
			if value == EPSILON {
				return None;
			}
			self.pos = end + 1;
			return Some(value);
		}
		if rest.starts_with("\\min") {
			self.pos += 4;
			return Some(0);
		}
		if rest.starts_with("\\max") {
			self.pos += 4;
			return Some(DONT_CARE);
		}
		if rest.starts_with('\\') {
			self.pos += 1;
		} else {
			let ch = rest.chars().next()?;
			if ch == '"' || (in_class && ch == '-') {
				return None;
			}
		}
		let ch = self.label[self.pos..].chars().next()?;
		self.pos += ch.len_utf8();
		Some(ch as Symbol)
	}
}

fn push_dot_symbol(out: &mut String, symbol: Symbol, decode_ascii: bool) {
	if symbol == EPSILON {
		out.push_str("<eps>");
	} else if decode_ascii && (33..127).contains(&symbol) {
		if symbol == u32::from(b'"') || symbol == u32::from(b'\\') {
			out.push('\\');
		}
		out.push(char::from(symbol as u8));
	} else if decode_ascii {
		out.push('<');
		push_u32(out, symbol);
		out.push('>');
	} else {
		push_u32(out, symbol);
	}
}

/// Prints native intervals as Graphviz DOT.
#[must_use]
pub fn print_to_dot(
	aut: &NfaIntv,
	decode_ascii: bool,
	use_intervals: bool,
	max_label_length: i32,
) -> String {
	let mut out = String::with_capacity(
		16usize
			.saturating_mul(aut.delta.num_transitions())
			.saturating_add(16usize.saturating_mul(aut.num_states()))
			.saturating_add(64),
	);
	out.push_str("digraph finiteAutomaton {\nnode [shape=circle];\n");
	let mut drawn = vec![false; aut.num_states()];
	for state in &aut.final_ {
		drawn[state as usize] = true;
		push_u32(&mut out, state);
		out.push_str(" [shape=doublecircle];\n");
	}
	for (source, post) in aut.delta.posts().iter().enumerate() {
		let mut edges: BTreeMap<State, Vec<Interval>> = BTreeMap::new();
		for entry in post {
			drawn[source] = true;
			for &target in &entry.targets {
				drawn[target as usize] = true;
				edges.entry(target).or_default().push(entry.interval);
			}
		}
		for (target, intervals) in edges {
			let mut merged: Vec<Interval> = Vec::with_capacity(intervals.len());
			for interval in intervals {
				if let Some(last) = merged.last_mut()
					&& !interval.is_epsilon()
					&& u64::from(last.hi) + 1 == u64::from(interval.lo)
				{
					last.hi = interval.hi;
				} else {
					merged.push(interval);
				}
			}
			push_u32(&mut out, source as u32);
			out.push_str(" -> ");
			push_u32(&mut out, target);
			if max_label_length == 0 {
				out.push_str(";\n");
				continue;
			}
			let mut label = String::new();
			for interval in merged {
				if !label.is_empty() {
					label.push(',');
				}
				if use_intervals && interval.size() == 2 {
					push_dot_symbol(&mut label, interval.lo, decode_ascii);
					label.push(',');
					push_dot_symbol(&mut label, interval.hi, decode_ascii);
				} else if interval.lo == interval.hi {
					push_dot_symbol(&mut label, interval.lo, decode_ascii);
				} else {
					label.push('[');
					push_dot_symbol(&mut label, interval.lo, decode_ascii);
					label.push('-');
					push_dot_symbol(&mut label, interval.hi, decode_ascii);
					label.push(']');
				}
			}
			out.push_str(" [label=\"");
			if let Ok(max) = usize::try_from(max_label_length)
				&& label.len() > max
			{
				out.push_str(&label[..max]);
				out.push_str("...\", tooltip=\"");
				out.push_str(&label.replace('<', "&lt;").replace('>', "&gt;"));
			} else {
				out.push_str(&label);
			}
			out.push_str("\"];\n");
		}
	}
	for (state, &is_drawn) in drawn.iter().enumerate() {
		if !is_drawn {
			push_u32(&mut out, state as u32);
			out.push_str(" [shape=circle];\n");
		}
	}
	out.push_str("node [shape=none, label=\"\"];\n");
	for state in &aut.initial {
		out.push('i');
		push_u32(&mut out, state);
		out.push_str(" -> ");
		push_u32(&mut out, state);
		out.push_str(";\n");
	}
	out.push_str("}\n");
	out
}

/// An ordinary label above 255 cannot be decoded as a UTF-8 byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SymbolNotByte(pub Symbol);

impl fmt::Display for SymbolNotByte {
	fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(out, "decode_utf8: symbol {} is not a byte", self.0)
	}
}

impl std::error::Error for SymbolNotByte {}

/// Decodes byte transitions as UTF-8, rejecting ordinary intervals containing a non-byte.
///
/// # Errors
/// When an ordinary interval contains a symbol above 255.
pub fn decode_utf8(aut: &NfaIntv) -> Result<NfaIntv, SymbolNotByte> {
	for entry in aut.delta.posts().iter().flatten() {
		if !entry.interval.is_epsilon() && entry.interval.hi > 0xff {
			return Err(SymbolNotByte(entry.interval.hi));
		}
	}
	Ok(NfaIntv::from_nfa(&aut.to_nfa().decode_utf8()))
}

impl NfaIntv {
	/// The canonical `@NFA-intervals` representation.
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		print_to_mata(self)
	}

	/// Graphviz DOT with native interval labels.
	#[must_use]
	pub fn print_to_dot(
		&self,
		decode_ascii: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> String {
		print_to_dot(self, decode_ascii, use_intervals, max_label_length)
	}

	/// Decodes byte transitions as UTF-8.
	///
	/// # Errors
	/// When an ordinary interval contains a symbol above 255.
	pub fn decode_utf8(&self) -> Result<Self, SymbolNotByte> {
		decode_utf8(self)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn native_print_parse_round_trip_and_negated_classes() {
		let mut aut = create_sigma_star_nfa(&[Interval::new(1, 3)]);
		aut.add_transition(0, Interval::singleton(EPSILON), 1);
		let printed = print_to_mata(&aut);
		let parsed = parse_from_mata(&printed).expect("native section parses");
		assert!(parsed.is_identical(&aut), "{printed}");
		let negated = parse_from_mata("@NFA-intervals\n%Initial q0\n%Final q1\nq0 [^a-c] q1\n")
			.expect("negated class parses");
		assert!(negated.delta.contains(0, 0, 1));
		assert!(negated.delta.contains(0, DONT_CARE, 1));
		assert!(!negated.delta.contains(0, u32::from(b'b'), 1));
	}

	#[test]
	fn printer_writes_decimal_states_and_lowercase_hex_intervals() {
		let mut aut = NfaIntv::with_states(12);
		aut.initial.insert(10);
		aut.final_.insert(11);
		aut.add_transition(10, Interval::new(0x80, 0xaf), 11);
		assert_eq!(
			print_to_mata(&aut),
			"@NFA-intervals\n%Alphabet-utf\n%Initial q10\n%Final q11\nq10 [\\u{80}-\\u{af}] q11\n"
		);
	}

	#[test]
	fn dot_writes_non_ascii_intervals_without_formatting() {
		let mut aut = NfaIntv::with_states(2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.add_transition(0, Interval::new(0x80, 0xaf), 1);
		assert_eq!(
			print_to_dot(&aut, true, true, -1),
			"digraph finiteAutomaton {\nnode [shape=circle];\n1 [shape=doublecircle];\n0 -> 1 [label=\"[<128>-<175>]\"];\nnode [shape=none, label=\"\"];\ni0 -> 0;\n}\n"
		);
	}
}
