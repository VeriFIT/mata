use std::collections::HashMap;
use std::convert::Infallible;
use std::fmt::Write as _;
use std::io::{self, Write};

use crate::ops::nft_alphabet::Alphabet;
use crate::ta::{Error, TYPE_TA, TYPE_TT, Ta, TreeTransducer};
use crate::{SmallStateSet, State, Symbol};

impl Ta {
	/// Prints numeric labels as `@TA-explicit`. Read those labels with [`Alphabet::Int`].
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		infallible(self.mata_text(false, |out, symbol| {
			numeric(out, symbol);
			Ok(())
		}))
	}

	/// Prints `@TA-explicit` with symbol names, quoting syntax characters.
	///
	/// # Errors
	///
	/// If a used symbol does not have a name in `alphabet`.
	pub fn print_to_mata_with_alphabet(&self, alphabet: &Alphabet) -> Result<String, Error> {
		let mut names = SymbolNames::new(alphabet);
		self.mata_text(true, |out, symbol| names.write(out, symbol))
	}

	/// Writes the numeric `.mata` representation and flushes the writer.
	///
	/// # Errors
	///
	/// If writing or flushing fails.
	pub fn write_mata(&self, mut out: impl Write) -> io::Result<()> {
		out.write_all(self.print_to_mata().as_bytes())?;
		out.flush()
	}

	fn mata_text<E>(
		&self,
		named: bool,
		mut symbol: impl FnMut(&mut String, Symbol) -> Result<(), E>,
	) -> Result<String, E> {
		let mut out = header(TYPE_TA, named, &self.final_);
		for rule in self.delta.iter() {
			symbol(&mut out, rule.symbol)?;
			write_children(&mut out, &rule.children);
			let _ = writeln!(out, " -> q{}", rule.target);
		}
		Ok(out)
	}
}

impl TreeTransducer {
	/// Prints numeric labels as `@TT-explicit`. Read those labels with [`Alphabet::Int`].
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		infallible(self.mata_text(false, |out, symbol| {
			numeric(out, symbol);
			Ok(())
		}))
	}

	/// Prints `@TT-explicit` with symbol names, quoting syntax characters on both tracks.
	///
	/// # Errors
	///
	/// If a used symbol does not have a name in `alphabet`.
	pub fn print_to_mata_with_alphabet(&self, alphabet: &Alphabet) -> Result<String, Error> {
		let mut names = SymbolNames::new(alphabet);
		self.mata_text(true, |out, symbol| names.write(out, symbol))
	}

	/// Writes the numeric `.mata` representation and flushes the writer.
	///
	/// # Errors
	///
	/// If writing or flushing fails.
	pub fn write_mata(&self, mut out: impl Write) -> io::Result<()> {
		out.write_all(self.print_to_mata().as_bytes())?;
		out.flush()
	}

	fn mata_text<E>(
		&self,
		named: bool,
		mut symbol: impl FnMut(&mut String, Symbol) -> Result<(), E>,
	) -> Result<String, E> {
		let mut out = header(TYPE_TT, named, &self.final_);
		for rule in self.delta.iter() {
			symbol(&mut out, rule.input_symbol)?;
			write_children(&mut out, &rule.children);
			out.push_str(" -> ");
			symbol(&mut out, rule.output_symbol)?;
			let _ = writeln!(out, " : q{}", rule.target);
		}
		Ok(out)
	}
}

fn infallible(result: Result<String, Infallible>) -> String {
	match result {
		Ok(text) => text,
		Err(never) => match never {},
	}
}

fn numeric(out: &mut String, symbol: Symbol) {
	write!(out, "{symbol}").expect("writing to a string cannot fail");
}

fn header(kind: &str, named: bool, final_: &SmallStateSet) -> String {
	let mut out = format!("@{kind}\n");
	if named {
		out.push_str("%Alphabet-auto\n");
	}
	out.push_str("%Final");
	for state in final_ {
		let _ = write!(out, " q{state}");
	}
	out.push('\n');
	out
}

fn write_children(out: &mut String, children: &[State]) {
	if let Some((first, rest)) = children.split_first() {
		let _ = write!(out, " (q{first}");
		for child in rest {
			let _ = write!(out, ",q{child}");
		}
		out.push(')');
	}
}

struct SymbolNames<'a> {
	alphabet: &'a Alphabet,
	names: HashMap<Symbol, &'a str>,
}

impl<'a> SymbolNames<'a> {
	fn new(alphabet: &'a Alphabet) -> Self {
		let mut names = HashMap::new();
		if let Alphabet::OnTheFly(alphabet) = alphabet {
			for (name, symbol) in alphabet.names() {
				let previous = names.entry(symbol).or_insert(name);
				*previous = name.min(*previous);
			}
		}
		Self { alphabet, names }
	}

	fn write(&mut self, out: &mut String, symbol: Symbol) -> Result<(), Error> {
		match self.alphabet {
			Alphabet::Enum(alphabet) if alphabet.symbols().binary_search(&symbol).is_err() => Err(
				Error::Parse(format!("Symbol '{symbol}' is out of range of enumeration.")),
			),
			Alphabet::OnTheFly(_) => {
				let name = self.names.get(&symbol).ok_or_else(|| {
					Error::Parse(format!("symbol '{symbol}' is out of range of enumeration"))
				})?;
				quote(out, name);
				Ok(())
			}
			Alphabet::Int | Alphabet::Enum(_) => {
				let _ = write!(out, "{symbol}");
				Ok(())
			}
		}
	}
}

fn quote(out: &mut String, name: &str) {
	let quoted = name.is_empty()
		|| name.contains("->")
		|| name
			.bytes()
			.any(|byte| (b'\t'..=b'\r').contains(&byte) || b" \"#()!&|\\@%,:".contains(&byte));
	if quoted {
		out.push('"');
		for ch in name.chars() {
			if ch == '"' {
				out.push('\\');
			}
			out.push(ch);
		}
		out.push('"');
	} else {
		out.push_str(name);
	}
}
