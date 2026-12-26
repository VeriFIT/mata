//! Interval-NFT builders and the native `@NFT-intervals` reader/writer.

use std::collections::{BTreeMap, HashMap};

use crate::nfaintv::{Interval, NfaIntv};
use crate::nft::InvalidLevels;
use crate::nftintv::NftIntv;
use crate::ops::nft_builder;
use crate::ops::{push_hex, push_u32};
use crate::{DONT_CARE, EPSILON, Nfa, State, Symbol};

/// The section type of interval NFTs in `.mata`.
pub const TYPE_NFT_INTERVALS: &str = "NFT-intervals";
/// Optional caller-owned mapping of state names to IDs.
pub type NameStateMap = HashMap<String, State>;

/// Creates a one-level transducer accepting exactly `word`.
#[must_use]
pub fn create_single_word_nft(word: &[Symbol]) -> NftIntv {
	NftIntv::from_nft(&nft_builder::create_single_word_nft(word))
}

/// Creates the empty tuple over `num_levels` tapes.
#[must_use]
pub fn create_empty_string_nft(num_levels: usize) -> NftIntv {
	let mut result = NftIntv::with_states(1, num_levels);
	result.initial.insert(0);
	result.final_.insert(0);
	result
}

/// Creates sigma star as one level-zero `DONT_CARE` jump.
#[must_use]
pub fn create_sigma_star_nft(num_levels: usize) -> NftIntv {
	let mut result = create_empty_string_nft(num_levels);
	result.add_transition(0, Interval::singleton(DONT_CARE), 0);
	result
}

/// Creates sigma star of correlated identities over `alphabet`.
///
/// # Panics
/// When an interval contains `DONT_CARE` or `EPSILON`.
#[must_use]
pub fn create_sigma_star_nft_with_intervals(alphabet: &[Interval], num_levels: usize) -> NftIntv {
	let mut result = create_empty_string_nft(num_levels);
	for &interval in alphabet {
		assert!(
			interval.hi < DONT_CARE,
			"an identity alphabet cannot contain DONT_CARE or EPSILON"
		);
		result.add_transition(0, interval, 0);
	}
	result
}

/// Builds an NFT from an explicit NFA whose original states remain on level zero.
#[must_use]
pub fn from_nfa_with_levels_zero(
	nfa: &Nfa,
	num_levels: usize,
	explicit_transitions: bool,
	next_levels_symbol: Option<Symbol>,
) -> NftIntv {
	NftIntv::from_nft(&nft_builder::from_nfa_with_levels_zero(
		nfa,
		num_levels,
		explicit_transitions,
		next_levels_symbol,
	))
}

/// Interval-NFA overload of [`from_nfa_with_levels_zero`].
#[must_use]
pub fn from_nfa_intv_with_levels_zero(
	nfa: &NfaIntv,
	num_levels: usize,
	explicit_transitions: bool,
	next_levels_symbol: Option<Symbol>,
) -> NftIntv {
	from_nfa_with_levels_zero(
		&nfa.to_nfa(),
		num_levels,
		explicit_transitions,
		next_levels_symbol,
	)
}

/// Assigns NFA states to levels by distance from an initial state.
///
/// # Errors
/// When a state is reached on two levels or a final state is not level zero.
pub fn from_nfa_with_levels_advancing(
	nfa: Nfa,
	num_levels: usize,
) -> Result<NftIntv, InvalidLevels> {
	Ok(NftIntv::from_nft(
		&nft_builder::from_nfa_with_levels_advancing(nfa, num_levels)?,
	))
}

/// Interval-NFA overload of [`from_nfa_with_levels_advancing`].
///
/// # Errors
/// When a state is reached on two levels or a final state is not level zero.
pub fn from_nfa_intv_with_levels_advancing(
	nfa: &NfaIntv,
	num_levels: usize,
) -> Result<NftIntv, InvalidLevels> {
	from_nfa_with_levels_advancing(nfa.to_nfa(), num_levels)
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

/// The canonical native interval section. Every transition keeps its levels implicit in its endpoints.
#[must_use]
pub fn print_to_mata(aut: &NftIntv) -> String {
	let mut out = String::with_capacity(
		16usize
			.saturating_mul(aut.delta.num_transitions())
			.saturating_add(64),
	);
	out.push_str("@NFT-intervals\n%Alphabet-utf\n");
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
	if !aut.levels.is_empty() {
		out.push_str("%Levels");
		for state in 0..aut.num_states() as State {
			out.push_str(" q");
			push_u32(&mut out, state);
			out.push(':');
			push_u32(&mut out, aut.levels.get(state));
		}
		out.push('\n');
	}
	out.push_str("%LevelsNum ");
	push_u32(&mut out, aut.levels.num_levels as u32);
	out.push('\n');
	for (source, post) in aut.delta.posts().iter().enumerate() {
		for entry in post {
			for &target in &entry.targets {
				out.push('q');
				push_u32(&mut out, source as u32);
				out.push(' ');
				if entry.interval == Interval::singleton(EPSILON) {
					out.push_str("<eps>");
				} else if entry.interval == Interval::singleton(DONT_CARE) {
					out.push_str("<dntcr>");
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

/// Parses one `@NFT-intervals` section, including character classes and `|`-joined labels.
#[must_use]
pub fn parse_from_mata(input: &str) -> Option<NftIntv> {
	parse_from_mata_with_state_map(input, None)
}

/// Parses a native section while retaining or supplying caller state IDs.
///
/// # Panics
/// When a declared level is outside `LevelsNum` or a state ID is the reserved sentinel.
#[must_use]
pub fn parse_from_mata_with_state_map(
	input: &str,
	state_map: Option<&mut NameStateMap>,
) -> Option<NftIntv> {
	let joined = crate::ops::nft_parser::join_continued_lines(input);
	let mut lines = joined.lines().filter_map(|line| {
		let line = line.trim();
		(!line.is_empty() && !line.starts_with('#')).then_some(line)
	});
	if lines.next()? != "@NFT-intervals" {
		return None;
	}
	let mut initial = Vec::new();
	let mut final_ = Vec::new();
	let mut levels = Vec::new();
	let mut num_levels = None;
	let mut transitions = Vec::new();
	for line in lines {
		let tokens = tokenize(line)?;
		let Some(first) = tokens.first() else {
			continue;
		};
		if let Some(key) = first.strip_prefix('%') {
			let values = &tokens[1..];
			match key {
				"Initial" => initial.extend_from_slice(values),
				"Final" => final_.extend_from_slice(values),
				"Levels" => levels.extend_from_slice(values),
				"LevelsNum" if values.len() == 1 && num_levels.is_none() => {
					num_levels = Some(values[0].clone());
				}
				"LevelsNum" => return None,
				_ => {}
			}
		} else {
			if tokens.len() < 3 || tokens.len() % 2 == 0 {
				return None;
			}
			transitions.push(tokens);
		}
	}
	let num_levels = match num_levels {
		Some(value) => value.parse().ok()?,
		None => 2,
	};
	if num_levels == 0 {
		return None;
	}
	let mut aut = NftIntv::new(num_levels);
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
	for entry in levels {
		let (name, level) = entry.split_once(':')?;
		if level.contains(':') {
			return None;
		}
		let state = get_state(&mut aut, names, name);
		aut.levels.set(state, level.parse().ok()?);
	}
	for line in transitions {
		let source = get_state(&mut aut, names, &line[0]);
		let target = get_state(&mut aut, names, line.last().expect("nonempty"));
		let mut intervals = Vec::new();
		let mut index = 1;
		while index + 1 < line.len() {
			if index > 1 && line[index - 1] != "|" {
				return None;
			}
			LabelReader::new(&line[index]).read(&mut intervals)?;
			index += 2;
		}
		for interval in intervals {
			aut.add_transition(source, interval, target);
		}
	}
	Some(aut)
}

/// Preloaded names keep their states; new names take the first free state at the current end.
fn get_state(aut: &mut NftIntv, names: &mut NameStateMap, name: &str) -> State {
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

fn tokenize(line: &str) -> Option<Vec<String>> {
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
			} else if ch == '"' {
				quoted = true;
			} else {
				token.push(ch);
			}
		}
		if quoted {
			return None;
		}
		tokens.push(token);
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
		if self.label == "<dntcr>" {
			intervals.push(Interval::singleton(DONT_CARE));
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
	} else if symbol == DONT_CARE {
		out.push_str("<dntcr>");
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

/// Prints native intervals and state levels as Graphviz DOT.
#[must_use]
pub fn print_to_dot(
	aut: &NftIntv,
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
	let mut drawn = vec![false; aut.num_states().max(aut.levels.len())];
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
				let intervals = edges.entry(target).or_default();
				// libmata joins contiguous ordinary intervals of one edge before labelling it.
				if let Some(last) = intervals.last_mut()
					&& last.hi < DONT_CARE
					&& entry.interval.lo < DONT_CARE
					&& u64::from(last.hi) + 1 == u64::from(entry.interval.lo)
				{
					last.hi = entry.interval.hi;
				} else {
					intervals.push(entry.interval);
				}
			}
		}
		for (target, intervals) in edges {
			push_u32(&mut out, source as u32);
			out.push_str(" -> ");
			push_u32(&mut out, target);
			if max_label_length == 0 {
				out.push_str(";\n");
				continue;
			}
			let mut label = String::new();
			for (index, interval) in intervals.iter().enumerate() {
				if index != 0 {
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
	out.push_str("node [shape=none, label=\"\"];\nforcelabels=true;\n");
	for (state, &level) in aut.levels.levels.iter().enumerate() {
		push_u32(&mut out, state as u32);
		out.push_str(" [label=\"");
		push_u32(&mut out, state as u32);
		out.push(':');
		push_u32(&mut out, level);
		out.push_str("\"];\n");
	}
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{JumpMode, Levels};

	#[test]
	fn native_print_parse_round_trip_preserves_jumps_and_specials() {
		let mut aut = create_empty_string_nft(2);
		aut.add_transition(0, Interval::new(1, 3), 0);
		let inner = aut.add_state_with_level(1);
		let target = aut.add_state();
		aut.add_transition(0, Interval::singleton(DONT_CARE), inner);
		aut.add_transition(inner, Interval::singleton(EPSILON), target);
		let printed = print_to_mata(&aut);
		let parsed = parse_from_mata(&printed).expect("native section parses");
		assert!(parsed.is_identical(&aut), "{printed}");
		assert!(parsed.contains_jump_transitions());
		assert!(
			parsed
				.is_in_lang_by_levels(&[vec![2], vec![2]], false, JumpMode::RepeatSymbol, true)
				.unwrap()
		);
		assert!(
			!parsed
				.is_in_lang_by_levels(&[vec![2], vec![3]], false, JumpMode::RepeatSymbol, true)
				.unwrap()
		);
	}

	#[test]
	fn printer_writes_levels_and_lowercase_hex_intervals() {
		let mut aut = NftIntv::with_states(2, 2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.levels.set(1, 1);
		aut.add_transition(0, Interval::new(0x80, 0xaf), 1);
		assert_eq!(
			print_to_mata(&aut),
			"@NFT-intervals\n%Alphabet-utf\n%Initial q0\n%Final q1\n%Levels q0:0 q1:1\n%LevelsNum 2\nq0 [\\u{80}-\\u{af}] q1\n"
		);
	}

	#[test]
	fn dot_writes_non_ascii_intervals_and_levels_without_formatting() {
		let mut aut = NftIntv::with_states(2, 2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.levels.set(1, 1);
		aut.add_transition(0, Interval::new(0x80, 0xaf), 1);
		assert_eq!(
			print_to_dot(&aut, true, true, -1),
			"digraph finiteAutomaton {\nnode [shape=circle];\n1 [shape=doublecircle];\n0 -> 1 [label=\"[<128>-<175>]\"];\nnode [shape=none, label=\"\"];\nforcelabels=true;\n0 [label=\"0:0\"];\n1 [label=\"1:1\"];\ni0 -> 0;\n}\n"
		);
	}

	#[test]
	fn parser_reads_disjunction_negation_unicode_and_quoted_names() {
		let aut = parse_from_mata(
			"@NFT-intervals\n%Initial \"q 0\"\n%Final q1\n%LevelsNum 1\n\"q 0\" [a-c] | [^x-z] | \\u{3bb} q1\n",
		)
		.expect("classes parse");
		assert_eq!(aut.num_states(), 2);
		assert!(aut.delta.state_post(0).find(u32::from(b'b')).is_some());
		assert!(aut.delta.state_post(0).find(u32::from(b'w')).is_some());
		assert!(aut.delta.state_post(0).find(u32::from(b'y')).is_none());
		assert!(aut.delta.state_post(0).find(0x3bb).is_some());
	}

	#[test]
	fn tokenizer_preserves_backslashes_before_arbitrary_characters() {
		let mut names = NameStateMap::new();
		let aut = parse_from_mata_with_state_map(
			"@NFT-intervals\n%Initial \"q\\x\"\n%Final \"q\\x\"\n%LevelsNum 1\n",
			Some(&mut names),
		)
		.expect("backslash in a quoted state name is preserved");
		assert_eq!(aut.num_states(), 1);
		assert!(aut.initial.contains(0) && aut.final_.contains(0));
		assert!(names.contains_key(r"q\x"));
	}

	#[test]
	fn dot_includes_states_present_only_in_levels() {
		let aut = NftIntv::with_levels(Levels::filled(2, 2, 0));
		assert_eq!(aut.num_states(), 0);
		let dot = print_to_dot(&aut, false, false, -1);
		assert!(dot.contains("0 [shape=circle];"), "{dot}");
		assert!(dot.contains("1 [shape=circle];"), "{dot}");
		assert!(dot.contains("0 [label=\"0:0\"];"), "{dot}");
		assert!(dot.contains("1 [label=\"1:0\"];"), "{dot}");
	}

	#[test]
	fn decimal_formatter_handles_zero_and_u32_max() {
		for value in [0, 1, 9, 10, 999, 1_000, u32::MAX] {
			let mut out = String::new();
			push_u32(&mut out, value);
			assert_eq!(out, value.to_string());
		}
	}

	#[test]
	fn hexadecimal_formatter_handles_digit_boundaries() {
		for value in [0, 1, 0xf, 0x10, 0xff, 0x100, 0x10_ffff, u32::MAX] {
			let mut out = String::from("x");
			push_hex(&mut out, value);
			assert_eq!(out, format!("x{value:x}"));
		}
	}
}
