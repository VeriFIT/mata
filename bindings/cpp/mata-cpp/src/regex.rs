//! Regular expressions, from a pattern to an automaton and back.

use std::io::{self, BufWriter, Write};
use std::pin::Pin;

use ffi::{Automaton, IntervalNfa, Output, RegexOptions, RegexSyntax, Status, SymbolNamer, Text};
use mata_regex::writer::{Regex, ToRegexError, code_point, named_char};
use mata_regex::{Encoding, MAX_TEXT_LEN, RegexError, RegexOptions as Options, RegexProgram};
use mata_types::{Level, Symbol};

use crate::bridge::Shared;
use crate::status::{Failure, try_report};

#[cxx::bridge(namespace = "mata::ffi")]
mod ffi {
	/// How to turn a regular expression into an automaton.
	#[derive(Clone, Copy, Debug)]
	struct RegexOptions {
		/// Whether the pattern and the words are UTF-8 and not Latin-1.
		is_utf8: bool,
		/// Whether to keep the epsilon transitions of the construction.
		keep_epsilon: bool,
		/// The symbol of the epsilon transitions.
		epsilon: u32,
		/// The approximate number of bytes that the construction may take, or a default if it is not positive.
		max_mem: i64,
	}

	/// How a regular expression is written.
	#[derive(Clone, Copy, Debug, PartialEq, Eq)]
	enum RegexSyntax {
		/// The syntax of RE2.
		Re2,
		/// A term of the SMT-LIB theory of strings.
		SmtLib,
	}

	extern "C++" {
		include!("../text.hh");

		type Automaton = crate::bridge::Shared<crate::Automaton>;
		type IntervalNfa = crate::bridge::Shared<crate::IntervalNfa>;
		type Output = crate::printing::Output;
		type Status = crate::Status;
		type SymbolNamer = crate::printing::SymbolNamer;
		type Text<'a> = crate::bridge::Text<'a>;
	}

	extern "Rust" {
		/// Stores an automaton over the bytes of the words that a regular expression matches.
		fn regex_to_nfa(pattern: Text, options: RegexOptions, result: &mut Automaton) -> Status;

		/// Writes a regular expression of an automaton to `output`, which takes longer if it should be a short one.
		///
		/// The symbols are the characters that `names` names, or code points without an alphabet.
		fn write_regex(
			automaton: &Automaton,
			is_short: bool,
			syntax: RegexSyntax,
			names: Pin<&mut SymbolNamer>,
			output: Pin<&mut Output>,
		) -> Status;

		/// Does the same for an automaton over intervals of code points in the syntax of RE2.
		#[cxx_name = "write_regex"]
		fn interval_write_regex(
			automaton: &IntervalNfa,
			is_short: bool,
			output: Pin<&mut Output>,
		) -> Status;
	}
}

impl From<RegexError> for Failure {
	fn from(error: RegexError) -> Failure {
		Failure::invalid(error)
	}
}

fn regex_to_nfa(pattern: Text<'_>, options: RegexOptions, result: &mut Automaton) -> Status {
	try_report(|| {
		let max_mem = usize::try_from(options.max_mem)
			.ok()
			.filter(|&max_mem| max_mem > 0)
			.unwrap_or(Options::DEFAULT_MAX_MEM);

		let program = RegexProgram::new(
			&*pattern,
			Options {
				encoding: if options.is_utf8 {
					Encoding::Utf8
				} else {
					Encoding::Latin1
				},
				keeps_epsilon: options.keep_epsilon,
				max_mem,
				..Options::default()
			},
		)?;

		**result = program.to_nfa(Symbol::new(options.epsilon));

		Ok(())
	})
}

/// How many bytes are written at once.
const BLOCK_LEN: usize = 64 * 1024;

/// An output that takes up to [`MAX_TEXT_LEN`] bytes.
struct LimitedOutput<'a> {
	output: Pin<&'a mut Output>,
	len: u64,
}

impl Write for LimitedOutput<'_> {
	fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
		self.len += bytes.len() as u64;

		if self.len > MAX_TEXT_LEN {
			return Err(output_budget());
		}

		if self.output.as_mut().write(bytes.into()) {
			Ok(bytes.len())
		} else {
			Err(io::Error::other("print_to_regex: the output failed"))
		}
	}

	fn flush(&mut self) -> io::Result<()> {
		Ok(())
	}
}

impl From<ToRegexError> for Failure {
	fn from(error: ToRegexError) -> Failure {
		let (status, function) = match error {
			ToRegexError::WorkBudget | ToRegexError::TooLong { .. } => {
				(Status::LengthError, "print_to_regex")
			}
			ToRegexError::NotInSmtLib => (Status::InvalidArgument, "print_to_smtlib_regex"),
			_ => (Status::InvalidArgument, "print_to_regex"),
		};

		Failure::new(status, format_args!("{function}: {error}"))
	}
}

fn write_regex(
	automaton: &Automaton,
	is_short: bool,
	syntax: RegexSyntax,
	names: Pin<&mut SymbolNamer>,
	output: Pin<&mut Output>,
) -> Status {
	try_report(|| {
		let regex = if is_short {
			Regex::short_from_nfa(automaton, char_of(names))?
		} else {
			Regex::from_nfa(automaton, char_of(names))?
		};

		write(&regex, syntax, output)
	})
}

fn interval_write_regex(
	automaton: &IntervalNfa,
	is_short: bool,
	output: Pin<&mut Output>,
) -> Status {
	try_report(|| {
		let regex = if is_short {
			Regex::short_from_interval_nfa(automaton)?
		} else {
			Regex::try_from(&**automaton)?
		};

		write(&regex, RegexSyntax::Re2, output)
	})
}

/// The characters that the symbols stand for.
fn char_of(mut names: Pin<&mut SymbolNamer>) -> impl FnMut(Symbol) -> Result<char, ToRegexError> {
	move |symbol| {
		if !names.has_alphabet() {
			return code_point(symbol);
		}

		// Without a name, the alphabet threw an exception, which the caller of the interface gets.
		let name = if names
			.as_mut()
			.find_name(symbol.value(), Shared(Level::ZERO))
		{
			names.name().to_vec()
		} else {
			Vec::new()
		};

		match str::from_utf8(&name) {
			Ok(name) => named_char(symbol, name),
			Err(_) => Err(ToRegexError::LongName {
				symbol,
				name: String::from_utf8_lossy(&name).into_owned(),
			}),
		}
	}
}

fn write(regex: &Regex, syntax: RegexSyntax, output: Pin<&mut Output>) -> Result<(), Failure> {
	let mut output = BufWriter::with_capacity(BLOCK_LEN, LimitedOutput { output, len: 0 });

	let result = match syntax {
		RegexSyntax::Re2 if regex.text_len() > MAX_TEXT_LEN => Err(output_budget()),
		RegexSyntax::Re2 => write!(output, "{regex}"),
		_ => write!(output, "{}", regex.smtlib()?),
	};

	result
		.and_then(|()| output.flush())
		.map_err(|error| Failure::new(Status::LengthError, error))
}

fn output_budget() -> io::Error {
	io::Error::other("print_to_regex: output budget exceeded")
}
