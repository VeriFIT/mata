//! The stages of libmata's general `.mata` reader: parsing the text, mintermizing the bit-vector alphabets,
//! and constructing automata, with the caller's map from state names to states.
//!
//! The existing reader of this module parses into an intermediate section with naming metadata, shares one
//! minterm partition over all bit-vector sections, and constructs the automata. These types expose those same
//! steps without duplicating their logic: [`parse_sections`] is `parse_mf` plus `IntermediateAut::parse_from_mf`,
//! [`Mintermized`] is `Mintermization::mintermize` over the sections together, and [`construct`] is
//! `mata::nfa::builder::construct`, whose state-map semantics it reproduces exactly.

use std::collections::HashMap;
use std::hash::BuildHasher;

use super::mata_parser::{self, Alphabet, ParseError};
use crate::{Nfa, State};

/// A parsed `.mata` input, before mintermization and construction.
#[derive(Debug)]
pub struct ParsedInput {
	pub(super) text: String,
}

/// Parses `.mata` text into the intermediate form, before mintermization and construction.
///
/// # Errors
///
/// As [`mata_parser::parse_nfas`].
pub fn parse_sections(text: &str, alphabet: Option<&Alphabet>) -> Result<ParsedInput, ParseError> {
	mata_parser::parse_staged(text, alphabet)
}

/// The automata of a parsed input, mintermized over one shared partition where needed.
#[derive(Debug)]
pub struct Mintermized {
	/// One NFA per section, in input order.
	pub nfas: Vec<Nfa>,
	/// The map from state names to states of each automaton, after construction.
	pub state_maps: Vec<HashMap<String, State>>,
}

/// Mintermizes the bit-vector alphabets of all sections together and constructs each automaton, optionally
/// renaming its states through the caller's map from names to states.
///
/// The map's prebound names keep their states; every other name gets the lowest state no mapped name has and
/// the automaton does not have yet, exactly as `builder::construct(inter_aut, alphabet, state_map)` does.
/// The map is extended with every name the automaton used.
///
/// # Errors
///
/// As [`mata_parser::parse_nfas`].
pub fn construct<S: BuildHasher>(
	parsed: &ParsedInput,
	alphabet: Option<&mut Alphabet>,
	state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<Mintermized, ParseError> {
	mata_parser::construct_staged(parsed, alphabet, state_maps)
}

/// `parse_sections` followed by `construct`, equivalent to [`mata_parser::parse_nfas`] with an external map.
///
/// # Errors
///
/// As [`parse_sections`].
pub fn parse_nfas_with_maps<S: BuildHasher>(
	text: &str,
	alphabet: Option<&mut Alphabet>,
	state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<Vec<Nfa>, ParseError> {
	let parsed = parse_sections(text, alphabet.as_deref())?;
	Ok(construct(&parsed, alphabet, state_maps)?.nfas)
}
