//! The numeric-symbol explicit `.mata` reader (libmata's `nft::builder::parse_explicit_from_mata`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, BuildHasherDefault};

use super::mata_parser::NewStates;
use super::nft_alphabet::NameHasher;
use crate::{DONT_CARE, EPSILON, Level, Nft, State, Symbol};

/// `input` with backslash-newline continuations removed; borrowed when there is no backslash.
pub(crate) fn join_continued_lines(input: &str) -> Cow<'_, str> {
	if input.contains('\\') {
		Cow::Owned(input.replace("\\\r\n", "").replace("\\\n", ""))
	} else {
		Cow::Borrowed(input)
	}
}

/// Splits `line` into `tokens` (cleared first) at white space. Quotes group a name with white space, where
/// `\"` and `\\` escape; outside quotes, `&|!()@` are rejected. Only tokens with quotes are copied.
pub(crate) fn tokenize<'a>(line: &'a str, tokens: &mut Vec<Cow<'a, str>>) -> Option<()> {
	const FORBIDDEN: [char; 6] = ['&', '|', '!', '(', ')', '@'];
	tokens.clear();
	let mut rest = line;
	loop {
		rest = rest.trim_start();
		if rest.is_empty() {
			return Some(());
		}
		let end = rest
			.find(|ch: char| ch.is_whitespace() || ch == '"')
			.unwrap_or(rest.len());
		let plain = &rest[..end];
		if plain.contains(FORBIDDEN) {
			return None;
		}
		if !rest[end..].starts_with('"') {
			tokens.push(Cow::Borrowed(plain));
			rest = &rest[end..];
			continue;
		}
		let mut token = String::from(plain);
		let quoted_part = &rest[end..];
		let mut consumed = quoted_part.len();
		let mut quoted = false;
		let mut chars = quoted_part.char_indices();
		while let Some((at, ch)) = chars.next() {
			if quoted {
				match ch {
					'"' => quoted = false,
					'\\' => {
						let (_, escaped) = chars.next()?;
						if escaped != '"' && escaped != '\\' {
							return None;
						}
						token.push(escaped);
					}
					_ => token.push(ch),
				}
			} else if ch.is_whitespace() {
				consumed = at;
				break;
			} else if ch == '"' {
				quoted = true;
			} else {
				if FORBIDDEN.contains(&ch) {
					return None;
				}
				token.push(ch);
			}
		}
		if quoted {
			return None;
		}
		tokens.push(Cow::Owned(token));
		rest = &quoted_part[consumed..];
	}
}

fn plain_level(text: &str) -> Option<Level> {
	if text.is_empty()
		|| !text.bytes().all(|ch| ch.is_ascii_digit())
		|| (text.starts_with('0') && text.len() > 1)
	{
		return None;
	}
	text.parse().ok()
}

fn symbol(text: &str) -> Option<Symbol> {
	match text {
		"<eps>" => Some(EPSILON),
		"<dntcr>" => Some(DONT_CARE),
		_ if !text.is_empty() && text.bytes().all(|ch| ch.is_ascii_digit()) => text.parse().ok(),
		_ => None,
	}
}

fn get_state<S: BuildHasher>(
	aut: &mut Nft,
	names: &mut HashMap<String, State, S>,
	new_states: &mut NewStates,
	name: &str,
) -> State {
	if let Some(&state) = names.get(name) {
		return aut.add_state_at(state);
	}
	let state = new_states.next(aut.num_states() as State);
	aut.add_state_at(state);
	names.insert(name.to_owned(), state);
	state
}

pub(crate) fn next_content_line<'a>(lines: &mut impl Iterator<Item = &'a str>) -> Option<&'a str> {
	lines.find_map(|line| {
		let line = line.trim();
		(!line.is_empty() && !line.starts_with('#')).then_some(line)
	})
}

/// Reads one `@NFT` or `@NFT-explicit` section with numeric symbols and plain state/symbol names.
/// Returns `None` for input outside that subset or malformed input.
#[must_use]
pub fn parse_explicit_from_mata(input: &str) -> Option<Nft> {
	parse_explicit_with_map(
		input,
		&mut HashMap::<String, State, BuildHasherDefault<NameHasher>>::default(),
	)
}

/// Reads one explicit numeric NFT section through the caller's state-name map.
///
/// Prebound names retain their states, and fresh names skip every prebound state. The map is extended only after
/// the complete input has been validated, so a parse failure leaves it unchanged.
#[must_use]
pub fn parse_explicit_from_mata_with_map<S: BuildHasher>(
	input: &str,
	state_map: &mut HashMap<String, State, S>,
) -> Option<Nft> {
	parse_explicit_with_map(input, state_map)
}

fn parse_explicit_with_map<S: BuildHasher>(
	input: &str,
	names: &mut HashMap<String, State, S>,
) -> Option<Nft> {
	let joined = join_continued_lines(input);
	let mut lines = joined.lines();
	let section = next_content_line(&mut lines)?;
	if section != "@NFT" && section != "@NFT-explicit" {
		return None;
	}
	let mut initial = Vec::new();
	let mut final_ = Vec::new();
	let mut levels = Vec::new();
	let mut num_levels: Option<Vec<Cow<'_, str>>> = None;
	let mut transitions = Vec::new();
	let mut in_body = false;
	let mut tokens = Vec::new();
	while let Some(line) = next_content_line(&mut lines) {
		tokenize(line, &mut tokens)?;
		let Some(first) = tokens.first() else {
			continue;
		};
		if let Some(key) = first.strip_prefix('%') {
			let values = &tokens[1..];
			let destination = match key {
				"Initial" => &mut initial,
				"Final" => &mut final_,
				"Levels" => &mut levels,
				"LevelsNum" => {
					let levels_num = num_levels.get_or_insert_with(Vec::new);
					levels_num.extend_from_slice(values);
					if in_body {
						return None;
					}
					continue;
				}
				_ => continue,
			};
			if in_body {
				return None;
			}
			destination.extend_from_slice(values);
			continue;
		}
		if tokens.len() != 3 {
			return None;
		}
		in_body = true;
		transitions.push((tokens[0].clone(), symbol(&tokens[1])?, tokens[2].clone()));
	}

	let num_levels = match &num_levels {
		Some(values) if values.len() == 1 => plain_level(&values[0])? as usize,
		Some(_) => return None,
		None => 2,
	};
	if num_levels == 0 {
		return None;
	}
	let mut parsed_levels = Vec::with_capacity(levels.len());
	for entry in &levels {
		let (name, level) = entry.split_once(':')?;
		if level.contains(':') {
			return None;
		}
		parsed_levels.push((name, plain_level(level)?));
	}

	let mut aut = Nft::new(num_levels);
	let mut new_states = NewStates::new(names);
	for name in initial {
		let state = get_state(&mut aut, names, &mut new_states, &name);
		aut.aut.initial.insert(state);
	}
	for name in final_ {
		let state = get_state(&mut aut, names, &mut new_states, &name);
		aut.aut.final_.insert(state);
	}
	let mut assigned_levels = HashSet::<State>::new();
	for (name, level) in parsed_levels {
		let state = get_state(&mut aut, names, &mut new_states, name);
		if !assigned_levels.insert(state) {
			// New names never get a prebound state, so these are exactly the names added here.
			names.retain(|_, state| new_states.is_mapped(*state));
			return None;
		}
		if state as usize >= aut.levels.levels.len() {
			aut.levels.levels.resize(state as usize + 1, 0);
		}
		aut.levels.levels[state as usize] = level;
	}
	for (source, label, target) in transitions {
		let source = get_state(&mut aut, names, &mut new_states, &source);
		let target = get_state(&mut aut, names, &mut new_states, &target);
		aut.aut.add_transition(source, label, target);
	}
	Some(aut)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn printed_nft_round_trips_with_reference_state_numbering() {
		let mut original = Nft::with_states(4, 2);
		original.aut.initial.insert(0);
		original.aut.final_.insert(2);
		original.levels.set(1, 1);
		original.levels.set(2, 0);
		original.levels.set(3, 1);
		original.aut.add_transition(0, DONT_CARE, 1);
		original.aut.add_transition(1, EPSILON, 2);
		let parsed =
			parse_explicit_from_mata(&original.print_to_mata()).expect("printed NFT parses");
		assert_eq!(parsed.levels.num_levels, 2);
		assert_eq!(parsed.levels.levels, [0, 0, 1]);
		assert!(parsed.aut.initial.contains(0) && parsed.aut.final_.contains(1));
		assert!(parsed.aut.delta.contains(0, DONT_CARE, 2));
		assert!(parsed.aut.delta.contains(2, EPSILON, 1));
		assert_eq!(parsed.aut.delta.num_transitions(), 2);
	}

	#[test]
	fn reader_supports_quotes_comments_and_continued_lines() {
		let parsed = parse_explicit_from_mata(
			"@NFT-explicit\n# comment\n%Initial \"q 0\"\n%Final q1\n%LevelsNum 1\n\
			 %Levels \"q 0\":0 q1:0\n\"q 0\" \\\n <eps> q1\n",
		)
		.expect("explicit NFT");
		assert_eq!(parsed.num_states(), 2);
		assert!(parsed.aut.delta.contains(0, EPSILON, 1));
	}

	#[test]
	fn reader_rejects_bad_levels_formulas_and_late_keys() {
		assert!(parse_explicit_from_mata("@NFT\n%Levels q0:00\nq0 1 q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFT\nq0 1 q0\n%Initial q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFT\nq0 1 & 2 q0\n").is_none());
		assert!(parse_explicit_from_mata("@NFA-explicit\n").is_none());
	}

	#[test]
	fn tokens_join_quoted_parts_and_reject_operators_outside_quotes() {
		let tokens = |line: &str| {
			let mut out = Vec::new();
			tokenize(line, &mut out)
				.map(|()| out.iter().map(ToString::to_string).collect::<Vec<_>>())
		};
		assert_eq!(
			tokens("  q0\t<eps>\u{3000}q1 "),
			Some(vec!["q0".into(), "<eps>".into(), "q1".into()])
		);
		assert_eq!(
			tokens(r#"ab"c d"e "" "x\"y\\z" "a&b""#),
			Some(vec![
				"abc de".into(),
				String::new(),
				r#"x"y\z"#.into(),
				"a&b".into()
			])
		);
		assert_eq!(tokens("a b|c"), None);
		assert_eq!(tokens(r#"q"(" )"#), None);
		assert_eq!(tokens(r#""open"#), None);
		assert_eq!(tokens(r#""bad\n""#), None);
		assert_eq!(tokens(r#""dangling\"#), None);
		assert_eq!(tokens(""), Some(Vec::new()));
	}

	#[test]
	fn conflicting_levels_leave_the_callers_map_unchanged() {
		let input = "@NFT\n%Initial begin\n%Final end\n%Levels begin:0 end:0 mid:1\nbegin 1 mid\n";
		let original = HashMap::from([("end".to_owned(), 7), ("mid".to_owned(), 7)]);
		let mut map = original.clone();
		assert!(parse_explicit_from_mata_with_map(input, &mut map).is_none());
		assert_eq!(map, original);

		let mut map = HashMap::from([("end".to_owned(), 7)]);
		let parsed = parse_explicit_from_mata_with_map(input, &mut map).expect("distinct states");
		assert_eq!(map["end"], 7);
		assert_eq!(map.len(), 3);
		assert!(parsed.aut.final_.contains(7));
	}
}
