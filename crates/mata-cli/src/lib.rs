// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! Command-line front end for Mata: the `mata` binary with script execution and automata tools.
use std::borrow::Cow;

use mata::{Alphabet, Symbol};

use crate::eval::{AutomatonKind, Value};

#[derive(Debug)]
pub(crate) struct Error {
	pub(crate) message: String,
	pub(crate) at: Option<(usize, usize)>,
	pub(crate) incomplete: bool,
}

impl Error {
	pub(crate) fn plain(message: String) -> Error {
		Error {
			message,
			at: None,
			incomplete: false,
		}
	}

	pub(crate) fn at(message: String, line: usize, column: usize) -> Error {
		Error {
			message,
			at: Some((line, column)),
			incomplete: false,
		}
	}

	pub(crate) fn render(&self) -> String {
		match self.at {
			Some((line, column)) => format!("{} at {line}:{column}", self.message),
			None => self.message.clone(),
		}
	}
}

impl From<String> for Error {
	fn from(message: String) -> Error {
		Error::plain(message)
	}
}

impl From<&str> for Error {
	fn from(message: &str) -> Error {
		Error::plain(message.to_owned())
	}
}

impl std::fmt::Display for Error {
	fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		formatter.write_str(&self.render())
	}
}

pub(crate) mod ast;
pub(crate) mod check;
/// Command dispatch of the `mata` binary.
pub mod cli;
pub(crate) mod convert;
pub(crate) mod dot;
pub(crate) mod eval;
pub(crate) mod intermediate;
pub(crate) mod lazy;
pub(crate) mod lexer;
pub(crate) mod literal;
pub(crate) mod logic;
pub(crate) mod nfa;
pub(crate) mod nft;
pub(crate) mod ops;
pub(crate) mod optimize;
pub(crate) mod read;
pub(crate) mod regex;
pub(crate) mod replace;
pub(crate) mod scripts;
pub(crate) mod version;
#[cfg(feature = "web")]
pub mod web;

/// The `.mata` text of one automaton, which the library prints with a trailing newline of its own.
fn automaton_text(text: &str) -> String {
	format!("{}\n", text.trim_end_matches('\n'))
}

/// The number of `symbol`, or `<eps>` for epsilon.
pub(crate) fn number_text(symbol: Symbol) -> String {
	if symbol.is_epsilon() {
		"<eps>".to_owned()
	} else {
		symbol.value().to_string()
	}
}

/// The name of `symbol` in `alphabet`, or else its number.
pub(crate) fn symbol_text(symbol: Symbol, alphabet: &Alphabet) -> Cow<'_, str> {
	alphabet
		.name(symbol)
		.map_or_else(|| number_text(symbol).into(), Cow::from)
}

/// The symbols of `word` with spaces between them, or the Greek letter epsilon if there are none.
pub(crate) fn word_text(word: &[Symbol], alphabet: &Alphabet) -> String {
	if word.is_empty() {
		return "ε".to_owned();
	}

	let symbols: Vec<_> = word
		.iter()
		.map(|&symbol| symbol_text(symbol, alphabet))
		.collect();

	symbols.join(" ")
}

/// Writes `text` to standard output. A closed pipe is an error that reaches the exit status, where
/// `print!` would panic.
pub(crate) fn write_stdout(text: &str) -> Result<(), Error> {
	use std::io::Write as _;
	let mut stdout = std::io::stdout().lock();
	stdout
		.write_all(text.as_bytes())
		.and_then(|()| stdout.flush())
		.map_err(|e| Error::plain(format!("cannot write standard output: {e}")))
}

/// Displays one value on one or more lines, as `cli.md` specifies. A list nests at most
/// [`MAX_NESTING`] levels deep; a deeper one is an error message in its place, because the walk
/// must not overflow the stack.
pub(crate) fn display_value(value: &Value, engine: &eval::Engine) -> String {
	display_value_depth(value, engine, 0)
}

fn display_value_depth(value: &Value, engine: &eval::Engine, depth: usize) -> String {
	if depth > eval::MAX_NESTING {
		return "…\n".to_owned();
	}
	let alphabet = &engine.script_alphabet;
	match value {
		Value::Bool(value) => format!("{value}\n"),
		Value::Int(value) => format!("{value}\n"),
		Value::String(value) => format!("{value}\n"),
		Value::Nfa(nfa) => automaton_text(&nfa::to_mata(nfa, alphabet)),
		Value::Nft(nft) => automaton_text(&nft::to_mata(nft, alphabet)),
		Value::Automaton(automaton) => match &**automaton {
			AutomatonKind::Nfa(nfa) => automaton_text(&nfa::to_mata(nfa, alphabet)),
			AutomatonKind::Nft(nft) => automaton_text(&nft::to_mata(nft, alphabet)),
		},
		Value::Intermediate(automaton) => automaton_text(&automaton.to_string()),
		Value::List(list) => list
			.iter()
			.map(|element| display_value_depth(element, engine, depth + 1))
			.collect::<String>(),
		Value::Word(word) => format!("{}\n", word_text(word, alphabet)),
		Value::Alphabet(alphabet) => format!(
			"{}\n",
			alphabet
				.symbols()
				.map(|symbol| symbol_text(symbol, alphabet))
				.collect::<Vec<_>>()
				.join(" ")
		),
		Value::Symbol(symbol) => format!("{}\n", symbol_text(*symbol, alphabet)),
		Value::Run(run) => {
			let word = word_text(&run.word, alphabet);
			let path = run
				.path
				.iter()
				.map(|state| state.index().to_string())
				.collect::<Vec<_>>()
				.join(" ");
			format!("(run :word ({word}) :path ({path}))\n")
		}
		Value::Function(_) => "#<function>\n".to_owned(),
		Value::Term(term) => format!("#<term of arity {}>\n", engine.lazy.arity(*term)),
		Value::None => "none\n".to_owned(),
	}
}
