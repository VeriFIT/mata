// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

use std::path::Path;

use mata::{Nfa, RegexPrintMode};

use crate::cli::Exit;
use crate::eval::Engine;
use crate::{Error, display_value};

/// The long help of `mata convert`.
pub(crate) const ABOUT: &str = "Converts automata from the .mata format, DOT, or RE2 regex to .mata, DOT, \
RE2 regex, or SMT-LIB regex. An INPUT of `-` reads standard input, which can be used only once.

Every input must hold the same kind of automaton. Regex output is for NFAs only; --regex-mode readable searches \
for a shorter expression but takes longer. With several inputs and no --output, each converted automaton follows \
the previous one.";

/// The arguments of `mata convert`.
#[derive(clap::Args)]
pub(crate) struct ConvertArgs {
	/// The format of the inputs
	#[arg(long, value_enum, default_value_t = SourceFormat::Mata)]
	from: SourceFormat,
	/// The format of the output
	#[arg(long, value_enum, default_value_t = TargetFormat::Dot)]
	to: TargetFormat,
	/// Parse every input as this kind, instead of detecting it
	#[arg(long, value_enum)]
	kind: Option<Kind>,
	/// What regex output optimizes for
	#[arg(long, value_enum, value_name = "MODE")]
	regex_mode: Option<RegexMode>,
	/// Fall back to fast above this number of states (not a resource bound)
	#[arg(long, value_name = "STATES")]
	readable_state_limit: Option<usize>,
	/// Retry with readable mode if fast output exceeds the size limit
	#[arg(long)]
	retry_readable: bool,
	/// Write to PATH; a directory gets one file per input
	#[arg(short, long, value_name = "PATH")]
	output: Option<String>,
	/// The inputs; standard input when there is none
	#[arg(value_name = "INPUT")]
	inputs: Vec<String>,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum SourceFormat {
	Mata,
	Dot,
	Regex,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum TargetFormat {
	Mata,
	Dot,
	Regex,
	Smtlib,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Kind {
	Nfa,
	Nft,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum RegexMode {
	/// Converts fast, for a program to read; the default
	Fast,
	/// Looks for a short, legible regex, for a human to read; takes longer
	Readable,
}

impl From<RegexMode> for RegexPrintMode {
	fn from(mode: RegexMode) -> RegexPrintMode {
		match mode {
			RegexMode::Fast => RegexPrintMode::Fast,
			RegexMode::Readable => RegexPrintMode::Readable,
		}
	}
}

/// The name a value of an option is written as.
fn name(value: &impl clap::ValueEnum) -> String {
	value
		.to_possible_value()
		.expect("no value is skipped")
		.get_name()
		.to_owned()
}

/// The options of one `mata convert` invocation.
pub(crate) struct Options {
	from: String,
	to: String,
	kind: Option<String>,
	regex_mode: Option<RegexPrintMode>,
	readable_state_limit: Option<usize>,
	retry_readable: bool,
	output: Option<String>,
	inputs: Vec<String>,
}

impl From<ConvertArgs> for Options {
	fn from(arguments: ConvertArgs) -> Options {
		let mut inputs = arguments.inputs;
		if inputs.is_empty() {
			inputs.push("-".to_owned());
		}
		Options {
			from: name(&arguments.from),
			to: name(&arguments.to),
			kind: arguments.kind.as_ref().map(name),
			regex_mode: arguments.regex_mode.map(RegexPrintMode::from),
			readable_state_limit: arguments.readable_state_limit,
			retry_readable: arguments.retry_readable,
			output: arguments.output,
			inputs,
		}
	}
}

/// `mata convert`.
pub(crate) fn main(options: &Options) -> Result<Exit, Error> {
	convert(options)
}

/// Converts every input, into one file per input or into one stream.
fn convert(options: &Options) -> Result<Exit, Error> {
	if options.regex_mode.is_some() && options.to != "regex" && options.to != "smtlib" {
		return Err(Error::plain(
			"--regex-mode is only for --to regex or smtlib".into(),
		));
	}
	if options.retry_readable
		&& (options.regex_mode == Some(RegexPrintMode::Readable)
			|| (options.to != "regex" && options.to != "smtlib"))
	{
		return Err(Error::plain(
			"--retry-readable requires fast regex or SMT-LIB output".into(),
		));
	}
	if options.readable_state_limit.is_some()
		&& (options.regex_mode != Some(RegexPrintMode::Readable)
			|| (options.to != "regex" && options.to != "smtlib"))
	{
		return Err(Error::plain(
			"--readable-state-limit requires --to regex or smtlib and --regex-mode readable".into(),
		));
	}
	if options
		.inputs
		.iter()
		.filter(|input| input.as_str() == "-")
		.count()
		> 1
	{
		return Err(Error::plain("standard input can be read only once".into()));
	}
	let directory = output_directory(options)?;
	let extension = match options.to.as_str() {
		"dot" => "dot",
		"regex" => "regex",
		"smtlib" => "smt2",
		_ => "mata",
	};
	if directory.is_some() {
		let mut targets = std::collections::HashMap::new();
		for input in &options.inputs {
			let target = target_name(input, extension)?;
			if let Some(first) = targets.insert(target.clone(), input) {
				return Err(Error::plain(format!(
					"'{first}' and '{input}' would both be written to '{target}'"
				)));
			}
		}
	}
	let mut text = String::new();
	let mut kind: Option<String> = None;
	let mut engine = Engine::new();
	for input in &options.inputs {
		if options.to == "regex" || options.to == "smtlib" {
			// Regex output uses the current input's names, not names accumulated from earlier inputs.
			engine = Engine::new();
		}
		let source = crate::eval::read_text(input)?;
		let (value, detected) = parse_input(input, &source, options, &mut engine)?;
		match &kind {
			None => kind = Some(detected.clone()),
			Some(first) if first != &detected => {
				return Err(Error::plain(format!(
					"'{input}' holds an {}, but the first input holds an {}",
					detected.to_uppercase(),
					first.to_uppercase()
				)));
			}
			Some(_) => {}
		}
		let rendered = render(&value, &engine, options)?;
		if let Some(directory) = &directory {
			let path = directory.join(target_name(input, extension)?);
			std::fs::write(&path, &rendered)
				.map_err(|e| Error::plain(format!("cannot write '{}': {e}", path.display())))?;
		} else {
			if !text.is_empty() {
				text.push('\n');
			}
			text.push_str(&rendered);
		}
	}
	if directory.is_none() {
		write_stream(&text, options.output.as_deref())?;
	}
	Ok(Exit::Success)
}

/// The directory to write one file per input into, or `None` when the output is one stream.
fn output_directory(options: &Options) -> Result<Option<std::path::PathBuf>, Error> {
	let Some(path) = options.output.as_deref() else {
		return Ok(None);
	};
	if path == "-" || !Path::new(path).is_dir() {
		return Ok(None);
	}
	if options.inputs.iter().any(|input| input == "-") {
		return Err(Error::plain(
			"standard input cannot be converted into a directory".into(),
		));
	}
	Ok(Some(Path::new(path).to_path_buf()))
}

/// The file name an input converts to inside an output directory.
fn target_name(input: &str, extension: &str) -> Result<String, Error> {
	let stem = Path::new(input)
		.file_stem()
		.and_then(|stem| stem.to_str())
		.ok_or_else(|| Error::plain(format!("'{input}' has no file name")))?;
	Ok(format!("{stem}.{extension}"))
}

/// Reads one input in its source format and returns it with the kind that was detected.
fn parse_input(
	input: &str,
	source: &str,
	options: &Options,
	engine: &mut Engine,
) -> Result<(crate::eval::Value, String), Error> {
	if options.from == "regex" {
		if options.kind.as_deref() == Some("nft") {
			return Err(Error::plain(
				"regex input is for NFAs only; --kind nft was given".into(),
			));
		}
		let pattern = source.strip_suffix('\n').unwrap_or(source);
		let nfa = Nfa::from_regex(pattern)
			.map_err(|error| Error::plain(format!("{input}: invalid regex: {error}")))?;
		return Ok((crate::eval::Value::Nfa(std::rc::Rc::new(nfa)), "nfa".into()));
	}
	if options.from == "dot" {
		// DOT carries no heading, so the kind shows only once the graph is read: a state label or a
		// transducer's graph attribute makes it a transducer.
		let value =
			crate::dot::parse(source, engine).map_err(|e| Error::plain(format!("{input}: {e}")))?;
		let detected = kind_of(&value).to_owned();
		if let Some(given) = &options.kind
			&& given != &detected
		{
			return Err(Error::plain(format!(
				"'{input}' holds an {}, but --kind {given} was given",
				detected.to_uppercase()
			)));
		}
		return Ok((value, detected));
	}
	let detected = options.kind.clone().unwrap_or_else(|| detect_kind(source));
	let value = engine.parse_text(source, &detected)?;
	Ok((value, detected))
}

fn write_stream(text: &str, output: Option<&str>) -> Result<(), Error> {
	match output {
		None | Some("-") => crate::write_stdout(text),
		Some(path) => std::fs::write(path, text)
			.map_err(|e| Error::plain(format!("cannot write '{path}': {e}"))),
	}
}

fn render(value: &crate::eval::Value, engine: &Engine, options: &Options) -> Result<String, Error> {
	let to = options.to.as_str();
	if to == "regex" || to == "smtlib" {
		let mode = options.regex_mode.unwrap_or_default();
		return match value {
			crate::eval::Value::Nfa(nfa) => render_regex(
				nfa,
				engine,
				mode,
				to == "smtlib",
				options.readable_state_limit,
				options.retry_readable,
			),
			crate::eval::Value::Nft(_) => Err(Error::plain(
				"the input holds an NFT; regex output is for NFAs only".into(),
			)),
			crate::eval::Value::Automaton(automaton) => match &**automaton {
				crate::eval::AutomatonKind::Nfa(nfa) => render_regex(
					nfa,
					engine,
					mode,
					to == "smtlib",
					options.readable_state_limit,
					options.retry_readable,
				),
				crate::eval::AutomatonKind::Nft(_) => Err(Error::plain(
					"the input holds an NFT; regex output is for NFAs only".into(),
				)),
			},
			_ => Err(Error::plain("the input holds no automaton".into())),
		};
	}
	if to == "dot" {
		return Ok(match value {
			crate::eval::Value::Nfa(nfa) => crate::dot::write_nfa(nfa, engine),
			crate::eval::Value::Nft(nft) => crate::dot::write_nft(nft, engine),
			crate::eval::Value::Automaton(automaton) => match &**automaton {
				crate::eval::AutomatonKind::Nfa(nfa) => crate::dot::write_nfa(nfa, engine),
				crate::eval::AutomatonKind::Nft(nft) => crate::dot::write_nft(nft, engine),
			},
			_ => return Err(Error::plain("the input holds no automaton".into())),
		});
	}
	match value {
		crate::eval::Value::Nfa(_)
		| crate::eval::Value::Nft(_)
		| crate::eval::Value::Automaton(_) => Ok(display_value(value, engine)),
		_ => Err(Error::plain("the input holds no automaton".into())),
	}
}

fn render_regex(
	nfa: &Nfa,
	engine: &Engine,
	mut mode: RegexPrintMode,
	smtlib: bool,
	limit: Option<usize>,
	retry_readable: bool,
) -> Result<String, Error> {
	let can_retry = mode == RegexPrintMode::Fast;
	if limit.is_some_and(|limit| nfa.num_states() > limit) {
		eprintln!(
			"mata: readable regex skipped: {} states exceed the limit",
			nfa.num_states()
		);
		mode = RegexPrintMode::Fast;
	}
	let alphabet = engine
		.script_alphabet
		.iter()
		.any(|(_, name)| name.is_some())
		.then_some(&engine.script_alphabet);
	let render = |mode| {
		if smtlib {
			let mut regex = nfa.smtlib_regex().mode(mode);
			if let Some(alphabet) = alphabet {
				regex = regex.alphabet(alphabet);
			}
			regex.render()
		} else {
			let mut regex = nfa.regex().mode(mode);
			if let Some(alphabet) = alphabet {
				regex = regex.alphabet(alphabet);
			}
			regex.render()
		}
	};
	let text = match render(mode) {
		Err(error) if can_retry && error.message() == "print_to_regex: output budget exceeded" => {
			if !retry_readable {
				return Err(Error::plain(format!(
					"{error}; try --regex-mode readable or opt into retrying with --retry-readable"
				)));
			}
			eprintln!("mata: fast regex exceeded the output budget; retrying in readable mode");
			render(RegexPrintMode::Readable)
		}
		result => result,
	};
	text.map(|regex| format!("{regex}\n"))
		.map_err(|error| Error::plain(error.to_string()))
}

fn kind_of(value: &crate::eval::Value) -> &'static str {
	match value {
		crate::eval::Value::Nft(_) => "nft",
		crate::eval::Value::Automaton(automaton) => match &**automaton {
			crate::eval::AutomatonKind::Nfa(_) => "nfa",
			crate::eval::AutomatonKind::Nft(_) => "nft",
		},
		_ => "nfa",
	}
}

fn detect_kind(source: &str) -> String {
	if crate::eval::holds_transducer(source) {
		"nft".to_owned()
	} else {
		"nfa".to_owned()
	}
}
