//! The stages of libmata's raw-section NFT reader, with caller-owned state-name maps.
//!
//! Unlike the intermediate-automaton NFA pipeline, raw NFT construction reads `%Levels` and
//! `%LevelsNum` directly from each parsed section and treats state names verbatim.

use std::collections::HashMap;
use std::hash::BuildHasher;

use super::mata_parser::{self, Alphabet, ParseError};
use crate::{Nft, State};

/// Parsed `.mata` input, before raw-section NFT construction.
#[derive(Debug)]
pub struct ParsedInput {
	pub(super) text: String,
}

/// Parses `.mata` text without constructing its NFTs: only the syntax is checked, as by libmata's `parse_mf`.
/// Section kinds, symbols and levels are checked by [`construct`], as by libmata's `construct`. The alphabet is
/// not needed until construction.
///
/// # Errors
///
/// On invalid syntax.
pub fn parse_sections(text: &str, _alphabet: Option<&Alphabet>) -> Result<ParsedInput, ParseError> {
	mata_parser::parse_nft_staged(text)
}

/// NFTs constructed from a parsed input and their state-name maps.
#[derive(Debug)]
pub struct Constructed {
	/// One NFT per section, in input order.
	pub nfts: Vec<Nft>,
	/// The map from state names to states of each NFT, after construction.
	pub state_maps: Vec<HashMap<String, State>>,
}

/// Constructs every raw NFT section, optionally renaming states through the caller's maps.
///
/// The map at each section's index supplies its prebound names. Prebound names keep their states,
/// including when several names share one state; fresh names skip every prebound state. Each map is
/// extended with the names its section uses. Construction without maps returns the local maps.
///
/// # Errors
///
/// As [`mata_parser::parse_nfts`]. The alphabet is unchanged on failure.
pub fn construct<S: BuildHasher>(
	parsed: &ParsedInput,
	alphabet: Option<&mut Alphabet>,
	state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<Constructed, ParseError> {
	mata_parser::construct_nft_staged(parsed, alphabet, state_maps)
}

/// `parse_sections` followed by [`construct`], returning only the NFTs.
///
/// # Errors
///
/// As [`mata_parser::parse_nfts`].
pub fn parse_nfts_with_maps<S: BuildHasher>(
	text: &str,
	alphabet: Option<&mut Alphabet>,
	state_maps: Option<&mut [HashMap<String, State, S>]>,
) -> Result<Vec<Nft>, ParseError> {
	let parsed = parse_sections(text, alphabet.as_deref())?;
	Ok(construct(&parsed, alphabet, state_maps)?.nfts)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn construction_without_caller_maps_returns_local_names() {
		let text = "@NFT\n%Initial start\n%Final end\n%Levels start:0 mid:1 end:0\nstart a mid\nmid b end\n";
		let parsed = parse_sections(text, Some(&Alphabet::default())).unwrap();
		let constructed = construct(
			&parsed,
			Some(&mut Alphabet::default()),
			None::<&mut [HashMap<String, State>]>,
		)
		.unwrap();
		assert_eq!(constructed.nfts.len(), 1);
		assert_eq!(constructed.nfts[0].levels.num_levels, 2);
		assert_eq!(constructed.state_maps.len(), 1);
		assert_eq!(constructed.state_maps[0]["start"], 0);
		assert_eq!(constructed.state_maps[0]["end"], 1);
		assert_eq!(constructed.state_maps[0]["mid"], 2);
	}

	#[test]
	fn aliased_level_failure_rolls_back_new_names_and_alphabet() {
		let text = "@NFT\n%Initial begin\n%Final end\n%Levels begin:0 end:0 mid:1\nbegin a mid\n";
		let parsed = parse_sections(text, Some(&Alphabet::default())).unwrap();
		let mut alphabet = Alphabet::default();
		let map = HashMap::from([("end".to_owned(), 7), ("mid".to_owned(), 7)]);
		let original = map.clone();
		let mut maps = [map];
		assert!(construct(&parsed, Some(&mut alphabet), Some(&mut maps)).is_err());
		assert_eq!(maps[0], original);
		assert_eq!(alphabet, Alphabet::default());
	}

	#[test]
	fn parsing_checks_syntax_and_construction_checks_sections() {
		assert!(parse_sections("@NFT\n%Initial \"open\nq0 a q1\n", None).is_err());
		for text in [
			"@NFT\n%Levels q0:0:1\nq0 1 q0\n",
			"@NFA-explicit\n%Initial q0\n",
			"@NFT\nq0 a & b q1\n",
		] {
			let parsed = parse_sections(text, None).expect("the syntax is valid");
			let mut alphabet = Alphabet::default();
			assert!(
				construct(
					&parsed,
					Some(&mut alphabet),
					None::<&mut [HashMap<String, State>]>
				)
				.is_err(),
				"{text}"
			);
			assert!(mata_parser::parse_nfts(text, None).is_err(), "{text}");
		}
	}
}
