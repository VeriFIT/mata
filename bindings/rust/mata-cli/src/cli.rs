// Copyright (c) 2026 VeriFIT. GNU GPL v3. See LICENSE in the project root.

//! The command line of `mata`. One clap definition gives the parser, `--help`, the shell completions
//! (`mata completions`), and the manual pages (`mata generate-manpages`). The operations of `mata nfa`, `mata nft`,
//! and `mata strings` are subcommands built from the operation catalogue at run time.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use clap::error::ErrorKind;
use clap::{
	Arg, ArgAction, ArgGroup, ArgMatches, Args, CommandFactory, FromArgMatches, Parser, Subcommand,
};

use crate::eval::{Engine, Value};
use crate::ops::Operation;
use crate::scripts::{Inputs, Source};
use crate::{Error, display_value};

/// Exit status of the `mata` binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
	/// The command succeeded, and a query answered true.
	Success,
	/// A query answered false.
	False,
	/// An `assert` in a script failed.
	Assertion,
	/// Wrong usage or a runtime error.
	Usage,
}

/// Runs the command given as the process arguments and returns its exit status.
#[must_use]
pub fn main() -> Exit {
	run(std::env::args_os())
}

/// Runs the command line `arguments`, the program name first, and returns its exit status.
pub fn run<I, T>(arguments: I) -> Exit
where
	I: IntoIterator<Item = T>,
	T: Into<OsString> + Clone,
{
	let matches = match command().try_get_matches_from(arguments) {
		Ok(matches) => matches,
		Err(error) => {
			// Help and version text go to standard output, a usage error to standard error.
			let _ = error.print();
			return match error.kind() {
				ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => Exit::Success,
				_ => Exit::Usage,
			};
		}
	};
	match dispatch(&matches) {
		Ok(exit) => exit,
		Err(error) => {
			eprintln!("mata: {}", error.render());
			Exit::Usage
		}
	}
}

#[derive(Parser)]
#[command(
	name = "mata",
	version,
	about = "Mata Script and single operations of the Mata automata library",
	subcommand_required = true,
	arg_required_else_help = true
)]
struct Cli {
	#[command(subcommand)]
	command: Command,
}

#[derive(Subcommand)]
enum Command {
	/// Run, check, or interactively evaluate a Mata Script
	#[command(subcommand, display_order = 0)]
	Script(ScriptCommand),
	/// Convert automata between the .mata format, DOT, and regular expressions
	#[command(display_order = 10, long_about = crate::convert::ABOUT)]
	Convert(crate::convert::ConvertArgs),
	/// List the supported formats, language features, and every operation
	#[command(
		display_order = 11,
		long_about = "Writes one line per supported format, `format <name>`, one line per language feature, \
		              `feature <name> implemented|not-implemented`, and one line per operation, \
		              `operation <name> <operands>`."
	)]
	Formats,
	/// Print the versions of this command, of the Mata Script language, and of the library
	#[command(display_order = 12)]
	Version,
	/// Print the completion script of SHELL
	#[command(display_order = 13)]
	Completions {
		/// The shell to complete for
		shell: clap_complete::Shell,
	},
	/// Write the manual pages of `mata` into DIRECTORY
	#[command(hide = true)]
	GenerateManpages {
		/// The directory to write `mata.1` and the pages of the subcommands into
		directory: PathBuf,
	},
}

#[derive(Subcommand)]
enum ScriptCommand {
	/// Run a Mata Script and write its results
	#[command(long_about = RUN_ABOUT)]
	Run(RunArgs),
	/// Check a Mata Script without running it
	#[command(long_about = CHECK_ABOUT)]
	Check(CheckArgs),
	/// Evaluate the Mata Script forms read from standard input
	#[command(long_about = REPL_ABOUT)]
	Repl(ReplArgs),
}

const RUN_ABOUT: &str = "Runs SCRIPT, a .matasc file or `-` for standard input, and writes its results.

INPUT operands are positional inputs: they become $1, $2, … and `inputs`. An INPUT of `-` is standard input. \
Command-line paths are relative to the current directory; paths written in the script are relative to the script's \
directory.";

const CHECK_ABOUT: &str = "Checks SCRIPT, a .matasc file or `-` for standard input, without loading an input or \
running an operation. It writes `checked: <path>` to standard output and the report to standard error.";

const REPL_ABOUT: &str = "Evaluates the Mata Script forms read from standard input and writes the value of every \
top-level expression to the output stream; an automaton is shown by its size, and `print` shows it in full. An error \
ends the current form only, and makes the session end with status 2.";

#[derive(Args)]
struct RunArgs {
	/// The script file, instead of the SCRIPT operand
	#[arg(long, value_name = "PATH", conflicts_with = "expression")]
	script: Option<String>,
	/// The script text, instead of a script file
	#[arg(short, long, value_name = "TEXT")]
	expression: Option<String>,
	/// Bind the input at PATH to NAME, which is $NAME in the script
	#[arg(long = "input", value_name = "NAME=PATH")]
	inputs: Vec<String>,
	/// Give the parameter NAME that the script declares with declare-param
	#[arg(long = "param", value_name = "NAME=VALUE")]
	params: Vec<String>,
	/// Write the output to PATH instead of standard output; `-` is standard output
	#[arg(short, long, value_name = "PATH")]
	output: Option<String>,
	/// Skip the static check: run forms until one fails at run time
	#[arg(long)]
	no_check: bool,
	/// The script; with --script or --expression, the first INPUT instead
	#[arg(value_name = "SCRIPT")]
	operand: Option<String>,
	/// The positional inputs
	#[arg(value_name = "INPUT")]
	positional: Vec<String>,
}

#[derive(Args)]
#[command(group(ArgGroup::new("source").required(true).args(["operand", "script", "expression"])))]
struct CheckArgs {
	/// The script file, instead of the SCRIPT operand
	#[arg(long, value_name = "PATH")]
	script: Option<String>,
	/// The script text, instead of a script file
	#[arg(short, long, value_name = "TEXT")]
	expression: Option<String>,
	/// The script, a .matasc file or `-` for standard input
	#[arg(value_name = "SCRIPT")]
	operand: Option<String>,
}

#[derive(Args)]
struct ReplArgs {
	/// Write the values to PATH instead of standard output; `-` is standard output
	#[arg(short, long, value_name = "PATH")]
	output: Option<String>,
}

/// The namespaces of the operations that run as commands, with the kind of operation they hold.
const DIRECT_NAMESPACES: [(&str, &str); 3] = [
	("nfa", "NFA"),
	("nft", "NFT"),
	("strings", "string-solving"),
];

const DIRECT_ABOUT: &str = "An automaton operand is a file in the .mata format, or `-` for standard input; a file \
with several automata gives one operand each. A Word operand is symbol names separated by spaces, a String operand is \
the text itself, an Int operand a number, and a (List Int) operand numbers separated by commas or spaces. A query \
exits 0 for true and 1 for false; its name may leave out the trailing `?`.";

/// The whole command line: the derived commands and the operation commands.
fn command() -> clap::Command {
	let mut command = Cli::command().long_version(format!(
		"{}\nMata Script {}\nlibmata {}",
		env!("CARGO_PKG_VERSION"),
		crate::version::LANGUAGE,
		mata::sys::LIBRARY_VERSION
	));
	for (order, (namespace, kind)) in DIRECT_NAMESPACES.into_iter().enumerate() {
		command = command.subcommand(direct_command(namespace, kind).display_order(order + 1));
	}
	command
}

/// `mata nfa`, `mata nft`, or `mata strings`, with one subcommand per operation of the namespace.
fn direct_command(namespace: &'static str, kind: &str) -> clap::Command {
	let mut command = clap::Command::new(namespace)
		.about(format!(
			"Perform one {kind} operation on automata in the .mata format"
		))
		.long_about(format!("Performs one {kind} operation. {DIRECT_ABOUT}"))
		.subcommand_required(true)
		.arg_required_else_help(true)
		.subcommand_value_name("OPERATION")
		.subcommand_help_heading("Operations");
	let prefix = format!("{namespace}:");
	for operation in crate::ops::OPERATIONS {
		if let Some(name) = operation.name.strip_prefix(&prefix) {
			command = command.subcommand(operation_command(name, operation));
		}
	}
	command
}

/// The command of one operation. An operation whose operands a command line cannot give is hidden, and running it
/// reports that it belongs in a script.
fn operation_command(name: &'static str, operation: &Operation) -> clap::Command {
	let operands = Arg::new("operands")
		.value_name("OPERAND")
		.num_args(0..)
		.action(ArgAction::Append);
	let Some(sorts) = direct_operand_sorts(operation) else {
		return clap::Command::new(name)
			.hide(true)
			.arg(operands.allow_hyphen_values(true).trailing_var_arg(true));
	};
	let signature = operand_list(&sorts, operation);
	let hints = operation_hints(operation);
	// The listing of the namespace shows the operands; the hints are in the help of the operation.
	let mut hint = Arg::new("hint")
		.long("hint")
		.value_name("NAME=VALUE")
		.action(ArgAction::Append)
		.help(format!(
			"A hint or optional parameter of the operation: {}",
			hints.join(", ")
		));
	if hints.is_empty() {
		hint = hint.hide(true);
	}
	let mut command = clap::Command::new(name)
		.about(signature.trim_start().to_owned())
		.allow_negative_numbers(true)
		.arg(operands.help(format!("The operands:{}", operand_list(&sorts, operation))))
		.arg(
			Arg::new("output")
				.short('o')
				.long("output")
				.value_name("PATH")
				.help(
					"Write the result to PATH instead of standard output; `-` is standard output",
				),
		)
		.arg(hint);
	// A shell would read the `?` of a query as a pattern.
	if let Some(query) = name.strip_suffix('?') {
		command = command.alias(query);
	}
	command
}

fn dispatch(matches: &ArgMatches) -> Result<Exit, Error> {
	if let Some((namespace, matches)) = matches.subcommand()
		&& DIRECT_NAMESPACES.iter().any(|(name, _)| *name == namespace)
	{
		return direct(namespace, matches);
	}
	let cli = Cli::from_arg_matches(matches).map_err(|error| Error::plain(error.to_string()))?;
	match cli.command {
		Command::Script(ScriptCommand::Run(arguments)) => script_run(arguments),
		Command::Script(ScriptCommand::Check(arguments)) => {
			let source = script_source(arguments.operand, arguments.script, arguments.expression)?;
			crate::scripts::check(&source)
		}
		Command::Script(ScriptCommand::Repl(arguments)) => {
			crate::scripts::repl(arguments.output.as_deref())
		}
		Command::Convert(arguments) => {
			crate::convert::main(&crate::convert::Options::from(arguments))
		}
		Command::Formats => {
			crate::write_stdout(&formats())?;
			Ok(Exit::Success)
		}
		Command::Version => {
			crate::write_stdout(&version())?;
			Ok(Exit::Success)
		}
		Command::Completions { shell } => {
			let mut text = Vec::new();
			clap_complete::generate(shell, &mut command(), "mata", &mut text);
			crate::write_stdout(&String::from_utf8_lossy(&text))?;
			Ok(Exit::Success)
		}
		Command::GenerateManpages { directory } => {
			generate_manpages(&directory)?;
			Ok(Exit::Success)
		}
	}
}

/// The versions of the command, of the Mata Script language it runs, and of the library it calls.
fn version() -> String {
	format!(
		"mata {}\nMata Script {}\nlibmata {}\n",
		env!("CARGO_PKG_VERSION"),
		crate::version::LANGUAGE,
		mata::sys::LIBRARY_VERSION
	)
}

/// The hints and optional parameters an operation takes, as `NAME=VALUES`.
fn operation_hints(operation: &Operation) -> Vec<String> {
	let mut hints = Vec::new();
	for hint in crate::ops::hints_of(operation.name) {
		hints.push(format!("{}={}", hint.name, hint.values.join("|")));
	}
	for parameter in crate::ops::optional_parameters_of(operation.name) {
		hints.push(format!("{}={}", parameter.name, parameter.sort));
	}
	hints
}

/// Writes `mata.1` and one page per subcommand. The page of `mata nfa` and the like lists their operations, which
/// have no pages of their own.
fn generate_manpages(directory: &Path) -> Result<(), Error> {
	fn generate(command: &clap::Command, directory: &Path) -> std::io::Result<()> {
		if let Some((namespace, _)) = DIRECT_NAMESPACES
			.iter()
			.find(|(name, _)| *name == command.get_name())
		{
			return namespace_page(command, namespace, directory);
		}
		clap_mangen::Man::new(command.clone()).generate_to(directory)?;
		for subcommand in command
			.get_subcommands()
			.filter(|subcommand| !subcommand.is_hide_set())
		{
			generate(subcommand, directory)?;
		}
		Ok(())
	}
	let mut command = command().disable_help_subcommand(true);
	command.build();
	std::fs::create_dir_all(directory)
		.and_then(|()| generate(&command, directory))
		.map_err(|e| {
			Error::plain(format!(
				"cannot write the manual pages into '{}': {e}",
				directory.display()
			))
		})
}

/// The page of `mata nfa` and the like: the sections of `clap_mangen`, with an OPERATIONS section in place of the
/// subcommands, which would refer to pages that do not exist.
fn namespace_page(
	command: &clap::Command,
	namespace: &str,
	directory: &Path,
) -> std::io::Result<()> {
	use clap_mangen::roff::{Roff, bold, roman};
	let man = clap_mangen::Man::new(command.clone());
	let mut page = Vec::new();
	man.render_title(&mut page)?;
	man.render_name_section(&mut page)?;
	man.render_synopsis_section(&mut page)?;
	man.render_description_section(&mut page)?;
	man.render_options_section(&mut page)?;
	let mut roff = Roff::new();
	roff.control("SH", ["OPERATIONS"]);
	for subcommand in command
		.get_subcommands()
		.filter(|subcommand| !subcommand.is_hide_set())
	{
		let operation = crate::ops::operation(&format!("{namespace}:{}", subcommand.get_name()))
			.expect("the subcommands of a namespace are its operations");
		let about = subcommand
			.get_about()
			.map(ToString::to_string)
			.unwrap_or_default();
		roff.control("TP", []);
		roff.text([bold(subcommand.get_name()), roman(format!(" {about}"))]);
		let hints = operation_hints(operation);
		roff.text([roman(if hints.is_empty() {
			"No hints.".to_owned()
		} else {
			format!("--hint {}", hints.join(", --hint "))
		})]);
	}
	roff.to_writer(&mut page)?;
	if command.get_version().is_some() || command.get_long_version().is_some() {
		man.render_version_section(&mut page)?;
	}
	std::fs::write(directory.join(man.get_filename()), page)
}

fn script_run(arguments: RunArgs) -> Result<Exit, Error> {
	let RunArgs {
		script,
		expression,
		inputs: named,
		params,
		output,
		no_check,
		operand,
		mut positional,
	} = arguments;
	// With the script given by an option, the first operand is an input.
	let operand = if script.is_some() || expression.is_some() {
		positional.splice(0..0, operand);
		None
	} else {
		operand
	};
	let source = script_source(operand, script, expression)?;
	let mut inputs = Inputs {
		positional,
		named: HashMap::new(),
		parameters: HashMap::new(),
		time_limit: None,
	};
	for pair in &named {
		insert_pair(&mut inputs.named, pair, "--input")?;
	}
	for pair in &params {
		insert_pair(&mut inputs.parameters, pair, "--param")?;
	}
	crate::scripts::run(&source, inputs, output.as_deref(), !no_check)
}

/// The script given as `SCRIPT`, `--script PATH`, or `--expression TEXT`.
fn script_source(
	operand: Option<String>,
	path: Option<String>,
	expression: Option<String>,
) -> Result<Source, Error> {
	match (operand.or(path), expression) {
		(Some(path), None) if path == "-" => Ok(Source::Stdin),
		(Some(path), None) => Ok(Source::File(path)),
		(None, Some(text)) => Ok(Source::Expression(text)),
		(None, None) => Err(Error::plain(
			"no script given; give SCRIPT, --script PATH, or --expression TEXT".into(),
		)),
		(Some(_), Some(_)) => Err(Error::plain(
			"give the script once, as SCRIPT, --script, or --expression".into(),
		)),
	}
}

/// `NAME=VALUE` of `--input`, `--param`, or `--hint`, with a name each may give once.
pub(crate) fn insert_pair(
	pairs: &mut HashMap<String, String>,
	text: &str,
	option: &str,
) -> Result<(), Error> {
	let (name, value) = text
		.split_once('=')
		.ok_or_else(|| Error::plain(format!("{option} needs NAME=VALUE, found '{text}'")))?;
	if name.is_empty() {
		return Err(Error::plain(format!(
			"{option} needs a name, found '{text}'"
		)));
	}
	if pairs.insert(name.to_owned(), value.to_owned()).is_some() {
		return Err(Error::plain(format!("{option} {name} given twice")));
	}
	Ok(())
}

/// The operand sorts an operation takes from the command line, `None` for an operation whose operands
/// cannot be written there, such as a function or a literal.
fn direct_operand_sorts(operation: &Operation) -> Option<Vec<&'static str>> {
	if operation.handler.ends_with("_literal") {
		return None;
	}
	let count = operation.maximum.unwrap_or(operation.minimum);
	let mut sorts = Vec::with_capacity(count);
	for index in 0..count {
		let sort = match crate::ops::operand_sort(operation, index)? {
			// A command-line operand cannot tell a file from symbol names, so it is the automaton,
			// and it is one path, not a list of them.
			"Nfa|Word" => "Nfa",
			"String|(List String)" => "String",
			sort => sort,
		};
		if !matches!(
			sort,
			"Nfa" | "Nft" | "Automaton" | "Word" | "String" | "Int" | "(List Int)"
		) {
			return None;
		}
		sorts.push(sort);
	}
	Some(sorts)
}

/// The operands of an operation, as its help lists them.
fn operand_list(sorts: &[&str], operation: &Operation) -> String {
	let mut text = String::new();
	for sort in sorts {
		write!(text, " {}", sort.to_uppercase()).expect("writing to a String cannot fail");
	}
	if operation.maximum.is_none()
		&& let Some(last) = sorts.last()
	{
		write!(text, " [{}…]", last.to_uppercase()).expect("writing to a String cannot fail");
	}
	text
}

fn operand_count(operation: &Operation) -> String {
	match operation.maximum {
		Some(maximum) if maximum == operation.minimum => match maximum {
			1 => " (1 operand)".to_owned(),
			count => format!(" ({count} operands)"),
		},
		Some(0) => String::new(),
		Some(maximum) => format!(" (at most {maximum} operands)"),
		None => match operation.minimum {
			0 => " (any operands)".to_owned(),
			1 => " (1 or more operands)".to_owned(),
			minimum => format!(" ({minimum} or more operands)"),
		},
	}
}

fn formats() -> String {
	let mut text = String::new();
	for format in ["mata", "dot", "regex", "smtlib"] {
		writeln!(text, "format {format}").expect("writing to a String cannot fail");
	}
	for feature in crate::version::FEATURES {
		let status = if feature.implemented {
			"implemented"
		} else {
			"not-implemented"
		};
		writeln!(text, "feature {} {status}", feature.name)
			.expect("writing to a String cannot fail");
	}
	for operation in crate::ops::OPERATIONS {
		writeln!(
			text,
			"operation {}{}",
			operation.name,
			operand_count(operation)
		)
		.expect("writing to a String cannot fail");
	}
	text
}

fn direct(namespace: &str, matches: &ArgMatches) -> Result<Exit, Error> {
	let (name, matches) = matches
		.subcommand()
		.expect("clap requires the operation of a namespace");
	let operation = crate::ops::operation(&format!("{namespace}:{name}"))
		.expect("the subcommands of a namespace are its operations");
	let Some(sorts) = direct_operand_sorts(operation) else {
		return Err(Error::plain(format!(
			"operation '{}' takes operands that a command line cannot give; use it in a script",
			operation.name
		)));
	};
	let operands: Vec<String> = matches
		.get_many::<String>("operands")
		.into_iter()
		.flatten()
		.cloned()
		.collect();
	let output = matches.get_one::<String>("output");
	let mut hints = HashMap::new();
	for hint in matches.get_many::<String>("hint").into_iter().flatten() {
		insert_pair(&mut hints, hint, "--hint")?;
	}
	let mut engine = Engine::new();
	let values = direct_values(&mut engine, operation, &sorts, &operands)?;
	if !crate::ops::accepts(operation, values.len()) {
		return Err(Error::plain(crate::ops::arity_message(
			operation,
			values.len(),
		)));
	}
	let mut hints: Vec<(String, String)> = hints.into_iter().collect();
	hints.sort();
	let value = crate::ops::call(operation.name, values, &hints, &mut engine)?;
	let text = display_value(&value, &engine);
	match output.map(String::as_str) {
		None | Some("-") => engine.emit(&text)?,
		Some(path) => std::fs::write(path, text)
			.map_err(|e| Error::plain(format!("cannot write '{path}': {e}")))?,
	}
	if let Value::Bool(verdict) = value {
		Ok(if verdict { Exit::Success } else { Exit::False })
	} else {
		Ok(Exit::Success)
	}
}

/// The values of the operands of a direct command, each read as the sort its position takes. An
/// automaton operand that is a file with several automata gives one value each; standard input can
/// be read once. The automaton operands are read ahead, so that bitvector ones share their minterms.
fn direct_values(
	engine: &mut Engine,
	operation: &Operation,
	sorts: &[&str],
	operands: &[String],
) -> Result<Vec<Value>, Error> {
	let sort_at = |index: usize| {
		sorts.get(index).copied().or_else(|| {
			operation
				.maximum
				.is_none()
				.then(|| sorts.last().copied())
				.flatten()
		})
	};
	let automaton = |sort: &str| matches!(sort, "Nfa" | "Nft" | "Automaton");
	let mut index = 0;
	for operand in operands {
		index += if sort_at(index).is_some_and(automaton) {
			engine.read_ahead(operand)?
		} else {
			1
		};
	}
	let mut values = Vec::new();
	let mut stdin_used = false;
	for operand in operands {
		let index = values.len();
		let sort = sort_at(index).ok_or_else(|| {
			Error::plain(crate::ops::arity_message(
				operation,
				operands.len().max(index + 1),
			))
		})?;
		match sort {
			_ if automaton(sort) => {
				if operand == "-" {
					if stdin_used {
						return Err(Error::plain("standard input can be read only once".into()));
					}
					stdin_used = true;
				}
				let kind = match sort {
					"Nft" => "nft",
					"Automaton" => "automaton",
					_ => "nfa",
				};
				values.extend(engine.load_inputs(operand, kind)?);
			}
			"Word" => {
				let mut symbols = Vec::new();
				for name in operand.split_whitespace() {
					symbols.push(engine.intern_name(name).map_err(Error::plain)?);
				}
				values.push(Value::Word(mata::Word::from(symbols)));
			}
			"String" => values.push(Value::String(operand.clone())),
			"Int" => values.push(Value::Int(
				operand
					.parse()
					.map_err(|_| Error::plain(format!("'{operand}' is not an Int")))?,
			)),
			"(List Int)" => {
				let mut list = Vec::new();
				for part in operand.split([',', ' ']).filter(|part| !part.is_empty()) {
					list.push(Value::Int(
						part.parse()
							.map_err(|_| Error::plain(format!("'{part}' is not an Int")))?,
					));
				}
				values.push(Value::List(std::rc::Rc::new(list)));
			}
			_ => unreachable!("direct_operand_sorts admits only the sorts above"),
		}
	}
	Ok(values)
}
