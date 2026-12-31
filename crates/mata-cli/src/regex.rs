// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! Regular expressions from and to automata.
use std::fmt::{self, Write};

use mata::alphabet::SymbolToName;
use mata::regex::MAX_TEXT_LEN;
pub(crate) use mata::regex::parse;
use mata::regex::writer::{Regex, ToRegexError, code_point, named_char};
use mata::{Alphabet, Nfa, Symbol};

/// How an automaton becomes a regular expression.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum RegexMode {
	/// Converts fast, for a program to read; the default
	#[default]
	Fast,
	/// Looks for a short, legible regex, for a human to read; takes longer
	Readable,
}

/// The error for a regular expression that is too long to print.
pub(crate) const TOO_LONG: &str = "print_to_regex: output budget exceeded";

pub(crate) fn invalid(error: impl fmt::Display) -> String {
	format!("invalid regular expression: {error}")
}

/// A text of at most [`MAX_TEXT_LEN`] bytes. A small automaton can have an expression that no memory could hold.
struct LimitedText(String);

impl Write for LimitedText {
	fn write_str(&mut self, text: &str) -> fmt::Result {
		let len = self.0.len() + text.len();

		if u64::try_from(len).is_ok_and(|len| len <= MAX_TEXT_LEN) {
			self.0.push_str(text);
			Ok(())
		} else {
			Err(fmt::Error)
		}
	}
}

/// Prints an expression for the language of `nfa`. A symbol is the character that its name in `alphabet` is, or the
/// one with its number if there is no alphabet.
pub(crate) fn print(
	nfa: &Nfa,
	mode: RegexMode,
	is_smtlib: bool,
	alphabet: Option<&Alphabet>,
) -> Result<String, String> {
	let char_of = |symbol: Symbol| match alphabet {
		Some(alphabet) => named_char(symbol, &alphabet.name_of(symbol)?),
		None => code_point(symbol),
	};
	let regex = match mode {
		RegexMode::Fast => Regex::from_nfa(nfa, char_of),
		RegexMode::Readable => Regex::short_from_nfa(nfa, char_of),
	};

	let regex = regex.map_err(|error| cannot_print(&error))?;

	let mut text = LimitedText(String::new());

	let written = if is_smtlib {
		write!(
			text,
			"{}",
			regex.smtlib().map_err(|error| cannot_print(&error))?
		)
	} else {
		write!(text, "{regex}")
	};

	written.map(|()| text.0).map_err(|_| TOO_LONG.to_owned())
}

fn cannot_print(error: &ToRegexError) -> String {
	let operation = match error {
		ToRegexError::NotInSmtLib => "print_to_smtlib_regex",
		_ => "print_to_regex",
	};

	format!("{operation}: {error}")
}
