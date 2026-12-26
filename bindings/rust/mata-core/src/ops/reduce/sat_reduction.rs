//! Exact NFA/DFA reduction by counterexample-guided SAT or QBF solving
//! (`src/nfa/sat-reduction.cc`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
#[cfg(unix)]
use std::path::{Path, PathBuf};

use crate::ops::determinize::{DeterminizationAlgorithm, DeterminizationReduction, determinize};
use crate::ops::inclusion::{are_equivalent, are_equivalent_epsilon_as_symbol, used_symbols};
use crate::ops::lang_difference::lang_difference;
use crate::{EPSILON, Nfa, State, Symbol, Word};

/// The string-keyed parameters of libmata's public `mata::nfa::reduce`.
pub type ParameterMap = BTreeMap<String, String>;

/// An external solver command that cannot be found or started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalSolverNotFound {
	message: String,
}

impl ExternalSolverNotFound {
	fn new(message: String) -> Self {
		Self { message }
	}
}

impl fmt::Display for ExternalSolverNotFound {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.message)
	}
}

impl std::error::Error for ExternalSolverNotFound {}

/// Failure of a reduction, distinguishing solver discovery from invalid parameters and solver failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReductionError {
	/// No requested or default external solver could be run.
	ExternalSolverNotFound(ExternalSolverNotFound),
	/// An invalid parameter, malformed solver answer, or failed solver execution.
	Runtime(String),
}

impl fmt::Display for ReductionError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::ExternalSolverNotFound(error) => error.fmt(f),
			Self::Runtime(message) => f.write_str(message),
		}
	}
}

impl std::error::Error for ReductionError {
	fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
		match self {
			Self::ExternalSolverNotFound(error) => Some(error),
			Self::Runtime(_) => None,
		}
	}
}

impl From<ExternalSolverNotFound> for ReductionError {
	fn from(error: ExternalSolverNotFound) -> Self {
		Self::ExternalSolverNotFound(error)
	}
}

type Result<T> = std::result::Result<T, ReductionError>;

fn runtime<T>(message: impl Into<String>) -> Result<T> {
	Err(ReductionError::Runtime(message.into()))
}

fn not_found<T>(message: impl Into<String>) -> Result<T> {
	Err(ExternalSolverNotFound::new(message.into()).into())
}

type Literal = i32;
type Clause = Vec<Literal>;

fn push_literal(output: &mut String, literal: Literal) {
	let mut magnitude = literal.unsigned_abs();
	let mut digits = [0_u8; 10];
	let mut count = 0;
	loop {
		digits[count] = (magnitude % 10) as u8;
		count += 1;
		magnitude /= 10;
		if magnitude == 0 {
			break;
		}
	}
	output.reserve(count + usize::from(literal < 0));
	if literal < 0 {
		output.push('-');
	}
	for digit in digits[..count].iter().rev() {
		output.push(char::from(b'0' + digit));
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quantifier {
	OuterExists,
	ForAll,
	InnerExists,
}

#[derive(Debug, Default)]
struct Formula {
	quantifiers: Vec<Quantifier>,
	clauses: Vec<Clause>,
}

impl Formula {
	fn new_variable(&mut self, quantifier: Quantifier) -> Result<Literal> {
		if self.quantifiers.len() >= Literal::MAX as usize {
			return runtime("the formula for the solver has too many variables");
		}
		self.quantifiers.push(quantifier);
		Ok(Literal::try_from(self.quantifiers.len()).expect("the variable limit was checked"))
	}

	fn new_variables(&mut self, count: usize, quantifier: Quantifier) -> Result<Literal> {
		let mut first = 0;
		for index in 0..count {
			let variable = self.new_variable(quantifier)?;
			if index == 0 {
				first = variable;
			}
		}
		Ok(first)
	}

	fn add_clause(&mut self, clause: Clause) {
		self.clauses.push(clause);
	}

	fn to_dimacs(&self, quantified: bool) -> String {
		use std::fmt::Write;

		let mut output = String::new();
		writeln!(
			output,
			"p cnf {} {}",
			self.quantifiers.len(),
			self.clauses.len()
		)
		.expect("writing to a string cannot fail");
		if quantified {
			self.write_prefix(&mut output);
		}
		for clause in &self.clauses {
			for &literal in clause {
				push_literal(&mut output, literal);
				output.push(' ');
			}
			output.push_str("0\n");
		}
		output
	}

	fn write_prefix(&self, output: &mut String) {
		let mut blocks: [Vec<Literal>; 3] = std::array::from_fn(|_| Vec::new());
		for (index, &quantifier) in self.quantifiers.iter().enumerate() {
			let variable =
				Literal::try_from(index + 1).expect("formula variables fit in a literal");
			blocks[quantifier as usize].push(variable);
		}
		if blocks[Quantifier::ForAll as usize].is_empty() {
			let inner = std::mem::take(&mut blocks[Quantifier::InnerExists as usize]);
			blocks[Quantifier::OuterExists as usize].extend(inner);
		}
		for (block, variables) in blocks.iter().enumerate() {
			if variables.is_empty() {
				continue;
			}
			output.push(['e', 'a', 'e'][block]);
			for &variable in variables {
				output.push(' ');
				push_literal(output, variable);
			}
			output.push_str(" 0\n");
		}
	}
}

#[derive(Debug)]
struct AutomatonVariables {
	num_states: usize,
	num_symbols: usize,
	deterministic: bool,
	first_transition: Literal,
	first_initial: Literal,
	first_final: Literal,
}

impl AutomatonVariables {
	fn new(
		formula: &mut Formula,
		num_states: usize,
		num_symbols: usize,
		deterministic: bool,
	) -> Result<Self> {
		let first_transition = formula.new_variables(
			num_states * num_symbols * num_states,
			Quantifier::OuterExists,
		)?;
		let first_initial = if deterministic {
			0
		} else {
			formula.new_variables(num_states, Quantifier::OuterExists)?
		};
		let first_final = formula.new_variables(num_states, Quantifier::OuterExists)?;
		Ok(Self {
			num_states,
			num_symbols,
			deterministic,
			first_transition,
			first_initial,
			first_final,
		})
	}

	fn transition(&self, source: State, symbol: Symbol, target: State) -> Literal {
		let offset = ((source as usize * self.num_symbols + symbol as usize) * self.num_states)
			+ target as usize;
		self.first_transition
			+ Literal::try_from(offset).expect("transition variables fit in a literal")
	}

	fn initial(&self, state: State) -> Literal {
		self.first_initial + Literal::try_from(state).expect("initial variables fit in a literal")
	}

	fn final_(&self, state: State) -> Literal {
		self.first_final + Literal::try_from(state).expect("final variables fit in a literal")
	}

	fn model_value(model: &[bool], variable: Literal) -> bool {
		model[usize::try_from(variable).expect("automaton variables are positive")]
	}

	fn decode(&self, model: &[bool]) -> Nfa {
		let mut result = Nfa::with_states(self.num_states);
		for state in 0..self.num_states as State {
			if self.deterministic && state == 0
				|| !self.deterministic && Self::model_value(model, self.initial(state))
			{
				result.initial.insert(state);
			}
			if Self::model_value(model, self.final_(state)) {
				result.final_.insert(state);
			}
			for symbol in 0..self.num_symbols as Symbol {
				for target in 0..self.num_states as State {
					if Self::model_value(model, self.transition(state, symbol, target)) {
						result.add_transition(state, symbol, target);
					}
				}
			}
		}
		result
	}
}

#[derive(Debug, Default)]
struct Samples {
	accepted: BTreeSet<Word>,
	rejected: BTreeSet<Word>,
}

#[derive(Debug, Default)]
struct PrefixNode {
	children: BTreeMap<Symbol, usize>,
	accepted: bool,
	rejected: bool,
	prefix_of_accepted: bool,
}

#[derive(Debug)]
struct PrefixTree {
	nodes: Vec<PrefixNode>,
}

impl PrefixTree {
	fn new() -> Self {
		Self {
			nodes: vec![PrefixNode::default()],
		}
	}

	fn insert(&mut self, word: &[Symbol], accepted: bool) {
		let mut node = 0;
		self.nodes[node].prefix_of_accepted |= accepted;
		for &symbol in word {
			let child = if let Some(&child) = self.nodes[node].children.get(&symbol) {
				child
			} else {
				let child = self.nodes.len();
				self.nodes[node].children.insert(symbol, child);
				self.nodes.push(PrefixNode::default());
				child
			};
			node = child;
			self.nodes[node].prefix_of_accepted |= accepted;
		}
		if accepted {
			self.nodes[node].accepted = true;
		} else {
			self.nodes[node].rejected = true;
		}
	}
}

fn new_variable_table(
	formula: &mut Formula,
	num_positions: usize,
	num_states: usize,
	quantifier: Quantifier,
) -> Result<Vec<Vec<Literal>>> {
	let mut variables = Vec::with_capacity(num_positions);
	for _ in 0..num_positions {
		let mut row = Vec::with_capacity(num_states);
		for _ in 0..num_states {
			row.push(formula.new_variable(quantifier)?);
		}
		variables.push(row);
	}
	Ok(variables)
}

fn add_accepting_run(
	formula: &mut Formula,
	aut: &AutomatonVariables,
	word: &[Symbol],
) -> Result<()> {
	let run = new_variable_table(
		formula,
		word.len() + 1,
		aut.num_states,
		Quantifier::OuterExists,
	)?;
	for states in &run {
		formula.add_clause(states.clone());
	}
	for state in 0..aut.num_states as State {
		formula.add_clause(vec![-run[0][state as usize], aut.initial(state)]);
		formula.add_clause(vec![-run[word.len()][state as usize], aut.final_(state)]);
	}
	for (position, &symbol) in word.iter().enumerate() {
		for source in 0..aut.num_states as State {
			for target in 0..aut.num_states as State {
				formula.add_clause(vec![
					-run[position][source as usize],
					-run[position + 1][target as usize],
					aut.transition(source, symbol, target),
				]);
			}
		}
	}
	Ok(())
}

fn add_rejected_words_by_reachability(
	formula: &mut Formula,
	aut: &AutomatonVariables,
	words: &BTreeSet<Word>,
) -> Result<()> {
	if words.is_empty() {
		return Ok(());
	}
	let mut tree = PrefixTree::new();
	for word in words {
		tree.insert(word, false);
	}
	let reachable = new_variable_table(
		formula,
		tree.nodes.len(),
		aut.num_states,
		Quantifier::OuterExists,
	)?;
	for state in 0..aut.num_states as State {
		formula.add_clause(vec![-aut.initial(state), reachable[0][state as usize]]);
	}
	for node in 0..tree.nodes.len() {
		for (&symbol, &child) in &tree.nodes[node].children {
			for source in 0..aut.num_states as State {
				for target in 0..aut.num_states as State {
					formula.add_clause(vec![
						-reachable[node][source as usize],
						-aut.transition(source, symbol, target),
						reachable[child][target as usize],
					]);
				}
			}
		}
		if tree.nodes[node].rejected {
			for state in 0..aut.num_states as State {
				formula.add_clause(vec![-reachable[node][state as usize], -aut.final_(state)]);
			}
		}
	}
	Ok(())
}

fn add_rejected_word_by_universal_runs(
	formula: &mut Formula,
	aut: &AutomatonVariables,
	word: &[Symbol],
) -> Result<()> {
	let num_states = aut.num_states;
	let num_bits = if num_states <= 1 {
		0
	} else {
		(usize::BITS - (num_states - 1).leading_zeros()) as usize
	};
	let state = new_variable_table(formula, word.len() + 1, num_states, Quantifier::InnerExists)?;
	let last_state = num_states - 1;
	for chosen_state in &state {
		let mut bits = Vec::with_capacity(num_bits);
		for _ in 0..num_bits {
			bits.push(formula.new_variable(Quantifier::ForAll)?);
		}
		let mut other_states_or_last = vec![chosen_state[last_state]];
		for chosen in 0..last_state {
			let mut code_or_not_chosen = vec![chosen_state[chosen]];
			for (bit, &variable) in bits.iter().enumerate() {
				let code_bit = if (chosen >> bit) & 1 != 0 {
					variable
				} else {
					-variable
				};
				formula.add_clause(vec![-chosen_state[chosen], code_bit]);
				code_or_not_chosen.push(-code_bit);
			}
			formula.add_clause(code_or_not_chosen);
			formula.add_clause(vec![-chosen_state[last_state], -chosen_state[chosen]]);
			other_states_or_last.push(chosen_state[chosen]);
		}
		formula.add_clause(other_states_or_last);
	}

	let successor = new_variable_table(formula, word.len(), num_states, Quantifier::InnerExists)?;
	for (position, &symbol) in word.iter().enumerate() {
		for source in 0..num_states as State {
			for target in 0..num_states as State {
				formula.add_clause(vec![
					-state[position][source as usize],
					-aut.transition(source, symbol, target),
					successor[position][target as usize],
				]);
			}
		}
	}

	let mut not_accepting = Vec::new();
	let mut add_reason = |conjunction: &[Literal]| -> Result<()> {
		let reason = formula.new_variable(Quantifier::InnerExists)?;
		for &literal in conjunction {
			formula.add_clause(vec![-reason, literal]);
		}
		not_accepting.push(reason);
		Ok(())
	};
	for target in 0..num_states {
		add_reason(&[state[0][target], -aut.initial(target as State)])?;
		for position in 0..word.len() {
			add_reason(&[state[position + 1][target], -successor[position][target]])?;
		}
		add_reason(&[state[word.len()][target], -aut.final_(target as State)])?;
	}
	formula.add_clause(not_accepting);
	Ok(())
}

fn add_deterministic_samples(
	formula: &mut Formula,
	aut: &AutomatonVariables,
	samples: &Samples,
) -> Result<()> {
	for source in 0..aut.num_states as State {
		for symbol in 0..aut.num_symbols as Symbol {
			for target in 0..aut.num_states as State {
				for other_target in target + 1..aut.num_states as State {
					formula.add_clause(vec![
						-aut.transition(source, symbol, target),
						-aut.transition(source, symbol, other_target),
					]);
				}
			}
		}
	}

	let mut tree = PrefixTree::new();
	for word in &samples.accepted {
		tree.insert(word, true);
	}
	for word in &samples.rejected {
		tree.insert(word, false);
	}
	let state = new_variable_table(
		formula,
		tree.nodes.len(),
		aut.num_states,
		Quantifier::OuterExists,
	)?;
	formula.add_clause(vec![state[0][0]]);
	for &other in state[0].iter().skip(1) {
		formula.add_clause(vec![-other]);
	}
	for node in 0..tree.nodes.len() {
		for (&symbol, &child) in &tree.nodes[node].children {
			let exact = tree.nodes[child].prefix_of_accepted;
			if exact {
				formula.add_clause(state[child].clone());
			}
			for target in 0..aut.num_states {
				if exact {
					for other_target in target + 1..aut.num_states {
						formula
							.add_clause(vec![-state[child][target], -state[child][other_target]]);
					}
				}
				for source in 0..aut.num_states {
					formula.add_clause(vec![
						-state[node][source],
						-aut.transition(source as State, symbol, target as State),
						state[child][target],
					]);
					if exact {
						formula.add_clause(vec![
							-state[node][source],
							-state[child][target],
							aut.transition(source as State, symbol, target as State),
						]);
					}
				}
			}
		}
		for (target, &current) in state[node].iter().enumerate() {
			if tree.nodes[node].accepted {
				formula.add_clause(vec![-current, aut.final_(target as State)]);
			}
			if tree.nodes[node].rejected {
				formula.add_clause(vec![-current, -aut.final_(target as State)]);
			}
		}
	}
	Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
	SatNfa,
	SatDfa,
	QbfNfa,
}

fn encode(
	mode: Mode,
	num_states: usize,
	num_symbols: usize,
	samples: &Samples,
) -> Result<(Formula, AutomatonVariables)> {
	let mut formula = Formula::default();
	let aut = AutomatonVariables::new(&mut formula, num_states, num_symbols, mode == Mode::SatDfa)?;
	if mode == Mode::SatDfa {
		add_deterministic_samples(&mut formula, &aut, samples)?;
		return Ok((formula, aut));
	}
	formula.add_clause(vec![aut.initial(0)]);
	for word in &samples.accepted {
		add_accepting_run(&mut formula, &aut, word)?;
	}
	if mode == Mode::SatNfa {
		add_rejected_words_by_reachability(&mut formula, &aut, &samples.rejected)?;
	} else {
		for word in &samples.rejected {
			add_rejected_word_by_universal_runs(&mut formula, &aut, word)?;
		}
	}
	Ok((formula, aut))
}

#[derive(Debug)]
struct SolverAnswer {
	satisfiable: bool,
	model: Vec<bool>,
}

#[cfg(unix)]
fn split_command(command: &str) -> Result<Vec<String>> {
	let mut arguments = Vec::new();
	let mut argument: Option<String> = None;
	let mut quote = None;
	for character in command.chars() {
		if let Some(expected) = quote {
			if character == expected {
				quote = None;
			} else {
				argument
					.as_mut()
					.expect("a quote opens an argument")
					.push(character);
			}
		} else if character == '\'' || character == '"' {
			quote = Some(character);
			argument.get_or_insert_with(String::new);
		} else if character.is_whitespace() {
			if let Some(argument) = argument.take() {
				arguments.push(argument);
			}
		} else {
			argument.get_or_insert_with(String::new).push(character);
		}
	}
	if quote.is_some() {
		return not_found(format!(
			"The solver command '{command}' has an unterminated quote."
		));
	}
	if let Some(argument) = argument {
		arguments.push(argument);
	}
	Ok(arguments)
}

fn output_excerpt(output: &[u8]) -> String {
	const MAX_LENGTH: usize = 1_000;
	if output.iter().all(|byte| b" \t\r\n".contains(byte)) {
		return " The solver printed nothing.".to_owned();
	}
	let mut excerpt = output;
	let mut ellipsis = "";
	if excerpt.len() > MAX_LENGTH {
		excerpt = &excerpt[excerpt.len() - MAX_LENGTH..];
		if let Some(line_end) = excerpt.iter().position(|&byte| byte == b'\n')
			&& excerpt[line_end + 1..]
				.iter()
				.any(|byte| !b" \t\r\n".contains(byte))
		{
			excerpt = &excerpt[line_end + 1..];
		}
		ellipsis = "...\n";
	}
	format!(
		" The solver printed:\n{ellipsis}{}",
		String::from_utf8_lossy(excerpt)
	)
}

fn parse_solver_output(
	output: &[u8],
	exit_code: i32,
	quantified: bool,
	num_variables: usize,
	solver: &str,
) -> Result<SolverAnswer> {
	let mut satisfiable = None;
	let mut has_model = false;
	let mut model = vec![false; num_variables + 1];
	let text = String::from_utf8_lossy(output);
	for line in text.lines() {
		let mut tokens = line.split_whitespace();
		let Some(tag) = tokens.next() else {
			continue;
		};
		if tag == "s" {
			let mut result = tokens.next().unwrap_or("");
			if result == "cnf" {
				result = tokens.next().unwrap_or("");
			}
			if result == "SATISFIABLE" || result == "1" {
				satisfiable = Some(true);
			} else if result == "UNSATISFIABLE" || result == "0" {
				satisfiable = Some(false);
			} else {
				return runtime(format!(
					"The solver '{solver}' did not decide the formula.{}",
					output_excerpt(output)
				));
			}
		} else if tag == "v" || quantified && tag == "V" {
			has_model = true;
			for token in tokens {
				let literal = token
					.parse::<i64>()
					.ok()
					.filter(|literal| literal.unsigned_abs() <= num_variables as u64);
				let Some(literal) = literal else {
					return runtime(format!(
						"The solver '{solver}' printed an unexpected value '{token}'.{}",
						output_excerpt(output)
					));
				};
				if literal != 0 {
					model[literal.unsigned_abs() as usize] = literal > 0;
				}
			}
		}
	}
	if satisfiable.is_none() && (exit_code == 10 || exit_code == 20) {
		satisfiable = Some(exit_code == 10);
	}
	let Some(satisfiable) = satisfiable else {
		let reason = if exit_code < 0 {
			"did not report a result.".to_owned()
		} else {
			format!("exited with code {exit_code} without reporting a result.")
		};
		return runtime(format!(
			"The solver '{solver}' {reason}{}",
			output_excerpt(output)
		));
	};
	if satisfiable && !has_model {
		return runtime(format!(
			"The solver '{solver}' found the formula satisfiable but did not print {}{}",
			if quantified {
				"the values of the outermost existential variables (\"V\" lines); QBF solvers usually need an option such as --qdo for that."
			} else {
				"a model (\"v\" lines)."
			},
			output_excerpt(output)
		));
	}
	Ok(SolverAnswer { satisfiable, model })
}

#[cfg(unix)]
struct TemporaryDirectory {
	path: PathBuf,
}

#[cfg(unix)]
impl TemporaryDirectory {
	fn new() -> Result<Self> {
		use std::sync::atomic::{AtomicU64, Ordering};
		static NEXT: AtomicU64 = AtomicU64::new(0);
		for _ in 0..100 {
			let id = NEXT.fetch_add(1, Ordering::Relaxed);
			let path =
				std::env::temp_dir().join(format!("mata-solver-{}-{id}", std::process::id()));
			match std::fs::create_dir(&path) {
				Ok(()) => return Ok(Self { path }),
				Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
				Err(error) => {
					return runtime(format!(
						"cannot create a temporary directory for the solver: {error}"
					));
				}
			}
		}
		runtime("cannot create a temporary directory for the solver")
	}
}

#[cfg(unix)]
impl Drop for TemporaryDirectory {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.path);
	}
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
	use std::os::unix::fs::PermissionsExt;
	std::fs::metadata(path)
		.is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(unix)]
fn find_executable(name: &str) -> Option<PathBuf> {
	if name.contains('/') {
		let path = PathBuf::from(name);
		return is_executable_file(&path).then_some(path);
	}
	let path = std::env::var_os("PATH")?;
	for directory in std::env::split_paths(&path) {
		let candidate = directory.join(name);
		if is_executable_file(&candidate) {
			return Some(candidate);
		}
	}
	None
}

#[cfg(unix)]
fn run_process(arguments: &[String], output_file: &Path) -> Result<(i32, Vec<u8>)> {
	use std::os::unix::process::ExitStatusExt;
	use std::process::{Command, Stdio};

	let output = std::fs::File::create(output_file).map_err(|error| {
		ReductionError::Runtime(format!("cannot prepare solver output: {error}"))
	})?;
	let errors = output.try_clone().map_err(|error| {
		ReductionError::Runtime(format!("cannot prepare solver error output: {error}"))
	})?;
	let status = Command::new(&arguments[0])
		// External solvers are not instrumented; a sanitizer-preloaded environment (used by the
		//  sanitizer CI jobs) kills them at startup, so spawn them with it stripped.
		.env_remove("LD_PRELOAD")
		.args(&arguments[1..])
		.stdin(Stdio::null())
		.stdout(Stdio::from(output))
		.stderr(Stdio::from(errors))
		.status();
	let status = match status {
		Ok(status) => Some(status),
		// ECHILD (10 on the supported Unix targets): a host SIGCHLD handler reaped the
		// solver, so its output is the only remaining source of the result.
		Err(error) if error.raw_os_error() == Some(10) => None,
		Err(error) => {
			return Err(ExternalSolverNotFound::new(format!(
				"Cannot run the solver '{}': {error}.",
				arguments[0]
			))
			.into());
		}
	};
	let output = std::fs::read(output_file).map_err(|error| {
		ReductionError::Runtime(format!("cannot read the solver output: {error}"))
	})?;
	let Some(status) = status else {
		return Ok((-1, output));
	};
	if let Some(signal) = status.signal() {
		return runtime(format!(
			"The solver '{}' was terminated by signal {signal}.{}",
			arguments[0],
			output_excerpt(&output)
		));
	}
	Ok((status.code().unwrap_or(-1), output))
}

#[cfg(unix)]
#[derive(Debug)]
struct DepQbfProbe {
	executable: PathBuf,
	modified: std::time::SystemTime,
	supports_no_dynamic_nenofex: bool,
}

#[cfg(unix)]
fn add_depqbf_options(solver: &mut Vec<String>, directory: &Path) -> Result<()> {
	use std::cell::RefCell;
	thread_local! {
		static CACHED_PROBE: RefCell<Option<DepQbfProbe>> = const { RefCell::new(None) };
	}

	let executable = PathBuf::from(&solver[0]);
	if executable.file_name().is_none_or(|name| name != "depqbf")
		|| solver
			.iter()
			.any(|argument| argument == "--no-dynamic-nenofex")
	{
		return Ok(());
	}
	let modified = std::fs::metadata(&executable)
		.and_then(|metadata| metadata.modified())
		.ok();
	if let Some(modified) = modified {
		let cached = CACHED_PROBE.with(|cache| {
			let probe = cache.borrow();
			probe.as_ref().and_then(|probe| {
				(probe.executable == executable && probe.modified == modified)
					.then_some(probe.supports_no_dynamic_nenofex)
			})
		});
		if let Some(supports) = cached {
			if supports {
				solver.push("--no-dynamic-nenofex".to_owned());
			}
			return Ok(());
		}
	}

	let help = match run_process(
		&[solver[0].clone(), "--help".to_owned()],
		&directory.join("help.txt"),
	) {
		Ok((_, output)) => output,
		Err(ReductionError::Runtime(_)) => return Ok(()),
		Err(error) => return Err(error),
	};
	let supports = String::from_utf8_lossy(&help).contains("--no-dynamic-nenofex");
	if let Some(modified) = modified {
		CACHED_PROBE.with(|cache| {
			*cache.borrow_mut() = Some(DepQbfProbe {
				executable,
				modified,
				supports_no_dynamic_nenofex: supports,
			});
		});
	}
	if supports {
		solver.push("--no-dynamic-nenofex".to_owned());
	}
	Ok(())
}

#[cfg(unix)]
fn find_solver(quantified: bool, command: &str, directory: &Path) -> Result<Vec<String>> {
	let kind = if quantified { "QBF" } else { "SAT" };
	let variable = format!("MATA_{kind}_SOLVER");
	let resolve = |given: &str, origin: &str| -> Result<Vec<String>> {
		let mut arguments = split_command(given)?;
		if arguments.is_empty() {
			return not_found(format!("The {kind} solver {origin} is empty."));
		}
		let Some(executable) = find_executable(&arguments[0]) else {
			return not_found(format!(
				"The {kind} solver '{}' {origin} cannot be found or is not executable.",
				arguments[0]
			));
		};
		arguments[0] = executable.to_string_lossy().into_owned();
		if quantified {
			add_depqbf_options(&mut arguments, directory)?;
		}
		Ok(arguments)
	};
	if !command.is_empty() {
		return resolve(command, "given by the \"solver\" parameter");
	}
	if let Some(value) = std::env::var_os(&variable)
		&& !value.is_empty()
	{
		return resolve(
			&value.to_string_lossy(),
			&format!("given by the environment variable {variable}"),
		);
	}

	let defaults: Vec<Vec<&str>> = if quantified {
		vec![vec!["depqbf", "--qdo"], vec!["caqe", "--qdo"]]
	} else {
		vec![
			vec!["cadical", "-q"],
			vec!["kissat", "-q"],
			vec!["cryptominisat5", "--verb", "0"],
			vec!["picosat"],
		]
	};
	let mut names = String::new();
	for default in defaults {
		if let Some(executable) = find_executable(default[0]) {
			let mut solver: Vec<String> = default.iter().map(|arg| (*arg).to_owned()).collect();
			solver[0] = executable.to_string_lossy().into_owned();
			if quantified {
				add_depqbf_options(&mut solver, directory)?;
			}
			return Ok(solver);
		}
		if !names.is_empty() {
			names.push_str(", ");
		}
		names.push_str(default[0]);
	}
	not_found(format!(
		"No {kind} solver found. Install one of {names}, or give the command running a solver by the environment variable {variable} or by the \"solver\" parameter."
	))
}

#[cfg(unix)]
struct ExternalSolver {
	quantified: bool,
	directory: TemporaryDirectory,
	arguments: Vec<String>,
}

#[cfg(unix)]
impl ExternalSolver {
	fn new(quantified: bool, command: &str) -> Result<Self> {
		let directory = TemporaryDirectory::new()?;
		let arguments = find_solver(quantified, command, &directory.path)?;
		Ok(Self {
			quantified,
			directory,
			arguments,
		})
	}

	fn directory(&self) -> &Path {
		&self.directory.path
	}

	fn solve(&self, formula: &Formula) -> Result<SolverAnswer> {
		let file = self.directory().join(if self.quantified {
			"formula.qdimacs"
		} else {
			"formula.cnf"
		});
		std::fs::write(&file, formula.to_dimacs(self.quantified)).map_err(|error| {
			ReductionError::Runtime(format!(
				"Cannot write the formula for the solver to {}: {error}.",
				file.display()
			))
		})?;
		let mut arguments = self.arguments.clone();
		arguments.push(file.to_string_lossy().into_owned());
		let (exit_code, output) = run_process(&arguments, &self.directory().join("output.txt"))?;
		parse_solver_output(
			&output,
			exit_code,
			self.quantified,
			formula.quantifiers.len(),
			&self.arguments[0],
		)
	}
}

#[cfg(not(unix))]
struct ExternalSolver;

#[cfg(not(unix))]
impl ExternalSolver {
	fn new(quantified: bool, _command: &str) -> Result<Self> {
		not_found(format!(
			"Running an external {} solver is not supported on this platform.",
			if quantified { "QBF" } else { "SAT" }
		))
	}

	fn solve(&self, _formula: &Formula) -> Result<SolverAnswer> {
		unreachable!("construction always fails")
	}
}

fn with_renamed_symbols(aut: &Nfa, rename: impl Fn(Symbol) -> Symbol) -> Nfa {
	let mut result = Nfa::with_states(aut.num_states());
	result.initial.clone_from(&aut.initial);
	result.final_.clone_from(&aut.final_);
	for transition in aut.delta.transitions() {
		result.add_transition(
			transition.source,
			rename(transition.symbol),
			transition.target,
		);
	}
	result
}

fn equivalent(language: &Nfa, candidate: &Nfa, epsilon_as_symbol: bool) -> bool {
	if epsilon_as_symbol {
		are_equivalent_epsilon_as_symbol(language, candidate)
	} else {
		are_equivalent(language, candidate)
	}
}

fn remove_transition(aut: &mut Nfa, source: State, symbol: Symbol, target: State) {
	let post = aut.delta.mutable_state_post(source);
	let index = post
		.search(symbol)
		.expect("removed transitions are present");
	post[index].targets.remove(target);
	if post[index].targets.is_empty() {
		post.remove(index);
	}
}

fn remove_redundant_parts(aut: &mut Nfa, language: &Nfa, epsilon_as_symbol: bool) {
	let transitions: Vec<_> = aut.delta.transitions().collect();
	for transition in transitions {
		remove_transition(aut, transition.source, transition.symbol, transition.target);
		if !equivalent(language, aut, epsilon_as_symbol) {
			aut.add_transition(transition.source, transition.symbol, transition.target);
		}
	}
	let initial = aut.initial.as_slice().to_vec();
	for state in initial {
		aut.initial.remove(state);
		if !equivalent(language, aut, epsilon_as_symbol) {
			aut.initial.insert(state);
		}
	}
	let final_states = aut.final_.as_slice().to_vec();
	for state in final_states {
		aut.final_.remove(state);
		if !equivalent(language, aut, epsilon_as_symbol) {
			aut.final_.insert(state);
		}
	}
}

fn counterexample(target: &Nfa, candidate: &Nfa) -> Option<Word> {
	lang_difference(target, candidate)
		.get_word(None)
		.or_else(|| lang_difference(candidate, target).get_word(None))
}

fn reduce_exactly(nfa: &Nfa, mode: Mode, solver_command: &str, epsilon: &str) -> Result<Nfa> {
	if epsilon != "letter" && epsilon != "empty" {
		return runtime(format!(
			"the epsilon mode must be \"letter\" or \"empty\", received: {epsilon}"
		));
	}
	let mut input = nfa.clone();
	input.trim();
	if epsilon == "empty" && used_symbols(&input.delta).contains(&EPSILON) {
		input.remove_epsilon(EPSILON);
		input.trim();
	}
	let symbols = used_symbols(&input.delta);
	let target = with_renamed_symbols(&input, |symbol| {
		symbols
			.binary_search(&symbol)
			.expect("used symbols are sorted") as Symbol
	});
	let restore_symbols = |aut: &Nfa| with_renamed_symbols(aut, |symbol| symbols[symbol as usize]);
	if target.num_states() == 0 {
		return Ok(if mode == Mode::SatDfa {
			let mut result = Nfa::with_states(1);
			result.initial.insert(0);
			result
		} else {
			Nfa::new()
		});
	}

	let mut upper_bound = if mode == Mode::SatDfa {
		determinize(
			&target,
			DeterminizationAlgorithm::default(),
			DeterminizationReduction::default(),
		)
	} else {
		crate::ops::simulation::reduce(&target)
	};
	upper_bound.trim();
	let mut samples = Samples::default();
	if target.is_in_lang(&[], false) {
		samples.accepted.insert(Word::new());
	} else {
		samples.rejected.insert(Word::new());
	}
	let mut solver = None;
	for num_states in 1..upper_bound.num_states() {
		loop {
			let (formula, aut) = encode(mode, num_states, symbols.len(), &samples)?;
			if solver.is_none() {
				solver = Some(ExternalSolver::new(mode == Mode::QbfNfa, solver_command)?);
			}
			let answer = solver
				.as_ref()
				.expect("the solver was just initialized")
				.solve(&formula)?;
			if !answer.satisfiable {
				break;
			}
			let mut candidate = aut.decode(&answer.model);
			if equivalent(&target, &candidate, epsilon == "letter") {
				if mode != Mode::SatDfa {
					remove_redundant_parts(&mut candidate, &target, epsilon == "letter");
				}
				return Ok(restore_symbols(&candidate));
			}
			let word = counterexample(&target, &candidate).expect(
				"non-equivalent automata have a word in their symmetric language difference",
			);
			let words = if target.is_in_lang(&word, false) {
				&mut samples.accepted
			} else {
				&mut samples.rejected
			};
			if !words.insert(word) {
				return runtime(
					"The automaton found by the solver does not agree with the sample words it was built from.",
				);
			}
		}
	}
	Ok(restore_symbols(&upper_bound))
}

/// Reduce to a minimum-state NFA or DFA with an external SAT solver.
///
/// `automaton_type` is `"nfa"` or `"dfa"`; `solver` is the command, or empty for
/// `MATA_SAT_SOLVER` and then the default solver discovery. `epsilon` is `"letter"` or `"empty"`.
///
/// # Errors
///
/// Returns [`ReductionError::ExternalSolverNotFound`] when no solver can be run, and
/// [`ReductionError::Runtime`] for invalid options, solver failures, and malformed output.
pub fn reduce_sat(nfa: &Nfa, automaton_type: &str, solver: &str, epsilon: &str) -> Result<Nfa> {
	if automaton_type != "nfa" && automaton_type != "dfa" {
		return runtime(format!(
			"reduce_sat received an unknown type of automaton: {automaton_type}"
		));
	}
	reduce_exactly(
		nfa,
		if automaton_type == "nfa" {
			Mode::SatNfa
		} else {
			Mode::SatDfa
		},
		solver,
		epsilon,
	)
}

/// Reduce to a minimum-state NFA with an external QBF solver.
///
/// Rejected sample words use universally quantified runs in QDIMACS. `solver` is the command, or
/// empty for `MATA_QBF_SOLVER` and then the default solver discovery. `epsilon` is `"letter"` or
/// `"empty"`.
///
/// # Errors
///
/// Returns [`ReductionError::ExternalSolverNotFound`] when no solver can be run, and
/// [`ReductionError::Runtime`] for invalid options, solver failures, and malformed output.
pub fn reduce_qbf(nfa: &Nfa, solver: &str, epsilon: &str) -> Result<Nfa> {
	reduce_exactly(nfa, Mode::QbfNfa, solver, epsilon)
}

#[cfg(all(test, unix, not(target_os = "emscripten")))]
mod tests {
	use std::path::Path;

	use super::*;

	struct FakeSolver {
		_directory: TemporaryDirectory,
		path: PathBuf,
	}

	impl FakeSolver {
		fn new(script: &str) -> Self {
			Self::named(script, "solver")
		}

		fn named(script: &str, name: &str) -> Self {
			let directory = TemporaryDirectory::new().expect("temporary directory");
			let subdirectory = directory.path.join("fake solver");
			std::fs::create_dir(&subdirectory).expect("fake solver directory");
			let path = subdirectory.join(name);
			// A child writes the script: a writable descriptor opened here could leak into a concurrent
			// test's fork and make exec fail with ETXTBSY.
			let mut writer = std::process::Command::new("/bin/sh")
				// Under the sanitizer jobs the test binary is preloaded with the ASan runtime, which a
				//  non-instrumented child cannot handle; spawn the script writer with a clean environment.
				.env_remove("LD_PRELOAD")
				.args(["-c", "cat > \"$1\" && chmod 700 \"$1\"", "sh"])
				.arg(&path)
				.stdin(std::process::Stdio::piped())
				.spawn()
				.expect("script writer");
			std::io::Write::write_all(
				&mut writer.stdin.take().expect("writer input"),
				format!("#!/bin/sh\n{script}\n").as_bytes(),
			)
			.expect("fake solver script");
			assert!(writer.wait().expect("script writer").success());
			Self {
				_directory: directory,
				path,
			}
		}

		fn command(&self) -> String {
			format!("\"{}\"", self.path.display())
		}

		fn path(&self) -> &Path {
			&self.path
		}
	}

	fn single_a() -> Nfa {
		let mut aut = Nfa::with_states(2);
		aut.initial.insert(0);
		aut.final_.insert(1);
		aut.add_transition(0, Symbol::from(b'a'), 1);
		aut
	}

	fn redundant_a_star() -> Nfa {
		let mut aut = Nfa::with_states(3);
		aut.initial.insert(0);
		aut.final_.insert(0);
		aut.final_.insert(1);
		aut.add_transition(0, Symbol::from(b'a'), 1);
		aut.add_transition(0, Symbol::from(b'a'), 2);
		aut.add_transition(2, Symbol::from(b'a'), 0);
		aut
	}

	#[test]
	fn cnf_and_qdimacs_have_the_reference_layout() {
		let mut samples = Samples::default();
		samples.rejected.insert(Word::new());
		let (sat, _) = encode(Mode::SatNfa, 1, 1, &samples).expect("SAT encoding");
		assert_eq!(sat.to_dimacs(false), "p cnf 4 3\n2 0\n-2 4 0\n-4 -3 0\n");

		let (qbf, _) = encode(Mode::QbfNfa, 2, 1, &samples).expect("QBF encoding");
		let qdimacs = qbf.to_dimacs(true);
		assert!(qdimacs.starts_with("p cnf 15 14\n"));
		assert!(qdimacs.contains("e 1 2 3 4 5 6 7 8 0\na 11 0\ne 9 10 12 13 14 15 0\n"));
		assert!(qdimacs.contains("-9 -11 0\n9 11 0\n-10 -9 0\n10 9 0\n"));
	}

	#[test]
	fn literal_writer_handles_signed_extremes() {
		let mut output = String::new();
		for literal in [Literal::MIN, -1, 0, 1, Literal::MAX] {
			push_literal(&mut output, literal);
			output.push(' ');
		}
		assert_eq!(output, "-2147483648 -1 0 1 2147483647 ");
	}

	#[test]
	fn solver_answers_and_errors_follow_dimacs_conventions() {
		let sat = parse_solver_output(b"c comment\nv 1 -2\nv 3 0\n", 10, false, 3, "sat")
			.expect("SAT model");
		assert!(sat.satisfiable);
		assert_eq!(sat.model, [false, true, false, true]);
		let qbf = parse_solver_output(b"s cnf 0 3 4\n", 20, true, 3, "qbf")
			.expect("QBF unsatisfiable answer");
		assert!(!qbf.satisfiable);

		for (output, quantified, expected) in [
			(&b"s SATISFIABLE\n"[..], false, "did not print a model"),
			(&b"s cnf 1 3 4\n"[..], true, "--qdo"),
			(&b"s UNKNOWN\n"[..], false, "did not decide"),
			(
				&b"s SATISFIABLE\nv x 0\n"[..],
				false,
				"unexpected value 'x'",
			),
			(
				&b"s SATISFIABLE\nv 4 0\n"[..],
				false,
				"unexpected value '4'",
			),
			(&b"nothing\n"[..], false, "without reporting a result"),
		] {
			let error = parse_solver_output(output, 1, quantified, 3, "solver")
				.expect_err("malformed solver output must fail")
				.to_string();
			assert!(error.contains(expected), "{error:?} lacks {expected:?}");
		}
	}

	#[test]
	fn output_excerpts_replace_invalid_utf8_and_keep_whole_lines() {
		let mut output = b"discard this first line\n".to_vec();
		output.extend(std::iter::repeat_n(b'x', 1_100));
		output.extend_from_slice(b"\ncaf\xe9 au lait\n");
		let excerpt = output_excerpt(&output);
		assert!(excerpt.starts_with(" The solver printed:\n...\n"));
		assert!(excerpt.contains("caf\u{fffd} au lait"));
		assert!(!excerpt.as_bytes().contains(&0xe9));
	}

	#[test]
	fn solver_commands_support_quotes_without_shell_evaluation() {
		assert_eq!(
			split_command("  'solver path' --option \"an argument\" '' ").expect("command"),
			["solver path", "--option", "an argument", ""]
		);
		let error = split_command("'/unterminated").expect_err("unterminated quote");
		assert!(matches!(error, ReductionError::ExternalSolverNotFound(_)));
		assert!(error.to_string().contains("unterminated quote"));
	}

	#[test]
	fn sat_and_qbf_construct_a_one_state_a_star() {
		let sat_solver = FakeSolver::new("printf 'c comment\\nv 1 2\\nv 3\\nv 4 0\\n'\nexit 10");
		let sat = reduce_sat(&redundant_a_star(), "nfa", &sat_solver.command(), "letter")
			.expect("SAT reduction");
		assert_eq!(sat.num_states(), 1);
		assert!(are_equivalent(&sat, &redundant_a_star()));

		let qbf_solver = FakeSolver::new("echo 's cnf 1 4 5'\necho 'V 1 2 3 4 0'\nexit 10");
		let qbf = reduce_qbf(&redundant_a_star(), &qbf_solver.command(), "letter")
			.expect("QBF reduction");
		assert_eq!(qbf.num_states(), 1);
		assert!(are_equivalent(&qbf, &redundant_a_star()));
	}

	#[test]
	fn unsat_keeps_each_variants_upper_bound() {
		let check =
			"for formula do :; done\nif [ ! -s \"$formula\" ]; then echo missing; exit 1; fi\n";
		let sat_solver = FakeSolver::new(&format!("{check}echo 's UNSATISFIABLE'\nexit 20"));
		let nfa = reduce_sat(&single_a(), "nfa", &sat_solver.command(), "letter")
			.expect("SAT NFA upper bound");
		assert_eq!(nfa.num_states(), 2);
		assert!(are_equivalent(&nfa, &single_a()));
		let dfa = reduce_sat(&single_a(), "dfa", &sat_solver.command(), "letter")
			.expect("SAT DFA upper bound");
		assert_eq!(dfa.num_states(), 2);
		assert!(dfa.is_deterministic());
		assert!(are_equivalent(&dfa, &single_a()));

		let qbf_solver = FakeSolver::new(&format!("{check}echo 's cnf 0 10 20'\nexit 20"));
		let qbf =
			reduce_qbf(&single_a(), &qbf_solver.command(), "letter").expect("QBF upper bound");
		assert_eq!(qbf.num_states(), 2);
		assert!(are_equivalent(&qbf, &single_a()));
	}

	#[test]
	fn a_counterexample_is_added_before_retrying_the_same_size() {
		for quantified in [false, true] {
			let solver = FakeSolver::new(&format!(
				"echo run >> \"$0.log\"\nif [ ! -f \"$0.state\" ]; then : > \"$0.state\"; echo '{}'; echo '{} 0'; exit 10; fi\necho '{}'; exit 20",
				if quantified {
					"s cnf 1 4 5"
				} else {
					"s SATISFIABLE"
				},
				if quantified { "V" } else { "v" },
				if quantified {
					"s cnf 0 10 20"
				} else {
					"s UNSATISFIABLE"
				},
			));
			let result = if quantified {
				reduce_qbf(&single_a(), &solver.command(), "letter")
			} else {
				reduce_sat(&single_a(), "nfa", &solver.command(), "letter")
			}
			.expect("counterexample-guided reduction");
			assert_eq!(result.num_states(), 2);
			let log = std::fs::read_to_string(format!("{}.log", solver.path().display()))
				.expect("solver log");
			assert_eq!(log.lines().count(), 2);
		}
	}

	#[test]
	fn inconsistent_models_and_failed_solvers_are_errors() {
		let mut epsilon_or_a = Nfa::with_states(2);
		epsilon_or_a.initial.insert(0);
		epsilon_or_a.final_.insert(0);
		epsilon_or_a.final_.insert(1);
		epsilon_or_a.add_transition(0, Symbol::from(b'a'), 1);
		let wrong = FakeSolver::new("echo 's SATISFIABLE'\necho 'v 0'\nexit 10");
		let error = reduce_sat(&epsilon_or_a, "nfa", &wrong.command(), "letter")
			.expect_err("inconsistent model");
		assert!(
			error
				.to_string()
				.contains("does not agree with the sample words")
		);

		let killed = FakeSolver::new("kill -9 $$");
		let error =
			reduce_sat(&single_a(), "nfa", &killed.command(), "letter").expect_err("killed solver");
		assert!(error.to_string().contains("terminated by signal 9"));
	}

	#[test]
	fn epsilon_modes_preserve_the_selected_semantics() {
		let mut input = Nfa::with_states(2);
		input.initial.insert(0);
		input.final_.insert(1);
		input.add_transition(0, Symbol::from(b'a'), 0);
		input.add_transition(0, EPSILON, 1);
		input.add_transition(1, Symbol::from(b'b'), 1);
		let sat_solver = FakeSolver::new("echo 's UNSATISFIABLE'\nexit 20");
		let qbf_solver = FakeSolver::new("echo 's cnf 0 10 20'\nexit 20");
		for quantified in [false, true] {
			let reduce = |epsilon| {
				if quantified {
					reduce_qbf(&input, &qbf_solver.command(), epsilon)
				} else {
					reduce_sat(&input, "nfa", &sat_solver.command(), epsilon)
				}
			};
			for mode in ["letter", "empty"] {
				let result = reduce(mode).expect("epsilon-mode reduction");
				assert_eq!(result.is_in_lang(&[EPSILON], false), mode == "letter");
				assert_eq!(
					result.is_in_lang(&[b'a'.into(), b'b'.into()], false),
					mode == "empty"
				);
			}
		}
	}

	#[test]
	fn solver_environment_and_missing_commands_are_distinguished() {
		use std::sync::Mutex;
		static ENVIRONMENT: Mutex<()> = Mutex::new(());
		let _lock = ENVIRONMENT.lock().expect("environment lock");
		let solver = FakeSolver::new("echo 's UNSATISFIABLE'\nexit 20");
		let previous = std::env::var_os("MATA_SAT_SOLVER");
		// SAFETY: this test holds the module's environment lock; every other solver test gives an
		// explicit command and does not read MATA_SAT_SOLVER.
		unsafe { std::env::set_var("MATA_SAT_SOLVER", solver.command()) };
		let result = reduce_sat(&single_a(), "nfa", "", "letter");
		// SAFETY: see the set_var above; restore before any assertion can unwind.
		unsafe {
			match previous {
				Some(value) => std::env::set_var("MATA_SAT_SOLVER", value),
				None => std::env::remove_var("MATA_SAT_SOLVER"),
			}
		}
		assert_eq!(result.expect("environment solver").num_states(), 2);
		let error = reduce_qbf(&single_a(), "nonexistent-qbf-solver --qdo", "letter")
			.expect_err("missing solver");
		assert!(matches!(error, ReductionError::ExternalSolverNotFound(_)));
		assert!(error.to_string().contains("cannot be found"));
	}

	#[test]
	fn depqbf_nenofex_support_is_probed() {
		for supports in [false, true] {
			let solver = FakeSolver::named(
				&format!(
					"if [ \"$1\" = --help ]; then {}; exit 0; fi\nif [ \"$1\" != --qdo ]; then echo bad-qdo; exit 1; fi\n{}echo 's cnf 0 10 20'\nexit 20",
					if supports {
						"echo ' --no-dynamic-nenofex'"
					} else {
						":"
					},
					if supports {
						"if [ \"$2\" != --no-dynamic-nenofex ]; then echo missing-nenofex; exit 1; fi\n"
					} else {
						"if [ $# -ne 2 ]; then echo unexpected-nenofex; exit 1; fi\n"
					},
				),
				"depqbf",
			);
			let command = format!("{} --qdo", solver.command());
			let result = reduce_qbf(&single_a(), &command, "letter").expect("DepQBF reduction");
			assert_eq!(result.num_states(), 2);
			assert!(solver.path().ends_with("depqbf"));
		}
	}

	#[test]
	fn empty_languages_and_invalid_options_do_not_start_a_solver() {
		let empty = Nfa::new();
		assert_eq!(
			reduce_sat(&empty, "nfa", "/nonexistent/solver", "letter")
				.expect("empty NFA")
				.num_states(),
			0
		);
		let dfa = reduce_sat(&empty, "dfa", "/nonexistent/solver", "letter").expect("empty DFA");
		assert_eq!(dfa.num_states(), 1);
		assert!(dfa.is_deterministic());
		assert!(
			reduce_sat(&single_a(), "other", "/nonexistent/solver", "letter")
				.expect_err("unknown automaton type")
				.to_string()
				.contains("unknown type")
		);
		assert!(
			reduce_qbf(&single_a(), "/nonexistent/solver", "invalid")
				.expect_err("unknown epsilon mode")
				.to_string()
				.contains("epsilon mode")
		);
	}

	#[test]
	fn public_dispatch_selects_sat_qbf_and_validates_qbf_type() {
		let sat_solver = FakeSolver::new("echo 's UNSATISFIABLE'\nexit 20");
		let qbf_solver = FakeSolver::new("echo 's cnf 0 10 20'\nexit 20");
		for (algorithm, solver) in [("sat", &sat_solver), ("qbf", &qbf_solver)] {
			let params = ParameterMap::from([
				("algorithm".to_owned(), algorithm.to_owned()),
				("solver".to_owned(), solver.command()),
			]);
			let result = super::super::reduce_with(&single_a(), &params).expect("dispatch");
			assert_eq!(result.num_states(), 2);
		}
		let params = ParameterMap::from([
			("algorithm".to_owned(), "qbf".to_owned()),
			("type".to_owned(), "dfa".to_owned()),
		]);
		assert!(
			super::super::reduce_with(&single_a(), &params)
				.expect_err("QBF has no DFA mode")
				.to_string()
				.contains("unknown type")
		);
	}
}
