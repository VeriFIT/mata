//! Printing an automaton as Graphviz DOT (libmata's `Nfa::print_to_dot`) and in the `.mata` format
//! (`Nfa::print_to_mata`), with optional named alphabets and numeric symbols otherwise.

use std::sync::PoisonError;

use hashbrown::HashTable;

use super::nft_alphabet::{Alphabet, AlphabetError, AlphabetLevels};
use crate::hash::hash_mix;
use crate::nft::Level;
use crate::{DONT_CARE, EPSILON, Nfa, Nft, State, Symbol};

/// How libmata prints [`EPSILON`].
const EPSILON_NAME: &str = "<eps>";
/// How libmata prints [`DONT_CARE`].
const DONT_CARE_NAME: &str = "<dntcr>";

/// The alphabet used to translate ordinary symbols, and the cache of reverse lookups.
#[derive(Clone, Copy)]
enum SymbolNamer<'a> {
	Numeric,
	Single(&'a Alphabet),
	Levels(&'a AlphabetLevels),
}

struct SymbolNames<'a> {
	source: SymbolNamer<'a>,
	/// The printed names by [`SymbolNames::key`]: a name is looked up and quoted once per printing.
	cache: HashTable<(u64, String)>,
}

impl<'a> SymbolNames<'a> {
	fn numeric() -> Self {
		SymbolNames {
			source: SymbolNamer::Numeric,
			cache: HashTable::new(),
		}
	}

	fn single(alphabet: &'a Alphabet) -> Self {
		SymbolNames {
			source: SymbolNamer::Single(alphabet),
			cache: HashTable::new(),
		}
	}

	fn levels(alphabets: &'a AlphabetLevels) -> Self {
		SymbolNames {
			source: SymbolNamer::Levels(alphabets),
			cache: HashTable::new(),
		}
	}

	fn nft(alphabets: Option<&'a AlphabetLevels>, alphabet: Option<&'a Alphabet>) -> Self {
		match (alphabets, alphabet) {
			(_, Some(alphabet)) => Self::single(alphabet),
			(Some(alphabets), None) => Self::levels(alphabets),
			(None, None) => Self::numeric(),
		}
	}

	fn is_numeric(&self) -> bool {
		matches!(
			self.source,
			SymbolNamer::Numeric | SymbolNamer::Single(Alphabet::Int)
		)
	}

	/// The name of `symbol` on `level`, as the alphabet gives it.
	fn name(&mut self, symbol: Symbol, level: Level) -> Result<&str, AlphabetError> {
		self.cached(symbol, level, false)
	}

	/// The name of `symbol` on `level`, quoted for the `.mata` format.
	fn mata_name(&mut self, symbol: Symbol, level: Level) -> Result<&str, AlphabetError> {
		self.cached(symbol, level, true)
	}

	/// Levels only distinguish names with per-level alphabets; the top bit tells quoted names apart.
	fn key(&self, symbol: Symbol, level: Level, quoted: bool) -> u64 {
		let level = if matches!(self.source, SymbolNamer::Levels(_)) {
			u64::from(level)
		} else {
			0
		};
		u64::from(quoted) << 63 | level << 32 | u64::from(symbol)
	}

	fn cached(
		&mut self,
		symbol: Symbol,
		level: Level,
		quoted: bool,
	) -> Result<&str, AlphabetError> {
		let key = self.key(symbol, level, quoted);
		let hash = hash_mix(key);
		if self.cache.find(hash, |entry| entry.0 == key).is_none() {
			let name = match self.source {
				SymbolNamer::Numeric | SymbolNamer::Single(Alphabet::Int) => {
					unreachable!("numeric symbols are formatted directly")
				}
				SymbolNamer::Single(alphabet) => reverse_translate_symbol(alphabet, symbol)?,
				SymbolNamer::Levels(alphabets) => {
					let alphabet = alphabets.for_level(Some(level))?;
					let alphabet = alphabet.lock().unwrap_or_else(PoisonError::into_inner);
					reverse_translate_symbol(&alphabet, symbol)?
				}
			};
			let name = if quoted {
				let mut text = String::with_capacity(name.len());
				push_quoted_symbol_name(&mut text, &name);
				text
			} else {
				name
			};
			self.cache
				.insert_unique(hash, (key, name), |entry| hash_mix(entry.0));
		}
		let entry = self
			.cache
			.find(hash, |entry| entry.0 == key)
			.expect("cached above");
		Ok(&entry.1)
	}
}

/// libmata's `Alphabet::reverse_translate_symbol`.
fn reverse_translate_symbol(alphabet: &Alphabet, symbol: Symbol) -> Result<String, AlphabetError> {
	alphabet.reverse_translate_symbol(symbol)
}

/// Appends `number` in decimal.
fn push_number(out: &mut String, number: impl Into<u64>) {
	let mut number = number.into();
	let mut digits = [0u8; 20];
	let mut end = digits.len();
	loop {
		end -= 1;
		digits[end] = b'0' + (number % 10) as u8;
		number /= 10;
		if number == 0 {
			break;
		}
	}
	for &digit in &digits[end..] {
		out.push(char::from(digit));
	}
}

/// Appends the DOT label of `symbol`.
fn push_symbol(
	out: &mut String,
	symbol: Symbol,
	level: Level,
	decode_ascii_chars: bool,
	nft_symbols: bool,
	names: &mut SymbolNames<'_>,
) -> Result<(), AlphabetError> {
	if symbol == EPSILON {
		out.push_str(EPSILON_NAME);
	} else if nft_symbols && symbol == DONT_CARE {
		out.push_str(DONT_CARE_NAME);
	} else if decode_ascii_chars {
		if (33..127).contains(&symbol) {
			let ch = char::from(symbol as u8);
			if ch == '"' || ch == '\\' {
				out.push('\\');
			}
			out.push(ch);
		} else {
			// Only printable ASCII characters translate.
			out.push('<');
			push_number(out, symbol);
			out.push('>');
		}
	} else if names.is_numeric() {
		push_number(out, symbol);
	} else {
		out.push_str(names.name(symbol, level)?);
	}
	Ok(())
}

/// Appends the label of an edge over the ascending, distinct `symbols`, joined by commas; with
/// `use_intervals`, runs of three or more consecutive symbols print as `[from-to]`.
fn push_label(
	out: &mut String,
	symbols: &[Symbol],
	level: Level,
	decode_ascii_chars: bool,
	use_intervals: bool,
	nft_symbols: bool,
	names: &mut SymbolNames<'_>,
) -> Result<(), AlphabetError> {
	if !use_intervals {
		for (index, &symbol) in symbols.iter().enumerate() {
			if index > 0 {
				out.push(',');
			}
			push_symbol(out, symbol, level, decode_ascii_chars, nft_symbols, names)?;
		}
		return Ok(());
	}
	let mut index = 0;
	while index < symbols.len() {
		let from = symbols[index];
		let mut to = from;
		if index > 0 {
			out.push(',');
		}
		index += 1;
		// No symbol follows EPSILON, the largest; the interval size wraps in 32 bits, as libmata's does.
		while index < symbols.len() && symbols[index] == to.wrapping_add(1) {
			to = symbols[index];
			index += 1;
		}
		match to.wrapping_sub(from).wrapping_add(1) {
			1 => push_symbol(out, from, level, decode_ascii_chars, nft_symbols, names)?,
			2 => {
				push_symbol(out, from, level, decode_ascii_chars, nft_symbols, names)?;
				out.push(',');
				push_symbol(out, to, level, decode_ascii_chars, nft_symbols, names)?;
			}
			_ => {
				out.push('[');
				push_symbol(out, from, level, decode_ascii_chars, nft_symbols, names)?;
				out.push('-');
				push_symbol(out, to, level, decode_ascii_chars, nft_symbols, names)?;
				out.push(']');
			}
		}
	}
	Ok(())
}

fn print_dot(
	aut: &Nfa,
	levels: Option<&crate::Levels>,
	nft_symbols: bool,
	decode_ascii_chars: bool,
	use_intervals: bool,
	max_label_length: i32,
	mut names: SymbolNames<'_>,
) -> Result<String, AlphabetError> {
	let mut out = String::new();
	let mut is_state_drawn = vec![false; aut.num_states()];
	out.push_str("digraph finiteAutomaton {\nnode [shape=circle];\n");

	for state in &aut.final_ {
		is_state_drawn[state as usize] = true;
		push_number(&mut out, state);
		out.push_str(" [shape=doublecircle];\n");
	}

	// (target, symbol) moves of the current source, sorted into edges; both buffers are reused.
	let mut target_symbols: Vec<(State, Symbol)> = Vec::new();
	let mut symbols: Vec<Symbol> = Vec::new();
	let mut label = String::new();
	for (source, post) in aut.delta.posts().iter().enumerate() {
		let source = source as State;
		target_symbols.clear();
		for move_ in post.iter() {
			is_state_drawn[source as usize] = true;
			for &target in &move_.targets {
				is_state_drawn[target as usize] = true;
				target_symbols.push((target, move_.symbol));
			}
		}
		target_symbols.sort_unstable();
		let mut moves = target_symbols.as_slice();
		while let Some(&(target, _)) = moves.first() {
			let edge_len = moves.partition_point(|&(other, _)| other == target);
			let (edge, rest) = moves.split_at(edge_len);
			moves = rest;
			push_number(&mut out, source);
			out.push_str(" -> ");
			push_number(&mut out, target);
			if max_label_length == 0 {
				out.push_str(";\n");
				continue;
			}

			// The delta holds each (target, symbol) once, so the sorted symbols are distinct.
			symbols.clear();
			symbols.extend(edge.iter().map(|&(_, symbol)| symbol));
			label.clear();
			let source_level = levels.map_or(0, |levels| {
				levels.levels.get(source as usize).copied().unwrap_or(0)
			});
			push_label(
				&mut label,
				&symbols,
				source_level,
				decode_ascii_chars,
				use_intervals,
				nft_symbols,
				&mut names,
			)?;
			out.push_str(" [label=\"");
			match usize::try_from(max_label_length) {
				Ok(max) if label.len() > max => {
					// The byte budget must not split a UTF-8 code point of a named label.
					let mut end = max;
					while !label.is_char_boundary(end) {
						end -= 1;
					}
					out.push_str(&label[..end]);
					out.push_str("...\", tooltip=\"");
					for ch in label.chars() {
						match ch {
							'<' => out.push_str("&lt;"),
							'>' => out.push_str("&gt;"),
							_ => out.push(ch),
						}
					}
				}
				_ => out.push_str(&label),
			}
			out.push_str("\"];\n");
		}
	}

	// Circles for isolated states.
	for (state, &drawn) in is_state_drawn.iter().enumerate() {
		if !drawn {
			push_number(&mut out, state as State);
			out.push_str(" [shape=circle];\n");
		}
	}

	// Arrows to the initial states.
	out.push_str("node [shape=none, label=\"\"];\n");
	if let Some(levels) = levels {
		out.push_str("forcelabels=true;\n");
		for (state, &level) in levels.levels.iter().enumerate() {
			push_number(&mut out, state as State);
			out.push_str(" [label=\"");
			push_number(&mut out, state as State);
			out.push(':');
			push_number(&mut out, level);
			out.push_str("\"];\n");
		}
	}
	for state in &aut.initial {
		out.push('i');
		push_number(&mut out, state);
		out.push_str(" -> ");
		push_number(&mut out, state);
		out.push_str(";\n");
	}
	out.push_str("}\n");
	Ok(out)
}

fn numeric_output(result: Result<String, AlphabetError>) -> String {
	match result {
		Ok(output) => output,
		Err(_) => unreachable!("numeric output never performs an alphabet lookup"),
	}
}

impl Nfa {
	/// The automaton in Graphviz DOT, with numeric or printable-ASCII labels, optional intervals and truncation.
	#[must_use]
	pub fn print_to_dot(
		&self,
		decode_ascii_chars: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> String {
		numeric_output(print_dot(
			self,
			None,
			false,
			decode_ascii_chars,
			use_intervals,
			max_label_length,
			SymbolNames::numeric(),
		))
	}

	/// The automaton in Graphviz DOT, resolving ordinary symbols through `alphabet` unless ASCII decoding is
	/// requested. Alphabet names are inserted verbatim, as in libmata.
	///
	/// # Errors
	///
	/// When an ordinary symbol is absent from `alphabet`.
	pub fn print_to_dot_with_alphabet(
		&self,
		alphabet: &Alphabet,
		decode_ascii_chars: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> Result<String, AlphabetError> {
		print_dot(
			self,
			None,
			false,
			decode_ascii_chars,
			use_intervals,
			max_label_length,
			SymbolNames::single(alphabet),
		)
	}

	/// The automaton in the `.mata` format, as libmata's `Nfa::print_to_mata(nullptr)` prints it without an
	/// alphabet: symbols as numbers and [`EPSILON`] as `<eps>`.
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		numeric_output(print_nfa_mata(self, SymbolNames::numeric()))
	}

	/// The automaton in the `.mata` format, resolving ordinary symbols through `alphabet` and quoting names
	/// exactly as libmata's `quote_symbol_name`.
	///
	/// # Errors
	///
	/// When an ordinary symbol is absent from `alphabet`.
	pub fn print_to_mata_with_alphabet(
		&self,
		alphabet: &Alphabet,
	) -> Result<String, AlphabetError> {
		print_nfa_mata(self, SymbolNames::single(alphabet))
	}
}

/// Appends a `.mata` symbol name, quoted when the tokenizer would otherwise split or reinterpret it.
fn push_quoted_symbol_name(out: &mut String, name: &str) {
	let needs_quotes = name.is_empty()
		|| name.ends_with('\\')
		|| name.bytes().any(|byte| {
			matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
				|| b"\"#()!&|\\@%".contains(&byte)
		});
	if !needs_quotes {
		out.push_str(name);
		return;
	}
	out.push('"');
	for ch in name.chars() {
		if ch == '"' {
			out.push('\\');
		}
		out.push(ch);
	}
	out.push('"');
}

/// Appends the `.mata` label of `symbol`, quoting it when the tokenizer would otherwise split or
/// reinterpret it.
fn push_mata_symbol(
	out: &mut String,
	symbol: Symbol,
	level: Level,
	nft_symbols: bool,
	names: &mut SymbolNames<'_>,
) -> Result<(), AlphabetError> {
	if symbol == EPSILON {
		out.push_str(EPSILON_NAME);
	} else if nft_symbols && symbol == DONT_CARE {
		out.push_str(DONT_CARE_NAME);
	} else if names.is_numeric() {
		push_number(out, symbol);
	} else {
		out.push_str(names.mata_name(symbol, level)?);
	}
	Ok(())
}

fn print_nfa_mata(aut: &Nfa, mut names: SymbolNames<'_>) -> Result<String, AlphabetError> {
	let mut out = String::with_capacity(32 + 16 * aut.delta.num_transitions());
	out.push_str("@NFA-explicit\n%Alphabet-auto\n");
	if !aut.initial.is_empty() {
		out.push_str("%Initial");
		for state in &aut.initial {
			out.push_str(" q");
			push_number(&mut out, state);
		}
		out.push('\n');
	}
	if !aut.final_.is_empty() {
		out.push_str("%Final");
		for state in &aut.final_ {
			out.push_str(" q");
			push_number(&mut out, state);
		}
		out.push('\n');
	}
	// The label resolves once per line; the `qSOURCE SYMBOL qTARGET` line is written per target.
	for (source, post) in aut.delta.posts().iter().enumerate() {
		for move_ in post.iter().filter(|move_| !move_.targets.is_empty()) {
			for &target in &move_.targets {
				out.push('q');
				push_number(&mut out, source as State);
				out.push(' ');
				push_mata_symbol(&mut out, move_.symbol, 0, false, &mut names)?;
				out.push_str(" q");
				push_number(&mut out, target);
				out.push('\n');
			}
		}
	}
	Ok(out)
}

impl Nft {
	/// The transducer in Graphviz DOT, with `state:level` labels and `<dntcr>` for [`DONT_CARE`].
	#[must_use]
	pub fn print_to_dot(
		&self,
		decode_ascii_chars: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> String {
		numeric_output(print_dot(
			&self.aut,
			Some(&self.levels),
			true,
			decode_ascii_chars,
			use_intervals,
			max_label_length,
			SymbolNames::numeric(),
		))
	}

	/// The transducer in Graphviz DOT, resolving ordinary symbols by source level through `alphabets`, or
	/// through `alphabet` at every level when it is supplied. As in libmata, an explicit alphabet takes
	/// precedence over the transducer's own alphabets and ASCII decoding takes precedence over both.
	///
	/// # Errors
	///
	/// When a source level has no alphabet or an ordinary symbol is absent from its alphabet.
	pub fn print_to_dot_with_alphabets(
		&self,
		alphabets: Option<&AlphabetLevels>,
		alphabet: Option<&Alphabet>,
		decode_ascii_chars: bool,
		use_intervals: bool,
		max_label_length: i32,
	) -> Result<String, AlphabetError> {
		print_dot(
			&self.aut,
			Some(&self.levels),
			true,
			decode_ascii_chars,
			use_intervals,
			max_label_length,
			SymbolNames::nft(alphabets, alphabet),
		)
	}

	/// The transducer in the `.mata` format, including its live-state levels and number of levels.
	#[must_use]
	pub fn print_to_mata(&self) -> String {
		numeric_output(print_nft_mata(self, SymbolNames::numeric()))
	}

	/// The transducer in the `.mata` format, resolving ordinary symbols by source level through `alphabets`
	/// and quoting their names. [`EPSILON`] and [`DONT_CARE`] retain their reserved names.
	///
	/// # Errors
	///
	/// When a source level has no alphabet or an ordinary symbol is absent from its alphabet.
	pub fn print_to_mata_with_alphabets(
		&self,
		alphabets: &AlphabetLevels,
	) -> Result<String, AlphabetError> {
		print_nft_mata(self, SymbolNames::levels(alphabets))
	}
}

fn print_nft_mata(aut: &Nft, mut names: SymbolNames<'_>) -> Result<String, AlphabetError> {
	let mut out = String::with_capacity(48 + 16 * aut.aut.delta.num_transitions());
	out.push_str("@NFT-explicit\n%Alphabet-auto\n");
	if !aut.aut.initial.is_empty() {
		out.push_str("%Initial");
		for state in &aut.aut.initial {
			out.push_str(" q");
			push_number(&mut out, state);
		}
		out.push('\n');
	}
	if !aut.aut.final_.is_empty() {
		out.push_str("%Final");
		for state in &aut.aut.final_ {
			out.push_str(" q");
			push_number(&mut out, state);
		}
		out.push('\n');
	}
	if !aut.levels.levels.is_empty() {
		let mut live = vec![false; aut.num_states()];
		for state in aut.aut.initial.iter().chain(aut.aut.final_.iter()) {
			live[state as usize] = true;
		}
		for transition in aut.aut.delta.transitions() {
			live[transition.source as usize] = true;
			live[transition.target as usize] = true;
		}
		out.push_str("%Levels");
		for (state, &level) in aut.levels.levels.iter().enumerate() {
			if live[state] {
				out.push_str(" q");
				push_number(&mut out, state as State);
				out.push(':');
				push_number(&mut out, level);
			}
		}
		out.push('\n');
	}
	out.push_str("%LevelsNum ");
	push_number(&mut out, aut.levels.num_levels as u64);
	out.push('\n');
	for (source, post) in aut.aut.delta.posts().iter().enumerate() {
		for move_ in post.iter().filter(|move_| !move_.targets.is_empty()) {
			let level = aut.levels.levels[source];
			for &target in &move_.targets {
				out.push('q');
				push_number(&mut out, source as State);
				out.push(' ');
				push_mata_symbol(&mut out, move_.symbol, level, true, &mut names)?;
				out.push_str(" q");
				push_number(&mut out, target);
				out.push('\n');
			}
		}
	}
	Ok(out)
}

#[cfg(test)]
mod tests {
	use super::super::nft_alphabet::{EnumAlphabet, OnTheFlyAlphabet, share};
	use super::*;

	// Expected texts are libmata 0f13cd0's output on the same automata.

	/// Two initial (2, 0) and two final (3, 1) states in insertion order, epsilon moves, symbols outside
	/// printable ASCII, quote and backslash, runs for intervals, and the isolated state 4.
	fn sample() -> Nfa {
		let mut aut = Nfa::with_states(5);
		aut.initial.insert(2);
		aut.initial.insert(0);
		aut.final_.insert(3);
		aut.final_.insert(1);
		for (source, symbol, target) in [
			(0, 97, 1),
			(0, 98, 1),
			(0, 99, 1),
			(0, 101, 1),
			(0, EPSILON, 2),
			(0, 5, 2),
			(1, 34, 2),
			(1, 92, 2),
			(1, 0, 0),
			(1, 200, 3),
			(1, 32, 3),
			(2, 60, 0),
			(2, 61, 0),
			(2, 62, 0),
			(3, EPSILON, 3),
			(3, EPSILON - 1, 3),
			(3, EPSILON - 2, 3),
		] {
			aut.add_transition(source, symbol, target);
		}
		aut
	}

	fn dot(edges: &str) -> String {
		format!(
			"digraph finiteAutomaton {{\nnode [shape=circle];\n3 [shape=doublecircle];\n1 [shape=doublecircle];\n\
			 {edges}4 [shape=circle];\nnode [shape=none, label=\"\"];\ni2 -> 2;\ni0 -> 0;\n}}\n"
		)
	}

	#[test]
	fn empty_automaton() {
		let aut = Nfa::new();
		assert_eq!(
			aut.print_to_dot(false, false, -1),
			"digraph finiteAutomaton {\nnode [shape=circle];\nnode [shape=none, label=\"\"];\n}\n"
		);
		assert_eq!(aut.print_to_mata(), "@NFA-explicit\n%Alphabet-auto\n");
	}

	#[test]
	fn dot_numeric_labels() {
		assert_eq!(
			sample().print_to_dot(false, false, -1),
			dot(
				"0 -> 1 [label=\"97,98,99,101\"];\n0 -> 2 [label=\"5,<eps>\"];\n1 -> 0 [label=\"0\"];\n\
			     1 -> 2 [label=\"34,92\"];\n1 -> 3 [label=\"32,200\"];\n2 -> 0 [label=\"60,61,62\"];\n\
			     3 -> 3 [label=\"4294967293,4294967294,<eps>\"];\n"
			)
		);
	}

	#[test]
	fn dot_ascii_labels() {
		assert_eq!(
			sample().print_to_dot(true, false, -1),
			dot(
				"0 -> 1 [label=\"a,b,c,e\"];\n0 -> 2 [label=\"<5>,<eps>\"];\n1 -> 0 [label=\"<0>\"];\n\
			     1 -> 2 [label=\"\\\",\\\\\"];\n1 -> 3 [label=\"<32>,<200>\"];\n2 -> 0 [label=\"<,=,>\"];\n\
			     3 -> 3 [label=\"<4294967293>,<4294967294>,<eps>\"];\n"
			)
		);
	}

	#[test]
	fn dot_ascii_intervals_unlimited() {
		let expected = dot(
			"0 -> 1 [label=\"[a-c],e\"];\n0 -> 2 [label=\"<5>,<eps>\"];\n1 -> 0 [label=\"<0>\"];\n\
			 1 -> 2 [label=\"\\\",\\\\\"];\n1 -> 3 [label=\"<32>,<200>\"];\n2 -> 0 [label=\"[<->]\"];\n\
			 3 -> 3 [label=\"[<4294967293>-<eps>]\"];\n",
		);
		assert_eq!(sample().print_to_dot(true, true, -1), expected);
		// Any negative limit is no limit.
		assert_eq!(sample().print_to_dot(true, true, -5), expected);
	}

	#[test]
	fn dot_truncated_labels_keep_full_tooltip() {
		assert_eq!(
			sample().print_to_dot(false, true, 3),
			dot("0 -> 1 [label=\"[97...\", tooltip=\"[97-99],101\"];\n\
			     0 -> 2 [label=\"5,<...\", tooltip=\"5,&lt;eps&gt;\"];\n1 -> 0 [label=\"0\"];\n\
			     1 -> 2 [label=\"34,...\", tooltip=\"34,92\"];\n1 -> 3 [label=\"32,...\", tooltip=\"32,200\"];\n\
			     2 -> 0 [label=\"[60...\", tooltip=\"[60-62]\"];\n\
			     3 -> 3 [label=\"[42...\", tooltip=\"[4294967293-&lt;eps&gt;]\"];\n")
		);
		// Truncation counts bytes of the escaped label, so it may split an escape.
		assert_eq!(
			sample().print_to_dot(true, true, 2),
			dot("0 -> 1 [label=\"[a...\", tooltip=\"[a-c],e\"];\n\
			     0 -> 2 [label=\"<5...\", tooltip=\"&lt;5&gt;,&lt;eps&gt;\"];\n\
			     1 -> 0 [label=\"<0...\", tooltip=\"&lt;0&gt;\"];\n\
			     1 -> 2 [label=\"\\\"...\", tooltip=\"\\\",\\\\\"];\n\
			     1 -> 3 [label=\"<3...\", tooltip=\"&lt;32&gt;,&lt;200&gt;\"];\n\
			     2 -> 0 [label=\"[<...\", tooltip=\"[&lt;-&gt;]\"];\n\
			     3 -> 3 [label=\"[<...\", tooltip=\"[&lt;4294967293&gt;-&lt;eps&gt;]\"];\n")
		);
	}

	#[test]
	fn dot_without_labels() {
		assert_eq!(
			sample().print_to_dot(false, false, 0),
			dot("0 -> 1;\n0 -> 2;\n1 -> 0;\n1 -> 2;\n1 -> 3;\n2 -> 0;\n3 -> 3;\n")
		);
	}

	#[test]
	fn mata_format() {
		let aut = sample();
		let expected = "@NFA-explicit\n%Alphabet-auto\n%Initial q2 q0\n%Final q3 q1\nq0 5 q2\nq0 97 q1\nq0 98 q1\n\
			 q0 99 q1\nq0 101 q1\nq0 <eps> q2\nq1 0 q0\nq1 32 q3\nq1 34 q2\nq1 92 q2\nq1 200 q3\nq2 60 q0\n\
			 q2 61 q0\nq2 62 q0\nq3 4294967293 q3\nq3 4294967294 q3\nq3 <eps> q3\n";
		assert_eq!(aut.print_to_mata(), expected);
		assert_eq!(
			aut.print_to_mata_with_alphabet(&Alphabet::Int)
				.expect("integer symbols need no lookup"),
			expected
		);
	}

	#[test]
	fn mata_omits_empty_initial_and_final_lines() {
		let mut aut = Nfa::with_states(2);
		aut.add_transition(1, 7, 0);
		assert_eq!(
			aut.print_to_mata(),
			"@NFA-explicit\n%Alphabet-auto\nq1 7 q0\n"
		);
		aut.final_.insert(0);
		assert_eq!(
			aut.print_to_mata(),
			"@NFA-explicit\n%Alphabet-auto\n%Final q0\nq1 7 q0\n"
		);
	}

	#[test]
	fn nft_printing_includes_levels_and_special_symbols() {
		let mut aut = Nft::with_states(4, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.levels.set(1, 1);
		aut.levels.set(2, 0);
		aut.levels.set(3, 1);
		aut.aut.add_transition(0, DONT_CARE, 1);
		aut.aut.add_transition(1, EPSILON, 2);
		assert_eq!(
			aut.print_to_dot(false, false, -1),
			"digraph finiteAutomaton {\nnode [shape=circle];\n2 [shape=doublecircle];\n\
			 0 -> 1 [label=\"<dntcr>\"];\n1 -> 2 [label=\"<eps>\"];\n3 [shape=circle];\n\
			 node [shape=none, label=\"\"];\nforcelabels=true;\n0 [label=\"0:0\"];\n\
			 1 [label=\"1:1\"];\n2 [label=\"2:0\"];\n3 [label=\"3:1\"];\ni0 -> 0;\n}\n"
		);
		assert_eq!(
			aut.print_to_mata(),
			"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n\
			 %Levels q0:0 q1:1 q2:0\n%LevelsNum 2\nq0 <dntcr> q1\nq1 <eps> q2\n"
		);
	}

	#[test]
	fn alphabet_output_quotes_names_and_reports_unknown_symbols() {
		let mut names = OnTheFlyAlphabet::new(0);
		for (name, symbol) in [("", 0), ("foo bar", 1), ("x\"y", 5), ("trailing\\", 15)] {
			names.try_add_new_symbol(name, symbol).expect("new name");
		}
		let alphabet = Alphabet::OnTheFly(names);
		let mut aut = Nfa::with_states(2);
		for symbol in [0, 1, 5, 15] {
			aut.add_transition(0, symbol, 1);
		}
		assert_eq!(
			aut.print_to_dot_with_alphabet(&alphabet, false, false, -1)
				.expect("all symbols are named"),
			"digraph finiteAutomaton {\nnode [shape=circle];\n\
			 0 -> 1 [label=\",foo bar,x\"y,trailing\\\"];\nnode [shape=none, label=\"\"];\n}\n"
		);
		assert_eq!(
			aut.print_to_mata_with_alphabet(&alphabet)
				.expect("all symbols are named"),
			"@NFA-explicit\n%Alphabet-auto\nq0 \"\" q1\nq0 \"foo bar\" q1\n\
			 q0 \"x\\\"y\" q1\nq0 \"trailing\\\" q1\n"
		);
		let missing = Alphabet::Enum(EnumAlphabet::new([1]));
		assert_eq!(
			aut.print_to_mata_with_alphabet(&missing)
				.expect_err("zero is not enumerated")
				.to_string(),
			"Symbol '0' is out of range of enumeration."
		);
	}

	#[test]
	fn named_dot_truncation_does_not_split_utf8() {
		let mut names = OnTheFlyAlphabet::new(0);
		names.try_add_new_symbol("λ", 7).expect("new name");
		let alphabet = Alphabet::OnTheFly(names);
		let mut aut = Nfa::with_states(2);
		aut.add_transition(0, 7, 1);
		let dot = aut
			.print_to_dot_with_alphabet(&alphabet, false, false, 1)
			.expect("the Unicode label is named");
		assert!(dot.contains("label=\"...\", tooltip=\"λ\""));
	}

	#[test]
	fn nft_alphabets_are_selected_by_source_level() {
		let mut zero = OnTheFlyAlphabet::new(0);
		zero.try_add_new_symbol("zero", 7).expect("new name");
		let mut one = OnTheFlyAlphabet::new(0);
		one.try_add_new_symbol("one", 7).expect("new name");
		let alphabets = AlphabetLevels::multi_level(vec![
			Some(share(Alphabet::OnTheFly(zero))),
			Some(share(Alphabet::OnTheFly(one))),
		]);
		let mut aut = Nft::with_states(3, 2);
		aut.aut.initial.insert(0);
		aut.aut.final_.insert(2);
		aut.levels.set(1, 1);
		aut.aut.add_transition(0, 7, 1);
		aut.aut.add_transition(1, 7, 2);
		assert_eq!(
			aut.print_to_mata_with_alphabets(&alphabets)
				.expect("both levels name seven"),
			"@NFT-explicit\n%Alphabet-auto\n%Initial q0\n%Final q2\n\
			 %Levels q0:0 q1:1 q2:0\n%LevelsNum 2\nq0 zero q1\nq1 one q2\n"
		);
		let mut explicit_names = OnTheFlyAlphabet::new(0);
		explicit_names
			.try_add_new_symbol("explicit", 7)
			.expect("new name");
		let explicit = Alphabet::OnTheFly(explicit_names);
		let dot = aut
			.print_to_dot_with_alphabets(Some(&alphabets), Some(&explicit), false, false, -1)
			.expect("the explicit alphabet names seven");
		assert!(dot.contains("0 -> 1 [label=\"explicit\"];"));
		assert!(dot.contains("1 -> 2 [label=\"explicit\"];"));
	}
}
