// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! The transducers of `strings:` that replace parts of words.
use mata::regex::RegexProgram;
use mata::strings::replace::{Pattern, ReplaceMode, Replacer};
use mata::{Alphabet, Nft, Symbol};

use crate::nft::{check_num_levels, unwound};
use crate::number_text;
use crate::regex::invalid;

/// Older versions marked the matches of a language and of a word with these symbols. The alphabet still cannot have
/// them, unless a script gives another marker.
pub(crate) const BEGIN_MARKER: Symbol = Symbol::new(u32::MAX - 100);
pub(crate) const END_MARKER: Symbol = Symbol::new(u32::MAX - 99);

/// The transducer that replaces matches of `pattern`. A pattern that is not a symbol has a marker.
pub(crate) fn replace<'a>(
	pattern: impl Into<Pattern<'a>>,
	marker: Option<Symbol>,
	replacement: &[Symbol],
	alphabet: &Alphabet,
	mode: ReplaceMode,
) -> Result<Nft, String> {
	check_alphabet(alphabet, marker)?;

	Replacer::new(alphabet.symbols(), mode)
		.replace(pattern, replacement)
		.map(unwound)
		.map_err(|error| {
			format!(
				"symbol {} is not in the alphabet",
				number_text(error.symbol)
			)
		})
}

/// Does the same as [`replace`] for the matches of a regular expression.
pub(crate) fn replace_regex(
	regex: &str,
	marker: Symbol,
	replacement: &[Symbol],
	alphabet: &Alphabet,
	mode: ReplaceMode,
) -> Result<Nft, String> {
	check_alphabet(alphabet, Some(marker))?;
	let program = regex.parse::<RegexProgram>().map_err(invalid)?;

	replace(&program, Some(marker), replacement, alphabet, mode)
}

pub(crate) fn identity(alphabet: &Alphabet, num_levels: usize) -> Result<Nft, String> {
	check_num_levels(num_levels)?;
	check_alphabet(alphabet, None)?;
	let symbols = alphabet.symbols().collect::<Vec<_>>();

	Nft::identity(&symbols, num_levels)
		.map(unwound)
		.map_err(|error| error.to_string())
}

fn check_alphabet(alphabet: &Alphabet, marker: Option<Symbol>) -> Result<(), String> {
	if let Some(marker) = marker
		&& (marker.is_epsilon() || marker == Symbol::DONT_CARE)
	{
		return Err(format!(
			"the marker cannot be symbol {}, which is epsilon or DONT_CARE",
			number_text(marker)
		));
	}

	let reserved = [Some(Symbol::DONT_CARE), marker]
		.into_iter()
		.flatten()
		.find(|&symbol| alphabet.contains(symbol));

	match reserved {
		Some(symbol) => Err(format!(
			"the alphabet contains symbol {}, which the construction reserves",
			number_text(symbol)
		)),
		None => Ok(()),
	}
}
