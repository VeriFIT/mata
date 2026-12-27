//! The explicit `@TT-explicit` reader for structure-preserving tree transducers.

use std::io::Read;
use std::path::Path;

pub use super::builder::{Alphabet, NameStateMap};
use super::builder::{Format, Names, ParsedSection, parse_single, translate};
use crate::ops::nft_alphabet::OnTheFlyAlphabet;
use crate::ta::{Error, TransducerTransition, TreeTransducer};

/// Reads exactly one explicit ranked tree transducer from text.
///
/// # Errors
///
/// On malformed syntax, an invalid name or state, or an inconsistent symbol rank.
pub fn parse_from_mata(
	input: &str,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<TreeTransducer, Error> {
	construct(&parse_single(input, Format::Tt)?, alphabet, state_map)
}

/// Reads exactly one explicit ranked tree transducer from a reader.
///
/// # Errors
///
/// If reading or parsing fails.
pub fn parse_reader(
	mut input: impl Read,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<TreeTransducer, Error> {
	let mut text = String::new();
	input
		.read_to_string(&mut text)
		.map_err(|error| Error::Parse(error.to_string()))?;
	parse_from_mata(&text, alphabet, state_map)
}

/// Reads exactly one explicit ranked tree transducer from a file.
///
/// # Errors
///
/// If opening, reading, or parsing the file fails.
pub fn parse_path(
	input: impl AsRef<Path>,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<TreeTransducer, Error> {
	let input = input.as_ref();
	let file = std::fs::File::open(input)
		.map_err(|_| Error::Parse(format!("Cannot open TT file: {}", input.display())))?;
	parse_reader(file, alphabet, state_map)
}

/// Constructs a transducer, binding compatibility `%Initial` names first without designating them as
/// finals, then `%Final` names, then the rule children and targets. Both tracks share the name alphabet
/// but have separate ranked alphabets.
///
/// # Errors
///
/// On an unsupported section or directive, an invalid rule, or either track's rank conflict.
pub fn construct(
	section: &ParsedSection<'_>,
	alphabet: Option<&mut Alphabet>,
	state_map: Option<&mut NameStateMap>,
) -> Result<TreeTransducer, Error> {
	let format = Format::Tt;
	section.validate(format)?;
	let mut local_alphabet = Alphabet::OnTheFly(OnTheFlyAlphabet::default());
	let alphabet = alphabet.unwrap_or(&mut local_alphabet);
	let mut local_states = NameStateMap::new();
	let mut states = Names::new(state_map.unwrap_or(&mut local_states));
	let mut aut = TreeTransducer::default();
	for name in section.values("Initial") {
		states.get(name, |id| aut.add_state_with_id(id))?;
	}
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
		let input = translate(alphabet, rule.input)?;
		let output = translate(alphabet, rule.output)?;
		let target = states.get(rule.target, |id| aut.add_state_with_id(id))?;
		aut.add_transition(TransducerTransition::new(input, children, output, target))?;
	}
	Ok(aut)
}
